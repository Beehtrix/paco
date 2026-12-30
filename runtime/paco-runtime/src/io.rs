use std::collections::{BTreeMap, HashMap};
use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use polling::{Event, Events, Poller};

use crate::scheduler::SchedulerShared;
use crate::sync::Notify;

/// A timer's place in the driver's queue: the deadline, then the order of
/// creation, which tells apart timers with the same deadline.
pub(crate) type TimerKey = (Instant, usize);

/// A socket or file the OS poller can watch.
#[cfg(unix)]
pub trait Source: std::os::fd::AsRawFd + std::os::fd::AsFd {}
#[cfg(unix)]
impl<T: std::os::fd::AsRawFd + std::os::fd::AsFd> Source for T {}

/// A socket the OS poller can watch.
#[cfg(windows)]
pub trait Source: std::os::windows::io::AsRawSocket + std::os::windows::io::AsSocket {}
#[cfg(windows)]
impl<T: std::os::windows::io::AsRawSocket + std::os::windows::io::AsSocket> Source for T {}

/// Which readiness event `wait_fd` suspends for.
#[cfg(unix)]
#[derive(Clone, Copy)]
pub enum Interest {
    Readable,
    Writable,
}

pub(crate) struct IoDriver {
    poller: Poller,
    waiters: Mutex<HashMap<usize, Notify>>,
    timers: Mutex<BTreeMap<TimerKey, Notify>>,
    next_key: AtomicUsize,
    shutdown: AtomicBool,
}

impl IoDriver {
    pub(crate) fn start() -> Arc<Self> {
        let driver = Arc::new(Self {
            poller: Poller::new().expect("failed to create OS I/O poller"),
            waiters: Mutex::new(HashMap::new()),
            timers: Mutex::new(BTreeMap::new()),
            next_key: AtomicUsize::new(0),
            shutdown: AtomicBool::new(false),
        });
        let background = driver.clone();
        std::thread::spawn(move || poll_loop(background));
        driver
    }

    pub(crate) fn shutdown(&self) {
        self.shutdown.store(true, Ordering::Release);
        let _ = self.poller.notify();
    }

    pub(crate) fn wait_readable(&self, source: &impl Source, scheduler: &Arc<SchedulerShared>) -> io::Result<()> {
        self.wait_for(source, Event::readable, scheduler)
    }

    pub(crate) fn wait_writable(&self, source: &impl Source, scheduler: &Arc<SchedulerShared>) -> io::Result<()> {
        self.wait_for(source, Event::writable, scheduler)
    }

    fn wait_for(
        &self,
        source: &impl Source,
        event_for: fn(usize) -> Event,
        scheduler: &Arc<SchedulerShared>,
    ) -> io::Result<()> {
        let key = self.next_key.fetch_add(1, Ordering::AcqRel);
        let notify = Notify::current(scheduler);
        self.waiters.lock().expect("I/O waiter lock is never held across a panic").insert(key, notify.clone());
        // SAFETY: `add` requires `source` to be deleted from the poller before
        // it is dropped. It is borrowed for this whole call, and the `delete`
        // below runs before the call returns; if `add` fails, nothing was
        // registered.
        unsafe { self.poller.add(source, event_for(key))? };
        notify.park();
        let _ = self.poller.delete(source);
        Ok(())
    }

    /// Suspends the caller until `deadline`, without blocking its worker.
    pub(crate) fn sleep_until(&self, deadline: Instant, scheduler: &Arc<SchedulerShared>) {
        let notify = Notify::current(scheduler);
        self.add_timer(deadline, notify.clone());
        notify.park();
    }

    /// Notifies `notify` once `deadline` has passed, unless the timer is
    /// cancelled first.
    pub(crate) fn add_timer(&self, deadline: Instant, notify: Notify) -> TimerKey {
        let key = (deadline, self.next_key.fetch_add(1, Ordering::AcqRel));
        self.timers.lock().expect("timer lock is never held across a panic").insert(key, notify);
        // The poll loop may already be waiting on a later deadline (or
        // none); wake it so it recomputes its timeout against this one.
        let _ = self.poller.notify();
        key
    }

    /// Removes a timer. Once this returns, the timer has either notified
    /// already or never will.
    pub(crate) fn cancel_timer(&self, key: &TimerKey) {
        self.timers.lock().expect("timer lock is never held across a panic").remove(key);
    }

    /// Wakes and removes every timer whose deadline has passed.
    fn fire_expired_timers(&self) {
        let now = Instant::now();
        let mut timers = self.timers.lock().expect("timer lock is never held across a panic");
        while let Some(timer) = timers.first_entry().filter(|timer| timer.key().0 <= now) {
            timer.remove().notify();
        }
    }

    /// The next timer's deadline, if any, for the poll loop's timeout.
    fn next_deadline(&self) -> Option<Instant> {
        self.timers.lock().expect("timer lock is never held across a panic").first_key_value().map(|(key, _)| key.0)
    }
}

fn poll_loop(driver: Arc<IoDriver>) {
    let mut events = Events::new();
    loop {
        if driver.shutdown.load(Ordering::Acquire) {
            return;
        }
        events.clear();
        let wait_result = match driver.next_deadline() {
            Some(deadline) => driver.poller.wait_deadline(&mut events, deadline),
            None => driver.poller.wait(&mut events, None),
        };
        if wait_result.is_err() {
            continue;
        }
        for event in events.iter() {
            if let Some(notify) =
                driver.waiters.lock().expect("I/O waiter lock is never held across a panic").remove(&event.key)
            {
                notify.notify();
            }
        }
        driver.fire_expired_timers();
    }
}
