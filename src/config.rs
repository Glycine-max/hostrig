use crate::paths::DataPaths;
use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub default_ram_min_mb: u32,
    pub default_ram_max_mb: u32,
    pub default_jvm_args: Vec<String>,
    pub use_keyring: bool,
    pub default_java_path: Option<String>,
    pub launch_show_logs: bool,
    pub concurrent_downloads: usize,
    pub ms_client_id: String,
    pub curseforge_api_key: Option<String>,
    pub default_modloader: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            default_ram_min_mb: 512,
            default_ram_max_mb: 4096,
            default_jvm_args: vec![
                "-XX:+UnlockExperimentalVMOptions".into(),
                "-XX:+UseG1GC".into(),
                "-XX:G1NewSizePercent=20".into(),
                "-XX:G1ReservePercent=20".into(),
                "-XX:MaxGCPauseMillis=50".into(),
                "-XX:G1HeapRegionSize=32M".into(),
            ],
            use_keyring: true,
            default_java_path: None,
            launch_show_logs: true,
            concurrent_downloads: 16,
            ms_client_id: String::new(),
            curseforge_api_key: None,
            default_modloader: "fabric".into(),
        }
    }
}

impl Config {
    pub fn load(p: &DataPaths) -> Result<Self> {
        if !p.config.exists() {
            let cfg = Config::default();
            cfg.save(p)?;
            return Ok(cfg);
        }
        let s = std::fs::read_to_string(&p.config)?;
        Ok(toml::from_str(&s)?)
    }
    pub fn save(&self, p: &DataPaths) -> Result<()> {
        std::fs::write(&p.config, toml::to_string_pretty(self)?)?;
        Ok(())
    }
}
