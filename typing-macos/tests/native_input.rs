// Standalone native capture host: executes the same runtime as the app, while
// allowing recognition only when the separately launched receiver owns focus.
#![allow(dead_code, unused_imports)]
#[cfg(target_os = "macos")]
#[path = "../src/capture.rs"]
mod capture;
#[cfg(target_os = "macos")]
#[path = "../src/input.rs"]
mod input;
#[cfg(target_os = "macos")]
#[path = "../src/inputsim.rs"]
mod inputsim;
#[cfg(target_os = "macos")]
#[path = "../src/lifecycle.rs"]
mod lifecycle;
#[cfg(target_os = "macos")]
#[path = "../src/native.rs"]
mod native;
#[cfg(target_os = "macos")]
#[path = "../src/output.rs"]
mod output;
#[cfg(target_os = "macos")]
#[path = "../src/plan.rs"]
mod plan;
fn main() {
    #[cfg(target_os = "macos")]
    verify();
}
#[cfg(target_os = "macos")]
fn verify() {
    use objc2_app_kit::NSWorkspace;
    use std::{
        path::PathBuf,
        process::Command,
        time::{Duration, Instant},
    };
    use typing_host::Lifecycle;
    if let Err(error) = native::readiness() {
        eprintln!("Native input test unavailable: {error}");
        std::process::exit(77);
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let diagnostic_root = root.join(format!(
        "target/macos-auto-recovery/native-diagnostics-{}",
        std::process::id()
    ));
    let _diagnostic_log = failure_log::Logger::start(diagnostic_root).unwrap();
    let library = std::env::var_os("TYPING_INPUTSIM_LIBRARY")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            root.join("target/inputsim-macos/aarch64-apple-darwin/debug/libinputsim.dylib")
        });
    eprintln!("Native InputSim library: {}", library.display());
    let runtime = input::Runtime::new(library);
    // Always request serial output cleanup, including when a native assertion fails.
    let checks = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        runtime.request(Lifecycle::Enable);
        let until = Instant::now() + Duration::from_secs(5);
        while !runtime.status().contains("Enabled") {
            assert!(
                Instant::now() < until,
                "Native capture did not enable: {}",
                runtime.status()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        // Explicit Enable is a new complete runtime lifetime even when already enabled.
        for target in [Lifecycle::Disable, Lifecycle::Enable, Lifecycle::Enable] {
            let previous_attempt = runtime.observations().lock().capture_attempt;
            runtime.request(target);
            let until = Instant::now() + Duration::from_secs(6);
            let expected = if target == Lifecycle::Disable {
                "Keyboard: Disabled"
            } else {
                "Keyboard: Enabled — typing mode"
            };
            while runtime.status() != expected {
                assert!(
                    Instant::now() < until,
                    "Explicit restart failed: {}",
                    runtime.status()
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            let shared = runtime.observations();
            let state = shared.lock();
            if target == Lifecycle::Disable {
                assert!(!state.runtime_live && !state.capture_requested && !state.capture_ready);
            } else {
                assert!(
                    state.runtime_live
                        && state.capture_ready
                        && state.capture_attempt > previous_attempt
                );
                assert!(!state.session.core.command_mode());
            }
        }
        eprintln!("PASS: native full Disable and fresh Enable, including Enable while enabled");
        // A transient Caps failure must recover without an explicit Enable, using a new tap.
        let shared = runtime.observations();
        let attempt = shared.lock().capture_attempt;
        shared.fail(typing_core::msg!(
            "mac.caps.control",
            "Injected transient Caps failure"
        ));
        assert!(runtime.status().contains("Recovering keyboard access"));
        let until = Instant::now() + Duration::from_secs(8);
        while !runtime.status().contains("Enabled") {
            assert!(
                Instant::now() < until,
                "Automatic recovery did not finish: {}",
                runtime.status()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(shared.lock().capture_attempt > attempt);
        assert!(!shared.lock().session.core.command_mode());
        eprintln!(
            "PASS: injected Caps failure recovered automatically with fresh capture and typing mode"
        );
        // Display notifications must leave the real active tap and baseline intact.
        {
            let observations = lifecycle::WorkspaceObservations::new(runtime.observations());
            let shared = runtime.observations();
            let before = {
                let state = shared.lock();
                (state.generation, state.capture_attempt)
            };
            let center = NSWorkspace::sharedWorkspace().notificationCenter();
            unsafe {
                center.postNotificationName_object(
                    objc2_app_kit::NSWorkspaceScreensDidSleepNotification,
                    Some(&NSWorkspace::sharedWorkspace()),
                );
                center.postNotificationName_object(
                    objc2_app_kit::NSWorkspaceScreensDidWakeNotification,
                    Some(&NSWorkspace::sharedWorkspace()),
                );
            }
            {
                let state = shared.lock();
                assert!(state.session.admission && state.capture_ready && !state.session.paused);
                assert_eq!((state.generation, state.capture_attempt), before);
            }
            drop(observations);
            eprintln!("PASS: display sleep/wake notifications preserve active native capture");
        }
        // Exercise an enabled pause/restart before the receiver uses the fresh tap.
        let main = objc2::MainThreadMarker::new().unwrap();
        assert!(
            !native::secure_input_enabled(main),
            "Another process has Secure Input active"
        );
        #[link(name = "Carbon", kind = "framework")]
        unsafe extern "C" {
            fn EnableSecureEventInput() -> i32;
            fn DisableSecureEventInput() -> i32;
        }
        struct OwnedSecureInput;
        impl Drop for OwnedSecureInput {
            fn drop(&mut self) {
                assert_eq!(unsafe { DisableSecureEventInput() }, 0);
            }
        }
        assert_eq!(unsafe { EnableSecureEventInput() }, 0);
        let owned = OwnedSecureInput;
        runtime.observe(
            lifecycle::PauseReason::SecureInput,
            native::secure_input_enabled(main),
            false,
        );
        assert!(runtime.status().contains("Paused"));
        let shared = runtime.observations();
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            let state = shared.lock();
            if state.session.desired.is_none() && !state.session.transitioning {
                assert!(!state.session.admission && !state.release_pending);
                break;
            }
            drop(state);
            assert!(Instant::now() < until, "Pause did not complete");
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(owned);
        runtime.observe(
            lifecycle::PauseReason::SecureInput,
            native::secure_input_enabled(main),
            false,
        );
        let until = Instant::now() + Duration::from_secs(3);
        while !runtime.status().contains("Enabled — typing mode") {
            assert!(
                Instant::now() < until,
                "Enabled recovery failed: {}",
                runtime.status()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        eprintln!("PASS: enabled native Secure Input pause/recovery with fresh capture");
        struct ReceiverChild(std::process::Child);
        impl std::ops::Deref for ReceiverChild {
            type Target = std::process::Child;
            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }
        impl std::ops::DerefMut for ReceiverChild {
            fn deref_mut(&mut self) -> &mut Self::Target {
                &mut self.0
            }
        }
        impl Drop for ReceiverChild {
            fn drop(&mut self) {
                if matches!(self.0.try_wait(), Ok(Some(_))) {
                    return;
                }
                // Give the receiver's main-thread signal handler time to restore its clipboard.
                let _ = Command::new("/bin/kill")
                    .args(["-TERM", &self.0.id().to_string()])
                    .status();
                let until = Instant::now() + Duration::from_secs(2);
                while Instant::now() < until {
                    if matches!(self.0.try_wait(), Ok(Some(_))) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                eprintln!(
                    "Receiver did not exit after SIGTERM; clipboard restoration could not be verified."
                );
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let profile_root = root.join(format!(
            "target/macos-m6/native-profiles-{}",
            std::process::id()
        ));
        let mut editor = profiles::Editor::load(&profile_root).unwrap();
        let default = editor.document.clone();
        let line = editor
            .profile()
            .unwrap()
            .entries
            .iter()
            .find(|e| e.input == "J")
            .unwrap()
            .line;
        editor
            .document
            .edit(Some(line), "modekeys", "J", "move_right", None)
            .unwrap();
        editor.save(None, false).unwrap();
        let custom = editor.document.clone();
        let receiver = std::env::var_os("TYPING_MACOS_RECEIVER")
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join("target/macos-m45/input-receiver"));
        let cases = if std::env::var_os("TYPING_MACOS_DATE_TIME_ONLY").is_some() {
            vec![(default, "--date-time-test")]
        } else {
            vec![(custom, "--profile-test"), (default, "--editing-test")]
        };
        for (document, argument) in cases {
            editor.document = document;
            editor.save(None, true).unwrap();
            let document = editor.document.clone();
            runtime.active(true);
            runtime
                .activate(document.clone(), &editor.application.settings)
                .unwrap();
            let until = Instant::now() + Duration::from_secs(5);
            loop {
                let state = runtime.observations();
                let state = state.lock();
                if let Some(result) = &state.profile_result {
                    assert!(result.is_ok(), "Profile activation: {result:?}");
                    assert_eq!(state.active_profile.as_ref().unwrap().text, document.text);
                    assert!(!state.session.core.command_mode());
                    assert!(state.session.admission);
                    break;
                }
                drop(state);
                assert!(Instant::now() < until, "Activation timed out");
                std::thread::sleep(Duration::from_millis(5));
            }
            runtime.observations().lock().profile_result.take();
            let mut child = ReceiverChild(
                Command::new(&receiver)
                    .arg(argument)
                    .spawn()
                    .expect("compile Swift receiver first"),
            );
            eprintln!("Native receiver PID {}", child.id());
            let until = Instant::now() + Duration::from_secs(50);
            let result = loop {
                if let Some(status) = child.try_wait().unwrap() {
                    break status;
                }
                let front = NSWorkspace::sharedWorkspace()
                    .frontmostApplication()
                    .map(|a| {
                        // SAFETY: NSRunningApplication processIdentifier returns pid_t (i32 on macOS).
                        unsafe { objc2::msg_send![&*a, processIdentifier] }
                    });
                runtime.active(front != Some(child.id() as i32));
                if Instant::now() >= until {
                    panic!("Native receiver timed out");
                }
                // NSWorkspace updates its foreground observation through the main run loop.
                // SAFETY: The custom harness owns this main thread and pumps its default mode.
                unsafe {
                    native::CFRunLoopRunInMode(native::kCFRunLoopDefaultMode, 0.01, true);
                }
            };
            assert!(result.success(), "Native receiver: {result}");
        }
    }));
    runtime.active(true);
    runtime.request(Lifecycle::Quit);
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(error) = runtime.quit_result() {
            assert!(error.is_none(), "Native cleanup: {error:?}");
            break;
        }
        assert!(Instant::now() < until, "Native cleanup timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
    runtime.acknowledge_exit();
    if let Err(error) = checks {
        std::panic::resume_unwind(error);
    }
}

#[cfg(target_os = "macos")]
#[path = "../src/profiles.rs"]
mod profiles;

#[cfg(target_os = "macos")]
#[path = "../src/diagnostics.rs"]
mod diagnostics;

#[cfg(target_os = "macos")]
#[path = "../src/failure_log.rs"]
mod failure_log;
