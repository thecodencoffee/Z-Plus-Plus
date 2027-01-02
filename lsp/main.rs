//! Minimal LSP 3.17 transport: incremental document synchronization and shared frontend diagnostics.
mod swift;
mod symbols;
use hydro::source::{MAX_SOURCE_BYTES, SourceFile};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
};

fn send(out: &mut impl Write, value: Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(&value)?;
    write!(out, "Content-Length: {}\r\n\r\n", bytes.len())?;
    out.write_all(&bytes)?;
    out.flush()
}
fn receive(input: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut length = None;
    let mut total = 0;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        total += line.len();
        if total > 8192 {
            return Err(io::Error::other("oversized LSP headers"));
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((key, value)) = line.split_once(':')
            && key.eq_ignore_ascii_case("Content-Length")
        {
            length = Some(value.trim().parse::<usize>().map_err(io::Error::other)?);
        }
    }
    let size = length.ok_or_else(|| io::Error::other("missing Content-Length"))?;
    if size > MAX_SOURCE_BYTES * 8 {
        return Err(io::Error::other("oversized LSP message"));
    }
    let mut bytes = vec![0; size];
    input.read_exact(&mut bytes)?;
    Ok(Some(serde_json::from_slice(&bytes)?))
}
fn file_path(uri: &str) -> PathBuf {
    let Some(raw) = uri.strip_prefix("file://") else {
        return PathBuf::from(uri);
    };
    let raw = raw
        .strip_prefix("localhost/")
        .map(|s| format!("/{s}"))
        .unwrap_or_else(|| raw.into());
    let bytes = raw.as_bytes();
    let mut decoded = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(a), Some(b)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            )
        {
            decoded.push((a * 16 + b) as u8);
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    let mut path = String::from_utf8_lossy(&decoded).into_owned();
    if cfg!(windows) && path.starts_with('/') && path.as_bytes().get(2) == Some(&b':') {
        path.remove(0);
    } else if !path.starts_with('/') {
        path = format!("//{path}");
    }
    let path = PathBuf::from(path);
    std::fs::canonicalize(&path).unwrap_or(path)
}
fn file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let raw = raw
        .strip_prefix("//?/UNC/")
        .map(|s| format!("//{s}"))
        .unwrap_or_else(|| raw.strip_prefix("//?/").unwrap_or(&raw).into());
    let mut encoded = String::new();
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~:".contains(&b) {
            encoded.push(b as char)
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    if encoded.starts_with("//") {
        format!("file:{encoded}")
    } else if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}
// Each range refers to the result of the previous edit. Publish only a
// complete batch so a malformed range cannot corrupt an unsaved document.
fn apply_changes(previous: &str, changes: &Value) -> Option<String> {
    let mut text = previous.to_owned();
    for change in changes.as_array()? {
        let replacement = change["text"].as_str()?;
        if let Some(range) = change.get("range") {
            let mut source = SourceFile::new(0, "", text);
            let offset = |pos: &Value| {
                source.utf16_offset(
                    pos["line"].as_u64()?.try_into().ok()?,
                    pos["character"].as_u64()?.try_into().ok()?,
                )
            };
            let start = offset(&range["start"])?;
            let end = offset(&range["end"])?;
            if end < start
                || source.text.len() - (end - start) + replacement.len() > MAX_SOURCE_BYTES
            {
                return None;
            }
            source.text.replace_range(start..end, replacement);
            text = source.text;
        } else {
            text = replacement.to_owned();
        }
    }
    Some(text)
}

// Successful projects have a complete dependency list. Failed projects
// can reference missing files, so their diagnostics must be recomputed.
type Checked = HashMap<PathBuf, HashSet<PathBuf>>;

fn diagnostics(
    out: &mut impl Write,
    documents: &HashMap<String, (i64, String)>,
    published: &mut HashSet<String>,
    checked: &mut Checked,
) -> io::Result<()> {
    let overlays: HashMap<_, _> = documents
        .iter()
        .map(|(uri, (_, text))| (file_path(uri), text.clone()))
        .collect();
    let uris: HashMap<_, _> = documents
        .keys()
        .map(|uri| (file_path(uri), uri.clone()))
        .collect();
    let mut grouped: BTreeMap<String, Vec<Value>> = documents
        .keys()
        .map(|uri| (uri.clone(), Vec::new()))
        .collect();
    for (uri, (_, text)) in documents {
        let path = file_path(uri);
        if checked.contains_key(&path) {
            continue;
        }
        let project = hydro::project::compile_with_overlays(
            SourceFile::new(0, &path, text.clone()),
            &overlays,
        );
        let Err(errors) = project.compilation else {
            checked.insert(path, project.sources.into_iter().map(|s| s.path).collect());
            continue;
        };
        for error in errors {
            let source = &project.sources[error.span.source as usize];
            let target = uris
                .get(&source.path)
                .cloned()
                .unwrap_or_else(|| file_uri(&source.path));
            let list = grouped.entry(target).or_default();
            let diagnostic = error.json(source);
            if !list.contains(&diagnostic) {
                list.push(diagnostic);
            }
        }
    }
    let next = grouped.keys().cloned().collect();
    for stale in published.iter() {
        grouped.entry(stale.clone()).or_default();
    }
    for (uri, diagnostics) in grouped {
        let mut params = json!({"uri":uri,"diagnostics":diagnostics});
        if let Some((version, _)) = documents.get(&uri) {
            params["version"] = json!(version);
        }
        send(
            out,
            json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":params}),
        )?;
    }
    *published = next;
    Ok(())
}
fn run() -> io::Result<u8> {
    let mut input = io::BufReader::new(io::stdin());
    let mut out = io::stdout().lock();
    let mut documents = HashMap::<String, (i64, String)>::new();
    let mut published = HashSet::new();
    let mut checked = Checked::new();
    let mut index = symbols::Index::default();
    let mut shutdown = false;
    let mut initialized = false;
    while let Some(message) = receive(&mut input)? {
        let method = message["method"].as_str().unwrap_or("");
        let id = message.get("id");
        let params = &message["params"];
        if method == "exit" {
            return Ok(if shutdown { 0 } else { 1 });
        }
        if shutdown {
            if let Some(id) = id {
                send(
                    &mut out,
                    json!({"jsonrpc":"2.0","id":id,"error":{"code":-32600,"message":"server has shut down"}}),
                )?;
            }
            continue;
        }
        match method {
            "initialize" => {
                initialized = true;
                index.initialize(params);
                send(
                    &mut out,
                    json!({"jsonrpc":"2.0","id":id,"result":{"capabilities":{"textDocumentSync":{"openClose":true,"change":2},"positionEncoding":"utf-16","completionProvider":{},"hoverProvider":true,"definitionProvider":true,"referencesProvider":true,"renameProvider":true,"signatureHelpProvider":{"triggerCharacters":[","]}},"serverInfo":{"name":"Hydrogen","version":env!("CARGO_PKG_VERSION")}}}),
                )?;
            }
            "textDocument/completion"
            | "textDocument/hover"
            | "textDocument/definition"
            | "textDocument/references"
            | "textDocument/rename"
            | "textDocument/signatureHelp"
                if initialized =>
            {
                let result = params["textDocument"]["uri"]
                    .as_str()
                    .and_then(|uri| documents.get(uri))
                    .map(|(_, text)| {
                        if matches!(
                            method,
                            "textDocument/definition"
                                | "textDocument/references"
                                | "textDocument/rename"
                        ) {
                            let result = index.answer(method, params, &documents);
                            if !result.is_null() || method != "textDocument/definition" {
                                return result;
                            }
                        }
                        let result = swift::answer(method, params, text);
                        if method == "textDocument/completion" {
                            return index.complete(params, &documents, result);
                        }
                        result
                    })
                    .unwrap_or(Value::Null);
                send(&mut out, json!({"jsonrpc":"2.0","id":id,"result":result}))?;
            }
            "shutdown" => {
                shutdown = true;
                send(&mut out, json!({"jsonrpc":"2.0","id":id,"result":null}))?;
            }
            "initialized" | "$/cancelRequest" | "$/setTrace" => {}
            "textDocument/didOpen" | "textDocument/didChange" if initialized => {
                let doc = &params["textDocument"];
                let Some(uri) = doc["uri"].as_str() else {
                    continue;
                };
                let Some(version) = doc["version"].as_i64() else {
                    continue;
                };
                if documents.get(uri).is_some_and(|(v, _)| *v >= version) {
                    continue;
                }
                let text = if method == "textDocument/didOpen" {
                    doc["text"].as_str().map(str::to_owned)
                } else {
                    documents.get(uri).and_then(|(_, previous)| {
                        apply_changes(previous, &params["contentChanges"])
                    })
                };
                if let Some(text) = text {
                    documents.insert(uri.into(), (version, text));
                    let path = file_path(uri);
                    index.invalidate(&path);
                    checked.retain(|_, sources| !sources.contains(&path));
                    diagnostics(&mut out, &documents, &mut published, &mut checked)?;
                }
            }
            "workspace/didChangeWatchedFiles"
            | "workspace/didCreateFiles"
            | "workspace/didDeleteFiles"
            | "workspace/didRenameFiles" => {
                index.clear();
                checked.clear();
                diagnostics(&mut out, &documents, &mut published, &mut checked)?;
            }
            "textDocument/didClose" => {
                if let Some(uri) = params["textDocument"]["uri"].as_str() {
                    documents.remove(uri);
                    let path = file_path(uri);
                    index.invalidate(&path);
                    checked.retain(|_, sources| !sources.contains(&path));
                    diagnostics(&mut out, &documents, &mut published, &mut checked)?;
                }
            }
            _ => {
                if let Some(id) = id {
                    send(
                        &mut out,
                        json!({"jsonrpc":"2.0","id":id,"error":{"code":if initialized{-32601}else{-32002},"message":if initialized{"method not implemented"}else{"server not initialized"}}}),
                    )?;
                }
            }
        }
    }
    Ok(if shutdown { 0 } else { 1 })
}
fn main() {
    match run() {
        Ok(code) => std::process::exit(code.into()),
        Err(e) => {
            eprintln!("Hydrogen language server: {e}");
            std::process::exit(2);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unsaved_imports_and_uri_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let dependency = dir.path().join("helper with spaces.hydro");
        std::fs::write(
            &dependency,
            "Export transform.\nFunction transform using n.\nReturn n.\nEnd function.",
        )
        .unwrap();
        let root = dir.path().join("root.hydro");
        std::fs::write(&root, "").unwrap();
        let root_uri = file_uri(&root);
        let dependency_uri = file_uri(&dependency);
        assert_eq!(
            file_path(&dependency_uri),
            std::fs::canonicalize(&dependency).unwrap()
        );
        let mut docs = HashMap::from([(
            root_uri.clone(),
            (
                1,
                "Use \"helper with spaces.hydro\" as h.\nPrint call transform from h with 7."
                    .into(),
            ),
        )]);
        let mut published = HashSet::new();
        let mut checked = Checked::new();
        let mut out = Vec::new();
        diagnostics(&mut out, &docs, &mut published, &mut checked).unwrap();
        assert!(!String::from_utf8(out).unwrap().contains("H2001"));
        checked.retain(|_, sources| !sources.contains(&dependency));
        docs.insert(
            dependency_uri.clone(),
            (
                2,
                "Export transform.\nFunction transform using n.\nReturn unknown.\nEnd function."
                    .into(),
            ),
        );
        let mut out = Vec::new();
        diagnostics(&mut out, &docs, &mut published, &mut checked).unwrap();
        let output = String::from_utf8(out).unwrap();
        assert!(output.contains("H2001"));
        assert!(output.contains(&dependency_uri));
    }
}
