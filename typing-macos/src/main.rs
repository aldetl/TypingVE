// Keep shared services in the native host's build graph ahead of input integration.
use typing_core as _;
use typing_host as _;

#[cfg(target_os = "macos")]
mod global_shortcut;

#[cfg(target_os = "macos")]
mod capture;
#[cfg(target_os = "macos")]
mod input;
#[cfg(target_os = "macos")]
mod inputsim;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod native;
#[cfg(target_os = "macos")]
mod output;

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    match macos::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("TypingVE: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn main() -> std::process::ExitCode {
    eprintln!("typing-macos requires macOS; use typing-windows on Windows.");
    std::process::ExitCode::FAILURE
}

#[cfg(target_os = "macos")]
mod lifecycle;

#[cfg(target_os = "macos")]
mod plan;

#[cfg(target_os = "macos")]
mod profiles;

#[cfg(target_os = "macos")]
mod profile_controls;

#[cfg(target_os = "macos")]
mod profile_dialog;

#[cfg(target_os = "macos")]
mod profile_ui;

#[cfg(target_os = "macos")]
mod profile_record;

#[cfg(target_os = "macos")]
mod profile_preferences;

#[cfg(target_os = "macos")]
mod diagnostic_ui;
#[cfg(target_os = "macos")]
mod diagnostics;
#[cfg(target_os = "macos")]
mod status_ui;

#[cfg(target_os = "macos")]
mod language;

#[cfg(target_os = "macos")]
mod settings_ui;

#[cfg(target_os = "macos")]
mod guide_render;

#[cfg(target_os = "macos")]
mod help_ui;

#[cfg(target_os = "macos")]
mod startup;

#[cfg(target_os = "macos")]
mod cursor_feedback;

#[cfg(target_os = "macos")]
mod cursor_ui;

#[cfg(target_os = "macos")]
mod update_request;
#[cfg(target_os = "macos")]
mod update_ui;

#[cfg(target_os = "macos")]
mod failure_log;
