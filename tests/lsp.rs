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
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///test.z","languageId":"z-plus-plus","version":1,"text":"# 🚀\nFind inequalities of x>0"}}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"file:///test.z","version":2},"contentChanges":[{"text":"# 🚀\nFind inequalities of x>0."}]}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":"file:///test.z"}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"shutdown"}),
        json!({"jsonrpc":"2.0","method":"exit"}),
    ];
    let replies = exchange(messages);
    assert_eq!(replies.len(), 5);
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "Z++");
    let source = zpp::source::SourceFile::new(0, "test.z", "# 🚀\nFind inequalities of x>0".into());
    let diagnostic = zpp::compile(&source).unwrap_err()[0].json(&source);
    assert_eq!(replies[1]["params"]["diagnostics"][0], diagnostic);
    assert_eq!(replies[2]["params"]["diagnostics"], json!([]));
    assert_eq!(replies[3]["params"]["diagnostics"], json!([]));
}

fn exchange(messages: Vec<Value>) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_zpp-lsp"))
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
    std::fs::write(dir.path().join("helper.z"), helper).unwrap();
    std::fs::write(dir.path().join("other.z"), helper).unwrap();
    let text = "Use \"helper.z\" as h.\nUse \"other.z\" as other.\nPrint call transform from h with 1.\nPrint call transform from other with 2.\nPrint \"transform\".\n# transform\nLet count be 1.\nIf true.\nLet otherCount be 2.\nPrint count.\nEnd if.";
    let params = |line, character| json!({"textDocument":{"uri":uri("root.z")},"position":{"line":line,"character":character},"context":{"includeDeclaration":true}});
    let mut rename = params(2, 15);
    rename["newName"] = json!("convert");
    let mut capture = params(9, 8);
    capture["newName"] = json!("otherCount");
    let messages = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"rootUri":uri("")}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri("root.z"),"version":1,"text":text}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":params(2,15)}),
        json!({"jsonrpc":"2.0","id":3,"method":"textDocument/references","params":params(2,15)}),
        json!({"jsonrpc":"2.0","id":4,"method":"textDocument/rename","params":rename}),
        json!({"jsonrpc":"2.0","id":5,"method":"textDocument/rename","params":capture}),
        json!({"jsonrpc":"2.0","id":7,"method":"textDocument/completion","params":params(9,8)}),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri("root.z"),"version":2},"contentChanges":[{"text":text.replace("Print count.","Print co")} ]}}),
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
