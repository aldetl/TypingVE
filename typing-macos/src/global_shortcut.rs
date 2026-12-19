//! Main-thread global toggle registration, guarded preference changes and local recording.
use crate::{input::Runtime, profile_controls::*};
use std::{cell::Cell, ffi::c_void, ptr::null_mut, rc::Rc};
use typing_core::{Chord, Message, Modifiers as M, msg};
use typing_host::profiles::{Application, guarded_write};

type Native = *mut c_void;
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HotKeyId {
    signature: u32,
    id: u32,
}
#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}
const SIGNATURE: u32 = u32::from_be_bytes(*b"TyGS");
const KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const PRESSED: u32 = 5;
const RELEASED: u32 = 6;
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> Native;
    fn InstallEventHandler(
        target: Native,
        handler: unsafe extern "C" fn(Native, Native, Native) -> i32,
        count: u32,
        events: *const EventType,
        context: Native,
        out: *mut Native,
    ) -> i32;
    fn RemoveEventHandler(handler: Native) -> i32;
    fn RegisterEventHotKey(
        code: u32,
        modifiers: u32,
        id: HotKeyId,
        target: Native,
        options: u32,
        out: *mut Native,
    ) -> i32;
    fn UnregisterEventHotKey(key: Native) -> i32;
    fn GetEventKind(event: Native) -> u32;
    fn GetEventParameter(
        event: Native,
        name: u32,
        kind: u32,
        actual: *mut u32,
        size: u32,
        actual_size: *mut u32,
        data: *mut HotKeyId,
    ) -> i32;
    fn CopySymbolicHotKeys(out: *mut Native) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(value: Native);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Combination {
    pub code: u32,
    pub modifiers: u32,
}
pub fn combination(chord: Chord) -> Result<Combination, Message> {
    let m = chord.modifiers;
    let mut modifiers = 0;
    for (family, left, right, native) in [
        (M::COMMAND, M::LEFT_COMMAND, M::RIGHT_COMMAND, 1 << 8),
        (M::SHIFT, M::LEFT_SHIFT, M::RIGHT_SHIFT, 1 << 9),
        (M::ALT, M::LEFT_ALT, M::RIGHT_ALT, 1 << 11),
        (M::CONTROL, M::LEFT_CONTROL, M::RIGHT_CONTROL, 1 << 12),
    ] {
        if [family, left, right]
            .into_iter()
            .any(|flag| m.contains(flag))
        {
            modifiers |= native;
        }
    }
    let code = crate::plan::native(chord.key)?;
    if modifiers & ((1 << 8) | (1 << 11) | (1 << 12)) == 0
        || m.contains(M::CAPS_LOCK)
        || code == 57
        || crate::plan::modifier(code) != 0
    {
        return Err(msg!(
            "mac.shortcut.shape",
            "Use Command, Control or Option with a supported key; Shift is optional."
        ));
    }
    if modifiers & ((1 << 8) | (1 << 12)) == 0 && matches!(code, 51 | 117) {
        return Err(msg!(
            "mac.shortcut.deletion_conflict",
            "Option word-deletion shortcuts are reserved. Add Command or Control, or choose another key."
        ));
    }
    Ok(Combination {
        code: u32::from(code),
        modifiers,
    })
}
fn canonical(chord: Chord) -> Result<Chord, Message> {
    let combo = combination(chord)?;
    let mut modifiers = M::default();
    for (flag, bit) in [
        (M::COMMAND, 8),
        (M::SHIFT, 9),
        (M::ALT, 11),
        (M::CONTROL, 12),
    ] {
        if combo.modifiers & (1 << bit) != 0 {
            modifiers = modifiers.with(flag);
        }
    }
    Ok(Chord {
        key: chord.key,
        modifiers,
    })
}
struct Context {
    runtime: Rc<Runtime>,
    pressed: Cell<bool>,
    id: Cell<u32>,
}
impl Context {
    fn dispatch(&self, kind: u32) {
        if kind == PRESSED && !self.pressed.replace(true) {
            self.runtime.toggle();
        }
        if kind == RELEASED {
            self.pressed.set(false);
        }
    }
}
unsafe extern "C" fn handler(_call: Native, event: Native, context: Native) -> i32 {
    // The application owner removes the handler before releasing this boxed context.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let context = unsafe { &*(context as *const Context) };
        let mut id = HotKeyId::default();
        let status = unsafe {
            GetEventParameter(
                event,
                u32::from_be_bytes(*b"----"),
                u32::from_be_bytes(*b"hkid"),
                null_mut(),
                std::mem::size_of::<HotKeyId>() as u32,
                null_mut(),
                &mut id,
            )
        };
        if status != 0 || id.signature != SIGNATURE || id.id != context.id.get() {
            return -9874;
        }
        // Mapping sheets and their local recorders must not invoke the global toggle.
        let app = new_application();
        let modal: Option<Obj> = send![&*app, modalWindow];
        if modal.is_some() {
            context.pressed.set(false);
            return 0;
        }
        context.dispatch(unsafe { GetEventKind(event) });
        0
    }))
    .unwrap_or(-9874)
}
struct Registration {
    reference: Native,
    combination: Combination,
    id: u32,
}
pub struct Controller {
    context: Box<Context>,
    handler: Native,
    registration: Option<Registration>,
    pending: Vec<(Registration, Message)>,
    unregister: unsafe extern "C" fn(Native) -> i32,
    remove_handler: unsafe extern "C" fn(Native) -> i32,
    serial: u32,
    suspended: bool,
}
impl Controller {
    pub fn new(runtime: Rc<Runtime>) -> Self {
        Self {
            context: Box::new(Context {
                runtime,
                pressed: Cell::new(false),
                id: Cell::new(0),
            }),
            handler: null_mut(),
            registration: None,
            pending: Vec::new(),
            unregister: UnregisterEventHotKey,
            remove_handler: RemoveEventHandler,
            serial: 0,
            suspended: false,
        }
    }
    fn prepare(&mut self, chord: Chord) -> Result<Registration, Message> {
        let combination = combination(chord)?;
        check_system(combination)?;
        unsafe {
            if self.handler.is_null() {
                let events = [
                    EventType {
                        class: KEYBOARD,
                        kind: PRESSED,
                    },
                    EventType {
                        class: KEYBOARD,
                        kind: RELEASED,
                    },
                ];
                let status = InstallEventHandler(
                    GetApplicationEventTarget(),
                    handler,
                    2,
                    events.as_ptr(),
                    &mut *self.context as *mut Context as Native,
                    &mut self.handler,
                );
                if status != 0 {
                    return Err(native_error(status));
                }
            }
            self.serial = self.serial.wrapping_add(1).max(1);
            let mut reference = null_mut();
            let status = RegisterEventHotKey(
                combination.code,
                combination.modifiers,
                HotKeyId {
                    signature: SIGNATURE,
                    id: self.serial,
                },
                GetApplicationEventTarget(),
                1,
                &mut reference,
            );
            if status != 0 {
                return Err(native_error(status));
            }
            Ok(Registration {
                reference,
                combination,
                id: self.serial,
            })
        }
    }
    // Every prepared/active registration is either current, closed, or retained here.
    // In particular, fallible native cleanup must never happen in Registration::drop.
    fn retire(&mut self, registration: Option<Registration>) -> Result<(), Message> {
        if let Some(registration) = registration {
            let status = unsafe { (self.unregister)(registration.reference) };
            if status != 0 {
                let error = cleanup_error(status);
                self.pending.push((registration, error.clone()));
                return Err(error);
            }
        }
        Ok(())
    }
    fn commit(&mut self, registration: Option<Registration>) -> Result<(), Message> {
        self.context
            .id
            .set(registration.as_ref().map_or(0, |r| r.id));
        self.context.pressed.set(false);
        let old = std::mem::replace(&mut self.registration, registration);
        self.retire(old)
    }
    pub fn load(&mut self, chord: Option<Chord>) -> Result<(), Message> {
        if let Some((_, error)) = self.pending.first() {
            return Err(error.clone());
        }
        self.suspended = false;
        let registration = chord.map(|c| self.prepare(c)).transpose()?;
        self.commit(registration)
    }
    pub fn save(
        &mut self,
        application: &mut Application,
        chord: Option<Chord>,
    ) -> Result<(), Message> {
        if self.suspended {
            self.suspend()?;
        }
        if let Some((_, error)) = self.pending.first() {
            return Err(error.clone());
        }
        let chord = chord.map(canonical).transpose()?;
        if self.suspended
            && let Some(chord) = chord
        {
            check_system(combination(chord)?)?;
        }
        let candidate = Application::parse(
            application.path.clone(),
            source_with_shortcut(&application.source, chord),
        )?;
        let same = chord.map(combination).transpose()?
            == self.registration.as_ref().map(|r| r.combination);
        let prepared = if same || self.suspended {
            None
        } else {
            chord.map(|c| self.prepare(c)).transpose()?
        };
        if let Err(error) = guarded_write(
            &application.path,
            candidate.source.as_bytes(),
            Some(application.source.as_bytes()),
            false,
        ) {
            return match self.retire(prepared) {
                Ok(()) => Err(error),
                Err(cleanup) => Err(Message::join([error, cleanup], "\n")),
            };
        }
        // The file commit succeeded. Publish that saved choice even if retiring
        // the previous native handle needs a later Disable cleanup attempt.
        *application = candidate;
        if !same {
            self.commit(prepared)?;
        }
        Ok(())
    }
    pub fn suspend(&mut self) -> Result<(), Message> {
        self.suspended = true;
        self.context.id.set(0);
        self.context.pressed.set(false);
        let mut registrations = std::mem::take(&mut self.pending)
            .into_iter()
            .map(|(registration, _)| registration)
            .collect::<Vec<_>>();
        registrations.extend(self.registration.take());
        for registration in registrations {
            let _ = self.retire(Some(registration));
        }
        if let Some((_, error)) = self.pending.first() {
            return Err(error.clone());
        }
        if !self.handler.is_null() {
            let status = unsafe { (self.remove_handler)(self.handler) };
            if status != 0 {
                return Err(cleanup_error(status));
            }
            self.handler = null_mut();
        }
        Ok(())
    }
    pub fn resume(&mut self, chord: Option<Chord>) -> Result<(), Message> {
        if !self.suspended {
            return self
                .pending
                .first()
                .map_or(Ok(()), |(_, error)| Err(error.clone()));
        }
        // Retry a preceding failed teardown before creating another registration.
        self.suspend()?;
        self.suspended = false;
        if let Err(error) = self.load(chord) {
            let _ = self.suspend();
            return Err(error);
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn native_stopped(&self) -> bool {
        self.registration.is_none() && self.pending.is_empty() && self.handler.is_null()
    }
    pub fn stop(&mut self) {
        if let Err(error) = self.suspend() {
            eprintln!("{error}");
        }
    }
    pub fn record(&mut self, sender: &objc2::runtime::AnyObject) -> Result<Option<Chord>, Message> {
        let was_suspended = self.suspended;
        let generation = self.context.runtime.observations().lock().generation;
        let old = self.registration.as_ref().map(|r| r.combination);
        // Temporarily unregister so re-recording the old combination reaches local events.
        self.suspend()?;
        let result = record_local(sender, &self.context.runtime);
        self.suspended =
            was_suspended || self.context.runtime.observations().lock().generation != generation;
        let restored = if let Some(combo) = old.filter(|_| !self.suspended) {
            let mut modifiers = M::default();
            for (flag, bit) in [
                (M::COMMAND, 8),
                (M::SHIFT, 9),
                (M::ALT, 11),
                (M::CONTROL, 12),
            ] {
                if combo.modifiers & (1 << bit) != 0 {
                    modifiers = modifiers.with(flag);
                }
            }
            self.load(Some(Chord {
                key: crate::capture::key(combo.code as u16),
                modifiers,
            }))
        } else {
            Ok(())
        };
        restored.map_err(|error| {
            msg!(
                "mac.shortcut.restore",
                "Cannot restore the previous shortcut: {error}",
                error = error
            )
        })?;
        result
    }
}
impl Drop for Controller {
    fn drop(&mut self) {
        self.stop();
        if !self.handler.is_null() {
            unsafe {
                (self.remove_handler)(self.handler);
            }
        }
    }
}
fn cleanup_error(status: i32) -> Message {
    msg!(
        "mac.shortcut.cleanup",
        "Cannot unregister the global shortcut (macOS error {code}). Retry Disable before enabling.",
        code = status
    )
}
fn native_error(status: i32) -> Message {
    msg!(
        "mac.shortcut.registration",
        "Cannot register the shortcut (macOS error {code}). Choose another combination.",
        code = status
    )
}
fn check_system(combination: Combination) -> Result<(), Message> {
    let mut array = null_mut();
    let status = unsafe { CopySymbolicHotKeys(&mut array) };
    if status != 0 {
        return Err(native_error(status));
    }
    if array.is_null() {
        return Err(native_error(-50));
    }
    let array_object = unsafe { &*(array as *const objc2::runtime::AnyObject) };
    let count: usize = send![array_object, count];
    let mut conflict = false;
    for i in 0..count {
        let entry: Obj = send![array_object,objectAtIndex:i];
        let enabled: Option<Obj> = send![&*entry,objectForKey:&*text("kHISymbolicHotKeyEnabled")];
        let code: Option<Obj> = send![&*entry,objectForKey:&*text("kHISymbolicHotKeyCode")];
        let modifiers: Option<Obj> =
            send![&*entry,objectForKey:&*text("kHISymbolicHotKeyModifiers")];
        if let (Some(enabled), Some(code), Some(modifiers)) = (enabled, code, modifiers) {
            let enabled: bool = send![&*enabled, boolValue];
            let code: u32 = send![&*code, unsignedIntValue];
            let modifiers: u32 = send![&*modifiers, unsignedIntValue];
            conflict |= enabled && code == combination.code && modifiers == combination.modifiers;
        }
    }
    unsafe {
        CFRelease(array);
    }
    if conflict {
        Err(msg!(
            "mac.shortcut.system_conflict",
            "This shortcut is used by macOS. Choose another combination."
        ))
    } else {
        Ok(())
    }
}
fn record_local(
    sender: &objc2::runtime::AnyObject,
    runtime: &Runtime,
) -> Result<Option<Chord>, Message> {
    let app = new_application();
    let window: Option<Obj> = send![sender, window];
    let generation = runtime.observations().lock().generation;
    let held: u64 = send![objc2::class!(NSEvent), modifierFlags];
    if held & crate::native::MODIFIERS != 0 {
        return Err(msg!(
            "mac.ui.release_modifiers_before_recording",
            "Release modifiers before recording."
        ));
    }
    let mut recorder = typing_host::profiles::Recorder::default();
    loop {
        let active: bool = send![&*app, isActive];
        if !active
            || !window.as_ref().is_some_and(|w| send![&**w, isKeyWindow])
            || runtime.observations().lock().generation != generation
        {
            return Ok(None);
        }
        let date: Obj = send![objc2::class!(NSDate),dateWithTimeIntervalSinceNow:0.1f64];
        let event: Option<Obj> = send![&*app,nextEventMatchingMask:u64::MAX,untilDate:&*date,inMode:objc2_foundation::NSDefaultRunLoopMode,dequeue:true];
        let Some(event) = event else {
            continue;
        };
        let kind: usize = send![&*event, type];
        if matches!(kind, 10..=12) {
            let code: u16 = send![&*event, keyCode];
            if code == 53 {
                return Ok(None);
            }
            let flags: u64 = send![&*event, modifierFlags];
            if flags & (1 << 23) != 0 || code == 57 {
                return Err(msg!(
                    "mac.shortcut.shape",
                    "Use Command, Control or Option with a supported key; Shift is optional."
                ));
            }
            if kind == 12 && code == 255 {
                continue;
            }
            if kind == 10 && send![&*event, isARepeat] {
                return Err(msg!(
                    "mac.ui.release_held_keys_before_recording",
                    "Release held keys before recording."
                ));
            }
            let key = crate::capture::key(code);
            if key == typing_core::Key::NONE {
                return Err(msg!(
                    "mac.ui.this_key_cannot_be_recorded_on_mac",
                    "This key cannot be recorded on Mac."
                ));
            }
            let down = kind == 10 || kind == 12 && flags & crate::capture::side_mask(code) != 0;
            recorder.input(key, down);
            if recorder.released() {
                if let Some(error) = recorder.error.take() {
                    return Err(error);
                }
                if let Some(chord) = recorder.chord.take() {
                    return canonical(
                        chord
                            .parse()
                            .map_err(|e: typing_core::KeyParseError| e.diagnostic())?,
                    )
                    .map(Some);
                }
            }
        } else {
            // Leaving the focused recording control cancels; do not dispatch an abandoning action mid-recording.
            if matches!(kind, 1 | 3 | 25 | 27) {
                return Ok(None);
            }
            let _: () = send![&*app,sendEvent:&*event];
        }
    }
}
fn new_application() -> Obj {
    send![objc2::class!(NSApplication), sharedApplication]
}

fn source_with_shortcut(source: &str, chord: Option<Chord>) -> String {
    let ending = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut output = String::new();
    let mut common = false;
    let mut found = false;
    for line in source.split_inclusive('\n') {
        let value = line.trim_start_matches('\u{feff}').trim();
        if value.starts_with('[') && value.ends_with(']') {
            common = value == "[common]";
            if common {
                found = true;
                output.push_str(line);
                if let Some(chord) = chord {
                    if !output.ends_with('\n') {
                        output.push_str(ending);
                    }
                    output.push_str(&format!("hotkey={chord}{ending}"));
                }
                continue;
            }
        }
        if common
            && value
                .split_once('=')
                .is_some_and(|(k, _)| k.trim() == "hotkey")
        {
            continue;
        }
        output.push_str(line);
    }
    if !found && let Some(chord) = chord {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push_str(ending);
        }
        output.push_str(&format!("[common]{ending}hotkey={chord}{ending}"));
    }
    output
}

#[cfg(test)]
#[allow(dead_code)]
#[path = "global_shortcut_native_tests.rs"]
mod native_tests;
#[cfg(test)]
#[allow(dead_code)]
pub fn verify() {
    native_tests::verify();
}

#[cfg(test)]
mod tests {
    use super::*;
    thread_local! {
        static RELEASES: std::cell::RefCell<(usize, Vec<usize>, usize)> = const { std::cell::RefCell::new((0, Vec::new(), 0)) };
    }
    unsafe extern "C" fn unregister_fixture(reference: Native) -> i32 {
        RELEASES.with(|state| {
            let mut state = state.borrow_mut();
            state.1.push(reference as usize);
            if reference as usize == 1 && state.0 > 0 {
                state.0 -= 1;
                -50
            } else {
                0
            }
        })
    }
    unsafe extern "C" fn remove_fixture(_: Native) -> i32 {
        RELEASES.with(|state| state.borrow_mut().2 += 1);
        0
    }
    fn registration_fixture(id: usize) -> Registration {
        Registration {
            reference: std::ptr::without_provenance_mut(id),
            combination: Combination {
                code: id as u32,
                modifiers: 0,
            },
            id: id as u32,
        }
    }
    #[test]
    fn failed_replacement_cleanup_is_owned_until_disable_retries_every_handle() {
        let runtime = Rc::new(Runtime::new("/unused-shortcut-cleanup".into()));
        let mut controller = Controller::new(runtime.clone());
        controller.unregister = unregister_fixture;
        controller.remove_handler = remove_fixture;
        controller.handler = std::ptr::without_provenance_mut(1000);
        controller.registration = Some(registration_fixture(1));
        RELEASES.with(|state| *state.borrow_mut() = (3, Vec::new(), 0));
        assert!(controller.commit(Some(registration_fixture(2))).is_err());
        assert_eq!(controller.registration.as_ref().unwrap().id, 2);
        assert_eq!(controller.pending.len(), 1);
        assert!(controller.suspend().is_err());
        assert!(controller.registration.is_none());
        assert_eq!(controller.pending.len(), 1);
        assert!(!controller.native_stopped());
        assert!(
            controller.resume(None).is_err(),
            "fresh startup cannot bypass outstanding cleanup"
        );
        // The next explicit cleanup attempt succeeds once the native failure clears.
        controller.suspend().unwrap();
        assert!(controller.native_stopped());
        RELEASES.with(|state| {
            let state = state.borrow();
            assert!(
                state.1.contains(&2),
                "cleanup must attempt the replacement too"
            );
            assert_eq!(
                state.2, 1,
                "handler is removed only after all keys are unregistered"
            );
        });
        runtime.acknowledge_exit();
    }

    #[test]
    fn native_modifier_families_and_unsupported_shapes() {
        assert_eq!(
            combination("LCommand+RControlKey+J".parse().unwrap()).unwrap(),
            combination("Command+Control+J".parse().unwrap()).unwrap()
        );
        assert_eq!(
            canonical("LCommand+RMenu+J".parse().unwrap())
                .unwrap()
                .to_string(),
            "Command+Alt+J"
        );
        for source in [
            "J",
            "Shift+J",
            "CapsLock+J",
            "Command+CapsLock",
            "Command+F1",
        ] {
            assert!(combination(source.parse().unwrap()).is_err(), "{source}");
        }
    }
    #[test]
    fn preference_preserves_bom_crlf_other_settings_and_clear_removes_only_hotkey() {
        let source = "\u{feff}[common]\r\n; keep\r\nhotkey=Control+J\r\nmode_cursor_tip=on\r\n[profiles]\r\nactive=custom.ini\r\n";
        let next = source_with_shortcut(source, Some("Command+J".parse().unwrap()));
        assert_eq!(
            next,
            "\u{feff}[common]\r\nhotkey=Command+J\r\n; keep\r\nmode_cursor_tip=on\r\n[profiles]\r\nactive=custom.ini\r\n"
        );
        assert_eq!(
            source_with_shortcut(&next, None),
            source.replace("hotkey=Control+J\r\n", "")
        );
        assert_eq!(
            source_with_shortcut("[common]", Some("Command+J".parse().unwrap())),
            "[common]\nhotkey=Command+J\n"
        );
    }
    #[test]
    fn one_toggle_per_press_and_disabled_state_can_request_enable() {
        let runtime = Rc::new(Runtime::new("/nonexistent".into()));
        let context = Context {
            runtime: runtime.clone(),
            pressed: Cell::new(false),
            id: Cell::new(1),
        };
        context.dispatch(PRESSED);
        assert_eq!(
            runtime.observations().lock().session.target,
            typing_host::Lifecycle::Enable
        );
        context.dispatch(PRESSED);
        assert_eq!(
            runtime.observations().lock().session.target,
            typing_host::Lifecycle::Enable
        );
        context.dispatch(RELEASED);
        context.dispatch(PRESSED);
        assert_eq!(
            runtime.observations().lock().session.target,
            typing_host::Lifecycle::Disable
        );
        runtime.request(typing_host::Lifecycle::Quit);
        runtime.acknowledge_exit();
    }
}
