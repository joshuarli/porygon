//! The ordered events of the current battle, for any number of readers.

use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::time::Duration;

use crate::contract::Envelope;
use crate::contract::ServerEvent;

const POISONED: &str = "no reader or writer panics while holding the feed";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    pub battle: String,
    /// The number of events already read.
    pub read: usize,
}

#[derive(Clone, Debug)]
pub struct Batch {
    pub envelopes: Vec<Arc<Envelope>>,
    pub position: Position,
    /// No event will ever follow.
    pub closed: bool,
}

#[derive(Debug)]
pub struct Feed {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Debug)]
struct State {
    battle: String,
    events: Vec<Arc<Envelope>>,
    closed: bool,
}

impl Feed {
    pub fn new(battle: String) -> Self {
        Self {
            state: Mutex::new(State { battle, events: Vec::new(), closed: false }),
            changed: Condvar::new(),
        }
    }

    /// Drops the current battle's events and starts `battle`.
    pub fn switch_to(&self, battle: String) {
        let mut state = self.lock();
        state.battle = battle;
        state.events.clear();
        drop(state);
        self.changed.notify_all();
    }

    /// Releases every waiting reader.
    pub fn close(&self) {
        self.lock().closed = true;
        self.changed.notify_all();
    }

    /// Adds an event, unless `battle` is no longer the current one.
    pub fn publish(&self, battle: &str, event: ServerEvent) {
        let mut state = self.lock();
        if state.battle != battle {
            return;
        }
        let sequence = u32::try_from(state.events.len()).expect("a battle has far fewer than 2^32 events");
        state.events.push(Arc::new(Envelope { battle: battle.to_owned(), sequence, event }));
        drop(state);
        self.changed.notify_all();
    }

    /// The events after `position`, or the whole current battle when `position` belongs to another
    /// one. Waits up to `timeout` for the first event.
    pub fn read(&self, position: Option<&Position>, timeout: Duration) -> Batch {
        let skip = |state: &State| match position {
            Some(position) if position.battle == state.battle => position.read.min(state.events.len()),
            _ => 0,
        };
        let (state, _) = self
            .changed
            .wait_timeout_while(self.lock(), timeout, |state| {
                !state.closed && skip(state) == state.events.len()
            })
            .expect(POISONED);
        Batch {
            envelopes: state.events[skip(&state)..].to_vec(),
            position: Position { battle: state.battle.clone(), read: state.events.len() },
            closed: state.closed,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect(POISONED)
    }
}
