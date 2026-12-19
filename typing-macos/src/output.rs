//! Serial native chord execution and retained release ownership.
use crate::plan::{Plan, modifier};
use typing_core::Outcome;
use typing_core::{Message, msg};

#[derive(Default)]
pub struct Output {
    pub owed: Vec<u16>,
    text_owed: Option<char>,
}
impl Output {
    pub fn pending(&self) -> bool {
        !self.owed.is_empty() || self.text_owed.is_some()
    }
    pub fn cleanup_text(
        &mut self,
        post: &mut impl FnMut(char, bool) -> Result<(), Message>,
        physical_down: impl Fn() -> bool,
    ) -> Result<(), Message> {
        if let Some(character) = self.text_owed {
            if physical_down() {
                return Err(msg!(
                    "mac.output.text_release_blocked",
                    "Release physical A, then choose Enable to finish text cleanup."
                ));
            }
            post(character, false)?;
            self.text_owed = None;
        }
        Ok(())
    }
    pub fn execute_text(
        &mut self,
        text: &str,
        post: &mut impl FnMut(char, bool) -> Result<(), Message>,
        cancel: impl Fn() -> bool,
        physical_down: impl Fn() -> bool,
        physical_flags: impl Fn() -> u64,
    ) -> Result<Outcome, Message> {
        if self.pending() {
            return Err(msg!(
                "mac.output.cleanup_pending",
                "Keyboard cleanup is pending; choose Enable or Disable to retry."
            ));
        }
        // Rust strings already validate the complete scalar sequence before output.
        for character in text.chars() {
            if cancel() || physical_flags() != 0 || physical_down() {
                return Ok(Outcome::Cancelled);
            }
            post(character, true)?;
            self.text_owed = Some(character);
            // Always release a requested down, including after cancellation.
            self.cleanup_text(post, &physical_down)?;
        }
        Ok(if cancel() {
            Outcome::Cancelled
        } else {
            Outcome::Success
        })
    }

    fn flags(&self) -> u64 {
        self.owed
            .iter()
            .fold(0, |flags, &key| flags | modifier(key))
    }
    pub fn cleanup(
        &mut self,
        post: &mut impl FnMut(u16, bool, u64) -> Result<(), Message>,
        physical_down: &impl Fn(u16) -> bool,
        physical_flags: &impl Fn() -> u64,
    ) -> Result<(), Message> {
        while let Some(&key) = self.owed.last() {
            if physical_down(key) {
                return Err(msg!(
                    "mac.cleanup.physical",
                    "Release physical key {key}, then choose Enable to finish keyboard cleanup.",
                    key = key
                ));
            }
            let remaining = self.owed[..self.owed.len() - 1]
                .iter()
                .fold(0, |f, &k| f | modifier(k));
            post(
                key,
                false,
                remaining | (physical_flags() & crate::native::MODIFIERS & !(1 << 23)),
            )?;
            self.owed.pop();
        }
        Ok(())
    }
    pub fn execute(
        &mut self,
        plan: &Plan,
        post: &mut impl FnMut(u16, bool, u64) -> Result<(), Message>,
        cancel: impl Fn() -> bool,
        physical_down: impl Fn(u16) -> bool,
        physical_flags: impl Fn() -> u64,
    ) -> Result<Outcome, Message> {
        self.cleanup(post, &physical_down, &physical_flags)?;
        let borrowed = physical_flags();
        if borrowed & !plan.flags() != 0 || physical_down(plan.key) {
            return Ok(Outcome::Cancelled);
        }
        let cancelled = || cancel() || physical_flags() != borrowed || physical_down(plan.key);
        let mut release_failed = false;
        let result = (|| {
            for &key in &plan.modifiers {
                if cancelled() {
                    return Ok(Outcome::Cancelled);
                }
                if borrowed & modifier(key) != 0 {
                    continue;
                }
                post(key, true, self.flags() | modifier(key) | borrowed)?;
                self.owed.push(key);
            }
            for index in 0..plan.count {
                if cancelled() {
                    return Ok(Outcome::Cancelled);
                }
                post(plan.key, true, self.flags() | borrowed)?;
                self.owed.push(plan.key);
                // Release the tap, retaining modifiers for subsequent counted taps.
                if physical_down(plan.key) {
                    release_failed = true;
                    return Err(msg!(
                        "mac.message.a_physical_destination_key_prevents_release_release_it_and_choose",
                        "A physical destination key prevents release; release it and choose Enable."
                    ));
                }
                if let Err(error) = post(plan.key, false, self.flags() | borrowed) {
                    release_failed = true;
                    return Err(error);
                }
                self.owed.pop();
                if index + 1 < plan.count && !plan.delay.is_zero() {
                    let until = std::time::Instant::now() + plan.delay;
                    while std::time::Instant::now() < until {
                        if cancelled() {
                            return Ok(Outcome::Cancelled);
                        }
                        std::thread::sleep(
                            std::time::Duration::from_millis(2)
                                .min(until.saturating_duration_since(std::time::Instant::now())),
                        );
                    }
                }
            }
            Ok(if cancelled() {
                Outcome::Cancelled
            } else {
                Outcome::Success
            })
        })();
        // A failed release stays owned until an explicit lifecycle retry.
        if release_failed {
            return result;
        }
        self.cleanup(post, &physical_down, &physical_flags)?;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, time::Duration};
    fn plan(modifiers: Vec<u16>, count: u32) -> Plan {
        Plan {
            modifiers,
            key: 123,
            count,
            delay: Duration::ZERO,
        }
    }
    #[test]
    fn counted_selection_holds_modifiers_and_releases_in_reverse_order() {
        let mut events = Vec::new();
        let mut out = Output::default();
        assert_eq!(
            out.execute(
                &plan(vec![58, 60], 2),
                &mut |k, d, f| {
                    events.push((k, d, f));
                    Ok(())
                },
                || false,
                |_| false,
                || 0
            )
            .unwrap(),
            Outcome::Success
        );
        let both = (1 << 19) | (1 << 17);
        assert_eq!(
            events,
            [
                (58, true, 1 << 19),
                (60, true, both),
                (123, true, both),
                (123, false, both),
                (123, true, both),
                (123, false, both),
                (60, false, 1 << 19),
                (58, false, 0)
            ]
        );
        assert!(out.owed.is_empty());
    }
    #[test]
    fn cancellation_after_down_still_cleans_owned_modifiers() {
        let cancelled = Cell::new(false);
        let mut events = Vec::new();
        let result = Output::default()
            .execute(
                &plan(vec![60], 2),
                &mut |k, d, f| {
                    events.push((k, d, f));
                    if k == 123 && d {
                        cancelled.set(true)
                    }
                    Ok(())
                },
                || cancelled.get(),
                |_| false,
                || 0,
            )
            .unwrap();
        assert_eq!(result, Outcome::Cancelled);
        assert_eq!(
            events.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(),
            [(60, true), (123, true), (123, false), (60, false)]
        );
    }
    #[test]
    fn cancellation_before_down_and_physical_conflicts_emit_nothing() {
        for (cancelled, held, flags) in
            [(true, false, 0), (false, true, 0), (false, false, 1 << 20)]
        {
            assert_eq!(
                Output::default()
                    .execute(
                        &plan(vec![], 1),
                        &mut |_, _, _| panic!("post"),
                        || cancelled,
                        |_| held,
                        || flags
                    )
                    .unwrap(),
                Outcome::Cancelled
            );
        }
    }
    #[test]
    fn physical_shift_is_borrowed_and_never_released() {
        let mut events = Vec::new();
        Output::default()
            .execute(
                &plan(vec![60], 2),
                &mut |k, d, f| {
                    events.push((k, d, f));
                    Ok(())
                },
                || false,
                |k| k == 56,
                || 1 << 17,
            )
            .unwrap();
        assert_eq!(
            events,
            [
                (123, true, 1 << 17),
                (123, false, 1 << 17),
                (123, true, 1 << 17),
                (123, false, 1 << 17)
            ]
        );
    }
    #[test]
    fn borrowed_modifier_change_cancels_and_releases_only_owned_keys() {
        let flags = Cell::new(1 << 17);
        let mut events = Vec::new();
        let result = Output::default()
            .execute(
                &plan(vec![58, 60], 2),
                &mut |k, d, f| {
                    events.push((k, d, f));
                    if k == 123 && d {
                        flags.set(0)
                    }
                    Ok(())
                },
                || false,
                |_| false,
                || flags.get(),
            )
            .unwrap();
        assert_eq!(result, Outcome::Cancelled);
        assert_eq!(events.last(), Some(&(58, false, 0)));
        assert!(!events.iter().any(|e| e.0 == 60));
    }
    #[test]
    fn failed_release_keeps_entire_stack_and_blocks_new_down_until_retry() {
        let mut out = Output::default();
        let mut events = Vec::new();
        assert!(
            out.execute(
                &plan(vec![58, 60], 1),
                &mut |k, d, f| {
                    events.push((k, d, f));
                    if d { Ok(()) } else { Err("denied".into()) }
                },
                || false,
                |_| false,
                || 0
            )
            .is_err()
        );
        assert_eq!(out.owed, [58, 60, 123]);
        assert!(
            out.execute(
                &plan(vec![], 1),
                &mut |k, d, _| {
                    assert!(!d);
                    assert_eq!(k, 123);
                    Err("still denied".into())
                },
                || false,
                |_| false,
                || 0
            )
            .is_err()
        );
        let mut released = Vec::new();
        out.cleanup(
            &mut |k, d, _| {
                assert!(!d);
                released.push(k);
                Ok(())
            },
            &|_| false,
            &|| 0,
        )
        .unwrap();
        assert_eq!(released, [123, 60, 58]);
        assert!(out.owed.is_empty());
    }
    #[test]
    fn failed_down_cleans_already_owned_modifiers_without_claiming_failed_key() {
        let mut out = Output::default();
        let mut events = Vec::new();
        assert!(
            out.execute(
                &plan(vec![58, 60], 1),
                &mut |k, d, _| {
                    events.push((k, d));
                    if k == 60 && d {
                        Err("down denied".into())
                    } else {
                        Ok(())
                    }
                },
                || false,
                |_| false,
                || 0
            )
            .is_err()
        );
        assert_eq!(events, [(58, true), (60, true), (58, false)]);
        assert!(out.owed.is_empty());
    }
    #[test]
    fn release_waits_for_visible_physical_key_and_retains_ownership() {
        let mut out = Output {
            owed: vec![60],
            ..Default::default()
        };
        assert!(
            out.cleanup(&mut |_, _, _| panic!("post"), &|k| k == 60, &|| 1 << 17)
                .is_err()
        );
        assert_eq!(out.owed, [60]);
        out.cleanup(
            &mut |k, d, f| {
                assert_eq!((k, d, f), (60, false, 0));
                Ok(())
            },
            &|_| false,
            &|| 0,
        )
        .unwrap();
    }
}

#[cfg(test)]
mod text_tests {
    use super::*;
    use std::cell::Cell;
    #[test]
    fn text_posts_scalar_pairs_and_cancels_with_modifiers_or_focus_change() {
        let mut output = Output::default();
        let mut events = vec![];
        assert_eq!(
            output
                .execute_text(
                    "2026-12-17 午😀",
                    &mut |c, d| {
                        events.push((c, d));
                        Ok(())
                    },
                    || false,
                    || false,
                    || 0
                )
                .unwrap(),
            Outcome::Success
        );
        let reconstructed: String = events
            .chunks(2)
            .map(|pair| {
                assert_eq!(pair[0], (pair[1].0, true));
                assert!(!pair[1].1);
                pair[0].0
            })
            .collect();
        assert_eq!(reconstructed, "2026-12-17 午😀");
        assert!(!output.pending());
        assert_eq!(
            output
                .execute_text(
                    "x",
                    &mut |_, _| panic!("post"),
                    || false,
                    || false,
                    || 1 << 17
                )
                .unwrap(),
            Outcome::Cancelled
        );
        assert_eq!(
            output
                .execute_text("x", &mut |_, _| panic!("post"), || false, || true, || 0)
                .unwrap(),
            Outcome::Cancelled
        );
        let cancelled = Cell::new(false);
        let mut transitions = vec![];
        assert_eq!(
            output
                .execute_text(
                    "ab",
                    &mut |c, d| {
                        transitions.push((c, d));
                        cancelled.set(true);
                        Ok(())
                    },
                    || cancelled.get(),
                    || false,
                    || 0
                )
                .unwrap(),
            Outcome::Cancelled
        );
        assert_eq!(transitions, vec![('a', true), ('a', false)]);
        assert!(!output.pending());
    }
    #[test]
    fn failed_or_physically_blocked_text_release_is_retained_until_retry() {
        for block in [false, true] {
            let mut output = Output::default();
            let held = Cell::new(false);
            assert!(
                output
                    .execute_text(
                        "ab",
                        &mut |_, down| {
                            if down {
                                held.set(block);
                                Ok(())
                            } else {
                                Err("release failed".into())
                            }
                        },
                        || false,
                        || held.get(),
                        || 0
                    )
                    .is_err()
            );
            assert!(output.pending());
            assert!(
                output
                    .execute_text("c", &mut |_, _| panic!("post"), || false, || false, || 0)
                    .is_err()
            );
            let mut releases = vec![];
            output
                .cleanup_text(
                    &mut |c, d| {
                        releases.push((c, d));
                        Ok(())
                    },
                    || false,
                )
                .unwrap();
            assert_eq!(releases, vec![('a', false)]);
            assert!(!output.pending());
        }
    }
}
