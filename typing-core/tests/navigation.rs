use std::time::Duration;
use typing_core::*;
fn clock() -> LocalDateTime<'static> {
    LocalDateTime {
        year: 2026,
        month: 12,
        day: 16,
        hour: 12,
        minute: 0,
        am: "AM",
        pm: "PM",
    }
}
fn core(bindings: &str) -> Core {
    let mut core =
        Core::new(Config::parse_explicit(&format!("[modekeys]\nLMenu=mode\n{bindings}")).unwrap());
    core.input(
        KeyEvent {
            key: Key::LEFT_ALT,
            direction: Direction::Down,
        },
        Duration::ZERO,
    );
    core.input(
        KeyEvent {
            key: Key::LEFT_ALT,
            direction: Direction::Up,
        },
        Duration::ZERO,
    );
    core
}
fn execute(core: &mut Core, key: &str) -> (Action, Option<NavigationAction>) {
    let key = key.parse().unwrap();
    let request = core
        .input(
            KeyEvent {
                key,
                direction: Direction::Down,
            },
            Duration::ZERO,
        )
        .request
        .unwrap();
    core.input(
        KeyEvent {
            key,
            direction: Direction::Up,
        },
        Duration::ZERO,
    );
    let execution = core.resolve(request, clock()).unwrap();
    let result = (execution.action().clone(), execution.navigation());
    core.complete(execution, Outcome::Success).unwrap();
    result
}
fn keys(keys: Vec<Key>, count: u32) -> Action {
    Action::Keys {
        keys,
        count,
        delay: Duration::ZERO,
    }
}
#[test]
fn semantic_word_counts_selection_and_inverse_retain_intent() {
    let mut core = core("S=step5\nH=move_word_left\nP=move_word_right\nQ=undo\nV=shift_onoff\n");
    execute(&mut core, "S");
    let (action, intent) = execute(&mut core, "H");
    assert_eq!(action, keys(vec![Key::LEFT_CONTROL, Key::LEFT], 5));
    assert_eq!(
        intent,
        Some(NavigationAction {
            movement: Navigation::WordLeft,
            select: false
        })
    );
    let (action, intent) = execute(&mut core, "Q");
    assert_eq!(action, keys(vec![Key::LEFT_CONTROL, Key::RIGHT], 5));
    assert_eq!(intent.unwrap().movement, Navigation::WordRight);
    execute(&mut core, "V");
    let (action, intent) = execute(&mut core, "P");
    assert_eq!(
        action,
        keys(vec![Key::LEFT_CONTROL, Key::RIGHT_SHIFT, Key::RIGHT], 5)
    );
    assert!(intent.unwrap().select);
    let (_, intent) = execute(&mut core, "Q");
    assert!(!intent.unwrap().select);
}
#[test]
fn literal_and_legacy_chords_keep_original_action_and_no_semantic_intent() {
    for spelling in ["Control+Left", "left_word"] {
        let mut core = core(&format!("H={spelling}\n"));
        assert_eq!(
            execute(&mut core, "H"),
            (keys(vec![Key::LEFT_CONTROL, Key::LEFT], 1), None)
        );
    }
    let mut core = core("U=Home\nO=End\n");
    assert_eq!(execute(&mut core, "U"), (keys(vec![Key::HOME], 1), None));
    assert_eq!(execute(&mut core, "O"), (keys(vec![Key::END], 1), None));
}
#[test]
fn explicit_line_edges_have_windows_fallback_and_selection_roundtrips() {
    for (token, movement, key) in [
        ("line_start", Navigation::LineStart, Key::HOME),
        ("line_end", Navigation::LineEnd, Key::END),
    ] {
        let mut core = core(&format!("U=select_{token}\n"));
        assert_eq!(
            execute(&mut core, "U"),
            (
                keys(vec![Key::RIGHT_SHIFT, key], 1),
                Some(NavigationAction {
                    movement,
                    select: true
                })
            )
        );
    }
    for name in [
        "left",
        "right",
        "up",
        "down",
        "word_left",
        "word_right",
        "line_start",
        "line_end",
        "page_up",
        "page_down",
    ] {
        for prefix in ["move_", "select_"] {
            let text = format!("{prefix}{name}");
            let (_, command) = validate_binding("J", &text).unwrap();
            assert_eq!(command.configuration_value(), text);
        }
    }
}
#[test]
fn command_and_option_aliases_preserve_sides_and_old_windows_vocabulary() {
    for text in [
        "Command+C",
        "LCommand+Shift+Left",
        "RCommand+C",
        "LOption+Right",
        "ROption+Back",
        "Option+Left",
    ] {
        let (_, command) = validate_binding("C", text).unwrap();
        let canonical = command.configuration_value();
        assert_eq!(validate_binding("C", &canonical).unwrap().1, command);
    }
    assert_eq!(
        "Command+C".parse::<Chord>().unwrap().output_keys().unwrap(),
        [Key::LEFT_COMMAND, "C".parse().unwrap()]
    );
    assert_eq!(
        "RCommand+C"
            .parse::<Chord>()
            .unwrap()
            .output_keys()
            .unwrap()[0],
        Key::RIGHT_COMMAND
    );
    assert_eq!(
        "Option+Left".parse::<Chord>().unwrap().to_string(),
        "Alt+Left"
    );
    assert_eq!("LWin".parse::<Key>().unwrap().code(), 91);
    assert!(validate_binding("C", "LWin+C").is_err());
    assert!(Key::from_code(255).is_none());
    for key in [Key::LEFT_COMMAND, Key::RIGHT_COMMAND] {
        assert_eq!(key.to_string().parse::<Key>().unwrap(), key);
    }
}
