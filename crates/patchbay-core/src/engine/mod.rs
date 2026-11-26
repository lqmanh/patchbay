pub mod singbox;

use std::path::{Path, PathBuf};

use crate::config::{DirectDns, Mode};
use crate::domains::DomainRule;
use crate::servers::Protocol;

#[derive(Debug, Clone, PartialEq)]
pub struct EngineOptions {
    pub socks_port: u16,
    pub mode: Mode,
    pub direct_dns: DirectDns,
    pub domains: Vec<DomainRule>,
}

pub trait TunnelEngine {
    fn id(&self) -> &'static str;
    fn resolve_binary(&self) -> Option<PathBuf>;

    /// Writes engine files needed by the generated config, such as seed rule
    /// sets. Runs before every config render.
    fn prepare_files(&self, _cache_dir: &Path) -> anyhow::Result<()> {
        Ok(())
    }

    fn render_config(
        &self,
        protocol: Protocol,
        server_conf: &str,
        profile: &Path,
        options: &EngineOptions,
        cache_dir: &Path,
    ) -> anyhow::Result<String>;
    fn run_args(&self, config_path: &Path) -> Vec<String>;

    fn check_binary(&self, binary: &Path) -> anyhow::Result<()>;
}

pub fn require_binary(engine: &impl TunnelEngine) -> anyhow::Result<PathBuf> {
    engine.resolve_binary().ok_or_else(|| {
        anyhow::anyhow!(
            "{} binary not found; install it with `brew install {}`",
            engine.id(),
            engine.id()
        )
    })
}
