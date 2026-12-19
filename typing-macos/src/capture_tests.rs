use super::*;
fn ready() -> State {
    let mut state = State::new();
    state.session.core.restart([]).unwrap();
    state.session.admission = true;
    state
}
fn send(state: &mut State, code: u16, down: bool, flags: u64) -> bool {
    event(state, code, down, flags, false, false, Duration::ZERO)
}
fn mode(state: &mut State) {
    assert!(send(state, 58, true, (1 << 19) | 0x20));
    assert!(send(state, 58, false, 0));
}

#[test]
fn ordinary_input_passes_and_isolated_option_enables_bound_repeats() {
    let mut state = ready();
    assert!(!send(&mut state, 38, true, 0));
    assert!(!send(&mut state, 38, false, 0));
    mode(&mut state);
    assert!(state.session.core.command_mode());
    assert!(send(&mut state, 38, true, 0));
    assert!(send(&mut state, 38, true, 0));
    assert!(send(&mut state, 38, false, 0));
    assert_eq!(state.session.queue.len(), 2);
    mode(&mut state);
    assert!(!state.session.core.command_mode());
}
#[test]
fn option_chord_and_other_key_overlap_cancel_mode_gesture_in_both_orders() {
    for option_first in [true, false] {
        let mut state = ready();
        if option_first {
            assert!(send(&mut state, 58, true, (1 << 19) | 0x20));
            assert!(!send(&mut state, 38, true, 1 << 19));
        } else {
            assert!(!send(&mut state, 38, true, 0));
            assert!(!send(&mut state, 58, true, (1 << 19) | 0x20));
        }
        send(&mut state, 38, false, 1 << 19);
        send(&mut state, 58, false, 0);
        assert!(!state.session.core.command_mode());
        assert!(state.session.queue.is_empty());
    }
}
#[test]
fn native_shortcuts_and_own_foreground_input_are_not_bare_commands() {
    for flag in [1 << 17, 1 << 18, 1 << 19, 1 << 20, 1 << 23] {
        let mut state = ready();
        mode(&mut state);
        assert!(!send(&mut state, 38, true, flag));
        assert!(!send(&mut state, 38, false, flag));
        assert!(state.session.queue.is_empty());
    }
    let mut state = ready();
    assert!(!event(
        &mut state,
        58,
        true,
        1 << 19,
        false,
        true,
        Duration::ZERO
    ));
    assert!(!event(
        &mut state,
        58,
        false,
        0,
        false,
        true,
        Duration::ZERO
    ));
    assert!(!state.session.core.command_mode());
}
#[test]
fn own_output_bypasses_normalization_and_disable_preserves_suppressed_up() {
    let mut state = ready();
    mode(&mut state);
    assert!(!event(&mut state, 38, true, 0, true, false, Duration::ZERO));
    assert!(state.session.queue.is_empty());
    assert!(send(&mut state, 38, true, 0));
    state.request(typing_host::Lifecycle::Disable);
    assert!(state.session.queue.is_empty());
    assert!(send(&mut state, 38, false, 0));
    assert!(state.suppressed.is_empty());
}
#[test]
fn a_visible_initial_down_keeps_its_up_even_if_a_repeat_is_consumed() {
    let mut state = ready();
    mode(&mut state);
    assert!(!send(&mut state, 38, true, 1 << 20));
    assert!(send(&mut state, 38, true, 0));
    assert!(!send(&mut state, 38, false, 0));
    assert_eq!(state.session.queue.len(), 1);
}
#[test]
fn a_consumed_initial_down_cannot_leak_a_repeat_after_mode_exit() {
    let mut state = ready();
    mode(&mut state);
    assert!(send(&mut state, 38, true, 0));
    state.request(typing_host::Lifecycle::Disable);
    assert!(send(&mut state, 38, true, 0));
    assert!(send(&mut state, 38, false, 0));
}
#[test]
fn caps_taps_hold_chords_and_explicit_capitalization_keep_option_working() {
    let mut state = ready();
    assert!(send(&mut state, 57, true, 0));
    assert!(send(&mut state, 57, false, 0));
    assert!(state.session.core.command_mode());
    mode(&mut state);
    assert!(!state.session.core.command_mode());
    assert!(send(&mut state, 57, true, 0));
    assert!(send(&mut state, 38, true, 0));
    assert!(send(&mut state, 38, false, 0));
    assert!(send(&mut state, 57, false, 0));
    assert!(!state.session.core.command_mode());
    assert_eq!(state.session.queue.len(), 1);
    state.session.queue.clear();
    assert!(send(&mut state, 57, true, 0));
    assert!(send(&mut state, 49, true, 0));
    assert!(send(&mut state, 49, false, 0));
    assert!(send(&mut state, 57, false, 0));
    assert_eq!(state.session.queue.len(), 1);
}
#[test]
fn caps_overlap_shortcuts_disable_and_initial_hold_do_not_toggle_mode() {
    for caps_first in [false, true] {
        let mut state = ready();
        if caps_first {
            send(&mut state, 57, true, 0);
            send(&mut state, 0, true, 0);
        } else {
            send(&mut state, 0, true, 0);
            assert!(send(&mut state, 57, true, 0));
        }
        send(&mut state, 0, false, 0);
        send(&mut state, 57, false, 0);
        assert!(!state.session.core.command_mode());
    }
    let mut state = ready();
    assert!(send(&mut state, 57, true, 0));
    state.request(typing_host::Lifecycle::Disable);
    assert!(send(&mut state, 57, false, 0));
    assert!(!state.session.core.command_mode());
    let mut state = ready();
    state.session.core.restart([Key::CAPS_LOCK]).unwrap();
    send(&mut state, 57, false, 0);
    assert!(!state.session.core.command_mode());
    let mut state = ready();
    assert!(!event(&mut state, 57, true, 0, false, true, Duration::ZERO));
    assert!(!event(
        &mut state,
        57,
        false,
        0,
        false,
        true,
        Duration::ZERO
    ));
    assert!(!state.session.core.command_mode());
}

#[test]
fn enabling_with_a_held_option_requires_release_before_a_fresh_mode_tap() {
    let mut state = ready();
    state.physical.insert(58);
    state.visible.insert(58);
    state.session.core.restart([Key::LEFT_ALT]).unwrap();
    assert!(!send(&mut state, 58, false, 0));
    assert!(!state.session.core.command_mode());
    mode(&mut state);
    assert!(state.session.core.command_mode());
}

#[test]
fn unmapped_held_keys_prevent_an_isolated_option_gesture() {
    let mut state = ready();
    assert!(!send(&mut state, 127, true, 0));
    assert!(!send(&mut state, 58, true, (1 << 19) | 0x20));
    send(&mut state, 127, false, 1 << 19);
    send(&mut state, 58, false, 0);
    assert!(!state.session.core.command_mode());
    mode(&mut state);
    assert!(state.session.core.command_mode());
}

#[test]
fn configured_shift_movement_selects_with_both_physical_sides() {
    for (code, flags) in [(56, (1 << 17) | 2), (60, (1 << 17) | 4)] {
        let mut state = ready();
        mode(&mut state);
        assert!(!send(&mut state, code, true, flags));
        assert!(send(&mut state, 38, true, flags));
        assert!(send(&mut state, 38, false, flags));
        assert!(!send(&mut state, code, false, 0));
        assert_eq!(state.session.queue.len(), 1);
        let Some(typing_host::Work::Command(request)) = state.session.queue.pop_front() else {
            panic!("command")
        };
        assert!(matches!(
            request.command(),
            typing_core::Command::Navigate(typing_core::NavigationAction { select: true, .. })
        ));
    }
}
#[test]
fn option_word_deletion_is_an_explicit_hotkey_and_cancels_mode_tap() {
    let mut state = ready();
    assert!(send(&mut state, 58, true, (1 << 19) | 0x20));
    assert!(send(&mut state, 51, true, (1 << 19) | 0x20));
    assert!(send(&mut state, 51, false, (1 << 19) | 0x20));
    send(&mut state, 58, false, 0);
    assert!(!state.session.core.command_mode());
    assert_eq!(state.session.queue.len(), 1);
}
