use crate::async_msg::AsyncMsg;
use crate::auth::LiveSession;
use crate::config::Config;
use crate::instance::Instance;
use crate::java::JavaInstall;
use crate::mojang::{rules_allow, VersionDetails};
use crate::paths::DataPaths;
use anyhow::{anyhow, Context, Result};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

#[derive(Debug, Clone)]
pub struct LaunchPlan {
    pub java: PathBuf,
    pub jvm_args: Vec<String>,
    pub main_class: String,
    pub game_args: Vec<String>,
    pub working_dir: PathBuf,
    pub natives_dir: PathBuf,
    pub classpath: Vec<PathBuf>,
}

pub fn build_classpath(paths: &DataPaths, details: &VersionDetails) -> Vec<PathBuf> {
    let mut cp = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for lib in &details.libraries {
        if !rules_allow(&lib.rules) { continue; }
        if let Some(dl) = &lib.downloads
            && let Some(art) = &dl.artifact
            && let Some(p) = &art.path
        {
            let path = paths.libraries().join(p);
            if seen.insert(path.clone()) {
                cp.push(path);
            }
        }
    }
    let jar = paths.version_jar(&details.id);
    if seen.insert(jar.clone()) { cp.push(jar); }
    cp
}

fn substitute(s: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find('}') {
            let key = &after[..end];
            if let Some(v) = vars.get(key) {
                out.push_str(v);
            } else {
                out.push_str("${");
                out.push_str(key);
                out.push('}');
            }
            rest = &after[end + 1..];
        } else {
            out.push_str(&rest[start..]);
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn argument_value_to_strings(value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::String(s) => vec![s.clone()],
        serde_json::Value::Array(arr) => arr.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
        _ => vec![],
    }
}

fn rules_from_json(rules: &serde_json::Value) -> Option<Vec<crate::mojang::Rule>> {
    serde_json::from_value(rules.clone()).ok()
}

fn collect_modern_args(args: &[serde_json::Value]) -> Vec<String> {
    let mut out = Vec::new();
    for v in args {
        if let Some(s) = v.as_str() {
            out.push(s.to_string());
        } else if let Some(obj) = v.as_object() {
            let rules = obj.get("rules").and_then(rules_from_json);
            if rules_allow(&rules)
                && let Some(value) = obj.get("value")
            {
                out.extend(argument_value_to_strings(value));
            }
        }
    }
    out
}

pub fn build_launch_plan(
    paths: &DataPaths,
    cfg: &Config,
    instance: &Instance,
    java: &JavaInstall,
    details: &VersionDetails,
    session: &LiveSession,
) -> Result<LaunchPlan> {
    let classpath = build_classpath(paths, details);
    let natives_dir = paths.natives_for(&details.id);
    let working_dir = instance.game_dir(paths);

    let assets_root = paths.cache.join("assets");
    let asset_index_id = details
        .asset_index
        .as_ref()
        .map(|i| i.id.clone())
        .or_else(|| details.assets.clone())
        .unwrap_or_else(|| "legacy".to_string());

    let cp_str = classpath
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(if cfg!(windows) { ";" } else { ":" });

    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("auth_player_name", session.username.clone());
    vars.insert("auth_uuid", session.uuid.replace('-', ""));
    vars.insert("auth_access_token", session.mc_access_token.clone());
    vars.insert("auth_session", format!("token:{}:{}", session.mc_access_token, session.uuid.replace('-', "")));
    vars.insert("auth_xuid", "0".into());
    vars.insert("clientid", cfg.ms_client_id.clone());
    vars.insert("user_type", "msa".into());
    vars.insert("version_name", details.id.clone());
    vars.insert("version_type", details.kind.clone().unwrap_or_else(|| "release".into()));
    vars.insert("game_directory", working_dir.to_string_lossy().to_string());
    vars.insert("assets_root", assets_root.to_string_lossy().to_string());
    vars.insert("game_assets", assets_root.to_string_lossy().to_string());
    vars.insert("assets_index_name", asset_index_id);
    vars.insert("user_properties", "{}".into());
    vars.insert("classpath", cp_str.clone());
    vars.insert("natives_directory", natives_dir.to_string_lossy().to_string());
    vars.insert("launcher_name", "hostrig".into());
    vars.insert("launcher_version", env!("CARGO_PKG_VERSION").to_string());
    vars.insert(
        "library_directory",
        paths.libraries().to_string_lossy().to_string(),
    );
    vars.insert(
        "classpath_separator",
        if cfg!(windows) { ";" } else { ":" }.into(),
    );
    vars.insert("os", current_os().into());
    vars.insert("arch", current_arch().into());

    let mut jvm_args: Vec<String> = Vec::new();
    jvm_args.push(format!("-Xms{}M", instance.ram_min_mb));
    jvm_args.push(format!("-Xmx{}M", instance.ram_max_mb));
    jvm_args.extend(cfg.default_jvm_args.iter().cloned());
    jvm_args.extend(instance.custom_jvm_args.iter().cloned());

    let modern = details.arguments.is_some();
    if let Some(args) = &details.arguments {
        let modern_jvm = collect_modern_args(&args.jvm);
        for a in modern_jvm {
            jvm_args.push(substitute(&a, &vars));
        }
    }
    if !modern {
        jvm_args.push(format!("-Djava.library.path={}", natives_dir.display()));
        jvm_args.push("-cp".into());
        jvm_args.push(cp_str.clone());
    }

    let game_args: Vec<String> = if let Some(args) = &details.arguments {
        let raw = collect_modern_args(&args.game);
        raw.into_iter().map(|a| substitute(&a, &vars)).collect()
    } else if let Some(line) = &details.minecraft_arguments {
        line.split_whitespace().map(|s| substitute(s, &vars)).collect()
    } else {
        Vec::new()
    };

    Ok(LaunchPlan {
        java: java.path.clone(),
        jvm_args,
        main_class: details.main_class.clone(),
        game_args,
        working_dir,
        natives_dir,
        classpath,
    })
}

pub async fn run(
    plan: LaunchPlan,
    instance_name: String,
    log_path: PathBuf,
    tx: UnboundedSender<AsyncMsg>,
) -> Result<()> {
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let log_file = std::fs::File::create(&log_path).context("opening launch log")?;

    if !plan.working_dir.exists() {
        std::fs::create_dir_all(&plan.working_dir)?;
    }

    let mut cmd = Command::new(&plan.java);
    cmd.current_dir(&plan.working_dir);
    cmd.args(&plan.jvm_args);
    cmd.arg(&plan.main_class);
    cmd.args(&plan.game_args);
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    cmd.env("APPDATA", &plan.working_dir);
    cmd.env_remove("_JAVA_OPTIONS");

    let mut child = cmd.spawn().with_context(|| format!("spawning java at {}", plan.java.display()))?;
    let pid = child.id().unwrap_or(0);
    let _ = tx.send(AsyncMsg::LaunchStarted { instance: instance_name.clone(), pid });

    let stdout = child.stdout.take().ok_or_else(|| anyhow!("no stdout pipe"))?;
    let stderr = child.stderr.take().ok_or_else(|| anyhow!("no stderr pipe"))?;

    let log_arc = std::sync::Arc::new(std::sync::Mutex::new(log_file));
    let log_o = log_arc.clone();
    let log_e = log_arc.clone();

    let tx_o = tx.clone();
    let inst_o = instance_name.clone();
    let stdout_task = tokio::spawn(async move {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if let Ok(mut f) = log_o.lock() {
                use std::io::Write;
                let _ = writeln!(f, "{line}");
            }
            let _ = tx_o.send(AsyncMsg::LaunchLogLine { instance: inst_o.clone(), line });
        }
    });

    let tx_e = tx.clone();
    let inst_e = instance_name.clone();
    let stderr_task = tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if let Ok(mut f) = log_e.lock() {
                use std::io::Write;
                let _ = writeln!(f, "ERR: {line}");
            }
            let _ = tx_e.send(AsyncMsg::LaunchLogLine { instance: inst_e.clone(), line: format!("ERR: {line}") });
        }
    });

    let status = child.wait().await?;
    let _ = stdout_task.await;
    let _ = stderr_task.await;
    let _ = tx.send(AsyncMsg::LaunchExited {
        instance: instance_name,
        code: status.code(),
    });
    Ok(())
}

pub fn launch_log_path(paths: &DataPaths, instance: &Instance) -> PathBuf {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    paths.logs.join(format!("{}-{}.log", instance.name.replace(' ', "_"), stamp))
}

fn current_os() -> &'static str {
    if cfg!(target_os = "macos") { "osx" }
    else if cfg!(target_os = "windows") { "windows" }
    else { "linux" }
}

fn current_arch() -> &'static str {
    if cfg!(target_arch = "x86_64") { "x86_64" }
    else if cfg!(target_arch = "aarch64") { "arm64" }
    else if cfg!(target_arch = "x86") { "x86" }
    else { std::env::consts::ARCH }
}
