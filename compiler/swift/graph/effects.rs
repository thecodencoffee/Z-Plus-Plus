//! Evaluate only registration facts. No application code or runtime builtins
//! execute here. Function contexts are keyed by resolved IDs and argument
//! facts. The worklist revisits callers when a callee summary changes.
use super::*;
use crate::{
    abi::Builtin,
    semantic::{Block, Callee, Expr as Hir, ExprKind as H, Function, StatementKind as St},
};
use std::{collections::VecDeque, sync::Arc};

#[derive(Clone, PartialEq)]
pub(super) struct Fact<'a> {
    pub span: Span,
    pub value: Value<'a>,
    size: usize,
}

#[derive(Clone, PartialEq)]
pub(super) enum Value<'a> {
    Unknown,
    Text(&'a str),
    Boolean(bool),
    List(Arc<[Fact<'a>]>),
    Record(&'a str, Arc<[Fact<'a>]>),
    Route(usize, Arc<[Fact<'a>]>),
}

impl Fact<'_> {
    fn unknown(span: Span) -> Self {
        Self {
            span,
            value: Value::Unknown,
            size: 1,
        }
    }
}

struct Context<'a> {
    id: usize,
    arguments: Vec<Fact<'a>>,
    callers: HashSet<usize>,
    result: Option<Fact<'a>>,
}

struct Analysis<'a> {
    functions: &'a [Function],
    contexts: Vec<Context<'a>>,
    pending: VecDeque<usize>,
    current: usize,
    remaining: usize,
    waiting: bool,
    unresolved: HashMap<usize, Vec<Fact<'a>>>,
    applications: Vec<Fact<'a>>,
}

impl<'a> Analysis<'a> {
    fn context(&mut self, id: usize, arguments: Vec<Fact<'a>>) -> usize {
        if let Some(index) = self
            .contexts
            .iter()
            .position(|ctx| ctx.id == id && ctx.arguments == arguments)
        {
            return index;
        }
        let index = self.contexts.len();
        self.contexts.push(Context {
            id,
            arguments,
            callers: HashSet::new(),
            result: None,
        });
        self.pending.push_back(index);
        index
    }

    fn expression(&mut self, expr: &'a Hir, locals: &[Fact<'a>]) -> Fact<'a> {
        let span = expr.span;
        if self.remaining == 0 {
            return Fact::unknown(span);
        }
        self.remaining -= 1;
        let value = match &expr.kind {
            H::Text(text) => Value::Text(text),
            H::Boolean(flag) => Value::Boolean(*flag),
            H::Local(slot) => return locals[*slot].clone(),
            H::List(items) => Value::List(
                items
                    .iter()
                    .map(|item| self.expression(item, locals))
                    .collect(),
            ),
            H::Call(callee, inputs) => {
                let args = inputs
                    .iter()
                    .map(|arg| self.expression(arg, locals))
                    .collect::<Vec<_>>();
                match callee {
                    Callee::User(id) => {
                        let index = self.context(*id, args);
                        let context = &mut self.contexts[index];
                        context.callers.insert(self.current);
                        if let Some(result) = &context.result {
                            let mut fact = result.clone();
                            fact.span = span;
                            return fact;
                        }
                        self.waiting = true;
                        Value::Unknown
                    }
                    Callee::Route(id) => Value::Route(*id, args.into()),
                    Callee::Serve => {
                        self.applications.push(args[0].clone());
                        Value::Unknown
                    }
                    Callee::Builtin(Builtin::Record) => match (&args[0].value, &args[2].value) {
                        (Value::Text(name), Value::List(fields)) => {
                            Value::Record(name, fields.clone())
                        }
                        _ => Value::Unknown,
                    },
                    Callee::Builtin(Builtin::Append) => match &args[0].value {
                        Value::List(items) if items.len() < 1024 => {
                            let mut list = items.to_vec();
                            list.push(args[1].clone());
                            Value::List(list.into())
                        }
                        _ => Value::Unknown,
                    },
                    _ => Value::Unknown,
                }
            }
            _ => Value::Unknown,
        };
        // Charge expanded size, including repeated aliases, so comparisons
        // cannot recursively traverse an exponential tree of shared values.
        let size = match &value {
            Value::List(items) | Value::Record(_, items) | Value::Route(_, items) => {
                1 + items.iter().map(|item| item.size).sum::<usize>()
            }
            _ => 1,
        };
        if size > 8192 {
            return Fact::unknown(span);
        }
        Fact { span, value, size }
    }

    // An unresolved conditional may fall through on either path. Keep only
    // facts shared by all returning paths, never combine alternative routes.
    fn block(
        &mut self,
        block: &'a Block,
        locals: &mut [Fact<'a>],
        returns: &mut Vec<Fact<'a>>,
    ) -> bool {
        for stmt in &block.statements {
            if self.remaining == 0 {
                return false;
            }
            self.remaining -= 1;
            match &stmt.kind {
                St::Store(slot, expr) => locals[*slot] = self.expression(expr, locals),
                St::SetItem(slot, _, _) => locals[*slot] = Fact::unknown(stmt.span),
                St::Evaluate(expr) | St::Print(expr) => {
                    self.expression(expr, locals);
                }
                St::Return(expr) => {
                    returns.push(expr.as_ref().map_or_else(
                        || Fact::unknown(stmt.span),
                        |expr| self.expression(expr, locals),
                    ));
                    return false;
                }
                St::If(condition, yes, no) => {
                    if let Value::Boolean(flag) = self.expression(condition, locals).value {
                        if !self.block(if flag { yes } else { no }, locals, returns) {
                            return false;
                        }
                    } else {
                        let mut other = locals.to_vec();
                        let left = self.block(yes, locals, returns);
                        let right = self.block(no, &mut other, returns);
                        if !left && !right {
                            return false;
                        }
                        for (a, b) in locals.iter_mut().zip(other) {
                            if !left {
                                *a = b;
                            } else if right && *a != b {
                                *a = Fact::unknown(stmt.span);
                            }
                        }
                    }
                }
                St::While(_, body) | St::For(_, _, _, body) => {
                    locals.fill(Fact::unknown(stmt.span));
                    self.block(body, &mut locals.to_vec(), returns);
                }
                St::Break | St::Continue => return false,
            }
        }
        true
    }

    fn run(&mut self, program: &Program) -> Result<(), Diagnostic> {
        while let Some(index) = self.pending.pop_front() {
            if self.remaining == 0 {
                break;
            }
            self.current = index;
            self.waiting = false;
            let context = &self.contexts[index];
            let function = &self.functions[context.id];
            // Bound local-frame allocation across repeated evaluations.
            let charge = function.slots / 16;
            if charge >= self.remaining {
                break;
            }
            self.remaining -= charge;
            let mut locals = context.arguments.clone();
            locals.resize(function.slots, Fact::unknown(function.span));
            let mut returns = Vec::new();
            if self.block(&function.body, &mut locals, &mut returns) {
                returns.push(Fact::unknown(function.span));
            }
            if self.remaining == 0 {
                self.applications.clear();
                break;
            }
            if self.waiting {
                self.unresolved
                    .insert(index, std::mem::take(&mut self.applications));
                continue;
            }
            self.unresolved.remove(&index);
            for app in self.applications.drain(..) {
                serve(&app, program)?;
            }
            let mut result = Fact::unknown(function.span);
            if let Some(first) = returns.first()
                && returns.iter().all(|v| v.value == first.value)
            {
                result = first.clone();
            }
            let context = &mut self.contexts[index];
            if context.result.as_ref() != Some(&result) {
                context.result = Some(result);
                self.pending.extend(context.callers.iter().copied());
            }
        }
        Ok(())
    }
}

pub(super) fn check(program: &Program, functions: &[Function]) -> Result<(), Diagnostic> {
    let mut analysis = Analysis {
        functions,
        contexts: Vec::new(),
        pending: VecDeque::new(),
        current: 0,
        remaining: 8192,
        waiting: false,
        applications: Vec::new(),
        unresolved: HashMap::new(),
    };
    analysis.context(0, Vec::new());
    analysis.run(program)?;
    // Preserve checks on standalone serve sites in uncalled functions.
    for (id, function) in functions.iter().enumerate().skip(1) {
        if !analysis.contexts.iter().any(|ctx| ctx.id == id) {
            analysis.context(id, vec![Fact::unknown(function.span); function.parameters]);
        }
    }
    analysis.run(program)?;
    // Pure cycles never produce a return summary. Retain proven facts at
    // independent serve sites even if another call is unresolved.
    for application in analysis.unresolved.values().flatten() {
        serve(application, program)?;
    }
    Ok(())
}
