<p align="center">
  <a href="https://pacolang.org/"><img src="docs/assets/pacolang.svg" alt="Pacolang" width="180"></a>
</p>

<p align="center">
  <strong>Paco é uma linguagem de propósito geral que compila para um único binário nativo.</strong>
</p>

<p align="center">
  <a href="#primeiros-passos">Primeiros passos</a> ·
  <a href="https://pacolang.org/">Site</a> ·
  <a href="https://pacolang.org/docs/">Documentação</a> ·
  <a href="https://github.com/pacolang/examples">Exemplos</a> ·
  <a href="docs/design/spec.md">Especificação</a> ·
  <a href="CHANGELOG.md">Novidades</a>
</p>

<p align="center"><a href="README.md">English</a> · <strong>Português</strong> · <a href="README.es.md">Español</a></p>

https://github.com/user-attachments/assets/0223c01c-d31e-4775-989f-f757ada706f9

Com Paco, você pode criar ferramentas de linha de comando, serviços concorrentes e sistemas de IA. Regras de posse e empréstimo controlam a memória sem coletor de lixo. Tarefas leves trocam mensagens por canais tipados.

> Paco está em beta. A linguagem e a biblioteca padrão ainda podem mudar.

## Primeiros passos

[Baixe o Paco](https://pacolang.org/#install) para a sua plataforma. Confira o arquivo com `SHA256SUMS`, extraia o pacote e adicione a pasta `bin` ao `PATH`. Mantenha a estrutura das pastas extraídas.

<details>
<summary>Requisitos e arquivos por plataforma</summary>

| Plataforma | Final do nome do arquivo | Requisitos |
| --- | --- | --- |
| Linux x86-64 | `x86_64-unknown-linux-gnu.tar.gz` | glibc 2.34+ |
| Linux Arm64 | `aarch64-unknown-linux-gnu.tar.gz` | glibc 2.34+ |
| macOS Apple silicon | `aarch64-apple-darwin.tar.gz` | Ferramentas de linha de comando do Xcode |
| macOS Intel | `x86_64-apple-darwin.tar.gz` | macOS 11+, Ferramentas de linha de comando do Xcode |
| Windows x86-64 | `x86_64-pc-windows-msvc.zip` | Visual Studio Build Tools com a carga de trabalho Desenvolvimento para desktop com C++ e o Windows SDK |

A distribuição para Linux inclui o linker e os runtimes das duas arquiteturas. Em x86-64, use `paco build --target aarch64-unknown-linux` para gerar um binário para Arm64.

[Todas as versões e somas de verificação](https://github.com/pacolang/paco/releases)

</details>

```sh
paco new hello
cd hello
paco run
```

Você verá `Hello, world!`. O arquivo `paco.mod` define o módulo e `main.paco` contém seu primeiro programa.

## De onde veio o 14?

No vídeo, quatro tarefas enviam os quadrados de 0, 1, 2 e 3. Substitua o conteúdo de `hello/main.paco` pelo programa abaixo.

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

Execute `paco run` de novo na pasta `hello`. As mensagens podem chegar em qualquer ordem. A soma é sempre `0 + 1 + 4 + 9 = 14`.

`spawn` inicia cada tarefa. Com `tx.clone()`, ela compartilha a ponta de envio do canal. `rx.recv()` aguarda o próximo resultado.

<details>
<summary>Reproduza o erro de dimensões do vídeo</summary>

Salve o código em `shape.paco` fora da pasta `hello`. Os dois números em `Grid` fazem parte do tipo.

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

`paco check shape.paco` detecta a incompatibilidade antes de o programa rodar.

```text
error[PACO-E0336] shape.paco:13:11: shape mismatch: dimension 0 expected `768`, found `512` (expected `&Grid<768, 3072>`, found `&Grid<512, 3072>`)
```

Em `main`, troque `Grid<512, 3072>` por `Grid<768, 3072>` e repita a verificação. Para entender o erro, execute `paco explain PACO-E0336`.

</details>

## Do código ao binário

| Comando | O que faz |
| --- | --- |
| `paco check main.paco` | Verifica tipos e empréstimos sem gerar um binário |
| `paco fmt --write main.paco` | Formata e salva o arquivo |
| `paco test` | Executa os testes do projeto |
| `paco run` | Compila com Cranelift e executa o binário em cache |
| `paco build --release` | Gera um executável nativo otimizado com LLVM na distribuição oficial |

<details>
<summary>Compilar o Paco a partir do código-fonte</summary>

Instale o [rustup](https://rustup.rs/) e as ferramentas de compilação de C. O repositório [define a versão do Rust](rust-toolchain.toml). Para compilar apenas com Cranelift, use os comandos abaixo.

```sh
git clone https://github.com/pacolang/paco.git
cd paco
cargo build --release --manifest-path compiler/Cargo.toml -p paco-driver --no-default-features
```

Adicione `compiler/target/release` ao `PATH` e mantenha `paco` e `paco-compile` juntos. Para habilitar o backend de otimização, instale o [LLVM 18.1](compiler/paco-codegen-llvm/README.md) e remova `--no-default-features`. O [script de distribuição](scripts/dist.sh) monta a estrutura dos pacotes de lançamento.

</details>

## Explore o Paco

- [Execute um servidor HTTP](https://github.com/pacolang/examples/blob/main/http-server/main.paco) que inicia uma tarefa por conexão.
- [Acompanhe uma multiplicação de matrizes](tests/conformance/numerics/tensor_matmul/input.paco) com tamanho de lote dinâmico e dimensões fixas de entrada e saída.
- [Calcule uma constante durante a compilação](tests/conformance/comptime/constant_every_command/input.paco) com a mesma função que você pode chamar em tempo de execução.

## Como contribuir

O [compilador](compiler/) e o [runtime](runtime/) são escritos em Rust. A [biblioteca padrão](stdlib/) é escrita em Paco. Consulte a [arquitetura do compilador](docs/compiler/architecture.md), o [ecossistema](docs/ecosystem.md) e o [roteiro de implementação](docs/implementation/requirements.md).

Comece por uma [issue](https://github.com/pacolang/paco/issues). Leia [AGENTS.md](AGENTS.md), crie uma branch a partir de `main` no formato `<tipo>/<issue>` e siga o padrão [Conventional Commits](https://www.conventionalcommits.org/). Vincule a issue ao pull request.

Para propor mudanças na linguagem ou no ecossistema, abra uma issue do tipo “Design change”. Propostas mais extensas ficam em [pacolang/rfcs](https://github.com/pacolang/rfcs).

## Licença

Paco usa a licença [Apache 2.0](LICENSE). Você escolhe a licença dos programas que criar com Paco.
