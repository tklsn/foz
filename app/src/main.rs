#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod engine;
mod keys;
mod login;
mod providers;
mod settings;
mod ui;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {
            ui::run();
            Ok(())
        }
        ["login"] => login::run(login::Mode::Interactive),
        ["login", "--silent"] => login::run(login::Mode::Silent),
        ["logout"] => login::run(login::Mode::Logout),
        _ => anyhow::bail!("Uso: foz [login [--silent] | logout]"),
    }
}
