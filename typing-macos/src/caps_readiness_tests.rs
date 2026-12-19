//! Deterministic native-readiness timing; no HID permission or key output is used.
use super::*;
use std::{cell::Cell, time::Duration};
fn denied() -> Readiness {
    Readiness {
        devices: Some(1),
        caps_elements: 1,
        failed_reads: 1,
        denied_reads: 1,
        last_read_error: Some(0xe00002e2u32 as i32),
        ..Readiness::default()
    }
}
#[test]
fn settles_transient_denial_without_recreating_the_native_owner() {
    let elapsed = Cell::new(Duration::ZERO);
    let samples = Cell::new(0);
    let result = settle(
        || {
            samples.set(samples.get() + 1);
            if samples.get() < 3 {
                denied()
            } else {
                Readiness {
                    supported: true,
                    ..Readiness::default()
                }
            }
        },
        || true,
        || false,
        || elapsed.get(),
        |d| elapsed.set(elapsed.get() + d),
    )
    .unwrap();
    assert_eq!(result.attempts, 3);
    assert_eq!(elapsed.get(), Duration::from_millis(40));
}
#[test]
fn timeout_is_one_second_and_does_not_begin_another_attempt() {
    let elapsed = Cell::new(Duration::ZERO);
    let calls = Cell::new(0);
    let (stage, last) = settle(
        || {
            calls.set(calls.get() + 1);
            denied()
        },
        || true,
        || false,
        || elapsed.get(),
        |d| elapsed.set(elapsed.get() + d),
    )
    .unwrap_err();
    assert_eq!(stage, "readiness_timeout");
    assert_eq!(elapsed.get(), Duration::from_secs(1));
    assert_eq!(last.attempts, calls.get());
    assert_eq!(calls.get(), 50);
}
#[test]
fn permission_denial_and_native_hard_errors_do_not_wait() {
    let denied = settle(
        || panic!("must not sample without access"),
        || false,
        || false,
        || Duration::ZERO,
        |_| panic!("must not wait"),
    )
    .unwrap_err();
    assert_eq!(denied.0, "input_access");
    for sample in [
        Readiness::default(),
        Readiness {
            failed_reads: 1,
            last_read_error: Some(-1),
            ..Readiness::default()
        },
        Readiness {
            null_values: 1,
            ..Readiness::default()
        },
        Readiness {
            invalid: true,
            ..Readiness::default()
        },
    ] {
        let result = settle(
            || sample.clone(),
            || true,
            || false,
            || Duration::ZERO,
            |_| panic!("hard failure must not wait"),
        );
        assert!(result.is_err());
    }
}
#[test]
fn superseding_request_or_permission_loss_cancels_pending_readiness() {
    for permission_lost in [false, true] {
        let stop = Cell::new(false);
        let reads = Cell::new(0);
        let result = settle(
            || {
                reads.set(reads.get() + 1);
                denied()
            },
            || !permission_lost || !stop.get(),
            || !permission_lost && stop.get(),
            || Duration::ZERO,
            |_| stop.set(true),
        )
        .unwrap_err();
        assert_eq!(
            result.0,
            if permission_lost {
                "input_access"
            } else {
                "cancelled"
            }
        );
        assert_eq!(reads.get(), 1);
    }
    let cancelled = Cell::new(false);
    assert_eq!(
        settle(
            || {
                cancelled.set(true);
                Readiness {
                    supported: true,
                    ..Readiness::default()
                }
            },
            || true,
            || cancelled.get(),
            || Duration::ZERO,
            |_| unreachable!()
        )
        .unwrap_err()
        .0,
        "cancelled",
        "late successful reads cannot publish readiness"
    );
}

#[test]
fn pending_callbacks_never_invoke_runtime_actions() {
    let calls = std::rc::Rc::new(Cell::new(0));
    let seen = calls.clone();
    let state = Box::new(RefCell::new(Observations {
        held: BTreeMap::new(),
        action: Box::new(move |_, _| seen.set(seen.get() + 1)),
        ready: false,
        invalid: false,
    }));
    let context = (&*state as *const RefCell<Observations>).cast_mut().cast();
    unsafe {
        value(context, -1, std::ptr::null_mut(), std::ptr::null_mut());
        removed(context, 0, std::ptr::null_mut(), std::ptr::null_mut());
    }
    assert!(state.borrow().invalid);
    assert_eq!(calls.get(), 0);
    state.borrow_mut().ready = true;
    unsafe {
        value(context, -1, std::ptr::null_mut(), std::ptr::null_mut());
    }
    assert_eq!(
        calls.get(),
        1,
        "after readiness, errors use the existing runtime callback"
    );
}

#[test]
fn failed_caps_writes_keep_the_intended_value_and_retry_without_another_toggle_or_read() {
    use crate::failure_log::CapsDiagnostic;
    #[derive(Default)]
    struct NativeLatch {
        value: bool,
        reads: usize,
        writes: Vec<bool>,
        fail_next: bool,
    }
    thread_local! { static NATIVE: RefCell<NativeLatch> = RefCell::new(NativeLatch::default()); }
    unsafe extern "C" fn get(out: *mut u32, detail: *mut CapsDiagnostic) -> u32 {
        NATIVE.with(|latch| {
            let mut latch = latch.borrow_mut();
            latch.reads += 1;
            unsafe {
                *out = latch.value as u32;
                *detail = CapsDiagnostic::default();
            }
        });
        7
    }
    unsafe extern "C" fn set(value: u32, detail: *mut CapsDiagnostic) -> u32 {
        NATIVE.with(|latch| {
            let mut latch = latch.borrow_mut();
            latch.writes.push(value != 0);
            if std::mem::take(&mut latch.fail_next) {
                // Simulate a partial write/readback mismatch, preserving uncertainty.
                latch.value = value == 0;
                unsafe {
                    *detail = CapsDiagnostic {
                        stage: 6,
                        ..Default::default()
                    };
                }
                3
            } else {
                latch.value = value != 0;
                unsafe {
                    *detail = CapsDiagnostic::default();
                }
                7
            }
        })
    }
    let control = Control::new("/unused-fixture".into());
    control.latch.lock().unwrap().backend = Some(InputSim::caps_fixture(get, set));
    NATIVE.with(|latch| latch.borrow_mut().fail_next = true);
    assert!(control.prepare().is_err());
    assert!(control.pending());
    assert_eq!(control.latch.lock().unwrap().wanted, Some(false));
    control.released().unwrap();
    assert!(!control.pending());
    NATIVE.with(|latch| latch.borrow_mut().fail_next = true);
    assert!(control.toggle().is_err());
    assert_eq!(control.latch.lock().unwrap().wanted, Some(true));
    control.released().unwrap();
    NATIVE.with(|latch| {
        let latch = latch.borrow();
        assert_eq!(
            latch.reads, 1,
            "retained intent must not be replaced by a fresh read"
        );
        assert_eq!(latch.writes, [false, false, true, true]);
        assert!(latch.value);
    });
}
