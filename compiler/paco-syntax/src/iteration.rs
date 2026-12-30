//! Which iterators hand out items that outlive the next `next` (spec §3,
//! "Iterating with `for`").

use std::collections::{HashMap, HashSet};

use crate::ast::{Attribute, AttributeArg, Block, Expr, FnDecl, Item, Module, Ty, Visit, walk_expr};

/// One struct or enum with a `next` method.
struct Iterator<'m> {
    qualified: String,
    plain: &'m str,
    fields: HashMap<&'m str, &'m Ty>,
    next: &'m FnDecl,
}

/// The iterator types whose items are detached, by plain and qualified name:
/// every borrow in an item comes from a shared borrow the iterator holds, so
/// the item borrows what the iterator borrows and not the iterator itself.
/// Any other iterator is lending: its item is gone once `next` runs again.
///
/// Decided from the body of `next`, erring towards lending. `modules` pairs
/// each module with the qualifier its names have in the caller's tables.
pub fn detached_iterators<'m>(modules: impl IntoIterator<Item = (&'m str, &'m Module)>) -> HashSet<String> {
    let mut iterators = Vec::new();
    for (qualifier, module) in modules {
        collect(qualifier, module, &mut iterators);
    }
    // A wrapper is detached when the iterator it drives is, so repeat until
    // no type changes.
    let mut detached: HashSet<String> = HashSet::new();
    loop {
        let found: Vec<&Iterator> = iterators
            .iter()
            .filter(|iterator| !detached.contains(&iterator.qualified) && is_detached(iterator, &detached))
            .collect();
        if found.is_empty() {
            break;
        }
        for iterator in found {
            detached.insert(iterator.qualified.clone());
            // Two types may share a plain name; it is detached when both are.
            let namesakes = iterators.iter().filter(|other| other.plain == iterator.plain);
            if namesakes.into_iter().all(|other| detached.contains(&other.qualified)) {
                detached.insert(iterator.plain.to_string());
            }
        }
    }
    detached
}

fn collect<'m>(qualifier: &str, module: &'m Module, iterators: &mut Vec<Iterator<'m>>) {
    for item in &module.items {
        let (name, fields, methods) = match item {
            Item::Struct(decl) => {
                (&decl.name, decl.fields.iter().map(|field| (field.name.as_str(), &field.ty)).collect(), &decl.methods)
            }
            Item::Enum(decl) => (&decl.name, HashMap::new(), &decl.methods),
            _ => continue,
        };
        let blocks = module.items.iter().filter_map(|item| match item {
            Item::Methods(block) if type_path(&block.target).is_some_and(|path| path == [name.as_str()]) => {
                Some(&block.methods)
            }
            _ => None,
        });
        if let Some(next) = methods.iter().chain(blocks.flatten()).find(|method| method.name == "next") {
            let qualified = if qualifier.is_empty() { name.clone() } else { format!("{qualifier}::{name}") };
            iterators.push(Iterator { qualified, plain: name, fields, next });
        }
    }
}

fn is_detached(iterator: &Iterator, detached: &HashSet<String>) -> bool {
    iterator.next.attrs.iter().any(is_detached_builtin) || !lends(&iterator.next.body, &iterator.fields, detached)
}

/// `#[builtin(detached)]`: the standard library's word that `next` hands out
/// each element once, which its body cannot show for a `&mut` item.
fn is_detached_builtin(attr: &Attribute) -> bool {
    attr.name == "builtin"
        && matches!(attr.args.first(), Some(AttributeArg::Path(path, _)) if path.len() == 1 && path[0] == "detached")
}

fn lends(body: &Block, fields: &HashMap<&str, &Ty>, detached: &HashSet<String>) -> bool {
    let mut lending = Lending { fields, detached, found: false };
    lending.visit_block(body);
    lending.found
}

/// Looks for an expression that may borrow what the iterator itself owns, or
/// what it reaches through a `&mut`.
struct Lending<'a> {
    fields: &'a HashMap<&'a str, &'a Ty>,
    detached: &'a HashSet<String>,
    found: bool,
}

impl Lending<'_> {
    /// The declared type of the field of `self` that `place` starts from:
    /// `None` when it starts elsewhere, `Some(None)` for `self` itself.
    fn self_field(&self, place: &Expr) -> Option<Option<&Ty>> {
        match place {
            Expr::Ident(name, _) => (name == "self").then_some(None),
            Expr::Field { base, field, .. } => match self.self_field(base)? {
                None => Some(self.fields.get(field.as_str()).copied()),
                found => Some(found),
            },
            Expr::Index { base, .. } => self.self_field(base),
            Expr::Unary { expr, .. } => self.self_field(expr),
            _ => None,
        }
    }

    /// Whether borrowing `place` borrows the iterator.
    fn borrows_iterator(&self, place: &Expr) -> bool {
        self.self_field(place).is_some_and(|ty| !matches!(ty, Some(Ty::Borrow { mutable: false, .. })))
    }
}

impl Visit for Lending<'_> {
    fn visit_expr(&mut self, expr: &Expr) {
        match expr {
            Expr::Borrow { expr: place, .. } if self.borrows_iterator(place) => self.found = true,
            Expr::Match { scrutinee, .. } if self.borrows_iterator(scrutinee) => self.found = true,
            Expr::MethodCall { receiver, method, .. } if self.borrows_iterator(receiver) => {
                let ty = self.self_field(receiver).flatten();
                let drives_detached = method == "next"
                    && ty.and_then(type_path).is_some_and(|path| self.detached.contains(&path.join("::")));
                if !drives_detached && !ty.is_some_and(is_primitive) {
                    self.found = true;
                }
            }
            // `self` passed on whole; a field of it is not.
            Expr::Ident(name, _) if name == "self" => self.found = true,
            Expr::Field { base, .. } if matches!(base.as_ref(), Expr::Ident(name, _) if name == "self") => return,
            _ => {}
        }
        walk_expr(self, expr);
    }
}

fn type_path(ty: &Ty) -> Option<&[String]> {
    match ty {
        Ty::Path(path, _) | Ty::Generic { path, .. } => Some(path),
        _ => None,
    }
}

fn is_primitive(ty: &Ty) -> bool {
    const PRIMITIVES: &[&str] =
        &["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "f16", "bf16", "f32", "f64", "bool", "char"];
    matches!(type_path(ty), Some([name]) if PRIMITIVES.contains(&name.as_str()))
}
