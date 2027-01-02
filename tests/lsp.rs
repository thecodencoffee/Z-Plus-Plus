use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn shared_diagnostics_lifecycle() {
    let messages = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
        json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///test.hydro","languageId":"hydro","version":1,"text":"# 🚀\nFind inequalities of x>0"}}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"file:///test.hydro","version":2},"contentChanges":[{"text":"# 🚀\nFind inequalities of x>0."}]}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":"file:///test.hydro"}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"shutdown"}),
        json!({"jsonrpc":"2.0","method":"exit"}),
    ];
    let replies = exchange(messages);
    assert_eq!(replies.len(), 5);
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "Hydrogen");
    let source =
        hydro::source::SourceFile::new(0, "test.hydro", "# 🚀\nFind inequalities of x>0".into());
    let diagnostic = hydro::compile(&source).unwrap_err()[0].json(&source);
    assert_eq!(replies[1]["params"]["diagnostics"][0], diagnostic);
    assert_eq!(replies[2]["params"]["diagnostics"], json!([]));
    assert_eq!(replies[3]["params"]["diagnostics"], json!([]));
}

#[test]
fn incremental_changes_are_ordered_atomic_and_versioned() {
    let uri = "file:///incremental.hydro";
    let change = |version, edits| {
        json!({"jsonrpc":"2.0","method":"textDocument/didChange",
        "params":{"textDocument":{"uri":uri,"version":version},"contentChanges":edits}})
    };
    let edit = |line, start, end, text| {
        json!({"range":{"start":{"line":line,"character":start},
        "end":{"line":line,"character":end}},"text":text})
    };
    let replies = exchange(vec![
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":
            {"uri":uri,"version":1,"text":"# 🚀\r\nPrint 1"}}}),
        change(2, vec![edit(0, 2, 4, "ok"), edit(1, 7, 7, ".")]),
        change(3, vec![edit(1, 7, 8, ""), edit(0, 0, 99, "")]),
        change(1, vec![edit(1, 7, 8, "")]),
        change(4, vec![edit(0, 2, 4, "🚀")]),
        change(5, vec![edit(0, 3, 4, "")]),
        change(6, vec![edit(1, 7, 8, "")]),
        json!({"jsonrpc":"2.0","id":2,"method":"shutdown"}),
        json!({"jsonrpc":"2.0","method":"exit"}),
    ]);
    assert_eq!(
        replies[0]["result"]["capabilities"]["textDocumentSync"]["change"],
        2
    );
    assert_eq!(replies.len(), 6);
    for (reply, version) in replies[1..5].iter().zip([1, 2, 4, 6]) {
        assert_eq!(reply["params"]["version"], version);
        assert_eq!(
            reply["params"]["diagnostics"] == json!([]),
            matches!(version, 2 | 4)
        );
    }
}

#[test]
fn unsaved_import_changes_recheck_the_importer() {
    let root = "file:///importer.hydro";
    let module = "file:///unsaved-helper.hydro";
    let open = |uri, text| {
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen",
        "params":{"textDocument":{"uri":uri,"version":1,"text":text}}})
    };
    let replies = exchange(vec![
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
        open(
            root,
            "Use \"unsaved-helper.hydro\" as h.\nPrint call transform from h with 1.",
        ),
        open(
            module,
            "Export transform.\nFunction transform using x.\nReturn x.\nEnd function.",
        ),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":
            {"uri":module,"version":2},"contentChanges":[{"text":"Print 1."}]}}),
        json!({"jsonrpc":"2.0","id":2,"method":"shutdown"}),
        json!({"jsonrpc":"2.0","method":"exit"}),
    ]);
    let errors: Vec<_> = replies
        .iter()
        .filter(|r| r["params"]["uri"] == root)
        .map(|r| r["params"]["diagnostics"] != json!([]))
        .collect();
    assert_eq!(errors, [true, false, true]);
}

#[test]
fn field_completion_uses_the_visible_record_constructor() {
    let uri = "file:///records.hydro";
    let text = "Use \"std:SwiftUI\" as ui.\nStructure Person with name, age.\nLet card be new Person with \"Ada\", 4.\nIf true.\nLet card be new Heading from ui with \"Hello\".\nPrint field co of card.\nEnd if.\nPrint field na of card.\nSet card to 1.\nPrint field na of card.";
    let completion = |id, line| {
        json!({"jsonrpc":"2.0","id":id,"method":"textDocument/completion",
        "params":{"textDocument":{"uri":uri},"position":{"line":line,"character":14}}})
    };
    let replies = exchange(vec![
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":text}}}),
        completion(2, 5),
        completion(3, 7),
        completion(4, 9),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":text.replace("Print field co of card.","Print field co")}]}}),
        completion(5, 5),
        json!({"jsonrpc":"2.0","id":6,"method":"shutdown"}),
        json!({"jsonrpc":"2.0","method":"exit"}),
    ]);
    let labels = |id| {
        replies.iter().find(|r| r["id"] == id).unwrap()["result"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["label"].as_str().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(labels(2), ["content"]);
    assert_eq!(labels(3), ["name", "age"]);
    assert!(labels(4).is_empty());
    assert_eq!(labels(5), ["content of card"]);
}

fn exchange(messages: Vec<Value>) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hydro-lsp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut input = child.stdin.take().unwrap();
        for message in messages {
            let body = serde_json::to_vec(&message).unwrap();
            write!(input, "Content-Length: {}\r\n\r\n", body.len()).unwrap();
            input.write_all(&body).unwrap();
        }
    }
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    let mut bytes = result.stdout.as_slice();
    let mut replies = Vec::<Value>::new();
    while !bytes.is_empty() {
        let end = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let header = std::str::from_utf8(&bytes[..end]).unwrap();
        let n: usize = header.split(':').nth(1).unwrap().trim().parse().unwrap();
        replies.push(serde_json::from_slice(&bytes[end + 4..end + 4 + n]).unwrap());
        bytes = &bytes[end + 4 + n..];
    }
    replies
}

#[test]
fn resolves_module_references_and_rejects_capturing_rename() {
    let dir = tempfile::tempdir().unwrap();
    let uri = |name: &str| {
        format!(
            "file:///{}",
            dir.path()
                .join(name)
                .to_string_lossy()
                .replace('\\', "/")
                .trim_start_matches('/')
        )
    };
    let helper = "Export transform.\nFunction transform using value.\nReturn value.\nEnd function.";
    std::fs::write(dir.path().join("helper.hydro"), helper).unwrap();
    std::fs::write(dir.path().join("other.hydro"), helper).unwrap();
    let text = "Use \"helper.hydro\" as h.\nUse \"other.hydro\" as other.\nPrint call transform from h with 1.\nPrint call transform from other with 2.\nPrint \"transform\".\n# transform\nLet count be 1.\nIf true.\nLet otherCount be 2.\nPrint count.\nEnd if.";
    let params = |line, character| json!({"textDocument":{"uri":uri("root.hydro")},"position":{"line":line,"character":character},"context":{"includeDeclaration":true}});
    let mut rename = params(2, 15);
    rename["newName"] = json!("convert");
    let mut capture = params(9, 8);
    capture["newName"] = json!("otherCount");
    let messages = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"rootUri":uri("")}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri("root.hydro"),"version":1,"text":text}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":params(2,15)}),
        json!({"jsonrpc":"2.0","id":3,"method":"textDocument/references","params":params(2,15)}),
        json!({"jsonrpc":"2.0","id":4,"method":"textDocument/rename","params":rename}),
        json!({"jsonrpc":"2.0","id":5,"method":"textDocument/rename","params":capture}),
        json!({"jsonrpc":"2.0","id":7,"method":"textDocument/completion","params":params(9,8)}),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri("root.hydro"),"version":2},"contentChanges":[{"text":text.replace("Print count.","Print co")} ]}}),
        json!({"jsonrpc":"2.0","id":8,"method":"textDocument/completion","params":params(9,8)}),
        json!({"jsonrpc":"2.0","id":6,"method":"shutdown"}),
        json!({"jsonrpc":"2.0","method":"exit"}),
    ];
    let replies = exchange(messages);
    let result = |id| &replies.iter().find(|r| r["id"] == id).unwrap()["result"];
    assert_eq!(result(2)["range"]["start"]["line"], 1);
    assert_eq!(result(3).as_array().unwrap().len(), 3);
    let changes = result(4)["changes"].as_object().unwrap();
    assert_eq!(changes.len(), 2);
    assert_eq!(
        changes
            .values()
            .map(|v| v.as_array().unwrap().len())
            .sum::<usize>(),
        3
    );
    assert!(result(5).is_null());
    for id in [7, 8] {
        let items = result(id).as_array().unwrap();
        assert!(items.iter().any(|item| item["label"] == "count"));
        assert!(items.iter().any(|item| item["label"] == "otherCount"));
    }
}
