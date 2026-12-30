//! `#[repr(...)]`: which layout a struct or enum asks for, and the integer
//! value of each variant of an enum that has one.

use std::collections::{HashMap, HashSet};

use paco_diag::Diagnostic;
use paco_span::Span;
use paco_syntax::ast::{self, Attribute, AttributeArg, BinaryOp, EnumDecl, Expr, Item, Literal, Module, UnaryOp};

use crate::{IntWidth, Type};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Repr {
    /// No `#[repr]`: the layout is the compiler's choice.
    #[default]
    Default,
    /// `#[repr(C)]`.
    C,
    /// `#[repr(u8)]` and the like, on an enum.
    Int(IntWidth),
}

impl Repr {
    /// The integer an enum with this repr is stored as; C's `enum` is an `int`.
    pub fn enum_width(self) -> Option<IntWidth> {
        match self {
            Repr::Default => None,
            Repr::C => Some(IntWidth::I32),
            Repr::Int(width) => Some(width),
        }
    }
}

fn error(span: Span, message: impl Into<String>) -> Box<Diagnostic> {
    Box::new(Diagnostic::error("PACO-E0375", span, message))
}

fn repr_of(attrs: &[Attribute]) -> Result<Repr, Box<Diagnostic>> {
    let mut reprs = attrs.iter().filter(|attr| attr.name == "repr");
    let Some(attr) = reprs.next() else { return Ok(Repr::Default) };
    if let Some(second) = reprs.next() {
        return Err(error(second.span, "a type takes one `#[repr]`"));
    }
    let [AttributeArg::Path(path, span)] = attr.args.as_slice() else {
        return Err(error(attr.span, "`#[repr]` takes one argument: `C`, or an integer type on an enum"));
    };
    match path.as_slice() {
        [name] if name == "C" => Ok(Repr::C),
        [name] => IntWidth::from_name(name).map(Repr::Int).ok_or_else(|| {
            error(*span, format!("unknown representation `{name}`; use `C`, or an integer type on an enum"))
        }),
        _ => Err(error(*span, "`#[repr]` takes `C`, or an integer type on an enum")),
    }
}

pub fn struct_repr(attrs: &[Attribute]) -> Result<Repr, Box<Diagnostic>> {
    match repr_of(attrs)? {
        Repr::Int(width) => {
            let span = attrs.iter().find(|attr| attr.name == "repr").map_or(Span::new_root(0, 0), |attr| attr.span);
            Err(error(span, format!("`#[repr({})]` applies to an enum; a struct takes `#[repr(C)]`", width.name())))
        }
        repr => Ok(repr),
    }
}

/// The module-level constants a variant's value may name.
pub type Consts<'a> = HashMap<&'a str, &'a Expr>;

pub fn module_consts(module: &Module) -> Consts<'_> {
    module
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Const(decl) => Some((decl.name.as_str(), &decl.value)),
            _ => None,
        })
        .collect()
}

/// An enum's integer type and the value of each variant, in declaration
/// order; `None` without a `#[repr]`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnumRepr {
    pub width: IntWidth,
    pub values: Vec<i128>,
}

pub fn enum_repr(decl: &EnumDecl, consts: &Consts<'_>) -> Result<Option<EnumRepr>, Box<Diagnostic>> {
    let Some(width) = repr_of(&decl.attrs)?.enum_width() else {
        return match decl.variants.iter().find(|variant| variant.discriminant.is_some()) {
            Some(variant) => Err(Box::new(
                error(
                    variant.span,
                    format!("variant `{}` has a value, but `{}` has no `#[repr]`", variant.name, decl.name),
                )
                .with_note("only an enum with `#[repr(C)]` or an integer `#[repr]` has values a program can see"),
            )),
            None => Ok(None),
        };
    };
    if let Some(variant) = decl.variants.iter().find(|variant| variant.fields != ast::VariantFields::Unit) {
        return Err(error(
            variant.span,
            format!("`#[repr]` needs an enum without payloads, and variant `{}` has one", variant.name),
        ));
    }
    if decl.variants.is_empty() {
        return Err(error(decl.span, format!("`#[repr]` needs a variant, and `{}` has none", decl.name)));
    }
    let mut values: Vec<i128> = Vec::with_capacity(decl.variants.len());
    let mut seen: HashMap<i128, &str> = HashMap::new();
    for variant in &decl.variants {
        let value = match &variant.discriminant {
            Some(expr) => evaluate(expr, consts, &mut HashSet::new()).ok_or_else(|| {
                Box::new(Diagnostic::error(
                    "PACO-E0318",
                    variant.span,
                    format!("the value of variant `{}` is not a constant integer", variant.name),
                ))
            })?,
            None => values.last().map_or(0, |previous| previous + 1),
        };
        let (min, max) = width.range();
        if !(min..=max).contains(&value) {
            return Err(Box::new(Diagnostic::error(
                "PACO-E0329",
                variant.span,
                format!(
                    "the value `{value}` of variant `{}` does not fit in `{}` (range {min}..={max})",
                    variant.name,
                    width.name()
                ),
            )));
        }
        if let Some(first) = seen.insert(value, &variant.name) {
            return Err(error(
                variant.span,
                format!("variants `{first}` and `{}` have the same value `{value}`", variant.name),
            ));
        }
        values.push(value);
    }
    Ok(Some(EnumRepr { width, values }))
}

/// Integer literals, module constants and arithmetic on them. `visiting`
/// holds the constants being expanded, so a cyclic one ends.
fn evaluate(expr: &Expr, consts: &Consts<'_>, visiting: &mut HashSet<String>) -> Option<i128> {
    match expr {
        Expr::Literal(Literal::Int(value), _) => Some(i128::from(*value)),
        Expr::Ident(name, _) => {
            if !visiting.insert(name.clone()) {
                return None;
            }
            let value = evaluate(consts.get(name.as_str())?, consts, visiting);
            visiting.remove(name);
            value
        }
        Expr::Unary { op, expr, .. } => {
            let value = evaluate(expr, consts, visiting)?;
            match op {
                UnaryOp::Neg => value.checked_neg(),
                _ => None,
            }
        }
        Expr::Binary { op, left, right, .. } => {
            let left = evaluate(left, consts, visiting)?;
            let right = evaluate(right, consts, visiting)?;
            match op {
                BinaryOp::Add => left.checked_add(right),
                BinaryOp::Sub => left.checked_sub(right),
                BinaryOp::Mul => left.checked_mul(right),
                BinaryOp::Div => left.checked_div(right),
                BinaryOp::Rem => left.checked_rem(right),
                BinaryOp::BitAnd => Some(left & right),
                BinaryOp::BitOr => Some(left | right),
                BinaryOp::BitXor => Some(left ^ right),
                // Beyond 64 bits nothing fits an enum's integer type.
                BinaryOp::Shl if (0..64).contains(&right) => left.checked_mul(1i128 << right),
                BinaryOp::Shr if (0..64).contains(&right) => Some(left >> right),
                _ => None,
            }
        }
        _ => None,
    }
}

/// How each user type is represented, by the name a [`Type`] carries.
#[derive(Default)]
pub(crate) struct Reprs(HashMap<String, Repr>);

impl Reprs {
    /// Records `module`'s types; a later module's plain name wins. An invalid
    /// `#[repr]` is reported where the type is declared and counts as none.
    pub(crate) fn add_module(&mut self, module: &Module, qualifier: &str) {
        for item in &module.items {
            let (name, repr) = match item {
                Item::Struct(decl) => (&decl.name, struct_repr(&decl.attrs)),
                Item::Enum(decl) => (&decl.name, repr_of(&decl.attrs)),
                _ => continue,
            };
            let repr = repr.unwrap_or_default();
            self.0.insert(name.clone(), repr);
            if !qualifier.is_empty() {
                self.0.insert(format!("{qualifier}::{name}"), repr);
            }
        }
    }

    pub(crate) fn of(&self, ty: &Type) -> Repr {
        match ty {
            Type::Struct(name, _) | Type::Enum(name, _) => self.named(name),
            _ => Repr::Default,
        }
    }

    pub(crate) fn named(&self, name: &str) -> Repr {
        self.0.get(name).copied().unwrap_or_default()
    }

    /// The integer type a field-less enum with a `#[repr]` is stored as.
    pub(crate) fn enum_width(&self, ty: &Type) -> Option<IntWidth> {
        matches!(ty, Type::Enum(..)).then(|| self.of(ty).enum_width()).flatten()
    }

    /// Whether `ty` may cross the C boundary by value.
    pub(crate) fn passes_to_c(&self, ty: &Type) -> bool {
        match ty {
            Type::Int(_) | Type::Bool | Type::RawPointer { .. } | Type::Fn(_, _, Some(_), ..) => true,
            // The narrower formats have no register class the backends agree
            // on with a C compiler.
            Type::Float(width) => width.bytes() >= 4,
            _ => self.enum_width(ty).is_some(),
        }
    }

    /// Whether C can read a field of type `ty`.
    pub(crate) fn readable_in_c(&self, ty: &Type) -> bool {
        matches!(ty, Type::Float(_)) || matches!(ty, Type::Struct(..)) && self.of(ty) == Repr::C || self.passes_to_c(ty)
    }
}
