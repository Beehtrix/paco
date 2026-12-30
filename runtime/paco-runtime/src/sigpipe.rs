//! Writing to a pipe nobody reads without being ended by `SIGPIPE`.
//!
//! The signal keeps its default action for the process: `print` relies on it,
//! and a child process would inherit a change. `EPIPE` raises it on the thread
//! that writes, so blocking it there and consuming it is enough.

/// Runs `write` with this thread's `SIGPIPE` held back, and drops the one it
/// raises.
#[cfg(unix)]
pub fn without_sigpipe<T>(write: impl FnOnce() -> std::io::Result<T>) -> std::io::Result<T> {
    use std::mem::MaybeUninit;
    use std::ptr::null_mut;

    let mut pipe = MaybeUninit::<libc::sigset_t>::uninit();
    let mut before = MaybeUninit::<libc::sigset_t>::uninit();
    // SAFETY: `sigemptyset` initializes `pipe`, `pthread_sigmask` initializes
    // `before`, and both are only read after that.
    let already_pending = unsafe {
        libc::sigemptyset(pipe.as_mut_ptr());
        libc::sigaddset(pipe.as_mut_ptr(), libc::SIGPIPE);
        libc::pthread_sigmask(libc::SIG_BLOCK, pipe.as_ptr(), before.as_mut_ptr());
        sigpipe_is_pending()
    };
    let result = write();
    let broken = result.as_ref().is_err_and(|error| error.raw_os_error() == Some(libc::EPIPE));
    // SAFETY: both sets were initialized above. `sigwait` returns at once: it
    // is only called when a `SIGPIPE` is pending, and this thread blocks it.
    unsafe {
        if broken && !already_pending && sigpipe_is_pending() {
            let mut signal = 0;
            libc::sigwait(pipe.as_ptr(), &mut signal);
        }
        libc::pthread_sigmask(libc::SIG_SETMASK, before.as_ptr(), null_mut());
    }
    result
}

#[cfg(unix)]
fn sigpipe_is_pending() -> bool {
    let mut pending = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
    // SAFETY: `sigpending` initializes `pending` before it is read.
    unsafe {
        libc::sigpending(pending.as_mut_ptr());
        libc::sigismember(pending.as_ptr(), libc::SIGPIPE) == 1
    }
}

#[cfg(not(unix))]
pub fn without_sigpipe<T>(write: impl FnOnce() -> std::io::Result<T>) -> std::io::Result<T> {
    write()
}
