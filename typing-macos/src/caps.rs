//! Physical Caps Lock observation and serialized native latch preservation.
//! HID handles stay on their owning run loop; no system key mapping is changed.
use super::{CFRelease, CFRunLoopGetCurrent, Native, kCFRunLoopDefaultMode};
use crate::inputsim::InputSim;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use typing_core::{Message, msg};

#[derive(Default)]
struct Latch {
    backend: Option<InputSim>,
    wanted: Option<bool>,
    owned: bool,
}
pub struct Control {
    library: PathBuf,
    latch: Mutex<Latch>,
    pub held: AtomicBool,
    recording: AtomicBool,
    owned_press: AtomicBool,
    restore_pending: AtomicBool,
}
impl Control {
    pub fn new(library: PathBuf) -> Self {
        Self {
            library,
            latch: Mutex::new(Latch::default()),
            held: AtomicBool::new(false),
            recording: AtomicBool::new(false),
            owned_press: AtomicBool::new(false),
            restore_pending: AtomicBool::new(false),
        }
    }
    /// Called only after both native workers have joined and cleanup succeeded.
    pub fn recording_active(&self) -> bool {
        self.recording.load(Ordering::Acquire)
    }
    pub fn reset(&self) {
        debug_assert!(!self.pending());
        *self.latch.lock().unwrap_or_else(|e| e.into_inner()) = Latch::default();
        self.held.store(false, Ordering::Release);
        self.owned_press.store(false, Ordering::Release);
    }
    fn with<T>(
        &self,
        apply: impl FnOnce(&InputSim, &mut Option<bool>, &mut bool) -> Result<T, Message>,
    ) -> Result<T, Message> {
        let mut latch = self.latch.lock().unwrap_or_else(|e| e.into_inner());
        if latch.backend.is_none() {
            latch.backend = Some(InputSim::load(&self.library)?);
        }
        let Latch {
            backend,
            wanted,
            owned,
        } = &mut *latch;
        apply(backend.as_ref().unwrap(), wanted, owned)
    }
    pub fn prepare(&self) -> Result<(), Message> {
        self.with(|backend, wanted, _| {
            let value = if self.owned_press.load(Ordering::Acquire)
                || self.restore_pending.load(Ordering::Acquire)
            {
                match *wanted {
                    Some(value) => value,
                    None => backend.caps_get()?,
                }
            } else {
                backend.caps_get()?
            };
            *wanted = Some(value);
            self.restore_pending.store(true, Ordering::Release);
            backend.caps_set(value)?;
            self.restore_pending.store(false, Ordering::Release);
            Ok(())
        })
    }
    pub fn ownership(&self, owned: bool) {
        let owned = owned || self.recording.load(Ordering::Acquire);
        self.owned_press.store(owned, Ordering::Release);
        self.latch.lock().unwrap_or_else(|e| e.into_inner()).owned = owned;
    }
    pub fn pending(&self) -> bool {
        self.restore_pending.load(Ordering::Acquire)
            || (self.owned_press.load(Ordering::Acquire) && self.held.load(Ordering::Acquire))
    }
    pub fn cleanup_with(
        &self,
        sample: impl FnOnce() -> Result<bool, Message>,
    ) -> Result<(), Message> {
        if !self.pending() {
            return Ok(());
        }
        if self.held.load(Ordering::Acquire) {
            self.held.store(sample()?, Ordering::Release);
        }
        if self.held.load(Ordering::Acquire) {
            return Err(msg!(
                "mac.caps.release",
                "Release Caps Lock, then choose Enable or Disable to finish keyboard cleanup."
            ));
        }
        self.released()
    }
    pub fn cleanup(&self) -> Result<(), Message> {
        self.cleanup_with(|| Ok(Monitor::open(|_, _| {})?.held()))
    }
    pub fn released(&self) -> Result<(), Message> {
        if self.owned_press.load(Ordering::Acquire)
            || self.recording.load(Ordering::Acquire)
            || self.restore_pending.load(Ordering::Acquire)
        {
            self.restore_pending.store(true, Ordering::Release);
            self.with(|backend, wanted, owned| {
                if let Some(value) = *wanted {
                    backend.caps_set(value)?;
                }
                *owned = false;
                Ok(())
            })?;
            self.restore_pending.store(false, Ordering::Release);
            if !self.held.load(Ordering::Acquire) {
                self.owned_press.store(false, Ordering::Release);
            }
        }
        Ok(())
    }
    pub fn correct(&self, consume: bool) -> Result<bool, Message> {
        self.with(|backend, wanted, owned| {
            if consume || *owned || self.recording.load(Ordering::Acquire) {
                let value = match *wanted {
                    Some(value) => value,
                    None => backend.caps_get()?,
                };
                *wanted = Some(value);
                self.restore_pending.store(true, Ordering::Release);
                backend.caps_set(value)?;
                self.restore_pending.store(false, Ordering::Release);
                *owned = false;
                Ok(true)
            } else {
                *wanted = Some(backend.caps_get()?);
                Ok(false)
            }
        })
    }
    pub fn post(
        &self,
        backend: &InputSim,
        key: u16,
        down: bool,
        flags: u64,
        tag: usize,
    ) -> Result<(), Message> {
        let latch = self.latch.lock().unwrap_or_else(|e| e.into_inner());
        let caps = match latch.wanted {
            Some(value) => value,
            None => backend.caps_get()?,
        };
        backend.post(key, down, flags | if caps { 1 << 16 } else { 0 }, tag)
    }
    pub fn flags(&self, flags: u64) -> u64 {
        let latch = self.latch.lock().unwrap_or_else(|e| e.into_inner());
        match latch.wanted {
            Some(value) => (flags & !(1 << 16)) | if value { 1 << 16 } else { 0 },
            None => flags,
        }
    }
    pub fn toggle(&self) -> Result<(), Message> {
        self.with(|backend, wanted, _| {
            let value = !match *wanted {
                Some(value) => value,
                None => backend.caps_get()?,
            };
            *wanted = Some(value);
            self.restore_pending.store(true, Ordering::Release);
            backend.caps_set(value)?;
            self.restore_pending.store(false, Ordering::Release);
            Ok(())
        })
    }
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDCheckAccess(request: u32) -> u32;
    fn IOHIDManagerCreate(allocator: Native, options: u32) -> Native;
    fn IOHIDManagerSetDeviceMatching(manager: Native, matching: Native);
    fn IOHIDManagerSetInputValueMatching(manager: Native, matching: Native);
    fn IOHIDManagerScheduleWithRunLoop(manager: Native, runloop: Native, mode: Native);
    fn IOHIDManagerUnscheduleFromRunLoop(manager: Native, runloop: Native, mode: Native);
    fn IOHIDManagerOpen(manager: Native, options: u32) -> i32;
    fn IOHIDManagerClose(manager: Native, options: u32) -> i32;
    fn IOHIDManagerCopyDevices(manager: Native) -> Native;
    fn IOHIDManagerRegisterInputValueCallback(
        manager: Native,
        callback: Option<unsafe extern "C" fn(Native, i32, Native, Native)>,
        context: Native,
    );
    fn IOHIDManagerRegisterDeviceRemovalCallback(
        manager: Native,
        callback: Option<unsafe extern "C" fn(Native, i32, Native, Native)>,
        context: Native,
    );
    fn IOHIDValueGetElement(value: Native) -> Native;
    fn IOHIDValueGetIntegerValue(value: Native) -> isize;
    fn IOHIDElementGetDevice(element: Native) -> Native;
    fn IOHIDElementGetUsagePage(element: Native) -> u32;
    fn IOHIDElementGetUsage(element: Native) -> u32;
    fn IOHIDDeviceCopyMatchingElements(device: Native, matching: Native, options: u32) -> Native;
    fn IOHIDDeviceGetValue(device: Native, element: Native, value: *mut Native) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(
        allocator: Native,
        string: *const std::ffi::c_char,
        encoding: u32,
    ) -> Native;
    fn CFNumberCreate(allocator: Native, kind: isize, value: *const i32) -> Native;
    fn CFDictionaryCreate(
        allocator: Native,
        keys: *const Native,
        values: *const Native,
        count: isize,
        key_callbacks: Native,
        value_callbacks: Native,
    ) -> Native;
    static kCFTypeDictionaryKeyCallBacks: [usize; 6];
    static kCFTypeDictionaryValueCallBacks: [usize; 5];
    fn CFSetGetCount(set: Native) -> isize;
    fn CFSetGetValues(set: Native, values: *mut Native);
    fn CFArrayGetCount(array: Native) -> isize;
    fn CFArrayGetValueAtIndex(array: Native, index: isize) -> Native;
}
fn matching(keys: [&std::ffi::CStr; 2], values: [i32; 2]) -> Native {
    unsafe {
        let keys = keys
            .map(|key| CFStringCreateWithCString(std::ptr::null_mut(), key.as_ptr(), 0x08000100));
        let values = values.map(|value| CFNumberCreate(std::ptr::null_mut(), 3, &value));
        let dict = CFDictionaryCreate(
            std::ptr::null_mut(),
            keys.as_ptr(),
            values.as_ptr(),
            2,
            (&raw const kCFTypeDictionaryKeyCallBacks).cast_mut().cast(),
            (&raw const kCFTypeDictionaryValueCallBacks)
                .cast_mut()
                .cast(),
        );
        for value in keys.into_iter().chain(values) {
            CFRelease(value);
        }
        dict
    }
}
type Action = Box<dyn FnMut(bool, bool)>;
struct Observations {
    held: BTreeMap<usize, bool>,
    action: Action,
    ready: bool,
    invalid: bool,
}
pub struct Monitor {
    manager: Native,
    observations: Box<RefCell<Observations>>,
}
unsafe extern "C" fn value(context: Native, result: i32, _sender: Native, value: Native) {
    // The run loop serializes callbacks; the owner unregisters before freeing context.
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let state = &*context.cast::<RefCell<Observations>>();
        let mut state = state.borrow_mut();
        if result != 0 {
            state.invalid = true;
            if !state.ready {
                return;
            }
            let down = state.held.values().any(|held| *held);
            (state.action)(down, true);
            return;
        }
        let element = IOHIDValueGetElement(value);
        if IOHIDElementGetUsagePage(element) != 7 || IOHIDElementGetUsage(element) != 0x39 {
            return;
        }
        let device = IOHIDElementGetDevice(element) as usize;
        let down = IOHIDValueGetIntegerValue(value) != 0;
        let old = state.held.values().any(|held| *held);
        let previous = state.held.insert(device, down);
        let new = state.held.values().any(|held| *held);
        if !state.ready {
            return;
        }
        if previous.is_none() || (down && previous == Some(false) && old) {
            (state.action)(new, true);
            return;
        }
        if old != new {
            (state.action)(new, false);
        }
    }));
    if outcome.is_err() {
        // The feature must close admission after a callback failure, without unwinding into IOKit.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
            if let Ok(mut state) = (&*context.cast::<RefCell<Observations>>()).try_borrow_mut() {
                state.invalid = true;
                if !state.ready {
                    return;
                }
                (state.action)(false, true);
            }
        }));
    }
}
unsafe extern "C" fn removed(context: Native, _result: i32, _sender: Native, device: Native) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let mut state = (&*context.cast::<RefCell<Observations>>()).borrow_mut();
        if !state.ready {
            state.invalid = true;
            return;
        }
        if state.held.remove(&(device as usize)).is_some() {
            let down = state.held.values().any(|held| *held);
            (state.action)(down, true);
        }
    }));
}
impl Monitor {
    pub fn open(action: impl FnMut(bool, bool) + 'static) -> Result<Self, Message> {
        Self::open_while(action, || false)
    }
    pub fn open_while(
        action: impl FnMut(bool, bool) + 'static,
        cancelled: impl Fn() -> bool,
    ) -> Result<Self, Message> {
        let readiness = Readiness::default();
        if cancelled() {
            return Err(cancelled_message());
        }
        if !physical_access() {
            return Err(unavailable("input_access", None, &readiness));
        }
        unsafe {
            let manager = IOHIDManagerCreate(std::ptr::null_mut(), 0);
            if manager.is_null() {
                return Err(unavailable("manager_create", None, &readiness));
            }
            let observations = Box::new(RefCell::new(Observations {
                held: BTreeMap::new(),
                action: Box::new(action),
                ready: false,
                invalid: false,
            }));
            let context = (&*observations as *const RefCell<Observations>)
                .cast_mut()
                .cast();
            let device_match = matching([c"DeviceUsagePage", c"DeviceUsage"], [1, 6]);
            IOHIDManagerSetDeviceMatching(manager, device_match);
            CFRelease(device_match);
            let element_match = matching([c"UsagePage", c"Usage"], [7, 0x39]);
            IOHIDManagerSetInputValueMatching(manager, element_match);
            IOHIDManagerRegisterInputValueCallback(manager, Some(value), context);
            IOHIDManagerRegisterDeviceRemovalCallback(manager, Some(removed), context);
            IOHIDManagerScheduleWithRunLoop(manager, CFRunLoopGetCurrent(), kCFRunLoopDefaultMode);
            let this = Self {
                manager,
                observations,
            };
            let opened = IOHIDManagerOpen(manager, 0);
            if opened != 0 {
                CFRelease(element_match);
                return Err(unavailable("manager_open", Some(opened), &readiness));
            }
            let started = std::time::Instant::now();
            let result = settle(
                || sample_caps(manager, element_match, &this.observations),
                physical_access,
                &cancelled,
                || started.elapsed(),
                |duration| {
                    super::CFRunLoopRunInMode(kCFRunLoopDefaultMode, duration.as_secs_f64(), true);
                },
            );
            CFRelease(element_match);
            let readiness = match result {
                Ok(value) => value,
                Err(("cancelled", _)) => return Err(cancelled_message()),
                Err((stage, value)) => return Err(unavailable(stage, None, &value)),
            };
            if cancelled() {
                return Err(cancelled_message());
            }
            this.observations.borrow_mut().ready = true;
            if readiness.attempts > 1 {
                use std::io::Write;
                let _ = writeln!(
                    std::io::stderr().lock(),
                    "TypingVE Caps readiness settled pid={} attempts={} elapsed_ms={}",
                    std::process::id(),
                    readiness.attempts,
                    started.elapsed().as_millis()
                );
            }
            Ok(this)
        }
    }
    pub fn held(&self) -> bool {
        self.observations.borrow().held.values().any(|held| *held)
    }
}
fn sample_caps(
    manager: Native,
    element_match: Native,
    observations: &RefCell<Observations>,
) -> Readiness {
    let mut readiness = Readiness::default();
    let mut held = BTreeMap::new();
    unsafe {
        let devices = IOHIDManagerCopyDevices(manager);
        if devices.is_null() {
            return readiness;
        }
        let count = CFSetGetCount(devices);
        readiness.devices = Some(count);
        let mut list = vec![std::ptr::null_mut(); count as usize];
        CFSetGetValues(devices, list.as_mut_ptr());

        for device in list {
            let elements = IOHIDDeviceCopyMatchingElements(device, element_match, 0);
            if elements.is_null() {
                continue;
            }
            let count = CFArrayGetCount(elements);
            readiness.caps_elements += count;
            for i in 0..count {
                let element = CFArrayGetValueAtIndex(elements, i);
                let mut value = std::ptr::null_mut();
                let read = IOHIDDeviceGetValue(device, element, &mut value);
                if read != 0 {
                    if read as u32 == 0xe00002e2 {
                        readiness.denied_reads += 1;
                    }
                    readiness.failed_reads += 1;
                    readiness.last_read_error = Some(read);
                } else if value.is_null() {
                    readiness.null_values += 1;
                } else {
                    readiness.supported = true;
                    held.insert(device as usize, IOHIDValueGetIntegerValue(value) != 0);
                }
            }
            CFRelease(elements);
        }
        CFRelease(devices);
    }
    let mut state = observations.borrow_mut();
    readiness.invalid = state.invalid;
    if readiness.supported {
        state.held = held;
    }
    readiness
}

fn cancelled_message() -> Message {
    msg!("mac.caps.cancelled", "Caps Lock initialization cancelled.")
}

/// One native manager and one bounded initialization attempt; no retry after failure.
fn settle(
    mut sample: impl FnMut() -> Readiness,
    access: impl Fn() -> bool,
    cancelled: impl Fn() -> bool,
    elapsed: impl Fn() -> std::time::Duration,
    mut pump: impl FnMut(std::time::Duration),
) -> Result<Readiness, (&'static str, Readiness)> {
    use std::time::Duration;
    let mut last = Readiness::default();
    let mut attempts = 0;
    loop {
        if cancelled() {
            return Err(("cancelled", last));
        }
        if !access() {
            return Err(("input_access", last));
        }
        if attempts > 0 && elapsed() >= Duration::from_secs(1) {
            return Err(("readiness_timeout", last));
        }
        last = sample();
        attempts += 1;
        last.attempts = attempts;
        if cancelled() {
            return Err(("cancelled", last));
        }
        if !access() {
            return Err(("input_access", last));
        }
        if elapsed() >= Duration::from_secs(1) {
            return Err(("readiness_timeout", last));
        }
        if last.invalid {
            return Err(("initialization_changed", last));
        }
        if last.supported {
            return Ok(last);
        }
        if last.denied_reads == 0 || last.denied_reads != last.failed_reads || last.null_values != 0
        {
            return Err(("no_readable_caps", last));
        }
        let Some(remaining) = Duration::from_secs(1).checked_sub(elapsed()) else {
            return Err(("readiness_timeout", last));
        };
        if remaining.is_zero() {
            return Err(("readiness_timeout", last));
        }
        pump(remaining.min(Duration::from_millis(20)));
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        unsafe {
            // Remove callback contexts before releasing their native owner.
            IOHIDManagerRegisterInputValueCallback(self.manager, None, std::ptr::null_mut());
            IOHIDManagerRegisterDeviceRemovalCallback(self.manager, None, std::ptr::null_mut());
            IOHIDManagerUnscheduleFromRunLoop(
                self.manager,
                CFRunLoopGetCurrent(),
                kCFRunLoopDefaultMode,
            );
            IOHIDManagerClose(self.manager, 0);
            CFRelease(self.manager);
        }
    }
}
#[derive(Default, Clone, Debug)]
struct Readiness {
    devices: Option<isize>,
    caps_elements: isize,
    failed_reads: usize,
    null_values: usize,
    last_read_error: Option<i32>,
    denied_reads: usize,
    supported: bool,
    invalid: bool,
    attempts: usize,
}

fn unavailable(stage: &str, native_status: Option<i32>, readiness: &Readiness) -> Message {
    use std::io::Write;
    // One bounded record per failed readiness attempt, outside input callbacks.
    // No device identities, held values or typed input enter this diagnostic.
    // A closed stderr must never panic or prevent native handle cleanup.
    let access = unsafe { IOHIDCheckAccess(1) };
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or_default();
    let _ = writeln!(
        std::io::stderr().lock(),
        "TypingVE Caps observation failure time_ms={time} pid={} stage={stage} \
         native_status={native_status:x?} devices={:?} caps_elements={} \
         failed_reads={} null_values={} last_read_error={:x?} input_access={access}",
        std::process::id(),
        readiness.devices,
        readiness.caps_elements,
        readiness.failed_reads,
        readiness.null_values,
        readiness.last_read_error,
    );
    msg!(
        "mac.caps.physical",
        "Cannot observe physical Caps Lock. Allow Input Monitoring, then Enable again, or use a profile with Left Option only."
    )
}

/// Caps recording shares suppression with runtime capture, while feeding only the local recorder.
pub struct Recording {
    _monitor: Monitor,
    events: std::rc::Rc<RefCell<Vec<(bool, bool)>>>,
    control: std::sync::Arc<Control>,
}
impl Control {
    pub fn recording_while(
        self: &std::sync::Arc<Self>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Recording, Message> {
        self.prepare()?;
        self.recording.store(true, Ordering::Release);
        let events = std::rc::Rc::new(RefCell::new(Vec::new()));
        let queue = events.clone();
        let control = self.clone();
        let monitor = match Monitor::open_while(
            move |down, cancelled| {
                control.held.store(down, Ordering::Release);
                if down {
                    control.ownership(true);
                }
                let cancelled = cancelled || (!down && control.released().is_err());
                queue.borrow_mut().push((down, cancelled));
            },
            cancelled,
        ) {
            Ok(monitor) => monitor,
            Err(error) => {
                self.recording.store(false, Ordering::Release);
                return Err(error);
            }
        };
        if monitor.held() {
            self.recording.store(false, Ordering::Release);
            return Err(msg!(
                "mac.ui.release_held_keys_before_recording",
                "Release held keys before recording."
            ));
        }
        Ok(Recording {
            _monitor: monitor,
            events,
            control: self.clone(),
        })
    }
}
impl Recording {
    pub fn held(&self) -> bool {
        self._monitor.held()
    }
    pub fn take(&self) -> Vec<(bool, bool)> {
        std::mem::take(&mut *self.events.borrow_mut())
    }
}
impl Drop for Recording {
    fn drop(&mut self) {
        if self.control.owned_press.load(Ordering::Acquire)
            || self.control.restore_pending.load(Ordering::Acquire)
        {
            let _ = self.control.released();
        }
        self.control.recording.store(false, Ordering::Release);
    }
}

pub fn physical_access() -> bool {
    unsafe { IOHIDCheckAccess(1) == 0 }
}

#[cfg(test)]
#[path = "caps_readiness_tests.rs"]
mod readiness_tests;
