//! Native login registration and launch intent; no preferences or keyboard ownership.
use crate::profile_controls::{Obj, send};
use objc2::runtime::AnyObject;
use objc2_foundation::NSString;
use std::cell::{Cell, RefCell};
use typing_core::{Message, msg};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    NotRegistered,
    NotFound,
    Enabled,
    RequiresApproval,
    Unavailable(isize),
}
impl Status {
    pub fn from_native(value: isize) -> Self {
        match value {
            0 => Self::NotRegistered,
            1 => Self::Enabled,
            2 => Self::RequiresApproval,
            3 => Self::NotFound,
            code => Self::Unavailable(code),
        }
    }
    pub fn checkbox(self) -> isize {
        match self {
            Self::Enabled => 1,
            Self::RequiresApproval => -1,
            _ => 0,
        }
    }
    pub fn available(self) -> bool {
        !matches!(self, Self::Unavailable(_))
    }
    fn message(self) -> Message {
        match self {
            Self::NotRegistered => msg!(
                "mac.startup.not_registered",
                "Login startup: Not registered"
            ),
            Self::NotFound => msg!("mac.startup.not_found", "Login startup: Service not found"),
            Self::Enabled => msg!("mac.startup.enabled", "Login startup: Enabled"),
            Self::RequiresApproval => msg!(
                "mac.startup.approval",
                "Login startup: Approval required in System Settings."
            ),
            Self::Unavailable(code) => msg!(
                "mac.startup.unavailable",
                "Login startup is unavailable (status {code}).",
                code = code
            ),
        }
    }
}
pub trait Adapter {
    fn status(&self) -> Status;
    fn set_enabled(&self, enabled: bool) -> Result<(), Message>;
    fn open_settings(&self);
}
/// The last observation is presentation state, never a persisted or inferred registration flag.
pub struct Controller {
    adapter: Box<dyn Adapter>,
    observed: Cell<Status>,
    error: RefCell<Option<Message>>,
}
impl Controller {
    pub fn new(adapter: Box<dyn Adapter>) -> Self {
        let status = adapter.status();
        Self {
            adapter,
            observed: Cell::new(status),
            error: RefCell::new(None),
        }
    }
    pub fn refresh(&self) -> Status {
        let status = self.adapter.status();
        self.observed.set(status);
        status
    }
    pub fn status(&self) -> Status {
        self.observed.get()
    }
    pub fn message(&self) -> Message {
        let state = self.status().message();
        match self.error.borrow().clone() {
            Some(error) => Message::join([state, error], "\n\n"),
            None => state,
        }
    }
    pub fn toggle(&self) {
        // Preserve the choice the user saw even if System Settings changed the OS state.
        let presented = self.status();
        let enable = matches!(presented, Status::NotRegistered | Status::NotFound);
        let current = self.refresh();
        if !presented.available() || !current.available() {
            return;
        }
        let satisfied = matches!(
            (enable, current),
            (true, Status::Enabled | Status::RequiresApproval) | (false, Status::NotRegistered)
        );
        if satisfied {
            self.error.borrow_mut().take();
            return;
        }
        let result = self.adapter.set_enabled(enable);
        self.refresh();
        *self.error.borrow_mut() = result.err();
    }
    pub fn open_settings(&self) {
        self.adapter.open_settings();
    }
}

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}
/// The main application service uses the calling bundle's signed identity and location.
pub struct Native {
    service: Obj,
}
impl Native {
    pub fn new() -> Self {
        Self {
            service: send![objc2::class!(SMAppService), mainAppService],
        }
    }
}
impl Adapter for Native {
    fn status(&self) -> Status {
        Status::from_native(send![&*self.service, status])
    }
    fn set_enabled(&self, enabled: bool) -> Result<(), Message> {
        let mut error: *mut AnyObject = std::ptr::null_mut();
        let success: bool = if enabled {
            send![&*self.service,registerAndReturnError:&mut error]
        } else {
            send![&*self.service,unregisterAndReturnError:&mut error]
        };
        if success {
            return Ok(());
        }
        let detail: Message = if error.is_null() {
            msg!("mac.startup.no_details", "macOS reported no error details.")
        } else {
            let description: objc2::rc::Retained<NSString> = send![&*error, localizedDescription];
            description.to_string().into()
        };
        Err(if enabled {
            msg!(
                "mac.startup.enable_error",
                "Cannot enable login startup: {error}",
                error = detail
            )
        } else {
            msg!(
                "mac.startup.disable_error",
                "Cannot disable login startup: {error}",
                error = detail
            )
        })
    }
    fn open_settings(&self) {
        let _: () = send![objc2::class!(SMAppService), openSystemSettingsLoginItems];
    }
}

const CORE_EVENT: u32 = u32::from_be_bytes(*b"aevt");
const OPEN_APPLICATION: u32 = u32::from_be_bytes(*b"oapp");
const PROPERTY_DATA: u32 = u32::from_be_bytes(*b"prdt");
const LOGIN_ITEM: u32 = u32::from_be_bytes(*b"lgit");
fn login_event(event: Option<&AnyObject>) -> bool {
    let Some(event) = event else {
        return false;
    };
    let class: u32 = send![event, eventClass];
    let id: u32 = send![event, eventID];
    if class != CORE_EVENT || id != OPEN_APPLICATION {
        return false;
    }
    let reason: Option<Obj> = send![event,paramDescriptorForKeyword:PROPERTY_DATA];
    reason.is_some_and(|r| {
        let value: u32 = send![&*r, enumCodeValue];
        value == LOGIN_ITEM
    })
}
pub fn is_login_launch() -> bool {
    let manager: Obj = send![objc2::class!(NSAppleEventManager), sharedAppleEventManager];
    let event: Option<Obj> = send![&*manager, currentAppleEvent];
    login_event(event.as_deref())
}

#[cfg(test)]
pub fn verify_launch_events() {
    fn event(class: u32, id: u32, reason: Option<u32>) -> Obj {
        let event: Obj = send![objc2::class!(NSAppleEventDescriptor),appleEventWithEventClass:class,eventID:id,targetDescriptor:None::<&AnyObject>,returnID:-1i16,transactionID:0i32];
        if let Some(reason) = reason {
            let descriptor: Obj =
                send![objc2::class!(NSAppleEventDescriptor),descriptorWithEnumCode:reason];
            let _: () = send![&*event,setParamDescriptor:&*descriptor,forKeyword:PROPERTY_DATA];
        }
        event
    }
    assert!(!login_event(None));
    for (class, id, reason, expected) in [
        (CORE_EVENT, OPEN_APPLICATION, Some(LOGIN_ITEM), true),
        (CORE_EVENT, OPEN_APPLICATION, None, false),
        (
            CORE_EVENT,
            OPEN_APPLICATION,
            Some(u32::from_be_bytes(*b"othr")),
            false,
        ),
        (
            CORE_EVENT,
            u32::from_be_bytes(*b"rapp"),
            Some(LOGIN_ITEM),
            false,
        ),
        (0, OPEN_APPLICATION, Some(LOGIN_ITEM), false),
    ] {
        let event = event(class, id, reason);
        assert_eq!(login_event(Some(&event)), expected);
    }
    println!(
        "Native Apple-event login classification passed; missing, ordinary and reopen events remain explicit launch."
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;
    #[derive(Default)]
    struct State {
        status: Cell<isize>,
        writes: RefCell<Vec<bool>>,
        failure: Cell<bool>,
        changed_on_failure: Cell<Option<isize>>,
        settings: Cell<usize>,
    }
    struct Fake(Rc<State>);
    impl Adapter for Fake {
        fn status(&self) -> Status {
            Status::from_native(self.0.status.get())
        }
        fn set_enabled(&self, enabled: bool) -> Result<(), Message> {
            self.0.writes.borrow_mut().push(enabled);
            if self.0.failure.get() {
                if let Some(status) = self.0.changed_on_failure.get() {
                    self.0.status.set(status);
                }
                Err("Injected registration failure".into())
            } else {
                self.0.status.set(if enabled { 1 } else { 0 });
                Ok(())
            }
        }
        fn open_settings(&self) {
            self.0.settings.set(self.0.settings.get() + 1);
        }
    }
    #[test]
    fn no_implicit_registration_and_confirmed_toggle() {
        let state = Rc::new(State::default());
        let controller = Controller::new(Box::new(Fake(state.clone())));
        assert_eq!(controller.refresh(), Status::NotRegistered);
        assert!(state.writes.borrow().is_empty());
        controller.toggle();
        assert_eq!(controller.status(), Status::Enabled);
        controller.toggle();
        assert_eq!(controller.status(), Status::NotRegistered);
        assert_eq!(*state.writes.borrow(), [true, false]);
        controller.open_settings();
        assert_eq!(state.settings.get(), 1);
        assert_eq!(*state.writes.borrow(), [true, false]);
    }
    #[test]
    fn first_registration_and_unknown_states_remain_distinct() {
        let state = Rc::new(State::default());
        state.status.set(3);
        let controller = Controller::new(Box::new(Fake(state.clone())));
        assert_eq!(controller.status(), Status::NotFound);
        assert_eq!(controller.status().checkbox(), 0);
        assert!(controller.status().available());
        assert!(state.writes.borrow().is_empty());
        controller.toggle();
        assert_eq!(*state.writes.borrow(), [true]);
        assert_eq!(controller.status(), Status::Enabled);
        state.status.set(99);
        controller.refresh();
        controller.toggle();
        assert_eq!(controller.status(), Status::Unavailable(99));
        assert_eq!(controller.status().checkbox(), 0);
        assert!(!controller.status().available());
        assert_eq!(*state.writes.borrow(), [true]);
    }
    #[test]
    fn displayed_choice_survives_external_changes_without_redundant_writes() {
        let state = Rc::new(State::default());
        let controller = Controller::new(Box::new(Fake(state.clone())));
        // Unchecked -> enable must not unregister a concurrently enabled app.
        state.status.set(1);
        controller.toggle();
        assert_eq!(controller.status(), Status::Enabled);
        assert!(state.writes.borrow().is_empty());
        // Checked -> disable must not re-register an app concurrently disabled by the OS.
        state.status.set(0);
        controller.toggle();
        assert_eq!(controller.status(), Status::NotRegistered);
        assert!(state.writes.borrow().is_empty());
        // An approval-required registration satisfies registration intent, without a retry.
        state.status.set(2);
        controller.toggle();
        assert_eq!(controller.status(), Status::RequiresApproval);
        assert!(state.writes.borrow().is_empty());
        controller.toggle();
        assert_eq!(*state.writes.borrow(), [false]);
        assert_eq!(controller.status(), Status::NotRegistered);
        // Service-not-found is not a confirmed unregistered record: honor explicit cancellation.
        state.status.set(1);
        controller.refresh();
        state.status.set(3);
        controller.toggle();
        assert_eq!(controller.status(), Status::NotRegistered);
        assert_eq!(*state.writes.borrow(), [false, false]);
        // Neither an unknown fresh state nor an unavailable displayed control authorizes writes.
        state.status.set(99);
        controller.toggle();
        assert_eq!(controller.status(), Status::Unavailable(99));
        state.status.set(0);
        controller.toggle();
        assert_eq!(controller.status(), Status::NotRegistered);
        assert_eq!(*state.writes.borrow(), [false, false]);
    }
    #[test]
    fn explicit_already_satisfied_choice_clears_prior_error() {
        let state = Rc::new(State::default());
        let controller = Controller::new(Box::new(Fake(state.clone())));
        state.failure.set(true);
        controller.toggle();
        assert!(controller.message().to_string().contains("Injected"));
        assert_eq!(state.writes.borrow().len(), 1);
        state.status.set(1);
        controller.toggle();
        assert_eq!(controller.status(), Status::Enabled);
        assert!(!controller.message().to_string().contains("Injected"));
        assert_eq!(state.writes.borrow().len(), 1);
    }
    #[test]
    fn failure_retains_error_and_observes_real_state_without_retry() {
        let state = Rc::new(State::default());
        let controller = Controller::new(Box::new(Fake(state.clone())));
        state.failure.set(true);
        controller.toggle();
        assert_eq!(controller.status(), Status::NotRegistered);
        assert!(controller.message().to_string().contains("Injected"));
        controller.refresh();
        assert_eq!(state.writes.borrow().len(), 1);
        assert!(controller.message().to_string().contains("Injected"));
        state.changed_on_failure.set(Some(2));
        controller.toggle();
        assert_eq!(
            controller.status(),
            Status::RequiresApproval,
            "failed operation must not overwrite observed native change"
        );
        state.failure.set(false);
        controller.toggle();
        assert_eq!(controller.status(), Status::NotRegistered);
        assert!(!controller.message().to_string().contains("Injected"));
    }
}
