//! Native availability reasons; shared Session remains the lifecycle authority.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum PauseReason {
    Sleep,
    Session,
    SecureInput,
}
impl PauseReason {
    pub fn message(self) -> typing_core::Message {
        use typing_core::msg;
        match self {
            Self::Sleep => msg!("mac.pause.sleep", "system sleep"),
            Self::Session => msg!("mac.pause.session", "inactive session"),
            Self::SecureInput => msg!("mac.pause.secure", "Secure Input"),
        }
    }
}
pub fn workspace_event(name: &str) -> Option<(PauseReason, bool, bool)> {
    use PauseReason::*;
    Some(match name {
        "NSWorkspaceWillSleepNotification" => (Sleep, true, false),
        "NSWorkspaceDidWakeNotification" => (Sleep, false, true),
        "NSWorkspaceSessionDidResignActiveNotification" => (Session, true, false),
        "NSWorkspaceSessionDidBecomeActiveNotification" => (Session, false, false),
        _ => return None,
    })
}

use crate::input::Shared;
use objc2::rc::Retained;
use objc2::{AnyThread, DefinedClass, define_class, msg_send, sel};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSObject, NSObjectProtocol, NSString,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

// A subscription owns its retirement flag and the runtime epoch it was registered in.
// Admission and retirement are serialized by the same state mutex as lifecycle requests.
struct WorkspaceEvents {
    shared: Arc<Shared>,
    epoch: u64,
    active: AtomicBool,
}
impl WorkspaceEvents {
    fn new(shared: Arc<Shared>) -> Self {
        let epoch = shared.workspace_epoch();
        Self {
            shared,
            epoch,
            active: AtomicBool::new(true),
        }
    }
    fn deliver(&self, name: &str) -> bool {
        self.shared.workspace_event(self.epoch, &self.active, name)
    }
    fn retire(&self) {
        let _state = self.shared.lock();
        self.active.store(false, Ordering::Release);
    }
}
// This observer contains only synchronized runtime state, never AppKit UI.
// NotificationCenter invokes selectors on the posting thread.
define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = Arc<WorkspaceEvents>]
    struct WorkspaceObserver;
    unsafe impl NSObjectProtocol for WorkspaceObserver {}
    impl WorkspaceObserver {
        #[unsafe(method(workspaceChanged:))]
        fn changed(&self, notification: &NSNotification) {
            let name = notification.name().to_string();
            self.ivars().deliver(&name);
        }
    }
);

/// The native shell retains registration for the requested active runtime lifetime.
pub struct WorkspaceObservations {
    center: Retained<NSNotificationCenter>,
    observer: Retained<WorkspaceObserver>,
}
impl WorkspaceObservations {
    pub fn new(shared: Arc<Shared>) -> Self {
        let this = WorkspaceObserver::alloc().set_ivars(Arc::new(WorkspaceEvents::new(shared)));
        // SAFETY: NSObject init initializes the subclass; its ivars are already supplied.
        let observer: Retained<WorkspaceObserver> = unsafe { msg_send![super(this), init] };
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        for name in [
            "NSWorkspaceWillSleepNotification",
            "NSWorkspaceDidWakeNotification",
            "NSWorkspaceScreensDidWakeNotification",
            "NSWorkspaceSessionDidResignActiveNotification",
            "NSWorkspaceSessionDidBecomeActiveNotification",
        ] {
            // SAFETY: Correct notification selector and retained observer. Its only state
            // is Arc<Shared>, whose methods synchronize access on any posting thread.
            unsafe {
                center.addObserver_selector_name_object(
                    &observer,
                    sel!(workspaceChanged:),
                    Some(&NSString::from_str(name)),
                    None,
                );
            }
        }
        Self { center, observer }
    }
    pub fn remove(&self) {
        self.observer.ivars().retire();
        // SAFETY: Remove only this owned observer's registrations.
        unsafe {
            self.center.removeObserver(&self.observer);
        }
    }
}
impl Drop for WorkspaceObservations {
    fn drop(&mut self) {
        self.remove();
    }
}

/// Send native notifications only within this test process; never change power/session state.
#[cfg(test)]
#[allow(dead_code)]
pub fn verify_observations() {
    use crate::{input::Runtime, native};
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSWorkspaceDidWakeNotification, NSWorkspaceScreensDidSleepNotification,
        NSWorkspaceScreensDidWakeNotification, NSWorkspaceSessionDidBecomeActiveNotification,
        NSWorkspaceSessionDidResignActiveNotification, NSWorkspaceWillSleepNotification,
    };
    let main = MainThreadMarker::new().expect("native harness main thread");
    let runtime = Runtime::new("/nonexistent/inputsim-library".into());
    let observations = WorkspaceObservations::new(runtime.observations());
    // SAFETY: AppKit's constant notification names and standard workspace object.
    unsafe {
        let post = |name| {
            observations
                .center
                .postNotificationName_object(name, Some(&NSWorkspace::sharedWorkspace()))
        };
        {
            let shared = runtime.observations();
            let mut state = shared.lock();
            state.session.core.restart([]).unwrap();
            state.profile_valid = false; // Isolate notification routing from native capture.
            state.session.target = typing_host::Lifecycle::Enable;
            state.session.admission = true;
        }
        let generation = runtime.observations().lock().generation;
        post(NSWorkspaceScreensDidSleepNotification);
        post(NSWorkspaceScreensDidWakeNotification);
        {
            let shared = runtime.observations();
            let state = shared.lock();
            assert!(state.session.admission && !state.session.paused);
            assert_eq!(
                state.generation, generation,
                "display notifications must not restart capture"
            );
        }
        post(NSWorkspaceWillSleepNotification);
        assert!(runtime.status().contains("system sleep"));
        post(NSWorkspaceScreensDidSleepNotification);
        post(NSWorkspaceSessionDidResignActiveNotification);
        post(NSWorkspaceDidWakeNotification);
        assert!(!runtime.status().contains("system sleep"));
        assert!(runtime.status().contains("inactive session"));
        assert!(!runtime.status().contains("display asleep"));
        post(NSWorkspaceScreensDidWakeNotification);
        assert!(runtime.status().contains("inactive session"));
        post(NSWorkspaceSessionDidBecomeActiveNotification);
        assert!(!runtime.status().contains("Paused"));
        let delayed = observations.observer.clone();
        observations.remove();
        let generation = runtime.observations().lock().generation;
        let notification = NSNotification::notificationWithName_object(
            NSWorkspaceWillSleepNotification,
            Some(&NSWorkspace::sharedWorkspace()),
        );
        let _: () = msg_send![&*delayed, workspaceChanged:&*notification];
        assert_eq!(
            runtime.observations().lock().generation,
            generation,
            "a selector already dispatched before removal is retired too"
        );
        post(NSWorkspaceWillSleepNotification);
        assert!(
            !runtime.status().contains("Paused"),
            "observer must be removed"
        );
    }
    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn EnableSecureEventInput() -> i32;
        fn DisableSecureEventInput() -> i32;
    }
    struct OwnedSecureInput;
    impl Drop for OwnedSecureInput {
        fn drop(&mut self) {
            // SAFETY: Balance only this fixture's successfully acquired Secure Input.
            assert_eq!(unsafe { DisableSecureEventInput() }, 0);
        }
    }
    if !native::secure_input_enabled(main) {
        assert_eq!(unsafe { EnableSecureEventInput() }, 0);
        let owned = OwnedSecureInput;
        runtime.observe(
            PauseReason::SecureInput,
            native::secure_input_enabled(main),
            false,
        );
        assert!(runtime.status().contains("Secure Input"));
        drop(owned);
        runtime.observe(
            PauseReason::SecureInput,
            native::secure_input_enabled(main),
            false,
        );
        assert!(!runtime.status().contains("Paused"));
    } else {
        println!(
            "Secure Input already active: detection verified; did not alter its owner's state."
        );
    }
    println!(
        "Native display-independent input, workspace routing, overlap, observer removal and Secure Input detection passed."
    );
}

#[cfg(test)]
mod callback_tests {
    use super::*;
    use crate::input::Runtime;
    use typing_host::Lifecycle;
    #[test]
    fn a_callback_waiting_on_state_cannot_mutate_disabled_or_restarted_runtime() {
        let runtime = Runtime::new("/unused-workspace-callback-fixture".into());
        let shared = runtime.observations();
        {
            let mut state = shared.lock();
            state.profile_valid = false; // Do not open real capture in this policy fixture.
            state.session.target = Lifecycle::Enable;
        }
        let retired = Arc::new(WorkspaceEvents::new(shared.clone()));
        assert!(retired.deliver("NSWorkspaceScreensDidWakeNotification"));
        let mut state = shared.lock();
        let callback = retired.clone();
        let (started, waiting) = std::sync::mpsc::channel();
        let other = std::thread::spawn(move || {
            started.send(()).unwrap();
            callback.deliver("NSWorkspaceWillSleepNotification")
        });
        waiting.recv().unwrap();
        state.request(Lifecycle::Disable);
        let disabled_generation = state.generation;
        drop(state);
        assert!(
            !other.join().unwrap(),
            "already-dispatched old callbacks are rejected at mutation time"
        );
        {
            let mut state = shared.lock();
            assert_eq!(state.generation, disabled_generation);
            assert!(state.pauses.is_empty());
            state.request(Lifecycle::Enable);
            state.session.failed = false;
        }
        assert!(!retired.deliver("NSWorkspaceWillSleepNotification"));
        let current = WorkspaceEvents::new(shared.clone());
        assert!(current.deliver("NSWorkspaceWillSleepNotification"));
        assert!(shared.lock().pauses.contains(&PauseReason::Sleep));
        current.retire();
        let generation = shared.lock().generation;
        assert!(!current.deliver("NSWorkspaceDidWakeNotification"));
        assert_eq!(shared.lock().generation, generation);
        runtime.request(Lifecycle::Quit);
        runtime.acknowledge_exit();
    }
}
