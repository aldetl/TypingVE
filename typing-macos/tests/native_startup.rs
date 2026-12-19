//! Main-thread native startup metadata checks and an isolated signed registration fixture.
#![allow(dead_code, unused_imports)]
#[cfg(target_os = "macos")]
#[path = "../src/language.rs"]
mod language;
#[cfg(target_os = "macos")]
#[path = "../src/profile_controls.rs"]
mod profile_controls;
#[cfg(target_os = "macos")]
#[path = "../src/startup.rs"]
mod startup;
fn main() {
    #[cfg(target_os = "macos")]
    {
        use startup::Adapter;
        let _main = objc2::MainThreadMarker::new().unwrap();
        let argument = std::env::args().nth(1);
        if let Some(argument) = argument {
            let adapter = startup::Native::new();
            let result = match argument.as_str() {
                "status" => Ok(()),
                "enable" => adapter.set_enabled(true),
                "disable" => adapter.set_enabled(false),
                _ => Err("Use status, enable or disable".into()),
            };
            println!("Status={:?}", adapter.status());
            if let Err(error) = result {
                eprintln!("{error}");
                std::process::exit(1);
            }
        } else {
            startup::verify_launch_events();
        }
    }
    #[cfg(not(target_os = "macos"))]
    println!("Native startup verification requires macOS.");
}
