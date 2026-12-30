use std::{
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

const RUNS: usize = 10;

fn paco() -> PathBuf {
    std::env::var_os("PACO_BIN").map_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_paco")), PathBuf::from)
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples[samples.len() / 2]
}

fn timed(command: &mut Command) -> Duration {
    let start = Instant::now();
    let output = command.output().expect("command should start");
    let elapsed = start.elapsed();
    assert!(output.status.success(), "{command:?} failed: {}", String::from_utf8_lossy(&output.stderr));
    elapsed
}

fn run_cmd(file: &Path, cache: &Path) -> Command {
    let mut command = Command::new(paco());
    command.arg("run").arg(file).env("PACO_CACHE", cache);
    command
}

pub struct Latency {
    pub hit: Duration,
    pub miss: Duration,
    pub build: Duration,
    pub binary: Duration,
}

pub fn measure() -> Latency {
    let dir = tempfile::tempdir().expect("temp dir should be creatable");
    let file = dir.path().join("main.paco");
    std::fs::write(&file, "fn main() {\n    print(\"Hello, world!\");\n}\n").expect("test source should be writable");
    let cache = dir.path().join("cache");

    let miss = median(
        (0..RUNS)
            .map(|_| {
                let _ = std::fs::remove_dir_all(&cache);
                timed(&mut run_cmd(&file, &cache))
            })
            .collect(),
    );
    timed(&mut run_cmd(&file, &cache));
    let hit = median((0..RUNS).map(|_| timed(&mut run_cmd(&file, &cache))).collect());
    let build = median((0..RUNS).map(|_| timed(Command::new(paco()).arg("build").arg(&file))).collect());
    let binary = median(
        (0..RUNS).map(|_| timed(&mut Command::new(file.with_extension(std::env::consts::EXE_EXTENSION)))).collect(),
    );
    Latency { hit, miss, build, binary }
}

#[test]
#[ignore = "timing on the reference machine; run with --ignored and PACO_BIN=target/release/paco"]
fn run_latency() {
    let Latency { hit, miss, build, binary } = measure();
    println!("paco run (hit): {hit:?}\npaco run (miss): {miss:?}\npaco build: {build:?}\nbinary: {binary:?}");
    assert!(
        hit <= binary + Duration::from_millis(10),
        "a cache hit costs {hit:?} against {binary:?} for the binary alone"
    );
    assert!(miss <= Duration::from_millis(150), "a hello-world miss takes {miss:?}");
}

/// A program of `modules` modules that `main` imports and that don't import
/// each other.
fn independent_modules(dir: &Path, modules: usize) -> PathBuf {
    let mut main = String::new();
    let mut body = String::new();
    for i in 0..modules {
        let functions: String = (0..8)
            .map(|f| {
                format!(
                    "pub fn work{i}_{f}(limit: i64) -> i64 {{\n    let mut total = {f};\n    for n in 0..limit {{\n        \
                     if n % 2 == 0 {{\n            total = total + n;\n        }} else {{\n            \
                     total = total - 1;\n        }}\n    }}\n    total\n}}\n\n"
                )
            })
            .collect();
        std::fs::write(dir.join(format!("m{i}.paco")), format!("use stdlib::string;\n\n{functions}"))
            .expect("test source should be writable");
        main.push_str(&format!("use m{i};\n"));
        body.push_str(&format!("    print(m{i}::work{i}_0(3));\n"));
    }
    let file = dir.join("main.paco");
    std::fs::write(&file, format!("{main}\nfn main() {{\n{body}}}\n")).expect("test source should be writable");
    file
}

/// Twice the modules take at most three times as long to check: 4.7 times
/// when every module was checked against all the others.
#[test]
#[ignore = "timing; run with --ignored and PACO_BIN=target/release/paco"]
fn check_time_does_not_grow_with_the_square_of_the_modules() {
    let time = |modules| {
        let dir = tempfile::tempdir().expect("temp dir should be creatable");
        let file = independent_modules(dir.path(), modules);
        median((0..5).map(|_| timed(Command::new(paco()).arg("check").arg(&file))).collect())
    };
    let (hundred, two_hundred) = (time(100), time(200));
    println!("paco check: 100 modules {hundred:?}, 200 modules {two_hundred:?}");
    assert!(two_hundred <= hundred * 3, "100 modules take {hundred:?} and 200 take {two_hundred:?}");
}
