# Concurrency

`spawn f(x)` runs a function in a new task. Tasks are cheap, and thousands of them
share a few threads. There is no `async`: a task that waits for a socket, a timer, a
channel or a `join` lets another one run.

```paco
module main;

fn fetch(id: i64) -> i64 {
    if id == 3 {
        panic("no such id");
    }
    id * 10
}

fn main() {
    let mut handles = Vec::new();
    for id in 1..=3 {
        handles.push(spawn fetch(id));
    }
    for handle in handles {
        match handle.join() {
            Ok(value) => print(value),
            Err(panic) => print("task died: " + panic.message()),
        }
    }
}
```

- `h.join()` waits for the task and returns its value, or the panic that ended it.
  A panic doesn't end the other tasks or the program.
- The arguments are evaluated before the task starts, and move into it.
- `spawn { ... }` runs a block, which takes what it names.
- The program ends when `main` returns, also when tasks are still running. Join the
  ones that matter.

## Channels

`channel<T>(capacity: n)` gives a sender and a receiver. A value that is sent moves
to the receiver. `send` waits while the channel is full.

```paco
module main;

fn produce(tx: Sender<i64>) -> Result<(), SendError> {
    for i in 0..5 {
        tx.send(i)?;
    }
    Ok(())
}

fn main() {
    let (tx, rx) = channel<i64>(capacity: 2);
    let producer = spawn produce(tx);
    for value in rx {
        print(value);
    }
    let _ = producer.join();
}
```

- `for value in rx` ends when the channel is closed: after `tx.close()`, or when the
  last sender is dropped. Move the sender into the task, so that it is dropped there.
- `rx.recv()` returns `Result<T, RecvError>`, an `Err` once the channel is closed and
  empty. `tx.send(v)` returns an `Err` when there is no receiver left.
- `tx.clone()` makes another sender.
- Take the pair apart where you create it: `let (tx, rx) = channel<i64>(8);`.

`select` takes from the first channel that has something. The `default` arm runs when
none does, and is required:

```paco
module main;

fn next(urgent: &Receiver<i64>, normal: &Receiver<i64>) -> i64 {
    select {
        job = urgent.recv() => job,
        job = normal.recv() => job,
        default => 0,
    }
}

fn main() {
    let (urgent_tx, urgent) = channel<i64>(capacity: 4);
    let (normal_tx, normal) = channel<i64>(capacity: 4);
    let _ = normal_tx.send(7);
    print(next(&urgent, &normal));
    print(next(&urgent, &normal));
    urgent_tx.close();
}
```

An arm receives the value itself, not a `Result`, so keep the senders alive while you
`select`.

## Shared state

Share a value with an `Arc`, and change it through a `Mutex` or a `RwLock`:

```paco
module main;

fn work(counter: Arc<Mutex<i64>>) {
    for _ in 0..100 {
        counter.update(|n| *n += 1);
    }
}

fn main() {
    let counter = Arc::new(Mutex::new(0));
    let mut handles = Vec::new();
    for _ in 0..4 {
        handles.push(spawn work(counter.clone()));
    }
    for handle in handles {
        let _ = handle.join();
    }
    print(counter.read(|n| *n));
}
```

- Change a value with `update`, which holds the lock while the closure runs. A `read`
  followed by a `set` loses what other tasks did in between.
- Keep the closure short. The lock doesn't suspend the task, so don't wait for a
  channel, a timer or I/O in it, and don't use the same lock in it.

## What can go to a task

Not `Rc`, `Cell`, `RefCell`, a closure without `move`, an `iter fn` in progress, a raw
pointer, or a borrow (`PACO-E0505`). Use `Arc`, `Mutex` and `move`.

```paco,error=E0505
module main;

fn show(names: Rc<Vec<string>>) {
    print(names.len());
}

fn main() {
    let names: Rc<Vec<string>> = Rc::new(Vec::new());
    let handle = spawn show(names);
    let _ = handle.join();
}
```

## Work that blocks a thread

A C function or a long computation keeps its thread. Run it apart from the others with
`spawn_blocking`, which returns the same handle:

```paco
module main;

fn main() {
    let limit = 1000;
    let handle = spawn_blocking(move || {
        let mut sum = 0;
        for n in 0..limit {
            sum += n;
        }
        sum
    });
    match handle.join() {
        Ok(sum) => print(sum),
        Err(panic) => print(panic.message()),
    }
}
```
