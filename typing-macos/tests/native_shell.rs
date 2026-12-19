// A custom harness keeps AppKit verification on the process's actual main thread.
// The normal binary harness runs unit tests; this harness only calls verify_shell.
#![allow(dead_code, unused_imports)]
#[cfg(target_os = "macos")]
#[path = "../src/capture.rs"]
mod capture;
#[cfg(target_os = "macos")]
#[path = "../src/global_shortcut.rs"]
mod global_shortcut;
#[cfg(target_os = "macos")]
#[path = "../src/input.rs"]
mod input;
#[cfg(target_os = "macos")]
#[path = "../src/inputsim.rs"]
mod inputsim;
#[cfg(target_os = "macos")]
#[path = "../src/macos.rs"]
#[allow(dead_code)]
mod macos;
#[cfg(target_os = "macos")]
#[path = "../src/native.rs"]
mod native;
#[cfg(target_os = "macos")]
#[path = "../src/output.rs"]
mod output;

fn main() {
    #[cfg(target_os = "macos")]
    {
        let main = objc2::MainThreadMarker::new().unwrap();
        let app = objc2_app_kit::NSApplication::sharedApplication(main);
        app.finishLaunching();
        native::verify_wakeups();
        if std::env::var_os("TYPING_MACOS_REVIEW_ONLY").is_some() {
            macos::verify_page_restore();
            return;
        }
        if std::env::var_os("TYPING_MACOS_PERFORMANCE_ONLY").is_some() {
            app.setActivationPolicy(objc2_app_kit::NSApplicationActivationPolicy::Regular);
            cursor_ui::verify_sampling();
            return;
        }
        if std::env::var_os("TYPING_MACOS_STATUS_ONLY").is_some() {
            status_ui::verify();
            return;
        }
        if std::env::var_os("TYPING_MACOS_SHELL_ONLY").is_some() {
            macos::verify_shell();
            return;
        }
        if std::env::var_os("TYPING_MACOS_LIFECYCLE_ONLY").is_some() {
            lifecycle::verify_observations();
            return;
        }
        if std::env::var_os("TYPING_MACOS_FULL_RESTART_ONLY").is_some() {
            macos::verify_runtime_restart();
            return;
        }
        profile_controls::verify_rows();
        if std::env::var_os("TYPING_MACOS_GLOBAL_SHORTCUT_ONLY").is_some() {
            global_shortcut::verify();
            return;
        }
        if std::env::var_os("TYPING_MACOS_SETTINGS_ONLY").is_some() {
            profile_ui::verify_cursor();
            settings_ui::verify_startup();
            return;
        }
        if std::env::var_os("TYPING_MACOS_DATE_TIME_EDITOR_ONLY").is_some() {
            profile_dialog::tests::verify();
            profile_ui::verify_language();
            return;
        }
        lifecycle::verify_observations();
        macos::verify_shell();
        macos::verify_page_restore();
        macos::verify_runtime_restart();
        profile_ui::verify_cursor();
        profile_ui::verify();
        profile_dialog::tests::verify();
        cursor_ui::verify();
        profile_record::verify();
        status_ui::verify();
        diagnostic_ui::verify();
        profile_ui::verify_language();
        macos::verify_language_menus();
        settings_ui::verify_startup();
    }
    #[cfg(not(target_os = "macos"))]
    println!("Native AppKit verification requires macOS.");
}

#[cfg(target_os = "macos")]
#[path = "../src/lifecycle.rs"]
mod lifecycle;

#[cfg(target_os = "macos")]
#[path = "../src/plan.rs"]
mod plan;

#[cfg(target_os = "macos")]
#[path = "../src/profiles.rs"]
mod profiles;

#[cfg(target_os = "macos")]
#[path = "../src/profile_controls.rs"]
mod profile_controls;

#[cfg(target_os = "macos")]
#[path = "../src/profile_dialog.rs"]
mod profile_dialog;

#[cfg(target_os = "macos")]
#[path = "../src/profile_ui.rs"]
mod profile_ui;

#[cfg(target_os = "macos")]
#[path = "../src/profile_record.rs"]
mod profile_record;

#[cfg(target_os = "macos")]
#[path = "../src/profile_preferences.rs"]
mod profile_preferences;

#[cfg(target_os = "macos")]
#[path = "../src/diagnostics.rs"]
mod diagnostics;

#[cfg(target_os = "macos")]
#[path = "../src/diagnostic_ui.rs"]
mod diagnostic_ui;
#[cfg(target_os = "macos")]
#[path = "../src/status_ui.rs"]
mod status_ui;

#[cfg(target_os = "macos")]
#[path = "../src/language.rs"]
mod language;

#[cfg(target_os = "macos")]
#[path = "../src/settings_ui.rs"]
mod settings_ui;

#[cfg(target_os = "macos")]
#[path = "../src/guide_render.rs"]
mod guide_render;

#[cfg(target_os = "macos")]
#[path = "../src/help_ui.rs"]
mod help_ui;

#[cfg(target_os = "macos")]
#[path = "../src/startup.rs"]
mod startup;

#[cfg(target_os = "macos")]
#[path = "../src/cursor_feedback.rs"]
mod cursor_feedback;

#[cfg(target_os = "macos")]
#[path = "../src/cursor_ui.rs"]
mod cursor_ui;

#[cfg(target_os = "macos")]
#[path = "../src/update_request.rs"]
mod update_request;
#[cfg(target_os = "macos")]
#[path = "../src/update_ui.rs"]
mod update_ui;

#[cfg(target_os = "macos")]
#[path = "../src/failure_log.rs"]
mod failure_log;
