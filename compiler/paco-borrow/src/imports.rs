//! The names that an imported module's declarations use, as the importer
//! writes them.

use std::collections::HashSet;

use paco_syntax::ast::{self, FnDecl, Item, Module, Ty};
use paco_syntax::generators::Lending;

use crate::FunctionSignature;

/// `CharsIter` in `stdlib::string` is `string::CharsIter` outside it.
#[derive(Default)]
pub(crate) struct ImportedNames<'m> {
    own: HashSet<&'m str>,
    qualifier: Vec<String>,
}

impl<'m> ImportedNames<'m> {
    pub(crate) fn of(module: &'m Module, qualifier: &str) -> Self {
        if qualifier.is_empty() {
            return Self::default();
        }
        let own = module.items.iter().filter_map(|item| match item {
            Item::Struct(decl) => Some(decl.name.as_str()),
            Item::Enum(decl) => Some(decl.name.as_str()),
            _ => None,
        });
        Self { own: own.collect(), qualifier: qualifier.split("::").map(str::to_string).collect() }
    }

    /// The names inside a declaration with these type parameters, which hide
    /// a type of the same name.
    pub(crate) fn inside(&self, generics: &[ast::GenericParam]) -> Self {
        let hidden = ast::generic_names(generics);
        let own = self.own.iter().copied().filter(|name| !hidden.iter().any(|param| param == name));
        Self { own: own.collect(), qualifier: self.qualifier.clone() }
    }

    pub(crate) fn signature(&self, function: &FnDecl, lending: &Lending) -> FunctionSignature {
        let names = self.inside(&function.generics);
        let mut signature = FunctionSignature::of(function, lending);
        signature.params.iter_mut().chain(&mut signature.return_ty).for_each(|ty| names.qualify(ty));
        signature
    }

    pub(crate) fn qualified(&self, ty: &Ty) -> Ty {
        let mut ty = ty.clone();
        self.qualify(&mut ty);
        ty
    }

    fn qualify(&self, ty: &mut Ty) {
        match ty {
            Ty::Path(path, _) => self.qualify_path(path),
            Ty::Generic { path, args, .. } => {
                self.qualify_path(path);
                args.iter_mut().for_each(|arg| self.qualify(arg));
            }
            Ty::Tuple(items, _) | Ty::Array(items, _) => items.iter_mut().for_each(|item| self.qualify(item)),
            Ty::Slice(ty, _) | Ty::Borrow { ty, .. } | Ty::RawPointer { ty, .. } | Ty::AssocBinding(_, ty, _) => {
                self.qualify(ty)
            }
            Ty::Fn { params, return_ty, .. } => {
                params.iter_mut().chain(return_ty.as_deref_mut()).for_each(|ty| self.qualify(ty));
            }
            Ty::Dyn { .. }
            | Ty::Infer(_)
            | Ty::Never(_)
            | Ty::Const(..)
            | Ty::DynDim(_)
            | Ty::Expand(..)
            | Ty::Existential(..)
            | Ty::Splice(..) => {}
        }
    }

    fn qualify_path(&self, path: &mut Vec<String>) {
        if let [name] = path.as_slice()
            && self.own.contains(name.as_str())
        {
            path.splice(0..0, self.qualifier.iter().cloned());
        }
    }
}
