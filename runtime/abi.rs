//! ABI 2 builtin identifiers shared by the compiler and native runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Builtin {
    Input,
    Integer,
    Number,
    Text,
    Length,
    Append,
    Read,
    Write,
    Split,
    Join,
    Range,
    Absolute,
    Floor,
    Contains,
    Record,
    Field,
    ReplaceField,
    Success,
    Failure,
    Succeeded,
    Unwrap,
    Error,
    ErrorCode,
    ErrorMessage,
    ReadResult,
    WriteResult,
    NumberResult,
}
impl Builtin {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "input" => Self::Input,
            "integer" => Self::Integer,
            "number" => Self::Number,
            "text" => Self::Text,
            "length" => Self::Length,
            "append" => Self::Append,
            "read" => Self::Read,
            "write" => Self::Write,
            "split" => Self::Split,
            "join" => Self::Join,
            "range" => Self::Range,
            "absolute" => Self::Absolute,
            "floor" => Self::Floor,
            "contains" => Self::Contains,
            "success" => Self::Success,
            "failure" => Self::Failure,
            "succeeded" => Self::Succeeded,
            "unwrap" => Self::Unwrap,
            "error" => Self::Error,
            "errorCode" => Self::ErrorCode,
            "errorMessage" => Self::ErrorMessage,
            "readResult" => Self::ReadResult,
            "writeResult" => Self::WriteResult,
            "numberResult" => Self::NumberResult,
            _ => return None,
        })
    }
    pub fn from_code(code: u32) -> Option<Self> {
        [
            Self::Input,
            Self::Integer,
            Self::Number,
            Self::Text,
            Self::Length,
            Self::Append,
            Self::Read,
            Self::Write,
            Self::Split,
            Self::Join,
            Self::Range,
            Self::Absolute,
            Self::Floor,
            Self::Contains,
            Self::Record,
            Self::Field,
            Self::ReplaceField,
            Self::Success,
            Self::Failure,
            Self::Succeeded,
            Self::Unwrap,
            Self::Error,
            Self::ErrorCode,
            Self::ErrorMessage,
            Self::ReadResult,
            Self::WriteResult,
            Self::NumberResult,
        ]
        .get(code as usize)
        .copied()
    }
    pub fn arity(self) -> usize {
        match self {
            Self::Error | Self::WriteResult => 2,
            Self::Record | Self::ReplaceField => 3,
            Self::Field => 2,
            Self::Input => 0,
            Self::Append
            | Self::Write
            | Self::Split
            | Self::Join
            | Self::Range
            | Self::Contains => 2,
            _ => 1,
        }
    }
}

/// Optional SwiftAPI SQLite v1 operations. Keep discriminants stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum StoreOp {
    Open = 0,
    Insert = 1,
    Get = 2,
    Replace = 3,
    Delete = 4,
    All = 5,
    Page = 6,
    Batch = 7,
    Query = 8,
}
impl StoreOp {
    pub fn resolve(name: &str) -> Option<(Self, usize)> {
        Some(match name {
            "openStore" => (Self::Open, 2),
            "insert" => (Self::Insert, 2),
            "fetch" => (Self::Get, 2),
            "replace" => (Self::Replace, 3),
            "remove" => (Self::Delete, 2),
            "pageAfter" => (Self::Page, 3),
            "insertBatch" => (Self::Batch, 2),
            "entries" => (Self::All, 1),
            "query" => (Self::Query, 2),
            _ => return None,
        })
    }
}
