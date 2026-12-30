use object::{Object, ObjectSection, SectionKind};

use crate::scratch::write_temp_paco;

/// The bytes of code in a program whose `many` has `lines` lines that can each
/// exit, each with one more string to drop than the line before.
fn code_size(lines: usize, flags: &[&str]) -> u64 {
    let body: String = (0..lines).map(|index| format!("    let x{index} = step(n)?;\n")).collect();
    let source = format!(
        "fn step(n: i64) -> Result<string, string> {{\n    if n < 0 {{ return Err(\"negative\"); }}\n    Ok(\"step\")\n}}\n\n\
         fn many(n: i64) -> Result<string, string> {{\n{body}    Ok(x0)\n}}\n\n\
         fn main() {{\n    match many(1) {{\n        Ok(text) => print(text),\n        Err(e) => print(e),\n    }}\n}}\n"
    );
    let input = write_temp_paco("code-size", &source);
    let build = std::process::Command::new(env!("CARGO_BIN_EXE_paco"))
        .arg("build")
        .args(flags)
        .arg(&*input)
        .output()
        .expect("paco binary should run");
    assert!(build.status.success(), "{flags:?}: {}", String::from_utf8_lossy(&build.stderr));
    let data = std::fs::read(input.with_extension(std::env::consts::EXE_EXTENSION)).expect("the build left a binary");
    let binary = object::File::parse(&*data).expect("the binary should parse");
    binary.sections().filter(|section| section.kind() == SectionKind::Text).map(|section| section.size()).sum()
}

/// Going from 80 to 160 lines adds twice the code that going from 40 to 80
/// does. It would add four times as much if each exit repeated its drops.
#[test]
fn code_grows_in_proportion_to_the_lines_that_can_exit() {
    for &backend in crate::backends() {
        for flags in [&["--backend", backend][..], &["--release", "--backend", backend]] {
            let [short, middle, long] = [40, 80, 160].map(|lines| code_size(lines, flags));
            let (first, second) = (middle - short, long - middle);
            assert!(second < first * 3, "{flags:?}: 40 more lines add {first} bytes, the next 80 add {second}");
        }
    }
}
