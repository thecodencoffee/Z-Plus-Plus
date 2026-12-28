//! Control-flow IR. Registers own runtime values; instructions explicitly transfer/release them.
use crate::{
    ast::{BinaryOp, UnaryOp},
    semantic::{self as h, Callee},
    source::{SourceFile, Span},
};
pub type Register = usize;
#[derive(Debug)]
pub struct Module {
    pub functions: Vec<Function>,
}
#[derive(Debug)]
pub struct Function {
    pub asynchronous: bool,
    pub registers: usize,
    pub name: String,
    pub parameters: usize,
    pub slots: usize,
    pub line: u32,
    pub blocks: Vec<Block>,
}
#[derive(Debug)]
pub struct Block {
    pub instructions: Vec<Instruction>,
    pub terminator: Terminator,
}
#[derive(Debug)]
pub enum Constant {
    Number(String),
    Text(String),
    Boolean(bool),
    Nothing,
}
#[derive(Debug)]
pub enum Instruction {
    Constant(Register, Constant, u32),
    Load(Register, usize),
    Store(usize, Register),
    Clear(usize),
    Drop(Register),
    Unary(Register, UnaryOp, Register, u32),
    Binary(Register, BinaryOp, Register, Register, u32),
    Call(Register, Callee, Vec<Register>, u32),
    List(Register, Vec<Register>, u32),
    Item(Register, Register, Register, u32),
    SetItem(Register, Register, Register, Register, u32),
    Print(Register, u32),
    Boolean(Register, Register, u32),
    Phi(Register, Vec<(Register, usize)>),
    Iterator(Register, Register, u32),
    Next(Register, usize, usize, u32),
}
#[derive(Debug)]
pub enum Terminator {
    Jump(usize),
    Branch(Register, usize, usize, u32),
    Suspend {
        callee: h::AsyncCallee,
        args: Vec<Register>,
        result: Register,
        resume: usize,
        live: Vec<usize>,
    },
    Return(Register),
    Unreachable,
}
pub fn lower(module: &h::Module, source: &SourceFile) -> Module {
    lower_sources(module, &[source])
}
pub fn lower_sources(module: &h::Module, sources: &[&SourceFile]) -> Module {
    Module {
        functions: module
            .functions
            .iter()
            .map(|f| {
                let mut b = Builder {
                    sources,
                    async_slots: f.asynchronous.then_some(f.slots),
                    blocks: vec![empty_block()],
                    current: Some(0),
                    next_register: 0,
                    scopes: Vec::new(),
                    loops: Vec::new(),
                };
                b.body(&f.body);
                if b.current.is_some() {
                    let r = b.constant(Constant::Nothing, 1);
                    b.end(Terminator::Return(r));
                }
                if f.asynchronous {
                    suspension_liveness(&mut b.blocks);
                }
                Function {
                    asynchronous: f.asynchronous,
                    registers: b.next_register,
                    name: f.name.clone(),
                    parameters: f.parameters,
                    slots: b.async_slots.unwrap_or(f.slots),
                    line: b.line(f.span),
                    blocks: b.blocks,
                }
            })
            .collect(),
    }
}
fn empty_block() -> Block {
    Block {
        instructions: Vec::new(),
        terminator: Terminator::Unreachable,
    }
}
struct Builder<'a> {
    async_slots: Option<usize>,
    sources: &'a [&'a SourceFile],
    blocks: Vec<Block>,
    current: Option<usize>,
    next_register: usize,
    scopes: Vec<Vec<usize>>,
    loops: Vec<(usize, usize, usize)>,
}
impl Builder<'_> {
    fn line(&self, span: Span) -> u32 {
        self.sources
            .iter()
            .find(|s| s.id == span.source)
            .unwrap_or(&self.sources[0])
            .position(span.start)
            .0 as u32
            + 1
    }
    fn register(&mut self) -> Register {
        let r = self.next_register;
        self.next_register += 1;
        r
    }
    fn emit(&mut self, i: Instruction) {
        self.blocks[self.current.unwrap()].instructions.push(i);
    }
    fn end(&mut self, t: Terminator) {
        let block = self.current.take().unwrap();
        self.blocks[block].terminator = t;
    }
    fn block(&mut self) -> usize {
        let id = self.blocks.len();
        self.blocks.push(empty_block());
        id
    }
    fn constant(&mut self, c: Constant, line: u32) -> Register {
        let r = self.register();
        self.emit(Instruction::Constant(r, c, line));
        r
    }
    fn clear_scopes(&mut self, from: usize) {
        let locals: Vec<_> = self.scopes[from..].iter().flatten().copied().collect();
        for slot in locals {
            self.emit(Instruction::Clear(slot));
        }
    }
    fn body(&mut self, body: &h::Block) {
        self.scopes.push(body.locals.clone());
        for s in &body.statements {
            if self.current.is_none() {
                break;
            }
            let line = self.line(s.span);
            match &s.kind {
                h::StatementKind::Store(slot, e) => {
                    let r = self.expr(e);
                    self.emit(Instruction::Store(*slot, r));
                }
                h::StatementKind::SetItem(slot, index, value) => {
                    let collection = self.register();
                    self.emit(Instruction::Load(collection, *slot));
                    let i = self.expr(index);
                    let v = self.expr(value);
                    let r = self.register();
                    self.emit(Instruction::SetItem(r, collection, i, v, line));
                    for x in [collection, i, v] {
                        self.emit(Instruction::Drop(x));
                    }
                    self.emit(Instruction::Store(*slot, r));
                }
                h::StatementKind::Print(e) => {
                    let r = self.expr(e);
                    self.emit(Instruction::Print(r, line));
                    self.emit(Instruction::Drop(r));
                }
                h::StatementKind::Evaluate(e) => {
                    let r = self.expr(e);
                    self.emit(Instruction::Drop(r));
                }
                h::StatementKind::Return(e) => {
                    let r = e
                        .as_ref()
                        .map(|e| self.expr(e))
                        .unwrap_or_else(|| self.constant(Constant::Nothing, line));
                    self.end(Terminator::Return(r));
                }
                h::StatementKind::If(c, y, n) => {
                    let r = self.expr(c);
                    let yes = self.block();
                    let no = self.block();
                    let merge = self.block();
                    self.end(Terminator::Branch(r, yes, no, line));
                    self.current = Some(yes);
                    self.body(y);
                    if self.current.is_some() {
                        self.end(Terminator::Jump(merge));
                    }
                    self.current = Some(no);
                    self.body(n);
                    if self.current.is_some() {
                        self.end(Terminator::Jump(merge));
                    }
                    self.current = Some(merge);
                }
                h::StatementKind::For(iterator, item, collection, body) => {
                    let collection = self.expr(collection);
                    let r = self.register();
                    self.emit(Instruction::Iterator(r, collection, line));
                    self.emit(Instruction::Drop(collection));
                    self.emit(Instruction::Store(*iterator, r));
                    self.scopes.push(vec![*iterator]);
                    let condition = self.block();
                    let enter = self.block();
                    let exit = self.block();
                    self.end(Terminator::Jump(condition));
                    self.current = Some(condition);
                    let ready = self.register();
                    self.emit(Instruction::Next(ready, *iterator, *item, line));
                    self.end(Terminator::Branch(ready, enter, exit, line));
                    self.loops.push((condition, exit, self.scopes.len()));
                    self.current = Some(enter);
                    self.body(body);
                    if self.current.is_some() {
                        self.end(Terminator::Jump(condition));
                    }
                    self.loops.pop();
                    self.current = Some(exit);
                    self.emit(Instruction::Clear(*iterator));
                    self.emit(Instruction::Clear(*item));
                    self.scopes.pop();
                }
                h::StatementKind::While(c, body) => {
                    let condition = self.block();
                    let enter = self.block();
                    let exit = self.block();
                    self.end(Terminator::Jump(condition));
                    self.current = Some(condition);
                    let r = self.expr(c);
                    self.end(Terminator::Branch(r, enter, exit, line));
                    self.loops.push((condition, exit, self.scopes.len()));
                    self.current = Some(enter);
                    self.body(body);
                    if self.current.is_some() {
                        self.end(Terminator::Jump(condition));
                    }
                    self.loops.pop();
                    self.current = Some(exit);
                }
                h::StatementKind::Break | h::StatementKind::Continue => {
                    let (condition, exit, depth) = *self.loops.last().unwrap();
                    self.clear_scopes(depth);
                    self.end(Terminator::Jump(
                        if matches!(s.kind, h::StatementKind::Break) {
                            exit
                        } else {
                            condition
                        },
                    ));
                }
            }
        }
        if self.current.is_some() {
            self.clear_scopes(self.scopes.len() - 1);
        }
        self.scopes.pop();
    }
    fn expr(&mut self, e: &h::Expr) -> Register {
        let line = self.line(e.span);
        if let h::ExprKind::Binary(op, l, r) = &e.kind
            && matches!(op, BinaryOp::And | BinaryOp::Or)
        {
            let left = self.expr(l);
            let evaluate = self.block();
            let short = self.block();
            let merge = self.block();
            self.end(if *op == BinaryOp::And {
                Terminator::Branch(left, evaluate, short, line)
            } else {
                Terminator::Branch(left, short, evaluate, line)
            });
            let slot = self.async_slots.as_mut().map(|next| {
                let slot = *next;
                *next += 1;
                slot
            });
            self.current = Some(short);
            let a = self.constant(Constant::Boolean(*op == BinaryOp::Or), line);
            if let Some(slot) = slot {
                self.emit(Instruction::Store(slot, a));
            }
            self.end(Terminator::Jump(merge));
            self.current = Some(evaluate);
            let value = self.expr(r);
            let b = self.register();
            self.emit(Instruction::Boolean(b, value, line));
            self.emit(Instruction::Drop(value));
            if let Some(slot) = slot {
                self.emit(Instruction::Store(slot, b));
            }
            let predecessor = self.current.unwrap();
            self.end(Terminator::Jump(merge));
            self.current = Some(merge);
            let result = self.register();
            if let Some(slot) = slot {
                self.emit(Instruction::Load(result, slot));
                self.emit(Instruction::Clear(slot));
            } else {
                self.emit(Instruction::Phi(result, vec![(a, short), (b, predecessor)]));
            }
            return result;
        }
        let result = self.register();
        match &e.kind {
            h::ExprKind::Number(s) => self.emit(Instruction::Constant(
                result,
                Constant::Number(s.clone()),
                line,
            )),
            h::ExprKind::Text(s) => self.emit(Instruction::Constant(
                result,
                Constant::Text(s.clone()),
                line,
            )),
            h::ExprKind::Boolean(b) => {
                self.emit(Instruction::Constant(result, Constant::Boolean(*b), line))
            }
            h::ExprKind::Nothing => {
                self.emit(Instruction::Constant(result, Constant::Nothing, line))
            }
            h::ExprKind::Local(slot) => self.emit(Instruction::Load(result, *slot)),
            h::ExprKind::Unary(op, e) => {
                let r = self.expr(e);
                self.emit(Instruction::Unary(result, *op, r, line));
                self.emit(Instruction::Drop(r));
            }
            h::ExprKind::Binary(op, l, r) => {
                let a = self.expr(l);
                let b = self.expr(r);
                self.emit(Instruction::Binary(result, *op, a, b, line));
                self.emit(Instruction::Drop(a));
                self.emit(Instruction::Drop(b));
            }
            h::ExprKind::Await(callee, args) => {
                let args = args.iter().map(|a| self.expr(a)).collect();
                let resume = self.block();
                self.end(Terminator::Suspend {
                    callee: *callee,
                    args,
                    result,
                    resume,
                    live: vec![],
                });
                self.current = Some(resume);
            }
            h::ExprKind::Call(c, args) => {
                let values: Vec<_> = args.iter().map(|a| self.expr(a)).collect();
                self.emit(Instruction::Call(result, *c, values.clone(), line));
                for r in values {
                    self.emit(Instruction::Drop(r));
                }
            }
            h::ExprKind::List(args) => {
                let values: Vec<_> = args.iter().map(|a| self.expr(a)).collect();
                self.emit(Instruction::List(result, values.clone(), line));
                for r in values {
                    self.emit(Instruction::Drop(r));
                }
            }
            h::ExprKind::Item(c, i) => {
                let c = self.expr(c);
                let i = self.expr(i);
                self.emit(Instruction::Item(result, c, i, line));
                self.emit(Instruction::Drop(c));
                self.emit(Instruction::Drop(i));
            }
        }
        result
    }
}

// A suspension owns its argument transfers and the preceding expression's
// still-live registers. Only slots loaded before their next definition
// need to survive. Iterator advancement reads the cursor and defines the item.
fn suspension_liveness(blocks: &mut [Block]) {
    use std::collections::BTreeSet;
    let mut before = vec![BTreeSet::new(); blocks.len()];
    loop {
        let mut changed = false;
        for (index, block) in blocks.iter().enumerate().rev() {
            let mut live = match block.terminator {
                Terminator::Jump(target) | Terminator::Suspend { resume: target, .. } => {
                    before[target].clone()
                }
                Terminator::Branch(_, yes, no, _) => {
                    before[yes].union(&before[no]).copied().collect()
                }
                _ => BTreeSet::new(),
            };
            for inst in block.instructions.iter().rev() {
                match inst {
                    Instruction::Load(_, slot) => {
                        live.insert(*slot);
                    }
                    Instruction::Store(slot, _) | Instruction::Clear(slot) => {
                        live.remove(slot);
                    }
                    Instruction::Next(_, iterator, item, _) => {
                        live.remove(item);
                        live.insert(*iterator);
                    }
                    _ => {}
                }
            }
            if live != before[index] {
                before[index] = live;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for block in blocks {
        if let Terminator::Suspend { resume, live, .. } = &mut block.terminator {
            live.extend(before[*resume].iter().copied());
        }
    }
}
