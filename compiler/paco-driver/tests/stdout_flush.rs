use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use clap::Parser;
use paco_driver::{Cli, run};

/// `tx` is used after `recv`, so it stays open and `main` blocks for good.
const SOURCE: &str = r#"
fn main() {
    let (tx, rx) = channel<i64>(capacity: 1);
    print("ready");
    let received = rx.recv();
    tx.close();
}
"#;

/// A program that prints and then waits has its output on the pipe while it
/// waits: the runtime flushes stdout before blocking, not only when `main`
/// returns (#188).
#[test]
fn a_program_blocked_on_a_channel_has_already_written_its_output() {
    let dir = tempfile::tempdir().expect("temp dir should be creatable");
    let file = dir.path().join("main.paco");
    std::fs::write(&file, SOURCE).expect("test source should be writable");
    run(Cli::try_parse_from(["paco", "build", file.to_str().unwrap()]).unwrap()).unwrap();

    let mut child = Command::new(file.with_extension(std::env::consts::EXE_EXTENSION))
        .stdout(Stdio::piped())
        .spawn()
        .expect("compiled binary should start");
    let stdout = child.stdout.take().expect("stdout is piped");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(stdout).read_line(&mut line);
        let _ = tx.send(line);
    });
    let line = rx.recv_timeout(Duration::from_secs(10));
    let still_running = child.try_wait().expect("child status should be readable").is_none();
    child.kill().expect("child should be killable");
    let _ = child.wait();

    assert_eq!(line.as_deref(), Ok("ready\n"));
    assert!(still_running, "the program should still be blocked on its channel");
}

/// Runs `source`, built by each backend, with stdin and stdout piped.
fn on_each_backend(source: &str, check: impl Fn(&str, std::process::Child)) {
    let legs: &[(&str, &[&str])] =
        if crate::llvm_backend() { &[("cranelift", &[]), ("llvm", &["--release"])] } else { &[("cranelift", &[])] };
    for &(leg, flags) in legs {
        let file = crate::scratch::write_temp_paco("io-write", source);
        let path = file.to_str().expect("the scratch path is UTF-8");
        let args = ["paco", "build"].iter().chain(flags).copied().chain([path]);
        run(Cli::try_parse_from(args).expect("the arguments are valid")).expect("the program should build");
        let child = Command::new(file.with_extension(std::env::consts::EXE_EXTENSION))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("compiled binary should start");
        check(leg, child);
    }
}

#[test]
fn write_bytes_writes_bytes_that_are_not_utf8() {
    let source = r#"
use stdlib::io;

fn main() {
    let mut bytes: []u8 = slice_of_zeros<u8>(3);
    bytes[0] = 255;
    bytes[1] = 254;
    io::write_bytes(&bytes).unwrap();
}
"#;
    on_each_backend(source, |leg, child| {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{leg}: {output:?}");
        assert_eq!(output.stdout, [0xFF, 0xFE, 0x00], "{leg}");
    });
}

/// The error comes back both from `flush` and from the `write` that fills the
/// buffer, and what is left in the buffer at the end is no reason to fail.
#[test]
fn write_to_a_closed_pipe_is_an_error() {
    let source = r#"
use stdlib::io;

fn show(result: Result<(), io::IoError>) {
    match result {
        Ok(_) => io::print_err("ok"),
        Err(e) => match e.kind {
            io::ErrorKind::BrokenPipe => io::print_err("broken pipe"),
            _ => io::print_err(e.message),
        },
    }
}

fn main() {
    let _ = io::read_line();
    show(io::write(&"a"));
    show(io::flush());
    loop {
        let result = io::write(&"0123456789");
        match &result {
            Ok(_) => {}
            Err(_) => {
                show(result);
                break;
            }
        }
    }
    show(io::write(&"left in the buffer"));
}
"#;
    on_each_backend(source, |leg, mut child| {
        drop(child.stdout.take());
        drop(child.stdin.take());
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{leg}: {output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stderr), "ok\nbroken pipe\nbroken pipe\nok\n", "{leg}");
    });
}

/// `print` has no way to report a closed pipe, so it ends the program, which
/// is how `yes | head` stops. `io::write` before it does not change that.
#[cfg(unix)]
#[test]
fn print_to_a_closed_pipe_still_ends_the_program() {
    use std::os::unix::process::ExitStatusExt;

    let source = r#"
use stdlib::io;

fn main() {
    let _ = io::read_line();
    let _ = io::write(&"a");
    let _ = io::flush();
    loop {
        print("y");
    }
}
"#;
    on_each_backend(source, |leg, mut child| {
        drop(child.stdout.take());
        drop(child.stdin.take());
        let status = child.wait().unwrap();
        assert_eq!(status.signal(), Some(13), "{leg}: {status}");
    });
}
