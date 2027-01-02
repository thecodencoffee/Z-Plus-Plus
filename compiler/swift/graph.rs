//! Validate registration effects at each resolved serve site. Unknown effects
//! retain runtime validation.
use crate::{
    ast::{Expr, ExprKind as E, Program, StatementKind as S},
    diagnostic::Diagnostic,
    source::Span,
};
use std::collections::{HashMap, HashSet};

mod effects;
use effects::{Fact, Value};

fn text<'a>(e: &Fact<'a>) -> Option<&'a str> {
    if let Value::Text(s) = e.value {
        Some(s)
    } else {
        None
    }
}
struct Service<'a> {
    scope: Option<&'a str>,
    needs: Vec<(&'a str, Span)>,
}
#[derive(Default)]
struct Graph<'a> {
    services: HashMap<&'a str, Service<'a>>,
    needs: Vec<(&'a str, Span)>,
    paths: HashMap<String, (String, HashSet<&'a str>, Span)>,
    handlers: Vec<(usize, String)>,
    dynamic: bool,
    visits: usize,
}
fn names<'a>(e: &Fact<'a>) -> Vec<(&'a str, Span)> {
    let Value::List(items) = &e.value else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|v| Some((text(v)?, v.span)))
        .collect()
}
impl<'a> Graph<'a> {
    fn collect(&mut self, e: &Fact<'a>, prefix: &str, depth: usize) -> Result<(), Diagnostic> {
        self.visits += 1;
        if depth > 64 || self.visits > 8192 {
            self.dynamic = true;
            return Ok(());
        }
        match &e.value {
            Value::List(items) => {
                for item in items.iter() {
                    self.collect(item, prefix, depth + 1)?
                }
            }
            Value::Route(handler, a) => {
                let (Some(method), Some(path)) = (text(&a[0]), text(&a[1])) else {
                    return Ok(());
                };
                let path = format!("{prefix}{path}").replace(":int}", "}");
                self.handlers.push((*handler, path.clone()));
                let shape = path
                    .split('/')
                    .map(|s| if s.starts_with('{') { "{}" } else { s })
                    .collect::<Vec<_>>()
                    .join("/");
                let (first, methods, origin) = self
                    .paths
                    .entry(shape)
                    .or_insert_with(|| (path.clone(), HashSet::new(), e.span));
                if first != &path || !methods.insert(method) {
                    return Err(Diagnostic::new(
                        "H2204",
                        format!(
                            "conflicting route {method} {path}. Use matching parameter names and one registration per method for {first}. First registration in source {} at byte {}",
                            origin.source, origin.start
                        ),
                        e.span,
                    ));
                }
            }
            Value::Record(n, a) => match *n {
                "!swift:Application" => self.collect(&a[3], prefix, depth + 1)?,
                "!swift:Service" => {
                    if let Some(key) = text(&a[0]) {
                        let service = Service {
                            scope: text(&a[1]),
                            needs: names(&a[2]),
                        };
                        if self.services.insert(key, service).is_some() {
                            return Err(Diagnostic::new(
                                "H2208",
                                format!(
                                    "duplicate service '{key}'. Use Override to replace its factory"
                                ),
                                e.span,
                            ));
                        }
                        self.needs.push((key, e.span));
                    } else {
                        self.dynamic = true
                    }
                }
                "!swift:Group" => {
                    if let Some(p) = text(&a[0]) {
                        self.collect(&a[2], &format!("{prefix}{p}"), depth + 1)?
                    }
                }
                "!swift:With" | "!swift:Endpoint" | "!swift:Layer" | "!swift:OnStream" => {
                    if *n == "!swift:With" {
                        self.needs.extend(names(&a[1]))
                    }
                    self.collect(&a[0], prefix, depth + 1)?
                }
                _ => {}
            },
            _ => self.dynamic = true,
        }
        Ok(())
    }
    fn visit(
        &self,
        (key, span): (&'a str, Span),
        stack: &mut Vec<&'a str>,
        done: &mut HashMap<&'a str, usize>,
    ) -> Result<usize, Diagnostic> {
        let err = |msg: String| Diagnostic::new("H2208", msg, span);
        if stack.contains(&key) {
            return Err(err(format!(
                "circular dependency {} -> {key}. Remove one dependency",
                stack.join(" -> ")
            )));
        }
        if stack.len() >= 32 {
            return Err(err("reduce service dependency depth to 32".into()));
        }
        if let Some(&depth) = done.get(key) {
            if depth + stack.len() > 32 {
                return Err(err("reduce service dependency depth to 32".into()));
            }
            return Ok(depth);
        }
        let Some(service) = self.services.get(key) else {
            return if self.dynamic {
                Ok(0)
            } else {
                Err(err(format!("register service '{key}' in this application")))
            };
        };
        stack.push(key);
        let mut depth = 1;
        for &(dep, at) in &service.needs {
            depth = depth.max(1 + self.visit((dep, at), stack, done)?);
            if service.scope == Some("application")
                && matches!(
                    self.services.get(dep).and_then(|s| s.scope),
                    Some("request" | "transient")
                )
            {
                return Err(Diagnostic::new(
                    "H2208",
                    format!(
                        "application service '{key}' needs an application-scoped service instead of '{dep}'"
                    ),
                    at,
                ));
            }
        }
        stack.pop();
        done.insert(key, depth);
        Ok(depth)
    }
}
// Check unconditional field reads only. A shared handler may branch on the
// method or path before inspecting a parameter specific to one registration.
fn parameter(e: &Expr, request: &str, path: &str) -> Result<(), Diagnostic> {
    if let E::Field(base, key) = &e.kind
        && let E::Field(parent, field) = &base.kind
        && field == "params"
        && matches!(&parent.kind,E::Name(n) if n==request)
        && !path
            .split('/')
            .any(|part| part.strip_prefix('{').and_then(|p| p.strip_suffix('}')) == Some(key))
    {
        return Err(Diagnostic::new(
            "H2209",
            format!(
                "route {path} has no parameter '{key}'. Use a name from the path or add {{{key}}}"
            ),
            e.span,
        ));
    }
    match &e.kind {
        E::Await(x) | E::Field(x, _) | E::Unary(_, x) => parameter(x, request, path)?,
        E::Item(a, b) | E::Binary(_, a, b) => {
            parameter(a, request, path)?;
            if !matches!(
                e.kind,
                E::Binary(crate::ast::BinaryOp::And | crate::ast::BinaryOp::Or, _, _)
            ) {
                parameter(b, request, path)?
            }
        }
        E::List(args) | E::Call(_, args) | E::New(_, args) => {
            for arg in args {
                parameter(arg, request, path)?
            }
        }
        _ => {}
    }
    Ok(())
}

fn application(e: &Fact<'_>, p: &Program) -> Result<(), Diagnostic> {
    let mut g = Graph::default();
    g.collect(e, "", 0)?;
    let mut done = HashMap::new();
    for &root in &g.needs {
        g.visit(root, &mut vec![], &mut done)?;
    }
    for (id, path) in g.handlers {
        if let Some(handler) = p.functions.get(id - 1) {
            for stmt in &handler.body {
                match &stmt.kind {
                    S::Let(_, v) | S::Print(v) | S::Evaluate(v) => {
                        parameter(v, &handler.parameters[0], &path)?
                    }
                    S::Return(Some(v)) => {
                        parameter(v, &handler.parameters[0], &path)?;
                        break;
                    }
                    _ => break,
                }
            }
        }
    }
    Ok(())
}
fn serve(e: &Fact<'_>, p: &Program) -> Result<(), Diagnostic> {
    if let Value::Record("!swift:Cluster", fields) = &e.value {
        application(&fields[0], p)?;
        if let Value::List(list) = &fields[1].value {
            for entry in list.iter() {
                if let Value::Record("!swift:Listener", values) = &entry.value {
                    application(&values[0], p)?;
                }
            }
        }
        Ok(())
    } else {
        application(e, p)
    }
}

pub(crate) fn check(
    p: &Program,
    functions: &[crate::semantic::Function],
) -> Result<(), Diagnostic> {
    effects::check(p, functions)
}
