//! Help verification runs on the actual AppKit main thread.
#![allow(dead_code, unused_imports)]
#[cfg(target_os = "macos")]
#[path = "../src/guide_render.rs"]
mod guide_render;
#[cfg(target_os = "macos")]
#[path = "../src/help_ui.rs"]
mod help_ui;
#[cfg(target_os = "macos")]
#[path = "../src/language.rs"]
mod language;
#[cfg(target_os = "macos")]
#[path = "../src/profile_controls.rs"]
mod profile_controls;
#[cfg(target_os = "macos")]
#[path = "../src/update_request.rs"]
mod update_request;
#[cfg(target_os = "macos")]
#[path = "../src/update_ui.rs"]
mod update_ui;
fn main() {
    #[cfg(target_os = "macos")]
    {
        let main = objc2::MainThreadMarker::new().unwrap();
        let app = objc2_app_kit::NSApplication::sharedApplication(main);
        app.finishLaunching();
        help_ui::verify();
    }
    #[cfg(not(target_os = "macos"))]
    println!("Native Help verification requires macOS.");
}
