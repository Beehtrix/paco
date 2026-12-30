//! What `stdlib::fs`'s intrinsics do with links, permissions and names that
//! a Paco program can't set up by itself.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use paco_runtime_ffi::*;

struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("paco-fs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory can be created");
        Self(dir)
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type OnPath = unsafe extern "C" fn(*const PacoStr, *mut c_void) -> i32;

/// The value `intrinsic` gives for `path`, or its error code.
///
/// # Safety
/// `intrinsic` must write a `T` for a result that is `Ok`.
unsafe fn call<T>(intrinsic: OnPath, path: &Path) -> Result<T, i64> {
    let path = path.to_str().expect("scratch paths are UTF-8");
    let path = PacoStr { ptr: path.as_ptr(), len: path.len() as i64 };
    let mut out = [0u64; 4];
    assert!(size_of::<T>() <= size_of_val(&out));
    let out = out.as_mut_ptr();
    // SAFETY: `path` describes a live string, and `out` has room for a `T` or
    // an error code; the caller guarantees which one the status announces.
    unsafe {
        if intrinsic(&path, out.cast()) == 1 { Ok(out.cast::<T>().read()) } else { Err(out.cast::<i64>().read()) }
    }
}

#[cfg(unix)]
#[test]
fn removing_a_tree_leaves_what_its_links_point_to() {
    let scratch = ScratchDir::new("links");
    let kept = scratch.0.join("kept");
    let tree = scratch.0.join("tree");
    std::fs::create_dir(&kept).unwrap();
    std::fs::write(kept.join("file"), "x").unwrap();
    std::fs::create_dir(&tree).unwrap();
    std::os::unix::fs::symlink(&kept, tree.join("link")).unwrap();
    std::os::unix::fs::symlink(&kept, scratch.0.join("direct")).unwrap();
    // SAFETY: `Ok(())` carries no value.
    unsafe {
        assert_eq!(call::<()>(paco_rt_fs_remove_dir_all, &tree), Ok(()));
        assert_eq!(call::<()>(paco_rt_fs_remove_dir_all, &scratch.0.join("direct")), Ok(()));
    }
    assert!(!tree.exists());
    assert!(!scratch.0.join("direct").exists());
    assert!(kept.join("file").exists());
}

#[cfg(unix)]
#[test]
fn metadata_follows_links_and_knows_what_is_neither_file_nor_directory() {
    let scratch = ScratchDir::new("metadata");
    let link = scratch.0.join("link");
    std::fs::write(scratch.0.join("file"), "12345").unwrap();
    std::os::unix::fs::symlink("file", &link).unwrap();
    // SAFETY: `metadata` writes an `(i64, i64, u64)`.
    unsafe {
        let [kind, len, modified] = call::<[u64; 3]>(paco_rt_fs_metadata, &link).unwrap();
        assert_eq!((kind, len), (1, 5));
        assert!(modified > 0);
        assert_eq!(call::<[u64; 3]>(paco_rt_fs_metadata, &scratch.0).unwrap()[0], 2);
        assert_eq!(call::<[u64; 3]>(paco_rt_fs_metadata, Path::new("/dev/null")).unwrap()[0], 0);
    }
}

#[cfg(unix)]
#[test]
fn only_those_who_can_read_a_file_may_run_it() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = ScratchDir::new("executable");
    let file = scratch.0.join("file");
    std::fs::write(&file, "").unwrap();
    for (before, after) in [(0o644, 0o755), (0o600, 0o700), (0o640, 0o750)] {
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(before)).unwrap();
        // SAFETY: `Ok(())` carries no value.
        assert_eq!(unsafe { call::<()>(paco_rt_fs_set_executable, &file) }, Ok(()));
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, after);
    }
}

// macOS refuses to create such a name.
#[cfg(target_os = "linux")]
#[test]
fn listing_a_name_that_is_not_utf8_is_an_error() {
    use std::os::unix::ffi::OsStrExt;
    let scratch = ScratchDir::new("names");
    std::fs::write(scratch.0.join(std::ffi::OsStr::from_bytes(b"\xff")), "").unwrap();
    // SAFETY: the call fails, so there is no value to read.
    let code = unsafe { call::<()>(paco_rt_fs_list, &scratch.0) }.unwrap_err();
    assert_eq!(code, -2, "INVALID_UTF8");
}

#[cfg(windows)]
#[test]
fn a_canonical_path_has_no_verbatim_prefix() {
    let scratch = ScratchDir::new("canonical");
    // SAFETY: `canonical` writes an owned string, freed below.
    unsafe {
        let found = call::<PacoStr>(paco_rt_fs_canonical, &scratch.0).unwrap();
        let text = std::str::from_utf8(std::slice::from_raw_parts(found.ptr, found.len as usize)).unwrap().to_string();
        paco_free(found.ptr.cast_mut().cast());
        assert!(!text.starts_with(r"\\?\"), "{text}");
        assert!(Path::new(&text).is_dir(), "{text}");
    }
}
