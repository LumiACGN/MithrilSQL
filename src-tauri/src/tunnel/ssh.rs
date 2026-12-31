use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use russh::client::{self, Handle};
use russh::keys::{load_secret_key, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::Disconnect;
use tokio::io::copy_bidirectional;
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::models::{SshAuthType, SshTunnelConfig};
use crate::tunnel::{TunnelEndpoint, TunnelProvider};

struct SshClientHandler;

impl client::Handler for SshClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        Ok(true)
    }
}

struct ActiveTunnel {
    cancel: CancellationToken,
    handle: Arc<Handle<SshClientHandler>>,
    accept_task: JoinHandle<()>,
}

/// Expands a leading `~/` or `~\` prefix using the OS home directory.
pub fn expand_tilde(path: &str) -> PathBuf {
    let trimmed = path.trim();
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            return PathBuf::from(home).join(rest);
        }
    } else if trimmed == "~" {
        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            return PathBuf::from(home);
        }
    }
    PathBuf::from(trimmed)
}

/// Pure-Rust SSH port-forwarding provider powered by `russh` (`aws-lc-rs`).
pub struct RusshTunnelProvider {
    tunnels: RwLock<HashMap<String, ActiveTunnel>>,
}

impl RusshTunnelProvider {
    pub fn new() -> Self {
        Self {
            tunnels: RwLock::new(HashMap::new()),
        }
    }

    pub async fn close_all(&self) {
        let entries: Vec<ActiveTunnel> = {
            let mut map = self.tunnels.write().await;
            map.drain().map(|(_, v)| v).collect()
        };
        for entry in entries {
            entry.cancel.cancel();
            entry.accept_task.abort();
            let _ = entry
                .handle
                .disconnect(Disconnect::ByApplication, "", "en")
                .await;
        }
    }
}

impl Default for RusshTunnelProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl TunnelProvider for RusshTunnelProvider {
    async fn open_tunnel(
        &self,
        config: &SshTunnelConfig,
        secret: Option<&str>,
        target_host: &str,
        target_port: u16,
    ) -> AppResult<TunnelEndpoint> {
        let ssh_host = config.host.trim();
        let ssh_user = config.username.trim();
        if ssh_host.is_empty() || ssh_user.is_empty() {
            return Err(AppError::new(
                ErrorCode::Internal,
                "SSH host and username are required when SSH tunneling is enabled",
            ));
        }

        let mut ssh_cfg = client::Config::default();
        ssh_cfg.inactivity_timeout = Some(Duration::from_secs(600));
        ssh_cfg.keepalive_interval = Some(Duration::from_secs(30));
        ssh_cfg.keepalive_max = 3;
        let ssh_cfg = Arc::new(ssh_cfg);

        let mut session = tokio::time::timeout(
            Duration::from_secs(12),
            client::connect(ssh_cfg, (ssh_host, config.port), SshClientHandler),
        )
        .await
        .map_err(|_| AppError::new(ErrorCode::Timeout, "SSH connection timed out"))?
        .map_err(|e| {
            AppError::new(ErrorCode::ConnectionRefused, "Failed to connect to SSH bastion")
                .with_detail(e.to_string())
        })?;

        let auth_res = match config.auth_type {
            SshAuthType::Password => {
                let password = secret.filter(|s| !s.is_empty()).ok_or_else(|| {
                    AppError::new(ErrorCode::AuthFailed, "SSH password is required")
                })?;
                session
                    .authenticate_password(ssh_user, password)
                    .await
                    .map_err(|e| {
                        AppError::new(ErrorCode::AuthFailed, "SSH password authentication error")
                            .with_detail(e.to_string())
                    })?
            }
            SshAuthType::PrivateKey => {
                let raw_key_path = config
                    .private_key_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        AppError::new(
                            ErrorCode::AuthFailed,
                            "SSH private key path is required for key authentication",
                        )
                    })?;
                let key_path = expand_tilde(raw_key_path);
                let passphrase = secret.filter(|s| !s.is_empty());
                let key_pair = load_secret_key(&key_path, passphrase).map_err(|e| {
                    AppError::new(ErrorCode::AuthFailed, "Failed to load SSH private key")
                        .with_detail(e.to_string())
                })?;
                let best_hash = session
                    .best_supported_rsa_hash()
                    .await
                    .ok()
                    .flatten()
                    .flatten();
                let key_with_alg = PrivateKeyWithHashAlg::new(Arc::new(key_pair), best_hash);
                session
                    .authenticate_publickey(ssh_user, key_with_alg)
                    .await
                    .map_err(|e| {
                        AppError::new(ErrorCode::AuthFailed, "SSH public key authentication error")
                            .with_detail(e.to_string())
                    })?
            }
        };

        if !auth_res.success() {
            let _ = session
                .disconnect(Disconnect::ByApplication, "", "en")
                .await;
            return Err(AppError::new(
                ErrorCode::AuthFailed,
                "SSH authentication rejected by bastion server",
            ));
        }

        // Bind ephemeral local loopback port
        let listener = TcpListener::bind("127.0.0.1:0").await.map_err(|e| {
            AppError::new(ErrorCode::Internal, "Failed to bind local SSH tunnel port")
                .with_detail(e.to_string())
        })?;
        let local_port = listener
            .local_addr()
            .map_err(|e| AppError::internal(format!("Failed to read local tunnel address: {e}")))?
            .port();

        let tunnel_id = Uuid::new_v4().to_string();
        let handle = Arc::new(session);
        let cancel = CancellationToken::new();

        let accept_handle = Arc::clone(&handle);
        let accept_cancel = cancel.clone();
        let dst_host = target_host.to_string();
        let dst_port = target_port as u32;

        let accept_task = tokio::spawn(async move {
            loop {
                let accepted = tokio::select! {
                    res = listener.accept() => res,
                    _ = accept_cancel.cancelled() => break,
                };
                let Ok((mut tcp, peer_addr)) = accepted else {
                    break;
                };

                let ch_handle = Arc::clone(&accept_handle);
                let ch_cancel = accept_cancel.clone();
                let ch_host = dst_host.clone();

                tokio::spawn(async move {
                    let Ok(channel) = ch_handle
                        .channel_open_direct_tcpip(
                            ch_host,
                            dst_port,
                            "127.0.0.1",
                            peer_addr.port() as u32,
                        )
                        .await
                    else {
                        return;
                    };
                    let mut chan_stream = channel.into_stream();
                    tokio::select! {
                        _ = copy_bidirectional(&mut tcp, &mut chan_stream) => {}
                        _ = ch_cancel.cancelled() => {}
                    }
                });
            }
        });

        self.tunnels.write().await.insert(
            tunnel_id.clone(),
            ActiveTunnel {
                cancel,
                handle,
                accept_task,
            },
        );

        Ok(TunnelEndpoint {
            tunnel_id,
            local_host: "127.0.0.1".to_string(),
            local_port,
        })
    }

    async fn close_tunnel(&self, tunnel_id: &str) -> AppResult<()> {
        let removed = {
            let mut map = self.tunnels.write().await;
            map.remove(tunnel_id)
        };
        if let Some(entry) = removed {
            entry.cancel.cancel();
            entry.accept_task.abort();
            let _ = entry
                .handle
                .disconnect(Disconnect::ByApplication, "", "en")
                .await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_tilde_prefix() {
        let expanded = expand_tilde("~/.ssh/id_ed25519");
        let s = expanded.to_string_lossy();
        assert!(s.ends_with("id_ed25519"));
        let plain = expand_tilde("/demo/keys/id_ed25519");
        assert_eq!(plain, PathBuf::from("/demo/keys/id_ed25519"));
    }

    #[tokio::test]
    async fn validates_missing_host_and_close_noop() {
        let provider = RusshTunnelProvider::new();
        let cfg = SshTunnelConfig {
            enabled: true,
            host: "".to_string(),
            port: 22,
            username: "ops".to_string(),
            auth_type: SshAuthType::Password,
            private_key_path: None,
        };
        let err = provider
            .open_tunnel(&cfg, Some("pw"), "127.0.0.1", 3306)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Internal);

        // Closing non-existent tunnel is a safe no-op
        assert!(provider.close_tunnel("missing").await.is_ok());
    }
}
