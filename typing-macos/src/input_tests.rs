use super::*;

fn enabled_state() -> State {
    let mut state = State::new();
    state.request(Lifecycle::Enable);
    state.session.take_transition();
    state.session.core.restart([]).unwrap();
    state.session.admission = true;
    state.session.finish_transition(false);
    state
}

#[test]
fn overlapping_reasons_cannot_resume_until_all_clear() {
    let mut s = enabled_state();
    s.observe(PauseReason::Sleep, true, false);
    assert!(!s.session.admission);
    let generation = s.generation;
    s.observe(PauseReason::Sleep, true, false);
    assert_eq!(s.generation, generation);
    s.observe(PauseReason::SecureInput, true, false);
    s.observe(PauseReason::Sleep, false, true);
    assert!(s.session.paused);
    assert_ne!(s.session.desired, Some(Lifecycle::Enable));
    s.observe(PauseReason::SecureInput, false, false);
    assert_eq!(s.session.desired, Some(Lifecycle::Enable));
    assert!(!s.capture_ready);
}

#[test]
fn disabled_target_and_terminal_quit_override_recovery() {
    let mut s = enabled_state();
    s.observe(PauseReason::Sleep, true, false);
    s.request(Lifecycle::Disable);
    s.observe(PauseReason::Sleep, false, false);
    assert_eq!(s.session.desired, Some(Lifecycle::Disable));
    s.request(Lifecycle::Quit);
    let generation = s.generation;
    s.observe(PauseReason::Sleep, false, true);
    assert_eq!(s.generation, generation);
    assert_eq!(s.session.desired, Some(Lifecycle::Quit));
}

#[test]
fn failure_survives_automatic_recovery_until_explicit_retry() {
    let mut s = enabled_state();
    s.fail("release failed".into(), false);
    let generation = s.generation;
    s.observe(PauseReason::Session, true, false);
    s.observe(PauseReason::Session, false, false);
    assert_eq!(s.generation, generation);
    assert!(s.session.failed);
    assert!(!s.session.admission);
    s.request(Lifecycle::Enable);
    assert_eq!(s.session.desired, Some(Lifecycle::Enable));
    assert!(!s.session.failed);
}

#[test]
fn missed_suspend_invalidates_enable_and_duplicate_wake_coalesces() {
    let mut s = enabled_state();
    s.request(Lifecycle::Enable);
    let attempt = s.capture_attempt;
    s.observe(PauseReason::Sleep, false, true);
    assert!(s.capture_attempt > attempt);
    let generation = s.generation;
    s.observe(PauseReason::Sleep, false, true);
    assert_eq!(s.generation, generation);
    s.observe(PauseReason::Session, true, false);
    assert_eq!(s.session.desired, Some(Lifecycle::Pause));
    assert!(!s.capture_requested);
}

#[test]
fn enable_during_pause_records_intent_without_admission() {
    let mut s = State::new();
    s.observe(PauseReason::SecureInput, true, false);
    s.request(Lifecycle::Enable);
    assert_eq!(s.session.target, Lifecycle::Enable);
    assert_eq!(s.session.desired, Some(Lifecycle::Pause));
    assert!(!s.session.admission);
    assert!(!s.capture_requested);
}

#[test]
fn disabled_startup_needs_no_library_or_capture_and_quit_finishes() {
    let runtime = Runtime::new(PathBuf::from("/nonexistent/inputsim-library"));
    assert_eq!(runtime.status(), "Keyboard: Disabled");
    assert!(!runtime.shared.lock().capture_requested);
    runtime.request(Lifecycle::Disable);
    let limit = Instant::now() + Duration::from_secs(2);
    loop {
        let state = runtime.shared.lock();
        if state.session.desired.is_none() && !state.session.transitioning {
            assert!(state.error.is_none());
            break;
        }
        drop(state);
        assert!(Instant::now() < limit, "Disable did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
    runtime.request(Lifecycle::Quit);
    loop {
        if let Some(result) = runtime.quit_result() {
            assert!(result.is_none());
            break;
        }
        assert!(Instant::now() < limit, "Quit did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
    runtime.acknowledge_exit();
}

#[test]
fn cleanup_failure_is_latched_even_after_a_superseding_pause() {
    let mut s = enabled_state();
    s.request(Lifecycle::Enable);
    let generation = s.generation;
    let next = s.session.take_transition().unwrap();
    s.observe(PauseReason::Sleep, true, false);
    assert!(!s.cleaned(generation, next, Err("release denied".into()), true));
    s.observe(PauseReason::Sleep, false, true);
    assert!(s.release_pending);
    assert!(s.session.failed);
    assert!(s.session.desired.is_none());
    assert!(!s.session.admission);
    s.request(Lifecycle::Disable);
    assert_eq!(s.session.desired, Some(Lifecycle::Disable));
}

#[test]
fn a_stale_success_cannot_open_admission_or_replace_terminal_quit() {
    let mut s = enabled_state();
    s.request(Lifecycle::Enable);
    let generation = s.generation;
    let next = s.session.take_transition().unwrap();
    s.request(Lifecycle::Quit);
    assert!(!s.cleaned(generation, next, Ok(()), false));
    assert_eq!(s.session.desired, Some(Lifecycle::Quit));
    assert!(!s.session.admission);
}

#[test]
fn capture_failure_is_not_retried_by_wake() {
    let mut s = enabled_state();
    s.request(Lifecycle::Enable);
    s.session.take_transition();
    s.fail("capture denied".into(), true);
    s.observe(PauseReason::Sleep, true, false);
    s.observe(PauseReason::Sleep, false, true);
    s.session.finish_transition(s.session.failed);
    assert!(s.session.failed && s.capture_failed);
    assert!(s.session.desired.is_none());
    s.request(Lifecycle::Enable);
    assert!(!s.capture_ready && !s.capture_failed);
}

#[test]
fn late_capture_failure_cannot_invalidate_terminal_quit_cleanup() {
    let mut s = enabled_state();
    s.request(Lifecycle::Quit);
    assert_eq!(s.session.take_transition(), Some(Lifecycle::Quit));
    let generation = s.generation;
    s.fail("late tap failure".into(), true);
    assert_eq!(s.generation, generation);
    assert!(s.cleaned(generation, Lifecycle::Quit, Ok(()), false));
}
#[test]
fn output_failure_discards_pending_automatic_pause_without_retrying_release() {
    let mut s = enabled_state();
    s.observe(PauseReason::Sleep, true, false);
    s.fail("release failed".into(), false);
    assert!(s.session.desired.is_none());
    assert!(!s.cleanup_needed);
    s.observe(PauseReason::Sleep, false, true);
    assert!(s.session.desired.is_none());
    s.request(Lifecycle::Disable);
    assert_eq!(s.session.desired, Some(Lifecycle::Disable));
}

#[test]
fn consumed_modifier_still_blocks_owned_release_but_consumed_trigger_does_not() {
    let mut state = State::new();
    state.suppressed.extend([58, 38]);
    let mut output = Output::default();
    output.owed.push(58);
    assert!(
        output
            .cleanup(
                &mut |_, _, _| panic!("physical modifier release"),
                &|key| state.physical_conflict(key, true),
                &|| 1 << 19
            )
            .is_err()
    );
    assert_eq!(output.owed, [58]);
    output.owed = vec![38];
    let mut releases = Vec::new();
    output
        .cleanup(
            &mut |key, down, flags| {
                releases.push((key, down, flags));
                Ok(())
            },
            &|key| state.physical_conflict(key, true),
            &|| 0,
        )
        .unwrap();
    assert_eq!(releases, [(38, false, 0)]);
    assert!(output.owed.is_empty());
}

#[test]
fn invalid_profile_cannot_leave_a_queued_enable() {
    let mut s = State::new();
    s.profile_valid = false;
    s.request(Lifecycle::Enable);
    assert!(!s.session.admission);
    assert!(s.session.desired.is_none());
}
#[test]
fn disabled_activation_commits_without_loading_inputsim() {
    let runtime = Runtime::new("/nonexistent".into());
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../target/macos-m6/activation-{}",
        std::process::id()
    ));
    let mut e = crate::profiles::Editor::load(&root).unwrap();
    e.document.rename("Activated").unwrap();
    e.save(None, false).unwrap();
    runtime.load_profile(None, &e.application.settings).unwrap();
    runtime
        .activate(e.document.clone(), &e.application.settings)
        .unwrap();
    let until = Instant::now() + Duration::from_secs(2);
    loop {
        let state = runtime.observations();
        let state = state.lock();
        if let Some(active) = &state.active_profile {
            assert!(!state.session.admission);
            assert!(state.profile_valid);
            assert_eq!(active.text, e.document.text);
            break;
        }
        drop(state);
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
    runtime.request(Lifecycle::Quit);
    runtime.acknowledge_exit();
}

fn candidate(name: &str) -> typing_host::profiles::Candidate {
    let document = typing_host::profiles::Document::new(name);
    let profile = typing_host::profiles::Profile::parse(&document.text, None).unwrap();
    typing_host::profiles::Candidate {
        document,
        profile,
        replace_editor: false,
    }
}
#[test]
fn failed_cleanup_keeps_old_profile_and_cancels_candidate() {
    let mut s = enabled_state();
    s.active_profile = Some(candidate("Original").document);
    s.request(Lifecycle::Enable);
    s.pending_profile = Some(candidate("Replacement"));
    let generation = s.generation;
    let next = s.session.take_transition().unwrap();
    assert!(!s.cleaned(generation, next, Err("release denied".into()), true));
    assert!(s.active_profile.as_ref().unwrap().text.contains("Original"));
    assert!(s.pending_profile.is_none());
    assert!(matches!(s.profile_result, Some(Err(_))));
    assert!(!s.session.admission && s.release_pending);
}
#[test]
fn later_disable_pause_and_quit_cancel_an_uncommitted_profile() {
    for next in [Lifecycle::Disable, Lifecycle::Pause, Lifecycle::Quit] {
        let mut s = enabled_state();
        s.active_profile = Some(candidate("Original").document);
        s.request(Lifecycle::Enable);
        s.pending_profile = Some(candidate("Replacement"));
        s.request(next);
        assert!(s.pending_profile.is_none());
        assert!(s.active_profile.as_ref().unwrap().text.contains("Original"));
        assert!(!s.session.admission);
        assert_eq!(s.session.desired, Some(next));
    }
    let mut s = enabled_state();
    s.pending_profile = Some(candidate("Replacement"));
    s.observe(PauseReason::Sleep, true, false);
    assert!(s.pending_profile.is_none());
    assert!(matches!(s.profile_result, Some(Err(_))));
}

#[test]
fn menu_interaction_preserves_foreground_updates_and_blocks_commands() {
    let runtime = Runtime::new("/nonexistent".into());
    *runtime.shared.lock() = enabled_state();
    runtime.show_diagnostics(true);
    runtime.diagnostic_view(true);
    runtime.active(true);
    assert!(runtime.shared.diagnostic_interest());
    runtime.menu_tracking(true);
    assert!(!runtime.shared.diagnostic_interest());
    runtime.active(false);
    assert!(runtime.shared.self_active());
    {
        let mut s = runtime.shared.lock();
        for down in [true, false] {
            capture::event(
                &mut s,
                58,
                down,
                if down { (1 << 19) | 0x20 } else { 0 },
                false,
                runtime.shared.self_active(),
                Duration::ZERO,
            );
        }
        assert!(!s.session.core.command_mode());
        assert!(s.session.queue.is_empty());
    }
    runtime.menu_tracking(false);
    assert!(!runtime.shared.self_active());
    assert!(!runtime.shared.diagnostic_interest());
    runtime.active(true);
    assert!(runtime.shared.diagnostic_interest());
    runtime.diagnostic_view(false);
    assert!(!runtime.shared.diagnostic_interest());
    runtime.request(Lifecycle::Quit);
    runtime.acknowledge_exit();
}
#[test]
fn diagnostic_controls_preserve_lifecycle_and_toggle_uses_latest_target() {
    let runtime = Runtime::new("/nonexistent".into());
    let generation = runtime.shared.lock().generation;
    runtime.show_diagnostics(true);
    runtime.clear_diagnostics();
    assert_eq!(runtime.shared.lock().generation, generation);
    assert_eq!(runtime.shared.lock().session.target, Lifecycle::Disable);
    assert!(runtime.diagnostic_snapshot(None).unwrap().enabled);
    runtime.observe(PauseReason::Sleep, true, false);
    runtime.toggle();
    assert_eq!(runtime.shared.lock().session.target, Lifecycle::Enable);
    runtime.toggle();
    assert_eq!(runtime.shared.lock().session.target, Lifecycle::Disable);
    runtime.request(Lifecycle::Quit);
    runtime.toggle();
    assert_eq!(runtime.shared.lock().session.target, Lifecycle::Quit);
    runtime.acknowledge_exit();
}

#[test]
fn cursor_observation_tracks_admission_and_own_ui_without_changing_input() {
    let runtime = Runtime::new("/nonexistent".into());
    assert!(!runtime.cursor_feedback_active());
    runtime.active(false);
    let command = || {
        let mut s = runtime.shared.lock();
        *s = enabled_state();
        for direction in [typing_core::Direction::Down, typing_core::Direction::Up] {
            s.session.input(
                typing_core::KeyEvent {
                    key: Key::LEFT_ALT,
                    direction,
                },
                Duration::ZERO,
            );
        }
    };
    *runtime.shared.lock() = enabled_state();
    assert!(!runtime.cursor_feedback_active());
    command();
    let generation = runtime.shared.lock().generation;
    let queue = runtime.shared.lock().session.queue.len();
    for _ in 0..3 {
        assert!(runtime.cursor_feedback_active());
    }
    assert_eq!(runtime.shared.lock().generation, generation);
    assert_eq!(runtime.shared.lock().session.queue.len(), queue);
    runtime.active(true);
    assert!(!runtime.cursor_feedback_active());
    runtime.menu_tracking(true);
    runtime.active(false);
    assert!(!runtime.cursor_feedback_active());
    runtime.menu_tracking(false);
    assert!(runtime.cursor_feedback_active());
    runtime
        .shared
        .lock()
        .observe(PauseReason::Sleep, true, false);
    assert!(!runtime.cursor_feedback_active());
    command();
    runtime.shared.lock().fail("Injected failure".into(), false);
    assert!(!runtime.cursor_feedback_active());
    for target in [Lifecycle::Disable, Lifecycle::Enable, Lifecycle::Quit] {
        command();
        runtime.shared.lock().request(target);
        if target == Lifecycle::Enable {
            // An unchanged Enable target is not a transition; explicitly invalidate readiness.
            runtime
                .shared
                .lock()
                .observe(PauseReason::SecureInput, true, false);
        }
        assert!(!runtime.cursor_feedback_active());
    }
    runtime.acknowledge_exit();
}

#[test]
fn held_caps_preservation_blocks_lifecycle_cleanup_until_release() {
    let runtime = Runtime::new(PathBuf::from("unused-caps-test-library"));
    runtime.shared.caps.held.store(true, Ordering::Release);
    runtime.shared.caps.ownership(true);
    let mut out = Output::default();
    assert!(
        runtime
            .shared
            .caps
            .cleanup_with(|| Ok(true))
            .unwrap_err()
            .contains("Release Caps Lock")
    );
    assert!(runtime.shared.caps.pending());
    runtime.shared.caps.held.store(false, Ordering::Release);
    assert!(!runtime.shared.caps.pending());
    cleanup(&mut out, None, &runtime.shared).unwrap();
    runtime.acknowledge_exit();
}

#[test]
fn idle_worker_exits_command_mode_and_hides_cursor_unless_auto_exit_is_off() {
    let automatic = Runtime::new("/unused-timeout-test".into());
    let retained = Runtime::new("/unused-timeout-test".into());
    for (runtime, setting) in [(&automatic, "on"), (&retained, "off")] {
        runtime.active(false);
        let mut state = runtime.shared.lock();
        *state = enabled_state();
        state.session.core = typing_core::Core::new(typing_core::Config::parse_explicit(
            &format!("[common]\nmode_auto_exit={setting}\nmode_auto_exit_time=0\n[modekeys]\nLMenu=mode\n")
        ).unwrap());
        state.session.core.restart([]).unwrap();
        for direction in [typing_core::Direction::Down, typing_core::Direction::Up] {
            state.session.input(
                typing_core::KeyEvent {
                    key: Key::LEFT_ALT,
                    direction,
                },
                Duration::ZERO,
            );
        }
        drop(state);
        assert!(runtime.cursor_feedback_active());
        runtime.shared.wake.notify_all();
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while automatic.cursor_feedback_active() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        !automatic.cursor_feedback_active(),
        "idle worker must execute the queued inactivity exit"
    );
    assert!(
        retained.cursor_feedback_active(),
        "explicit auto-exit off retains command mode and its indicator"
    );
    assert!(
        automatic.shared.lock().error.is_none(),
        "mode exit requires no native output"
    );
    automatic.acknowledge_exit();
    retained.acknowledge_exit();
}

#[test]
fn tray_retry_tracks_failure_latest_target_pause_and_quit() {
    let mut state = State::new();
    assert_eq!(state.tray_target(), Lifecycle::Enable);
    state.request(Lifecycle::Enable);
    assert_eq!(state.tray_target(), Lifecycle::Disable);
    state.session.set_paused(true);
    assert_eq!(state.tray_target(), Lifecycle::Disable);
    state.session.finish_transition(true);
    assert_eq!(state.tray_target(), Lifecycle::Enable);
    state.request(state.tray_target());
    assert!(!state.session.failed);
    assert_eq!(state.session.target, Lifecycle::Enable);
    assert_eq!(state.session.desired, Some(Lifecycle::Pause));
    state.request(Lifecycle::Disable);
    assert_eq!(state.tray_target(), Lifecycle::Enable);
    state.session.finish_transition(true);
    assert_eq!(state.tray_target(), Lifecycle::Enable);
    state.request(Lifecycle::Quit);
    state.session.finish_transition(true);
    assert_eq!(state.tray_target(), Lifecycle::Quit);
}

fn caps_failure() -> Message {
    msg!("mac.caps.control", "Injected native Caps read failure")
}
#[test]
fn native_failure_closes_admission_and_retries_with_backoff_without_commands() {
    let mut s = enabled_state();
    s.session.input(
        typing_core::KeyEvent {
            key: Key::LEFT_ALT,
            direction: typing_core::Direction::Down,
        },
        Duration::ZERO,
    );
    s.fail(caps_failure(), false);
    assert!(s.recovery.is_some() && s.session.failed && !s.session.admission);
    assert!(s.session.queue.is_empty());
    assert_eq!(s.tray_target(), Lifecycle::Disable);
    for delay in [300, 1000, 5000, 5000] {
        let due = s.recovery.as_ref().unwrap().next_at;
        assert!(!s.retry_due(due - Duration::from_millis(1)));
        let generation = s.generation;
        s.retry(due, Ok(()));
        assert!(s.generation > generation);
        assert!(!s.session.admission);
        assert_eq!(s.session.take_transition(), Some(Lifecycle::Enable));
        let before = Instant::now();
        s.fail(caps_failure(), false);
        s.session.finish_transition(true);
        let wait = s.recovery.as_ref().unwrap().next_at.duration_since(before);
        assert!(wait >= Duration::from_millis(delay) && wait < Duration::from_millis(delay + 100));
    }
    let due = s.recovery.as_ref().unwrap().next_at;
    s.retry(due, Ok(()));
    assert_eq!(s.session.take_transition(), Some(Lifecycle::Enable));
    assert!(s.cleaned(s.generation, Lifecycle::Enable, Ok(()), false));
    // The actual worker follows cleanup with core.restart, not command replay.
    s.session.core.restart([Key::LEFT_ALT]).unwrap();
    assert!(!s.session.core.command_mode());
    assert!(s.session.queue.is_empty());
}
#[test]
fn unavailable_permissions_only_defer_and_pause_disable_quit_prevent_reactivation() {
    for next in [Lifecycle::Disable, Lifecycle::Quit] {
        let mut s = enabled_state();
        s.fail(caps_failure(), false);
        let due = s.recovery.as_ref().unwrap().next_at;
        let generation = s.generation;
        s.retry(due, Err(msg!("mac.access.required", "Allow Accessibility")));
        assert_eq!(
            s.generation, generation,
            "no native transition while access is denied"
        );
        assert!(s.session.desired.is_none());
        let due = s.recovery.as_ref().unwrap().next_at;
        s.observe(PauseReason::Sleep, true, false);
        s.retry(due, Ok(()));
        assert!(s.session.desired.is_none() && !s.session.admission);
        s.observe(PauseReason::Sleep, false, true);
        s.retry(due, Ok(()));
        assert_eq!(s.session.desired, Some(Lifecycle::Enable));
        s.request(next);
        assert!(s.recovery.is_none());
        let generation = s.generation;
        s.retry(due + Duration::from_secs(60), Ok(()));
        assert_eq!(s.session.target, next);
        assert_eq!(s.generation, generation);
        s.fail(caps_failure(), true);
        assert!(s.recovery.is_none());
    }
}
#[test]
fn recovery_retains_release_ownership_and_never_applies_failed_profile() {
    let mut s = enabled_state();
    s.active_profile = Some(candidate("Original").document);
    s.request(Lifecycle::Enable);
    s.pending_profile = Some(candidate("Replacement"));
    let next = s.session.take_transition().unwrap();
    let generation = s.generation;
    assert!(!s.cleaned(generation, next, Err(caps_failure()), true));
    assert!(s.recovery.is_some() && s.release_pending && s.pending_profile.is_none());
    assert!(s.active_profile.as_ref().unwrap().text.contains("Original"));
    let due = s.recovery.as_ref().unwrap().next_at;
    s.retry(due, Ok(()));
    let next = s.session.take_transition().unwrap();
    assert!(!s.cleaned(
        s.generation,
        next,
        Err(msg!("mac.cleanup.physical", "Release held key")),
        true
    ));
    assert!(s.recovery.is_some() && s.release_pending && !s.session.admission);
}
#[test]
fn unrelated_or_invalid_profile_failures_do_not_start_an_automatic_loop() {
    let mut s = enabled_state();
    s.fail("Unsupported action".into(), false);
    assert!(s.recovery.is_none());
    s.profile_valid = false;
    s.fail(caps_failure(), true);
    assert!(s.recovery.is_none());
}

#[test]
fn interface_validation_results_never_enter_the_native_recovery_loop() {
    use crate::failure_log::CapsDiagnostic;
    unsafe extern "C" fn get(_: *mut u32, _: *mut CapsDiagnostic) -> u32 {
        1
    }
    unsafe extern "C" fn set(_: u32, _: *mut CapsDiagnostic) -> u32 {
        2
    }
    let backend = InputSim::caps_fixture(get, set);
    for error in [
        backend.caps_get().unwrap_err(),
        backend.caps_set(false).unwrap_err(),
        backend.post(1, true, 0, 0).unwrap_err(),
        backend.unicode('a', true, 0).unwrap_err(),
    ] {
        assert!(!recoverable(&error));
    }
}

#[test]
fn display_notifications_preserve_enabled_mode_and_queued_output() {
    let mut state = enabled_state();
    for direction in [typing_core::Direction::Down, typing_core::Direction::Up] {
        state.session.input(
            typing_core::KeyEvent {
                key: Key::LEFT_ALT,
                direction,
            },
            Duration::ZERO,
        );
    }
    assert!(state.session.core.command_mode());
    state.session.input(
        typing_core::KeyEvent {
            key: Key::from_code(74).unwrap(),
            direction: typing_core::Direction::Down,
        },
        Duration::ZERO,
    );
    assert!(!state.session.queue.is_empty());
    let generation = state.generation;
    let pending = state.session.queue.len();
    for name in [
        "NSWorkspaceScreensDidSleepNotification",
        "NSWorkspaceScreensDidWakeNotification",
    ] {
        if let Some((reason, unavailable, cycle)) = crate::lifecycle::workspace_event(name) {
            state.observe(reason, unavailable, cycle);
        }
    }
    assert!(state.session.admission && state.session.core.command_mode());
    assert_eq!(state.session.queue.len(), pending);
    assert_eq!(state.generation, generation);
    assert_eq!(state.session.target, Lifecycle::Enable);
    assert!(state.session.desired.is_none() && !state.capture_requested);
}

#[test]
fn blocked_recovery_has_no_deadline_and_quit_wait_is_not_polling() {
    let mut state = enabled_state();
    state.fail(caps_failure(), true);
    state.cleanup_needed = false;
    assert!(state.recovery_deadline().is_some());
    state.observe(crate::lifecycle::PauseReason::Sleep, true, false);
    assert!(state.recovery_deadline().is_none());
    let runtime = Runtime::new("/nonexistent".into());
    let shared = runtime.observations();
    runtime.request(Lifecycle::Quit);
    let until = Instant::now() + Duration::from_secs(2);
    let mut state = shared.lock();
    while !state.quit_done {
        let remaining = until.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "worker must notify Quit completion");
        state = shared.wait(state, Some(remaining));
    }
    drop(state);
    runtime.acknowledge_exit();
    drop(runtime); // Joins worker and resource-free capture, both asleep without polling.
}

#[test]
fn condition_wait_atomically_releases_state_and_rechecks_notifications() {
    let runtime = Runtime::new("/nonexistent".into());
    let shared = runtime.observations();
    let mut state = shared.lock();
    let notifier = shared.clone();
    let other = std::thread::spawn(move || {
        notifier.lock().profile_valid = false;
    });
    let until = Instant::now() + Duration::from_secs(2);
    while state.profile_valid {
        let remaining = until.saturating_duration_since(Instant::now());
        assert!(
            !remaining.is_zero(),
            "mutation before/during wait must not be lost"
        );
        state = shared.wait(state, Some(remaining));
    }
    drop(state);
    other.join().unwrap();
    drop(runtime);
}

fn await_runtime(runtime: &Runtime, predicate: impl Fn(&State) -> bool) {
    let shared = runtime.observations();
    let until = Instant::now() + Duration::from_secs(3);
    let mut state = shared.lock();
    while !predicate(&state) {
        let left = until.saturating_duration_since(Instant::now());
        assert!(
            !left.is_zero(),
            "lifecycle did not settle: live={} turnover={} target={:?} desired={:?} transitioning={} failed={} shell_ready={} shell_error={:?}: {}",
            state.runtime_live,
            state.turnover,
            state.session.target,
            state.session.desired,
            state.session.transitioning,
            state.session.failed,
            state.shell_ready,
            state.shell_error,
            state
                .error
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default()
        );
        state = shared.wait(state, Some(left));
    }
}

#[test]
fn full_disable_joins_input_workers_and_enable_creates_a_new_lifetime() {
    let runtime = Runtime::new("/not-loaded-while-paused".into());
    for _ in 0..8 {
        runtime.observe(PauseReason::SecureInput, true, false);
        runtime.request(Lifecycle::Enable);
        await_runtime(&runtime, |s| {
            s.runtime_live && s.session.desired.is_none() && !s.session.transitioning
        });
        assert!(runtime.shared.running());
        runtime.request(Lifecycle::Disable);
        await_runtime(&runtime, |s| !s.runtime_live && s.session.desired.is_none());
        assert!(!runtime.shared.running());
        assert!(runtime.shared.capture_wake.lock().unwrap().is_none());
        assert!(!runtime.shared.caps.pending());
        let state = runtime.shared.lock();
        assert!(!state.session.core.command_mode());
        assert!(
            state.physical.is_empty() && state.suppressed.is_empty() && state.visible.is_empty()
        );
        assert!(!state.session.paused && state.pauses.is_empty());
        drop(state);
        assert_eq!(runtime.status(), "Keyboard: Disabled");
    }
    runtime.request(Lifecycle::Quit);
    await_runtime(&runtime, |s| s.quit_done);
    runtime.acknowledge_exit();
}

#[test]
fn shell_registration_acknowledgement_gates_startup_and_clean_disabled_status() {
    let runtime = Runtime::new("/not-loaded-while-paused".into());
    runtime.manage_shell();
    runtime.observe(PauseReason::SecureInput, true, false);
    runtime.request(Lifecycle::Enable);
    await_runtime(&runtime, |s| s.runtime_live);
    assert!(runtime.resources_wanted());
    assert!(!runtime.shared.lock().capture_requested);
    runtime.shell_ready(true, None);
    await_runtime(&runtime, |s| {
        s.session.desired.is_none() && !s.session.transitioning
    });
    runtime.request(Lifecycle::Disable);
    await_runtime(&runtime, |s| !s.runtime_live);
    assert!(!runtime.resources_wanted());
    assert_eq!(runtime.status(), "Keyboard: Changing state…");
    runtime.shell_ready(false, Some("Injected failed unregistration".into()));
    assert!(runtime.status().contains("Injected failed unregistration"));
    assert!(
        runtime.shared.lock().shell_ready,
        "failed registration remains owned"
    );
    runtime.request(Lifecycle::Disable);
    runtime.shell_ready(false, None);
    await_runtime(&runtime, |s| s.session.desired.is_none());
    assert_eq!(runtime.status(), "Keyboard: Disabled");
    runtime.request(Lifecycle::Quit);
    await_runtime(&runtime, |s| s.quit_done);
    runtime.acknowledge_exit();
}

#[test]
fn enable_during_teardown_waits_for_native_unregistration_and_quit_wins() {
    let runtime = Runtime::new("/not-loaded-while-paused".into());
    runtime.manage_shell();
    runtime.observe(PauseReason::SecureInput, true, false);
    runtime.request(Lifecycle::Enable);
    await_runtime(&runtime, |s| s.runtime_live);
    runtime.shell_ready(true, None);
    await_runtime(&runtime, |s| {
        s.session.desired.is_none() && !s.session.transitioning
    });
    runtime.request(Lifecycle::Enable);
    await_runtime(&runtime, |s| !s.runtime_live);
    assert!(!runtime.shared.running());
    // The coordinator cannot construct another lifetime while old registrations remain.
    runtime.request(Lifecycle::Enable);
    assert!(!runtime.shared.running());
    runtime.request(Lifecycle::Quit);
    runtime.shell_ready(false, None);
    await_runtime(&runtime, |s| s.quit_done);
    assert!(!runtime.shared.running());
    runtime.acknowledge_exit();
}

#[test]
fn terminal_quit_reports_failed_native_unregistration_until_acknowledged() {
    let runtime = Runtime::new("/unused-native-registration-fixture".into());
    runtime.manage_shell();
    runtime.shell_ready(true, None);
    runtime.shell_ready(false, Some("Injected native unregistration failure".into()));
    runtime.request(Lifecycle::Quit);
    await_runtime(&runtime, |s| s.quit_done);
    assert_eq!(
        runtime.quit_result(),
        Some(Some("Injected native unregistration failure".into()))
    );
    assert!(
        runtime.shared.lock().shell_ready,
        "terminal warning retains the failed registration owner"
    );
    runtime.acknowledge_exit();
}

#[test]
fn valid_activation_after_invalid_enable_reaches_the_runtime_instead_of_waiting_forever() {
    let runtime = Runtime::new("/nonexistent-library-for-profile-repair".into());
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../target/macos-full-restart/profile-repair-{}",
        std::process::id()
    ));
    let editor = crate::profiles::Editor::load(&root).unwrap();
    runtime
        .load_profile(None, &editor.application.settings)
        .unwrap();
    runtime.request(Lifecycle::Enable);
    assert!(!runtime.shared.lock().runtime_live);
    runtime
        .activate(editor.document, &editor.application.settings)
        .unwrap();
    await_runtime(&runtime, |s| s.profile_result.is_some());
    // The missing native library is a real bounded failure, rather than a lost
    // activation caused by waiting on the preceding invalid profile forever.
    assert!(
        runtime
            .shared
            .lock()
            .profile_result
            .as_ref()
            .unwrap()
            .is_err()
    );
    runtime.request(Lifecycle::Disable);
    await_runtime(&runtime, |s| !s.runtime_live && s.session.desired.is_none());
    assert_eq!(runtime.status(), "Keyboard: Disabled");
    runtime.request(Lifecycle::Quit);
    await_runtime(&runtime, |s| s.quit_done);
    runtime.acknowledge_exit();
}

#[test]
fn failed_shell_unregistration_never_reopens_capture_in_the_old_runtime() {
    let runtime = Runtime::new("/not-loaded-while-paused".into());
    runtime.manage_shell();
    runtime.observe(PauseReason::SecureInput, true, false);
    runtime.request(Lifecycle::Enable);
    await_runtime(&runtime, |s| s.runtime_live);
    runtime.shell_ready(true, None);
    await_runtime(&runtime, |s| {
        s.session.desired.is_none() && !s.session.transitioning
    });
    {
        // Deliver the failure before the output owner can observe this Enable.
        let mut state = runtime.shared.lock();
        state.request(Lifecycle::Enable);
        state.shell_error = Some("Injected failed unregistration during restart".into());
        state.session.failed = true;
    }
    await_runtime(&runtime, |s| !s.runtime_live);
    assert!(!runtime.shared.running());
    assert!(!runtime.shared.lock().capture_requested);
    assert!(
        runtime.shared.lock().shell_ready,
        "old registration still blocks a fresh runtime"
    );
    runtime.request(Lifecycle::Disable);
    runtime.shell_ready(false, None);
    await_runtime(&runtime, |s| s.session.desired.is_none());
    assert_eq!(runtime.status(), "Keyboard: Disabled");
    runtime.request(Lifecycle::Quit);
    await_runtime(&runtime, |s| s.quit_done);
    runtime.acknowledge_exit();
}
