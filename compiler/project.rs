//! Deterministic source graph and module symbol linking. Never concatenates source text.
use crate::{
    ast::*,
    diagnostic::Diagnostic,
    source::{MAX_SOURCE_BYTES, SourceFile, Span},
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};
const WEB: usize = usize::MAX;
const UI: usize = usize::MAX - 1;

pub struct Project {
    pub sources: Vec<SourceFile>,
    pub compilation: Result<crate::Compilation, Vec<Diagnostic>>,
}
pub fn compile(root: SourceFile) -> Project {
    compile_with_overlays(root, &HashMap::new())
}
/// Unsaved editor buffers keyed by canonical filesystem path.
pub fn compile_with_overlays(mut root: SourceFile, overlays: &HashMap<PathBuf, String>) -> Project {
    root.id = 0;
    let mut graph = Graph {
        overlays,
        sources: vec![root],
        programs: Vec::new(),
        edges: HashMap::new(),
        paths: HashMap::new(),
        active: HashSet::new(),
        order: Vec::new(),
        tokens: Vec::new(),
        errors: Vec::new(),
    };
    let path =
        fs::canonicalize(&graph.sources[0].path).unwrap_or_else(|_| graph.sources[0].path.clone());
    graph.paths.insert(path, 0);
    graph.visit(0);
    let mut combined = Program {
        structures: Vec::new(),
        statements: Vec::new(),
        functions: Vec::new(),
        imports: Vec::new(),
        exports: Vec::new(),
    };
    if graph.errors.is_empty() {
        for &id in &graph.order {
            // Later importers and editor bindings still need the original export
            // spans. Move the AST bodies once and leave that metadata in place.
            let program = graph.programs[id].as_mut().unwrap();
            let mut functions = std::mem::take(&mut program.functions);
            let mut structures = std::mem::take(&mut program.structures);
            let mut statements = std::mem::take(&mut program.statements);
            reject_module_returns(&statements, &mut graph.errors);
            for function in &functions {
                if crate::abi::Builtin::from_name(&function.name).is_some() {
                    graph.errors.push(Diagnostic::new(
                        "H2002",
                        "builtin function names are reserved",
                        function.span,
                    ));
                }
            }
            let local: HashSet<_> = functions
                .iter()
                .map(|f| f.name.clone())
                .chain(structures.iter().map(|s| s.name.clone()))
                .collect();
            let mut exports = HashSet::new();
            for (name, span) in &program.exports {
                if !local.contains(name) {
                    graph.errors.push(Diagnostic::new(
                        "H2103",
                        format!("cannot export unknown function '{name}'"),
                        *span,
                    ));
                }
                if !exports.insert(name) {
                    graph.errors.push(Diagnostic::new(
                        "H2103",
                        format!("duplicate export '{name}'"),
                        *span,
                    ));
                }
            }
            let aliases = graph.edges.get(&id).cloned().unwrap_or_default();
            let resolver = |name: &str, span: Span| -> Result<String, Diagnostic> {
                if let Some((alias, function)) = name.split_once("::") {
                    let target = *aliases.get(alias).ok_or_else(|| {
                        Diagnostic::new("H2103", format!("unknown module alias '{alias}'"), span)
                    })?;
                    if target == UI {
                        return Ok(format!("!ui:{function}"));
                    }
                    if target == WEB {
                        if crate::abi::StoreOp::resolve(function).is_some() {
                            return Ok(format!("!store:{function}"));
                        }
                        return match function {
                            symbol
                                if crate::swift::fields(&format!("!swift:{symbol}")).is_some()
                                    || crate::swift::FUNCTIONS
                                        .iter()
                                        .any(|(n, _)| *n == symbol) =>
                            {
                                Ok(format!("!swift:{function}"))
                            }
                            _ => Err(Diagnostic::new(
                                "H2103",
                                "unknown SwiftAPI export (see docs/SWIFTAPI.md)",
                                span,
                            )),
                        };
                    }
                    let target_program = graph.programs[target].as_ref().unwrap();
                    if !target_program.exports.iter().any(|(n, _)| n == function) {
                        return Err(Diagnostic::new(
                            "H2103",
                            format!("module '{alias}' does not export '{function}'"),
                            span,
                        ));
                    }
                    Ok(format!("@{target}:{function}"))
                } else if local.contains(name) {
                    Ok(format!("@{id}:{name}"))
                } else {
                    Ok(name.into())
                }
            };
            for function in &mut functions {
                rewrite(&mut function.body, &resolver, &mut graph.errors);
                function.name = format!("@{id}:{}", function.name);
            }
            rewrite(&mut statements, &resolver, &mut graph.errors);
            for structure in &mut structures {
                structure.name = format!("@{id}:{}", structure.name);
            }
            combined.structures.extend(structures);
            combined.functions.extend(functions);
            if id == 0 {
                combined.statements.extend(statements);
            } else {
                let span = graph.sources[id].span(0, 0);
                let name = format!("@{id}:!initializer");
                combined.functions.push(Function {
                    asynchronous: false,
                    name: name.clone(),
                    parameters: Vec::new(),
                    body: statements,
                    span,
                });
                combined.statements.push(Statement {
                    kind: StatementKind::Evaluate(Expr {
                        kind: ExprKind::Call(name, Vec::new()),
                        span,
                    }),
                    span,
                });
            }
        }
    }
    let compilation = if !graph.errors.is_empty() {
        Err(graph.errors)
    } else {
        crate::semantic::analyze(&combined).map(|mut hir| {
            use crate::semantic::{Binding, BindingKind};
            let declarations = hir
                .bindings
                .iter()
                .filter(|b| matches!(b.kind, BindingKind::Function | BindingKind::Structure))
                .map(|b| (b.name.clone(), b.declaration))
                .collect::<HashMap<_, _>>();
            for (id, program) in graph.programs.iter().enumerate() {
                if let Some(program) = program {
                    for (name, span) in &program.exports {
                        let key = format!("@{id}:{name}");
                        hir.bindings.push(Binding {
                            declaration: declarations[&key],
                            name: key,
                            span: *span,
                            kind: BindingKind::Export,
                            visible: None,
                        });
                    }
                }
            }
            let refs = graph.sources.iter().collect::<Vec<_>>();
            let ir = crate::ir::lower_sources(&hir, &refs);
            crate::Compilation {
                tokens: graph.tokens,
                ast: combined,
                hir,
                ir,
            }
        })
    };
    Project {
        sources: graph.sources,
        compilation,
    }
}
struct Graph<'a> {
    overlays: &'a HashMap<PathBuf, String>,
    sources: Vec<SourceFile>,
    programs: Vec<Option<Program>>,
    edges: HashMap<usize, HashMap<String, usize>>,
    paths: HashMap<PathBuf, usize>,
    active: HashSet<usize>,
    order: Vec<usize>,
    tokens: Vec<crate::lexer::Token>,
    errors: Vec<Diagnostic>,
}
impl Graph<'_> {
    fn visit(&mut self, id: usize) {
        if self.active.contains(&id) {
            return;
        }
        if self.order.contains(&id) {
            return;
        }
        self.active.insert(id);
        let source = &self.sources[id];
        if source.text.len() > MAX_SOURCE_BYTES {
            self.errors.push(Diagnostic::new(
                "H0003",
                "source exceeds 1 MiB limit",
                source.span(0, 0),
            ));
            return;
        }
        let (tokens, mut errors) = crate::lexer::lex(source);
        let (mut program, parse_errors) = crate::parser::parse(source, &tokens);
        errors.extend(parse_errors);
        self.errors.extend(errors);
        if id == 0 {
            self.tokens = tokens;
        }
        if self.programs.len() <= id {
            self.programs.resize_with(id + 1, || None);
        }
        let imports = std::mem::take(&mut program.imports);
        self.programs[id] = Some(program);
        let parent = source.path.parent().unwrap_or(Path::new(".")).to_path_buf();
        let mut aliases = HashMap::new();
        for import in imports {
            if aliases.contains_key(&import.alias) {
                self.errors.push(Diagnostic::new(
                    "H2103",
                    format!("duplicate module alias '{}'", import.alias),
                    import.span,
                ));
                continue;
            }
            if matches!(import.path.as_str(), "std:SwiftAPI" | "std:SwiftUI") {
                aliases.insert(
                    import.alias,
                    if import.path == "std:SwiftAPI" {
                        WEB
                    } else {
                        UI
                    },
                );
                continue;
            }
            let requested = parent.join(&import.path);
            if Path::new(&import.path).is_absolute()
                || Path::new(&import.path)
                    .components()
                    .any(|c| matches!(c, std::path::Component::Prefix(_)))
            {
                self.errors.push(Diagnostic::new(
                    "H2101",
                    "module paths must be relative",
                    import.span,
                ));
                continue;
            }
            if requested.extension().and_then(|s| s.to_str()) != Some("hydro") {
                self.errors.push(Diagnostic::new(
                    "H2101",
                    "module paths must end in .hydro",
                    import.span,
                ));
                continue;
            }
            let path = match fs::canonicalize(&requested) {
                Ok(p) => p,
                Err(_) if self.overlays.contains_key(&requested) => requested,
                Err(e) => {
                    self.errors.push(Diagnostic::new(
                        "H2101",
                        format!("cannot load module '{}': {e}", import.path),
                        import.span,
                    ));
                    continue;
                }
            };
            let target = if let Some(id) = self.paths.get(&path) {
                *id
            } else {
                if self.sources.len() >= 256 {
                    self.errors.push(Diagnostic::new(
                        "H2101",
                        "project exceeds 256 modules",
                        import.span,
                    ));
                    continue;
                }
                let text = match self
                    .overlays
                    .get(&path)
                    .cloned()
                    .map(Ok)
                    .unwrap_or_else(|| read_module(&path))
                {
                    Ok(s) => s,
                    Err(e) => {
                        self.errors.push(Diagnostic::new("H2101", e, import.span));
                        continue;
                    }
                };
                let new = self.sources.len();
                self.sources.push(SourceFile::new(new as u32, &path, text));
                self.paths.insert(path, new);
                new
            };
            if self.active.contains(&target) {
                self.errors.push(Diagnostic::new(
                    "H2102",
                    format!("cyclic import through '{}'", import.path),
                    import.span,
                ));
                continue;
            }
            self.visit(target);
            aliases.insert(import.alias, target);
        }
        self.edges.insert(id, aliases);
        self.active.remove(&id);
        self.order.push(id);
    }
}
fn reject_module_returns(body: &[Statement], errors: &mut Vec<Diagnostic>) {
    for statement in body {
        match &statement.kind {
            StatementKind::Return(_) => errors.push(Diagnostic::new(
                "H2003",
                "Return requires a function",
                statement.span,
            )),
            StatementKind::If(_, yes, no) => {
                reject_module_returns(yes, errors);
                reject_module_returns(no, errors);
            }
            StatementKind::While(_, body) | StatementKind::For(_, _, body) => {
                reject_module_returns(body, errors)
            }
            _ => {}
        }
    }
}
fn read_module(path: &Path) -> Result<String, String> {
    let f = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    f.take((MAX_SOURCE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err("module exceeds 1 MiB".into());
    }
    String::from_utf8(bytes).map_err(|_| "module is not UTF-8".into())
}
fn rewrite(
    body: &mut [Statement],
    resolve: &impl Fn(&str, Span) -> Result<String, Diagnostic>,
    errors: &mut Vec<Diagnostic>,
) {
    fn expr(
        e: &mut Expr,
        resolve: &impl Fn(&str, Span) -> Result<String, Diagnostic>,
        errors: &mut Vec<Diagnostic>,
    ) {
        match &mut e.kind {
            ExprKind::Call(name, args) | ExprKind::New(name, args) => {
                match resolve(name, e.span) {
                    Ok(n) => *name = n,
                    Err(e) => errors.push(e),
                }
                if matches!(name.as_str(), "!swift:route" | "!swift:callback")
                    && let Some(Expr {
                        kind: ExprKind::Name(handler),
                        span,
                    }) = args.get_mut(if name == "!swift:route" { 2 } else { 0 })
                {
                    match resolve(handler, *span) {
                        Ok(n) => *handler = n,
                        Err(e) => errors.push(e),
                    }
                }
                for a in args {
                    expr(a, resolve, errors);
                }
            }
            ExprKind::Await(v) | ExprKind::Unary(_, v) | ExprKind::Field(v, _) => {
                expr(v, resolve, errors)
            }
            ExprKind::Binary(_, a, b) | ExprKind::Item(a, b) => {
                expr(a, resolve, errors);
                expr(b, resolve, errors);
            }
            ExprKind::List(v) => {
                for e in v {
                    expr(e, resolve, errors);
                }
            }
            _ => {}
        }
    }
    for s in body {
        match &mut s.kind {
            StatementKind::Let(_, e)
            | StatementKind::SetField(_, _, e)
            | StatementKind::Set(_, e)
            | StatementKind::Print(e)
            | StatementKind::Evaluate(e) => expr(e, resolve, errors),
            StatementKind::SetItem(_, i, e) => {
                expr(i, resolve, errors);
                expr(e, resolve, errors);
            }
            StatementKind::If(c, y, n) => {
                expr(c, resolve, errors);
                rewrite(y, resolve, errors);
                rewrite(n, resolve, errors);
            }
            StatementKind::While(c, b) | StatementKind::For(_, c, b) => {
                expr(c, resolve, errors);
                rewrite(b, resolve, errors);
            }
            StatementKind::Return(Some(e)) => expr(e, resolve, errors),
            _ => {}
        }
    }
}
