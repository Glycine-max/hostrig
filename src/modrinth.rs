use crate::async_msg::AsyncMsg;
use crate::instance::Instance;
use crate::net::{download_batch, download_one, BatchProgress, DownloadJob};
use crate::paths::DataPaths;
use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokio::sync::mpsc::UnboundedSender;

const API: &str = "https://api.modrinth.com/v2";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectType {
    Mod,
    Modpack,
    ResourcePack,
    Shader,
}

impl ProjectType {
    fn as_facet(self) -> &'static str {
        match self {
            ProjectType::Mod => "project_type:mod",
            ProjectType::Modpack => "project_type:modpack",
            ProjectType::ResourcePack => "project_type:resourcepack",
            ProjectType::Shader => "project_type:shader",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthSearch {
    pub hits: Vec<ModrinthHit>,
    #[serde(default)]
    pub total_hits: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
    pub project_type: String,
    #[serde(default)]
    pub versions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthVersion {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    pub files: Vec<ModrinthFile>,
    #[serde(default)]
    pub dependencies: Vec<ModrinthDependency>,
    #[serde(default)]
    pub date_published: Option<String>,
    #[serde(default)]
    pub version_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthFile {
    pub url: String,
    pub filename: String,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub hashes: ModrinthHashes,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModrinthHashes {
    pub sha1: Option<String>,
    pub sha512: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthDependency {
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub dependency_type: String,
}

pub async fn search(
    client: &Client,
    query: &str,
    project_type: ProjectType,
    loader: Option<&str>,
    game_version: Option<&str>,
    limit: u32,
) -> Result<Vec<ModrinthHit>> {
    let mut facets: Vec<Vec<String>> = vec![vec![project_type.as_facet().to_string()]];
    if let Some(l) = loader { facets.push(vec![format!("categories:{l}")]); }
    if let Some(g) = game_version { facets.push(vec![format!("versions:{g}")]); }
    let facets_json = serde_json::to_string(&facets)?;

    let url = format!("{API}/search");
    let resp = client
        .get(&url)
        .query(&[
            ("query", query),
            ("limit", &limit.to_string()),
            ("facets", &facets_json),
        ])
        .send()
        .await?
        .error_for_status()?
        .json::<ModrinthSearch>()
        .await?;
    Ok(resp.hits)
}

pub async fn list_versions(
    client: &Client,
    project_id: &str,
    loader: Option<&str>,
    game_version: Option<&str>,
) -> Result<Vec<ModrinthVersion>> {
    let url = format!("{API}/project/{project_id}/version");
    let mut q: Vec<(&str, String)> = Vec::new();
    if let Some(l) = loader { q.push(("loaders", format!("[\"{l}\"]"))); }
    if let Some(g) = game_version { q.push(("game_versions", format!("[\"{g}\"]"))); }
    let resp = client
        .get(&url)
        .query(&q)
        .send()
        .await?
        .error_for_status()?
        .json::<Vec<ModrinthVersion>>()
        .await?;
    Ok(resp)
}

pub async fn install_mod(
    client: Client,
    paths: DataPaths,
    instance: Instance,
    version: ModrinthVersion,
    progress_tx: UnboundedSender<AsyncMsg>,
) -> Result<String> {
    let primary = version.files.iter().find(|f| f.primary)
        .or_else(|| version.files.first())
        .ok_or_else(|| anyhow!("no files in Modrinth version {}", version.id))?;

    let mods_dir = instance.game_dir(&paths).join("mods");
    tokio::fs::create_dir_all(&mods_dir).await?;
    let target = mods_dir.join(&primary.filename);

    let job = DownloadJob {
        url: primary.url.clone(),
        path: target.clone(),
        sha1: primary.hashes.sha1.clone(),
        size: primary.size,
    };

    let inst_name = instance.name.clone();
    let tx = progress_tx.clone();
    let _ = tx.send(AsyncMsg::InstallProgress {
        instance: inst_name.clone(),
        stage: format!("Downloading {}", primary.filename),
        done: 0,
        total: 1,
    });
    download_one(&client, &job).await?;
    let _ = tx.send(AsyncMsg::InstallProgress {
        instance: inst_name,
        stage: format!("Downloaded {}", primary.filename),
        done: 1,
        total: 1,
    });
    Ok(primary.filename.clone())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MrPackIndex {
    #[serde(rename = "formatVersion")]
    pub format_version: u32,
    pub name: String,
    #[serde(rename = "versionId")]
    pub version_id: String,
    #[serde(default)]
    pub summary: Option<String>,
    pub files: Vec<MrPackFile>,
    pub dependencies: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MrPackFile {
    pub path: String,
    pub hashes: ModrinthHashes,
    pub downloads: Vec<String>,
    #[serde(rename = "fileSize")]
    pub file_size: Option<u64>,
    #[serde(default)]
    pub env: Option<MrPackEnv>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MrPackEnv {
    #[serde(default)]
    pub client: Option<String>,
    #[serde(default)]
    pub server: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ModpackInfo {
    pub mc_version: String,
    pub fabric_loader: Option<String>,
    pub neoforge_loader: Option<String>,
    pub forge_loader: Option<String>,
    pub quilt_loader: Option<String>,
    pub name: String,
}

pub async fn install_modpack(
    client: Client,
    paths: DataPaths,
    instance_name: String,
    pack_url: String,
    parallelism: usize,
    progress_tx: UnboundedSender<AsyncMsg>,
) -> Result<ModpackInfo> {
    let cache_dir = paths.cache.join("modpacks");
    tokio::fs::create_dir_all(&cache_dir).await?;
    let pack_path = cache_dir.join(format!("{}.mrpack", uuid::Uuid::new_v4()));
    download_one(
        &client,
        &DownloadJob { url: pack_url.clone(), path: pack_path.clone(), sha1: None, size: None },
    )
    .await?;

    let extract_root = cache_dir.join(format!("extract-{}", uuid::Uuid::new_v4()));
    let pack_path_for_blocking = pack_path.clone();
    let extract_root_for_blocking = extract_root.clone();
    let (index, overrides_dirs) = tokio::task::spawn_blocking(move || -> Result<(MrPackIndex, Vec<PathBuf>)> {
        let f = std::fs::File::open(&pack_path_for_blocking)?;
        let mut zip = zip::ZipArchive::new(f)?;
        std::fs::create_dir_all(&extract_root_for_blocking)?;
        let mut index: Option<MrPackIndex> = None;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let name = entry.name().to_string();
            if entry.is_dir() { continue; }
            let safe_name = name.trim_start_matches('/').replace("..", "_");
            let out = extract_root_for_blocking.join(&safe_name);
            if let Some(p) = out.parent() { std::fs::create_dir_all(p)?; }
            let mut out_f = std::fs::File::create(&out)?;
            std::io::copy(&mut entry, &mut out_f)?;
            if name == "modrinth.index.json" {
                let s = std::fs::read_to_string(&out)?;
                index = Some(serde_json::from_str(&s)?);
            }
        }
        let mut dirs = Vec::new();
        for d in ["overrides", "client-overrides"] {
            let p = extract_root_for_blocking.join(d);
            if p.exists() { dirs.push(p); }
        }
        let index = index.ok_or_else(|| anyhow!("modrinth.index.json missing from .mrpack"))?;
        Ok((index, dirs))
    })
    .await??;

    let _ = progress_tx.send(AsyncMsg::ModpackInstallProgress {
        instance: instance_name.clone(),
        stage: format!("Extracted {}", index.name),
        done: 0,
        total: 0,
    });

    let game_dir = paths.instance_dir(&instance_name).join("minecraft");
    tokio::fs::create_dir_all(&game_dir).await?;

    let mut jobs: Vec<DownloadJob> = Vec::new();
    let mut skipped: u64 = 0;
    for f in &index.files {
        if let Some(env) = &f.env
            && let Some(c) = &env.client
            && c == "unsupported"
        {
            skipped += 1;
            continue;
        }
        let url = f.downloads.first().cloned().ok_or_else(|| anyhow!("no download for {}", f.path))?;
        let safe_path = f.path.trim_start_matches('/').replace("..", "_");
        let target = game_dir.join(safe_path);
        jobs.push(DownloadJob {
            url,
            path: target,
            sha1: f.hashes.sha1.clone(),
            size: f.file_size,
        });
    }

    if skipped > 0 {
        let _ = progress_tx.send(AsyncMsg::ModpackInstallProgress {
            instance: instance_name.clone(),
            stage: format!("Skipped {skipped} client-unsupported file(s)"),
            done: 0,
            total: jobs.len() as u64,
        });
    }

    let inst = instance_name.clone();
    let tx = progress_tx.clone();
    download_batch(
        client,
        jobs,
        parallelism,
        format!("Downloading modpack files for {inst}"),
        move |p: BatchProgress| {
            let _ = tx.send(AsyncMsg::ModpackInstallProgress {
                instance: inst.clone(),
                stage: p.stage,
                done: p.done,
                total: p.total,
            });
        },
    )
    .await?;

    for d in &overrides_dirs {
        copy_overrides_into(d, &game_dir).context("copying overrides")?;
    }

    let _ = tokio::fs::remove_dir_all(&extract_root).await;
    let _ = tokio::fs::remove_file(&pack_path).await;

    let mc = index.dependencies.get("minecraft").cloned()
        .ok_or_else(|| anyhow!("modpack does not declare a Minecraft version"))?;

    Ok(ModpackInfo {
        mc_version: mc,
        fabric_loader: index.dependencies.get("fabric-loader").cloned(),
        neoforge_loader: index.dependencies.get("neoforge").cloned(),
        forge_loader: index.dependencies.get("forge").cloned(),
        quilt_loader: index.dependencies.get("quilt-loader").cloned(),
        name: index.name,
    })
}

fn copy_overrides_into(src: &PathBuf, dst: &PathBuf) -> Result<()> {
    for entry in std::fs::read_dir(src)? {
        let e = entry?;
        let from = e.path();
        let to = dst.join(e.file_name());
        let ft = e.file_type()?;
        if ft.is_dir() {
            std::fs::create_dir_all(&to)?;
            copy_overrides_into(&from, &to)?;
        } else {
            if let Some(p) = to.parent() { std::fs::create_dir_all(p)?; }
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}
