//! Opt-in raw event history. This observer owns no keyboard or command lifecycle.
use std::collections::VecDeque;
pub const LIMIT: usize = 1000;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: u32,
    pub code: u16,
    pub flags: u64,
    pub own: bool,
}
pub struct Snapshot {
    pub revision: u64,
    pub enabled: bool,
    pub events: Vec<Event>,
}
#[derive(Default)]
pub struct History {
    enabled: bool,
    revision: u64,
    events: VecDeque<Event>,
}
impl History {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn enable(&mut self, enabled: bool) {
        if self.enabled != enabled {
            self.enabled = enabled;
            self.revision = self.revision.wrapping_add(1);
        }
    }
    pub fn record(&mut self, event: Event) {
        if !self.enabled {
            return;
        }
        if self.events.len() == LIMIT {
            self.events.pop_front();
        }
        self.events.push_back(event);
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn clear(&mut self) {
        self.events.clear();
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn snapshot(&self, previous: Option<u64>) -> Option<Snapshot> {
        (previous != Some(self.revision)).then(|| Snapshot {
            revision: self.revision,
            enabled: self.enabled,
            events: self.events.iter().copied().collect(),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn event(code: u16) -> Event {
        Event {
            kind: 10,
            code,
            flags: 0,
            own: false,
        }
    }
    #[test]
    fn opt_in_bounds_clear_and_disabled_retention() {
        let mut history = History::default();
        history.record(event(1));
        assert!(history.snapshot(None).unwrap().events.is_empty());
        history.enable(true);
        for code in 0..1100 {
            history.record(event(code));
        }
        let snapshot = history.snapshot(None).unwrap();
        assert_eq!(snapshot.events.len(), LIMIT);
        assert_eq!(snapshot.events[0].code, 100);
        assert_eq!(snapshot.events.last().unwrap().code, 1099);
        assert!(history.snapshot(Some(snapshot.revision)).is_none());
        history.enable(false);
        history.record(event(9999));
        assert_eq!(history.snapshot(None).unwrap().events, snapshot.events);
        history.clear();
        let snapshot = history.snapshot(None).unwrap();
        assert!(!snapshot.enabled && snapshot.events.is_empty());
        history.enable(true);
        history.clear();
        history.record(event(7));
        assert_eq!(history.snapshot(None).unwrap().events, [event(7)]);
    }
}
