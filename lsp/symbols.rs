//! Cached project bindings from semantic resolution. Source numbers are local
//! to a compilation, so workspace identities use canonical paths and offsets.
use super::*;
use hydrogen::{
    abi::Builtin,
    lexer::Kind,
    semantic::{Binding, BindingKind, Block, Callee, ExprKind, StatementKind},
    source::Span,
};
use std::collections::BTreeSet;

type Documents = HashMap<String, (i64, String)>;
type Overlays = HashMap<PathBuf, String>;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Location {
    path: PathBuf,
    start: usize,
    end: usize,
}

#[derive(Default)]
struct ProjectIndex {
    sources: HashMap<PathBuf, SourceFile>,
    occurrences: BTreeMap<Location, Location>,
    declarations: Vec<(String, BindingKind, Option<Span>, usize)>,
    functions: Vec<Span>,
    records: HashMap<usize, (usize, Vec<String>)>,
}

#[derive(Default)]
pub(super) struct Index {
    roots: Vec<PathBuf>,
    projects: HashMap<PathBuf, ProjectIndex>,
}

fn locate(
    source: &SourceFile,
    tokens: &[hydrogen::lexer::Token],
    binding: &Binding,
    span: Span,
) -> Option<Location> {
    let name = binding.name.rsplit(':').next()?;
    let mut words = tokens[tokens.partition_point(|t| t.span.start < span.start)..]
        .iter()
        .take_while(|t| t.span.end <= span.end && t.kind != Kind::Newline)
        .filter(|t| t.kind == Kind::Word);
    let mut found = None;
    let mut assignment = false;
    for token in &mut words {
        let word = &source.text[token.span.start..token.span.end];
        if word == "Set" {
            assignment = true;
        }
        if assignment && word == "to" {
            break;
        }
        if word == name {
            found = Some(token.span);
            if !assignment {
                break;
            }
        }
    }
    let span = found?;
    Some(Location {
        path: source.path.clone(),
        start: span.start,
        end: span.end,
    })
}

// A constructor in resolved HIR carries the field list, including fields
// from imports and standard modules. Stop offering its fields after any
// assignment that could change the slot's shape.
fn record_fields(
    block: &Block,
    slots: &mut HashMap<usize, usize>,
    records: &mut HashMap<usize, (usize, Vec<String>)>,
) {
    for statement in &block.statements {
        if statement.span.source != 0 {
            continue;
        }
        match &statement.kind {
            StatementKind::Store(slot, expr) => {
                if let Some(&declaration) = slots.get(slot) {
                    if !matches!(
                        expr.kind,
                        ExprKind::Call(Callee::Builtin(Builtin::ReplaceField), _)
                    ) {
                        slots.remove(slot);
                        if let Some(record) = records.get_mut(&declaration) {
                            record.0 = statement.span.start;
                        }
                    }
                } else if let ExprKind::Call(Callee::Builtin(Builtin::Record), args) = &expr.kind
                    && let Some(ExprKind::List(fields)) = args.get(1).map(|arg| &arg.kind)
                    && block.locals.contains(slot)
                {
                    let names = fields
                        .iter()
                        .filter_map(|field| match &field.kind {
                            ExprKind::Text(name) => Some(name.clone()),
                            _ => None,
                        })
                        .collect();
                    slots.insert(*slot, statement.span.start);
                    records.insert(statement.span.start, (usize::MAX, names));
                }
            }
            StatementKind::If(_, yes, no) => {
                record_fields(yes, slots, records);
                record_fields(no, slots, records);
            }
            StatementKind::For(_, _, _, body) | StatementKind::While(_, body) => {
                record_fields(body, slots, records);
            }
            _ => {}
        }
    }
}

fn compile(path: &Path, overlays: &Overlays) -> Option<ProjectIndex> {
    let text = overlays.get(path).cloned().or_else(|| {
        if std::fs::metadata(path).ok()?.len() > MAX_SOURCE_BYTES as u64 {
            return None;
        }
        std::fs::read_to_string(path).ok()
    })?;
    let project =
        hydrogen::project::compile_with_overlays(SourceFile::new(0, path, text), overlays);
    let compilation = project.compilation.ok()?;
    let tokens = project
        .sources
        .iter()
        .map(|source| hydrogen::lexer::lex(source).0)
        .collect::<Vec<_>>();
    let mut occurrences = BTreeMap::new();
    let mut declarations = Vec::new();
    let mut records = HashMap::new();
    for function in &compilation.hir.functions {
        record_fields(&function.body, &mut HashMap::new(), &mut records);
    }
    let functions = compilation
        .ast
        .functions
        .iter()
        .filter(|f| f.span.source == 0)
        .map(|f| f.span)
        .collect();
    for binding in &compilation.hir.bindings {
        if binding.name.ends_with(":!initializer") {
            continue;
        }
        if binding.span.source == 0 && binding.span == binding.declaration {
            declarations.push((
                binding.name.rsplit(':').next()?.to_owned(),
                binding.kind,
                binding.visible,
                binding.declaration.start,
            ));
        }
        let position = |span: Span| {
            locate(
                &project.sources[span.source as usize],
                &tokens[span.source as usize],
                binding,
                span,
            )
        };
        if let (Some(site), Some(target)) = (position(binding.span), position(binding.declaration))
        {
            occurrences.insert(site, target);
        }
    }
    let sources = project
        .sources
        .into_iter()
        .map(|source| (source.path.clone(), source))
        .collect();
    Some(ProjectIndex {
        sources,
        occurrences,
        declarations,
        functions,
        records,
    })
}

fn files(root: &Path, paths: &mut BTreeSet<PathBuf>) {
    let mut folders = vec![root.to_path_buf()];
    let mut visited = 0;
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > 8192 || paths.len() >= 256 {
                return;
            }
            let Ok(ty) = entry.file_type() else { continue };
            let path = entry.path();
            if ty.is_dir()
                && !entry.file_name().to_string_lossy().starts_with('.')
                && !matches!(entry.file_name().to_str(), Some("target" | "node_modules"))
            {
                folders.push(path);
            } else if ty.is_file() && path.extension().is_some_and(|x| x == "z") {
                paths.insert(path);
            }
        }
    }
}

impl Index {
    pub fn initialize(&mut self, params: &Value) {
        if let Some(folders) = params["workspaceFolders"].as_array() {
            self.roots.extend(
                folders
                    .iter()
                    .filter_map(|f| f["uri"].as_str())
                    .map(file_path),
            );
        }
        if self.roots.is_empty()
            && let Some(uri) = params["rootUri"].as_str()
        {
            self.roots.push(file_path(uri));
        }
    }
    pub fn invalidate(&mut self, path: &Path) {
        self.projects
            .retain(|root, index| root != path && !index.sources.contains_key(path));
    }
    pub fn clear(&mut self) {
        self.projects.clear();
    }

    pub fn complete(&mut self, params: &Value, documents: &Documents, mut items: Value) -> Value {
        let Some(uri) = params["textDocument"]["uri"].as_str() else {
            return items;
        };
        let path = file_path(uri);
        let Some((_, text)) = documents.get(uri) else {
            return items;
        };
        let line = params["position"]["line"].as_u64().unwrap_or_default() as usize;
        let column = params["position"]["character"].as_u64().unwrap_or_default() as usize;
        let source = SourceFile::new(0, &path, text.clone());
        let tokens = hydrogen::lexer::lex(&source).0;
        let mut words = Vec::new();
        let mut at = 0;
        for token in tokens.iter().filter(|t| t.kind != Kind::Space) {
            let (row, col) = source.utf16_position(token.span.start);
            if row > line || (row == line && col >= column) {
                break;
            }
            if row != line {
                continue;
            }
            at = token.span.start;
            if matches!(token.kind, Kind::Text | Kind::TitleText)
                && source.utf16_position(token.span.end).1 >= column
            {
                return json!([]);
            }
            if token.kind == Kind::Word {
                words.push(&text[token.span.start..token.span.end]);
            }
        }
        let field = matches!(words.as_slice(), [.., "field"] | [.., "field", _]);
        let context = words
            .iter()
            .rev()
            .take(2)
            .find(|w| matches!(**w, "Call" | "call" | "new"))
            .copied();
        let mut overlays = documents
            .iter()
            .map(|(uri, (_, text))| (file_path(uri), text.clone()))
            .collect::<Overlays>();
        if !self.projects.contains_key(&path)
            && let Some(project) = compile(&path, &overlays)
        {
            self.projects.insert(path.clone(), project);
        }
        let fallback;
        let project = if let Some(project) = self.projects.get(&path) {
            project
        } else {
            // Recover a partial expression with a valid statement at the same
            // line. The compiler still resolves the surrounding lexical scope.
            let Some(first) = tokens
                .iter()
                .find(|t| source.utf16_position(t.span.start).0 == line)
            else {
                return items;
            };
            let start = first.span.start;
            let end = start + source.line(line).len();
            let mut repaired = text.clone();
            repaired.replace_range(start..end, "Print nothing.");
            overlays.insert(path.clone(), repaired);
            fallback = compile(&path, &overlays);
            let Some(project) = fallback.as_ref() else {
                return items;
            };
            at = start;
            project
        };
        let contains = |span: Span| span.start <= at && at <= span.end;
        let function = project.functions.iter().find(|s| contains(**s));
        let Some(list) = items.as_array_mut() else {
            return items;
        };
        if field {
            let Some(cursor) = source.utf16_offset(line, column) else {
                return json!([]);
            };
            let mut rest = tokens
                .iter()
                .skip_while(|t| t.span.start < cursor)
                .take_while(|t| !matches!(t.kind, Kind::Newline | Kind::Eof))
                .filter(|t| t.kind != Kind::Space);
            let word = |token: &hydrogen::lexer::Token| &text[token.span.start..token.span.end];
            let receiver = match rest.next() {
                Some(t) if word(t) == "of" => {
                    rest.next().filter(|t| t.kind == Kind::Word).map(word)
                }
                _ => None,
            };
            let mut visible = BTreeMap::new();
            for (name, kind, scope, decl) in &project.declarations {
                if matches!(kind, BindingKind::Local | BindingKind::Parameter)
                    && let Some(scope) = scope
                    && contains(*scope)
                    && function.is_none_or(|f| scope.end <= f.end)
                    && receiver.is_none_or(|r| r == name)
                {
                    let start = visible.entry(name).or_insert(0usize);
                    *start = (*start).max(*decl);
                }
            }
            list.clear();
            for (name, start) in visible {
                if let Some((end, fields)) = project.records.get(&start)
                    && at < *end
                {
                    for key in fields {
                        let label = if receiver.is_some() {
                            key.clone()
                        } else {
                            format!("{key} of {name}")
                        };
                        list.push(json!({"label":label,"kind":5}));
                    }
                }
            }
            return items;
        }
        if let Some(kind) = context {
            let expected = if kind == "new" { 22 } else { 3 };
            list.retain(|item| item["kind"] == expected);
        }
        for (name, kind, visible, _) in &project.declarations {
            let code = match kind {
                BindingKind::Function if context != Some("new") => 3,
                BindingKind::Structure if !matches!(context, Some("call" | "Call")) => 22,
                BindingKind::Local | BindingKind::Parameter
                    if context.is_none()
                        && visible.is_some_and(contains)
                        && function.is_none_or(|f| visible.is_some_and(|v| v.end <= f.end)) =>
                {
                    6
                }
                _ => continue,
            };
            if !list.iter().any(|item| item["label"] == name.as_str()) {
                list.push(json!({"label":name,"kind":code}));
            }
        }
        items
    }

    pub fn answer(&mut self, method: &str, params: &Value, documents: &Documents) -> Value {
        self.resolve(method, params, documents)
            .unwrap_or(Value::Null)
    }
    fn resolve(&mut self, method: &str, params: &Value, documents: &Documents) -> Option<Value> {
        let path = file_path(params["textDocument"]["uri"].as_str()?);
        let pos = &params["position"];
        let cursor = (
            pos["line"].as_u64()? as usize,
            pos["character"].as_u64()? as usize,
        );
        let overlays = documents
            .iter()
            .map(|(uri, (_, text))| (file_path(uri), text.clone()))
            .collect::<Overlays>();
        let mut paths = BTreeSet::from([path.clone()]);
        if method != "textDocument/definition" {
            paths.extend(overlays.keys().cloned());
            for root in &self.roots {
                files(root, &mut paths);
            }
        }
        for root in paths {
            if !self.projects.contains_key(&root)
                && let Some(project) = compile(&root, &overlays)
            {
                self.projects.insert(root, project);
            }
        }
        let index = self.projects.get(&path)?;
        let source = index.sources.get(&path)?;
        let target = index
            .occurrences
            .iter()
            .find(|(site, _)| {
                site.path == path
                    && source.utf16_position(site.start) <= cursor
                    && cursor <= source.utf16_position(site.end)
            })?
            .1;
        let mut refs = BTreeSet::new();
        let mut affected = Vec::new();
        for (root, project) in &self.projects {
            for (site, decl) in &project.occurrences {
                if decl == target {
                    refs.insert(site.clone());
                    affected.push(root);
                }
            }
        }
        let location = |site: &Location| {
            let file = self
                .projects
                .values()
                .find_map(|p| p.sources.get(&site.path))
                .unwrap();
            let point = |at| {
                let (line, character) = file.utf16_position(at);
                json!({"line":line,"character":character})
            };
            json!({"uri":file_uri(&site.path),"range":{"start":point(site.start),"end":point(site.end)}})
        };
        if method == "textDocument/definition" {
            return Some(location(target));
        }
        if method == "textDocument/references" {
            if params["context"]["includeDeclaration"] != true {
                refs.remove(target);
            }
            return Some(Value::Array(refs.iter().map(location).collect()));
        }
        let new_name = params["newName"].as_str()?;
        if !new_name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            || !new_name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            return None;
        }
        let mut changes = BTreeMap::<String, Vec<Value>>::new();
        let mut edited = overlays;
        for site in refs.iter().rev() {
            let item = location(site);
            let text = edited.entry(site.path.clone()).or_insert_with(|| {
                self.projects
                    .values()
                    .find_map(|p| p.sources.get(&site.path))
                    .unwrap()
                    .text
                    .clone()
            });
            text.replace_range(site.start..site.end, new_name);
            changes
                .entry(file_uri(&site.path))
                .or_default()
                .push(json!({"range":item["range"],"newText":new_name}));
        }
        // Re-resolve every affected project. A syntactically valid rename
        // can still capture a shadowed name, so compare binding identities.
        for root in affected.into_iter().collect::<BTreeSet<_>>() {
            let before = &self.projects[root];
            let after = compile(root, &edited)?;
            if before.occurrences.len() != after.occurrences.len() {
                return None;
            }
            let sites = before
                .occurrences
                .keys()
                .zip(after.occurrences.keys())
                .collect::<BTreeMap<_, _>>();
            for (site, decl) in &before.occurrences {
                if after.occurrences.get(*sites.get(site)?)? != *sites.get(decl)? {
                    return None;
                }
            }
        }
        Some(json!({"changes":changes}))
    }
}
