<p align="center">
  <a href="https://pacolang.org/"><img src="docs/assets/pacolang.svg" alt="Pacolang" width="180"></a>
</p>

<p align="center">
  <strong>Paco es un lenguaje de propósito general que compila a un único binario nativo.</strong>
</p>

<p align="center">
  <a href="#primeros-pasos">Primeros pasos</a> ·
  <a href="https://pacolang.org/">Sitio web</a> ·
  <a href="https://pacolang.org/docs/">Documentación</a> ·
  <a href="https://github.com/pacolang/examples">Ejemplos</a> ·
  <a href="docs/design/spec.md">Especificación</a> ·
  <a href="CHANGELOG.md">Novedades</a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.pt-BR.md">Português</a> · <strong>Español</strong></p>

https://github.com/user-attachments/assets/0223c01c-d31e-4775-989f-f757ada706f9

Con Paco puedes crear herramientas de línea de comandos, servicios concurrentes y sistemas de IA. Las reglas de propiedad y préstamo gestionan la memoria sin recolector de basura. Las tareas ligeras se comunican mediante canales tipados.

> Paco está en fase beta. El lenguaje y la biblioteca estándar aún pueden cambiar.

## Primeros pasos

[Descarga Paco](https://pacolang.org/#install) para tu plataforma. Verifica el archivo con `SHA256SUMS`, descomprímelo y añade el directorio `bin` al `PATH`. Conserva la estructura de los directorios extraídos.

<details>
<summary>Requisitos y archivos por plataforma</summary>

| Plataforma | Sufijo del archivo | Requisitos |
| --- | --- | --- |
| Linux x86-64 | `x86_64-unknown-linux-gnu.tar.gz` | glibc 2.34+ |
| Linux Arm64 | `aarch64-unknown-linux-gnu.tar.gz` | glibc 2.34+ |
| macOS Apple silicon | `aarch64-apple-darwin.tar.gz` | Herramientas de línea de comandos de Xcode |
| macOS Intel | `x86_64-apple-darwin.tar.gz` | macOS 11+, Herramientas de línea de comandos de Xcode |
| Windows x86-64 | `x86_64-pc-windows-msvc.zip` | Visual Studio Build Tools con la carga de trabajo Desarrollo para el escritorio con C++ y el SDK de Windows |

La distribución para Linux incluye el enlazador y los entornos de ejecución de ambas arquitecturas. En x86-64, usa `paco build --target aarch64-unknown-linux` para generar un binario para Arm64.

[Todas las versiones y sumas de verificación](https://github.com/pacolang/paco/releases)

</details>

```sh
paco new hello
cd hello
paco run
```

Verás `Hello, world!`. El archivo `paco.mod` define el módulo y `main.paco` contiene tu primer programa.

## ¿De dónde sale el 14?

En el vídeo, cuatro tareas envían los cuadrados de 0, 1, 2 y 3. Sustituye el contenido de `hello/main.paco` por el siguiente programa.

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

Vuelve a ejecutar `paco run` dentro de `hello`. Los mensajes pueden llegar en cualquier orden. La suma siempre es `0 + 1 + 4 + 9 = 14`.

`spawn` inicia cada tarea. Con `tx.clone()`, las tareas comparten el extremo de envío del canal. `rx.recv()` espera el siguiente resultado.

<details>
<summary>Reproduce el error de dimensiones del vídeo</summary>

Guarda este código en `shape.paco` fuera del directorio `hello`. Los dos números de `Grid` forman parte del tipo.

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

`paco check shape.paco` detecta la incompatibilidad antes de ejecutar el programa.

```text
error[PACO-E0336] shape.paco:13:11: shape mismatch: dimension 0 expected `768`, found `512` (expected `&Grid<768, 3072>`, found `&Grid<512, 3072>`)
```

En `main`, cambia `Grid<512, 3072>` por `Grid<768, 3072>` y repite la comprobación. Para entender el error, ejecuta `paco explain PACO-E0336`.

</details>

## Del código al binario

| Comando | Qué hace |
| --- | --- |
| `paco check main.paco` | Comprueba los tipos y los préstamos sin generar un binario |
| `paco fmt --write main.paco` | Formatea y guarda el archivo |
| `paco test` | Ejecuta las pruebas del proyecto |
| `paco run` | Compila con Cranelift y ejecuta el binario almacenado en caché |
| `paco build --release` | Genera un ejecutable nativo optimizado con LLVM en la distribución oficial |

<details>
<summary>Compilar Paco desde el código fuente</summary>

Instala [rustup](https://rustup.rs/) y las herramientas de compilación de C. El repositorio [fija la versión de Rust](rust-toolchain.toml). Para compilar solo con Cranelift, ejecuta estos comandos.

```sh
git clone https://github.com/pacolang/paco.git
cd paco
cargo build --release --manifest-path compiler/Cargo.toml -p paco-driver --no-default-features
```

Añade `compiler/target/release` al `PATH` y mantén `paco` y `paco-compile` juntos. Para habilitar el backend de optimización, instala [LLVM 18.1](compiler/paco-codegen-llvm/README.md) y omite `--no-default-features`. El [script de distribución](scripts/dist.sh) prepara la estructura de los paquetes de cada versión.

</details>

## Explora Paco

- [Ejecuta un servidor HTTP](https://github.com/pacolang/examples/blob/main/http-server/main.paco) que inicia una tarea por conexión.
- [Sigue una multiplicación de matrices](tests/conformance/numerics/tensor_matmul/input.paco) con un tamaño de lote dinámico y dimensiones de entrada y salida fijas.
- [Calcula una constante durante la compilación](tests/conformance/comptime/constant_every_command/input.paco) con la misma función que puedes llamar en tiempo de ejecución.

## Cómo contribuir

El [compilador](compiler/) y el [entorno de ejecución](runtime/) están escritos en Rust. La [biblioteca estándar](stdlib/) está escrita en Paco. Consulta la [arquitectura del compilador](docs/compiler/architecture.md), el [ecosistema](docs/ecosystem.md) y la [hoja de ruta](docs/implementation/requirements.md).

Empieza con una [issue](https://github.com/pacolang/paco/issues). Lee [AGENTS.md](AGENTS.md), crea una rama desde `main` con el formato `<tipo>/<issue>` y sigue [Conventional Commits](https://www.conventionalcommits.org/). Vincula la issue al pull request.

Para proponer cambios en el lenguaje o el ecosistema, abre una issue de tipo “Design change”. Las propuestas más extensas van en [pacolang/rfcs](https://github.com/pacolang/rfcs).

## Licencia

Paco se distribuye bajo la licencia [Apache 2.0](LICENSE). Tú eliges la licencia de los programas que crees con Paco.
