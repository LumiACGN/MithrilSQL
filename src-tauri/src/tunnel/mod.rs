pub mod ssh;

use async_trait::async_trait;

use crate::error::AppResult;
use crate::models::SshTunnelConfig;

pub use ssh::RusshTunnelProvider;

/// Local endpoint exposed by an active SSH tunnel forwarder.
#[derive(Debug, Clone)]
pub struct TunnelEndpoint {
    pub tunnel_id: String,
    pub local_host: String,
    pub local_port: u16,
}

/// Port-forwarding abstraction implemented by `RusshTunnelProvider` without
/// coupling MySQL or ClickHouse engine logic to SSH transport details.
#[async_trait]
pub trait TunnelProvider: Send + Sync {
    async fn open_tunnel(
        &self,
        config: &SshTunnelConfig,
        secret: Option<&str>,
        target_host: &str,
        target_port: u16,
    ) -> AppResult<TunnelEndpoint>;

    async fn close_tunnel(&self, tunnel_id: &str) -> AppResult<()>;
}
