use crate::source::Span;
#[derive(Clone, Debug)]
pub struct Program {
    pub structures: Vec<Structure>,
    pub statements: Vec<Statement>,
    pub functions: Vec<Function>,
    pub imports: Vec<Import>,
    pub exports: Vec<(String, Span)>,
}
#[derive(Clone, Debug)]
pub struct Structure {
    pub name: String,
    pub fields: Vec<String>,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub struct Import {
    pub path: String,
    pub alias: String,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub struct Function {
    pub asynchronous: bool,
    pub name: String,
    pub parameters: Vec<String>,
    pub body: Vec<Statement>,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub struct Statement {
    pub kind: StatementKind,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub enum StatementKind {
    Title(String),
    Solve(Expr),
    Let(String, Expr),
    Set(String, Expr),
    SetItem(String, Expr, Expr),
    SetField(String, String, Expr),
    Print(Expr),
    Evaluate(Expr),
    If(Expr, Vec<Statement>, Vec<Statement>),
    While(Expr, Vec<Statement>),
    For(String, Expr, Vec<Statement>),
    Return(Option<Expr>),
    Break,
    Continue,
}
#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub enum ExprKind {
    Number(String),
    Text(String),
    Boolean(bool),
    Nothing,
    Name(String),
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    Await(Box<Expr>),
    Call(String, Vec<Expr>),
    New(String, Vec<Expr>),
    Field(Box<Expr>, String),
    List(Vec<Expr>),
    Item(Box<Expr>, Box<Expr>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Equal,
    NotEqual,
    Greater,
    GreaterEqual,
    Less,
    LessEqual,
    And,
    Or,
}
#[derive(Clone, Copy, Debug)]
#[repr(u32)]
pub enum UnaryOp {
    Negate,
    Positive,
    Not,
}
