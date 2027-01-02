use crate::{
    diagnostic::Diagnostic,
    source::{SourceFile, Span},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Word,
    Number,
    Text,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Greater,
    Less,
    GreaterEqual,
    LessEqual,
    Equal,
    NotEqual,
    LeftParen,
    RightParen,
    Period,
    Comma,
    Hash,
    TitleText,
    Space,
    Newline,
    Invalid,
    Eof,
}
#[derive(Clone, Debug)]
pub struct Token {
    pub kind: Kind,
    pub span: Span,
}
pub fn lex(source: &SourceFile) -> (Vec<Token>, Vec<Diagnostic>) {
    let s = &source.text;
    // English statements include separate whitespace and punctuation tokens.
    // Bound speculative allocation for long titles and other sparse inputs.
    let mut tokens = Vec::with_capacity((s.len() / 2).min(16 * 1024) + 1);
    let mut errors = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let start = i;
        let c = s[i..].chars().next().unwrap();
        i += c.len_utf8();
        let kind = match c {
            ' ' | '\t' => {
                while s
                    .as_bytes()
                    .get(i)
                    .is_some_and(|b| matches!(b, b' ' | b'\t'))
                {
                    i += 1;
                }
                Kind::Space
            }
            '\r' => {
                if s.as_bytes().get(i) == Some(&b'\n') {
                    i += 1;
                }
                Kind::Newline
            }
            '\n' => Kind::Newline,
            '#' => {
                tokens.push(Token {
                    kind: Kind::Hash,
                    span: source.span(start, i),
                });
                let begin = i;
                while i < s.len() && !matches!(s.as_bytes()[i], b'\r' | b'\n') {
                    i += s[i..].chars().next().unwrap().len_utf8();
                }
                tokens.push(Token {
                    kind: Kind::TitleText,
                    span: source.span(begin, i),
                });
                continue;
            }
            '0'..='9' => {
                while s.as_bytes().get(i).is_some_and(u8::is_ascii_digit) {
                    i += 1;
                }
                if s.as_bytes().get(i) == Some(&b'.')
                    && s.as_bytes().get(i + 1).is_some_and(u8::is_ascii_digit)
                {
                    i += 1;
                    while s.as_bytes().get(i).is_some_and(u8::is_ascii_digit) {
                        i += 1;
                    }
                }
                if i - start > 1024 {
                    errors.push(Diagnostic::new(
                        "H0003",
                        "numeric literal exceeds 1024 bytes",
                        source.span(start, i),
                    ));
                }
                Kind::Number
            }
            '"' => {
                let mut closed = false;
                let mut escaped = false;
                while i < s.len() {
                    let ch = s[i..].chars().next().unwrap();
                    if matches!(ch, '\r' | '\n') {
                        break;
                    }
                    i += ch.len_utf8();
                    if escaped {
                        escaped = false;
                    } else if ch == '\\' {
                        escaped = true;
                    } else if ch == '"' {
                        closed = true;
                        break;
                    }
                }
                if !closed {
                    errors.push(Diagnostic::new(
                        "H0002",
                        "unterminated quoted text",
                        source.span(start, i),
                    ));
                } else if serde_json::from_str::<String>(&s[start..i]).is_err() {
                    errors.push(Diagnostic::new(
                        "H0002",
                        "invalid text escape or control character",
                        source.span(start, i),
                    ));
                }
                Kind::Text
            }
            '+' => Kind::Plus,
            '-' => Kind::Minus,
            '*' => Kind::Star,
            '/' => Kind::Slash,
            '%' => Kind::Percent,
            '>' | '<' | '=' | '!' => {
                let eq = s.as_bytes().get(i) == Some(&b'=');
                if eq {
                    i += 1;
                }
                match (c, eq) {
                    ('>', false) => Kind::Greater,
                    ('>', true) => Kind::GreaterEqual,
                    ('<', false) => Kind::Less,
                    ('<', true) => Kind::LessEqual,
                    ('=', true) => Kind::Equal,
                    ('!', true) => Kind::NotEqual,
                    _ => {
                        errors.push(Diagnostic::new(
                            "H0001",
                            "use English assignment or a complete comparison operator",
                            source.span(start, i),
                        ));
                        Kind::Invalid
                    }
                }
            }
            '(' => Kind::LeftParen,
            ')' => Kind::RightParen,
            '.' => Kind::Period,
            ',' => Kind::Comma,
            c if c.is_ascii_alphabetic() || c == '_' => {
                while s
                    .as_bytes()
                    .get(i)
                    .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                {
                    i += 1;
                }
                Kind::Word
            }
            _ => {
                errors.push(Diagnostic::new(
                    "H0001",
                    format!("invalid source character {c:?}"),
                    source.span(start, i),
                ));
                Kind::Invalid
            }
        };
        tokens.push(Token {
            kind,
            span: source.span(start, i),
        });
    }
    tokens.push(Token {
        kind: Kind::Eof,
        span: source.span(i, i),
    });
    (tokens, errors)
}
