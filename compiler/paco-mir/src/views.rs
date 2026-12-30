//! `&mut []T` changes elements and never replaces the buffer it views (RFC
//! 0009, arrays and slices). The type checker rejects `*r = other` where it
//! sees the `[]T`; this finds the same write in a generic function, once its
//! type parameter is known to be a `[]T`.

use paco_diag::Diagnostic;
use paco_span::Span;
use paco_types::Type;

use crate::autodiff::place_type;
use crate::{Body, Operand, Place, Statement, Terminator, TypeLayouts};

/// One `PACO-E0307` for each call in `bodies` of a function that replaces a
/// buffer through a borrow of it.
pub fn check_replacements(bodies: &[(String, Body)], layouts: &TypeLayouts<'_>) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    let mut seen = Vec::new();
    for (name, body) in bodies {
        let is_view = |operand: &Operand| {
            let (Operand::Copy(place) | Operand::Move(place)) = operand else { return false };
            is_slice_borrow(&place_type(body, place, layouts))
        };
        for (index, block) in body.blocks.iter().enumerate() {
            let assigned = block.statements.iter().enumerate().filter_map(|(at, statement)| match statement {
                Statement::Assign(Place::Deref { address, ty: Type::Slice(_) }, _) if is_view(address) => {
                    Some(body.statement_span(index, at))
                }
                _ => None,
            });
            let replaced = match &block.terminator {
                Terminator::Call { target, args, .. } if target.0 == "value_replace" && is_view(&args[0]) => {
                    Some(body.terminator_span(index))
                }
                _ => None,
            };
            for replaced_at in assigned.chain(replaced) {
                let calls = calls_of(name, bodies);
                let places = if calls.is_empty() { vec![replaced_at] } else { calls };
                for span in places {
                    if !seen.contains(&(span, replaced_at)) {
                        seen.push((span, replaced_at));
                        found.push(replacement(span, replaced_at));
                    }
                }
            }
        }
    }
    found
}

fn is_slice_borrow(ty: &Type) -> bool {
    matches!(ty, Type::Borrow { ty, .. } if matches!(ty.as_ref(), Type::Slice(_)))
}

fn replacement(span: Span, replaced_at: Span) -> Diagnostic {
    let error = Diagnostic::error(
        "PACO-E0307",
        span,
        "this replaces a `[]T` through a `&mut` borrow: a `&mut []T` only changes elements; assign to the owner instead",
    );
    if span == replaced_at { error } else { error.with_secondary(replaced_at, "the generic function replaces it here") }
}

/// Where `bodies` call the function named `name`.
fn calls_of(name: &str, bodies: &[(String, Body)]) -> Vec<Span> {
    let mut spans = Vec::new();
    for (_, body) in bodies {
        for (index, block) in body.blocks.iter().enumerate() {
            if matches!(&block.terminator, Terminator::Call { target, .. } if target.0 == name) {
                spans.push(body.terminator_span(index));
            }
        }
    }
    spans
}
