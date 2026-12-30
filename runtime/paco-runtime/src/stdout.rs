//! The program's buffered stdout. It is written out whenever the runtime is
//! about to wait (see [`flush_before_wait`]), so output never sits in the
//! buffer while the program waits, and a busy loop still prints in batches.
//!
//! `print` and `io::write` share the buffer but not what a closed pipe does.
//! `print` has no way to report it, so on Unix it ends the program with
//! `SIGPIPE`, like any filter in a pipeline. `io::write` and `io::flush` return
//! the error, so [`without_sigpipe`] keeps the signal from ending it.

use std::io::{BufWriter, Stdout, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

use crate::sigpipe::without_sigpipe;

const STDOUT_FD: i32 = 1;

struct Output {
    buffer: BufWriter<Stdout>,
    /// Whether the buffer holds output of `print`.
    printed: bool,
}

static STDOUT: LazyLock<Mutex<Output>> =
    LazyLock::new(|| Mutex::new(Output { buffer: BufWriter::new(std::io::stdout()), printed: false }));

/// Set by every write and cleared, under the lock, by every flush, so a wait
/// with nothing printed costs one atomic load instead of a global lock.
static PENDING: AtomicBool = AtomicBool::new(false);

fn lock() -> MutexGuard<'static, Output> {
    STDOUT.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Buffers `bytes` and a newline as one line of output.
pub fn write_line(bytes: &[u8]) {
    let mut out = lock();
    out.printed = true;
    PENDING.store(true, Ordering::Relaxed);
    let _ = out.buffer.write_all(bytes);
    let _ = out.buffer.write_all(b"\n");
}

/// Buffers `bytes` as they are. An error is that of writing out what the
/// buffer held, which is then dropped so that it is reported once.
pub fn write_stdout(bytes: &[u8]) -> std::io::Result<()> {
    let mut out = lock();
    PENDING.store(true, Ordering::Relaxed);
    if bytes.len() < out.buffer.capacity() - out.buffer.buffer().len() {
        return out.buffer.write_all(bytes);
    }
    let result = without_sigpipe(STDOUT_FD, || out.buffer.write_all(bytes));
    if result.is_err() {
        out.discard();
    } else {
        out.printed = false;
    }
    result
}

/// Writes out everything buffered so far, reporting an error as
/// [`write_stdout`] does.
pub fn try_flush_stdout() -> std::io::Result<()> {
    let mut out = lock();
    let result = without_sigpipe(STDOUT_FD, || out.buffer.flush());
    if result.is_err() {
        out.discard();
    } else {
        out.emptied();
    }
    result
}

/// Writes out everything buffered so far. A concurrent flush holds the lock
/// until its write is done, so this returns only once the output is out.
/// What cannot be written stays, for the next [`write_stdout`] or
/// [`try_flush_stdout`] to report.
pub fn flush_stdout() {
    let mut out = lock();
    if !PENDING.load(Ordering::Relaxed) {
        return;
    }
    let result = if out.printed { out.buffer.flush() } else { without_sigpipe(STDOUT_FD, || out.buffer.flush()) };
    if result.is_ok() {
        out.emptied();
    }
}

impl Output {
    fn emptied(&mut self) {
        self.printed = false;
        PENDING.store(false, Ordering::Relaxed);
    }

    fn discard(&mut self) {
        // `into_parts` gives the buffer up without the flush of a drop.
        let _ = std::mem::replace(&mut self.buffer, BufWriter::new(std::io::stdout())).into_parts();
        self.emptied();
    }
}

/// Called before a task or a thread suspends and when a worker runs out of tasks.
pub(crate) fn flush_before_wait() {
    if PENDING.load(Ordering::Relaxed) {
        flush_stdout();
    }
}
