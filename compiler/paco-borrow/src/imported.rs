use std::collections::HashSet;

use paco_syntax::ast::{FnDecl, Item, Module, Ty};

use super::FunctionSignature;

/// What an imported module calls its own types by, and what the importer does:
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

    pub(crate) fn signature(&self, function: &FnDecl) -> FunctionSignature {
        let mut signature = FunctionSignature::from(function);
        signature.params.iter_mut().chain(&mut signature.return_ty).for_each(|ty| self.qualify(ty));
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
