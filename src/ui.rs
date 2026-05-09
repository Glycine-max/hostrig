use crate::app::{
    settings_rows, App, BrowseTab, ModBrowserView, NewInstanceState, SettingsRow, WizardStep,
};
use crate::instance::ModLoader;
use crate::keymap::{Mode, Screen};
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
};
use ratatui::Frame;

const ACCENT: Color = Color::Cyan;
const MUTED: Color = Color::DarkGray;

pub fn render(f: &mut Frame, app: &mut App) {
    let area = f.area();

    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(area);

    render_top_bar(f, app, outer[0]);

    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(14), Constraint::Min(0)])
        .split(outer[1]);

    render_sidebar(f, app, body[0]);
    render_main(f, app, body[1]);

    render_status(f, app, outer[2]);
    render_hints(f, app, outer[3]);

    render_overlays(f, app);
}

fn render_top_bar(f: &mut Frame, app: &App, area: Rect) {
    let mut spans = vec![
        Span::styled("HostRig", Style::default().fg(ACCENT).bold()),
        Span::raw("  "),
        Span::styled(format!("v{}", env!("CARGO_PKG_VERSION")), Style::default().fg(MUTED)),
    ];
    if app.paths.portable {
        spans.push(Span::raw("  "));
        spans.push(Span::styled("[portable]", Style::default().fg(Color::Green)));
    } else {
        spans.push(Span::raw("  "));
        spans.push(Span::styled("[xdg]", Style::default().fg(Color::Yellow)));
    }
    spans.push(Span::raw("  "));
    if let Some(a) = app.active_account() {
        spans.push(Span::raw("Active: "));
        spans.push(Span::styled(a.username.clone(), Style::default().fg(Color::Green).bold()));
    } else {
        spans.push(Span::styled("(no account — press 3 then n to sign in)", Style::default().fg(Color::Yellow)));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_sidebar(f: &mut Frame, app: &App, area: Rect) {
    let entries = [
        (Screen::Instances, "1", "Instances"),
        (Screen::Browse,    "2", "Browse"),
        (Screen::Accounts,  "3", "Accounts"),
        (Screen::News,      "4", "News"),
        (Screen::Settings,  "5", "Settings"),
    ];
    let mut lines: Vec<Line> = Vec::new();
    for (s, key, label) in entries {
        let active = s == app.screen;
        let style = if active {
            Style::default().fg(Color::Black).bg(ACCENT).bold()
        } else {
            Style::default().fg(Color::Gray)
        };
        let prefix = Span::styled(format!(" {key} "), Style::default().fg(MUTED));
        let body = Span::styled(format!("{label:<10}"), style);
        lines.push(Line::from(vec![prefix, body]));
    }
    let block = Block::default()
        .borders(Borders::RIGHT)
        .border_style(Style::default().fg(MUTED));
    f.render_widget(Paragraph::new(lines).block(block), area);
}

fn render_main(f: &mut Frame, app: &mut App, area: Rect) {
    match app.screen {
        Screen::Instances => render_instances(f, app, area),
        Screen::Browse => render_browse(f, app, area),
        Screen::Accounts => render_accounts(f, app, area),
        Screen::News => render_news(f, app, area),
        Screen::Settings => render_settings(f, app, area),
    }
}

fn render_instances(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Instances ")
        .border_style(Style::default().fg(MUTED))
        .border_type(BorderType::Plain);

    if app.instances.is_empty() {
        let p = Paragraph::new(vec![
            Line::from(""),
            Line::from(Span::styled("No instances yet.", Style::default().fg(Color::Yellow))),
            Line::from(""),
            Line::from("Press n to create a new instance, or go to Browse (2) to install a modpack."),
        ])
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true })
        .block(block);
        f.render_widget(p, area);
        return;
    }

    let mut items: Vec<ListItem> = Vec::with_capacity(app.instances.len());
    for inst in &app.instances {
        let mut line: Vec<Span> = Vec::new();
        line.push(Span::styled(format!("{:<24}", truncate(&inst.name, 24)), Style::default().bold()));
        line.push(Span::raw(" "));
        line.push(Span::styled(format!("{:<10}", truncate(&inst.minecraft_version, 10)), Style::default().fg(Color::White)));
        line.push(Span::raw(" "));
        line.push(Span::styled(format!("{:<10}", inst.loader.label()), loader_style(&inst.loader)));
        line.push(Span::raw(" "));
        if let Some(install) = app.installing.get(&inst.name) {
            line.push(Span::styled(
                format!("{} {}/{}", truncate(&install.stage, 30), install.done, install.total),
                Style::default().fg(Color::Yellow),
            ));
        } else if app.launches.contains_key(&inst.name) {
            line.push(Span::styled("running", Style::default().fg(Color::Green).bold()));
        } else if let Some(t) = &inst.last_played {
            line.push(Span::styled(format!("last: {}", short_time(t)), Style::default().fg(MUTED)));
        }
        items.push(ListItem::new(Line::from(line)));
    }
    let mut state = ListState::default();
    state.select(Some(app.instances_cursor));
    let list = List::new(items)
        .block(block)
        .highlight_style(Style::default().bg(ACCENT).fg(Color::Black).bold())
        .highlight_symbol(" ");
    f.render_stateful_widget(list, area, &mut state);
}

fn loader_style(l: &ModLoader) -> Style {
    match l {
        ModLoader::Vanilla => Style::default().fg(Color::Gray),
        ModLoader::Fabric => Style::default().fg(Color::Magenta),
        ModLoader::Quilt => Style::default().fg(Color::LightMagenta),
        ModLoader::NeoForge => Style::default().fg(Color::Red),
        ModLoader::Forge => Style::default().fg(Color::DarkGray),
    }
}

fn render_browse(f: &mut Frame, app: &App, area: Rect) {
    let v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(0)])
        .split(area);

    let tab_line = Line::from(vec![
        tab_span("Vanilla", app.browse_tab == BrowseTab::Vanilla),
        Span::raw("  "),
        tab_span("Modpacks (Modrinth)", app.browse_tab == BrowseTab::Modpacks),
        Span::raw("    "),
        Span::styled("[t to switch · S toggles snapshots · / search · Enter installs]", Style::default().fg(MUTED)),
    ]);
    f.render_widget(Paragraph::new(tab_line), v[0]);

    match app.browse_tab {
        BrowseTab::Vanilla => render_vanilla_list(f, app, v[1]),
        BrowseTab::Modpacks => render_modpack_list(f, app, v[1]),
    }
}

fn tab_span(text: &str, active: bool) -> Span<'_> {
    if active {
        Span::styled(format!(" {text} "), Style::default().fg(Color::Black).bg(ACCENT).bold())
    } else {
        Span::styled(format!(" {text} "), Style::default().fg(MUTED))
    }
}

fn render_vanilla_list(f: &mut Frame, app: &App, area: Rect) {
    let title = if app.show_snapshots { " Versions (release + snapshot) " } else { " Versions (release only) " };
    let block = Block::default().borders(Borders::ALL).title(title).border_style(Style::default().fg(MUTED));

    let filtered = app.filtered_versions();
    if filtered.is_empty() {
        let p = Paragraph::new("Loading version manifest…")
            .alignment(Alignment::Center)
            .block(block);
        f.render_widget(p, area);
        return;
    }
    let items: Vec<ListItem> = filtered
        .iter()
        .map(|v| {
            let kind = match v.kind.as_str() {
                "release" => Span::styled(" release  ", Style::default().fg(Color::Green)),
                "snapshot" => Span::styled(" snapshot ", Style::default().fg(Color::Yellow)),
                "old_alpha" | "old_beta" => Span::styled(" classic  ", Style::default().fg(Color::Magenta)),
                _ => Span::raw(" ?        "),
            };
            let line = Line::from(vec![
                Span::styled(format!("{:<14}", v.id), Style::default().bold()),
                kind,
                Span::raw(" "),
                Span::styled(short_time(&v.release_time), Style::default().fg(MUTED)),
            ]);
            ListItem::new(line)
        })
        .collect();
    let mut state = ListState::default();
    state.select(Some(app.vanilla_cursor.min(filtered.len().saturating_sub(1))));
    let list = List::new(items)
        .block(block)
        .highlight_style(Style::default().bg(ACCENT).fg(Color::Black).bold());
    f.render_stateful_widget(list, area, &mut state);
}

fn render_modpack_list(f: &mut Frame, app: &App, area: Rect) {
    let title = if app.modpack_query.is_empty() {
        " Modpacks — press / to search ".to_string()
    } else {
        format!(" Modpacks — \"{}\" ({} hits) ", app.modpack_query, app.modpack_results.len())
    };
    let block = Block::default().borders(Borders::ALL).title(title).border_style(Style::default().fg(MUTED));

    if app.modpack_results.is_empty() {
        let body = if app.modpack_query.is_empty() { "Press / to search Modrinth modpacks." } else { "No results." };
        f.render_widget(Paragraph::new(body).alignment(Alignment::Center).block(block), area);
        return;
    }

    let items: Vec<ListItem> = app
        .modpack_results
        .iter()
        .map(|h| {
            let line = Line::from(vec![
                Span::styled(format!("{:<28}", truncate(&h.title, 28)), Style::default().bold()),
                Span::raw(" "),
                Span::styled(format!("{:>9} dl", human_count(h.downloads)), Style::default().fg(MUTED)),
                Span::raw("  "),
                Span::styled(truncate(&h.description, 60).to_string(), Style::default().fg(Color::Gray)),
            ]);
            ListItem::new(line)
        })
        .collect();
    let mut state = ListState::default();
    state.select(Some(app.modpack_cursor.min(app.modpack_results.len().saturating_sub(1))));
    let list = List::new(items).block(block).highlight_style(Style::default().bg(ACCENT).fg(Color::Black).bold());
    f.render_stateful_widget(list, area, &mut state);
}

fn render_accounts(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default().borders(Borders::ALL).title(" Accounts ").border_style(Style::default().fg(MUTED));
    let empty_id = app.config.ms_client_id.trim().is_empty();
    let bundled_id = app.config.ms_client_id == crate::auth::PLACEHOLDER_MS_CLIENT_ID;
    if app.accounts.accounts.is_empty() {
        let mut body = vec![
            Line::from(""),
            Line::from(Span::styled("No Microsoft accounts.", Style::default().fg(Color::Yellow))),
            Line::from(""),
            Line::from("Press n to start the device-code sign-in flow."),
            Line::from(""),
            Line::from(Span::styled("Refresh tokens are stored in your OS keyring (default).", Style::default().fg(MUTED))),
        ];
        if empty_id {
            body.push(Line::from(""));
            body.push(Line::from(Span::styled(
                "⚠ Microsoft client ID is empty — set one in Settings (5) before signing in.",
                Style::default().fg(Color::Red).bold(),
            )));
        } else if bundled_id {
            body.push(Line::from(""));
            body.push(Line::from(Span::styled(
                "Using the bundled Mojang Launcher client ID — consent screen will say",
                Style::default().fg(MUTED),
            )));
            body.push(Line::from(Span::styled(
                "\"Minecraft Launcher\". Register your own Azure app if you want \"HostRig\".",
                Style::default().fg(MUTED),
            )));
        }
        let p = Paragraph::new(body).alignment(Alignment::Center).block(block);
        f.render_widget(p, area);
        return;
    }
    let items: Vec<ListItem> = app.accounts.accounts.iter().map(|a| {
        let active = app.accounts.active_uuid.as_deref() == Some(&a.uuid);
        let marker = if active { "● " } else { "  " };
        ListItem::new(Line::from(vec![
            Span::styled(marker, Style::default().fg(Color::Green)),
            Span::styled(format!("{:<20}", truncate(&a.username, 20)), Style::default().bold()),
            Span::raw("  "),
            Span::styled(a.uuid.clone(), Style::default().fg(MUTED)),
            Span::raw("  "),
            Span::styled(format!("last: {}", short_time(&a.last_used)), Style::default().fg(MUTED)),
        ]))
    }).collect();
    let mut state = ListState::default();
    state.select(Some(app.accounts_cursor.min(app.accounts.accounts.len().saturating_sub(1))));
    let list = List::new(items).block(block).highlight_style(Style::default().bg(ACCENT).fg(Color::Black).bold());
    f.render_stateful_widget(list, area, &mut state);
}

fn render_news(f: &mut Frame, _app: &App, area: Rect) {
    let block = Block::default().borders(Borders::ALL).title(" News ").border_style(Style::default().fg(MUTED));
    let body = vec![
        Line::from(""),
        Line::from(Span::styled("News feed not implemented yet.", Style::default().fg(Color::Yellow))),
        Line::from(""),
        Line::from("Future versions will pull Mojang patch notes / Modrinth project updates here."),
    ];
    f.render_widget(Paragraph::new(body).alignment(Alignment::Center).block(block), area);
}

fn render_settings(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default().borders(Borders::ALL).title(" Settings ").border_style(Style::default().fg(MUTED));
    let rows = settings_rows();
    let items: Vec<ListItem> = rows.iter().map(|r| {
        let value = format_setting(app, r);
        ListItem::new(Line::from(vec![
            Span::styled(format!("{:<36}", r.label()), Style::default().bold()),
            Span::raw(" "),
            Span::styled(value, Style::default().fg(Color::Gray)),
        ]))
    }).collect();
    let mut state = ListState::default();
    state.select(Some(app.settings_cursor));
    let list = List::new(items).block(block).highlight_style(Style::default().bg(ACCENT).fg(Color::Black).bold());
    f.render_stateful_widget(list, area, &mut state);
}

fn format_setting(app: &App, row: &SettingsRow) -> String {
    match row {
        SettingsRow::DefaultRamMin => app.config.default_ram_min_mb.to_string(),
        SettingsRow::DefaultRamMax => app.config.default_ram_max_mb.to_string(),
        SettingsRow::DefaultJvmArgs => if app.config.default_jvm_args.is_empty() { "(none)".into() } else { app.config.default_jvm_args.join(" ") },
        SettingsRow::UseKeyring => app.config.use_keyring.to_string(),
        SettingsRow::DefaultJavaPath => app.config.default_java_path.clone().unwrap_or_else(|| "(auto)".into()),
        SettingsRow::LaunchShowLogs => app.config.launch_show_logs.to_string(),
        SettingsRow::ConcurrentDownloads => app.config.concurrent_downloads.to_string(),
        SettingsRow::MsClientId => app.config.ms_client_id.clone(),
        SettingsRow::CurseforgeApiKey => app.config.curseforge_api_key.clone().map(|_| "(set)".into()).unwrap_or_else(|| "(unset)".into()),
        SettingsRow::DefaultModloader => app.config.default_modloader.clone(),
    }
}

fn render_status(f: &mut Frame, app: &App, area: Rect) {
    let mut spans: Vec<Span> = Vec::new();
    if let Some((name, status)) = app.installing.iter().next() {
        let pct = if status.total > 0 { format!("{:>3}%", (status.done * 100) / status.total) } else { "...".into() };
        spans.push(Span::styled(format!("⏳ {name}: {} {} {}/{}", status.stage, pct, status.done, status.total), Style::default().fg(Color::Yellow)));
    } else if let Some(toast) = &app.toast {
        spans.push(Span::styled(toast.clone(), Style::default().fg(Color::Cyan)));
    } else {
        spans.push(Span::styled(format!("{} instance(s)", app.instances.len()), Style::default().fg(MUTED)));
        spans.push(Span::raw("    "));
        spans.push(Span::styled(format!("{} java install(s)", app.javas.len()), Style::default().fg(MUTED)));
        spans.push(Span::raw("    "));
        spans.push(Span::styled(format!("data: {}", app.paths.root.display()), Style::default().fg(MUTED)));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_hints(f: &mut Frame, app: &App, area: Rect) {
    let hints: Vec<Span> = match app.mode {
        Mode::Normal => match app.screen {
            Screen::Instances => vec![
                hint_key("Enter"), hint_text("launch  "),
                hint_key("n"), hint_text("new  "),
                hint_key("d"), hint_text("delete  "),
                hint_key("r"), hint_text("rename  "),
                hint_key("D"), hint_text("dupe  "),
                hint_key("m"), hint_text("mods  "),
                hint_key("s"), hint_text("settings  "),
                hint_key("L"), hint_text("logs  "),
                hint_key("o"), hint_text("open dir  "),
                hint_key("?"), hint_text("help  "),
                hint_key("q"), hint_text("quit"),
            ],
            Screen::Browse => vec![
                hint_key("t"), hint_text("tab  "),
                hint_key("/"), hint_text("search  "),
                hint_key("Enter"), hint_text("install  "),
                hint_key("S"), hint_text("snapshots  "),
                hint_key("?"), hint_text("help  "),
                hint_key("q"), hint_text("quit"),
            ],
            Screen::Accounts => vec![
                hint_key("n"), hint_text("sign in  "),
                hint_key("Enter"), hint_text("set active  "),
                hint_key("d"), hint_text("remove  "),
                hint_key("?"), hint_text("help  "),
                hint_key("q"), hint_text("quit"),
            ],
            Screen::Settings => vec![
                hint_key("Enter"), hint_text("edit  "),
                hint_key("?"), hint_text("help  "),
                hint_key("q"), hint_text("quit"),
            ],
            Screen::News => vec![hint_key("?"), hint_text("help  "), hint_key("q"), hint_text("quit")],
        },
        Mode::Help => vec![hint_key("Esc/q"), hint_text("close")],
        Mode::Confirm => vec![hint_key("y"), hint_text("yes  "), hint_key("n/Esc"), hint_text("no")],
        Mode::Prompt => vec![hint_key("Enter"), hint_text("submit  "), hint_key("Esc"), hint_text("cancel")],
        Mode::DeviceCode => vec![hint_key("Esc/q"), hint_text("cancel")],
        Mode::Logs => vec![
            hint_key("↑/↓"), hint_text("scroll  "),
            hint_key("g/G"), hint_text("top/bottom  "),
            hint_key("Esc"), hint_text("close"),
        ],
        Mode::ModBrowser => vec![
            hint_key("Enter"), hint_text("install/toggle  "),
            hint_key("/"), hint_text("search  "),
            hint_key("Tab"), hint_text("switch view  "),
            hint_key("d"), hint_text("delete  "),
            hint_key("Esc"), hint_text("close"),
        ],
        Mode::InstanceSettingsModal => vec![
            hint_key("Enter"), hint_text("edit  "),
            hint_key("Esc"), hint_text("close"),
        ],
        Mode::LoaderPicker => vec![
            hint_key("Enter"), hint_text("next  "),
            hint_key("Esc"), hint_text("cancel"),
        ],
        Mode::ModpackVersionPicker => vec![
            hint_key("Enter"), hint_text("install  "),
            hint_key("Esc"), hint_text("cancel"),
        ],
    };
    f.render_widget(Paragraph::new(Line::from(hints)), area);
}

fn hint_key(k: &str) -> Span<'_> { Span::styled(format!(" {k} "), Style::default().fg(Color::Black).bg(Color::Gray).bold()) }
fn hint_text(t: &str) -> Span<'_> { Span::styled(t.to_string(), Style::default().fg(Color::Gray)) }

fn render_overlays(f: &mut Frame, app: &App) {
    match app.mode {
        Mode::Prompt => render_prompt(f, app),
        Mode::Confirm => render_confirm(f, app),
        Mode::DeviceCode => render_device_code(f, app),
        Mode::Help => render_help(f, app),
        Mode::Logs => render_logs(f, app),
        Mode::ModBrowser => render_mod_browser(f, app),
        Mode::InstanceSettingsModal => render_instance_settings(f, app),
        Mode::LoaderPicker => render_wizard(f, app),
        Mode::ModpackVersionPicker => render_modpack_versions(f, app),
        Mode::Normal => {}
    }
}

fn render_confirm(f: &mut Frame, app: &App) {
    let Some(kind) = &app.confirm else { return; };
    let body = match kind {
        crate::app::ConfirmKind::DeleteInstance(n) => format!("Permanently delete instance \"{n}\"? This removes the entire instance directory."),
        crate::app::ConfirmKind::DeleteMod(p) => format!("Remove mod file {}?", p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()),
        crate::app::ConfirmKind::RemoveAccount(uuid) => format!("Forget account {uuid}? This removes the refresh token from the keyring."),
    };
    let area = centered(60, 30, f.area());
    f.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Confirm ")
        .border_style(Style::default().fg(Color::Yellow));
    let p = Paragraph::new(body).wrap(Wrap { trim: true }).block(block);
    f.render_widget(p, area);
}

fn render_prompt(f: &mut Frame, app: &App) {
    let Some(prompt) = &app.prompt else { return; };
    let area = centered(70, 20, f.area());
    f.render_widget(Clear, area);
    let block = Block::default().borders(Borders::ALL).title(format!(" {} ", prompt.label)).border_style(Style::default().fg(ACCENT));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let v = Layout::default().direction(Direction::Vertical).constraints([Constraint::Length(1), Constraint::Min(0)]).split(inner);
    let line = Line::from(vec![
        Span::styled("> ", Style::default().fg(Color::Green)),
        Span::raw(prompt.buffer.clone()),
    ]);
    f.render_widget(Paragraph::new(line), v[0]);
    let cursor_x = v[0].x + 2 + prompt.cursor as u16;
    let cursor_y = v[0].y;
    f.set_cursor_position((cursor_x, cursor_y));
}

fn render_device_code(f: &mut Frame, app: &App) {
    let Some(d) = &app.device_code else { return; };
    let remaining = d.expires_in.saturating_sub(d.started_at.elapsed().as_secs());
    let area = centered(70, 40, f.area());
    f.render_widget(Clear, area);
    let block = Block::default().borders(Borders::ALL).title(" Microsoft sign-in ").border_style(Style::default().fg(ACCENT));
    let body = vec![
        Line::from(""),
        Line::from(vec![
            Span::raw("In a browser, open: "),
            Span::styled(d.verification_uri.clone(), Style::default().fg(Color::Cyan).bold().underlined()),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::raw("Then enter this code: "),
            Span::styled(d.user_code.clone(), Style::default().fg(Color::Yellow).bold()),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            format!("Waiting for sign-in… ({remaining}s left)"),
            Style::default().fg(MUTED),
        )),
        Line::from(""),
        Line::from(Span::styled("Press Esc to cancel.", Style::default().fg(MUTED))),
    ];
    f.render_widget(Paragraph::new(body).alignment(Alignment::Center).block(block), area);
}

fn render_help(f: &mut Frame, app: &App) {
    let area = centered(80, 80, f.area());
    f.render_widget(Clear, area);
    let block = Block::default().borders(Borders::ALL).title(" Help — keys ").border_style(Style::default().fg(ACCENT));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let cs = crate::keymap::cheatsheet();
    let mut lines: Vec<Line> = Vec::new();
    let mut current_section = "";
    for (section, key, desc) in cs {
        if *section != current_section {
            current_section = section;
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(section.to_string(), Style::default().fg(ACCENT).bold())));
        }
        lines.push(Line::from(vec![
            Span::styled(format!("  {:<26}", key), Style::default().fg(Color::Yellow)),
            Span::raw(*desc),
        ]));
    }
    let scroll = app.help_scroll.min(lines.len().saturating_sub(1)) as u16;
    let p = Paragraph::new(lines).scroll((scroll, 0));
    f.render_widget(p, inner);
}

fn render_logs(f: &mut Frame, app: &App) {
    let Some(name) = &app.log_view_instance else { return; };
    let area = centered(95, 85, f.area());
    f.render_widget(Clear, area);
    let block = Block::default().borders(Borders::ALL).title(format!(" Logs — {name} ")).border_style(Style::default().fg(ACCENT));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let empty = std::collections::VecDeque::new();
    let buf = app.log_buffers.get(name).unwrap_or(&empty);
    let lines: Vec<Line> = buf.iter().map(|l| {
        if l.starts_with("ERR:") || l.contains("Exception") || l.contains("ERROR") {
            Line::from(Span::styled(l.clone(), Style::default().fg(Color::Red)))
        } else if l.contains("WARN") {
            Line::from(Span::styled(l.clone(), Style::default().fg(Color::Yellow)))
        } else {
            Line::from(l.clone())
        }
    }).collect();
    let total = lines.len();
    let visible = inner.height as usize;
    let max_scroll = total.saturating_sub(visible);
    let scroll = if app.log_follow_tail { max_scroll } else { app.log_scroll.min(max_scroll) };
    let p = Paragraph::new(lines).scroll((scroll as u16, 0));
    f.render_widget(p, inner);
}

fn render_mod_browser(f: &mut Frame, app: &App) {
    let Some(mb) = &app.mod_browser else { return; };
    let area = centered(90, 85, f.area());
    f.render_widget(Clear, area);
    let title = match mb.view {
        ModBrowserView::Installed => format!(" Mods — {} (installed) ", mb.instance),
        ModBrowserView::Search => format!(" Mods — {} (search) ", mb.instance),
    };
    let block = Block::default().borders(Borders::ALL).title(title).border_style(Style::default().fg(ACCENT));
    let inner = block.inner(area);
    f.render_widget(block, area);

    if let Some(versions) = &mb.picker_versions {
        let items: Vec<ListItem> = versions.iter().map(|v| {
            ListItem::new(Line::from(vec![
                Span::styled(format!("{:<20}", truncate(&v.version_number, 20)), Style::default().bold()),
                Span::raw("  "),
                Span::styled(format!("{:<14}", truncate(&v.name, 14)), Style::default().fg(Color::Gray)),
                Span::raw("  "),
                Span::styled(v.loaders.join(","), Style::default().fg(Color::Magenta)),
                Span::raw("  "),
                Span::styled(v.game_versions.join(","), Style::default().fg(Color::Green)),
            ]))
        }).collect();
        let mut state = ListState::default();
        state.select(Some(mb.picker_cursor.min(versions.len().saturating_sub(1))));
        let list = List::new(items).highlight_style(Style::default().bg(ACCENT).fg(Color::Black).bold());
        f.render_stateful_widget(list, inner, &mut state);
        return;
    }

    match mb.view {
        ModBrowserView::Installed => {
            if mb.installed.is_empty() {
                f.render_widget(Paragraph::new("No mods installed. Press / to search Modrinth.").alignment(Alignment::Center), inner);
                return;
            }
            let items: Vec<ListItem> = mb.installed.iter().map(|m| {
                let style = if m.enabled { Style::default() } else { Style::default().fg(MUTED).add_modifier(Modifier::CROSSED_OUT) };
                ListItem::new(Line::from(Span::styled(m.name.clone(), style)))
            }).collect();
            let mut state = ListState::default();
            state.select(Some(mb.installed_cursor.min(mb.installed.len().saturating_sub(1))));
            let list = List::new(items).highlight_style(Style::default().bg(ACCENT).fg(Color::Black).bold());
            f.render_stateful_widget(list, inner, &mut state);
        }
        ModBrowserView::Search => {
            if mb.search_results.is_empty() {
                let body = if mb.search_query.is_empty() { "Press / to search Modrinth." } else { "No results for this loader / version combo." };
                f.render_widget(Paragraph::new(body).alignment(Alignment::Center), inner);
                return;
            }
            let items: Vec<ListItem> = mb.search_results.iter().map(|h| {
                ListItem::new(Line::from(vec![
                    Span::styled(format!("{:<28}", truncate(&h.title, 28)), Style::default().bold()),
                    Span::raw(" "),
                    Span::styled(format!("{:>9}", human_count(h.downloads)), Style::default().fg(MUTED)),
                    Span::raw("  "),
                    Span::styled(truncate(&h.description, 60).to_string(), Style::default().fg(Color::Gray)),
                ]))
            }).collect();
            let mut state = ListState::default();
            state.select(Some(mb.search_cursor.min(mb.search_results.len().saturating_sub(1))));
            let list = List::new(items).highlight_style(Style::default().bg(ACCENT).fg(Color::Black).bold());
            f.render_stateful_widget(list, inner, &mut state);
        }
    }
}

fn render_instance_settings(f: &mut Frame, app: &App) {
    let Some(name) = &app.instance_settings_target else { return; };
    let Ok(inst) = crate::instance::load(&app.paths, name) else { return; };
    let area = centered(70, 50, f.area());
    f.render_widget(Clear, area);
    let block = Block::default().borders(Borders::ALL).title(format!(" {} settings ", inst.name)).border_style(Style::default().fg(ACCENT));
    let rows = [
        ("Rename instance", inst.name.clone()),
        ("RAM minimum (MB)", inst.ram_min_mb.to_string()),
        ("RAM maximum (MB)", inst.ram_max_mb.to_string()),
        ("Custom JVM args", if inst.custom_jvm_args.is_empty() { "(none)".into() } else { inst.custom_jvm_args.join(" ") }),
        ("Java path", inst.java_path.clone().unwrap_or_else(|| "(auto)".into())),
    ];
    let items: Vec<ListItem> = rows.iter().map(|(k, v)| {
        ListItem::new(Line::from(vec![
            Span::styled(format!("{:<24}", k), Style::default().bold()),
            Span::raw(" "),
            Span::styled(v.clone(), Style::default().fg(Color::Gray)),
        ]))
    }).collect();
    let mut state = ListState::default();
    state.select(Some(app.instance_settings_cursor));
    let list = List::new(items).block(block).highlight_style(Style::default().bg(ACCENT).fg(Color::Black).bold());
    f.render_stateful_widget(list, area, &mut state);
}

fn render_wizard(f: &mut Frame, app: &App) {
    let Some(w) = &app.new_instance else { return; };
    let area = centered(75, 75, f.area());
    f.render_widget(Clear, area);
    let title = match w.step {
        WizardStep::Name => " New instance — name ",
        WizardStep::McVersion => " New instance — Minecraft version ",
        WizardStep::Loader => " New instance — mod loader ",
        WizardStep::LoaderVersion => " New instance — loader version ",
    };
    let block = Block::default().borders(Borders::ALL).title(title).border_style(Style::default().fg(ACCENT));
    let inner = block.inner(area);
    f.render_widget(block, area);

    match w.step {
        WizardStep::McVersion => render_wizard_versions(f, app, w, inner),
        WizardStep::Loader => render_wizard_loader(f, w, inner),
        WizardStep::LoaderVersion => render_wizard_loader_versions(f, w, inner),
        WizardStep::Name => {}
    }
}

fn render_wizard_versions(f: &mut Frame, app: &App, w: &NewInstanceState, area: Rect) {
    let v = Layout::default().direction(Direction::Vertical).constraints([Constraint::Length(2), Constraint::Min(0)]).split(area);
    let header = Line::from(vec![
        Span::raw(format!("Name: {}    ", w.name)),
        Span::styled(format!("[{} versions]", app.filtered_versions().len()), Style::default().fg(MUTED)),
        Span::raw("    Press S to toggle snapshots"),
    ]);
    f.render_widget(Paragraph::new(header), v[0]);

    let filtered = app.filtered_versions();
    let items: Vec<ListItem> = filtered.iter().map(|ver| {
        ListItem::new(Line::from(vec![
            Span::styled(format!("{:<14}", ver.id), Style::default().bold()),
            Span::raw("  "),
            Span::styled(ver.kind.clone(), if ver.kind == "release" { Style::default().fg(Color::Green) } else { Style::default().fg(Color::Yellow) }),
            Span::raw("  "),
            Span::styled(short_time(&ver.release_time), Style::default().fg(MUTED)),
        ]))
    }).collect();
    let mut state = ListState::default();
    state.select(Some(w.mc_cursor.min(filtered.len().saturating_sub(1))));
    let list = List::new(items).highlight_style(Style::default().bg(ACCENT).fg(Color::Black).bold());
    f.render_stateful_widget(list, v[1], &mut state);
}

fn render_wizard_loader(f: &mut Frame, w: &NewInstanceState, area: Rect) {
    let labels = ["Vanilla", "Fabric", "Quilt (not implemented)", "NeoForge (not implemented)"];
    let items: Vec<ListItem> = labels.iter().enumerate().map(|(i, l)| {
        let style = if i == 0 || i == 1 { Style::default() } else { Style::default().fg(MUTED) };
        ListItem::new(Line::from(Span::styled(l.to_string(), style)))
    }).collect();
    let mut state = ListState::default();
    state.select(Some(w.loader_cursor.min(labels.len() - 1)));
    let list = List::new(items).highlight_style(Style::default().bg(ACCENT).fg(Color::Black).bold());
    f.render_stateful_widget(list, area, &mut state);
}

fn render_wizard_loader_versions(f: &mut Frame, w: &NewInstanceState, area: Rect) {
    if w.loader_versions.is_empty() {
        f.render_widget(Paragraph::new("Loading Fabric loader versions…").alignment(Alignment::Center), area);
        return;
    }
    let items: Vec<ListItem> = w.loader_versions.iter().take(50).map(|s| {
        ListItem::new(Line::from(s.clone()))
    }).collect();
    let mut state = ListState::default();
    state.select(Some(w.loader_versions_cursor.min(items.len().saturating_sub(1))));
    let list = List::new(items).highlight_style(Style::default().bg(ACCENT).fg(Color::Black).bold());
    f.render_stateful_widget(list, area, &mut state);
}

fn render_modpack_versions(f: &mut Frame, app: &App) {
    let Some(versions) = &app.modpack_versions else { return; };
    let area = centered(80, 70, f.area());
    f.render_widget(Clear, area);
    let block = Block::default().borders(Borders::ALL).title(" Pick a modpack version ").border_style(Style::default().fg(ACCENT));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let items: Vec<ListItem> = versions.iter().map(|v| {
        ListItem::new(Line::from(vec![
            Span::styled(format!("{:<22}", truncate(&v.version_number, 22)), Style::default().bold()),
            Span::raw("  "),
            Span::styled(format!("{:<22}", truncate(&v.name, 22)), Style::default().fg(Color::Gray)),
            Span::raw("  "),
            Span::styled(v.loaders.join(","), Style::default().fg(Color::Magenta)),
            Span::raw("  "),
            Span::styled(v.game_versions.join(","), Style::default().fg(Color::Green)),
        ]))
    }).collect();
    let mut state = ListState::default();
    state.select(Some(app.modpack_versions_cursor.min(versions.len().saturating_sub(1))));
    let list = List::new(items).highlight_style(Style::default().bg(ACCENT).fg(Color::Black).bold());
    f.render_stateful_widget(list, inner, &mut state);
}

fn centered(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(v[1])[1]
}

fn truncate(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max { s.to_string() } else { format!("{}…", chars.iter().take(max - 1).collect::<String>()) }
}

fn human_count(n: u64) -> String {
    if n >= 1_000_000 { format!("{:.1}M", n as f64 / 1_000_000.0) }
    else if n >= 1_000 { format!("{:.1}k", n as f64 / 1_000.0) }
    else { n.to_string() }
}

fn short_time(rfc: &str) -> String {
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(rfc) {
        dt.format("%Y-%m-%d").to_string()
    } else if let Some(prefix) = rfc.split('T').next() {
        prefix.to_string()
    } else {
        rfc.to_string()
    }
}

