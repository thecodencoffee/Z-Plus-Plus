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
    assert_eq!(replies.len(), 5);
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "Z++");
    let source = zpp::source::SourceFile::new(0, "test.z", "# 🚀\nFind inequalities of x>0".into());
    let diagnostic = zpp::compile(&source).unwrap_err()[0].json(&source);
    assert_eq!(replies[1]["params"]["diagnostics"][0], diagnostic);
    assert_eq!(replies[2]["params"]["diagnostics"], json!([]));
    assert_eq!(replies[3]["params"]["diagnostics"], json!([]));
}
