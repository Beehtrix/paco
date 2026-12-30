# Paco — agent context
 
**Read this file every time you touch Paco code in this repo.**
 
When the real code diverges from this file, the code wins, and this file
should be updated.
 
## 1. Required reading
 
Before generating, editing, or reviewing any `.paco` file:
 
1. Read `docs/design/spec.md` (what the language is).
2. Read `context.md`. It has two tables: "Settled" (each decision, the spec
   section that states it, and the RFC or issue that records it) and "Open"
   (each question and its issue). Do not reopen a settled decision without
   justification, and do not settle an open one silently.
3. Scan the module you'll modify for existing conventions, then match them.
   The compiler lives in `compiler/` (Rust), the runtime in `runtime/` (Rust),
   and the standard library in `stdlib/` (Paco). `tests/conformance/` holds
   the compiler's own test fixtures; runnable example programs live in the
   separate [`pacolang/examples`](https://github.com/pacolang/examples)
   repository.
This is not optional. Paco has its own idioms — guessing leads to code that
doesn't compile or that contradicts the design.
 
## 2. Language quick-reference
 
- **What Paco is for**: general-purpose programming — services, CLIs, games,
  critical flows, compilers and AI systems on one foundation, in one binary.
  **No Python interop**: the boundary is the C ABI. When two designs conflict,
  memory safety and the single binary come first; then the one a reader can check
  locally, then the simpler one to use, then the faster one (spec §0).
- **Modules**: a directory is a module. Every file starts with `module <name>`
  matching the directory, then `use` imports, then items — in that order, always.
  Imports bind whole modules (`use stdlib::io` → `io::read_file(...)`); there is no
  selective or wildcard import, and call sites stay qualified. In a project
  (a directory with `paco.mod` saying `module = "hello"`), the root module is
  every file next to `paco.mod` and `use hello/util` loads `util/`; a lone file's
  `use geo;` loads the sibling `geo.paco`.
- **Visibility**: private by default, `pub` exports. `pub` on a `struct`/`enum`
  exports the type only — fields, methods and associated consts each need their
  own `pub`. Enum variants are exported with the enum. Paco does **not** use
  Go's capitalisation rule.
- **Constants**: `const NAME: Type = expr` — the annotation is mandatory and the
  initialiser must be compile-time evaluable. There is **no mutable global
  state**: no `static`, no `static mut`, no module-level `var`. Shared mutable
  state is `Arc<Mutex<T>>`.
- **Numeric types**: `i8..i64`, `u8..u64`, `f16`, `bf16`, `f32`,
  `f64`, `f8e4m3`, `f8e5m2`. There is no `int`, `uint` or `byte`; an
  unsuffixed integer literal with no expected type is `i64`. `f16`/`bf16` do arithmetic; **FP8 does not** — it is
  storage only, so widen with `as` to compute. **No implicit conversion between
  float types in either direction** — even widening needs an explicit `as`.
  A numeric *literal* is not a typed value: it takes the type its context
  expects (`x + 1` with `x: i32`, `take(4)`, `v.push(1)` on a `Vec<u8>`) and is
  `i64`/`f64` with none; one that doesn't fit is `PACO-E0329`. `as` never
  panics: integers truncate or extend, float to integer saturates and maps NaN
  to 0; only a `u8` converts to `char`. `%` on floats is C `fmod`.
- **Sequences**: `[T; N]` is `N` elements inline (`[1, 2, 3]`, `[0.0; 16]`, whose
  value must be `Copy`); `N` is a literal, a `const` or a const parameter. `[]T`
  is an owned heap buffer of fixed length, `Vec<T>` the growable one. Take
  `&[]T` or `&mut []T` in a function that only reads or changes elements: `&a`
  coerces to it from an array. An array literal never becomes a `Vec` or a `[]T`.
- **FFI**: `extern "C" { fn ...; }` declares foreign functions, all implicitly
  `unsafe fn`. Call them inside `unsafe { }`, which is an expression block. Raw
  pointers `*const T` / `*mut T` are FFI-only — never an escape hatch for
  ordinary code. Structs and
  enums shared with C need `#[repr(C)]` (or an integer `#[repr]` on an enum
  without payloads, whose variants may then have values: `Red = 4`); structs
  cross by pointer, never by value. Export with `pub extern "C" fn`.
  `#[repr(align(N))]` raises an alignment and `#[repr(packed)]` removes a
  struct's padding; both combine with `C`. `size_of<T>()`, `align_of<T>()` and
  `offset_of<T>(field)` are `i64` constants: never hard-code a size.
- **Prelude**: `Option`/`Result` and their variants, `Range`/`RangeInclusive`,
  the operator traits (`Add`, `Display`, `Iter`, `FromIter`, `Index`, `From`...),
  `Vec`/`Map`/`Set`/`StringBuf`,
  `Box`/`Rc`/`Arc`/`Cell`/`RefCell`/`Mutex`/`RwLock`, `channel`/`Sender`/`Receiver`/
  `spawn_blocking`/`TaskPanic`, `print`/`panic` and `size_of`/`align_of`/`offset_of`
  are in scope without import.
  Everything else is imported — including `Duration` (`stdlib::time`), `stdlib::io`
  (text), `stdlib::fs` (bytes, directories, metadata), `stdlib::process`
  (run a program: `process::Command`), `stdlib::env` (arguments, variables),
  `stdlib::path` (`path::join(&dir, &name)`, never `dir + "/" + name`) and
  `stdlib::math`. Full table in spec §13
  ([RFC 0013, the prelude](https://github.com/pacolang/rfcs/blob/main/text/0013-prelude.md)).
- **Integer overflow**: checked in debug, **wrapping** in release
  ([RFC 0006, integer overflow](https://github.com/pacolang/rfcs/blob/main/text/0006-integer-overflow.md)).
  Write `wrapping_add`, `saturating_add`, `checked_add` or `overflowing_add`
  when the behaviour matters — the default is the hardware's, not a promise.
- **Errors as values**: `Result<T, E>` and `Option<T>`. No exceptions, no `null`.
  Propagate with the postfix `?`. `panic` is only for unrecoverable bugs, never
  control flow. Combinators take a closure as a plain `fn` parameter:
  `unwrap_or`, `unwrap_or_else`, `map`, `and_then` on both; `ok_or`/`ok_or_else`
  on `Option`; `map_err`, `ok` on `Result`.
- **Memory**: ownership + move by default. Borrows `&` (shared/immutable) and
  `&mut` (mutable); aliasing rule: N `&` XOR one `&mut`, per place: `self.a` and
  `self.b` can be used together, but `self.method()` uses all of `self` and
  `v[i]` all of `v`. Lifetimes are inferred —
  only annotate `'a` when the compiler asks. No hidden clones: moving a
  non-`Copy` value out of `*r`, `r.field`, `v[i]` or a capture is `PACO-E0504`;
  borrow it or write `.clone()`. `Box<T>` owns one value on the heap: use it for a
  type that contains itself (`Add(Box<Expr>, Box<Expr>)`). `&b` is accepted where a
  `&T` is expected, and `*b` moves the value out. Escape hatch: `Rc<T>` / `Arc<T>`
  using `Cell`, `RefCell`, `Mutex`, or `RwLock` for interior mutability. Methods
  and fields see through `Rc`/`Arc` (`names.len()`, `user.name`). `Cell` holds a
  `Copy` value; the others lend theirs to a closure, `c.read(|v| v.len())` and
  `c.update(|v| v.push(x))`, and nothing borrowed leaves it.
  Deterministic cleanup (RAII) at scope exit.
- **Blocking calls**: a foreign call occupies its OS thread. Wrap it in
  `spawn_blocking(move || ...)`, which runs it off the worker pool and returns the
  same handle `spawn` does
  ([RFC 0019, blocking calls](https://github.com/pacolang/rfcs/blob/main/text/0019-blocking-calls.md)).
- **Concurrency**: lightweight M:N tasks via `spawn f(args)`. No `async`/`await` —
  the runtime suspends on I/O automatically. `spawn` returns a handle;
  `h.join() -> Result` recovers the value or the task's isolated panic (a panic
  in a task does NOT bring down the process). Channels: `channel<T>(capacity: n)`,
  `tx.send(x)?`, `rx.recv()`, `tx.close()`, and `select { ... }` (with optional `default =>`).
  A read-modify-write on shared state is `m.update(|v| *v += 1)`, which holds
  the lock across the closure; `read` then `set` is two critical sections and
  loses updates. Don't block inside `read` or `update`, and don't use the same
  `Mutex` or `RwLock` in its own closure: the lock spins (spec §3).
- **Synchronous generators**: `iter fn name() -> T { ... yield x ... }`. Pulled by
  the consumer (`for x in name()`), with no task cost. `yield` only appears here.
- **Iterators**: every type with `next` has `map`, `filter`, `take`, `skip`,
  `enumerate`, `zip`, `chain` (lazy, no allocation) and `collect<Vec<T>>()`, `fold`,
  `count`, `last`, `nth`, `find`, `position`, `any`, `all`, `min`, `max`.
  `v.iter()` yields `&T`, so `filter` and `find` see `&&T`: fields and methods work
  (`|u| u.admin`), a comparison needs `**x`. Return an adaptor with a `move` closure.
- **Methods**: defined **inside** the `struct`/`enum` block. Receivers:
  `&self` (reads — the common case), `&mut self` (mutates), `self` (consumes —
  rare). To extend a type defined in another module, use a separate
  `methods T { ... }` block; those methods can be called but never satisfy a
  trait. **No inheritance** — compose with traits and structs.
- **Traits + dyn**: **implicit** satisfaction, checked **statically**: a type
  satisfies a trait when its own methods have the trait's full signatures. A
  trait with type parameters (`From<T>`, `Index<Idx>`) or with no required method
  takes a block, `methods AppError: From<IoError> { fn from(e: IoError) -> AppError
  { ... } }`, in the module of the type or of the trait. Use `&dyn Trait`
  or `&mut dyn Trait` for dynamic dispatch (vtable, visible cost): a `&T` coerces
  to one when `T` has the trait's methods with the trait's signatures. To own the
  value use `Box<dyn Trait>`, `Rc<dyn Trait>` or `Arc<dyn Trait>`, which a `Box<T>`,
  `Rc<T>` or `Arc<T>` coerces to: `Vec<Box<dyn Shape>>`. The value then holds no
  borrow, and behind `Box` and `Arc` it must be task-safe.
- **Generics**: `fn f<T>(v: T)`, bounds via `T: Trait`. Monomorphized (zero cost).
- **Metaprogramming**: `comptime` (compile-time execution, type introspection,
  code generation) + special traits (`Add`, `Index`, `Display`, `Iter`...).
  Derives via attribute: `#[derive(Display, Clone, Eq, Ord, Hash, Default)]`;
  there is no `Debug`, `Display` shows the fields. On a generic
  type, each type parameter is bounded by the derived trait. A `Map` key or a
  `Set` element needs `Eq` and `Hash`; a tuple has both when its elements do.
- **Tests**: `#[test]`, `#[bench]`, `#[should_panic]` above the function, in a
  `_test.paco` file. A benchmark takes the `Bencher` the attribute brings into
  scope: `#[bench] fn bench_parse(b: &mut Bencher) { b.iter(|| parse(input)) }`.
  A `#[test] #[should_panic]` function passes only if it panics. In a project a
  test is compiled with its whole module, private items included. Assertions come
  from `use stdlib::test;`: `test::assert_eq(add(2, 3), 5)`.
- **Strings**: always valid UTF-8. The escapes are `\n \t \r \0 \\ \" \u{e9}` (`\'` in a
  `char`); any other is `PACO-E0105`. `s.len()` counts **bytes**; `s.chars()`
  iterates characters; `s.bytes()` iterates bytes. Byte slicing validates
  character boundaries. `==` on strings compares by **value** (contents), not by
  pointer; `<`/`>` order them byte by byte. `a + b` on two strings is a new
  string; neither operand is moved. `s.clone()` is an independent copy.
  `Map::get`/`contains_key` and `Set::contains` borrow the key: `m.get(&k)`.
  With `use stdlib::string;`: `split(&sep)`, `lines()`, `trim()`,
  `contains`/`starts_with`/`ends_with`, `find(&needle)` (a byte offset),
  `to_lower`/`to_upper` (ASCII only), `parse_int()`, `parse_uint()`,
  `parse_int_radix(16)`, `parse_uint_radix(16)` and `parse_float()` (all
  return `Option`).
- **Iterating**: `for x in &c` binds `&T`, `for x in &mut c` binds `&mut T`, and
  `for x in c` binds `T` and consumes `c`. `get`, `first` and `last` return a
  borrow (`Option<&T>`); read a `Copy` element with `*x`.
- **Doc comments**: `///` above the declaration; examples in fenced ```paco blocks.
## 3. Project commands
 
```
paco new <name>             create <name>/ with paco.mod and main.paco
paco run [file] [-- args]   build (cached) + run; same binary as `paco build`
paco build                  build (dev backend) -> single binary
paco build --release        build (optimizing backend)
paco build --target=<triple>  cross-compilation
paco check <file>           parse + types + borrow check, no codegen
paco test [path]            run #[test] functions
paco test --bench [path]    run #[bench] functions instead, one at a time
paco fmt <file> [--write]   canonical formatter (non-negotiable)
paco clean [file]           wipe build artifacts
paco clean --cache          empty the build cache
paco --version              print the version (compiler, runtime and stdlib share it)
```

`paco doc` (documentation from `///` comments) is planned, not in the first
beta: the subcommand reports that it is not implemented.

`paco run` keeps binaries in a build cache keyed by every input's content:
`PACO_CACHE`, else `$XDG_CACHE_HOME/paco`, else `~/.cache/paco`. A panic
prints `panic at <file>:<line>:<column>: <message>` on stderr and exits with
status 101; debug builds (including `paco run`) follow it with one
`   at <function> (<file>:<line>:<column>)` line per Paco call.
 
### Modules and dependencies (decentralized)
 
There is no central package registry. A dependency is identified by the URL of
its source repository and pinned to a version-control tag (semantic versioning).
The manifest is `paco.mod`; a lock file pins exact resolved versions.
 
```
paco mod init <module-path>   create paco.mod in the current directory
paco get [path]               fetch the dependencies listed in paco.mod
paco mod tidy                 sync paco.mod with the imports used in code
```
 
In code, external modules are imported by their module path (URL-like), e.g.
`use example.com/team/json`. Standard-library modules use the short `stdlib::` path.
To add a dependency, list its URL and tag under `[dependencies]` in `paco.mod`,
then run `paco get`.

**`stdlib` versus a library import.** `stdlib` (short path, no host) is the
small, domain-neutral core: the prelude, `string`, `io`, `sync`, `collections`,
`autodiff`, `dims`. It admits a module only for one of four checkable reasons
(`#[builtin]`, a prelude entry, a `paco_rt_*`/`extern` symbol, or every official
library's public signature needing it) — see `docs/ecosystem.md`, governed by
[RFC 0015, standard library scope](https://github.com/pacolang/rfcs/blob/main/text/0015-standard-library-scope.md).
Domain libraries — `Tensor`, `Matrix`, `DataFrame`, BLAS — are imported by
their full path (`use github.com/pacolang/tensor`), fetched with `paco get`,
and versioned independently of the compiler. `stdlib/numerics.paco`,
`stdlib/math.paco` and `stdlib/blas.paco` still ship inside this repository
today but are marked for extraction to `pacolang/tensor`, `pacolang/math` and
`pacolang/blas` — write new domain code as if it already lived in a library:
never add a compiler feature, a diagnostic, or a `stdlib` module because it
happens to be useful for one type.
 
## 4. House rules
 
- Don't use `try`/`catch` or exceptions; use `Result`/`Option` + `?`.
- Don't use `null`; absence is `Option::None`.
- Don't write `self` (move) on a method that only reads — use `&self`. The
  compiler warns.
- Don't share data across tasks without `Arc` + explicit synchronization; what
  goes through a channel is **moved**. `Rc`, `Cell`, `RefCell`, generators and
  closures without `move` stay in one task (`PACO-E0505`, spec §3). A struct that wraps a
  raw pointer crosses only when marked `#[task_safe]`.
- Don't build inheritance hierarchies; they don't exist. Share behavior via traits.
- Prefer defining methods inside the `struct`. Use a separate `methods T {}`
  block **only** to extend a type from another module, and `methods T: Trait {}`
  only where the implicit rule can't satisfy the trait.
- `match` is exhaustive — covering every case is not style, it's a compiler
  requirement. A `match` on `&E` or `&mut E` uses `E`'s patterns and binds each
  payload as a borrow (`&P` or `&mut P`): read a number with `*n`. So does a
  `match` on `self.field` behind a borrow, on `v[i]` and on a captured value.
- When slicing strings, be conscious of byte vs character; don't assume 1 byte = 1 char.
- Don't write `String` — the primitive is `string` (owned, immutable, UTF-8) and
  the builder is `StringBuf`. There is no type called `String`.
- Don't rely on implicit float conversion; there is none. Write `x as f32`.
- Don't do arithmetic on `f8e4m3`/`f8e5m2` — they have no operators. Widen first.
- Don't reach for a raw pointer or `unsafe` outside an FFI boundary. If ownership
  is awkward, the answer is `Rc`/`Arc` (spec §3).
- Don't add a global to hold state; there are none. Pass it or share it via `Arc`.
- Don't assume a name is in the prelude. If it isn't in the spec §13 table,
  import its module and qualify the call.
- Don't write `int`, `uint` or `byte`: the integer types are `i8..i64` and
  `u8..u64` only. Lengths, indices and counts are `i64`.
- Don't rely on release overflow behaviour without writing which one you mean.
<!-- consistency-ignore: selective-import -->
- Don't import selectively (`use stdlib::io::{Read}`) — imports bind whole
  modules and call sites stay qualified.
## 5. Compiler-enforced diagnostics

`paco check` and the future LSP run these checks. Every diagnostic carries a
stable `PACO-` code; the ones the compiler emits today are:

Ownership and borrowing (`paco-borrow`):

- `PACO-E0501` — reading a value after it has been moved.
- `PACO-E0502` — a loop body that may move a value on more than one iteration.
- `PACO-E0503` — moving a field out of a type that has a `drop` method.
- `PACO-E0504` — moving out of a borrow, a collection element or a closure
  capture; borrow it or `clone()` it.
- `PACO-E0505` — a value that cannot cross into another task (a borrow, an
  `Rc`/`Cell`/`RefCell`, a non-`move` closure); share it through `Arc`.
- `PACO-E0601` — a borrow that outlives its owner.
- `PACO-E0602` — a borrow stored in a holder that outlives its owner, or in the
  value it borrows from through a reference parameter.
- `PACO-E0603` — an ambiguous returned reference lifetime; name it with `'a`.
- `PACO-E0604` — a borrow that conflicts with a live borrow of the same place, of
  one that contains it or of one inside it.
- `PACO-E0605` — one call passing two conflicting borrows of one place.
- `PACO-E0606` — moving a value that is still borrowed.
- `PACO-E0607` — assigning to a place that is still borrowed.
- `PACO-E0608` — calling a `fn` value through `&`; take it by value or through
  `&mut`, or declare it `move fn`.

Type, pattern and module errors:

- `PACO-E0339` — arithmetic or ordering on `f8e4m3`/`f8e5m2`; widen first.
- `PACO-E0371` — a struct or another type C has no register for, passed to C by
  value; pass a pointer.
- `PACO-E0373` — an unknown word in `#[repr]`, a bad `align(N)`, or `packed` where
  it cannot be.
- `PACO-E0374` — a borrow of a packed struct's field, also by a `&self` method;
  copy the field into a local first.
- `PACO-E0375` — a `#[repr]` the type cannot have.
- `PACO-E0401` — a `match` that does not cover every case.
- `PACO-E1005` — the `module` declaration does not match the directory name;
  `paco fmt` fixes it.

Warnings:

- `PACO-L0003` — an `extern` function called directly from a task instead of
  inside `spawn_blocking`. The compiler cannot know which foreign functions
  block, so it warns rather than rejects
  ([RFC 0019, blocking calls](https://github.com/pacolang/rfcs/blob/main/text/0019-blocking-calls.md)).
- `PACO-L0006` — an `extern` signature with a raw pointer to a struct that is
  not `#[repr(C)]`.

`#[allow]` is not implemented yet (#310); these diagnostics cannot be
suppressed.

### Diagnostic contract

Every diagnostic carries a **stable code**, a plain-language explanation, the
cause, a suggested fix, and a reference to the governing spec section or RFC.
Codes are permanent: once issued, a code's meaning never changes, so it can be
cited in an issue, matched by a tool years later, or named in release notes.

Every command except `paco run` supports `--json`, because the primary consumer
of a Paco diagnostic is expected to be the program that wrote the code. It prints
one object per line: a header, then objects like this one (shown wrapped), then
`{"type":"result","ok":false,"errors":1,"warnings":0}`.

```json
{"type":"diagnostic","code":"PACO-E0501","severity":"error","message":"use of moved value `s`",
 "file":"main.paco","line":8,"column":11,"end_line":8,"end_column":12,"start":92,"end":93,
 "labels":[],"notes":[],"fixes":[]}
```

Columns count bytes, and `start`/`end` are byte offsets. The schema of every
command is in `docs/compiler/architecture.md` §17.3.

## 6. Default forms

**Every file** — module, then imports, then items, in that order:

```paco
module nn;

use stdlib::math;
use example.com/team/tensor as tensor;

pub const EPS: f32 = 1e-6;
```

**Inside a function** — fallible call, and an `Option` with a check:

```paco
let cfg = read_config()?;

match lookup(key) {
    Some(v) => use_it(v),
    None    => return Err(Error::NotFound),
}
```

**A task, with its panic recovered** — a panic in a task does not kill the
process:

```paco
let h = spawn work();
match h.join() {
    Ok(value)  => use_it(value),
    Err(panic) => log("task died: " + panic.message()),
}
```

**A channel** — `?` needs a `Result` context, so the producer is a real function
rather than a bare `spawn { ... }` block:

```paco
fn produce(tx: Sender<i64>) -> Result<(), Error> {
    for i in 0..10 { tx.send(i)? }
    tx.close();
    Ok(())
}
```

```paco
let (tx, rx) = channel<i64>(capacity: 8);
let producer = spawn produce(tx);
for v in rx { print(v) }
```

**A method inside its struct** — fields stay private unless exported:

```paco
pub struct Point {
    x: f64,
    y: f64,

    pub fn distance(&self, other: &Point) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        (dx * dx + dy * dy).sqrt()
    }
}
```

**FFI** — a thin safe wrapper over a narrow unsafe core, run off the worker pool:

```paco
extern "C" {
    fn cblas_sdot(n: i32, x: *const f32, incx: i32, y: *const f32, incy: i32) -> f32;
}

pub fn dot(x: &[]f32, y: &[]f32) -> f32 {
    unsafe { cblas_sdot(x.len() as i32, x.as_ptr(), 1, y.as_ptr(), 1) }
}
```

**Mixed precision** — every conversion is written:

```paco
let w: bf16 = load_weight();
let acc: f32 = (w as f32) * scale;
```
