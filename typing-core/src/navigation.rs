//! Explicit portable navigation intent; legacy chords remain literal.
use crate::{Chord, Key, Modifiers};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Navigation {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    PageUp,
    PageDown,
}
impl Navigation {
    pub fn token(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Up => "up",
            Self::Down => "down",
            Self::WordLeft => "word_left",
            Self::WordRight => "word_right",
            Self::LineStart => "line_start",
            Self::LineEnd => "line_end",
            Self::PageUp => "page_up",
            Self::PageDown => "page_down",
        }
    }
    pub(crate) fn parse(text: &str) -> Option<(Self, bool)> {
        let (name, select) = if let Some(name) = text.strip_prefix("move_") {
            (name, false)
        } else {
            (text.strip_prefix("select_")?, true)
        };
        let movement = match name {
            "left" => Self::Left,
            "right" => Self::Right,
            "up" => Self::Up,
            "down" => Self::Down,
            "word_left" => Self::WordLeft,
            "word_right" => Self::WordRight,
            "line_start" => Self::LineStart,
            "line_end" => Self::LineEnd,
            "page_up" => Self::PageUp,
            "page_down" => Self::PageDown,
            _ => return None,
        };
        Some((movement, select))
    }
    /// Default key action keeps Windows hosts compatible with explicit navigation.
    pub(crate) fn windows_chord(self) -> Chord {
        let key = match self {
            Self::Left | Self::WordLeft => Key::LEFT,
            Self::Right | Self::WordRight => Key::RIGHT,
            Self::Up => Key::UP,
            Self::Down => Key::DOWN,
            Self::LineStart => Key::HOME,
            Self::LineEnd => Key::END,
            Self::PageUp => Key::PAGE_UP,
            Self::PageDown => Key::PAGE_DOWN,
        };
        Chord {
            key,
            modifiers: if matches!(self, Self::WordLeft | Self::WordRight) {
                Modifiers::CONTROL
            } else {
                Modifiers::default()
            },
        }
    }
    pub(crate) fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Up => Self::Down,
            Self::Down => Self::Up,
            Self::WordLeft => Self::WordRight,
            Self::WordRight => Self::WordLeft,
            Self::PageUp => Self::PageDown,
            Self::PageDown => Self::PageUp,
            Self::LineStart => Self::LineEnd,
            Self::LineEnd => Self::LineStart,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NavigationAction {
    pub movement: Navigation,
    pub select: bool,
}
