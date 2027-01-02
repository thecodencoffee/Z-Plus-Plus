use crate::source::{SourceFile, Span};

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
    pub help: Option<String>,
}
impl Diagnostic {
    pub fn new(code: &'static str, message: impl Into<String>, span: Span) -> Self {
        Self {
            code,
            message: message.into(),
            span,
            help: None,
        }
    }
    pub fn render(&self, source: &SourceFile) -> String {
        let (line, col) = source.position(self.span.start);
        let mut rendered = format!(
            "error[{}]: {}\n --> {}:{}:{}\n{} | {}\n  | {}^\n",
            self.code,
            self.message,
            source.path.display(),
            line + 1,
            col + 1,
            line + 1,
            source.line(line),
            " ".repeat(col)
        );
        if let Some(help) = &self.help {
            rendered.push_str(&format!("help: {help}\n"));
        }
        rendered
    }
    pub fn json(&self, source: &SourceFile) -> serde_json::Value {
        let (line, character) = source.utf16_position(self.span.start);
        let (el, ec) = source.utf16_position(self.span.end);
        serde_json::json!({"range":{"start":{"line":line,"character":character},"end":{"line":el,"character":ec}},"severity":1,"code":self.code,"source":"Hydrogen","message":self.message})
    }
}
