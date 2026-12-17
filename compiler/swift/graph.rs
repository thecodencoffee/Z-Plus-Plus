//! Statically follow straight-line definitions at each serve site. Fall back to
//! runtime validation for computed registrations or unknown control flow.
use crate::{
    ast::{Expr, ExprKind as E, Program, Statement, StatementKind as S},
    diagnostic::Diagnostic,
    source::Span,
};
use std::collections::{HashMap, HashSet};

type Bindings<'a> = HashMap<&'a str, &'a Expr>;
fn resolve<'a>(mut e: &'a Expr, env: &Bindings<'a>) -> &'a Expr {
    for _ in 0..64 {
        let E::Name(name) = &e.kind else { break };
        let Some(next) = env.get(name.as_str()) else {
            break;
        };
        e = next;
    }
    e
}
fn text<'a>(e: &'a Expr, env: &Bindings<'a>) -> Option<&'a str> {
    if let E::Text(s) = &resolve(e, env).kind {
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
    paths: HashMap<String, (String, HashSet<&'a str>)>,
    handlers: Vec<(&'a str, String)>,
    dynamic: bool,
    visits: usize,
}
fn names<'a>(e: &'a Expr, env: &Bindings<'a>) -> Vec<(&'a str, Span)> {
    let E::List(items) = &resolve(e, env).kind else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|v| Some((text(v, env)?, v.span)))
        .collect()
}
impl<'a> Graph<'a> {
    fn collect(
        &mut self,
        e: &'a Expr,
        env: &Bindings<'a>,
        prefix: &str,
        depth: usize,
    ) -> Result<(), Diagnostic> {
        self.visits += 1;
        if depth > 64 || self.visits > 8192 {
            self.dynamic = true;
            return Ok(());
        }
        let val = resolve(e, env);
        match &val.kind {
            E::List(items) => {
                for item in items {
                    self.collect(item, env, prefix, depth + 1)?
                }
            }
            E::Call(n, a) if n == "!swift:route" => {
                let (Some(method), Some(path)) = (text(&a[0], env), text(&a[1], env)) else {
                    return Ok(());
                };
                let path = format!("{prefix}{path}").replace(":int}", "}");
                if let E::Name(handler) = &a[2].kind {
                    self.handlers.push((handler, path.clone()))
                }
                let shape = path
                    .split('/')
                    .map(|s| if s.starts_with('{') { "{}" } else { s })
                    .collect::<Vec<_>>()
                    .join("/");
                let (first, methods) = self
                    .paths
                    .entry(shape)
                    .or_insert_with(|| (path.clone(), HashSet::new()));
                if first != &path || !methods.insert(method) {
                    return Err(Diagnostic::new(
                        "Z2204",
                        format!(
                            "conflicting route {method} {path}. Use matching parameter names and one registration per method for {first}"
                        ),
                        e.span,
                    ));
                }
            }
            E::New(n, a) => match n.as_str() {
                "!swift:Application" => self.collect(&a[3], env, prefix, depth + 1)?,
                "!swift:Service" => {
                    if let Some(key) = text(&a[0], env) {
                        let service = Service {
                            scope: text(&a[1], env),
                            needs: names(&a[2], env),
                        };
                        if self.services.insert(key, service).is_some() {
                            return Err(Diagnostic::new(
                                "Z2208",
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
                    if let Some(p) = text(&a[0], env) {
                        self.collect(&a[2], env, &format!("{prefix}{p}"), depth + 1)?
                    }
                }
                "!swift:With" | "!swift:Endpoint" | "!swift:Layer" | "!swift:OnStream" => {
                    if n == "!swift:With" {
                        self.needs.extend(names(&a[1], env))
                    }
                    self.collect(&a[0], env, prefix, depth + 1)?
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
        done: &mut HashSet<&'a str>,
    ) -> Result<(), Diagnostic> {
        if done.contains(key) {
            return Ok(());
        }
        let err = |msg: String| Diagnostic::new("Z2208", msg, span);
        if stack.contains(&key) {
            return Err(err(format!(
                "circular dependency {} -> {key}. Remove one dependency",
                stack.join(" -> ")
            )));
        }
        if stack.len() >= 32 {
            return Err(err("reduce service dependency depth to 32".into()));
        }
        let Some(service) = self.services.get(key) else {
            return if self.dynamic {
                Ok(())
            } else {
                Err(err(format!("register service '{key}' in this application")))
            };
        };
        stack.push(key);
        for &(dep, at) in &service.needs {
            self.visit((dep, at), stack, done)?;
            if service.scope == Some("application")
                && matches!(
                    self.services.get(dep).and_then(|s| s.scope),
                    Some("request" | "transient")
                )
            {
                return Err(Diagnostic::new(
                    "Z2208",
                    format!(
                        "application service '{key}' needs an application-scoped service instead of '{dep}'"
                    ),
                    at,
                ));
            }
        }
        stack.pop();
        done.insert(key);
        Ok(())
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
            "Z2209",
            format!(
                "route {path} has no parameter '{key}'. Use a name from the path or add {{{key}}}"
            ),
            e.span,
        ));
    }
    match &e.kind {
        E::Field(x, _) | E::Unary(_, x) => parameter(x, request, path)?,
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

fn application(e: &Expr, env: &Bindings<'_>, p: &Program) -> Result<(), Diagnostic> {
    let mut g = Graph::default();
    g.collect(e, env, "", 0)?;
    let mut done = HashSet::new();
    for &root in &g.needs {
        g.visit(root, &mut vec![], &mut done)?
    }
    for (name, path) in g.handlers {
        if let Some(handler) = p.functions.iter().find(|f| f.name == name) {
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
fn block(stmts: &[Statement], p: &Program) -> Result<(), Diagnostic> {
    let mut env = Bindings::new();
    for s in stmts {
        match &s.kind {
            S::Let(name, v) => {
                env.insert(name, v);
            }
            S::If(_, a, b) => {
                block(a, p)?;
                block(b, p)?;
                env.clear()
            }
            S::While(_, body) | S::For(_, _, body) => {
                block(body, p)?;
                env.clear()
            }
            S::Set(..) | S::SetField(..) | S::SetItem(..) => env.clear(),
            _ => {}
        }
        if let S::Evaluate(e) | S::Let(_, e) | S::Return(Some(e)) = &s.kind
            && let E::Call(n, a) = &e.kind
            && n == "!swift:serve"
        {
            if let E::New(kind, fields) = &resolve(&a[0], &env).kind
                && kind == "!swift:Cluster"
            {
                application(&fields[0], &env, p)?;
                if let E::List(list) = &resolve(&fields[1], &env).kind {
                    for entry in list {
                        if let E::New(name, values) = &resolve(entry, &env).kind
                            && name == "!swift:Listener"
                        {
                            application(&values[0], &env, p)?
                        }
                    }
                }
            } else {
                application(&a[0], &env, p)?
            }
        }
    }
    Ok(())
}
pub(crate) fn check(p: &Program) -> Result<(), Diagnostic> {
    block(&p.statements, p)?;
    for f in &p.functions {
        block(&f.body, p)?
    }
    Ok(())
}
