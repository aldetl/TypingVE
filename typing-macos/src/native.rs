//! Native observation/capture bindings. Posting is exclusively provided by InputSim.
use std::ffi::c_void;
pub type Native = *mut c_void;
pub type Callback = unsafe extern "C" fn(Native, u32, Native, Native) -> Native;
pub const MODIFIERS: u64 = (0xf << 17) | (1 << 23);
pub const DOWN: u32 = 10;
pub const UP: u32 = 11;
pub const FLAGS: u32 = 12;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGSessionCopyCurrentDictionary() -> Native;
    pub fn CGPreflightPostEventAccess() -> bool;
    pub fn CGRequestPostEventAccess() -> bool;
    pub fn CGRequestListenEventAccess() -> bool;
    pub fn CGEventGetIntegerValueField(event: Native, field: u32) -> i64;
    pub fn CGEventGetFlags(event: Native) -> u64;
    pub fn CGEventSetFlags(event: Native, flags: u64);
    pub fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
    pub fn CGEventSourceFlagsState(state: i32) -> u64;
    pub fn CGEventTapCreate(
        location: u32,
        place: u32,
        options: u32,
        mask: u64,
        callback: Callback,
        context: Native,
    ) -> Native;
    pub fn CGEventTapEnable(tap: Native, enable: bool);
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub static kCFRunLoopDefaultMode: Native;
    pub fn CFRunLoopGetCurrent() -> Native;
    pub fn CFMachPortCreateRunLoopSource(allocator: Native, port: Native, order: isize) -> Native;
    pub fn CFRunLoopAddSource(loop_: Native, source: Native, mode: Native);
    pub fn CFRunLoopRemoveSource(loop_: Native, source: Native, mode: Native);
    pub fn CFRunLoopRunInMode(mode: Native, seconds: f64, return_after_source: bool) -> i32;
    pub fn CFRelease(object: Native);
    pub fn CFMachPortInvalidate(port: Native);
    fn CFDictionaryGetValue(dictionary: Native, key: Native) -> Native;
    fn CFBooleanGetValue(value: Native) -> bool;
}
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    pub fn AXIsProcessTrusted() -> bool;
    pub fn AXIsProcessTrustedWithOptions(options: Native) -> bool;
    pub static kAXTrustedCheckOptionPrompt: Native;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: Native;
    fn CFDictionaryCreate(
        allocator: Native,
        keys: *const Native,
        values: *const Native,
        count: isize,
        key_callbacks: Native,
        value_callbacks: Native,
    ) -> Native;
}

pub fn readiness() -> Result<(), typing_core::Message> {
    // SAFETY: Nonprompting process-level native queries take no borrowed pointers.
    unsafe {
        if !AXIsProcessTrusted() {
            return Err(typing_core::msg!(
                "mac.access.required",
                "Allow TypingVE in System Settings > Privacy & Security > Accessibility, then Enable again."
            ));
        }
        if !CGPreflightPostEventAccess() {
            return Err(typing_core::msg!(
                "mac.access.posting",
                "Posting access unavailable. Check Accessibility; if already allowed, quit and reopen TypingVE, then Enable."
            ));
        }
    }
    Ok(())
}

pub fn request_access() {
    // SAFETY: The one-element dictionary borrows constant CF keys/values until this call returns.
    unsafe {
        let key = kAXTrustedCheckOptionPrompt;
        let value = kCFBooleanTrue;
        let options = CFDictionaryCreate(
            std::ptr::null_mut(),
            &key,
            &value,
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if !options.is_null() {
            AXIsProcessTrustedWithOptions(options);
            CFRelease(options);
        }
        CGRequestListenEventAccess();
        CGRequestPostEventAccess();
    }
}

/// Sample only documented public session keys when installing fresh observations.
pub fn session_active() -> bool {
    unsafe {
        let dictionary = CGSessionCopyCurrentDictionary();
        if dictionary.is_null() {
            return false;
        }
        let active = [c"kCGSSessionOnConsoleKey", c"kCGSessionLoginDoneKey"]
            .iter()
            .all(|key| {
                let key = CFStringCreateWithCString(std::ptr::null_mut(), key.as_ptr(), 0x08000100);
                let value = CFDictionaryGetValue(dictionary, key);
                CFRelease(key);
                !value.is_null() && CFBooleanGetValue(value)
            });
        CFRelease(dictionary);
        active
    }
}

pub fn physical_flags() -> u64 {
    unsafe { CGEventSourceFlagsState(1) & MODIFIERS }
}
pub fn physical_down(key: u16) -> bool {
    unsafe { CGEventSourceKeyState(1, key) }
}

pub fn baseline() -> Vec<u16> {
    // Exclude Caps Lock: its native toggle is not an ordinary held-key identity.
    (0..128)
        .filter(|&key| key != 57 && unsafe { CGEventSourceKeyState(1, key) })
        .collect()
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}
/// The installed SDK marks this API non-thread-safe; callers stay on AppKit's main thread.
pub fn secure_input_enabled(_main: objc2::MainThreadMarker) -> bool {
    unsafe { IsSecureEventInputEnabled() != 0 }
}

/// Nonprompting observations; keyboard admission remains owned by Runtime.
pub fn accessibility_trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}
pub fn posting_allowed() -> bool {
    unsafe { CGPreflightPostEventAccess() }
}

#[path = "caps.rs"]
pub mod caps;

/// A single local Gregorian clock snapshot; the core owns output formatting.
pub struct Clock {
    year: u16,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    am: String,
    pm: String,
}
impl Clock {
    pub fn now() -> Self {
        use objc2::{
            msg_send,
            rc::{Retained, autoreleasepool},
            runtime::AnyObject,
        };
        use objc2_foundation::NSString;
        autoreleasepool(|_| unsafe {
            let date: Retained<AnyObject> = msg_send![objc2::class!(NSDate), date];
            let calendar: Retained<AnyObject> = msg_send![objc2::class!(NSCalendar), calendarWithIdentifier: &*NSString::from_str("gregorian")];
            let components: Retained<AnyObject> =
                msg_send![&*calendar, components: 124usize, fromDate: &*date];
            let formatter: Retained<AnyObject> = msg_send![objc2::class!(NSDateFormatter), new];
            let am: Retained<NSString> = msg_send![&*formatter, AMSymbol];
            let pm: Retained<NSString> = msg_send![&*formatter, PMSymbol];
            let year: isize = msg_send![&*components, year];
            let month: isize = msg_send![&*components, month];
            let day: isize = msg_send![&*components, day];
            let hour: isize = msg_send![&*components, hour];
            let minute: isize = msg_send![&*components, minute];
            Self {
                year: year as u16,
                month: month as u8,
                day: day as u8,
                hour: hour as u8,
                minute: minute as u8,
                am: am.to_string(),
                pm: pm.to_string(),
            }
        })
    }
    pub fn local(&self) -> typing_core::LocalDateTime<'_> {
        typing_core::LocalDateTime {
            year: self.year,
            month: self.month,
            day: self.day,
            hour: self.hour,
            minute: self.minute,
            am: &self.am,
            pm: &self.pm,
        }
    }
}
#[cfg(test)]
mod clock_tests {
    #[test]
    fn clock_is_current_and_has_valid_local_components() {
        let clock = super::Clock::now();
        let local = clock.local();
        assert!(local.year >= 2026);
        assert!((1..=12).contains(&local.month));
        assert!((1..=31).contains(&local.day));
        assert!(local.hour < 24 && local.minute < 60);
        assert!(!local.am.is_empty() && !local.pm.is_empty());
    }
}

// Explicit cross-thread wakeup; registration and callbacks stay on their owner thread.
#[repr(C)]
struct RunLoopSourceContext {
    version: isize,
    info: *mut c_void,
    retain: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
    release: Option<unsafe extern "C" fn(*const c_void)>,
    description: Option<unsafe extern "C" fn(*const c_void) -> Native>,
    equal: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> bool>,
    hash: Option<unsafe extern "C" fn(*const c_void) -> usize>,
    schedule: Option<unsafe extern "C" fn(*mut c_void, Native, Native)>,
    cancel: Option<unsafe extern "C" fn(*mut c_void, Native, Native)>,
    perform: Option<unsafe extern "C" fn(*mut c_void)>,
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRunLoopSourceCreate(
        allocator: Native,
        order: isize,
        context: *mut RunLoopSourceContext,
    ) -> Native;
    fn CFRunLoopSourceSignal(source: Native);
    fn CFRunLoopSourceInvalidate(source: Native);
    fn CFRunLoopWakeUp(loop_: Native);
    fn CFRetain(value: Native) -> Native;
    fn CFStringCreateWithCString(
        allocator: Native,
        value: *const std::ffi::c_char,
        encoding: u32,
    ) -> Native;
    static kCFRunLoopCommonModes: Native;
}
struct WakeHandle {
    source: Native,
    loop_: Native,
}
// SAFETY: Immutable, retained CF handles. Only thread-safe signal/wake and retain/release
// are used through this handle. Registration invalidates callbacks on the owner thread.
unsafe impl Send for WakeHandle {}
unsafe impl Sync for WakeHandle {}
impl Drop for WakeHandle {
    fn drop(&mut self) {
        unsafe {
            CFRelease(self.source);
            CFRelease(self.loop_);
        }
    }
}
#[derive(Clone)]
pub struct RunLoopWake(std::sync::Arc<WakeHandle>);
impl RunLoopWake {
    pub fn signal(&self) {
        unsafe {
            CFRunLoopSourceSignal(self.0.source);
            CFRunLoopWakeUp(self.0.loop_);
        }
    }
}
/// A callback registration which cannot move off its creating thread.
pub struct RunLoopSource {
    wake: RunLoopWake,
    delivered: std::rc::Rc<std::cell::Cell<u64>>,
    _callback: Box<Box<dyn Fn()>>,
    _owner: std::marker::PhantomData<std::rc::Rc<()>>,
}
impl RunLoopSource {
    pub fn new(main_modes: bool, callback: impl Fn() + 'static) -> Self {
        unsafe extern "C" fn perform(info: *mut c_void) {
            // SAFETY: The owner keeps this stable box until after source invalidation.
            let callback = unsafe { &*info.cast::<Box<dyn Fn()>>() };
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(callback)).is_err() {
                // Do not unwind across the C callback boundary.
                std::process::abort();
            }
        }
        let delivered = std::rc::Rc::new(std::cell::Cell::new(0u64));
        let counter = delivered.clone();
        let mut callback: Box<Box<dyn Fn()>> = Box::new(Box::new(move || {
            counter.set(counter.get().wrapping_add(1));
            callback();
        }));
        let mut context = RunLoopSourceContext {
            version: 0,
            info: (&mut *callback as *mut Box<dyn Fn()>).cast(),
            retain: None,
            release: None,
            description: None,
            equal: None,
            hash: None,
            schedule: None,
            cancel: None,
            perform: Some(perform),
        };
        // SAFETY: ABI matches CFRunLoopSourceContext v0; only this thread runs callback.
        unsafe {
            let source = CFRunLoopSourceCreate(std::ptr::null_mut(), 0, &mut context);
            assert!(!source.is_null(), "create run-loop control source");
            let loop_ = CFRetain(CFRunLoopGetCurrent());
            CFRunLoopAddSource(
                loop_,
                source,
                if main_modes {
                    kCFRunLoopCommonModes
                } else {
                    kCFRunLoopDefaultMode
                },
            );
            if main_modes {
                let modal = CFStringCreateWithCString(
                    std::ptr::null_mut(),
                    c"NSModalPanelRunLoopMode".as_ptr(),
                    0x08000100,
                );
                assert!(!modal.is_null());
                CFRunLoopAddSource(loop_, source, modal);
                CFRelease(modal);
            }
            Self {
                wake: RunLoopWake(std::sync::Arc::new(WakeHandle { source, loop_ })),
                delivered,
                _callback: callback,
                _owner: std::marker::PhantomData,
            }
        }
    }
    pub fn wake(&self) -> RunLoopWake {
        self.wake.clone()
    }
    pub fn delivery_revision(&self) -> u64 {
        self.delivered.get()
    }
    /// Wait after reconciling state at `revision`; nested run loops may have
    /// already consumed a control signal during the reconciliation.
    pub fn run_default_mode_since(&self, revision: u64, timeout: f64) {
        if self.delivery_revision() == revision {
            unsafe {
                CFRunLoopRunInMode(kCFRunLoopDefaultMode, timeout, true);
            }
        }
    }
    pub fn invalidate(&self) {
        unsafe {
            CFRunLoopSourceInvalidate(self.wake.0.source);
        }
    }
}
impl Drop for RunLoopSource {
    fn drop(&mut self) {
        // SAFETY: !Send/!Sync registration invalidates on its owner before callback drops.
        unsafe {
            CFRunLoopSourceInvalidate(self.wake.0.source);
        }
    }
}

#[cfg(test)]
#[allow(dead_code)]
pub fn verify_wakeups() {
    use std::{cell::Cell, rc::Rc};
    let deliveries = Rc::new(Cell::new(0));
    let observed = deliveries.clone();
    let source = RunLoopSource::new(true, move || observed.set(observed.get() + 1));
    let wake = source.wake();
    let other = wake.clone();
    std::thread::spawn(move || {
        for _ in 0..8 {
            other.signal();
        }
    })
    .join()
    .unwrap();
    unsafe {
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.1, true);
    }
    assert_eq!(
        deliveries.get(),
        1,
        "cross-thread signals coalesce before servicing"
    );
    wake.signal();
    unsafe {
        let modal = CFStringCreateWithCString(
            std::ptr::null_mut(),
            c"NSModalPanelRunLoopMode".as_ptr(),
            0x08000100,
        );
        CFRunLoopRunInMode(modal, 0.1, true);
        CFRelease(modal);
    }
    assert_eq!(deliveries.get(), 2, "source runs in modal mode");
    drop(source);
    std::thread::spawn(move || wake.signal()).join().unwrap();
    unsafe {
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.01, true);
    }
    assert_eq!(
        deliveries.get(),
        2,
        "stale retained signal cannot call destroyed context"
    );
    println!("Native cross-thread/coalesced/modal wakeup and invalidation checks passed.");
}

#[test]
fn nested_control_delivery_reconciles_before_waiting_again() {
    // A private run loop has no AppKit sources/timers which could mask the lost wake.
    std::thread::spawn(|| {
        let source = RunLoopSource::new(false, || {});
        let revision = source.delivery_revision();
        source.wake().signal();
        unsafe {
            CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.1, true);
        }
        assert_ne!(source.delivery_revision(), revision);
        let started = std::time::Instant::now();
        source.run_default_mode_since(revision, 2.0);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "control serviced by a nested loop must force reconciliation before another wait"
        );
    })
    .join()
    .unwrap();
}
