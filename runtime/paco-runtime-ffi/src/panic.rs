//! A Paco panic unwinds by returning. Its entry point reports it and records it
//! on the running task, then returns to the compiled code that panicked. Every
//! compiled frame checks after each call whether its task is unwinding, and if
//! so runs the drops it owes and returns, up to the task's entry, which turns
//! the panic into the task's `Err(TaskPanic)`, or to `main`'s, which ends the
//! process with status 101.

use std::ffi::{CStr, c_char};
use std::io::Write;

use crate::helpers::{PacoStr, flush_stdout};

/// Compiled code reads it after every call; see `paco_rt_unwinding`.
pub use paco_runtime::paco_rt_unwinding_count;

/// An entry of the table the compiler writes for each function that can
/// panic. The code has only the entry's address, so it doesn't change when
/// the function moves to other lines.
#[repr(C)]
pub struct PacoLocation {
    /// A NUL-terminated string.
    pub file: *const c_char,
    pub line: u32,
    pub column: u32,
}

/// Where a panic happened: the source position, or null when unknown, and in
/// debug builds the panicking function's frame pointer and address (0
/// otherwise).
struct PanicSite {
    location: *const PacoLocation,
    frame: usize,
    function: usize,
}

fn report(message: &str, site: &PanicSite) {
    flush_stdout();
    // SAFETY: `location` comes from `paco_rt_panic*`, whose callers guarantee
    // that it is null or points to an entry whose `file` is a NUL-terminated
    // string.
    let (file, line, column) = match unsafe { site.location.as_ref() } {
        // SAFETY: as above.
        Some(at) => (unsafe { CStr::from_ptr(at.file) }.to_string_lossy(), at.line, at.column),
        None => ("<unknown>".into(), 0, 0),
    };
    let mut stderr = std::io::stderr().lock();
    let _ = writeln!(stderr, "panic at {file}:{line}:{column}: {message}");
    if site.frame != 0 {
        crate::trace::write(&mut stderr, site.frame, site.function, (&file, line, column));
    }
}

/// Starts unwinding the running task. A panic in a drop run while it already
/// unwinds one ends the process instead.
fn raise(message: String) {
    if !paco_runtime::start_unwinding(message) {
        flush_stdout();
        std::process::exit(101)
    }
}

fn panic_with(message: String, site: PanicSite) {
    report(&message, &site);
    raise(message)
}

/// # Safety
/// `message` must point to a valid string; `location` must be null or point
/// to an entry whose `file` is a NUL-terminated string; `frame` and `function` are 0 or the panicking
/// function's frame pointer and address.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paco_rt_panic(
    message: *const PacoStr,
    location: *const PacoLocation,
    frame: usize,
    function: usize,
) {
    // SAFETY: the caller guarantees `message` points to a valid `PacoStr`.
    let message = String::from_utf8_lossy(unsafe { (*message).bytes() }).into_owned();
    panic_with(message, PanicSite { location, frame, function })
}

/// # Safety
/// As [`paco_rt_panic`], with `message` a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paco_rt_panic_str(
    message: *const c_char,
    location: *const PacoLocation,
    frame: usize,
    function: usize,
) {
    // SAFETY: the caller guarantees `message` is a NUL-terminated string.
    let message = unsafe { CStr::from_ptr(message) }.to_string_lossy().into_owned();
    panic_with(message, PanicSite { location, frame, function })
}

/// # Safety
/// As [`paco_rt_panic`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paco_rt_panic_bounds(
    index: i64,
    len: i64,
    location: *const PacoLocation,
    frame: usize,
    function: usize,
) {
    let message = format!("index {index} out of bounds for length {len}");
    panic_with(message, PanicSite { location, frame, function })
}

/// # Safety
/// As [`paco_rt_panic`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paco_rt_panic_range(
    start: i64,
    end: i64,
    len: i64,
    location: *const PacoLocation,
    frame: usize,
    function: usize,
) {
    let message = format!("range {start}..{end} out of bounds for length {len}");
    panic_with(message, PanicSite { location, frame, function })
}

/// Whether the running task is unwinding a panic, so the compiled frame that
/// asks must run its drops and return. Compiled code asks only when
/// `paco_rt_unwinding_count` isn't zero.
#[unsafe(no_mangle)]
pub extern "C" fn paco_rt_unwinding() -> i32 {
    i32::from(paco_runtime::unwinding())
}

/// Brackets the drops a compiled frame runs on its way out of a panic, which
/// run as ordinary code: a panic among them ends the process.
#[unsafe(no_mangle)]
pub extern "C" fn paco_rt_cleanup_begin() {
    paco_runtime::enter_cleanup();
}

#[unsafe(no_mangle)]
pub extern "C" fn paco_rt_cleanup_end() {
    paco_runtime::leave_cleanup();
}
