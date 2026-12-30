use paco_diag::Reporter;
use paco_mir::{Body, CallTarget, Profile, Terminator, TypeRegistry};
use paco_span::SourceMap;
use paco_syntax::ast::Item;
use paco_syntax::{lex::lex, parse::parse_module};
use paco_types::infer_module;

const SOURCE: &str = r#"
    fn apply(xs: &[]i64, f: fn(i64)) {
        let mut i = 0;
        while i < xs.len() {
            f(xs[i]);
            i += 1;
        }
    }

    fn adder(n: i64) -> move fn(i64) -> i64 {
        move |x| x + n
    }

    fn double(x: i64) -> i64 { x * 2 }

    fn borrowing(v: &[]i64) {
        let mut total = 0;
        apply(v, |x| total += x);
        print(total);
        let count = |extra: i64| v.len() + extra;
        print(count(0));
    }

    fn named() -> fn(i64) -> i64 { double }

    fn main() {}
"#;

/// How many heap blocks `name`, and the closures it writes, ask for.
fn allocations(name: &str) -> usize {
    let mut sources = SourceMap::new();
    let file = sources.add_file("main.paco", SOURCE);
    let mut reporter = Reporter::new();
    let tokens = lex(sources.source(file).expect("source map should hold the file just added"), file, &mut reporter);
    let module = parse_module(&tokens, &mut reporter).expect("source should parse");
    let layouts = paco_mir::TypeLayouts::from_module(&module);
    let Ok(typed) = infer_module(&module, &mut reporter) else { panic!("{}", reporter.emit_to_string(&sources)) };
    let Ok(drops) = paco_borrow::analyze_module(&module, &mut reporter) else {
        panic!("{}", reporter.emit_to_string(&sources))
    };
    let registry = TypeRegistry::from_module(&module);
    let function = module
        .items
        .iter()
        .find_map(|item| match item {
            Item::Fn(function) if function.name == name => Some(function),
            _ => None,
        })
        .expect("source should define the function");
    let (body, outlined) = paco_mir::lower_function(function, &typed, &registry, &drops, &layouts, Profile::Debug);
    let count = |body: &Body| {
        let allocates = |target: &CallTarget| matches!(target.0.as_str(), "paco_alloc" | "paco_calloc");
        body.blocks
            .iter()
            .filter(|block| matches!(&block.terminator, Terminator::Call { target, .. } if allocates(target)))
            .count()
    };
    count(&body) + outlined.iter().map(|(_, body)| count(body)).sum::<usize>()
}

#[test]
fn a_closure_that_borrows_does_not_allocate() {
    assert_eq!(allocations("borrowing"), 0);
}

#[test]
fn a_function_item_used_as_a_value_does_not_allocate() {
    assert_eq!(allocations("named"), 0);
}

#[test]
fn a_move_closure_allocates_its_environment_once() {
    assert_eq!(allocations("adder"), 1);
}
