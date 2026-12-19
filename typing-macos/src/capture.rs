//! Synchronous native visibility and normalization; no posting or UI callbacks.
use crate::{
    input::{Shared, State},
    native::{self, Native},
};
use std::{collections::BTreeSet, sync::Arc, time::Duration};
use typing_core::msg;
use typing_core::{Direction, Key, KeyEvent};

pub fn key(code: u16) -> Key {
    let value = match code {
        0 => 65,
        1 => 83,
        2 => 68,
        3 => 70,
        4 => 72,
        5 => 71,
        6 => 90,
        7 => 88,
        8 => 67,
        9 => 86,
        11 => 66,
        12 => 81,
        13 => 87,
        14 => 69,
        15 => 82,
        16 => 89,
        17 => 84,
        18 => 49,
        19 => 50,
        20 => 51,
        21 => 52,
        22 => 54,
        23 => 53,
        24 => 187,
        25 => 57,
        26 => 55,
        27 => 189,
        28 => 56,
        29 => 48,
        30 => 221,
        31 => 79,
        32 => 85,
        33 => 219,
        34 => 73,
        35 => 80,
        36 => 13,
        37 => 76,
        38 => 74,
        39 => 222,
        40 => 75,
        41 => 186,
        42 => 220,
        43 => 188,
        44 => 191,
        45 => 78,
        46 => 77,
        47 => 190,
        48 => 9,
        49 => 32,
        50 => 192,
        51 => 8,
        53 => 27,
        54 => 257,
        55 => 256,
        56 => 160,
        57 => 20,
        58 => 164,
        59 => 162,
        60 => 161,
        61 => 165,
        62 => 163,
        115 => 36,
        116 => 33,
        117 => 46,
        119 => 35,
        121 => 34,
        123 => 37,
        124 => 39,
        125 => 40,
        126 => 38,
        _ => 0,
    };
    Key::from_code(value).unwrap_or(Key::NONE)
}
pub(crate) fn side_mask(code: u16) -> u64 {
    match code {
        54 => 0x10,
        55 => 8,
        56 => 2,
        58 => 0x20,
        59 => 1,
        60 => 4,
        61 => 0x40,
        62 => 0x2000,
        63 => 1 << 23,
        _ => 0,
    }
}

pub fn event(
    state: &mut State,
    code: u16,
    down: bool,
    flags: u64,
    own: bool,
    self_active: bool,
    now: Duration,
) -> bool {
    if own {
        return false;
    }
    let input = KeyEvent {
        key: key(code),
        direction: if down { Direction::Down } else { Direction::Up },
    };
    if down {
        state.physical.insert(code);
    } else {
        state.physical.remove(&code);
    }
    let release = !down && state.suppressed.remove(&code);
    if !down {
        state.visible.remove(&code);
    }
    if !state.session.admission {
        state.session.core.observe_unbound(input);
        return visibility(state, code, down, release);
    }
    let unknown_shift =
        flags & (1 << 17) != 0 && !state.physical.contains(&56) && !state.physical.contains(&60);
    let blocked = unknown_shift
        || flags & (native::MODIFIERS & !(1 << 17)) != 0
            && !(code == 58 && state.physical.iter().all(|k| *k == 58));
    let deletion_hotkey = matches!(code, 51 | 117)
        && state.physical.contains(&58)
        && flags & (native::MODIFIERS & !(1 << 19) & !(1 << 17)) == 0;
    if (blocked && !deletion_hotkey)
        || self_active
        || (code == 58 && down && state.physical.len() != 1)
    {
        state.session.core.observe_unbound(input);
        let caps_mode = code == 57
            && down
            && state
                .session
                .core
                .config()
                .mode_keys()
                .contains(&Key::CAPS_LOCK)
            && !self_active;
        return visibility(state, code, down, release || caps_mode);
    }
    let (consume, _) = state.session.input(input, now);
    visibility(state, code, down, consume || release)
}

fn visibility(state: &mut State, code: u16, down: bool, consume: bool) -> bool {
    if !down {
        return consume;
    }
    if consume && !state.visible.contains(&code) {
        state.suppressed.insert(code);
    }
    let suppress = consume || state.suppressed.contains(&code);
    if !suppress {
        state.visible.insert(code);
    }
    suppress
}

unsafe extern "C" fn callback(
    _proxy: Native,
    kind: u32,
    event_ref: Native,
    context: Native,
) -> Native {
    // SAFETY: Context points to the Arc retained by run() until the tap/source are removed.
    let shared = unsafe { &*(context as *const Arc<Shared>) };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if kind == u32::MAX || kind == u32::MAX - 1 {
            shared.fail(msg!(
                "mac.ui.keyboard_capture_was_disabled_choose_enable_to_retry",
                "Keyboard capture was disabled. Choose Enable to retry."
            ));
            return false;
        }
        if event_ref.is_null() {
            return false;
        }
        if !matches!(kind, native::DOWN | native::UP | native::FLAGS) {
            return false;
        }
        // SAFETY: Quartz supplies a live borrowed event during this callback.
        let (code, flags, tag) = unsafe {
            (
                native::CGEventGetIntegerValueField(event_ref, 9) as u16,
                native::CGEventGetFlags(event_ref),
                native::CGEventGetIntegerValueField(event_ref, 42) as usize,
            )
        };
        if tag == shared.tag {
            if shared.diagnostic_interest() {
                shared.lock().diagnostics.record(crate::diagnostics::Event {
                    kind,
                    code,
                    flags,
                    own: true,
                });
            }
            return false;
        }
        if code == 57 {
            if shared.diagnostic_interest() {
                shared.lock().diagnostics.record(crate::diagnostics::Event {
                    kind,
                    code,
                    flags,
                    own: false,
                });
            }
            let consume = {
                let state = shared.lock();
                state.session.admission
                    && !shared.self_active()
                    && state
                        .session
                        .core
                        .config()
                        .mode_keys()
                        .contains(&Key::CAPS_LOCK)
            };
            match shared.caps.correct(consume) {
                Ok(consume) => return consume,
                Err(error) => {
                    shared.fail(error);
                    return true;
                }
            }
        }
        let down = if kind == native::FLAGS {
            flags & side_mask(code) != 0
        } else {
            kind == native::DOWN
        };
        let caps_active = {
            let state = shared.lock();
            state.session.admission
                && !shared.self_active()
                && state
                    .session
                    .core
                    .config()
                    .mode_keys()
                    .contains(&Key::CAPS_LOCK)
        };
        let interpreted_flags = if caps_active {
            shared.caps.flags(flags)
        } else {
            flags
        };
        if interpreted_flags != flags {
            unsafe {
                native::CGEventSetFlags(event_ref, interpreted_flags);
            }
        }
        let mut state = shared.lock();
        if shared.diagnostic_interest() {
            state.diagnostics.record(crate::diagnostics::Event {
                kind,
                code,
                flags,
                own: false,
            });
        }
        let consume = event(
            &mut state,
            code,
            down,
            interpreted_flags,
            false,
            shared.self_active(),
            shared.started.elapsed(),
        );
        shared.wake.notify_one();
        consume
    }));
    match result {
        Ok(true) => std::ptr::null_mut(),
        Ok(false) => event_ref,
        Err(_) => {
            shared.fail(msg!(
                "mac.ui.keyboard_capture_failed_choose_enable_to_retry",
                "Keyboard capture failed. Choose Enable to retry."
            ));
            event_ref
        }
    }
}

pub fn run(shared: Arc<Shared>) {
    let control = native::RunLoopSource::new(false, || {});
    shared.capture_signal(Some(control.wake()));
    let context = Box::new(shared.clone());
    let mut tap: Native = std::ptr::null_mut();
    let mut source: Native = std::ptr::null_mut();
    let mut attempt = 0;
    let mut caps: Option<native::caps::Monitor> = None;
    let mut last_readiness = std::time::Instant::now();
    while shared.running() {
        // Caps initialization may service control callbacks in a nested run loop.
        // If that happens after this observation, reconcile again before sleeping.
        let revision = control.delivery_revision();
        let (wanted, next_attempt, failed, paused, needs_caps) = {
            let state = shared.lock();
            (
                state.capture_requested,
                state.capture_attempt,
                state.capture_failed,
                state.session.paused
                    && !state.session.transitioning
                    && state.session.desired.is_none(),
                state
                    .pending_profile
                    .as_ref()
                    .map(|p| &p.profile.config)
                    .unwrap_or(state.session.core.config())
                    .mode_keys()
                    .contains(&Key::CAPS_LOCK),
            )
        };
        if !tap.is_null() && ((wanted && next_attempt != attempt) || failed || paused) {
            unsafe {
                native::CGEventTapEnable(tap, false);
                native::CFRunLoopRemoveSource(
                    native::CFRunLoopGetCurrent(),
                    source,
                    native::kCFRunLoopDefaultMode,
                );
                native::CFRelease(source);
                native::CFMachPortInvalidate(tap);
                native::CFRelease(tap);
            }
            tap = std::ptr::null_mut();
            source = std::ptr::null_mut();
            if !shared.caps.held.load(std::sync::atomic::Ordering::Acquire) {
                caps.take();
            }
        }
        if wanted && !paused && next_attempt != attempt {
            attempt = next_attempt;
            let result=native::readiness().and_then(|()| {
                if needs_caps {
                    shared.caps.prepare()?;
                    if caps.is_none() {
                    let observer=shared.clone();
                    let monitor=native::caps::Monitor::open_while(move |down,cancelled| {
                        observer.caps.held.store(down,std::sync::atomic::Ordering::Release);
                        let mut state=observer.lock();
                        if cancelled {
                            state.session.core.observe_unbound(KeyEvent{ key:Key::CAPS_LOCK,direction:Direction::Up });
                            state.physical.remove(&57); state.suppressed.remove(&57);
                            drop(state); if !down { let _=observer.caps.released(); } observer.fail(msg!("mac.caps.changed", "Physical Caps Lock keyboard changed. Release keys, then Enable again.")); return;
                        }
                        let consume=event(&mut state,57,down,native::physical_flags(),false,observer.self_active(),observer.started.elapsed());
                        drop(state);
                        if down { observer.caps.ownership(consume); } else if let Err(error)=observer.caps.released(){ observer.fail(error); }
                        observer.wake.notify_all();
                    }, || {let state=shared.lock();!shared.running() || state.capture_attempt!=attempt || !state.capture_requested || state.capture_failed || state.session.paused})?;
                    shared.caps.held.store(monitor.held(),std::sync::atomic::Ordering::Release);
                    caps=Some(monitor);
                    }
                }

                // SAFETY: Dedicated run-loop thread owns tap/source and context for their entire lifetime.
                unsafe {
                    tap=native::CGEventTapCreate(1,0,0,(1<<10)|(1<<11)|(1<<12),callback,
                        (&*context as *const Arc<Shared>).cast_mut().cast());
                    if tap.is_null(){return Err(msg!("mac.ui.cannot_create_an_active_keyboard_tap_check_accessibility_and_input","Cannot create an active keyboard tap. Check Accessibility and Input Monitoring, then Enable again."));}
                    source=native::CFMachPortCreateRunLoopSource(std::ptr::null_mut(),tap,0);
                    if source.is_null(){native::CFRelease(tap);tap=std::ptr::null_mut();return Err(msg!("mac.ui.cannot_create_the_keyboard_run_loop_source","Cannot create the keyboard run-loop source."));}
                    native::CFRunLoopAddSource(native::CFRunLoopGetCurrent(),source,native::kCFRunLoopDefaultMode);
                    native::CGEventTapEnable(tap,true);
                }
                Ok(())
            });
            let mut state = shared.lock();
            if state.capture_attempt == attempt && state.capture_requested {
                match result {
                    Ok(()) => state.capture_ready = true,
                    Err(error) => {
                        state.fail(error, true);
                    }
                }
            }
            shared.wake.notify_all();
        }
        // Native/control events cannot defer readiness indefinitely.
        let admitted = (!tap.is_null() || caps.is_some()) && shared.lock().session.admission;
        let timeout = if admitted {
            if last_readiness.elapsed() >= Duration::from_millis(250) {
                last_readiness = std::time::Instant::now();
                if let Err(error) = native::readiness() {
                    shared.fail(error);
                    continue;
                }
            }
            Duration::from_millis(250)
                .saturating_sub(last_readiness.elapsed())
                .as_secs_f64()
        } else {
            f64::MAX
        };
        if shared.exit() {
            break;
        }
        control.run_default_mode_since(revision, timeout);
        if (tap.is_null() || !needs_caps)
            && !shared.caps.held.load(std::sync::atomic::Ordering::Acquire)
        {
            caps.take();
        }
    }
    shared.capture_signal(None);
    if !tap.is_null() {
        unsafe {
            native::CGEventTapEnable(tap, false);
            native::CFRunLoopRemoveSource(
                native::CFRunLoopGetCurrent(),
                source,
                native::kCFRunLoopDefaultMode,
            );
            native::CFRelease(source);
            native::CFMachPortInvalidate(tap);
            native::CFRelease(tap);
        }
    }
}

pub fn sample(state: &mut State) {
    let caps = state.physical.contains(&57);
    state.physical = native::baseline().into_iter().collect::<BTreeSet<_>>();
    if caps {
        state.physical.insert(57);
    }
    state.suppressed.retain(|key| state.physical.contains(key));
    state.visible = state
        .physical
        .difference(&state.suppressed)
        .copied()
        .collect();
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;
