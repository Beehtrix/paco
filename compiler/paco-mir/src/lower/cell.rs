//! `Rc`, `Arc` and the cells: their methods, and using a value through an
//! `Rc` (spec §3, "Escape hatch: reference counting").
//!
//! A cell is one allocation, `[count, lock, value]`. The lock word of a
//! `Mutex` or an `RwLock` is a spin lock; a `RefCell` counts its readers there,
//! or has [`REF_CELL_UPDATING`].

use super::*;
use crate::glue::{CELL_LOCK_OFFSET, CellGuard, REF_CELL_UPDATING};

const I64: Type = Type::Int(IntWidth::I64);
const REF_CELL_BORROWED: &str = "`RefCell` is already borrowed";

/// A cell method, by the access it needs.
#[derive(Clone, Copy)]
enum Access {
    Read,
    Update,
}

impl Lowerer<'_> {
    pub(super) fn is_cell_type(&self, type_name: &str) -> bool {
        matches!(type_name, "Rc" | "Arc" | "Cell" | "RefCell" | "Mutex" | "RwLock")
            && self.registry.struct_field_order(type_name).is_none()
    }

    /// Whether `type_name`, erased or not, is a counted pointer, whose `clone`
    /// makes another owner.
    pub(super) fn is_counted(&self, type_name: &str) -> bool {
        let owner = paco_types::dyn_owner_of(type_name).unwrap_or(type_name);
        matches!(owner, "Rc" | "Arc") && self.is_cell_type(owner)
    }

    pub(super) fn cell_call(&mut self, op: &str, args: Vec<Operand>, ty: Type) -> Operand {
        self.emit_call(CallTarget(format!("$cell::{op}")), args, ty)
    }

    pub(super) fn lower_cell_method(
        &mut self,
        type_name: &str,
        method: &str,
        receiver: &Expr,
        args: &[Expr],
        call_expr: &Expr,
    ) -> Operand {
        if paco_types::dyn_owner_of(type_name).is_some() {
            let held = strip_borrow(&self.type_of(receiver)).clone();
            return self.lower_dyn_owner_method(method, receiver, held);
        }
        let handle = self.lower_handle_receiver(receiver);
        let ty = self.type_of(call_expr);
        match (type_name, method, args) {
            ("Rc" | "Arc", "get", []) => self.cell_call("value", vec![handle], ty),
            ("Rc" | "Arc", "clone" | "strong_count", []) | ("Cell", "get", []) => {
                self.cell_call(method, vec![handle], ty)
            }
            (_, "read", [f]) => self.lower_cell_access(type_name, handle, Access::Read, f, ty),
            (_, "update", [f]) => self.lower_cell_access(type_name, handle, Access::Update, f, ty),
            (_, "set" | "replace", [value]) => {
                let value_ty = self.type_of(value);
                let old = self.lower_cell_replace(type_name, handle, value, value_ty.clone());
                if method == "replace" {
                    return old;
                }
                // Only now: a `drop` may use the cell.
                if let Operand::Move(Place::Local(old)) = old {
                    self.drop_local(old);
                }
                Operand::Constant(Constant::Unit)
            }
            _ => panic!("`{type_name}` has no method `{method}` of {} arguments", args.len()),
        }
    }

    /// `cell.read(f)` and `cell.update(f)`: `f` gets the value while a guard
    /// holds the access, which the guard's drop gives back, also when `f` panics.
    fn lower_cell_access(
        &mut self,
        type_name: &str,
        handle: Operand,
        access: Access,
        f: &Expr,
        result_ty: Type,
    ) -> Operand {
        let cell = self.cell_address(handle);
        let f_ty = self.type_of(f);
        let Type::Fn(params, ..) = &f_ty else { panic!("`{type_name}` takes a function, found {f_ty:?}") };
        let value_ty = params[0].clone();
        let closure = match self.lower_operand(f) {
            Operand::Copy(place) | Operand::Move(place) => place,
            operand => {
                let local = self.declare_local(None, f_ty.clone(), false);
                self.push(Statement::Assign(Place::Local(local), Rvalue::Use(operand)));
                Place::Local(local)
            }
        };
        let guard = match (type_name, access) {
            ("RefCell", Access::Read) => {
                let (address, state) = self.ref_cell_state(cell);
                self.panic_unless(BinOp::Ge, state);
                let readers = self.offset_address(state, 1);
                self.store_state(address, Operand::Copy(Place::Local(readers)));
                CellGuard::Reader
            }
            ("RefCell", Access::Update) => {
                let (address, state) = self.ref_cell_state(cell);
                self.panic_unless(BinOp::Eq, state);
                self.store_state(address, Operand::Constant(Constant::Int(REF_CELL_UPDATING, IntWidth::I64)));
                CellGuard::Writer
            }
            _ => {
                self.cell_call("lock", vec![Operand::Copy(Place::Local(cell))], Type::Unit);
                CellGuard::Lock
            }
        };
        let held = self.cell_call("guard", vec![Operand::Copy(Place::Local(cell))], guard.ty());
        let value = self.cell_call("value", vec![Operand::Copy(Place::Local(cell))], value_ty);
        let result = self.call_closure(closure, vec![value], result_ty);
        if let Operand::Move(Place::Local(held)) = held {
            self.drop_local(held);
        }
        result
    }

    /// Puts `value` in the cell and gives back what was there. The access lasts
    /// only for the swap.
    fn lower_cell_replace(&mut self, type_name: &str, handle: Operand, value: &Expr, ty: Type) -> Operand {
        let cell = self.cell_address(handle);
        let value = self.lower_operand(value);
        let value = self.detach(value, ty.clone());
        let locks = matches!(type_name, "Mutex" | "RwLock");
        if type_name == "RefCell" {
            let (_, state) = self.ref_cell_state(cell);
            self.panic_unless(BinOp::Eq, state);
        }
        if locks {
            self.cell_call("lock", vec![Operand::Copy(Place::Local(cell))], Type::Unit);
        }
        let old = self.cell_call("replace", vec![Operand::Copy(Place::Local(cell)), value], ty);
        if locks {
            self.cell_call("unlock", vec![Operand::Copy(Place::Local(cell))], Type::Unit);
        }
        old
    }

    /// The address of the cell a handle points to, read once.
    fn cell_address(&mut self, handle: Operand) -> Local {
        match self.cell_call("address", vec![handle], I64) {
            Operand::Copy(Place::Local(cell)) => cell,
            other => panic!("an address is a local, not {other:?}"),
        }
    }

    /// The address of a `RefCell`'s state, and the state.
    fn ref_cell_state(&mut self, cell: Local) -> (Local, Local) {
        let address = self.offset_address(cell, i64::from(CELL_LOCK_OFFSET));
        let state = self.declare_local(None, I64, false);
        self.push(Statement::Assign(
            Place::Local(state),
            Rvalue::Load { address: Operand::Copy(Place::Local(address)), ty: I64 },
        ));
        (address, state)
    }

    fn store_state(&mut self, address: Local, value: Operand) {
        self.push(Statement::Store { address: Operand::Copy(Place::Local(address)), value, ty: I64 });
    }

    /// Panics unless `state op 0`.
    fn panic_unless(&mut self, op: BinOp, state: Local) {
        let free = self.compare_place(op, &Place::Local(state), Constant::Int(0, IntWidth::I64));
        let borrowed = self.reserve_block();
        self.branch_unless(free, borrowed);
        let accessed = self.current;
        self.switch_to(borrowed);
        self.lower_panic(Operand::Constant(Constant::Str(REF_CELL_BORROWED.to_string())));
        self.switch_to(accessed);
    }

    /// Lowers `then` with `expr`, a receiver or a field base, standing for a
    /// `&` of the value in the `Rc`s and `Arc`s around it.
    pub(super) fn through_shared<R>(&mut self, expr: &Expr, then: impl FnOnce(&mut Self) -> R) -> R {
        let key = expr.node();
        let count = match self.typed.seen_through().get(key) {
            Some(count) if !self.seen_through.contains_key(key) => *count,
            _ => return then(self),
        };
        let mut handle = self.lower_handle_receiver(expr);
        let mut ty = strip_borrow(&self.symbolic_type_of(expr)).clone();
        let mut previous = None;
        for layer in 1..=count {
            let value_ty = paco_types::see_through(&ty, 1).clone();
            let borrow_ty = Type::Borrow { mutable: false, ty: Box::new(value_ty.clone()) };
            let erased = paco_types::erase_symbolic(&borrow_ty);
            let value = if self.boxed(&ty).is_some() {
                let place = Place::Deref { address: Box::new(handle), ty: paco_types::erase_symbolic(&value_ty) };
                let local = self.declare_local(None, erased, false);
                self.push(Statement::Assign(Place::Local(local), Rvalue::Ref { place, mutable: false }));
                Operand::Copy(Place::Local(local))
            } else {
                self.cell_call("value", vec![handle], erased)
            };
            if layer == count {
                let (Operand::Copy(mut place) | Operand::Move(mut place)) = value else {
                    panic!("a borrow is a place")
                };
                let mut used_as = borrow_ty;
                if let Type::Borrow { ty: inner, .. } = &value_ty {
                    used_as = Type::Borrow { mutable: false, ty: inner.clone() };
                    let ty = paco_types::erase_symbolic(&used_as);
                    place = Place::Deref { address: Box::new(Operand::Copy(place)), ty: ty.clone() };
                    place = Place::Local(self.place_as_local_alias(place, ty));
                }
                previous = self.evaluated_places.insert(key, place);
                self.seen_through.insert(key, used_as);
                break;
            }
            handle = Self::follow_handle(value, paco_types::erase_symbolic(&borrow_ty));
            ty = strip_borrow(&value_ty).clone();
        }
        let result = then(self);
        self.evaluated_places.remove(key);
        if let Some(place) = previous {
            self.evaluated_places.insert(key, place);
        }
        self.seen_through.remove(key);
        result
    }
}
