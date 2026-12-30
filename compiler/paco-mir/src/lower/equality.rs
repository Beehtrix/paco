//! Lowering of the `Eq` and `Hash` the compiler supplies itself: on tuples,
//! element by element, and on primitives when a bound reaches their methods.

use super::*;

/// Element `index` of the tuple at `base`.
pub(super) fn tuple_field(base: &Place, index: usize) -> Place {
    Place::Field { base: Box::new(base.clone()), field: index.to_string() }
}

impl Lowerer<'_> {
    /// `left == right`, or `left != right` when `ne`, for operands that are
    /// not a struct or an enum. Both are only read.
    pub(super) fn lower_native_eq(&mut self, ne: bool, left: &Expr, right: &Expr) -> Operand {
        let (left, ty) = self.lower_read_place(left, has_effects(right));
        let (right, _) = self.lower_read_place(right, false);
        let result = self.declare_local(None, Type::Bool, false);
        let differ = self.reserve_block();
        let done = self.reserve_block();
        self.branch_unless_equal(left, right, &ty, differ);
        for (block, equal) in [(None, true), (Some(differ), false)] {
            if let Some(block) = block {
                self.switch_to(block);
            }
            let value = Operand::Constant(Constant::Bool(equal != ne));
            self.push(Statement::Assign(Place::Local(result), Rvalue::Use(value)));
            self.finish_current(Terminator::Goto(done));
        }
        self.switch_to(done);
        Operand::Copy(Place::Local(result))
    }

    /// `hash` and `eq` on a type whose `Hash` and `Eq` the compiler supplies,
    /// unless a `methods` block declares the method; `None` for any other call.
    pub(super) fn lower_native_trait_method(
        &mut self,
        receiver: &Expr,
        receiver_ty: &Type,
        method: &str,
        args: &[Expr],
    ) -> Option<Operand> {
        let ty = strip_all_borrows(receiver_ty);
        let native =
            matches!(ty, Type::Int(_) | Type::Float(_) | Type::Bool | Type::Char | Type::String | Type::Tuple(_));
        if !native || self.registry.find_method_decl(&ty.name(), method).is_some() {
            return None;
        }
        match (method, args) {
            ("hash", []) => Some(self.lower_hash_of(receiver)),
            ("eq", [other]) => Some(self.lower_native_eq(false, receiver, other)),
            _ => None,
        }
    }

    /// Where to read the value of `expr`, and its type: the referent of a
    /// borrow. A value that copies is fixed here when `later_effects`, code
    /// that runs before the read, could change it; the borrow checker keeps
    /// any other from changing.
    pub(super) fn lower_read_place(&mut self, expr: &Expr, later_effects: bool) -> (Place, Type) {
        let ty = self.symbolic_type_of(expr);
        let erased = paco_types::erase_symbolic(&ty);
        let place = if matches!(erased, Type::Borrow { .. }) || later_effects && self.is_copy(&erased) {
            let value = self.lower_operand(expr);
            let held = self.declare_local(None, erased, false);
            self.push(Statement::Assign(Place::Local(held), Rvalue::Use(value)));
            Place::Local(held)
        } else {
            if later_effects {
                self.evaluate_place_operands(expr, true);
            }
            self.lower_place(expr)
        };
        let (place, ty, _) = follow_borrows(place, ty, None);
        (place, ty)
    }

    /// Continues in the current block only if the values at `left` and
    /// `right` are equal; otherwise jumps to `differ`.
    fn branch_unless_equal(&mut self, left: Place, right: Place, ty: &Type, differ: BasicBlockId) {
        let (left, _, _) = follow_borrows(left, ty.clone(), None);
        let (right, ty, _) = follow_borrows(right, ty.clone(), None);
        let equal = match &ty {
            Type::Tuple(items) => {
                for (index, item) in items.iter().enumerate() {
                    self.branch_unless_equal(tuple_field(&left, index), tuple_field(&right, index), item, differ);
                }
                return;
            }
            Type::Struct(..) | Type::Enum(..) => {
                let operands = vec![self.borrow_of(left, &ty), self.borrow_of(right, &ty)];
                self.call_operator_method(&ty, "eq", operands, Type::Bool)
            }
            _ => self.binary(BinOp::Eq, Operand::Copy(left), Operand::Copy(right), Type::Bool),
        };
        self.branch_unless(equal, differ);
    }

    pub(super) fn borrow_of(&mut self, place: Place, ty: &Type) -> (Operand, Type) {
        let ty = Type::Borrow { mutable: false, ty: Box::new(paco_types::erase_symbolic(ty)) };
        let borrow = self.declare_local(None, ty.clone(), false);
        self.push(Statement::Assign(Place::Local(borrow), Rvalue::Ref { mutable: false, place }));
        (Operand::Copy(Place::Local(borrow)), ty)
    }

    /// Calls `method` of a trait the compiler knows on the struct or enum
    /// `ty`; `operands` are the receiver and the arguments.
    pub(super) fn call_operator_method(
        &mut self,
        ty: &Type,
        method: &str,
        operands: Vec<(Operand, Type)>,
        result: Type,
    ) -> Operand {
        let Some(type_name) = type_name_of(ty) else { unreachable!("nominal types have a name") };
        let callee = self.callee(ty, &type_name, method, None);
        let (target, slots) = self.instance(&callee, &callee.args);
        let mut call_args = self.hidden_values(callee.owner, callee.function, &slots, &callee.args, &operands);
        call_args.extend(operands.into_iter().map(|(operand, _)| operand));
        self.emit_call(target, call_args, result)
    }
}

fn strip_all_borrows(mut ty: &Type) -> &Type {
    while let Type::Borrow { ty: referent, .. } = ty {
        ty = referent;
    }
    ty
}
