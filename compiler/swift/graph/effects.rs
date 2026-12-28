//! Evaluate only registration facts. No application code or runtime builtins
//! execute here. Function contexts are keyed by resolved IDs and argument
//! facts. The worklist revisits callers when a callee summary changes.
use super::*;
use crate::{
    abi::Builtin,
    ast::{BinaryOp, UnaryOp},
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
    Integer(i64),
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

// Only unroll finite lists with a body whose control flow cannot escape
// the iteration. More complex loops retain the conservative fallback.
fn bounded_body(block: &Block) -> bool {
    block.statements.iter().all(|stmt| match &stmt.kind {
        St::Store(..) | St::SetItem(..) | St::Print(..) | St::Evaluate(..) => true,
        St::If(_, yes, no) => bounded_body(yes) && bounded_body(no),
        _ => false,
    })
}

fn condition(op: BinaryOp, left: &Value<'_>, right: &Value<'_>) -> Option<bool> {
    use BinaryOp::*;
    match (left, right) {
        (Value::Boolean(a), Value::Boolean(b)) => match op {
            And => Some(*a && *b),
            Or => Some(*a || *b),
            Equal => Some(a == b),
            NotEqual => Some(a != b),
            _ => None,
        },
        (Value::Text(a), Value::Text(b)) => match op {
            Equal => Some(a == b),
            NotEqual => Some(a != b),
            _ => None,
        },
        (Value::Integer(a), Value::Integer(b)) => match op {
            Equal => Some(a == b),
            NotEqual => Some(a != b),
            Less => Some(a < b),
            Greater => Some(a > b),
            LessEqual => Some(a <= b),
            GreaterEqual => Some(a >= b),
            _ => None,
        },
        _ => None,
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
            H::Number(n) => n.parse::<i64>().map_or(Value::Unknown, Value::Integer),
            H::Unary(UnaryOp::Not, input) => match self.expression(input, locals).value {
                Value::Boolean(v) => Value::Boolean(!v),
                _ => Value::Unknown,
            },
            H::Binary(op, left, right) => {
                let a = self.expression(left, locals);
                if matches!(
                    (op, &a.value),
                    (BinaryOp::And, Value::Boolean(false)) | (BinaryOp::Or, Value::Boolean(true))
                ) {
                    return a;
                }
                let b = self.expression(right, locals);
                condition(*op, &a.value, &b.value).map_or(Value::Unknown, Value::Boolean)
            }
            H::Item(collection, index) => {
                let collection = self.expression(collection, locals);
                let index = self.expression(index, locals);
                if let (Value::List(items), Value::Integer(i)) = (&collection.value, index.value)
                    && let Some(item) = items.get(i as usize)
                {
                    return item.clone();
                }
                Value::Unknown
            }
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
                    Callee::Route(id) | Callee::AsyncRoute(id) => Value::Route(*id, args.into()),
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
                St::For(_, slot, collection, body) if bounded_body(body) => {
                    if let Value::List(items) = self.expression(collection, locals).value
                        && items.len() <= 64
                    {
                        for value in items.iter() {
                            locals[*slot] = value.clone();
                            if !self.block(body, locals, returns) {
                                return false;
                            }
                        }
                    } else {
                        locals.fill(Fact::unknown(stmt.span));
                        self.block(body, &mut locals.to_vec(), returns);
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
