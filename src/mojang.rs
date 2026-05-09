use crate::net::{download_batch, download_one, BatchProgress, DownloadJob};
use crate::paths::DataPaths;
use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

pub const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
pub const ASSETS_URL: &str = "https://resources.download.minecraft.net";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionManifest {
    pub latest: LatestVersions,
    pub versions: Vec<VersionEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    #[serde(rename = "releaseTime")]
    pub release_time: String,
    pub sha1: String,
}

pub async fn fetch_manifest(client: &Client) -> Result<VersionManifest> {
    let res = client
        .get(VERSION_MANIFEST_URL)
        .send()
        .await?
        .error_for_status()?
        .json::<VersionManifest>()
        .await?;
    Ok(res)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionDetails {
    pub id: String,
    #[serde(rename = "mainClass")]
    pub main_class: String,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub assets: Option<String>,
    #[serde(rename = "assetIndex")]
    pub asset_index: Option<AssetIndexInfo>,
    #[serde(rename = "minecraftArguments")]
    pub minecraft_arguments: Option<String>,
    pub arguments: Option<ModernArguments>,
    pub libraries: Vec<Library>,
    pub downloads: Option<VersionDownloads>,
    #[serde(rename = "javaVersion")]
    pub java_version: Option<JavaVersionInfo>,
    #[serde(rename = "inheritsFrom")]
    pub inherits_from: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetIndexInfo {
    pub id: String,
    pub sha1: String,
    pub size: u64,
    #[serde(rename = "totalSize")]
    pub total_size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModernArguments {
    #[serde(default)]
    pub game: Vec<serde_json::Value>,
    #[serde(default)]
    pub jvm: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Library {
    pub name: String,
    pub downloads: Option<LibraryDownloads>,
    pub url: Option<String>,
    pub natives: Option<HashMap<String, String>>,
    pub rules: Option<Vec<Rule>>,
    pub extract: Option<Extract>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryDownloads {
    pub artifact: Option<Artifact>,
    pub classifiers: Option<HashMap<String, Artifact>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Artifact {
    pub path: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub action: String,
    pub os: Option<RuleOs>,
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleOs {
    pub name: Option<String>,
    pub version: Option<String>,
    pub arch: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionDownloads {
    pub client: Option<Artifact>,
    pub server: Option<Artifact>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JavaVersionInfo {
    pub component: String,
    #[serde(rename = "majorVersion")]
    pub major_version: u32,
}

pub fn current_os() -> &'static str {
    if cfg!(target_os = "windows") { "windows" }
    else if cfg!(target_os = "macos") { "osx" }
    else { "linux" }
}

pub fn current_arch() -> &'static str {
    if cfg!(target_arch = "x86_64") { "x86_64" }
    else if cfg!(target_arch = "aarch64") { "aarch64" }
    else if cfg!(target_arch = "x86") { "x86" }
    else { "unknown" }
}

pub fn rules_allow(rules: &Option<Vec<Rule>>) -> bool {
    let Some(rules) = rules else { return true; };
    let mut allowed = false;
    for r in rules {
        let matches = match &r.os {
            Some(os) => {
                let n = os.name.as_deref().map(|n| n == current_os()).unwrap_or(true);
                let a = os.arch.as_deref().map(|a| a == current_arch()).unwrap_or(true);
                n && a
            }
            None => true,
        };
        if matches {
            allowed = r.action == "allow";
        }
    }
    allowed
}

pub fn library_artifact_path(lib: &Library) -> Option<(String, Option<String>, String)> {
    if let Some(dl) = &lib.downloads
        && let Some(a) = &dl.artifact
        && let Some(p) = &a.path {
            return Some((p.clone(), a.sha1.clone(), a.url.clone()));
        }
    None
}

pub fn library_native_classifier(lib: &Library) -> Option<&'static str> {
    let natives = lib.natives.as_ref()?;
    let key = current_os();
    let val = natives.get(key)?;
    if val.contains("${arch}") {
        let arch = if cfg!(target_pointer_width = "64") { "64" } else { "32" };
        let _patched = val.replace("${arch}", arch);
        match key {
            "linux" => Some("natives-linux"),
            "osx" => Some("natives-osx"),
            "windows" => Some("natives-windows"),
            _ => None,
        }
    } else {
        match val.as_str() {
            "natives-linux" => Some("natives-linux"),
            "natives-osx" | "natives-macos" => Some("natives-osx"),
            "natives-windows" => Some("natives-windows"),
            _ => None,
        }
    }
}

pub async fn fetch_version_details(
    client: &Client,
    paths: &DataPaths,
    entry: &VersionEntry,
) -> Result<VersionDetails> {
    let json_path = paths.version_json(&entry.id);
    download_one(
        client,
        &DownloadJob {
            url: entry.url.clone(),
            path: json_path.clone(),
            sha1: Some(entry.sha1.clone()),
            size: None,
        },
    )
    .await?;
    let s = tokio::fs::read_to_string(&json_path).await?;
    let v: VersionDetails = serde_json::from_str(&s)?;
    Ok(v)
}

pub async fn load_version_details_from_disk(paths: &DataPaths, id: &str) -> Result<VersionDetails> {
    let p = paths.version_json(id);
    let s = tokio::fs::read_to_string(&p).await
        .with_context(|| format!("reading {}", p.display()))?;
    Ok(serde_json::from_str(&s)?)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetIndex {
    pub objects: HashMap<String, AssetObject>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetObject {
    pub hash: String,
    pub size: u64,
}

pub async fn fetch_asset_index(
    client: &Client,
    paths: &DataPaths,
    info: &AssetIndexInfo,
) -> Result<AssetIndex> {
    let target = paths.assets_indexes().join(format!("{}.json", info.id));
    download_one(
        client,
        &DownloadJob {
            url: info.url.clone(),
            path: target.clone(),
            sha1: Some(info.sha1.clone()),
            size: Some(info.size),
        },
    )
    .await?;
    let s = tokio::fs::read_to_string(&target).await?;
    Ok(serde_json::from_str(&s)?)
}

pub fn asset_object_path(paths: &DataPaths, hash: &str) -> PathBuf {
    paths.assets_objects().join(&hash[..2]).join(hash)
}

pub fn asset_object_url(hash: &str) -> String {
    format!("{ASSETS_URL}/{}/{hash}", &hash[..2])
}

#[derive(Debug, Clone)]
pub struct InstallPlan {
    pub libraries: Vec<DownloadJob>,
    pub natives: Vec<(DownloadJob, Vec<String>)>,
    pub client_jar: DownloadJob,
    pub assets: Vec<DownloadJob>,
    pub asset_index_id: String,
    pub classpath: Vec<PathBuf>,
}

pub async fn build_install_plan(
    client: &Client,
    paths: &DataPaths,
    details: &VersionDetails,
) -> Result<InstallPlan> {
    let mut libraries = Vec::new();
    let mut natives = Vec::new();
    let mut classpath = Vec::new();

    for lib in &details.libraries {
        if !rules_allow(&lib.rules) { continue; }

        if let Some((rel_path, sha1, url)) = library_artifact_path(lib) {
            let local = paths.libraries().join(&rel_path);
            classpath.push(local.clone());
            libraries.push(DownloadJob {
                url,
                path: local,
                sha1,
                size: None,
            });
        }

        if let Some(classifier) = library_native_classifier(lib)
            && let Some(dl) = &lib.downloads
            && let Some(class_map) = &dl.classifiers
            && let Some(art) = class_map.get(classifier)
            && let Some(p) = &art.path
        {
            let local = paths.libraries().join(p);
            let exclude = lib.extract.as_ref().map(|e| e.exclude.clone()).unwrap_or_default();
            natives.push((
                DownloadJob {
                    url: art.url.clone(),
                    path: local,
                    sha1: art.sha1.clone(),
                    size: art.size,
                },
                exclude,
            ));
        }
    }

    let client_dl = details
        .downloads
        .as_ref()
        .and_then(|d| d.client.as_ref())
        .ok_or_else(|| anyhow!("version JSON missing downloads.client"))?;
    let client_jar_path = paths.version_jar(&details.id);
    let client_job = DownloadJob {
        url: client_dl.url.clone(),
        path: client_jar_path.clone(),
        sha1: client_dl.sha1.clone(),
        size: client_dl.size,
    };
    classpath.push(client_jar_path);

    let info = details
        .asset_index
        .as_ref()
        .ok_or_else(|| anyhow!("version JSON missing assetIndex"))?;
    let index = fetch_asset_index(client, paths, info).await?;

    let mut assets = Vec::with_capacity(index.objects.len());
    for obj in index.objects.values() {
        assets.push(DownloadJob {
            url: asset_object_url(&obj.hash),
            path: asset_object_path(paths, &obj.hash),
            sha1: Some(obj.hash.clone()),
            size: Some(obj.size),
        });
    }

    Ok(InstallPlan {
        libraries,
        natives,
        client_jar: client_job,
        assets,
        asset_index_id: info.id.clone(),
        classpath,
    })
}

pub async fn extract_natives(
    paths: &DataPaths,
    version_id: &str,
    natives: &[(DownloadJob, Vec<String>)],
) -> Result<PathBuf> {
    let dest = paths.natives_for(version_id);
    tokio::fs::create_dir_all(&dest).await?;
    for (job, exclude) in natives {
        let dest = dest.clone();
        let path = job.path.clone();
        let exclude = exclude.clone();
        tokio::task::spawn_blocking(move || -> Result<()> {
            let f = std::fs::File::open(&path)
                .with_context(|| format!("open natives {}", path.display()))?;
            let mut zip = zip::ZipArchive::new(f)?;
            'entry: for i in 0..zip.len() {
                let mut entry = zip.by_index(i)?;
                let name = entry.name().to_string();
                if entry.is_dir() { continue; }
                for ex in &exclude {
                    if name.starts_with(ex.trim_end_matches('/')) { continue 'entry; }
                }
                if name.starts_with("META-INF/") { continue; }
                let out = dest.join(&name);
                if let Some(parent) = out.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut out_file = std::fs::File::create(&out)?;
                std::io::copy(&mut entry, &mut out_file)?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755));
                }
            }
            Ok(())
        })
        .await??;
    }
    Ok(dest)
}

pub async fn run_install(
    client: Client,
    paths: DataPaths,
    details: VersionDetails,
    parallelism: usize,
    instance_name: String,
    progress_tx: tokio::sync::mpsc::UnboundedSender<crate::async_msg::AsyncMsg>,
) -> Result<()> {
    let plan = build_install_plan(&client, &paths, &details).await?;

    let mut all_jobs: Vec<DownloadJob> = plan.libraries.clone();
    all_jobs.extend(plan.natives.iter().map(|(j, _)| j.clone()));
    all_jobs.push(plan.client_jar.clone());

    let inst = instance_name.clone();
    let tx = progress_tx.clone();
    download_batch(
        client.clone(),
        all_jobs,
        parallelism,
        format!("Downloading libraries for {}", details.id),
        move |p: BatchProgress| {
            let _ = tx.send(crate::async_msg::AsyncMsg::InstallProgress {
                instance: inst.clone(),
                stage: p.stage,
                done: p.done,
                total: p.total,
            });
        },
    )
    .await?;

    extract_natives(&paths, &details.id, &plan.natives).await?;

    let inst = instance_name.clone();
    let tx = progress_tx.clone();
    download_batch(
        client,
        plan.assets,
        parallelism,
        format!("Downloading assets for {}", details.id),
        move |p: BatchProgress| {
            let _ = tx.send(crate::async_msg::AsyncMsg::InstallProgress {
                instance: inst.clone(),
                stage: p.stage,
                done: p.done,
                total: p.total,
            });
        },
    )
    .await?;

    Ok(())
}

pub fn merge_inherited(child: VersionDetails, parent: VersionDetails) -> VersionDetails {
    let mut libs = parent.libraries;
    libs.extend(child.libraries);
    VersionDetails {
        id: child.id,
        main_class: child.main_class,
        kind: child.kind.or(parent.kind),
        assets: child.assets.or(parent.assets),
        asset_index: child.asset_index.or(parent.asset_index),
        minecraft_arguments: child.minecraft_arguments.or(parent.minecraft_arguments),
        arguments: match (child.arguments, parent.arguments) {
            (Some(c), Some(p)) => {
                let mut game = p.game; game.extend(c.game);
                let mut jvm = p.jvm; jvm.extend(c.jvm);
                Some(ModernArguments { game, jvm })
            }
            (Some(c), None) => Some(c),
            (None, p) => p,
        },
        libraries: libs,
        downloads: child.downloads.or(parent.downloads),
        java_version: child.java_version.or(parent.java_version),
        inherits_from: None,
    }
}
