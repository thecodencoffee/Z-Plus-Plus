//! Resolve lexical names, function calls, and legal control flow without execution.
use crate::{abi::Builtin, ast, diagnostic::Diagnostic, source::Span};
use std::collections::HashMap;
#[derive(Debug)]
pub struct Module {
    pub functions: Vec<Function>,
    pub bindings: Vec<Binding>,
}

#[derive(Debug)]
pub struct Binding {
    pub name: String,
    pub span: Span,
    pub declaration: Span,
    pub kind: BindingKind,
    pub visible: Option<Span>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingKind {
    Local,
    Parameter,
    Function,
    Structure,
    Export,
}
#[derive(Debug)]
pub struct Function {
    pub asynchronous: bool,
    pub name: String,
    pub parameters: usize,
    pub slots: usize,
    pub body: Block,
    pub span: Span,
}
#[derive(Debug)]
pub struct Block {
    pub statements: Vec<Statement>,
    pub locals: Vec<usize>,
}
#[derive(Debug)]
pub struct Statement {
    pub kind: StatementKind,
    pub span: Span,
}
#[derive(Debug)]
pub enum StatementKind {
    Store(usize, Expr),
    SetItem(usize, Expr, Expr),
    Print(Expr),
    Evaluate(Expr),
    If(Expr, Block, Block),
    While(Expr, Block),
    For(usize, usize, Expr, Block),
    Return(Option<Expr>),
    Break,
    Continue,
}
#[derive(Clone, Copy, Debug)]
pub enum Callee {
    User(usize),
    Route(usize),
    AsyncRoute(usize),
    AsyncCallback(usize),
    Callback(usize),
    Serve,
    Lookup,
    Store(crate::abi::StoreOp),
    InputStream(u32),
    Builtin(Builtin),
}
#[derive(Debug, Clone, Copy)]
pub enum AsyncCallee {
    User(usize),
    ReadChunk,
}
#[derive(Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}
#[derive(Debug)]
pub enum ExprKind {
    Number(String),
    Text(String),
    Boolean(bool),
    Nothing,
    Local(usize),
    Unary(ast::UnaryOp, Box<Expr>),
    Binary(ast::BinaryOp, Box<Expr>, Box<Expr>),
    Await(AsyncCallee, Vec<Expr>),
    Call(Callee, Vec<Expr>),
    List(Vec<Expr>),
    Item(Box<Expr>, Box<Expr>),
}
pub fn analyze(program: &ast::Program) -> Result<Module, Vec<Diagnostic>> {
    let mut names = HashMap::new();
    let mut errors = Vec::new();
    let mut structures = HashMap::new();
    let mut exports = std::collections::HashSet::new();
    for (name, span) in &program.exports {
        if !exports.insert(name)
            || (!program.functions.iter().any(|f| &f.name == name)
                && !program.structures.iter().any(|s| &s.name == name))
        {
            errors.push(Diagnostic::new(
                "H2103",
                "duplicate export or unknown exported name",
                *span,
            ));
        }
    }
    for structure in &program.structures {
        let unique: std::collections::HashSet<_> = structure.fields.iter().collect();
        if unique.len() != structure.fields.len()
            || structures
                .insert(structure.name.clone(), structure.fields.clone())
                .is_some()
        {
            errors.push(Diagnostic::new(
                "H2002",
                "duplicate structure or field",
                structure.span,
            ));
        }
    }
    for (i, f) in program.functions.iter().enumerate() {
        if structures.contains_key(&f.name)
            || Builtin::from_name(&f.name).is_some()
            || names
                .insert(f.name.clone(), (i + 1, f.parameters.len(), f.asynchronous))
                .is_some()
        {
            errors.push(Diagnostic::new(
                "H2002",
                format!("function '{}' is already defined or reserved", f.name),
                f.span,
            ));
        }
    }
    let origin = program
        .statements
        .first()
        .map(|s| s.span)
        .or_else(|| program.functions.first().map(|f| f.span))
        .unwrap_or(Span {
            source: 0,
            start: 0,
            end: 0,
        });
    let mut functions = Vec::new();
    let mut bindings = Vec::new();
    let mut resolve = Resolver::new(&names, &structures, false);
    match resolve.block(&program.statements, false) {
        Ok(body) => functions.push(Function {
            asynchronous: false,
            name: "main".into(),
            parameters: 0,
            slots: resolve.slots,
            body,
            span: origin,
        }),
        Err(e) => errors.push(e),
    }
    bindings.extend(resolve.bindings.into_inner());
    for function in &program.functions {
        let mut r = Resolver::new(&names, &structures, true);
        r.asynchronous = function.asynchronous;
        for parameter in &function.parameters {
            if let Err(e) = r.declare(parameter, function.span, BindingKind::Parameter) {
                errors.push(e);
            } else {
                r.bindings.get_mut().last_mut().unwrap().visible = Some(function.span);
            }
        }
        match r.block(&function.body, false) {
            Ok(body) => functions.push(Function {
                asynchronous: function.asynchronous,
                name: function.name.clone(),
                parameters: function.parameters.len(),
                slots: r.slots,
                body,
                span: function.span,
            }),
            Err(e) => errors.push(e),
        }
        bindings.extend(r.bindings.into_inner());
    }
    if errors.is_empty()
        && let Err(e) = crate::swift::graph::check(program, &functions)
    {
        errors.push(e);
    }
    if errors.is_empty() {
        let mut declarations = HashMap::new();
        for f in &program.functions {
            declarations.insert(&f.name, (f.span, BindingKind::Function));
        }
        for structure in &program.structures {
            declarations.insert(&structure.name, (structure.span, BindingKind::Structure));
        }
        for (name, (span, kind)) in &declarations {
            bindings.push(Binding {
                name: (*name).clone(),
                span: *span,
                declaration: *span,
                kind: *kind,
                visible: None,
            });
        }
        for binding in &mut bindings {
            if matches!(binding.kind, BindingKind::Function | BindingKind::Structure) {
                binding.declaration = declarations[&binding.name].0;
            }
        }
        Ok(Module {
            functions,
            bindings,
        })
    } else {
        Err(errors)
    }
}
struct Resolver<'a> {
    structures: &'a HashMap<String, Vec<String>>,
    functions: &'a HashMap<String, (usize, usize, bool)>,
    scopes: Vec<HashMap<String, (usize, Span, BindingKind)>>,
    bindings: std::cell::RefCell<Vec<Binding>>,
    slots: usize,
    in_function: bool,
    asynchronous: bool,
    loops: usize,
}
impl<'a> Resolver<'a> {
    fn new(
        functions: &'a HashMap<String, (usize, usize, bool)>,
        structures: &'a HashMap<String, Vec<String>>,
        in_function: bool,
    ) -> Self {
        Self {
            structures,
            functions,
            scopes: vec![HashMap::new()],
            bindings: Default::default(),
            slots: 0,
            in_function,
            asynchronous: false,
            loops: 0,
        }
    }
    fn lookup(&self, name: &str, span: Span) -> Result<usize, Diagnostic> {
        let (slot, declaration, kind) = self
            .scopes
            .iter()
            .rev()
            .find_map(|s| s.get(name).copied())
            .ok_or_else(|| Diagnostic::new("H2001", format!("unknown variable '{name}'"), span))?;
        self.bindings.borrow_mut().push(Binding {
            name: name.into(),
            span,
            declaration,
            kind,
            visible: None,
        });
        Ok(slot)
    }
    fn declare(&mut self, name: &str, span: Span, kind: BindingKind) -> Result<usize, Diagnostic> {
        let scope = self.scopes.last_mut().unwrap();
        if scope.contains_key(name) {
            return Err(Diagnostic::new(
                "H2002",
                format!("name '{name}' is already declared or reserved"),
                span,
            ));
        }
        let slot = self.slots;
        self.slots += 1;
        scope.insert(name.into(), (slot, span, kind));
        self.bindings.borrow_mut().push(Binding {
            name: name.into(),
            span,
            declaration: span,
            kind,
            visible: None,
        });
        Ok(slot)
    }
    fn block(&mut self, body: &[ast::Statement], nested: bool) -> Result<Block, Diagnostic> {
        if nested {
            self.scopes.push(HashMap::new());
        }
        let mut statements = Vec::new();
        let end = body.last().map_or(0, |s| s.span.end);
        let mut locals = Vec::new();
        for statement in body {
            let span = statement.span;
            let kind = match &statement.kind {
                ast::StatementKind::Title(_) => continue,
                ast::StatementKind::Solve(e) => StatementKind::Print(Expr {
                    kind: ExprKind::Text(crate::math::solve(e)?),
                    span,
                }),
                ast::StatementKind::Let(name, expr) => {
                    let expr = self.expr(expr)?;
                    let slot = self.declare(name, span, BindingKind::Local)?;
                    self.bindings.get_mut().last_mut().unwrap().visible = Some(Span {
                        source: span.source,
                        start: span.end,
                        end,
                    });
                    locals.push(slot);
                    StatementKind::Store(slot, expr)
                }
                ast::StatementKind::Set(name, expr) => {
                    StatementKind::Store(self.lookup(name, span)?, self.expr(expr)?)
                }
                ast::StatementKind::SetField(name, field, expr) => {
                    let slot = self.lookup(name, span)?;
                    StatementKind::Store(
                        slot,
                        Expr {
                            kind: ExprKind::Call(
                                Callee::Builtin(Builtin::ReplaceField),
                                vec![
                                    Expr {
                                        kind: ExprKind::Local(slot),
                                        span,
                                    },
                                    Expr {
                                        kind: ExprKind::Text(field.clone()),
                                        span,
                                    },
                                    self.expr(expr)?,
                                ],
                            ),
                            span,
                        },
                    )
                }
                ast::StatementKind::SetItem(name, index, expr) => StatementKind::SetItem(
                    self.lookup(name, span)?,
                    self.expr(index)?,
                    self.expr(expr)?,
                ),
                ast::StatementKind::Print(e) => StatementKind::Print(self.expr(e)?),
                ast::StatementKind::Evaluate(e) => StatementKind::Evaluate(self.expr(e)?),
                ast::StatementKind::If(c, y, n) => {
                    StatementKind::If(self.expr(c)?, self.block(y, true)?, self.block(n, true)?)
                }
                ast::StatementKind::For(name, collection, body) => {
                    let collection = self.expr(collection)?;
                    let iterator = self.slots;
                    self.slots += 1;
                    self.scopes.push(HashMap::new());
                    let item = self.declare(name, span, BindingKind::Local)?;
                    self.bindings.get_mut().last_mut().unwrap().visible = Some(Span {
                        source: span.source,
                        start: collection.span.end,
                        end: span.end,
                    });
                    self.loops += 1;
                    let mut body = self.block(body, false)?;
                    self.loops -= 1;
                    body.locals.push(item);
                    self.scopes.pop();
                    StatementKind::For(iterator, item, collection, body)
                }
                ast::StatementKind::While(c, b) => {
                    let c = self.expr(c)?;
                    self.loops += 1;
                    let b = self.block(b, true)?;
                    self.loops -= 1;
                    StatementKind::While(c, b)
                }
                ast::StatementKind::Return(e) => {
                    if !self.in_function {
                        return Err(Diagnostic::new(
                            "H2004",
                            "Return is only valid inside a function",
                            span,
                        ));
                    }
                    StatementKind::Return(e.as_ref().map(|e| self.expr(e)).transpose()?)
                }
                ast::StatementKind::Break | ast::StatementKind::Continue => {
                    if self.loops == 0 {
                        return Err(Diagnostic::new(
                            "H2004",
                            "Break and Continue require an enclosing While loop",
                            span,
                        ));
                    }
                    if matches!(statement.kind, ast::StatementKind::Break) {
                        StatementKind::Break
                    } else {
                        StatementKind::Continue
                    }
                }
            };
            statements.push(Statement { kind, span });
        }
        if nested {
            self.scopes.pop();
        }
        Ok(Block { statements, locals })
    }
    fn reference(&self, name: &str, span: Span, kind: BindingKind) {
        self.bindings.borrow_mut().push(Binding {
            name: name.into(),
            span,
            declaration: span,
            kind,
            visible: None,
        });
    }
    fn expr(&self, e: &ast::Expr) -> Result<Expr, Diagnostic> {
        let kind = match &e.kind {
            ast::ExprKind::New(name, args) => {
                let builtin = crate::swift::fields(name)
                    .map(|fields| fields.iter().map(|s| s.to_string()).collect::<Vec<_>>());
                let fields = builtin
                    .as_ref()
                    .or_else(|| self.structures.get(name))
                    .ok_or_else(|| {
                        Diagnostic::new("H2003", format!("unknown structure '{name}'"), e.span)
                    })?;
                if fields.len() != args.len() {
                    return Err(Diagnostic::new(
                        "H2003",
                        format!(
                            "structure '{name}' expects {} fields, received {}",
                            fields.len(),
                            args.len()
                        ),
                        e.span,
                    ));
                }
                crate::swift::check_record(name, args)?;
                if builtin.is_none() {
                    self.reference(name, e.span, BindingKind::Structure);
                }
                ExprKind::Call(
                    Callee::Builtin(Builtin::Record),
                    vec![
                        Expr {
                            kind: ExprKind::Text(name.clone()),
                            span: e.span,
                        },
                        Expr {
                            kind: ExprKind::List(
                                fields
                                    .iter()
                                    .map(|f| Expr {
                                        kind: ExprKind::Text(f.clone()),
                                        span: e.span,
                                    })
                                    .collect(),
                            ),
                            span: e.span,
                        },
                        Expr {
                            kind: ExprKind::List(
                                args.iter()
                                    .map(|a| self.expr(a))
                                    .collect::<Result<_, _>>()?,
                            ),
                            span: e.span,
                        },
                    ],
                )
            }
            ast::ExprKind::Field(record, name) => ExprKind::Call(
                Callee::Builtin(Builtin::Field),
                vec![
                    self.expr(record)?,
                    Expr {
                        kind: ExprKind::Text(name.clone()),
                        span: e.span,
                    },
                ],
            ),
            ast::ExprKind::Number(s) => ExprKind::Number(s.clone()),
            ast::ExprKind::Text(s) => ExprKind::Text(s.clone()),
            ast::ExprKind::Boolean(b) => ExprKind::Boolean(*b),
            ast::ExprKind::Nothing => ExprKind::Nothing,
            ast::ExprKind::Name(n) => ExprKind::Local(self.lookup(n, e.span)?),
            ast::ExprKind::Unary(op, x) => ExprKind::Unary(*op, Box::new(self.expr(x)?)),
            ast::ExprKind::Binary(op, l, r) => {
                ExprKind::Binary(*op, Box::new(self.expr(l)?), Box::new(self.expr(r)?))
            }
            ast::ExprKind::List(items) => {
                let mut routes = std::collections::HashSet::new();
                let mut values = Vec::new();
                for item in items {
                    let value = self.expr(item)?;
                    if let ExprKind::Call(Callee::Route(_) | Callee::AsyncRoute(_), args) =
                        &value.kind
                        && let (ExprKind::Text(method), ExprKind::Text(path)) =
                            (&args[0].kind, &args[1].kind)
                    {
                        let shape = path
                            .split('/')
                            .map(|s| if s.starts_with('{') { "{}" } else { s })
                            .collect::<Vec<_>>()
                            .join("/");
                        if !routes.insert((method.clone(), shape)) {
                            return Err(Diagnostic::new(
                                "H2204",
                                format!("duplicate {method} route pattern {path} in this list"),
                                item.span,
                            ));
                        }
                    }
                    values.push(value);
                }
                ExprKind::List(values)
            }
            ast::ExprKind::Item(c, i) => {
                ExprKind::Item(Box::new(self.expr(c)?), Box::new(self.expr(i)?))
            }
            ast::ExprKind::Await(operand) => {
                if !self.asynchronous {
                    return Err(Diagnostic::new(
                        "H2300",
                        "await requires an async function",
                        e.span,
                    ));
                }
                let invalid = || {
                    Diagnostic::new(
                        "H2301",
                        "await requires an immediate async call",
                        operand.span,
                    )
                };
                let ast::ExprKind::Call(name, args) = &operand.kind else {
                    return Err(invalid());
                };
                let (callee, count) = if name == "!swift:readChunkAsync" {
                    (AsyncCallee::ReadChunk, 1)
                } else if let Some(&(id, count, true)) = self.functions.get(name) {
                    self.reference(name, operand.span, BindingKind::Function);
                    (AsyncCallee::User(id), count)
                } else {
                    return Err(invalid());
                };
                if args.len() != count {
                    return Err(Diagnostic::new(
                        "H2003",
                        format!(
                            "'{name}' expects {count} arguments, received {}",
                            args.len()
                        ),
                        operand.span,
                    ));
                }
                ExprKind::Await(
                    callee,
                    args.iter()
                        .map(|arg| self.expr(arg))
                        .collect::<Result<_, _>>()?,
                )
            }
            ast::ExprKind::Call(name, args) => {
                if name == "!swift:readChunkAsync"
                    || self.functions.get(name).is_some_and(|(_, _, a)| *a)
                {
                    return Err(Diagnostic::new(
                        "H2302",
                        "async calls must be immediately awaited",
                        e.span,
                    ));
                }
                let (callee, arity) = if let Some((op, arity)) = name
                    .strip_prefix("!store:")
                    .and_then(crate::abi::StoreOp::resolve)
                {
                    (Callee::Store(op), arity)
                } else if let Some((op, count)) = match name.as_str() {
                    "!swift:readChunk" => Some((0, 1)),
                    "!swift:byteLength" => Some((1, 1)),
                    "!swift:byteAt" => Some((2, 2)),
                    "!swift:cancelStream" => Some((3, 1)),
                    "!swift:decodeUtf8" => Some((4, 1)),
                    "!swift:readTextChunk" => Some((5, 1)),
                    "!swift:nextPart" => Some((6, 1)),
                    _ => None,
                } {
                    (Callee::InputStream(op), count)
                } else if name == "!swift:serve" {
                    (Callee::Serve, if args.len() == 3 { 3 } else { 2 })
                } else if name == "!swift:lookup" {
                    (Callee::Lookup, 3)
                } else if name == "!swift:callback" {
                    if let [
                        ast::Expr {
                            kind: ast::ExprKind::Name(n),
                            ..
                        },
                    ] = args.as_slice()
                        && let Some(&(id, 1, asynchronous)) = self.functions.get(n)
                    {
                        self.reference(n, args[0].span, BindingKind::Function);
                        return Ok(Expr {
                            kind: ExprKind::Call(
                                if asynchronous {
                                    Callee::AsyncCallback(id)
                                } else {
                                    Callee::Callback(id)
                                },
                                vec![],
                            ),
                            span: e.span,
                        });
                    }
                    return Err(Diagnostic::new(
                        "H2205",
                        "pass a local function name accepting one argument",
                        e.span,
                    ));
                } else if name == "!swift:route" {
                    let ([method, path, handler] | [method, path, handler, _]) = args.as_slice()
                    else {
                        return Err(Diagnostic::new(
                            "H2200",
                            "route expects a method, path and function name",
                            e.span,
                        ));
                    };
                    if !matches!(&method.kind,ast::ExprKind::Text(m) if matches!(m.as_str(),"GET"|"POST"|"PUT"|"DELETE"|"PATCH"|"HEAD"|"OPTIONS"))
                    {
                        return Err(Diagnostic::new(
                            "H2201",
                            "use an uppercase HTTP method such as GET",
                            method.span,
                        ));
                    }
                    if !matches!(&path.kind,ast::ExprKind::Text(p) if valid_path(p)) {
                        return Err(Diagnostic::new(
                            "H2202",
                            "use a literal path like /users/{id} with unique parameter names",
                            path.span,
                        ));
                    }
                    let ast::ExprKind::Name(n) = &handler.kind else {
                        return Err(Diagnostic::new(
                            "H2203",
                            "pass a handler name without calling it",
                            handler.span,
                        ));
                    };
                    let Some(&(id, 1, asynchronous)) = self.functions.get(n) else {
                        return Err(Diagnostic::new(
                            "H2203",
                            format!("define handler '{n}' with one request parameter"),
                            handler.span,
                        ));
                    };
                    self.reference(n, handler.span, BindingKind::Function);
                    return Ok(Expr {
                        kind: ExprKind::Call(
                            if asynchronous {
                                Callee::AsyncRoute(id)
                            } else {
                                Callee::Route(id)
                            },
                            {
                                let mut v = vec![self.expr(method)?, self.expr(path)?];
                                if let Some(model) = args.get(3) {
                                    v.push(self.expr(model)?)
                                }
                                v
                            },
                        ),
                        span: e.span,
                    });
                } else if let Some(b) = Builtin::from_name(name) {
                    (Callee::Builtin(b), b.arity())
                } else if let Some((id, count, _)) = self.functions.get(name) {
                    self.reference(name, e.span, BindingKind::Function);
                    (Callee::User(*id), *count)
                } else {
                    return Err(Diagnostic::new(
                        "H2003",
                        format!("unknown function '{name}'"),
                        e.span,
                    ));
                };
                if args.len() != arity {
                    return Err(Diagnostic::new(
                        "H2003",
                        format!(
                            "'{name}' expects {arity} arguments, received {}",
                            args.len()
                        ),
                        e.span,
                    ));
                }
                ExprKind::Call(
                    callee,
                    args.iter()
                        .map(|a| self.expr(a))
                        .collect::<Result<_, _>>()?,
                )
            }
        };
        Ok(Expr { kind, span: e.span })
    }
}

fn valid_path(path: &str) -> bool {
    let mut names = std::collections::HashSet::new();
    !matches!(path, "/docs" | "/redoc" | "/openapi.json" | "/_swift/live")
        && path.starts_with('/')
        && !path.contains("//")
        && path.len() <= 512
        && path.split('/').skip(1).all(|part| {
            if let Some(key) = part.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                {
                    let key = key.strip_suffix(":int").unwrap_or(key);
                    !key.is_empty()
                        && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                        && names.insert(key)
                }
            } else {
                part.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b))
            }
        })
}
