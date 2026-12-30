//! The program's qualified blocks, `methods T: Trait<Args> { .. }` (spec §6),
//! as lowering looks them up: a generic body reaches a trait's method only
//! once its type parameters are bound, when the block may be in any module.

use std::collections::{HashMap, HashSet};

use crate::lower::{Callee, is_primitive_type_name};
use paco_syntax::ast::{self, FnDecl, MethodsBlock, Ty};
use paco_types::{AssocEntry, Type, TypedModule, substitute_generics, trait_name};

/// A qualified block. Types and traits are named as the whole program sees
/// them: `module::Name`, or the bare name of a prelude one.
struct Impl<'a> {
    trait_id: String,
    known: bool,
    target: Type,
    args: Vec<Type>,
    block: &'a MethodsBlock,
    prefix: String,
}

impl<'a> Impl<'a> {
    fn function(&self, method: &str) -> Option<&'a FnDecl> {
        self.block.methods.iter().find(|own| ast::base_method_name(&own.name) == method)
    }

    fn callee(&self, method: &str, bound: &HashMap<String, Type>) -> Option<Callee<'a>> {
        let function = self.function(method)?;
        let params = ast::generic_names(&self.block.generics);
        Some(Callee {
            symbol: method_symbol(&self.prefix, self.block, function)?,
            function: Some(function),
            owner: &self.block.generics,
            args: params.iter().map(|name| bound.get(name).cloned().unwrap_or(Type::Unknown)).collect(),
        })
    }
}

#[derive(Default)]
pub struct ImplTable<'a> {
    impls: Vec<Impl<'a>>,
    /// Each trait's default methods, whose block is on the parameter `Self`.
    defaults: Vec<Impl<'a>>,
    /// The methods types have outside blocks, by name.
    inherent: HashMap<String, Vec<Type>>,
    assoc_types: Vec<AssocEntry>,
    /// The entry module's prefix: its types are written bare everywhere.
    entry: String,
    entry_types: HashSet<String>,
}

/// How a module writes the names of its own types and traits.
#[derive(Clone, Copy)]
pub(crate) struct Names<'n> {
    pub(crate) prefix: &'n str,
    pub(crate) own_types: &'n HashSet<String>,
}

impl Names<'_> {
    /// The prelude's names are bare in every module.
    fn qualified(&self, name: &str) -> String {
        if self.prefix.is_empty() || self.prefix == "core" {
            name.to_string()
        } else {
            format!("{}::{name}", self.prefix)
        }
    }

    fn trait_id(&self, id: &str) -> String {
        id.strip_prefix("self::").map_or_else(|| id.to_string(), |name| self.qualified(name))
    }

    fn ty(&self, ty: &Type) -> Type {
        rename(ty, &|name| if self.own_types.contains(name) { self.qualified(name) } else { name.to_string() })
    }
}

fn rename(ty: &Type, name: &dyn Fn(&str) -> String) -> Type {
    let all = |types: &[Type]| types.iter().map(|ty| rename(ty, name)).collect();
    match ty {
        Type::Struct(own, args) => Type::Struct(name(own), all(args)),
        Type::Enum(own, args) => Type::Enum(name(own), all(args)),
        Type::Tuple(items) => Type::Tuple(all(items)),
        Type::Array(args) => Type::Array(all(args)),
        Type::Slice(ty) => Type::Slice(Box::new(rename(ty, name))),
        Type::Borrow { mutable, ty } => Type::Borrow { mutable: *mutable, ty: Box::new(rename(ty, name)) },
        Type::RawPointer { mutable, ty } => Type::RawPointer { mutable: *mutable, ty: Box::new(rename(ty, name)) },
        Type::Fn(params, ret, abi, is_unsafe, is_move) => {
            Type::Fn(all(params), Box::new(rename(ret, name)), abi.clone(), *is_unsafe, *is_move)
        }
        other => other.clone(),
    }
}

/// The type a `methods` block names, as its methods' symbols spell it.
pub fn block_owner(target: &Ty) -> Option<String> {
    match target {
        Ty::Path(path, _) | Ty::Generic { path, .. } => {
            let path = if path.first().is_some_and(|first| first == "core") { &path[1..] } else { &path[..] };
            Some(path.join("::"))
        }
        Ty::Slice(..) => Some(paco_types::SLICE_TYPE_NAME.to_string()),
        Ty::Array(..) => Some(paco_types::ARRAY_TYPE_NAME.to_string()),
        _ => None,
    }
}

/// The symbol of a method of `block`, declared in the module whose symbols
/// start with `prefix`. An inherent method of a primitive has no module.
pub fn method_symbol(prefix: &str, block: &MethodsBlock, method: &FnDecl) -> Option<String> {
    let owner = block_owner(&block.target)?;
    let name = format!("{owner}::{}", method.name);
    let bare = prefix.is_empty() || is_primitive_type_name(&owner) && !is_qualified(method);
    Some(if bare { name } else { format!("{prefix}::{name}") })
}

/// Whether `method` is one of a qualified block, reached through its trait.
pub fn is_qualified(method: &FnDecl) -> bool {
    method.name.starts_with('<')
}

impl<'a> ImplTable<'a> {
    /// The blocks of a program, from each module and its symbols' prefix, the
    /// entry module first.
    pub fn new(modules: &[(&TypedModule<'a>, &str)]) -> Self {
        let mut table = Self {
            entry: modules.first().map_or_else(String::new, |(_, prefix)| (*prefix).to_string()),
            entry_types: modules.first().map_or_else(HashSet::new, |(typed, _)| typed.own_types().clone()),
            ..Self::default()
        };
        for (typed, prefix) in modules {
            let names = Names { prefix, own_types: typed.own_types() };
            for info in typed.impls() {
                let table = if info.is_default() { &mut table.defaults } else { &mut table.impls };
                table.push(Impl {
                    trait_id: names.trait_id(&info.trait_id),
                    known: info.known,
                    target: names.ty(&info.target),
                    args: info.args.iter().map(|arg| names.ty(arg)).collect(),
                    block: info.block,
                    prefix: (*prefix).to_string(),
                });
            }
            for (target, method) in typed.own_methods() {
                table.inherent.entry(method.clone()).or_default().push(names.ty(target));
            }
            table.assoc_types.extend(typed.assoc_types().iter().map(|entry| AssocEntry {
                trait_id: names.trait_id(&entry.trait_id),
                target: names.ty(&entry.target),
                args: entry.args.iter().map(|arg| names.ty(arg)).collect(),
                name: entry.name.clone(),
                ty: names.ty(&entry.ty),
            }));
        }
        table
    }

    /// Whether two names, at least one as the whole program sees it, are of one
    /// type. A bare one is the entry module's own type if it has one of that
    /// name; otherwise it is one the module lowering a generic body can't place.
    fn same_name(&self, a: &str, b: &str) -> bool {
        let bare_of = |bare: &str, name: &str| {
            !bare.contains("::")
                && name.rsplit_once("::").is_some_and(|(module, last)| {
                    last == bare && (module == self.entry || !self.entry_types.contains(bare))
                })
        };
        a == b || bare_of(a, b) || bare_of(b, a)
    }

    /// Whether `own`, as the module `names` describes writes it, names the type
    /// the table calls `name`. A module's own type hides any other of its name.
    fn same(&self, names: Names<'_>, name: &str, own: &str) -> bool {
        if names.own_types.contains(own) { names.qualified(own) == name } else { self.same_name(name, own) }
    }

    /// `method` of the block that makes `ty` satisfy `trait_id<args>`, all as
    /// the module `names` describes writes them.
    pub(crate) fn method(
        &self,
        names: Names<'_>,
        ty: &Type,
        trait_id: &str,
        args: &[Type],
        method: &str,
    ) -> Option<Callee<'a>> {
        let (info, bound) = self.block(names, ty, trait_id, args)?;
        info.callee(method, &bound)
    }

    /// The block that makes `ty` satisfy `trait_id<args>`, and its parameters.
    fn block(
        &self,
        names: Names<'_>,
        ty: &Type,
        trait_id: &str,
        args: &[Type],
    ) -> Option<(&Impl<'a>, HashMap<String, Type>)> {
        let trait_id = names.trait_id(trait_id);
        self.impls.iter().filter(|info| info.trait_id == trait_id && info.args.len() == args.len()).find_map(|info| {
            let mut bound = HashMap::new();
            let matches =
                std::iter::once((&info.target, ty)).chain(info.args.iter().zip(args)).all(|(template, ty)| {
                    paco_types::match_types(template, ty, &mut bound, &|a, b| self.same(names, a, b))
                });
            matches.then_some((info, bound))
        })
    }

    /// The body `trait_id<args>` gives `method`, for a `ty` that has it neither
    /// in its block for the trait nor of its own.
    pub(crate) fn inherited(
        &self,
        names: Names<'_>,
        ty: &Type,
        trait_id: &str,
        args: &[Type],
        method: &str,
    ) -> Option<Callee<'a>> {
        let id = names.trait_id(trait_id);
        let info = self.defaults.iter().find(|info| info.trait_id == id)?;
        let function = info.function(method)?;
        let overrides = |ty: &Type| {
            self.inherent.get(method).is_some_and(|targets| {
                targets.iter().any(|target| {
                    paco_types::match_types(target, ty, &mut HashMap::new(), &|a, b| self.same(names, a, b))
                })
            })
        };
        let by_value = !matches!(function.params.first().map(|param| &param.ty), Some(Ty::Borrow { .. }));
        // A `&mut T` satisfies `Iter` when `T` does, but can't be consumed as
        // the `T` its own method takes.
        let owner = match ty {
            Type::Borrow { .. } if by_value => None,
            Type::Borrow { ty, .. } => Some(ty.as_ref()),
            ty => Some(ty),
        };
        if owner.is_some_and(|owner| match self.block(names, owner, trait_id, args) {
            Some((block, _)) => block.function(method).is_some(),
            None => overrides(owner),
        }) {
            return None;
        }
        let params = ast::generic_names(&info.block.generics);
        info.callee(method, &params.into_iter().zip(std::iter::once(ty).chain(args).cloned()).collect())
    }

    /// Whether a block of any trait gives `ty` a `method`.
    pub(crate) fn defines(&self, names: Names<'_>, ty: &Type, method: &str) -> bool {
        self.impls.iter().any(|info| {
            info.block.methods.iter().any(|own| ast::base_method_name(&own.name) == method)
                && paco_types::match_types(&info.target, ty, &mut HashMap::new(), &|a, b| self.same(names, a, b))
        })
    }

    /// `method` of `ty`'s block for the prelude's or `stdlib::autodiff`'s trait
    /// `name`, with the block's type arguments.
    pub fn named_method(&self, ty: &Type, name: &str, method: &str) -> Option<(String, Vec<Type>)> {
        let none = HashSet::new();
        let names = Names { prefix: "", own_types: &none };
        let info = self.impls.iter().find(|info| {
            info.known
                && trait_name(&info.trait_id) == name
                && paco_types::match_types(&info.target, ty, &mut HashMap::new(), &|a, b| self.same_name(a, b))
        })?;
        let callee = self.method(names, ty, &info.trait_id, &info.args, method)?;
        Some((callee.symbol, callee.args))
    }

    /// `ty` as every module writes it: the entry module's types are bare.
    fn local(&self, ty: &Type) -> Type {
        rename(ty, &|name| match name.rsplit_once("::") {
            Some((prefix, last)) if prefix == self.entry => last.to_string(),
            _ => name.to_string(),
        })
    }

    /// Adds to `substitutions` the associated types `function`'s body names
    /// through its parameters' bounds.
    pub fn bind_projections(
        &self,
        typed: &TypedModule<'_>,
        prefix: &str,
        function: &FnDecl,
        substitutions: &mut HashMap<String, Type>,
    ) {
        let names = Names { prefix, own_types: typed.own_types() };
        for projection in typed.projections(function) {
            let Some(ty) = substitutions.get(&projection.param) else { continue };
            let args: Vec<Type> =
                projection.args.iter().map(|arg| names.ty(&substitute_generics(arg, substitutions))).collect();
            let trait_id = names.trait_id(&projection.trait_id);
            if let Some(found) = self.assoc_type(&names.ty(ty), Some((&trait_id, &args)), &projection.name) {
                substitutions.insert(format!("{}::{}", projection.param, projection.name), self.local(&found));
            }
        }
    }

    fn assoc_type(&self, ty: &Type, of: Option<(&str, &[Type])>, name: &str) -> Option<Type> {
        match ty {
            Type::Borrow { mutable: true, ty } => return self.assoc_type(ty, of, name),
            Type::Float(_) => return Some(ty.clone()),
            Type::Tuple(items) => {
                return items
                    .iter()
                    .map(|item| self.assoc_type(item, of, name))
                    .collect::<Option<_>>()
                    .map(Type::Tuple);
            }
            _ => {}
        }
        self.assoc_types.iter().filter(|entry| entry.name == name).find_map(|entry| {
            let mut bound = HashMap::new();
            let args = match of {
                Some((trait_id, _)) if entry.trait_id != trait_id => return None,
                Some((_, args)) if entry.args.len() != args.len() => return None,
                Some((_, args)) => args,
                None => &[],
            };
            let matches = std::iter::once((&entry.target, ty))
                .chain(entry.args.iter().zip(args))
                .all(|(template, ty)| paco_types::match_types(template, ty, &mut bound, &|a, b| self.same_name(a, b)));
            matches.then(|| self.resolved(&entry.ty, bound))
        })
    }

    /// `ty` with `bound` applied, and with each `P::Name` in it, an
    /// associated type of one of `bound`'s own types, looked up in turn.
    fn resolved(&self, ty: &Type, mut bound: HashMap<String, Type>) -> Type {
        let mut names = Vec::new();
        projections_in(ty, &mut names);
        for name in names {
            if let Some((param, assoc)) = name.split_once("::")
                && let Some(ty) = bound.get(param)
                && let Some(found) = self.assoc_type(ty, None, assoc)
            {
                bound.insert(name, found);
            }
        }
        substitute_generics(ty, &bound)
    }
}

fn projections_in(ty: &Type, out: &mut Vec<String>) {
    match ty {
        Type::Generic(name) if name.contains("::") => out.push(name.clone()),
        Type::Struct(_, args) | Type::Enum(_, args) | Type::Tuple(args) | Type::Array(args) => {
            args.iter().for_each(|arg| projections_in(arg, out));
        }
        Type::Slice(ty) | Type::Borrow { ty, .. } | Type::RawPointer { ty, .. } => projections_in(ty, out),
        Type::Fn(params, ret, ..) => params.iter().chain([ret.as_ref()]).for_each(|ty| projections_in(ty, out)),
        _ => {}
    }
}
