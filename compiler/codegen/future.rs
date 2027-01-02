//! Async functions own their lexical slots and expression operands in a
//! runtime frame. Native stack buffers exist only for the current poll.
use super::*;
use crate::semantic::AsyncCallee;
use std::fmt::Write;

pub(super) fn emit(text: &mut String, id: usize, function: &Function) {
    let params = (0..function.parameters)
        .map(|p| format!("ptr %p{p}"))
        .collect::<Vec<_>>()
        .join(", ");
    let count = function.slots + function.registers;
    writeln!(text,"define ptr @function{id}({params}) {{\nentry:\n  %frame = call ptr @hydrogen_future_new_v1(ptr @poll{id}, ptr @destroy{id}, i64 {count})").unwrap();
    for p in 0..function.parameters {
        writeln!(text,"  %arg{p} = call ptr @hydrogen_retain(ptr %p{p})\n  call void @hydrogen_future_set_v1(ptr %frame, i64 {p}, ptr %arg{p})").unwrap();
    }
    writeln!(text,"  ret ptr %frame\n}}\ndefine internal void @destroy{id}(ptr %frame) {{\n  call void @hydrogen_future_free_v1(ptr %frame)\n  ret void\n}}").unwrap();
    for block in &function.blocks {
        if let Terminator::Suspend { resume, live, .. } = &block.terminator
            && !live.is_empty()
        {
            let slots = live
                .iter()
                .map(|slot| format!("i64 {slot}"))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(
                text,
                "@live{id}_{resume} = private constant [{} x i64] [{slots}]",
                live.len()
            )
            .unwrap();
        }
    }
    writeln!(text,"define internal i32 @poll{id}(ptr %frame, ptr %ctx, ptr %out) {{\nentry:\n  call void @hydrogen_enter(i32 {})\n  %value = alloca ptr, align 8",function.line).unwrap();
    for instruction in function.blocks.iter().flat_map(|block| &block.instructions) {
        if let Instruction::Call(r, Callee::Builtin(_), args, _) | Instruction::List(r, args, _) =
            instruction
            && !args.is_empty()
        {
            writeln!(text, "  %args{r} = alloca [{} x ptr], align 8", args.len()).unwrap();
        }
    }
    text.push_str("  %pc = call i64 @hydrogen_future_pc_v1(ptr %frame)\n  switch i64 %pc, label %invalid [\n    i64 0, label %b0\n");
    for block in &function.blocks {
        if let Terminator::Suspend { resume, .. } = block.terminator {
            writeln!(text, "    i64 {resume}, label %poll{resume}").unwrap();
        }
    }
    text.push_str(
        "  ]\ninvalid:\n  unreachable\npending:\n  call void @hydrogen_leave()\n  ret i32 0\n",
    );
    let mut emitter = Emitter {
        text,
        id,
        slots: function.slots,
        serial: 0,
        scratch: 0,
    };
    for (index, block) in function.blocks.iter().enumerate() {
        writeln!(emitter.text, "b{index}:").unwrap();
        for instruction in &block.instructions {
            emitter.instruction(instruction);
        }
        emitter.terminate(index, &block.terminator);
    }
    emitter.text.push_str("}\n");
}

struct Emitter<'a> {
    text: &'a mut String,
    id: usize,
    slots: usize,
    serial: usize,
    scratch: usize,
}

fn operand(text: &mut String, serial: &mut usize, slot: usize, operation: &str) -> String {
    let name = format!("%v{serial}");
    *serial += 1;
    writeln!(
        text,
        "  {name} = call ptr @hydrogen_future_{operation}_v1(ptr %frame, i64 {slot})"
    )
    .unwrap();
    name
}

impl Emitter<'_> {
    fn take(&mut self, r: Register) -> String {
        operand(self.text, &mut self.serial, self.slots + r, "take")
    }

    fn set(&mut self, slot: usize, value: &str) {
        writeln!(
            self.text,
            "  call void @hydrogen_future_set_v1(ptr %frame, i64 {slot}, ptr {value})"
        )
        .unwrap();
    }

    fn instruction(&mut self, inst: &Instruction) {
        let dest = match inst {
            Instruction::Store(slot, r) => {
                let value = self.take(*r);
                self.set(*slot, &value);
                return;
            }
            Instruction::Clear(slot) => {
                self.set(*slot, "null");
                return;
            }
            Instruction::Drop(r) => {
                self.set(self.slots + r, "null");
                return;
            }
            Instruction::Load(r, slot) => {
                let value = operand(self.text, &mut self.serial, *slot, "borrow");
                writeln!(
                    self.text,
                    "  %r{r} = call ptr @hydrogen_retain(ptr {value})"
                )
                .unwrap();
                *r
            }
            Instruction::Next(r, iterator, item, line) => {
                let iter = operand(self.text, &mut self.serial, *iterator, "borrow");
                writeln!(self.text,"  store ptr null, ptr %value\n  %ready{r} = call i32 @hydrogen_next(ptr {iter}, ptr %value, i32 {line})\n  %item{r} = load ptr, ptr %value\n  %r{r} = call ptr @hydrogen_bool(i32 %ready{r})").unwrap();
                self.set(*item, &format!("%item{r}"));
                *r
            }
            Instruction::Phi(..) => unreachable!("async short-circuit results use a slot"),
            _ => {
                let mut loads = String::new();
                let mut operation = String::new();
                emit_value(&mut operation, self.id, inst, &mut self.scratch, |r| {
                    operand(&mut loads, &mut self.serial, self.slots + r, "borrow")
                });
                self.text.push_str(&loads);
                self.text.push_str(&operation);
                match inst {
                    Instruction::Print(..) => return,
                    Instruction::Constant(r, ..)
                    | Instruction::Unary(r, ..)
                    | Instruction::Binary(r, ..)
                    | Instruction::Call(r, ..)
                    | Instruction::List(r, ..)
                    | Instruction::Item(r, ..)
                    | Instruction::SetItem(r, ..)
                    | Instruction::Boolean(r, ..)
                    | Instruction::Iterator(r, ..) => *r,
                    _ => unreachable!(),
                }
            }
        };
        self.set(self.slots + dest, &format!("%r{dest}"));
    }

    fn terminate(&mut self, index: usize, term: &Terminator) {
        match term {
            Terminator::Jump(target) => writeln!(self.text, "  br label %b{target}").unwrap(),
            Terminator::Branch(r, yes, no, line) => {
                let value = self.take(*r);
                writeln!(self.text,"  %condition{index} = call i32 @hydrogen_truth(ptr {value}, i32 {line})\n  call void @hydrogen_drop(ptr {value})\n  %test{index} = icmp ne i32 %condition{index}, 0\n  br i1 %test{index}, label %b{yes}, label %b{no}").unwrap();
            }
            Terminator::Return(r) => {
                let value = self.take(*r);
                writeln!(
                    self.text,
                    "  store ptr {value}, ptr %out\n  call void @hydrogen_leave()\n  ret i32 1"
                )
                .unwrap();
            }
            Terminator::Suspend {
                callee,
                args,
                result,
                resume,
                live,
            } => {
                let values = args.iter().map(|r| self.take(*r)).collect::<Vec<_>>();
                let callee = match callee {
                    AsyncCallee::User(id) => format!("function{id}"),
                    AsyncCallee::ReadChunk => "hydrogen_swift_read_async_v1".into(),
                };
                let parameters = values
                    .iter()
                    .map(|v| format!("ptr {v}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                writeln!(
                    self.text,
                    "  %child{resume} = call ptr @{callee}({parameters})"
                )
                .unwrap();
                for value in values.into_iter().rev() {
                    writeln!(self.text, "  call void @hydrogen_drop(ptr {value})").unwrap();
                }
                let live_ptr = if live.is_empty() {
                    "null".into()
                } else {
                    format!("@live{}_{resume}", self.id)
                };
                writeln!(self.text,"  call void @hydrogen_future_suspend_v1(ptr %frame, ptr %child{resume}, i64 {resume}, ptr {live_ptr}, i64 {}, i64 {})\n  br label %poll{resume}\npoll{resume}:\n  %status{resume} = call i32 @hydrogen_future_child_v1(ptr %frame, ptr %ctx, ptr %value)\n  %childready{resume} = icmp eq i32 %status{resume}, 1\n  br i1 %childready{resume}, label %resume{resume}, label %pending\nresume{resume}:\n  %result{resume} = load ptr, ptr %value",live.len(),self.slots).unwrap();
                self.set(self.slots + result, &format!("%result{resume}"));
                writeln!(self.text, "  br label %b{resume}").unwrap();
            }
            Terminator::Unreachable => self.text.push_str("  unreachable\n"),
        }
    }
}
