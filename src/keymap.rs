use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Quit,
    GoTo(Screen),
    NextScreen,
    PrevScreen,
    Help,
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    PageUp,
    PageDown,
    Top,
    Bottom,
    Confirm,
    Cancel,
    Delete,
    NewItem,
    Rename,
    Duplicate,
    Search,
    InstanceMods,
    InstanceSettings,
    InstanceOpenDir,
    InstanceLogs,
    Refresh,
    Toggle,
    Save,
    SubmitPrompt,
    BrowseTabNext,
    ToggleSnapshots,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Screen { Instances, Browse, Accounts, News, Settings }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    Normal,
    Help,
    Confirm,
    Prompt,
    DeviceCode,
    Logs,
    ModBrowser,
    InstanceSettingsModal,
    LoaderPicker,
    ModpackVersionPicker,
}

pub fn match_key(ev: &KeyEvent, mode: Mode) -> Option<Action> {
    let ctrl = ev.modifiers.contains(KeyModifiers::CONTROL);

    match mode {
        Mode::Prompt => {
            return match ev.code {
                KeyCode::Esc => Some(Action::Cancel),
                KeyCode::Enter => Some(Action::SubmitPrompt),
                _ => None,
            };
        }
        Mode::DeviceCode => {
            return match ev.code {
                KeyCode::Esc | KeyCode::Char('q') => Some(Action::Cancel),
                _ => None,
            };
        }
        Mode::Confirm => {
            return match ev.code {
                KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => Some(Action::Confirm),
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => Some(Action::Cancel),
                _ => None,
            };
        }
        Mode::Help => {
            return match ev.code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('?') => Some(Action::Cancel),
                KeyCode::Up | KeyCode::Char('k') => Some(Action::MoveUp),
                KeyCode::Down | KeyCode::Char('j') => Some(Action::MoveDown),
                _ => None,
            };
        }
        Mode::Logs => {
            return match ev.code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('L') => Some(Action::Cancel),
                KeyCode::Up | KeyCode::Char('k') => Some(Action::MoveUp),
                KeyCode::Down | KeyCode::Char('j') => Some(Action::MoveDown),
                KeyCode::PageUp => Some(Action::PageUp),
                KeyCode::PageDown => Some(Action::PageDown),
                KeyCode::Home | KeyCode::Char('g') => Some(Action::Top),
                KeyCode::End | KeyCode::Char('G') => Some(Action::Bottom),
                _ => None,
            };
        }
        Mode::ModBrowser => {
            return match ev.code {
                KeyCode::Esc | KeyCode::Char('q') => Some(Action::Cancel),
                KeyCode::Enter => Some(Action::Confirm),
                KeyCode::Tab => Some(Action::BrowseTabNext),
                KeyCode::Up | KeyCode::Char('k') => Some(Action::MoveUp),
                KeyCode::Down | KeyCode::Char('j') => Some(Action::MoveDown),
                KeyCode::Left | KeyCode::Char('h') => Some(Action::MoveLeft),
                KeyCode::Right | KeyCode::Char('l') => Some(Action::MoveRight),
                KeyCode::PageUp => Some(Action::PageUp),
                KeyCode::PageDown => Some(Action::PageDown),
                KeyCode::Char('/') => Some(Action::Search),
                KeyCode::Char('d') | KeyCode::Delete => Some(Action::Delete),
                KeyCode::Char(' ') => Some(Action::Toggle),
                KeyCode::Char('s') if ctrl => Some(Action::Save),
                _ => None,
            };
        }
        Mode::LoaderPicker => {
            return match ev.code {
                KeyCode::Esc | KeyCode::Char('q') => Some(Action::Cancel),
                KeyCode::Enter => Some(Action::Confirm),
                KeyCode::Up | KeyCode::Char('k') => Some(Action::MoveUp),
                KeyCode::Down | KeyCode::Char('j') => Some(Action::MoveDown),
                KeyCode::Left | KeyCode::Char('h') => Some(Action::MoveLeft),
                KeyCode::Right | KeyCode::Char('l') => Some(Action::MoveRight),
                KeyCode::PageUp => Some(Action::PageUp),
                KeyCode::PageDown => Some(Action::PageDown),
                KeyCode::Char('/') => Some(Action::Search),
                KeyCode::Char('S') => Some(Action::ToggleSnapshots),
                _ => None,
            };
        }
        Mode::InstanceSettingsModal | Mode::ModpackVersionPicker => {
            return match ev.code {
                KeyCode::Esc | KeyCode::Char('q') => Some(Action::Cancel),
                KeyCode::Enter => Some(Action::Confirm),
                KeyCode::Up | KeyCode::Char('k') => Some(Action::MoveUp),
                KeyCode::Down | KeyCode::Char('j') => Some(Action::MoveDown),
                KeyCode::Left | KeyCode::Char('h') => Some(Action::MoveLeft),
                KeyCode::Right | KeyCode::Char('l') => Some(Action::MoveRight),
                KeyCode::PageUp => Some(Action::PageUp),
                KeyCode::PageDown => Some(Action::PageDown),
                KeyCode::Char('s') if ctrl => Some(Action::Save),
                _ => None,
            };
        }
        Mode::Normal => {}
    }

    match ev.code {
        KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Char('?') => Some(Action::Help),
        KeyCode::Char('1') => Some(Action::GoTo(Screen::Instances)),
        KeyCode::Char('2') => Some(Action::GoTo(Screen::Browse)),
        KeyCode::Char('3') => Some(Action::GoTo(Screen::Accounts)),
        KeyCode::Char('4') => Some(Action::GoTo(Screen::News)),
        KeyCode::Char('5') => Some(Action::GoTo(Screen::Settings)),
        KeyCode::Tab => Some(Action::NextScreen),
        KeyCode::BackTab => Some(Action::PrevScreen),
        KeyCode::Up | KeyCode::Char('k') => Some(Action::MoveUp),
        KeyCode::Down | KeyCode::Char('j') => Some(Action::MoveDown),
        KeyCode::Left | KeyCode::Char('h') => Some(Action::MoveLeft),
        KeyCode::Right | KeyCode::Char('l') => Some(Action::MoveRight),
        KeyCode::PageUp => Some(Action::PageUp),
        KeyCode::PageDown => Some(Action::PageDown),
        KeyCode::Home | KeyCode::Char('g') => Some(Action::Top),
        KeyCode::End | KeyCode::Char('G') => Some(Action::Bottom),
        KeyCode::Enter => Some(Action::Confirm),
        KeyCode::Esc => Some(Action::Cancel),
        KeyCode::Char('n') => Some(Action::NewItem),
        KeyCode::Char('d') | KeyCode::Delete => Some(Action::Delete),
        KeyCode::Char('r') => Some(Action::Rename),
        KeyCode::Char('D') => Some(Action::Duplicate),
        KeyCode::Char('m') => Some(Action::InstanceMods),
        KeyCode::Char('s') => Some(Action::InstanceSettings),
        KeyCode::Char('o') => Some(Action::InstanceOpenDir),
        KeyCode::Char('L') => Some(Action::InstanceLogs),
        KeyCode::Char('R') => Some(Action::Refresh),
        KeyCode::Char(' ') => Some(Action::Toggle),
        KeyCode::Char('/') => Some(Action::Search),
        KeyCode::Char('t') => Some(Action::BrowseTabNext),
        KeyCode::Char('S') => Some(Action::ToggleSnapshots),
        _ => None,
    }
}

pub fn cheatsheet() -> &'static [(&'static str, &'static str, &'static str)] {
    &[
        ("Global", "1-5 / Tab / Shift+Tab", "switch sidebar screen"),
        ("Global", "?", "open help"),
        ("Global", "q", "quit"),
        ("Global", "Esc", "close overlay / cancel"),
        ("Movement", "↑/↓ or k/j", "move cursor"),
        ("Movement", "PgUp/PgDn", "page"),
        ("Movement", "g/G", "jump top / bottom"),
        ("Instances", "Enter", "launch the cursored instance"),
        ("Instances", "n", "create a new instance"),
        ("Instances", "d / Del", "delete the cursored instance (confirm)"),
        ("Instances", "r", "rename"),
        ("Instances", "D", "duplicate"),
        ("Instances", "m", "open mod browser for the instance"),
        ("Instances", "s", "edit instance settings (RAM / JVM / Java)"),
        ("Instances", "o", "open instance dir in file manager"),
        ("Instances", "L", "open last launch log"),
        ("Browse", "t", "switch tab (Vanilla ↔ Modpacks)"),
        ("Browse", "S", "toggle snapshot visibility (Vanilla)"),
        ("Browse", "/", "search"),
        ("Browse", "Enter", "create instance / install modpack"),
        ("Accounts", "n", "sign in via Microsoft device-code flow"),
        ("Accounts", "Enter", "set the cursored account as active"),
        ("Accounts", "d", "remove account (confirm)"),
        ("Settings", "Enter", "edit the cursored setting"),
    ]
}
