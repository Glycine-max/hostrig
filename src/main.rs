use anyhow::Result;
use crossterm::event::{DisableMouseCapture, EventStream};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use futures::StreamExt;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io::Stdout;

mod app;
mod async_msg;
mod auth;
mod config;
mod fabric;
mod instance;
mod java;
mod keymap;
mod launch;
mod modrinth;
mod mojang;
mod net;
mod paths;
mod ui;

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--uninstall") {
        return run_uninstall().await;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return Ok(());
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("hostrig {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.iter().any(|a| a == "--where") {
        let p = paths::resolve()?;
        println!("data dir: {}", p.root.display());
        println!("portable: {}", p.portable);
        return Ok(());
    }

    run_tui().await
}

fn print_help() {
    println!("hostrig {} — minecraft launcher (TUI)", env!("CARGO_PKG_VERSION"));
    println!();
    println!("USAGE:");
    println!("  hostrig                 launch the TUI");
    println!("  hostrig --where         print the resolved data directory");
    println!("  hostrig --uninstall     remove all instance/cache/config data and keyring entries");
    println!("  hostrig --version       print the version");
    println!();
    println!("DATA LAYOUT:");
    println!("  Portable mode (default): all data lives in the directory next to the binary.");
    println!("  Fallback (when binary dir is read-only): ~/.local/share/hostrig/.");
    println!("  Override either with HOSTRIG_DATA_DIR=/path/to/dir.");
}

async fn run_uninstall() -> Result<()> {
    let p = paths::resolve()?;
    println!("HostRig --uninstall will remove:");
    println!("  data dir: {}", p.root.display());
    println!("  refresh tokens stored in your OS keyring (one per signed-in account)");
    println!();
    print!("Type DELETE to confirm: ");
    use std::io::Write;
    std::io::stdout().flush()?;

    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    if answer.trim() != "DELETE" {
        println!("Aborted.");
        return Ok(());
    }

    if let Ok(accounts) = auth::Accounts::load(&p) {
        let cfg = config::Config::load(&p).unwrap_or_default();
        for a in &accounts.accounts {
            let _ = auth::delete_refresh_token(&cfg, &p, &a.uuid);
            println!("removed keyring entry for {}", a.username);
        }
    }

    if p.root.exists() {
        std::fs::remove_dir_all(&p.root)?;
        println!("removed data dir {}", p.root.display());
    }
    println!("Done.");
    Ok(())
}

async fn run_tui() -> Result<()> {
    let p = paths::resolve()?;
    paths::ensure_layout(&p)?;
    let cfg = config::Config::load(&p)?;
    let mut app = app::App::new(p, cfg).await?;

    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let result = main_loop(&mut terminal, &mut app).await;

    disable_raw_mode().ok();
    execute!(terminal.backend_mut(), LeaveAlternateScreen, DisableMouseCapture).ok();
    terminal.show_cursor().ok();

    result
}

async fn main_loop(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    app: &mut app::App,
) -> Result<()> {
    let mut events = EventStream::new();
    let mut redraw_interval = tokio::time::interval(std::time::Duration::from_millis(150));
    redraw_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        terminal.draw(|f| ui::render(f, app))?;
        if app.should_quit { break; }

        tokio::select! {
            ev = events.next() => {
                if let Some(Ok(event)) = ev {
                    app.handle_event(event).await;
                }
            }
            _ = redraw_interval.tick() => {}
        }
        app.tick().await;
    }
    Ok(())
}
