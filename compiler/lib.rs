//! Shared Hydrogen compiler frontend. No process execution or editor dependencies.
#[path = "../runtime/abi.rs"]
pub mod abi;
pub mod ast;
pub mod codegen;
pub mod diagnostic;
pub mod ir;
pub mod lexer;
pub mod math;
pub mod parser;
pub mod project;
pub mod semantic;
pub mod source;
pub mod swift;

use diagnostic::Diagnostic;
use source::SourceFile;

#[derive(Debug)]
pub struct Compilation {
    pub tokens: Vec<lexer::Token>,
    pub ast: ast::Program,
    pub hir: semantic::Module,
    pub ir: ir::Module,
}

pub fn compile(source: &SourceFile) -> Result<Compilation, Vec<Diagnostic>> {
    if source.text.len() > source::MAX_SOURCE_BYTES {
        return Err(vec![Diagnostic::new(
            "H0003",
            "source exceeds 1 MiB limit",
            source.span(0, 0),
        )]);
    }
    let (tokens, mut errors) = lexer::lex(source);
    let (ast, parse_errors) = parser::parse(source, &tokens);
    errors.extend(parse_errors);
    if !errors.is_empty() {
        return Err(errors);
    }
    if let Some(import) = ast.imports.first() {
        return Err(vec![Diagnostic::new(
            "H2101",
            "imports require project::compile with a filesystem source path",
            import.span,
        )]);
    }
    let hir = semantic::analyze(&ast)?;
    let ir = ir::lower(&hir, source);
    Ok(Compilation {
        tokens,
        ast,
        hir,
        ir,
    })
}
