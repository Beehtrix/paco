//! `for x in &v` walks a collection without allocating (spec §3, "Iterating
//! with `for`"). Each binary runs with a `malloc` that counts its calls, once
//! per number of walks; the building of the `Vec` is the same in all of them.

use std::path::Path;
use std::process::Command;

const COUNTING_MALLOC: &str = r#"
#include <stddef.h>
#include <stdio.h>
extern void *__libc_malloc(size_t);
extern void *__libc_calloc(size_t, size_t);
extern void *__libc_realloc(void *, size_t);
static unsigned long calls;
static void count(void) { __atomic_add_fetch(&calls, 1, __ATOMIC_RELAXED); }
void *malloc(size_t size) { count(); return __libc_malloc(size); }
void *calloc(size_t n, size_t size) { count(); return __libc_calloc(n, size); }
void *realloc(void *old, size_t size) { count(); return __libc_realloc(old, size); }
__attribute__((destructor)) static void report(void) { dprintf(2, "%lu\n", calls); }
"#;

#[test]
fn a_for_over_a_borrowed_vec_allocates_nothing() {
    if !cfg!(all(target_os = "linux", target_env = "gnu")) {
        eprintln!("skipping: the counting allocator wraps glibc's");
        return;
    }
    let work = crate::scratch::dir("for-allocations");
    let wrapper = work.join("count.c");
    let library = work.join("count.so");
    std::fs::write(&wrapper, COUNTING_MALLOC).unwrap();
    let compiled = Command::new("cc").args(["-shared", "-fPIC", "-o"]).arg(&library).arg(&wrapper).status();
    assert!(compiled.is_ok_and(|status| status.success()), "the counting allocator should build");

    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/bench/for_over_vec.paco");
    let legs: &[(&str, &[&str])] =
        if crate::llvm_backend() { &[("cranelift", &[]), ("llvm", &["--release"])] } else { &[("cranelift", &[])] };
    for &(leg, flags) in legs {
        let input = work.join(format!("{leg}.paco"));
        std::fs::copy(&source, &input).unwrap();
        let build = Command::new(env!("CARGO_BIN_EXE_paco"))
            .args(["build", "--link", "dynamic"])
            .args(flags)
            .arg(&input)
            .env("PACO_SYSTEM_ALLOC", "1")
            .output()
            .unwrap();
        assert!(build.status.success(), "{leg}: {}", String::from_utf8_lossy(&build.stderr));
        let allocations = |walks: &str| -> u64 {
            let run = Command::new(input.with_extension("")).arg(walks).env("LD_PRELOAD", &library).output().unwrap();
            assert!(run.status.success(), "{leg}: {}", String::from_utf8_lossy(&run.stderr));
            String::from_utf8_lossy(&run.stderr).trim().parse().expect("the allocation count")
        };
        let once = allocations("1");
        assert!(once >= 100_000, "{leg}: building the strings allocates, so the counter should see it: {once}");
        assert_eq!(allocations("5"), once, "{leg}: four more walks of 100 000 strings allocated");
    }
}
