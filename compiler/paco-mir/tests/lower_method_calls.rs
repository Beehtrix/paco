use paco_diag::Reporter;
use paco_mir::{CallTarget, Profile, Terminator, TypeRegistry};
use paco_span::SourceMap;
use paco_syntax::ast::Item;
use paco_syntax::{lex::lex, parse::parse_module};
use paco_types::infer_module;

fn lower_main(source: &str) -> paco_mir::Body {
    let mut sources = SourceMap::new();
    let file = sources.add_file("main.paco", source);
    let mut reporter = Reporter::new();
    let tokens = lex(sources.source(file).expect("file was added"), file, &mut reporter);
    let module = parse_module(&tokens, &mut reporter).expect("module should parse");
    let layouts = paco_mir::TypeLayouts::from_module(&module);
    assert!(!reporter.has_errors(), "{}", reporter.emit_to_string(&sources));

    let typed = infer_module(&module, &mut reporter).expect("module should type-check");
    let drops = paco_borrow::analyze_module(&module, &mut reporter).expect("module should borrow-check");
    let registry = TypeRegistry::from_module(&module);
    let function = module
        .items
        .iter()
        .find_map(|item| match item {
            Item::Fn(function) if function.name == "main" => Some(function),
            _ => None,
        })
        .expect("a `main`");

    paco_mir::lower_function(function, &typed, &registry, &drops, &layouts, Profile::Debug).0
}

#[test]
fn method_calls_resolve_to_an_explicit_call_target() {
    let source = r#"
        struct Counter {
            value: i64,

            fn get(&self) -> i64 { self.value }
        }

        fn main(c: Counter) -> i64 {
            c.get()
        }
        "#;
    let body = lower_main(source);

    let call_target = body.blocks.iter().find_map(|block| match &block.terminator {
        Terminator::Call { target, .. } => Some(target.clone()),
        _ => None,
    });

    // No vtable slot, no method-name-only marker: the concrete function
    // `Counter::get` is named directly, exactly as an ordinary call would
    // name its target.
    assert_eq!(call_target, Some(CallTarget("Counter::get".to_string())));
}

#[test]
fn a_method_through_an_arc_does_not_clone_the_value() {
    let body = lower_main(
        r#"
        struct Names {
            first: string,
            count: i64,

            fn len(&self) -> i64 { self.count }
        }

        fn main() -> i64 {
            let names = Arc::new(Names { first: "a", count: 1 });
            names.len()
        }
        "#,
    );

    let calls: Vec<_> = body
        .blocks
        .iter()
        .filter_map(|block| match &block.terminator {
            Terminator::Call { target, .. } => Some(target.0.as_str()),
            _ => None,
        })
        .collect();

    assert!(calls.iter().any(|name| name.contains("len")), "{calls:?}");
    assert!(!format!("{body:?}").contains("clone"), "{body:?}");
}
