//! Full-plan validation and native rendering; literal chords never imply intent.
use crate::capture;
use std::time::Duration;
use typing_core::{Action, Command, Config, Key, Navigation, NavigationAction};
use typing_core::{Message, msg};
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    pub modifiers: Vec<u16>,
    pub key: u16,
    pub count: u32,
    pub delay: Duration,
}
pub fn modifier(code: u16) -> u64 {
    match code {
        54 | 55 => 1 << 20,
        56 | 60 => 1 << 17,
        58 | 61 => 1 << 19,
        59 | 62 => 1 << 18,
        _ => 0,
    }
}
pub fn native(key: Key) -> Result<u16, Message> {
    (0..128)
        .find(|&code| capture::key(code) == key && key != Key::NONE)
        .ok_or_else(|| {
            msg!(
                "mac.key.unsupported",
                "Key {key} has no supported Mac physical key mapping.",
                key = key
            )
        })
}
impl Plan {
    pub fn new(action: &Action, intent: Option<NavigationAction>) -> Result<Self, Message> {
        let Action::Keys { keys, count, delay } = action else {
            return Err(msg!(
                "mac.message.this_mac_milestone_supports_key_actions_only",
                "This Mac milestone supports key actions only."
            ));
        };
        if *count == 0 {
            return Err(msg!(
                "mac.message.output_count_must_be_positive",
                "Output count must be positive."
            ));
        }
        let keys = if let Some(intent) = intent {
            use Navigation::*;
            let (key, modifier) = match intent.movement {
                Left => (Key::LEFT, None),
                Right => (Key::RIGHT, None),
                Up => (Key::UP, None),
                Down => (Key::DOWN, None),
                WordLeft => (Key::LEFT, Some(Key::LEFT_ALT)),
                WordRight => (Key::RIGHT, Some(Key::LEFT_ALT)),
                LineStart => (Key::LEFT, Some(Key::LEFT_COMMAND)),
                LineEnd => (Key::RIGHT, Some(Key::LEFT_COMMAND)),
                PageUp => (Key::PAGE_UP, None),
                PageDown => (Key::PAGE_DOWN, None),
            };
            let mut out = Vec::new();
            if let Some(key) = modifier {
                out.push(key)
            }
            if intent.select {
                out.push(Key::RIGHT_SHIFT)
            }
            out.push(key);
            out
        } else {
            keys.clone()
        };
        let mapped = keys
            .into_iter()
            .map(native)
            .collect::<Result<Vec<_>, _>>()?;
        let (&key, modifiers) = mapped
            .split_last()
            .ok_or_else(|| msg!("mac.output.empty", "Output chord is empty."))?;
        if modifier(key) != 0 || modifiers.iter().any(|&k| modifier(k) == 0) {
            return Err(msg!(
                "mac.message.mac_output_requires_modifiers_followed_by_one_ordinary_key",
                "Mac output requires modifiers followed by one ordinary key."
            ));
        }
        if key == 57 && !modifiers.is_empty() {
            return Err(msg!(
                "mac.caps.output",
                "Caps Lock output must be a single unmodified key."
            ));
        }
        Ok(Self {
            modifiers: modifiers.to_vec(),
            key,
            count: *count,
            delay: *delay,
        })
    }
    pub fn flags(&self) -> u64 {
        self.modifiers.iter().fold(0, |f, &k| f | modifier(k))
    }
}
pub fn validate(config: &Config) -> Result<(), Message> {
    for &key in config.mode_keys() {
        native(key)?;
    }
    for (trigger, binding) in config.bindings() {
        for key in trigger
            .output_keys()
            .map_err(|e| typing_core::MessageValue::message_value(&e))?
        {
            native(key)?;
        }
        let (action, intent) = match &binding.command {
            Command::Keys(chord) | Command::Movement(chord) => (
                Action::Keys {
                    keys: chord
                        .output_keys()
                        .map_err(|e| typing_core::MessageValue::message_value(&e))?,
                    count: 1,
                    delay: Duration::ZERO,
                },
                None,
            ),
            Command::Navigate(intent) => (
                Action::Keys {
                    keys: vec![],
                    count: 1,
                    delay: Duration::ZERO,
                },
                Some(*intent),
            ),
            Command::Date | Command::Time => continue,
            Command::ModeKey
            | Command::Step(_)
            | Command::Exit
            | Command::Undo
            | Command::ToggleSelection => continue,
            _ => {
                return Err(msg!(
                    "mac.command.unsupported",
                    "Command {command} is not supported by this Mac milestone.",
                    command = binding.command.configuration_value()
                ));
            }
        };
        Plan::new(&action, intent)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn action(keys: Vec<Key>) -> Action {
        Action::Keys {
            keys,
            count: 1,
            delay: Duration::ZERO,
        }
    }
    #[test]
    fn explicit_intent_and_literal_chords_render_differently() {
        let literal = action(vec![Key::LEFT_CONTROL, Key::LEFT]);
        assert_eq!(Plan::new(&literal, None).unwrap().modifiers, [59]);
        assert_eq!(
            Plan::new(
                &literal,
                Some(NavigationAction {
                    movement: Navigation::WordLeft,
                    select: true
                })
            )
            .unwrap()
            .modifiers,
            [58, 60]
        );
        assert_eq!(Plan::new(&action(vec![Key::HOME]), None).unwrap().key, 115);
        let line = Plan::new(
            &literal,
            Some(NavigationAction {
                movement: Navigation::LineStart,
                select: false,
            }),
        )
        .unwrap();
        assert_eq!((line.modifiers, line.key), (vec![55], 123));
    }
    #[test]
    fn unsupported_plan_fails_as_a_whole_and_preserves_modifier_sides() {
        assert_eq!(
            Plan::new(
                &action(vec![Key::RIGHT_COMMAND, "C".parse().unwrap()]),
                None
            )
            .unwrap()
            .modifiers,
            [54]
        );
        assert!(
            Plan::new(
                &action(vec![Key::LEFT_SHIFT, Key::from_code(135).unwrap()]),
                None
            )
            .is_err()
        );
        assert!(Plan::new(&action(vec![Key::LEFT_SHIFT, Key::LEFT_CONTROL]), None).is_err());
        assert!(Plan::new(&action(vec![Key::LEFT_SHIFT, Key::CAPS_LOCK]), None).is_err());
        assert_eq!(
            Plan::new(&action(vec![Key::CAPS_LOCK]), None).unwrap().key,
            57
        );
        let profile = Config::parse_explicit("[modekeys]\nLMenu=mode\nT=time\n").unwrap();
        assert!(validate(&profile).is_ok());
        let profile = Config::parse_explicit("[modekeys]\nLMenu=mode\nY=date\n").unwrap();
        assert!(validate(&profile).is_ok());
    }
}
