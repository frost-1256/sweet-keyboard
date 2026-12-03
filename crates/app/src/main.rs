//! `sweet-keyboard`: the on-screen keyboard for Fcitx5.
//!
//! ```text
//! sweet-keyboard [--show] [--theme N] [--font PATH]   run the keyboard
//! sweet-keyboard toggle                               show or hide it through Fcitx5
//! ```

#[cfg(target_os = "linux")]
mod vkbd;
#[cfg(target_os = "linux")]
mod wayland;

#[cfg(target_os = "linux")]
fn main() {
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().map(String::as_str) == Some("toggle") {
        if let Err(e) = sweet_keyboard_fcitx::toggle() {
            eprintln!("sweet-keyboard: cannot reach Fcitx5: {e}");
            std::process::exit(1);
        }
        return;
    }
    let mut options = wayland::Options::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--show" => options.show = true,
            "--theme" => options.theme = args.next().and_then(|v| v.parse().ok()).unwrap_or(0),
            "--font" => options.font = args.next().map(Into::into),
            "-h" | "--help" => {
                println!(
                    "usage: sweet-keyboard [--show] [--theme N] [--font PATH] | sweet-keyboard toggle"
                );
                return;
            }
            other => {
                eprintln!("sweet-keyboard: unknown argument {other}");
                std::process::exit(2);
            }
        }
    }
    if let Err(e) = wayland::run(options) {
        eprintln!("sweet-keyboard: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("sweet-keyboard runs on Linux; use sweet-keyboard-preview to see it elsewhere.");
    std::process::exit(1);
}
