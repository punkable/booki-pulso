#![cfg_attr(all(windows, feature = "live"), windows_subsystem = "windows")]
#[cfg(windows)]
mod win;
use booki_pulse::{Effect, Issue, Result};
fn app() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        #[cfg(all(windows, feature = "live"))]
        [] => win::panel::open(false)?,
        #[cfg(all(windows, feature = "live"))]
        [action, sid] if matches!(action.as_str(), "--install-camera" | "--remove-camera") => {
            win::camera_install::apply(action == "--remove-camera", sid)?
        }
        #[cfg(all(windows, feature = "live"))]
        [arg] if arg == "--preview" => win::panel::open(false)?,
        [arg] if arg == "--booki-protocol" => {
            println!("booki-pulse 2 {}", env!("CARGO_PKG_VERSION"))
        }
        #[cfg(all(windows, feature = "vb-cable"))]
        [arg] if arg == "--live-mic" => win::live_mic(false)?,
        #[cfg(all(windows, feature = "vb-cable"))]
        #[cfg(not(feature = "live"))]
        [arg] if arg == "--dock-voice" => win::live_mic(true)?,
        #[cfg(all(windows, feature = "live"))]
        [arg] if arg == "--dock-voice" => win::direct::dock()?,
        #[cfg(all(windows, feature = "live"))]
        [arg] if arg == "--probe-local" => win::local_test()?,
        #[cfg(all(windows, feature = "vb-cable"))]
        [arg] if arg == "--test-input" => win::input::meter()?,
        #[cfg(windows)]
        [arg] if arg == "--local-inputs" => win::input::list()?,
        #[cfg(windows)]
        [arg] if arg == "--audio-plan" => win::plan(),
        #[cfg(windows)]
        [arg, mode] if arg == "--cable-settings" => win::settings(mode)?,

        [arg] if arg == "--check" => {
            #[cfg(windows)]
            win::check();
            #[cfg(not(windows))]
            println!("UNSUPPORTED");
        }
        [arg, name] if arg == "--probe" => {
            let effect = Effect::parse(name).ok_or(Issue::Usage)?;
            #[cfg(windows)]
            win::probe(effect)?;
            #[cfg(not(windows))]
            {
                let _ = effect;
                return Err(Issue::NotInstalled);
            }
        }
        _ => return Err(Issue::Usage),
    }
    Ok(())
}
fn main() -> std::process::ExitCode {
    match app() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            println!("ERROR {}", e.code());
            std::process::ExitCode::FAILURE
        }
    }
}
