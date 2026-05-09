use crate::async_msg::AsyncMsg;
use crate::mojang::{merge_inherited, run_install, VersionDetails};
use crate::net::{download_batch, BatchProgress, DownloadJob};
use crate::paths::DataPaths;
use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;

const META_BASE: &str = "https://meta.fabricmc.net/v2";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FabricLoaderEntry {
    pub loader: FabricLoaderInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FabricLoaderInfo {
    pub version: String,
    pub stable: bool,
}

pub async fn list_loader_versions(client: &Client, mc_version: &str) -> Result<Vec<FabricLoaderEntry>> {
    let url = format!("{META_BASE}/versions/loader/{mc_version}");
    let v: Vec<FabricLoaderEntry> = client.get(&url).send().await?.error_for_status()?.json().await?;
    Ok(v)
}

pub async fn fetch_profile_json(
    client: &Client,
    paths: &DataPaths,
    mc_version: &str,
    loader_version: &str,
) -> Result<(String, VersionDetails)> {
    let url = format!("{META_BASE}/versions/loader/{mc_version}/{loader_version}/profile/json");
    let bytes = client.get(&url).send().await?.error_for_status()?.bytes().await?;
    let value: serde_json::Value = serde_json::from_slice(&bytes)?;
    let id = value
        .get("id")
        .and_then(|v| v.as_str())
        .map(String::from)
        .ok_or_else(|| anyhow!("Fabric profile JSON has no id"))?;
    let target = paths.version_json(&id);
    if let Some(parent) = target.parent() { tokio::fs::create_dir_all(parent).await?; }
    tokio::fs::write(&target, &bytes).await.context("writing Fabric profile json")?;
    let details: VersionDetails = serde_json::from_value(value)?;
    Ok((id, details))
}

pub async fn install_fabric_for_instance(
    client: Client,
    paths: DataPaths,
    parallelism: usize,
    instance_name: String,
    mc_version: String,
    loader_version: String,
    progress_tx: UnboundedSender<AsyncMsg>,
) -> Result<String> {
    let (fabric_id, fabric_details) = fetch_profile_json(&client, &paths, &mc_version, &loader_version).await?;

    let parent_id = fabric_details.inherits_from.clone().unwrap_or(mc_version.clone());
    let parent_json_path = paths.version_json(&parent_id);
    if !parent_json_path.exists() {
        return Err(anyhow!(
            "vanilla {parent_id} not installed yet — install vanilla first, then re-add Fabric"
        ));
    }
    let parent: VersionDetails = serde_json::from_str(&tokio::fs::read_to_string(&parent_json_path).await?)?;
    let merged = merge_inherited(fabric_details, parent);

    run_install(
        client.clone(),
        paths.clone(),
        merged,
        parallelism,
        instance_name.clone(),
        progress_tx.clone(),
    )
    .await?;

    Ok(fabric_id)
}

pub async fn install_fabric_libraries_only(
    client: Client,
    paths: DataPaths,
    parallelism: usize,
    instance_name: String,
    fabric_details: VersionDetails,
    progress_tx: UnboundedSender<AsyncMsg>,
) -> Result<()> {
    let mut jobs: Vec<DownloadJob> = Vec::new();
    for lib in &fabric_details.libraries {
        if !crate::mojang::rules_allow(&lib.rules) { continue; }
        if let Some((rel, sha1, url)) = crate::mojang::library_artifact_path(lib) {
            jobs.push(DownloadJob {
                url,
                path: paths.libraries().join(rel),
                sha1,
                size: None,
            });
        } else if let Some(url) = lib.url.as_deref() {
            let rel = crate::fabric::maven_path_from_name(&lib.name);
            let full_url = format!("{}{}", url.trim_end_matches('/'), rel);
            jobs.push(DownloadJob {
                url: full_url,
                path: paths.libraries().join(rel.trim_start_matches('/')),
                sha1: None,
                size: None,
            });
        }
    }

    let inst = instance_name.clone();
    let tx = progress_tx.clone();
    download_batch(
        client,
        jobs,
        parallelism,
        format!("Downloading Fabric libraries for {inst}"),
        move |p: BatchProgress| {
            let _ = tx.send(AsyncMsg::InstallProgress {
                instance: inst.clone(),
                stage: p.stage,
                done: p.done,
                total: p.total,
            });
        },
    )
    .await
}

pub fn maven_path_from_name(name: &str) -> String {
    let mut parts = name.splitn(3, ':');
    let group = parts.next().unwrap_or("").replace('.', "/");
    let artifact = parts.next().unwrap_or("");
    let version_and_classifier = parts.next().unwrap_or("");
    let mut vc = version_and_classifier.splitn(2, ':');
    let version = vc.next().unwrap_or("");
    let classifier = vc.next();
    let suffix = match classifier {
        Some(c) => format!("-{c}"),
        None => String::new(),
    };
    format!("/{group}/{artifact}/{version}/{artifact}-{version}{suffix}.jar")
}

pub fn fabric_version_id(mc: &str, loader: &str) -> String {
    format!("fabric-loader-{loader}-{mc}")
}
