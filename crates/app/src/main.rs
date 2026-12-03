//! `sweet-keyboard`: the on-screen keyboard for Fcitx5.
//!
//! ```text
//! sweet-keyboard [--show] [--config PATH] [--theme NAME|N]
//!                [--layout phone|pc] [--pc] [--font PATH]
//! sweet-keyboard toggle
//! ```

#[cfg(target_os = "linux")]
mod portal;
#[cfg(target_os = "linux")]
mod uinput;
#[cfg(target_os = "linux")]
mod vkbd;
#[cfg(target_os = "linux")]
mod wayland;

use sweet_keyboard_config as config;

#[cfg(target_os = "linux")]
fn print_usage() {
    println!(
        "usage:\n  sweet-keyboard [--show] [--config PATH] [--theme NAME|N] [--layout phone|pc] [--pc] [--font PATH]\n  sweet-keyboard toggle\n\nthemes: {}",
        config::valid_themes()
    );
}

#[cfg(target_os = "linux")]
fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let mut cli = config::CliOverrides::default();
    if args.peek().map(String::as_str) == Some("toggle") {
        if sweet_keyboard_fcitx::is_running() {
            if let Err(e) = sweet_keyboard_fcitx::toggle() {
                eprintln!("sweet-keyboard: cannot reach Fcitx5: {e}");
                std::process::exit(1);
            }
            return;
        }
        // Not running yet: launch and show immediately.
        let _ = args.next();
        cli.show = true;
    }
    while let Some(arg) = args.next() {
        let mut need_value = |flag: &str| {
            args.next().unwrap_or_else(|| {
                eprintln!("sweet-keyboard: {flag} needs a value");
                std::process::exit(2);
            })
        };
        match arg.as_str() {
            "--show" => cli.show = true,
            "--config" => cli.config = Some(need_value("--config").into()),
            "--theme" => cli.theme = Some(need_value("--theme")),
            "--layout" => {
                let raw = need_value("--layout");
                match config::LayoutMode::parse(&raw) {
                    Some(mode) => cli.layout = Some(mode),
                    None => {
                        eprintln!(
                            "sweet-keyboard: unknown --layout {raw:?} (expected \"phone\" or \"pc\")"
                        );
                        std::process::exit(2);
                    }
                }
            }
            "--pc" => cli.layout = Some(config::LayoutMode::Pc),
            "--font" => cli.font = Some(need_value("--font").into()),
            "-h" | "--help" => {
                print_usage();
                return;
            }
            other => {
                eprintln!("sweet-keyboard: unknown argument {other}");
                std::process::exit(2);
            }
        }
    }
    if cli.show && sweet_keyboard_fcitx::is_running() {
        if let Err(e) = sweet_keyboard_fcitx::show() {
            eprintln!("sweet-keyboard: cannot reach Fcitx5: {e}");
            std::process::exit(1);
        }
        return;
    }
    let settings = match config::resolve(&cli) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("sweet-keyboard: {e}");
            std::process::exit(2);
        }
    };
    if let Err(e) = wayland::run(settings, cli) {
        eprintln!("sweet-keyboard: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    let _ = config::default_path();
    eprintln!("sweet-keyboard runs on Linux; use sweet-keyboard-preview to see it elsewhere.");
    std::process::exit(1);
}
