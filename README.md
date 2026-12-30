<p align="center">
  <a href="https://pacolang.org/"><img src="docs/assets/pacolang.svg" alt="Pacolang" width="180"></a>
</p>

<p align="center">
  <strong>Paco is a general-purpose language that compiles to a single native binary.</strong>
</p>

<p align="center">
  <a href="#get-started">Get started</a> ·
  <a href="https://pacolang.org/">Website</a> ·
  <a href="https://pacolang.org/docs/">Docs</a> ·
  <a href="https://github.com/pacolang/examples">Examples</a> ·
  <a href="docs/design/spec.md">Language spec</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

<p align="center"><strong>English</strong> · <a href="README.pt-BR.md">Português</a> · <a href="README.es.md">Español</a></p>

https://github.com/user-attachments/assets/0223c01c-d31e-4775-989f-f757ada706f9

Build a command-line tool, a concurrent service or an AI system in Paco. Ownership and borrowing keep track of memory without a garbage collector. Lightweight tasks communicate over typed channels.

> Paco is in beta. The language and standard library are still evolving.

## Get started

[Download Paco](https://pacolang.org/#install) for your platform. Check the archive against `SHA256SUMS`, extract it and add its `bin` directory to your `PATH`. Keep the rest of the directory together.

<details>
<summary>Platform requirements and release archives</summary>

| Platform | Archive suffix | Requirements |
| --- | --- | --- |
| Linux x86-64 | `x86_64-unknown-linux-gnu.tar.gz` | glibc 2.34+ |
| Linux Arm64 | `aarch64-unknown-linux-gnu.tar.gz` | glibc 2.34+ |
| macOS Apple silicon | `aarch64-apple-darwin.tar.gz` | Xcode Command Line Tools |
| macOS Intel | `x86_64-apple-darwin.tar.gz` | macOS 11+, Xcode Command Line Tools |
| Windows x86-64 | `x86_64-pc-windows-msvc.zip` | Visual Studio Build Tools with Desktop development with C++ and the Windows SDK |

The Linux distribution includes the linker and runtimes for both architectures. On x86-64, use `paco build --target aarch64-unknown-linux` to build for Arm64.

[All releases and checksums](https://github.com/pacolang/paco/releases)

</details>

```sh
paco new hello
cd hello
paco run
```

You should see `Hello, world!`. The project contains a module definition in `paco.mod` and your first program in `main.paco`.

## Where did the 14 come from?

In the video, four tasks send back the squares of 0, 1, 2 and 3. Replace `hello/main.paco` with the program below.

```paco
module hello;

fn work(id: i64, tx: Arc<Sender<i64>>) {
    let _ = tx.get().send(id * id);
}

fn main() {
    let (tx, rx) = channel<i64>(capacity: 4);
    let tx = Arc::new(tx);
    for id in 0..4 {
        spawn work(id, tx.clone());
    }
    let mut sum = 0;
    for _ in 0..4 {
        sum += rx.recv().unwrap_or(0);
    }
    print(sum);
}
```

Run `paco run` again inside `hello`. The messages can arrive in any order. The sum is always `0 + 1 + 4 + 9 = 14`.

`spawn` starts each task. `tx.clone()` gives it a shared handle to the sender, and `rx.recv()` waits for the next result.

<details>
<summary>Try the shape mismatch from the video</summary>

Save this as `shape.paco` outside the `hello` directory. The two numbers in `Grid` are part of its type.

```paco
module shape;

struct Grid<const R: i64, const C: i64> {
    data: Vec<f32>,
}

fn project(x: &Grid<768, 3072>) -> i64 {
    x.data.len()
}

fn main() {
    let x = Grid<512, 3072> { data: Vec::new() };
    print(project(&x));
}
```

`paco check shape.paco` catches the mismatch before the program runs.

```text
error[PACO-E0336] shape.paco:13:11: shape mismatch: dimension 0 expected `768`, found `512` (expected `&Grid<768, 3072>`, found `&Grid<512, 3072>`)
```

Change `Grid<512, 3072>` in `main` to `Grid<768, 3072>` and check again. Run `paco explain PACO-E0336` for the full diagnostic.

</details>

## From source to binary

| Command | What it does |
| --- | --- |
| `paco check main.paco` | Check types and borrowing without building a binary |
| `paco fmt --write main.paco` | Format the file in place |
| `paco test` | Run the project’s tests |
| `paco run` | Build with Cranelift and run the cached executable |
| `paco build --release` | Build an optimized native executable with LLVM in the official distribution |

<details>
<summary>Build the compiler from source</summary>

Install [rustup](https://rustup.rs/) and a C toolchain. The repository [pins the Rust version](rust-toolchain.toml). For a Cranelift-only build, run these commands.

```sh
git clone https://github.com/pacolang/paco.git
cd paco
cargo build --release --manifest-path compiler/Cargo.toml -p paco-driver --no-default-features
```

Add `compiler/target/release` to `PATH` and keep `paco` and `paco-compile` together. For the optimizing backend, install [LLVM 18.1](compiler/paco-codegen-llvm/README.md) and omit `--no-default-features`. The [distribution script](scripts/dist.sh) assembles a release archive’s directory layout.

</details>

## Explore Paco

- [Run a small HTTP server](https://github.com/pacolang/examples/blob/main/http-server/main.paco) that starts a task for each connection.
- [Follow a tensor through matrix multiplication](tests/conformance/numerics/tensor_matmul/input.paco) with a dynamic batch size and fixed feature dimensions.
- [Compute a constant at compile time](tests/conformance/comptime/constant_every_command/input.paco) using the same function you can call at runtime.

## Contributing

The [compiler](compiler/) and [runtime](runtime/) are written in Rust. The [standard library](stdlib/) is written in Paco. See the [compiler architecture](docs/compiler/architecture.md), [ecosystem](docs/ecosystem.md) and [roadmap](docs/implementation/requirements.md).

Start with an [issue](https://github.com/pacolang/paco/issues). Read [AGENTS.md](AGENTS.md), branch from `main` as `<type>/<issue>` and use [Conventional Commits](https://www.conventionalcommits.org/). Link the issue in your pull request.

For language or ecosystem changes, start with a “Design change” issue. Longer proposals belong in [pacolang/rfcs](https://github.com/pacolang/rfcs).

## License

Paco is licensed under [Apache 2.0](LICENSE). You choose the license for programs you build with Paco.
