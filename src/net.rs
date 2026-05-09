use anyhow::{anyhow, Context, Result};
use futures::stream::{FuturesUnordered, StreamExt};
use reqwest::Client;
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, Semaphore};

pub fn user_agent() -> String {
    format!("hostrig/{} (https://github.com/local/hostrig)", env!("CARGO_PKG_VERSION"))
}

pub fn build_client() -> Client {
    Client::builder()
        .user_agent(user_agent())
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .expect("reqwest client build")
}

#[derive(Debug, Clone)]
pub struct DownloadJob {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

pub async fn download_one(client: &Client, job: &DownloadJob) -> Result<()> {
    if let Some(want) = &job.sha1
        && job.path.exists()
    {
        let sentinel = sentinel_path(&job.path);
        if let Ok(stamp) = tokio::fs::read_to_string(&sentinel).await
            && stamp.trim().eq_ignore_ascii_case(want)
        {
            return Ok(());
        }
        if file_sha1_matches(&job.path, want).await? {
            let _ = write_sentinel(&sentinel, want).await;
            return Ok(());
        }
    } else if job.sha1.is_none() && job.path.exists() {
        return Ok(());
    }

    if let Some(parent) = job.path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let tmp = job.path.with_extension("hostrig-part");
    let mut response = client
        .get(&job.url)
        .send()
        .await
        .with_context(|| format!("GET {}", job.url))?
        .error_for_status()
        .with_context(|| format!("HTTP error for {}", job.url))?;

    let mut file = tokio::fs::File::create(&tmp).await?;
    let mut hasher = job.sha1.as_ref().map(|_| Sha1::new());
    while let Some(chunk) = response.chunk().await? {
        if let Some(h) = hasher.as_mut() { h.update(&chunk); }
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    drop(file);

    if let (Some(want), Some(h)) = (&job.sha1, hasher) {
        let got = hex::encode(h.finalize());
        if &got != want {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(anyhow!("sha1 mismatch for {}: expected {want}, got {got}", job.url));
        }
    }

    tokio::fs::rename(&tmp, &job.path).await?;
    if let Some(want) = &job.sha1 {
        let _ = write_sentinel(&sentinel_path(&job.path), want).await;
    }
    Ok(())
}

fn sentinel_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(".verified");
    PathBuf::from(s)
}

async fn write_sentinel(path: &Path, sha1: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(path, sha1.to_lowercase()).await?;
    Ok(())
}

pub async fn file_sha1_matches(path: &Path, expected: &str) -> Result<bool> {
    let bytes = tokio::fs::read(path).await?;
    let mut h = Sha1::new();
    h.update(&bytes);
    Ok(hex::encode(h.finalize()) == expected.to_lowercase())
}

#[derive(Debug, Clone)]
pub struct BatchProgress {
    pub stage: String,
    pub done: u64,
    pub total: u64,
}

pub async fn download_batch<F>(
    client: Client,
    jobs: Vec<DownloadJob>,
    parallelism: usize,
    stage: String,
    mut on_progress: F,
) -> Result<()>
where
    F: FnMut(BatchProgress),
{
    let total = jobs.len() as u64;
    let sem = Arc::new(Semaphore::new(parallelism.max(1)));
    let (tx, mut rx) = mpsc::channel::<Result<()>>(parallelism * 2);

    on_progress(BatchProgress { stage: stage.clone(), done: 0, total });

    let mut futs = FuturesUnordered::new();
    for job in jobs {
        let permit = sem.clone().acquire_owned().await.unwrap();
        let client = client.clone();
        let tx = tx.clone();
        futs.push(tokio::spawn(async move {
            let res = download_one(&client, &job).await;
            drop(permit);
            let _ = tx.send(res).await;
        }));
    }
    drop(tx);

    let mut done = 0u64;
    let mut first_err: Option<anyhow::Error> = None;
    while let Some(msg) = rx.recv().await {
        done += 1;
        if let Err(e) = msg
            && first_err.is_none() {
                first_err = Some(e);
            }
        on_progress(BatchProgress { stage: stage.clone(), done, total });
    }
    while let Some(_j) = futs.next().await {}

    if let Some(e) = first_err { Err(e) } else { Ok(()) }
}
