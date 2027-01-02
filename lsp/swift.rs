//! Discover module aliases from the shared parser, including unsaved buffers.
use super::*;
use hydrogen::{
    lexer::{Kind, lex},
    parser::parse,
    swift::{FUNCTIONS, RECORDS},
};

pub(super) fn answer(method: &str, params: &Value, text: &str) -> Value {
    if text.len() > MAX_SOURCE_BYTES {
        return Value::Null;
    }
    let source = SourceFile::new(0, "buffer.z", text.into());
    let (tokens, _) = lex(&source);
    let (program, _) = parse(&source, &tokens);
    let mut entries = vec![];
    for import in &program.imports {
        let prefix = match import.path.as_str() {
            "std:SwiftAPI" => "!swift:",
            "std:SwiftUI" => "!ui:",
            _ => continue,
        };
        if prefix == "!swift:" {
            for (name, params) in FUNCTIONS {
                entries.push((
                    *name,
                    format!("call {name} from {} with {params}", import.alias),
                    3,
                ))
            }
        }
        for (name, fields) in RECORDS {
            if let Some(n) = name.strip_prefix(prefix) {
                let suffix = if fields.is_empty() {
                    String::new()
                } else {
                    format!(" with {}", fields.join(", "))
                };
                entries.push((n, format!("new {n} from {}{suffix}", import.alias), 22))
            }
        }
    }
    if method == "textDocument/completion" {
        return Value::Array(
            entries
                .iter()
                .map(|(name, detail, kind)| json!({"label":name,"kind":kind,"detail":detail}))
                .collect(),
        );
    }
    let line = params["position"]["line"].as_u64().unwrap_or_default() as usize;
    let col = params["position"]["character"].as_u64().unwrap_or_default() as usize;
    let mut word = "";
    let mut called = None;
    let mut previous = "";
    for token in tokens.iter().filter(|t| t.kind == Kind::Word) {
        let (row, start) = source.utf16_position(token.span.start);
        if row > line || row == line && start > col {
            break;
        }
        if row != line {
            continue;
        }
        let current = &text[token.span.start..token.span.end];
        if start + current.len() >= col {
            word = current
        }
        if matches!(previous, "call" | "Call" | "new") {
            called = Some(current)
        }
        previous = current;
    }
    if method == "textDocument/definition" {
        let span = program
            .functions
            .iter()
            .find(|f| f.name == word)
            .map(|f| f.span)
            .or_else(|| {
                program
                    .structures
                    .iter()
                    .find(|s| s.name == word)
                    .map(|s| s.span)
            });
        if let Some(span) = span {
            let (l, c) = source.utf16_position(span.start);
            let pos = json!({"line":l,"character":c});
            return json!({"uri":params["textDocument"]["uri"],"range":{"start":pos,"end":pos}});
        }
        return Value::Null;
    }
    if method == "textDocument/signatureHelp" {
        if let Some((_, label, _)) = entries.iter().find(|(n, _, _)| Some(*n) == called) {
            return json!({"signatures":[{"label":label}],"activeSignature":0});
        }
    } else if let Some((_, detail, _)) = entries.iter().find(|(n, _, _)| *n == word) {
        return json!({"contents":{"kind":"plaintext","value":detail}});
    }
    Value::Null
}

#[test]
fn imported_metadata_and_local_definition() {
    let src = "Use \"std:SwiftAPI\" as api.\nFunction home using request.\nReturn nothing.\nEnd function.\nLet r be call route from api with \"GET\", \"/\", home.";
    let mut params =
        json!({"position":{"line":4,"character":16},"textDocument":{"uri":"file:///example.z"}});
    assert!(
        answer("textDocument/hover", &params, src)["contents"]["value"]
            .as_str()
            .unwrap()
            .contains("from api")
    );
    assert!(
        answer("textDocument/completion", &params, src)
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["label"] == "Endpoint")
    );
    params["position"]["character"] = json!(46);
    assert_eq!(
        answer("textDocument/definition", &params, src)["range"]["start"]["line"],
        1
    );
    assert!(
        answer("textDocument/signatureHelp", &params, src)["signatures"][0]["label"]
            .as_str()
            .unwrap()
            .contains("method, path")
    );
}
