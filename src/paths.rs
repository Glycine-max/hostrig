use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct DataPaths {
    pub root: PathBuf,
    pub config: PathBuf,
    pub accounts: PathBuf,
    pub instances: PathBuf,
    pub cache: PathBuf,
    pub logs: PathBuf,
    pub portable: bool,
}

impl DataPaths {
    pub fn instance_dir(&self, name: &str) -> PathBuf {
        self.instances.join(name)
    }
    pub fn libraries(&self) -> PathBuf { self.cache.join("libraries") }
    pub fn assets_objects(&self) -> PathBuf { self.cache.join("assets/objects") }
    pub fn assets_indexes(&self) -> PathBuf { self.cache.join("assets/indexes") }
    pub fn versions(&self) -> PathBuf { self.cache.join("versions") }
    pub fn natives_for(&self, version: &str) -> PathBuf { self.cache.join("natives").join(version) }
    pub fn version_json(&self, id: &str) -> PathBuf { self.versions().join(id).join(format!("{id}.json")) }
    pub fn version_jar(&self, id: &str) -> PathBuf { self.versions().join(id).join(format!("{id}.jar")) }
}

pub fn resolve() -> Result<DataPaths> {
    if let Ok(env) = std::env::var("HOSTRIG_DATA_DIR") {
        let root = PathBuf::from(env);
        return Ok(build(root, true));
    }

    let exe = std::env::current_exe().context("locating executable")?;
    let exe_dir = exe.canonicalize().unwrap_or(exe).parent().map(|p| p.to_path_buf());

    if let Some(d) = exe_dir
        && writable(&d)
    {
        return Ok(build(d, true));
    }

    let local = dirs::data_dir()
        .context("no XDG data dir")?
        .join("hostrig");
    Ok(build(local, false))
}

fn build(root: PathBuf, portable: bool) -> DataPaths {
    DataPaths {
        config: root.join("config.toml"),
        accounts: root.join("accounts.toml"),
        instances: root.join("instances"),
        cache: root.join("cache"),
        logs: root.join("logs"),
        root,
        portable,
    }
}

pub fn ensure_layout(p: &DataPaths) -> Result<()> {
    std::fs::create_dir_all(&p.root)?;
    std::fs::create_dir_all(&p.instances)?;
    std::fs::create_dir_all(p.libraries())?;
    std::fs::create_dir_all(p.assets_objects())?;
    std::fs::create_dir_all(p.assets_indexes())?;
    std::fs::create_dir_all(p.versions())?;
    std::fs::create_dir_all(p.cache.join("natives"))?;
    std::fs::create_dir_all(&p.logs)?;
    Ok(())
}

fn writable(p: &Path) -> bool {
    let probe = p.join(".hostrig-write-probe");
    if std::fs::write(&probe, b"x").is_ok() {
        let _ = std::fs::remove_file(&probe);
        true
    } else {
        false
    }
}
