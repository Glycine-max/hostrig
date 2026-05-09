use crate::auth::{AuthAccount, LiveSession};
use crate::mojang::{VersionEntry, VersionDetails};
use crate::modrinth::{ModrinthHit, ModrinthVersion};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModrinthVersionsKind {
    ModBrowser,
    Modpack,
}

#[derive(Debug)]
pub enum AsyncMsg {
    VersionManifestLoaded(Vec<VersionEntry>),
    VersionManifestErr(String),

    InstallProgress {
        instance: String,
        stage: String,
        done: u64,
        total: u64,
    },
    InstallDone {
        instance: String,
    },
    InstallErr {
        instance: String,
        error: String,
    },

    AuthDeviceCode {
        user_code: String,
        verification_uri: String,
        expires_in: u64,
    },
    AuthDone(AuthAccount),
    AuthErr(String),

    LaunchStarted { instance: String, pid: u32 },
    LaunchExited { instance: String, code: Option<i32> },
    LaunchLogLine { instance: String, line: String },
    LaunchErr { instance: String, error: String },
    SessionRefreshed { uuid: String, session: LiveSession },

    ModrinthSearchResults {
        query_id: u64,
        hits: Vec<ModrinthHit>,
    },
    ModrinthSearchErr(String),
    ModrinthVersionsLoaded {
        project_id: String,
        versions: Vec<ModrinthVersion>,
        kind: ModrinthVersionsKind,
    },
    ModrinthVersionsErr(String),
    ModrinthInstallDone {
        instance: String,
        file_name: String,
    },
    ModrinthInstallErr(String),

    ModpackInstallProgress { instance: String, stage: String, done: u64, total: u64 },
    ModpackInstallDone { instance: String },
    ModpackInstallErr { instance: String, error: String },

    FabricLoaderVersionsLoaded(Vec<String>),
    FabricLoaderVersionsErr(String),

    VersionDetailsLoaded { id: String, details: Box<VersionDetails> },
    VersionDetailsErr(String),

    Toast(String),
    Error(String),
    InstanceDirOpened(PathBuf),
}
