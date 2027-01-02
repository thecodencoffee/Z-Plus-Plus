use std::path::PathBuf;

pub const MAX_SOURCE_BYTES: usize = 1_048_576;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub source: u32,
    pub start: usize,
    pub end: usize,
}
impl Span {
    pub fn join(self, other: Self) -> Self {
        Self {
            end: other.end,
            ..self
        }
    }
}

#[derive(Debug)]
pub struct SourceFile {
    pub id: u32,
    pub path: PathBuf,
    pub text: String,
    lines: Vec<usize>,
}
impl SourceFile {
    pub fn new(id: u32, path: impl Into<PathBuf>, text: String) -> Self {
        let mut lines = vec![0];
        let bytes = text.as_bytes();
        for (i, b) in bytes.iter().enumerate() {
            if *b == b'\n' || *b == b'\r' && bytes.get(i + 1) != Some(&b'\n') {
                lines.push(i + 1);
            }
        }
        Self {
            id,
            path: path.into(),
            text,
            lines,
        }
    }
    pub fn span(&self, start: usize, end: usize) -> Span {
        Span {
            source: self.id,
            start,
            end,
        }
    }
    pub(crate) fn line_index(&self, offset: usize) -> usize {
        self.lines.partition_point(|x| *x <= offset) - 1
    }
    pub fn position(&self, offset: usize) -> (usize, usize) {
        let offset = offset.min(self.text.len());
        let line = self.line_index(offset);
        (line, self.text[self.lines[line]..offset].chars().count())
    }
    pub fn utf16_position(&self, offset: usize) -> (usize, usize) {
        let offset = offset.min(self.text.len());
        let line = self.line_index(offset);
        (
            line,
            self.text[self.lines[line]..offset].encode_utf16().count(),
        )
    }
    /// Translate a UTF-16 position without splitting a scalar or a line ending.
    pub fn utf16_offset(&self, line: usize, mut column: usize) -> Option<usize> {
        let start = *self.lines.get(line)?;
        let text = self.line(line);
        for (offset, ch) in text.char_indices() {
            if column == 0 {
                return Some(start + offset);
            }
            column = column.checked_sub(ch.len_utf16())?;
        }
        (column == 0).then_some(start + text.len())
    }

    pub fn line(&self, line: usize) -> &str {
        self.text[self.lines[line]..self.lines.get(line + 1).copied().unwrap_or(self.text.len())]
            .trim_end_matches(['\r', '\n'])
    }
}
