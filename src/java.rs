use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct JavaInstall {
    pub path: PathBuf,
    pub version: String,
    pub major: u32,
}

pub fn detect() -> Vec<JavaInstall> {
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let mut try_path = |p: PathBuf, found: &mut Vec<JavaInstall>, seen: &mut std::collections::HashSet<PathBuf>| {
        if let Ok(canon) = p.canonicalize()
            && seen.insert(canon.clone())
            && let Ok(install) = probe(&canon) {
                found.push(install);
            }
    };

    if let Ok(home) = std::env::var("JAVA_HOME") {
        let p = PathBuf::from(home).join("bin").join("java");
        try_path(p, &mut found, &mut seen);
    }
    if let Ok(p) = which::which("java") {
        try_path(p, &mut found, &mut seen);
    }

    let candidates = [
        "/usr/lib/jvm",
        "/usr/lib64/jvm",
        "/opt/java",
        "/Library/Java/JavaVirtualMachines",
    ];
    for base in candidates {
        let base = Path::new(base);
        if !base.exists() { continue; }
        if let Ok(rd) = std::fs::read_dir(base) {
            for e in rd.flatten() {
                let p = e.path();
                let candidates = [
                    p.join("bin").join("java"),
                    p.join("Contents/Home/bin/java"),
                    p.join("jre/bin/java"),
                ];
                for c in candidates {
                    if c.exists() {
                        try_path(c, &mut found, &mut seen);
                    }
                }
            }
        }
    }

    found.sort_by_key(|j| j.major);
    found
}

pub fn probe(path: &Path) -> Result<JavaInstall> {
    let out = Command::new(path)
        .arg("-version")
        .output()
        .with_context(|| format!("running {} -version", path.display()))?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let combined = format!("{stderr}{stdout}");
    let version = parse_version(&combined).context("parsing -version output")?;
    let major = parse_major(&version);
    Ok(JavaInstall {
        path: path.to_path_buf(),
        version,
        major,
    })
}

fn parse_version(out: &str) -> Option<String> {
    for line in out.lines() {
        if let Some(start) = line.find('"')
            && let Some(end) = line[start + 1..].find('"') {
                return Some(line[start + 1..start + 1 + end].to_string());
            }
    }
    None
}

fn parse_major(v: &str) -> u32 {
    let first = v.split('.').next().unwrap_or("");
    if first == "1" {
        v.split('.').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0)
    } else {
        first.split(['-', '_']).next().unwrap_or("0").parse().unwrap_or(0)
    }
}

pub fn pick_for_version(installs: &[JavaInstall], minecraft_version: &str) -> Option<JavaInstall> {
    let mc_major = mc_major(minecraft_version);
    let needed_major: u32 = if mc_major >= 21 { 21 }
        else if mc_major >= 18 { 17 }
        else if mc_major >= 17 { 16 }
        else { 8 };

    let exact = installs.iter().find(|j| j.major == needed_major).cloned();
    if exact.is_some() { return exact; }

    installs
        .iter()
        .filter(|j| j.major >= needed_major)
        .min_by_key(|j| j.major - needed_major)
        .or_else(|| installs.iter().max_by_key(|j| j.major))
        .cloned()
}

fn mc_major(v: &str) -> u32 {
    let mut parts = v.split('.');
    let _maj = parts.next();
    parts.next().and_then(|s| s.parse().ok()).unwrap_or(0)
}
