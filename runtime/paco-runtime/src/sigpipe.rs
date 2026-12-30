//! Writing to a pipe nobody reads without being ended by `SIGPIPE`.
//!
//! The signal keeps its default action for the process: `print` relies on it,
//! and a child process would inherit a change.

/// Runs `write`, which writes to `fd`, with this thread's `SIGPIPE` held back,
/// and drops the one it raises.
#[cfg(all(unix, not(target_vendor = "apple")))]
pub fn without_sigpipe<T>(_fd: i32, write: impl FnOnce() -> std::io::Result<T>) -> std::io::Result<T> {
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

#[cfg(all(unix, not(target_vendor = "apple")))]
fn sigpipe_is_pending() -> bool {
    let mut pending = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
    // SAFETY: `sigpending` initializes `pending` before it is read.
    unsafe {
        libc::sigpending(pending.as_mut_ptr());
        libc::sigismember(pending.as_ptr(), libc::SIGPIPE) == 1
    }
}

/// Runs `write`, which writes to `fd`, with `fd` marked not to raise `SIGPIPE`.
/// macOS sends the signal to the process, not to the thread that wrote, so
/// blocking it on this thread would leave it to another one.
#[cfg(target_vendor = "apple")]
pub fn without_sigpipe<T>(fd: i32, write: impl FnOnce() -> std::io::Result<T>) -> std::io::Result<T> {
    /// From `<sys/fcntl.h>`; the `libc` crate has no constants for them.
    const F_SETNOSIGPIPE: libc::c_int = 73;
    const F_GETNOSIGPIPE: libc::c_int = 74;
    /// Stdout and stderr can be the same open file, which holds the mark.
    static MARK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    let _marked = MARK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // SAFETY: the calls read and change only a flag of `fd`, and fail on one
    // that is not open.
    let before = unsafe {
        let before = libc::fcntl(fd, F_GETNOSIGPIPE);
        libc::fcntl(fd, F_SETNOSIGPIPE, 1);
        before
    };
    let result = write();
    if before == 0 {
        // SAFETY: as above.
        unsafe { libc::fcntl(fd, F_SETNOSIGPIPE, 0) };
    }
    result
}

#[cfg(not(unix))]
pub fn without_sigpipe<T>(_fd: i32, write: impl FnOnce() -> std::io::Result<T>) -> std::io::Result<T> {
    write()
}
