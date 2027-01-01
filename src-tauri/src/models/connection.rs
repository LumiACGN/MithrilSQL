use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineQuoteStyle {
    Backtick,
    DoubleQuote,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EngineType {
    Mysql,
    Clickhouse,
    Duckdb,
}

impl EngineType {
    /// True for local embedded engines (no network host, port, password, or SSH tunnel).
    pub fn is_embedded(self) -> bool {
        matches!(self, EngineType::Duckdb)
    }

    pub fn supports_ssh_tunnel(self) -> bool {
        !self.is_embedded()
    }

    pub fn quote_style(self) -> EngineQuoteStyle {
        match self {
            EngineType::Duckdb => EngineQuoteStyle::DoubleQuote,
            EngineType::Mysql | EngineType::Clickhouse => EngineQuoteStyle::Backtick,
        }
    }

    /// MySQL and ClickHouse interpret backslash escapes inside single-quoted string literals;
    /// DuckDB / ANSI SQL treats backslashes literally.
    pub fn backslash_escapes_strings(self) -> bool {
        matches!(self, EngineType::Mysql | EngineType::Clickhouse)
    }

    pub fn escape_ident(self, ident: &str) -> String {
        match self.quote_style() {
            EngineQuoteStyle::Backtick => format!("`{}`", ident.replace('`', "``")),
            EngineQuoteStyle::DoubleQuote => format!("\"{}\"", ident.replace('"', "\"\"")),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EnvTag {
    Prod,
    Staging,
    Bi,
    Test,
    Dev,
    Local,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SshAuthType {
    Password,
    PrivateKey,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshTunnelConfig {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub auth_type: SshAuthType,
    pub private_key_path: Option<String>,
}

/// Public connection metadata returned to the frontend. Never contains secrets.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionConfig {
    pub id: String,
    pub name: String,
    pub engine: EngineType,
    pub env: EnvTag,
    pub color: Option<String>,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub default_database: Option<String>,
    pub use_tls: bool,
    pub has_password: bool,
    pub ssh: Option<SshTunnelConfig>,
    pub read_only_guard: bool,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveConnectionRequest {
    pub id: Option<String>,
    pub name: String,
    pub engine: EngineType,
    pub env: EnvTag,
    pub color: Option<String>,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: Option<String>,
    pub default_database: Option<String>,
    pub use_tls: bool,
    pub ssh: Option<SshTunnelConfig>,
    pub ssh_secret: Option<String>,
    pub read_only_guard: bool,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionTestResult {
    pub ok: bool,
    pub latency_ms: u64,
    pub server_version: Option<String>,
    pub message: String,
}
