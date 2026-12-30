use std::sync::Arc;
use std::thread::Thread;
use std::time::Duration;

use crate::scheduler::SchedulerShared;
use crate::task::{self, Waker};

#[derive(Clone)]
pub(crate) enum Notify {
    Task(Waker),
    Thread(Thread),
}

impl Notify {
    pub(crate) fn current(scheduler: &Arc<SchedulerShared>) -> Self {
        match task::new_waker_for_current(scheduler) {
            Some(waker) => Notify::Task(waker),
            None => Notify::Thread(std::thread::current()),
        }
    }

    pub(crate) fn notify(&self) {
        match self {
            Notify::Task(waker) => waker.wake(),
            Notify::Thread(thread) => thread.unpark(),
        }
    }

    pub(crate) fn park(&self) {
        crate::stdout::flush_before_wait();
        match self {
            Notify::Task(_) => task::suspend_current(),
            Notify::Thread(_) => std::thread::park(),
        }
    }

    /// Whether both wake the same wait.
    pub(crate) fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Notify::Task(left), Notify::Task(right)) => left.same(right),
            (Notify::Thread(left), Notify::Thread(right)) => left.id() == right.id(),
            _ => false,
        }
    }

    /// Ends a wait whose every registration has been taken back. A wakeup that
    /// `park` did not consume is taken here, or it would end the caller's
    /// next, unrelated wait.
    pub(crate) fn finish(&self, parked: bool) {
        match self {
            Notify::Task(waker) => {
                if !parked && waker.fired() {
                    task::suspend_current();
                }
            }
            Notify::Thread(_) => std::thread::park_timeout(Duration::ZERO),
        }
    }
}
