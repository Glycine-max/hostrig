use crate::paths::DataPaths;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ModLoader {
    #[default]
    Vanilla,
    Fabric,
    Quilt,
    NeoForge,
    Forge,
}

impl ModLoader {
    pub fn label(&self) -> &'static str {
        match self {
            ModLoader::Vanilla => "Vanilla",
            ModLoader::Fabric => "Fabric",
            ModLoader::Quilt => "Quilt",
            ModLoader::NeoForge => "NeoForge",
            ModLoader::Forge => "Forge",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Instance {
    pub name: String,
    pub minecraft_version: String,
    pub loader: ModLoader,
    pub loader_version: Option<String>,
    pub launch_version_id: Option<String>,
    pub ram_min_mb: u32,
    pub ram_max_mb: u32,
    pub custom_jvm_args: Vec<String>,
    pub java_path: Option<String>,
    pub last_played: Option<String>,
    pub created_at: String,
    pub icon: Option<String>,
    pub modpack_source: Option<String>,
}

impl Default for Instance {
    fn default() -> Self {
        Self {
            name: String::new(),
            minecraft_version: String::new(),
            loader: ModLoader::Vanilla,
            loader_version: None,
            launch_version_id: None,
            ram_min_mb: 512,
            ram_max_mb: 4096,
            custom_jvm_args: vec![],
            java_path: None,
            last_played: None,
            created_at: chrono::Utc::now().to_rfc3339(),
            icon: None,
            modpack_source: None,
        }
    }
}

impl Instance {
    pub fn dir(&self, paths: &DataPaths) -> PathBuf {
        paths.instance_dir(&self.name)
    }
    pub fn game_dir(&self, paths: &DataPaths) -> PathBuf {
        self.dir(paths).join("minecraft")
    }
    pub fn manifest_path(&self, paths: &DataPaths) -> PathBuf {
        self.dir(paths).join("instance.toml")
    }
    pub fn launch_id(&self) -> &str {
        self.launch_version_id.as_deref().unwrap_or(&self.minecraft_version)
    }
}

pub fn save(instance: &Instance, paths: &DataPaths) -> Result<()> {
    let dir = instance.dir(paths);
    std::fs::create_dir_all(&dir)?;
    std::fs::create_dir_all(instance.game_dir(paths))?;
    std::fs::create_dir_all(dir.join("minecraft/mods"))?;
    std::fs::create_dir_all(dir.join("minecraft/saves"))?;
    std::fs::create_dir_all(dir.join("minecraft/resourcepacks"))?;
    std::fs::create_dir_all(dir.join("minecraft/shaderpacks"))?;
    std::fs::create_dir_all(dir.join("minecraft/config"))?;
    let s = toml::to_string_pretty(instance)?;
    std::fs::write(instance.manifest_path(paths), s)?;
    Ok(())
}

pub fn load(paths: &DataPaths, name: &str) -> Result<Instance> {
    let p = paths.instance_dir(name).join("instance.toml");
    let s = std::fs::read_to_string(&p).with_context(|| format!("reading {}", p.display()))?;
    Ok(toml::from_str(&s)?)
}

pub fn list(paths: &DataPaths) -> Result<Vec<Instance>> {
    let mut out = Vec::new();
    let rd = match std::fs::read_dir(&paths.instances) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e.into()),
    };
    for e in rd.flatten() {
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) { continue; }
        let name = e.file_name();
        let name = name.to_string_lossy();
        if let Ok(inst) = load(paths, &name) {
            out.push(inst);
        }
    }
    out.sort_by(|a, b| {
        b.last_played.as_deref().unwrap_or("").cmp(a.last_played.as_deref().unwrap_or(""))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(out)
}

pub fn delete(paths: &DataPaths, name: &str) -> Result<()> {
    let dir = paths.instance_dir(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    Ok(())
}

pub fn rename(paths: &DataPaths, old_name: &str, new_name: &str) -> Result<()> {
    let new_name = sanitize(new_name);
    if old_name == new_name { return Ok(()); }
    let old_dir = paths.instance_dir(old_name);
    let new_dir = paths.instance_dir(&new_name);
    if new_dir.exists() {
        return Err(anyhow!("instance {new_name:?} already exists"));
    }
    std::fs::rename(&old_dir, &new_dir)?;
    let mut inst = load(paths, &new_name)?;
    inst.name = new_name;
    save(&inst, paths)?;
    Ok(())
}

pub fn duplicate(paths: &DataPaths, name: &str, new_name: &str) -> Result<()> {
    let new_name = sanitize(new_name);
    let src = paths.instance_dir(name);
    let dst = paths.instance_dir(&new_name);
    if dst.exists() {
        return Err(anyhow!("instance {new_name:?} already exists"));
    }
    copy_dir_recursive(&src, &dst)?;
    let mut inst = load(paths, &new_name)?;
    inst.name = new_name;
    inst.created_at = chrono::Utc::now().to_rfc3339();
    inst.last_played = None;
    save(&inst, paths)?;
    Ok(())
}

pub fn sanitize(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' || c == '.' { c } else { '_' })
        .collect();
    let trimmed = cleaned.trim().to_string();
    if trimmed.is_empty() { "instance".to_string() } else { trimmed }
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let e = entry?;
        let from = e.path();
        let to = dst.join(e.file_name());
        let ft = e.file_type()?;
        if ft.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

pub fn list_mods(instance: &Instance, paths: &DataPaths) -> Vec<ModEntry> {
    let mods_dir = instance.game_dir(paths).join("mods");
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(&mods_dir) else { return out; };
    for e in rd.flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        let enabled = name.ends_with(".jar");
        if !enabled && !name.ends_with(".jar.disabled") { continue; }
        out.push(ModEntry { path, name, enabled });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[derive(Debug, Clone)]
pub struct ModEntry {
    pub path: PathBuf,
    pub name: String,
    pub enabled: bool,
}

pub fn toggle_mod(entry: &ModEntry) -> Result<PathBuf> {
    let new_path = if entry.enabled {
        entry.path.with_extension("jar.disabled")
    } else {
        let s = entry.path.to_string_lossy();
        let s = s.trim_end_matches(".disabled").to_string();
        PathBuf::from(s)
    };
    std::fs::rename(&entry.path, &new_path)?;
    Ok(new_path)
}

pub fn delete_mod(entry: &ModEntry) -> Result<()> {
    std::fs::remove_file(&entry.path)?;
    Ok(())
}
