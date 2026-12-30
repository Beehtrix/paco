//! The intrinsics behind `stdlib::env` and `stdlib::path`: the process's
//! environment, and paths taken apart by the rules of the target.

use std::ffi::{OsStr, c_void};
use std::io;
use std::path::{Path, PathBuf};

use crate::fs::{paco_strings, without_verbatim_prefix};
use crate::helpers::PacoStr;
use crate::net::{finish, paco_bytes};
use crate::os_error::{INVALID_UTF8, code_of};

/// Writes `text` as the payload of an `Option<string>` and returns 1, or
/// returns 0 for `None`.
///
/// # Safety
/// `out` must point to the payload of a writable `Option<string>`.
unsafe fn some_text(text: Option<&str>, out: *mut PacoStr) -> i32 {
    let Some(text) = text else { return 0 };
    // SAFETY: the caller guarantees `out` has room for a string.
    unsafe { out.write(paco_bytes(text.as_bytes())) };
    1
}

/// The text of a valid `string`.
///
/// # Safety
/// `text` must point to a valid `PacoStr` that outlives the result.
unsafe fn str_at<'a>(text: *const PacoStr) -> &'a str {
    // SAFETY: the caller guarantees `text` points to a valid `PacoStr`; every
    // Paco string is UTF-8.
    std::str::from_utf8(unsafe { (*text).bytes() }).unwrap_or_default()
}

/// The environment variable `name`, or 0 when it isn't set or isn't UTF-8.
///
/// # Safety
/// `name` must point to a valid `PacoStr`, and `out` to the payload of a
/// writable `Option<string>`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paco_rt_env_var(name: *const PacoStr, out: *mut PacoStr) -> i32 {
    // SAFETY: the caller upholds the contracts of `str_at` and `some_text`.
    unsafe { some_text(std::env::var(str_at(name)).ok().as_deref(), out) }
}

/// # Safety
/// `out` must point to the payload of a writable `Result<string, i64>`.
unsafe fn finish_path(path: io::Result<PathBuf>, out: *mut c_void) -> i32 {
    let text = path.map_err(|error| code_of(&error)).and_then(|path| {
        let path = without_verbatim_prefix(path);
        path.to_str().map(|path| paco_bytes(path.as_bytes())).ok_or(INVALID_UTF8)
    });
    // SAFETY: the caller guarantees `out` is the payload of a writable result.
    unsafe { finish(text, out) }
}

/// # Safety
/// `out` must point to the payload of a writable `Result<string, i64>`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paco_rt_env_current_dir(out: *mut c_void) -> i32 {
    // SAFETY: the caller upholds `finish_path`'s contract.
    unsafe { finish_path(std::env::current_dir(), out) }
}

/// The path of the running program, with symbolic links resolved.
///
/// # Safety
/// `out` must point to the payload of a writable `Result<string, i64>`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paco_rt_env_current_exe(out: *mut c_void) -> i32 {
    // SAFETY: the caller upholds `finish_path`'s contract.
    unsafe { finish_path(std::env::current_exe().and_then(std::fs::canonicalize), out) }
}

/// # Safety
/// `out` must point to writable memory for a string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paco_rt_env_os(out: *mut PacoStr) {
    // SAFETY: the caller guarantees `out` has room for a string.
    unsafe { out.write(paco_bytes(std::env::consts::OS.as_bytes())) };
}

/// # Safety
/// `out` must point to writable memory for a string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paco_rt_env_arch(out: *mut PacoStr) {
    // SAFETY: the caller guarantees `out` has room for a string.
    unsafe { out.write(paco_bytes(std::env::consts::ARCH.as_bytes())) };
}

fn join(a: &str, b: &str) -> String {
    // `Path::join` gives an empty path a separator it doesn't need.
    if a.is_empty() || b.is_empty() {
        return format!("{a}{b}");
    }
    Path::new(a).join(b).to_string_lossy().into_owned()
}

/// # Safety
/// `a` and `b` must point to valid `PacoStr`s, and `out` to writable memory
/// for a string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paco_rt_path_join(a: *const PacoStr, b: *const PacoStr, out: *mut PacoStr) {
    // SAFETY: the caller guarantees `a` and `b` are valid and `out` has room
    // for a string.
    unsafe { out.write(paco_bytes(join(str_at(a), str_at(b)).as_bytes())) };
}

/// # Safety
/// `path` must point to a valid `PacoStr`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paco_rt_path_is_absolute(path: *const PacoStr) -> i8 {
    // SAFETY: the caller guarantees `path` points to a valid `PacoStr`.
    i8::from(Path::new(unsafe { str_at(path) }).is_absolute())
}

/// The part of `path` that `stdlib::path` numbers `which`: 0 the parent, 1
/// the last name, 2 that name without its extension, 3 the extension.
fn part(path: &str, which: i64) -> Option<&str> {
    let path = Path::new(path);
    let name = path.file_name()?;
    let part = match which {
        0 => path.parent().map(Path::as_os_str).filter(|parent| !parent.is_empty()).unwrap_or(OsStr::new(".")),
        1 => name,
        2 => path.file_stem()?,
        _ => path.extension()?,
    };
    part.to_str()
}

/// # Safety
/// `path` must point to a valid `PacoStr`, and `out` to the payload of a
/// writable `Option<string>`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paco_rt_path_part(path: *const PacoStr, which: i64, out: *mut PacoStr) -> i32 {
    // SAFETY: the caller upholds the contracts of `str_at` and `some_text`.
    unsafe { some_text(part(str_at(path), which), out) }
}

fn split_list(value: &str) -> Vec<String> {
    if value.is_empty() {
        return Vec::new();
    }
    std::env::split_paths(value).map(|path| path.to_string_lossy().into_owned()).collect()
}

/// The paths in a list such as `PATH`, as an owned `[]string`.
///
/// # Safety
/// `value` must point to a valid `PacoStr`, and `out` to writable memory for
/// a `[]string`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paco_rt_path_split_list(value: *const PacoStr, out: *mut PacoStr) {
    // SAFETY: the caller guarantees `value` is valid and `out` has room for a
    // `[]string` descriptor.
    unsafe { out.write(paco_strings(&split_list(str_at(value)))) };
}
