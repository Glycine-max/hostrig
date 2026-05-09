use crate::async_msg::{AsyncMsg, ModrinthVersionsKind};
use crate::auth::{Accounts, AuthAccount, LiveSession};
use crate::config::Config;
use crate::fabric;
use crate::instance::{self, Instance, ModEntry, ModLoader};
use crate::java::{self, JavaInstall};
use crate::keymap::{Action, Mode, Screen};
use crate::launch;
use crate::modrinth::{self, ModrinthHit, ModrinthVersion, ProjectType};
use crate::mojang::{self, VersionEntry};
use crate::paths::DataPaths;
use anyhow::Result;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowseTab { Vanilla, Modpacks }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WizardStep { Name, McVersion, Loader, LoaderVersion }

#[derive(Debug, Clone)]
pub struct NewInstanceState {
    pub step: WizardStep,
    pub name: String,
    pub mc_filter: String,
    pub mc_cursor: usize,
    pub mc_version: Option<String>,
    pub loader: ModLoader,
    pub loader_cursor: usize,
    pub loader_version: Option<String>,
    pub loader_versions: Vec<String>,
    pub loader_versions_cursor: usize,
}

impl Default for NewInstanceState {
    fn default() -> Self {
        Self {
            step: WizardStep::Name,
            name: String::new(),
            mc_filter: String::new(),
            mc_cursor: 0,
            mc_version: None,
            loader: ModLoader::Vanilla,
            loader_cursor: 0,
            loader_version: None,
            loader_versions: vec![],
            loader_versions_cursor: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ConfirmKind {
    DeleteInstance(String),
    DeleteMod(PathBuf),
    RemoveAccount(String),
}

#[derive(Debug, Clone)]
pub enum PromptKind {
    NewInstanceName,
    RenameInstance(String),
    DuplicateInstance(String),
    Settings(String),
    InstanceSetting { instance: String, field: InstanceField },
    ModBrowserSearch { instance: String },
    ModpackSearch,
    BrowseSearch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceField { RamMin, RamMax, JvmArgs, JavaPath, Rename }

#[derive(Debug, Clone)]
pub struct PromptState {
    pub kind: PromptKind,
    pub label: String,
    pub buffer: String,
    pub cursor: usize,
}

#[derive(Debug, Clone)]
pub struct DeviceCodeState {
    pub user_code: String,
    pub verification_uri: String,
    pub started_at: std::time::Instant,
    pub expires_in: u64,
}

#[derive(Debug, Clone)]
pub struct InstallStatus {
    pub stage: String,
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Clone)]
pub struct LaunchStatus {
    pub pid: u32,
    pub started_at: std::time::Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModBrowserView { Installed, Search }

#[derive(Debug, Clone)]
pub struct ModBrowserState {
    pub instance: String,
    pub view: ModBrowserView,
    pub installed: Vec<ModEntry>,
    pub installed_cursor: usize,
    pub search_query: String,
    pub search_results: Vec<ModrinthHit>,
    pub search_cursor: usize,
    pub search_query_id: u64,
    pub picker_versions: Option<Vec<ModrinthVersion>>,
    pub picker_cursor: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsRow {
    DefaultRamMin,
    DefaultRamMax,
    DefaultJvmArgs,
    UseKeyring,
    DefaultJavaPath,
    LaunchShowLogs,
    ConcurrentDownloads,
    MsClientId,
    CurseforgeApiKey,
    DefaultModloader,
}

pub fn settings_rows() -> &'static [SettingsRow] {
    &[
        SettingsRow::DefaultRamMin,
        SettingsRow::DefaultRamMax,
        SettingsRow::DefaultJvmArgs,
        SettingsRow::UseKeyring,
        SettingsRow::DefaultJavaPath,
        SettingsRow::LaunchShowLogs,
        SettingsRow::ConcurrentDownloads,
        SettingsRow::MsClientId,
        SettingsRow::CurseforgeApiKey,
        SettingsRow::DefaultModloader,
    ]
}

impl SettingsRow {
    pub fn label(&self) -> &'static str {
        match self {
            SettingsRow::DefaultRamMin => "Default RAM minimum (MB)",
            SettingsRow::DefaultRamMax => "Default RAM maximum (MB)",
            SettingsRow::DefaultJvmArgs => "Default JVM args (space-separated)",
            SettingsRow::UseKeyring => "Use OS keyring for refresh tokens",
            SettingsRow::DefaultJavaPath => "Default Java path (auto if blank)",
            SettingsRow::LaunchShowLogs => "Show logs overlay on launch",
            SettingsRow::ConcurrentDownloads => "Concurrent download workers",
            SettingsRow::MsClientId => "Microsoft client ID (Azure app)",
            SettingsRow::CurseforgeApiKey => "CurseForge API key",
            SettingsRow::DefaultModloader => "Default modloader (vanilla/fabric)",
        }
    }
    pub fn key(&self) -> &'static str {
        match self {
            SettingsRow::DefaultRamMin => "default_ram_min_mb",
            SettingsRow::DefaultRamMax => "default_ram_max_mb",
            SettingsRow::DefaultJvmArgs => "default_jvm_args",
            SettingsRow::UseKeyring => "use_keyring",
            SettingsRow::DefaultJavaPath => "default_java_path",
            SettingsRow::LaunchShowLogs => "launch_show_logs",
            SettingsRow::ConcurrentDownloads => "concurrent_downloads",
            SettingsRow::MsClientId => "ms_client_id",
            SettingsRow::CurseforgeApiKey => "curseforge_api_key",
            SettingsRow::DefaultModloader => "default_modloader",
        }
    }
}

pub struct App {
    pub paths: DataPaths,
    pub config: Config,
    pub client: reqwest::Client,
    pub tx: UnboundedSender<AsyncMsg>,
    pub rx: UnboundedReceiver<AsyncMsg>,
    pub should_quit: bool,
    pub toast: Option<String>,

    pub screen: Screen,
    pub mode: Mode,

    pub instances: Vec<Instance>,
    pub instances_cursor: usize,

    pub vanilla_versions: Vec<VersionEntry>,
    pub vanilla_cursor: usize,
    pub show_snapshots: bool,
    pub browse_tab: BrowseTab,
    pub modpack_query: String,
    pub modpack_results: Vec<ModrinthHit>,
    pub modpack_cursor: usize,
    pub modpack_query_id: u64,
    pub modpack_versions: Option<Vec<ModrinthVersion>>,
    pub modpack_versions_cursor: usize,

    pub accounts: Accounts,
    pub accounts_cursor: usize,

    pub settings_cursor: usize,

    pub installing: HashMap<String, InstallStatus>,
    pub launches: HashMap<String, LaunchStatus>,
    pub log_buffers: HashMap<String, VecDeque<String>>,
    pub log_view_instance: Option<String>,
    pub log_scroll: usize,
    pub log_follow_tail: bool,

    pub confirm: Option<ConfirmKind>,
    pub prompt: Option<PromptState>,
    pub device_code: Option<DeviceCodeState>,
    pub help_scroll: usize,
    pub mod_browser: Option<ModBrowserState>,
    pub instance_settings_cursor: usize,
    pub instance_settings_target: Option<String>,
    pub new_instance: Option<NewInstanceState>,
    pub javas: Vec<JavaInstall>,
    pub session_cache: HashMap<String, (LiveSession, std::time::Instant)>,
}

const LOG_RING: usize = 2000;
const SESSION_TTL: std::time::Duration = std::time::Duration::from_secs(23 * 3600);

impl App {
    pub async fn new(paths: DataPaths, config: Config) -> Result<Self> {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let client = crate::net::build_client();
        let instances = instance::list(&paths)?;
        let accounts = Accounts::load(&paths).unwrap_or_default();
        let javas = java::detect();

        let mut app = Self {
            paths,
            config,
            client,
            tx,
            rx,
            should_quit: false,
            toast: None,
            screen: Screen::Instances,
            mode: Mode::Normal,
            instances,
            instances_cursor: 0,
            vanilla_versions: vec![],
            vanilla_cursor: 0,
            show_snapshots: false,
            browse_tab: BrowseTab::Vanilla,
            modpack_query: String::new(),
            modpack_results: vec![],
            modpack_cursor: 0,
            modpack_query_id: 0,
            modpack_versions: None,
            modpack_versions_cursor: 0,
            accounts,
            accounts_cursor: 0,
            settings_cursor: 0,
            installing: HashMap::new(),
            launches: HashMap::new(),
            log_buffers: HashMap::new(),
            log_view_instance: None,
            log_scroll: 0,
            log_follow_tail: true,
            confirm: None,
            prompt: None,
            device_code: None,
            help_scroll: 0,
            mod_browser: None,
            instance_settings_cursor: 0,
            instance_settings_target: None,
            new_instance: None,
            javas,
            session_cache: HashMap::new(),
        };
        app.kick_off_manifest_fetch();
        Ok(app)
    }

    fn kick_off_manifest_fetch(&self) {
        let client = self.client.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            match mojang::fetch_manifest(&client).await {
                Ok(m) => { let _ = tx.send(AsyncMsg::VersionManifestLoaded(m.versions)); }
                Err(e) => { let _ = tx.send(AsyncMsg::VersionManifestErr(e.to_string())); }
            }
        });
    }

    pub fn active_account(&self) -> Option<&AuthAccount> {
        self.accounts
            .active_uuid
            .as_deref()
            .and_then(|u| self.accounts.get(u))
    }

    pub async fn handle_event(&mut self, event: Event) {
        if let Event::Key(key) = event
            && key.kind != KeyEventKind::Release
        {
            self.handle_key(key).await;
        }
    }

    pub async fn handle_key(&mut self, key: KeyEvent) {
        if self.mode == Mode::Prompt
            && let Some(prompt) = self.prompt.as_mut()
        {
            match key.code {
                KeyCode::Esc => { self.prompt = None; self.mode = Mode::Normal; return; }
                KeyCode::Enter => { self.submit_prompt().await; return; }
                KeyCode::Backspace => {
                    if prompt.cursor > 0 {
                        prompt.cursor -= 1;
                        prompt.buffer.remove(prompt.cursor);
                    }
                    return;
                }
                KeyCode::Left => { if prompt.cursor > 0 { prompt.cursor -= 1; } return; }
                KeyCode::Right => { if prompt.cursor < prompt.buffer.chars().count() { prompt.cursor += 1; } return; }
                KeyCode::Home => { prompt.cursor = 0; return; }
                KeyCode::End => { prompt.cursor = prompt.buffer.chars().count(); return; }
                KeyCode::Char(c) => {
                    let byte_idx = char_byte_index(&prompt.buffer, prompt.cursor);
                    prompt.buffer.insert(byte_idx, c);
                    prompt.cursor += 1;
                    return;
                }
                _ => return,
            }
        }

        if self.mode == Mode::ModBrowser
            && let Some(mb) = self.mod_browser.as_mut()
            && mb.view == ModBrowserView::Search
            && self.prompt.is_none()
        {
            // Live search input handled below via Action::Search prompt
        }

        if self.new_instance.is_some()
            && (self.mode == Mode::LoaderPicker || self.mode == Mode::ModpackVersionPicker || self.mode == Mode::Normal)
        {
            // wizard navigation handled below
        }

        let Some(action) = crate::keymap::match_key(&key, self.mode) else { return; };
        self.dispatch(action).await;
    }

    pub async fn dispatch(&mut self, action: Action) {
        self.toast = None;
        match action {
            Action::Quit => { self.should_quit = true; }
            Action::Help => { self.mode = Mode::Help; self.help_scroll = 0; }
            Action::Cancel => self.cancel().await,
            Action::Confirm => self.confirm().await,
            Action::GoTo(s) => { self.screen = s; self.mode = Mode::Normal; }
            Action::NextScreen => { self.screen = next_screen(self.screen); self.mode = Mode::Normal; }
            Action::PrevScreen => { self.screen = prev_screen(self.screen); self.mode = Mode::Normal; }
            Action::MoveUp => self.move_cursor(-1, 1),
            Action::MoveDown => self.move_cursor(1, 1),
            Action::PageUp => self.move_cursor(-1, 10),
            Action::PageDown => self.move_cursor(1, 10),
            Action::Top => self.cursor_top(),
            Action::Bottom => self.cursor_bottom(),
            Action::MoveLeft => self.move_horizontal(-1),
            Action::MoveRight => self.move_horizontal(1),
            Action::NewItem => self.new_item().await,
            Action::Delete => self.delete_item().await,
            Action::Rename => self.rename_item().await,
            Action::Duplicate => self.duplicate_item().await,
            Action::Search => self.open_search().await,
            Action::InstanceMods => self.open_mod_browser().await,
            Action::InstanceSettings => self.open_instance_settings().await,
            Action::InstanceOpenDir => self.open_instance_dir(),
            Action::InstanceLogs => self.open_instance_logs(),
            Action::Refresh => self.refresh().await,
            Action::Toggle => self.toggle().await,
            Action::Save => { let _ = self.config.save(&self.paths); self.toast = Some("Settings saved.".into()); }
            Action::SubmitPrompt => self.submit_prompt().await,
            Action::BrowseTabNext => {
                if self.mode == Mode::ModBrowser {
                    if let Some(mb) = self.mod_browser.as_mut() {
                        mb.view = match mb.view {
                            ModBrowserView::Installed => ModBrowserView::Search,
                            ModBrowserView::Search => ModBrowserView::Installed,
                        };
                    }
                } else {
                    self.browse_tab = if self.browse_tab == BrowseTab::Vanilla { BrowseTab::Modpacks } else { BrowseTab::Vanilla };
                }
            }
            Action::ToggleSnapshots => {
                self.show_snapshots = !self.show_snapshots;
                self.vanilla_cursor = 0;
                if let Some(w) = self.new_instance.as_mut() {
                    w.mc_cursor = 0;
                }
            }
        }
    }

    async fn cancel(&mut self) {
        if self.confirm.is_some() { self.confirm = None; self.mode = Mode::Normal; return; }
        if self.prompt.is_some() { self.prompt = None; self.mode = Mode::Normal; return; }
        if self.device_code.is_some() { self.device_code = None; self.mode = Mode::Normal; return; }
        if self.mode == Mode::Help { self.mode = Mode::Normal; return; }
        if self.mode == Mode::Logs { self.mode = Mode::Normal; self.log_view_instance = None; return; }
        if self.mode == Mode::ModBrowser { self.mod_browser = None; self.mode = Mode::Normal; return; }
        if self.mode == Mode::InstanceSettingsModal { self.instance_settings_target = None; self.mode = Mode::Normal; return; }
        if self.mode == Mode::LoaderPicker || self.mode == Mode::ModpackVersionPicker { self.mode = Mode::Normal; self.new_instance = None; self.modpack_versions = None; return; }
    }

    async fn confirm(&mut self) {
        if let Some(kind) = self.confirm.clone() {
            self.confirm = None;
            self.mode = Mode::Normal;
            match kind {
                ConfirmKind::DeleteInstance(name) => {
                    let _ = instance::delete(&self.paths, &name);
                    self.toast = Some(format!("Deleted instance {name}"));
                    self.reload_instances();
                }
                ConfirmKind::DeleteMod(path) => {
                    let _ = std::fs::remove_file(&path);
                    self.toast = Some(format!("Removed {}", path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()));
                    if let Some(mb) = self.mod_browser.as_mut()
                        && let Ok(inst) = instance::load(&self.paths, &mb.instance)
                    {
                        mb.installed = instance::list_mods(&inst, &self.paths);
                    }
                }
                ConfirmKind::RemoveAccount(uuid) => {
                    let _ = crate::auth::delete_refresh_token(&self.config, &self.paths, &uuid);
                    self.session_cache.remove(&uuid);
                    self.accounts = Accounts::load(&self.paths).unwrap_or_default();
                    self.toast = Some("Account removed.".into());
                }
            }
            return;
        }

        match self.mode {
            Mode::Normal => match self.screen {
                Screen::Instances => self.launch_cursored_instance().await,
                Screen::Browse => self.confirm_browse().await,
                Screen::Accounts => self.set_active_account(),
                Screen::Settings => self.edit_setting().await,
                Screen::News => {}
            },
            Mode::LoaderPicker => self.advance_wizard().await,
            Mode::ModpackVersionPicker => self.install_picked_modpack_version().await,
            Mode::ModBrowser => self.confirm_mod_browser().await,
            Mode::InstanceSettingsModal => self.edit_instance_setting().await,
            _ => {}
        }
    }

    fn move_cursor(&mut self, dir: i32, step: usize) {
        match self.mode {
            Mode::Help => {
                if dir > 0 { self.help_scroll = self.help_scroll.saturating_add(step); }
                else { self.help_scroll = self.help_scroll.saturating_sub(step); }
            }
            Mode::Logs => {
                self.log_follow_tail = false;
                if dir > 0 { self.log_scroll = self.log_scroll.saturating_add(step); }
                else { self.log_scroll = self.log_scroll.saturating_sub(step); }
            }
            Mode::ModBrowser => {
                if let Some(mb) = self.mod_browser.as_mut() {
                    match mb.view {
                        ModBrowserView::Installed => move_cursor_in_list(&mut mb.installed_cursor, mb.installed.len(), dir, step),
                        ModBrowserView::Search => {
                            if mb.picker_versions.is_some() {
                                let n = mb.picker_versions.as_ref().map(|v| v.len()).unwrap_or(0);
                                move_cursor_in_list(&mut mb.picker_cursor, n, dir, step);
                            } else {
                                move_cursor_in_list(&mut mb.search_cursor, mb.search_results.len(), dir, step);
                            }
                        }
                    }
                }
            }
            Mode::InstanceSettingsModal => {
                let n = 5;
                move_cursor_in_list(&mut self.instance_settings_cursor, n, dir, step);
            }
            Mode::LoaderPicker => {
                let mc_len = self.filtered_versions_len();
                if let Some(w) = self.new_instance.as_mut() {
                    match w.step {
                        WizardStep::McVersion => {
                            move_cursor_in_list(&mut w.mc_cursor, mc_len, dir, step);
                        }
                        WizardStep::Loader => {
                            move_cursor_in_list(&mut w.loader_cursor, 4, dir, step);
                        }
                        WizardStep::LoaderVersion => {
                            let n = w.loader_versions.len();
                            move_cursor_in_list(&mut w.loader_versions_cursor, n, dir, step);
                        }
                        WizardStep::Name => {}
                    }
                }
            }
            Mode::ModpackVersionPicker => {
                let n = self.modpack_versions.as_ref().map(|v| v.len()).unwrap_or(0);
                move_cursor_in_list(&mut self.modpack_versions_cursor, n, dir, step);
            }
            Mode::Normal => match self.screen {
                Screen::Instances => {
                    let n = self.instances.len();
                    move_cursor_in_list(&mut self.instances_cursor, n, dir, step);
                }
                Screen::Browse => match self.browse_tab {
                    BrowseTab::Vanilla => {
                        let n = self.filtered_versions_len();
                        move_cursor_in_list(&mut self.vanilla_cursor, n, dir, step);
                    }
                    BrowseTab::Modpacks => {
                        let n = self.modpack_results.len();
                        move_cursor_in_list(&mut self.modpack_cursor, n, dir, step);
                    }
                },
                Screen::Accounts => {
                    let n = self.accounts.accounts.len();
                    move_cursor_in_list(&mut self.accounts_cursor, n, dir, step);
                }
                Screen::Settings => move_cursor_in_list(&mut self.settings_cursor, settings_rows().len(), dir, step),
                Screen::News => {}
            },
            _ => {}
        }
    }

    fn cursor_top(&mut self) {
        match self.mode {
            Mode::Help => self.help_scroll = 0,
            Mode::Logs => { self.log_scroll = 0; self.log_follow_tail = false; }
            Mode::Normal => match self.screen {
                Screen::Instances => self.instances_cursor = 0,
                Screen::Browse => match self.browse_tab {
                    BrowseTab::Vanilla => self.vanilla_cursor = 0,
                    BrowseTab::Modpacks => self.modpack_cursor = 0,
                },
                Screen::Accounts => self.accounts_cursor = 0,
                Screen::Settings => self.settings_cursor = 0,
                Screen::News => {}
            },
            _ => {}
        }
    }

    fn cursor_bottom(&mut self) {
        match self.mode {
            Mode::Help => self.help_scroll = usize::MAX / 2,
            Mode::Logs => { self.log_follow_tail = true; }
            Mode::Normal => match self.screen {
                Screen::Instances => self.instances_cursor = self.instances.len().saturating_sub(1),
                Screen::Browse => match self.browse_tab {
                    BrowseTab::Vanilla => self.vanilla_cursor = self.filtered_versions_len().saturating_sub(1),
                    BrowseTab::Modpacks => self.modpack_cursor = self.modpack_results.len().saturating_sub(1),
                },
                Screen::Accounts => self.accounts_cursor = self.accounts.accounts.len().saturating_sub(1),
                Screen::Settings => self.settings_cursor = settings_rows().len().saturating_sub(1),
                Screen::News => {}
            },
            _ => {}
        }
    }

    fn move_horizontal(&mut self, dir: i32) {
        if self.mode == Mode::Normal && self.screen == Screen::Browse {
            if dir > 0 { self.browse_tab = if self.browse_tab == BrowseTab::Vanilla { BrowseTab::Modpacks } else { BrowseTab::Vanilla }; }
            else { self.browse_tab = if self.browse_tab == BrowseTab::Vanilla { BrowseTab::Modpacks } else { BrowseTab::Vanilla }; }
        }
    }

    pub fn filtered_versions(&self) -> Vec<&VersionEntry> {
        let snap = self.show_snapshots;
        self.vanilla_versions.iter().filter(|v| snap || v.kind == "release").collect()
    }
    fn filtered_versions_len(&self) -> usize { self.filtered_versions().len() }

    async fn new_item(&mut self) {
        match self.screen {
            Screen::Instances => {
                self.start_new_instance_wizard();
            }
            Screen::Accounts => {
                self.start_device_code_flow();
            }
            _ => {}
        }
    }

    fn start_new_instance_wizard(&mut self) {
        self.new_instance = Some(NewInstanceState::default());
        self.mode = Mode::Prompt;
        self.prompt = Some(PromptState {
            kind: PromptKind::NewInstanceName,
            label: "New instance name".into(),
            buffer: String::new(),
            cursor: 0,
        });
    }

    fn start_device_code_flow(&mut self) {
        let client = self.client.clone();
        let cfg = self.config.clone();
        let paths = self.paths.clone();
        let tx = self.tx.clone();
        self.toast = Some("Requesting device code…".into());
        tokio::spawn(async move {
            if let Err(e) = crate::auth::start_device_code_flow(&client, &cfg, &paths, tx.clone()).await {
                let _ = tx.send(AsyncMsg::AuthErr(e.to_string()));
            }
        });
    }

    async fn delete_item(&mut self) {
        match self.mode {
            Mode::Normal => match self.screen {
                Screen::Instances => {
                    if let Some(inst) = self.instances.get(self.instances_cursor) {
                        self.confirm = Some(ConfirmKind::DeleteInstance(inst.name.clone()));
                        self.mode = Mode::Confirm;
                    }
                }
                Screen::Accounts => {
                    if let Some(a) = self.accounts.accounts.get(self.accounts_cursor) {
                        self.confirm = Some(ConfirmKind::RemoveAccount(a.uuid.clone()));
                        self.mode = Mode::Confirm;
                    }
                }
                _ => {}
            },
            Mode::ModBrowser => {
                if let Some(mb) = self.mod_browser.as_ref()
                    && mb.view == ModBrowserView::Installed
                    && let Some(m) = mb.installed.get(mb.installed_cursor)
                {
                    self.confirm = Some(ConfirmKind::DeleteMod(m.path.clone()));
                    self.mode = Mode::Confirm;
                }
            }
            _ => {}
        }
    }

    async fn rename_item(&mut self) {
        if self.mode == Mode::Normal && self.screen == Screen::Instances
            && let Some(inst) = self.instances.get(self.instances_cursor)
        {
            let name = inst.name.clone();
            self.prompt = Some(PromptState {
                kind: PromptKind::RenameInstance(name.clone()),
                label: format!("Rename {name} to"),
                buffer: name.clone(),
                cursor: name.chars().count(),
            });
            self.mode = Mode::Prompt;
        }
    }

    async fn duplicate_item(&mut self) {
        if self.mode == Mode::Normal && self.screen == Screen::Instances
            && let Some(inst) = self.instances.get(self.instances_cursor)
        {
            let name = inst.name.clone();
            self.prompt = Some(PromptState {
                kind: PromptKind::DuplicateInstance(name.clone()),
                label: format!("Duplicate {name} as"),
                buffer: format!("{name} copy"),
                cursor: format!("{name} copy").chars().count(),
            });
            self.mode = Mode::Prompt;
        }
    }

    async fn open_search(&mut self) {
        if self.mode == Mode::Normal && self.screen == Screen::Browse && self.browse_tab == BrowseTab::Modpacks {
            self.prompt = Some(PromptState {
                kind: PromptKind::ModpackSearch,
                label: "Search Modrinth modpacks".into(),
                buffer: self.modpack_query.clone(),
                cursor: self.modpack_query.chars().count(),
            });
            self.mode = Mode::Prompt;
        } else if self.mode == Mode::ModBrowser
            && let Some(mb) = self.mod_browser.as_ref()
        {
            let inst = mb.instance.clone();
            self.prompt = Some(PromptState {
                kind: PromptKind::ModBrowserSearch { instance: inst },
                label: "Search Modrinth mods".into(),
                buffer: mb.search_query.clone(),
                cursor: mb.search_query.chars().count(),
            });
            self.mode = Mode::Prompt;
        }
    }

    async fn open_mod_browser(&mut self) {
        if self.mode != Mode::Normal || self.screen != Screen::Instances { return; }
        let Some(inst) = self.instances.get(self.instances_cursor).cloned() else { return; };
        let mods = instance::list_mods(&inst, &self.paths);
        self.mod_browser = Some(ModBrowserState {
            instance: inst.name.clone(),
            view: ModBrowserView::Installed,
            installed: mods,
            installed_cursor: 0,
            search_query: String::new(),
            search_results: vec![],
            search_cursor: 0,
            search_query_id: 0,
            picker_versions: None,
            picker_cursor: 0,
        });
        self.mode = Mode::ModBrowser;
    }

    async fn open_instance_settings(&mut self) {
        if self.mode != Mode::Normal || self.screen != Screen::Instances { return; }
        let Some(inst) = self.instances.get(self.instances_cursor).cloned() else { return; };
        self.instance_settings_target = Some(inst.name.clone());
        self.instance_settings_cursor = 0;
        self.mode = Mode::InstanceSettingsModal;
    }

    fn open_instance_dir(&mut self) {
        if self.mode != Mode::Normal || self.screen != Screen::Instances { return; }
        if let Some(inst) = self.instances.get(self.instances_cursor) {
            let dir = inst.dir(&self.paths);
            spawn_open_dir(&dir);
            self.toast = Some(format!("Opened {}", dir.display()));
        }
    }

    fn open_instance_logs(&mut self) {
        if self.mode != Mode::Normal || self.screen != Screen::Instances { return; }
        if let Some(inst) = self.instances.get(self.instances_cursor) {
            self.log_view_instance = Some(inst.name.clone());
            self.log_scroll = 0;
            self.log_follow_tail = true;
            self.mode = Mode::Logs;
        }
    }

    async fn refresh(&mut self) {
        self.reload_instances();
        self.javas = java::detect();
        self.kick_off_manifest_fetch();
        self.toast = Some("Refreshed.".into());
    }

    async fn toggle(&mut self) {
        if self.mode == Mode::ModBrowser
            && let Some(mb) = self.mod_browser.as_mut()
            && mb.view == ModBrowserView::Installed
            && let Some(m) = mb.installed.get(mb.installed_cursor).cloned()
            && let Ok(_) = instance::toggle_mod(&m)
            && let Ok(inst) = instance::load(&self.paths, &mb.instance)
        {
            mb.installed = instance::list_mods(&inst, &self.paths);
            self.toast = Some(format!("Toggled {}", m.name));
        }
    }

    async fn submit_prompt(&mut self) {
        let Some(prompt) = self.prompt.take() else { return; };
        self.mode = Mode::Normal;
        match prompt.kind {
            PromptKind::NewInstanceName => {
                let name = instance::sanitize(&prompt.buffer);
                if name.is_empty() {
                    self.toast = Some("Instance name cannot be empty.".into());
                    self.new_instance = None;
                    return;
                }
                if self.paths.instance_dir(&name).exists() {
                    self.toast = Some(format!("Instance {name:?} already exists."));
                    self.new_instance = None;
                    return;
                }
                if let Some(w) = self.new_instance.as_mut() {
                    w.name = name;
                    w.step = if w.mc_version.is_some() { WizardStep::Loader } else { WizardStep::McVersion };
                }
                self.mode = Mode::LoaderPicker;
            }
            PromptKind::RenameInstance(old) => {
                let new = prompt.buffer.trim().to_string();
                if new.is_empty() || new == old { return; }
                match instance::rename(&self.paths, &old, &new) {
                    Ok(_) => { self.toast = Some(format!("Renamed to {new}")); self.reload_instances(); }
                    Err(e) => self.toast = Some(format!("Rename failed: {e}")),
                }
            }
            PromptKind::DuplicateInstance(src) => {
                let new = prompt.buffer.trim().to_string();
                if new.is_empty() { return; }
                match instance::duplicate(&self.paths, &src, &new) {
                    Ok(_) => { self.toast = Some(format!("Duplicated as {new}")); self.reload_instances(); }
                    Err(e) => self.toast = Some(format!("Duplicate failed: {e}")),
                }
            }
            PromptKind::Settings(key) => {
                self.apply_setting(&key, &prompt.buffer);
                let _ = self.config.save(&self.paths);
            }
            PromptKind::InstanceSetting { instance, field } => {
                self.apply_instance_setting(&instance, field, &prompt.buffer);
                self.mode = Mode::InstanceSettingsModal;
            }
            PromptKind::ModBrowserSearch { instance } => {
                if let Some(mb) = self.mod_browser.as_mut() {
                    mb.search_query = prompt.buffer.clone();
                    mb.search_query_id += 1;
                    let id = mb.search_query_id;
                    mb.view = ModBrowserView::Search;
                    let client = self.client.clone();
                    let tx = self.tx.clone();
                    let inst = instance::load(&self.paths, &instance).ok();
                    let loader = inst.as_ref().map(|i| match i.loader {
                        ModLoader::Vanilla => None,
                        ModLoader::Fabric => Some("fabric".to_string()),
                        ModLoader::Quilt => Some("quilt".to_string()),
                        ModLoader::NeoForge => Some("neoforge".to_string()),
                        ModLoader::Forge => Some("forge".to_string()),
                    }).flatten();
                    let mc = inst.as_ref().map(|i| i.minecraft_version.clone());
                    let q = prompt.buffer.clone();
                    tokio::spawn(async move {
                        match modrinth::search(&client, &q, ProjectType::Mod, loader.as_deref(), mc.as_deref(), 30).await {
                            Ok(hits) => { let _ = tx.send(AsyncMsg::ModrinthSearchResults { query_id: id, hits }); }
                            Err(e) => { let _ = tx.send(AsyncMsg::ModrinthSearchErr(e.to_string())); }
                        }
                    });
                }
                self.mode = Mode::ModBrowser;
            }
            PromptKind::ModpackSearch => {
                self.modpack_query = prompt.buffer.clone();
                self.modpack_query_id += 1;
                let id = self.modpack_query_id;
                let client = self.client.clone();
                let tx = self.tx.clone();
                let q = prompt.buffer.clone();
                tokio::spawn(async move {
                    match modrinth::search(&client, &q, ProjectType::Modpack, None, None, 30).await {
                        Ok(hits) => { let _ = tx.send(AsyncMsg::ModrinthSearchResults { query_id: id, hits }); }
                        Err(e) => { let _ = tx.send(AsyncMsg::ModrinthSearchErr(e.to_string())); }
                    }
                });
            }
            PromptKind::BrowseSearch => {}
        }
    }

    fn apply_setting(&mut self, key: &str, val: &str) {
        match key {
            "default_ram_min_mb" => if let Ok(v) = val.parse() { self.config.default_ram_min_mb = v; },
            "default_ram_max_mb" => if let Ok(v) = val.parse() { self.config.default_ram_max_mb = v; },
            "default_jvm_args" => self.config.default_jvm_args = val.split_whitespace().map(String::from).collect(),
            "use_keyring" => self.config.use_keyring = val.eq_ignore_ascii_case("true") || val == "1",
            "default_java_path" => self.config.default_java_path = if val.trim().is_empty() { None } else { Some(val.to_string()) },
            "launch_show_logs" => self.config.launch_show_logs = val.eq_ignore_ascii_case("true") || val == "1",
            "concurrent_downloads" => if let Ok(v) = val.parse::<usize>() { self.config.concurrent_downloads = v.max(1); },
            "ms_client_id" => self.config.ms_client_id = val.trim().to_string(),
            "curseforge_api_key" => self.config.curseforge_api_key = if val.trim().is_empty() { None } else { Some(val.to_string()) },
            "default_modloader" => self.config.default_modloader = val.trim().to_lowercase(),
            _ => {}
        }
    }

    fn apply_instance_setting(&mut self, instance_name: &str, field: InstanceField, val: &str) {
        let Ok(mut inst) = instance::load(&self.paths, instance_name) else { return; };
        match field {
            InstanceField::RamMin => if let Ok(v) = val.parse() { inst.ram_min_mb = v; },
            InstanceField::RamMax => if let Ok(v) = val.parse() { inst.ram_max_mb = v; },
            InstanceField::JvmArgs => inst.custom_jvm_args = val.split_whitespace().map(String::from).collect(),
            InstanceField::JavaPath => inst.java_path = if val.trim().is_empty() { None } else { Some(val.to_string()) },
            InstanceField::Rename => {
                let _ = instance::rename(&self.paths, instance_name, val);
                self.reload_instances();
                if let Some(t) = self.instance_settings_target.as_mut() {
                    *t = instance::sanitize(val);
                }
                return;
            }
        }
        let _ = instance::save(&inst, &self.paths);
        self.reload_instances();
    }

    async fn edit_setting(&mut self) {
        let row = settings_rows()[self.settings_cursor].clone();
        let current = match row {
            SettingsRow::DefaultRamMin => self.config.default_ram_min_mb.to_string(),
            SettingsRow::DefaultRamMax => self.config.default_ram_max_mb.to_string(),
            SettingsRow::DefaultJvmArgs => self.config.default_jvm_args.join(" "),
            SettingsRow::UseKeyring => self.config.use_keyring.to_string(),
            SettingsRow::DefaultJavaPath => self.config.default_java_path.clone().unwrap_or_default(),
            SettingsRow::LaunchShowLogs => self.config.launch_show_logs.to_string(),
            SettingsRow::ConcurrentDownloads => self.config.concurrent_downloads.to_string(),
            SettingsRow::MsClientId => self.config.ms_client_id.clone(),
            SettingsRow::CurseforgeApiKey => self.config.curseforge_api_key.clone().unwrap_or_default(),
            SettingsRow::DefaultModloader => self.config.default_modloader.clone(),
        };
        self.prompt = Some(PromptState {
            kind: PromptKind::Settings(row.key().to_string()),
            label: row.label().to_string(),
            buffer: current.clone(),
            cursor: current.chars().count(),
        });
        self.mode = Mode::Prompt;
    }

    async fn edit_instance_setting(&mut self) {
        let Some(name) = self.instance_settings_target.clone() else { return; };
        let Ok(inst) = instance::load(&self.paths, &name) else { return; };
        let (label, val, field) = match self.instance_settings_cursor {
            0 => ("Rename instance", inst.name.clone(), InstanceField::Rename),
            1 => ("RAM minimum (MB)", inst.ram_min_mb.to_string(), InstanceField::RamMin),
            2 => ("RAM maximum (MB)", inst.ram_max_mb.to_string(), InstanceField::RamMax),
            3 => ("Custom JVM args", inst.custom_jvm_args.join(" "), InstanceField::JvmArgs),
            4 => ("Java path (auto if blank)", inst.java_path.clone().unwrap_or_default(), InstanceField::JavaPath),
            _ => return,
        };
        self.prompt = Some(PromptState {
            kind: PromptKind::InstanceSetting { instance: name, field },
            label: label.into(),
            buffer: val.clone(),
            cursor: val.chars().count(),
        });
        self.mode = Mode::Prompt;
    }

    async fn launch_cursored_instance(&mut self) {
        let Some(inst) = self.instances.get(self.instances_cursor).cloned() else { return; };
        if self.installing.contains_key(&inst.name) {
            self.toast = Some("Install in progress; wait for it to finish.".into());
            return;
        }
        if self.launches.contains_key(&inst.name) {
            self.toast = Some("Already running.".into());
            return;
        }
        let Some(account) = self.active_account().cloned() else {
            self.toast = Some("Sign in via the Accounts screen first (3).".into());
            return;
        };

        let client = self.client.clone();
        let cfg = self.config.clone();
        let paths = self.paths.clone();
        let tx = self.tx.clone();
        let javas = self.javas.clone();
        let cached_session = self
            .session_cache
            .get(&account.uuid)
            .filter(|(_, expires)| std::time::Instant::now() < *expires)
            .map(|(s, _)| s.clone());

        if self.config.launch_show_logs {
            self.log_view_instance = Some(inst.name.clone());
            self.log_buffers.entry(inst.name.clone()).or_default().clear();
            self.log_scroll = 0;
            self.log_follow_tail = true;
        }
        self.toast = Some(format!("Launching {}…", inst.name));

        let inst_name = inst.name.clone();
        tokio::spawn(async move {
            if let Err(e) = launch_full_flow(client, cfg, paths, javas, inst, account, cached_session, tx.clone()).await {
                let _ = tx.send(AsyncMsg::LaunchErr { instance: inst_name, error: e.to_string() });
            }
        });
    }

    async fn confirm_browse(&mut self) {
        match self.browse_tab {
            BrowseTab::Vanilla => {
                let filtered = self.filtered_versions();
                if let Some(v) = filtered.get(self.vanilla_cursor) {
                    let id = v.id.clone();
                    self.start_new_instance_from_version(id);
                }
            }
            BrowseTab::Modpacks => {
                let Some(hit) = self.modpack_results.get(self.modpack_cursor).cloned() else { return; };
                let project_id = hit.project_id.clone();
                let client = self.client.clone();
                let tx = self.tx.clone();
                self.toast = Some(format!("Loading versions of {}…", hit.title));
                tokio::spawn(async move {
                    match modrinth::list_versions(&client, &project_id, None, None).await {
                        Ok(versions) => { let _ = tx.send(AsyncMsg::ModrinthVersionsLoaded { project_id, versions, kind: ModrinthVersionsKind::Modpack }); }
                        Err(e) => { let _ = tx.send(AsyncMsg::ModrinthVersionsErr(e.to_string())); }
                    }
                });
            }
        }
    }

    fn start_new_instance_from_version(&mut self, mc_version: String) {
        let mut wiz = NewInstanceState::default();
        wiz.mc_version = Some(mc_version);
        wiz.step = WizardStep::Name;
        self.new_instance = Some(wiz);
        self.prompt = Some(PromptState {
            kind: PromptKind::NewInstanceName,
            label: "New instance name".into(),
            buffer: String::new(),
            cursor: 0,
        });
        self.mode = Mode::Prompt;
    }

    async fn advance_wizard(&mut self) {
        let Some(mut wiz) = self.new_instance.take() else { return; };
        match wiz.step {
            WizardStep::McVersion => {
                let filtered: Vec<VersionEntry> = self.vanilla_versions.iter().filter(|v| self.show_snapshots || v.kind == "release").cloned().collect();
                let Some(v) = filtered.get(wiz.mc_cursor).cloned() else { self.new_instance = Some(wiz); return; };
                wiz.mc_version = Some(v.id);
                wiz.step = WizardStep::Loader;
                self.new_instance = Some(wiz);
            }
            WizardStep::Loader => {
                wiz.loader = match wiz.loader_cursor {
                    0 => ModLoader::Vanilla,
                    1 => ModLoader::Fabric,
                    2 => ModLoader::Quilt,
                    3 => ModLoader::NeoForge,
                    _ => ModLoader::Vanilla,
                };
                if matches!(wiz.loader, ModLoader::Vanilla) {
                    self.new_instance = Some(wiz.clone());
                    self.finalize_new_instance(wiz).await;
                } else if matches!(wiz.loader, ModLoader::Fabric) {
                    let mc = wiz.mc_version.clone().unwrap_or_default();
                    let client = self.client.clone();
                    let tx = self.tx.clone();
                    self.toast = Some("Loading Fabric loader versions…".into());
                    tokio::spawn(async move {
                        match fabric::list_loader_versions(&client, &mc).await {
                            Ok(v) => {
                                let names: Vec<String> = v.into_iter().map(|e| e.loader.version).collect();
                                let _ = tx.send(AsyncMsg::FabricLoaderVersionsLoaded(names));
                            }
                            Err(e) => { let _ = tx.send(AsyncMsg::FabricLoaderVersionsErr(e.to_string())); }
                        }
                    });
                    wiz.step = WizardStep::LoaderVersion;
                    self.new_instance = Some(wiz);
                } else {
                    self.toast = Some("Quilt/NeoForge installers not implemented yet — pick Vanilla or Fabric.".into());
                    wiz.loader = ModLoader::Vanilla;
                    self.new_instance = Some(wiz.clone());
                    self.finalize_new_instance(wiz).await;
                }
            }
            WizardStep::LoaderVersion => {
                let Some(lv) = wiz.loader_versions.get(wiz.loader_versions_cursor).cloned() else { self.new_instance = Some(wiz); return; };
                wiz.loader_version = Some(lv);
                self.finalize_new_instance(wiz.clone()).await;
                self.new_instance = Some(wiz);
            }
            WizardStep::Name => {}
        }
    }

    async fn finalize_new_instance(&mut self, wiz: NewInstanceState) {
        let Some(mc) = wiz.mc_version.clone() else { self.toast = Some("No MC version chosen.".into()); return; };
        if wiz.name.is_empty() { self.toast = Some("No name set.".into()); return; }

        let inst = Instance {
            name: wiz.name.clone(),
            minecraft_version: mc.clone(),
            loader: wiz.loader.clone(),
            loader_version: wiz.loader_version.clone(),
            launch_version_id: None,
            ram_min_mb: self.config.default_ram_min_mb,
            ram_max_mb: self.config.default_ram_max_mb,
            custom_jvm_args: vec![],
            java_path: None,
            last_played: None,
            created_at: chrono::Utc::now().to_rfc3339(),
            icon: None,
            modpack_source: None,
        };
        if let Err(e) = instance::save(&inst, &self.paths) {
            self.toast = Some(format!("Could not write instance: {e}"));
            return;
        }
        self.installing.insert(inst.name.clone(), InstallStatus { stage: "Resolving".into(), done: 0, total: 0 });
        self.mode = Mode::Normal;
        self.screen = Screen::Instances;
        self.new_instance = None;
        self.reload_instances();

        let client = self.client.clone();
        let paths = self.paths.clone();
        let parallelism = self.config.concurrent_downloads;
        let tx = self.tx.clone();
        let inst_for_install = inst.clone();
        tokio::spawn(async move {
            if let Err(e) = install_full_flow(client, paths, inst_for_install.clone(), parallelism, tx.clone()).await {
                let _ = tx.send(AsyncMsg::InstallErr { instance: inst_for_install.name, error: e.to_string() });
            }
        });
    }

    async fn confirm_mod_browser(&mut self) {
        let Some(mb) = self.mod_browser.as_mut() else { return; };
        match mb.view {
            ModBrowserView::Installed => {
                if let Some(m) = mb.installed.get(mb.installed_cursor).cloned() {
                    let _ = instance::toggle_mod(&m);
                    if let Ok(inst) = instance::load(&self.paths, &mb.instance) {
                        mb.installed = instance::list_mods(&inst, &self.paths);
                    }
                }
            }
            ModBrowserView::Search => {
                if let Some(versions) = mb.picker_versions.clone() {
                    if let Some(v) = versions.get(mb.picker_cursor).cloned() {
                        let inst_name = mb.instance.clone();
                        let Ok(inst) = instance::load(&self.paths, &inst_name) else { return; };
                        let client = self.client.clone();
                        let paths = self.paths.clone();
                        let tx = self.tx.clone();
                        tokio::spawn(async move {
                            match modrinth::install_mod(client, paths, inst, v, tx.clone()).await {
                                Ok(name) => { let _ = tx.send(AsyncMsg::ModrinthInstallDone { instance: inst_name, file_name: name }); }
                                Err(e) => { let _ = tx.send(AsyncMsg::ModrinthInstallErr(e.to_string())); }
                            }
                        });
                    }
                    mb.picker_versions = None;
                } else if let Some(hit) = mb.search_results.get(mb.search_cursor).cloned() {
                    let pid = hit.project_id.clone();
                    let inst_name = mb.instance.clone();
                    let Ok(inst) = instance::load(&self.paths, &inst_name) else { return; };
                    let loader = match inst.loader {
                        ModLoader::Vanilla => None,
                        ModLoader::Fabric => Some("fabric".to_string()),
                        ModLoader::Quilt => Some("quilt".to_string()),
                        ModLoader::NeoForge => Some("neoforge".to_string()),
                        ModLoader::Forge => Some("forge".to_string()),
                    };
                    let mc = Some(inst.minecraft_version.clone());
                    let client = self.client.clone();
                    let tx = self.tx.clone();
                    tokio::spawn(async move {
                        match modrinth::list_versions(&client, &pid, loader.as_deref(), mc.as_deref()).await {
                            Ok(v) => { let _ = tx.send(AsyncMsg::ModrinthVersionsLoaded { project_id: pid, versions: v, kind: ModrinthVersionsKind::ModBrowser }); }
                            Err(e) => { let _ = tx.send(AsyncMsg::ModrinthVersionsErr(e.to_string())); }
                        }
                    });
                }
            }
        }
    }

    async fn install_picked_modpack_version(&mut self) {
        let Some(versions) = self.modpack_versions.as_ref() else { self.mode = Mode::Normal; return; };
        let Some(v) = versions.get(self.modpack_versions_cursor).cloned() else { self.mode = Mode::Normal; return; };
        let Some(file) = v.files.iter().find(|f| f.primary).cloned().or_else(|| v.files.first().cloned()) else { return; };

        let pack_name = format!("{}-{}", instance::sanitize(&v.name), v.version_number);
        if self.paths.instance_dir(&pack_name).exists() {
            self.toast = Some(format!("Instance {pack_name:?} already exists."));
            return;
        }
        self.installing.insert(pack_name.clone(), InstallStatus { stage: "Downloading modpack".into(), done: 0, total: 0 });
        self.mode = Mode::Normal;
        self.modpack_versions = None;
        self.screen = Screen::Instances;

        let client = self.client.clone();
        let paths = self.paths.clone();
        let parallelism = self.config.concurrent_downloads;
        let tx = self.tx.clone();
        let cfg = self.config.clone();
        tokio::spawn(async move {
            match modpack_install_flow(client, paths, cfg, pack_name.clone(), file.url, parallelism, tx.clone()).await {
                Ok(_) => { let _ = tx.send(AsyncMsg::ModpackInstallDone { instance: pack_name }); }
                Err(e) => { let _ = tx.send(AsyncMsg::ModpackInstallErr { instance: pack_name, error: e.to_string() }); }
            }
        });
    }

    fn set_active_account(&mut self) {
        if let Some(a) = self.accounts.accounts.get(self.accounts_cursor).cloned() {
            self.accounts.active_uuid = Some(a.uuid.clone());
            let _ = self.accounts.save(&self.paths);
            self.toast = Some(format!("Active account: {}", a.username));
        }
    }

    pub fn reload_instances(&mut self) {
        self.instances = instance::list(&self.paths).unwrap_or_default();
        if self.instances_cursor >= self.instances.len() {
            self.instances_cursor = self.instances.len().saturating_sub(1);
        }
    }

    pub async fn tick(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            self.handle_async(msg).await;
        }
    }

    async fn handle_async(&mut self, msg: AsyncMsg) {
        match msg {
            AsyncMsg::VersionManifestLoaded(v) => self.vanilla_versions = v,
            AsyncMsg::VersionManifestErr(e) => self.toast = Some(format!("Manifest error: {e}")),
            AsyncMsg::InstallProgress { instance, stage, done, total } => {
                self.installing.insert(instance, InstallStatus { stage, done, total });
            }
            AsyncMsg::InstallDone { instance } => {
                self.installing.remove(&instance);
                self.toast = Some(format!("Installed {instance}"));
                self.reload_instances();
            }
            AsyncMsg::InstallErr { instance, error } => {
                self.installing.remove(&instance);
                self.toast = Some(format!("Install of {instance} failed: {error}"));
            }
            AsyncMsg::AuthDeviceCode { user_code, verification_uri, expires_in } => {
                self.device_code = Some(DeviceCodeState { user_code, verification_uri, started_at: std::time::Instant::now(), expires_in });
                self.mode = Mode::DeviceCode;
            }
            AsyncMsg::AuthDone(account) => {
                self.toast = Some(format!("Signed in as {}", account.username));
                self.accounts = Accounts::load(&self.paths).unwrap_or_default();
                self.device_code = None;
                self.mode = Mode::Normal;
            }
            AsyncMsg::AuthErr(e) => {
                self.toast = Some(format!("Auth failed: {e}"));
                self.device_code = None;
                self.mode = Mode::Normal;
            }
            AsyncMsg::LaunchStarted { instance, pid } => {
                self.launches.insert(instance.clone(), LaunchStatus { pid, started_at: std::time::Instant::now() });
                self.toast = Some(format!("{instance} running (pid {pid})"));
            }
            AsyncMsg::LaunchExited { instance, code } => {
                self.launches.remove(&instance);
                self.toast = Some(format!("{instance} exited with code {:?}", code));
                if let Ok(mut inst) = instance::load(&self.paths, &instance) {
                    inst.last_played = Some(chrono::Utc::now().to_rfc3339());
                    let _ = instance::save(&inst, &self.paths);
                    self.reload_instances();
                }
            }
            AsyncMsg::LaunchLogLine { instance, line } => {
                let buf = self.log_buffers.entry(instance).or_default();
                buf.push_back(line);
                while buf.len() > LOG_RING { buf.pop_front(); }
            }
            AsyncMsg::LaunchErr { instance, error } => {
                self.launches.remove(&instance);
                self.toast = Some(format!("Launch failed: {error}"));
                if let Some(uuid) = self.accounts.active_uuid.clone() {
                    self.session_cache.remove(&uuid);
                }
                let buf = self.log_buffers.entry(instance).or_default();
                buf.push_back(format!("ERROR: {error}"));
            }
            AsyncMsg::SessionRefreshed { uuid, session } => {
                let expires = std::time::Instant::now() + SESSION_TTL;
                self.session_cache.insert(uuid, (session, expires));
            }
            AsyncMsg::ModrinthSearchResults { query_id, hits } => {
                if self.mode == Mode::ModBrowser
                    && let Some(mb) = self.mod_browser.as_mut()
                    && mb.search_query_id == query_id
                {
                    mb.search_results = hits;
                    mb.search_cursor = 0;
                } else if self.modpack_query_id == query_id {
                    self.modpack_results = hits;
                    self.modpack_cursor = 0;
                }
            }
            AsyncMsg::ModrinthSearchErr(e) => self.toast = Some(format!("Search error: {e}")),
            AsyncMsg::ModrinthVersionsLoaded { project_id: _, versions, kind } => match kind {
                ModrinthVersionsKind::ModBrowser => {
                    if let Some(mb) = self.mod_browser.as_mut() {
                        mb.picker_versions = Some(versions);
                        mb.picker_cursor = 0;
                    }
                }
                ModrinthVersionsKind::Modpack => {
                    self.modpack_versions = Some(versions);
                    self.modpack_versions_cursor = 0;
                    if self.screen == Screen::Browse && self.browse_tab == BrowseTab::Modpacks {
                        self.mode = Mode::ModpackVersionPicker;
                    }
                }
            },
            AsyncMsg::ModrinthVersionsErr(e) => self.toast = Some(format!("Versions error: {e}")),
            AsyncMsg::ModrinthInstallDone { instance, file_name } => {
                self.toast = Some(format!("Installed mod {file_name}"));
                if let Some(mb) = self.mod_browser.as_mut()
                    && mb.instance == instance
                    && let Ok(inst) = instance::load(&self.paths, &instance)
                {
                    mb.installed = instance::list_mods(&inst, &self.paths);
                }
            }
            AsyncMsg::ModrinthInstallErr(e) => self.toast = Some(format!("Mod install failed: {e}")),
            AsyncMsg::ModpackInstallProgress { instance, stage, done, total } => {
                self.installing.insert(instance, InstallStatus { stage, done, total });
            }
            AsyncMsg::ModpackInstallDone { instance } => {
                self.installing.remove(&instance);
                self.toast = Some(format!("Modpack {instance} installed"));
                self.reload_instances();
            }
            AsyncMsg::ModpackInstallErr { instance, error } => {
                self.installing.remove(&instance);
                self.toast = Some(format!("Modpack install failed: {error}"));
            }
            AsyncMsg::VersionDetailsLoaded { id: _, details: _ } => {}
            AsyncMsg::VersionDetailsErr(e) => self.toast = Some(format!("Version details error: {e}")),
            AsyncMsg::Toast(t) => self.toast = Some(t),
            AsyncMsg::FabricLoaderVersionsLoaded(versions) => {
                if let Some(w) = self.new_instance.as_mut() {
                    w.loader_versions = versions;
                    w.loader_versions_cursor = 0;
                }
            }
            AsyncMsg::FabricLoaderVersionsErr(e) => self.toast = Some(format!("Fabric: {e}")),
            AsyncMsg::Error(e) => self.toast = Some(e),
            AsyncMsg::InstanceDirOpened(_) => {}
        }
    }
}

fn move_cursor_in_list(cursor: &mut usize, len: usize, dir: i32, step: usize) {
    if len == 0 { *cursor = 0; return; }
    if dir > 0 { *cursor = (*cursor + step).min(len - 1); }
    else { *cursor = cursor.saturating_sub(step); }
}

fn next_screen(s: Screen) -> Screen {
    match s {
        Screen::Instances => Screen::Browse,
        Screen::Browse => Screen::Accounts,
        Screen::Accounts => Screen::News,
        Screen::News => Screen::Settings,
        Screen::Settings => Screen::Instances,
    }
}
fn prev_screen(s: Screen) -> Screen {
    match s {
        Screen::Instances => Screen::Settings,
        Screen::Browse => Screen::Instances,
        Screen::Accounts => Screen::Browse,
        Screen::News => Screen::Accounts,
        Screen::Settings => Screen::News,
    }
}

fn char_byte_index(s: &str, char_pos: usize) -> usize {
    s.char_indices().nth(char_pos).map(|(i, _)| i).unwrap_or(s.len())
}

fn spawn_open_dir(path: &std::path::Path) {
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

async fn install_full_flow(
    client: reqwest::Client,
    paths: DataPaths,
    inst: Instance,
    parallelism: usize,
    tx: UnboundedSender<AsyncMsg>,
) -> Result<()> {
    let manifest = mojang::fetch_manifest(&client).await?;
    let entry = manifest
        .versions
        .iter()
        .find(|v| v.id == inst.minecraft_version)
        .ok_or_else(|| anyhow::anyhow!("MC version {} not in manifest", inst.minecraft_version))?
        .clone();
    let vanilla = mojang::fetch_version_details(&client, &paths, &entry).await?;

    let mut launch_id = inst.minecraft_version.clone();

    if matches!(inst.loader, ModLoader::Fabric) {
        let lv = inst
            .loader_version
            .clone()
            .ok_or_else(|| anyhow::anyhow!("no Fabric loader_version on instance"))?;
        let fabric_id = fabric::install_fabric_for_instance(
            client.clone(),
            paths.clone(),
            parallelism,
            inst.name.clone(),
            inst.minecraft_version.clone(),
            lv,
            tx.clone(),
        )
        .await?;
        launch_id = fabric_id;
    } else {
        mojang::run_install(
            client.clone(),
            paths.clone(),
            vanilla.clone(),
            parallelism,
            inst.name.clone(),
            tx.clone(),
        )
        .await?;
    }

    let mut updated = inst.clone();
    updated.launch_version_id = Some(launch_id);
    instance::save(&updated, &paths)?;

    let _ = tx.send(AsyncMsg::InstallDone { instance: inst.name });
    Ok(())
}

async fn launch_full_flow(
    client: reqwest::Client,
    cfg: Config,
    paths: DataPaths,
    javas: Vec<JavaInstall>,
    inst: Instance,
    account: AuthAccount,
    cached_session: Option<LiveSession>,
    tx: UnboundedSender<AsyncMsg>,
) -> Result<()> {
    let session = if let Some(s) = cached_session {
        s
    } else {
        let s = crate::auth::refresh_session(&client, &cfg, &paths, &account).await?;
        let _ = tx.send(AsyncMsg::SessionRefreshed { uuid: account.uuid.clone(), session: s.clone() });
        s
    };
    let launch_id = inst.launch_id().to_string();
    let details = mojang::load_version_details_from_disk(&paths, &launch_id).await?;
    let final_details = if let Some(parent_id) = &details.inherits_from {
        let parent = mojang::load_version_details_from_disk(&paths, parent_id).await?;
        mojang::merge_inherited(details, parent)
    } else {
        details
    };

    let java = if let Some(custom) = inst.java_path.as_deref().filter(|s| !s.is_empty()) {
        java::probe(std::path::Path::new(custom))?
    } else if let Some(custom) = cfg.default_java_path.as_deref().filter(|s| !s.is_empty()) {
        java::probe(std::path::Path::new(custom))?
    } else {
        java::pick_for_version(&javas, &inst.minecraft_version)
            .ok_or_else(|| anyhow::anyhow!("no Java install detected — set one in Settings"))?
    };

    let plan = launch::build_launch_plan(&paths, &cfg, &inst, &java, &final_details, &session)?;
    let log_path = launch::launch_log_path(&paths, &inst);
    launch::run(plan, inst.name, log_path, tx).await?;
    Ok(())
}

async fn modpack_install_flow(
    client: reqwest::Client,
    paths: DataPaths,
    cfg: Config,
    instance_name: String,
    pack_url: String,
    parallelism: usize,
    tx: UnboundedSender<AsyncMsg>,
) -> Result<()> {
    let placeholder = Instance {
        name: instance_name.clone(),
        minecraft_version: "0.0.0".into(),
        loader: ModLoader::Vanilla,
        loader_version: None,
        launch_version_id: None,
        ram_min_mb: cfg.default_ram_min_mb,
        ram_max_mb: cfg.default_ram_max_mb,
        custom_jvm_args: vec![],
        java_path: None,
        last_played: None,
        created_at: chrono::Utc::now().to_rfc3339(),
        icon: None,
        modpack_source: Some("modrinth".into()),
    };
    instance::save(&placeholder, &paths)?;

    let info = modrinth::install_modpack(
        client.clone(),
        paths.clone(),
        instance_name.clone(),
        pack_url,
        parallelism,
        tx.clone(),
    )
    .await?;

    let mut inst = instance::load(&paths, &instance_name)?;
    inst.minecraft_version = info.mc_version.clone();
    if let Some(fl) = info.fabric_loader.clone() {
        inst.loader = ModLoader::Fabric;
        inst.loader_version = Some(fl);
    } else if info.neoforge_loader.is_some() || info.forge_loader.is_some() {
        return Err(anyhow::anyhow!("modpack requires NeoForge/Forge — not yet supported"));
    }
    inst.modpack_source = Some(info.name);
    instance::save(&inst, &paths)?;

    install_full_flow(client, paths, inst, parallelism, tx).await
}
