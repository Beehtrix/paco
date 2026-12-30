use std::any::Any;
use std::sync::{Arc, Mutex};

use crate::scheduler::{Runtime, SchedulerShared};
use crate::sync::Notify;

#[derive(Debug)]
pub struct TaskPanic {
    pub message: String,
}

impl TaskPanic {
    pub(crate) fn from_payload(payload: Box<dyn Any + Send>) -> Self {
        let message = if let Some(s) = payload.downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = payload.downcast_ref::<String>() {
            s.clone()
        } else {
            "task panicked".to_string()
        };
        Self { message }
    }
}

pub(crate) struct Slot<T> {
    value: Option<Result<T, TaskPanic>>,
    /// Whether a joiner may take `value`.
    finished: bool,
    waiters: Vec<Notify>,
}

pub(crate) fn new_slot<T>() -> Arc<Mutex<Slot<T>>> {
    Arc::new(Mutex::new(Slot { value: None, finished: false, waiters: Vec::new() }))
}

/// Runs a task's or job's body to its result, which is the panic its compiled
/// code unwound out of, if any, else its Rust panic or value. The tapes of a
/// gradient it unwound out of are released first, before a joiner can look.
pub(crate) fn run_body<T>(f: impl FnOnce() -> T) -> Result<T, TaskPanic> {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(TaskPanic::from_payload);
    crate::locals::release_recording();
    match crate::locals::take_unwinding() {
        Some(message) => Err(TaskPanic { message }),
        None => result,
    }
}

/// What is left to do once a task's body has returned and its stack is gone.
///
/// A joiner woken from the task's own stack could end the program while that
/// stack still held references of the task.
pub(crate) trait Finish: Send + Sync {
    fn finish(&self);
}

impl<T: Send> Finish for Mutex<Slot<T>> {
    /// Lets the joiners see the result.
    fn finish(&self) {
        let waiters = {
            let mut guard = self.lock().expect("join slot lock is never held across a panic");
            guard.finished = true;
            std::mem::take(&mut guard.waiters)
        };
        for waiter in waiters {
            waiter.notify();
        }
    }
}

/// Stores the result, which joiners see after [`Finish::finish`].
pub(crate) fn store<T>(slot: &Mutex<Slot<T>>, result: Result<T, TaskPanic>) {
    slot.lock().expect("join slot lock is never held across a panic").value = Some(result);
}

pub struct JoinHandle<T> {
    slot: Arc<Mutex<Slot<T>>>,
    scheduler: Arc<SchedulerShared>,
}

impl<T> JoinHandle<T> {
    pub(crate) fn from_parts(slot: Arc<Mutex<Slot<T>>>, scheduler: Arc<SchedulerShared>) -> Self {
        Self { slot, scheduler }
    }
}

impl<T: Send + 'static> JoinHandle<T> {
    pub fn join(&self) -> Result<T, TaskPanic> {
        loop {
            let notify = Notify::current(&self.scheduler);
            {
                let mut slot = self.slot.lock().expect("join slot lock is never held across a panic");
                if slot.finished
                    && let Some(result) = slot.value.take()
                {
                    return result;
                }
                slot.waiters.push(notify.clone());
            }
            notify.park();
        }
    }
}

pub fn spawn<T, F>(runtime: &Runtime, f: F) -> JoinHandle<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let slot = new_slot();
    let body_slot = slot.clone();
    runtime.spawn_raw(move || store(&body_slot, run_body(f)), slot.clone());
    JoinHandle::from_parts(slot, runtime.shared().clone())
}
