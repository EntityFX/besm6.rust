//! Discrete-event hardware timeline with cancellable events.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

use crate::error::CoreError;
use crate::timing::time::{HardwareDuration, HardwareInstant};

static NEXT_TIMELINE_ID: AtomicU64 = AtomicU64::new(1);

/// Token identifying a scheduled hardware event and its owner timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HardwareEventToken {
    owner_id: u64,
    pub id: u64,
}

impl HardwareEventToken {
    pub(crate) const fn new(owner_id: u64, id: u64) -> Self {
        Self { owner_id, id }
    }

    fn belongs_to(self, owner_id: u64) -> bool {
        self.owner_id == owner_id
    }
}

/// Error wrapping a failing timeline callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareCallbackException {
    pub time: HardwareInstant,
    pub token: HardwareEventToken,
    pub cause: String,
}

impl HardwareCallbackException {
    pub fn new(time: HardwareInstant, token: HardwareEventToken, cause: impl Into<String>) -> Self {
        Self {
            time,
            token,
            cause: cause.into(),
        }
    }
}

impl fmt::Display for HardwareCallbackException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Hardware callback {} failed at {} ns ({}).",
            self.token.id, self.time.nanoseconds, self.cause
        )
    }
}

impl std::error::Error for HardwareCallbackException {}

struct ScheduledEvent {
    time: u64,
    id: u64,
    callback: Box<dyn FnMut()>,
}

impl PartialEq for ScheduledEvent {
    fn eq(&self, other: &Self) -> bool {
        self.time == other.time && self.id == other.id
    }
}

impl Eq for ScheduledEvent {}

impl PartialOrd for ScheduledEvent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ScheduledEvent {
    fn cmp(&self, other: &Self) -> Ordering {
        // Reverse order: BinaryHeap is a max-heap, we want earliest time/id.
        other
            .time
            .cmp(&self.time)
            .then_with(|| other.id.cmp(&self.id))
    }
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "callback panicked".to_string()
    }
}

/// Deterministic hardware event queue ordered by time, then registration id.
pub struct HardwareTimeline {
    queue: BinaryHeap<ScheduledEvent>,
    active: HashSet<u64>,
    cancelled: HashSet<u64>,
    next_id: u64,
    advancing: bool,
    now: HardwareInstant,
    owner_id: u64,
}

impl Default for HardwareTimeline {
    fn default() -> Self {
        Self::new()
    }
}

impl HardwareTimeline {
    pub fn new() -> Self {
        Self::with_initial_time(HardwareInstant::default())
    }

    pub fn with_initial_time(initial_time: HardwareInstant) -> Self {
        Self {
            queue: BinaryHeap::new(),
            active: HashSet::new(),
            cancelled: HashSet::new(),
            next_id: 1,
            advancing: false,
            now: initial_time,
            owner_id: NEXT_TIMELINE_ID.fetch_add(1, AtomicOrdering::Relaxed),
        }
    }

    #[inline]
    pub const fn now(&self) -> HardwareInstant {
        self.now
    }

    pub fn schedule<F: FnMut() + 'static>(
        &mut self,
        delay: HardwareDuration,
        callback: F,
    ) -> Result<HardwareEventToken, CoreError> {
        let time = self
            .now
            .checked_add(delay)
            .ok_or_else(|| CoreError::invalid_operation("Hardware time overflow."))?;
        self.schedule_at(time, callback)
    }

    pub fn schedule_at<F: FnMut() + 'static>(
        &mut self,
        time: HardwareInstant,
        callback: F,
    ) -> Result<HardwareEventToken, CoreError> {
        if time.nanoseconds < self.now.nanoseconds {
            return Err(CoreError::invalid_argument(
                "Cannot schedule in the past.",
            ));
        }
        let id = self.next_id;
        self.next_id = id
            .checked_add(1)
            .ok_or_else(|| CoreError::invalid_operation("Hardware event id overflow."))?;
        self.queue.push(ScheduledEvent {
            time: time.nanoseconds,
            id,
            callback: Box::new(callback),
        });
        self.active.insert(id);
        Ok(HardwareEventToken::new(self.owner_id, id))
    }

    pub fn cancel(&mut self, token: HardwareEventToken) -> bool {
        if !token.belongs_to(self.owner_id) || !self.active.remove(&token.id) {
            return false;
        }
        self.cancelled.insert(token.id);
        self.remove_cancelled_heads();
        true
    }

    fn remove_cancelled_heads(&mut self) {
        while !self.queue.is_empty() && !self.cancelled.is_empty() {
            let root_id = self.queue.peek().expect("queue non-empty").id;
            if self.cancelled.remove(&root_id) {
                self.queue.pop();
            } else {
                break;
            }
        }
    }

    pub fn advance_to(&mut self, time: HardwareInstant) -> Result<(), CoreError> {
        if self.advancing {
            return Err(CoreError::invalid_operation(
                "Nested hardware-time advancement is not allowed.",
            ));
        }
        if time.nanoseconds < self.now.nanoseconds {
            return Err(CoreError::invalid_argument(
                "Hardware time cannot move backward.",
            ));
        }

        self.remove_cancelled_heads();
        let next_time = self.queue.peek().map(|e| e.time);
        if next_time.map_or(true, |t| t > time.nanoseconds) {
            self.now = time;
            return Ok(());
        }

        self.advancing = true;
        let result = self.advance_loop(time);
        self.advancing = false;
        result
    }

    fn advance_loop(&mut self, time: HardwareInstant) -> Result<(), CoreError> {
        loop {
            self.remove_cancelled_heads();
            let root_time = match self.queue.peek() {
                Some(event) => event.time,
                None => break,
            };
            if root_time > time.nanoseconds {
                break;
            }

            let mut event = self.queue.pop().expect("queue non-empty");
            self.active.remove(&event.id);
            self.remove_cancelled_heads();
            let event_time = HardwareInstant::new(event.time);
            self.now = event_time;
            let token = HardwareEventToken::new(self.owner_id, event.id);

            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                (event.callback)();
            }));
            if let Err(payload) = outcome {
                return Err(CoreError::HardwareCallback(HardwareCallbackException::new(
                    event_time,
                    token,
                    panic_message(payload),
                )));
            }
        }
        self.now = time;
        Ok(())
    }
}
