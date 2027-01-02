use hydrogen::{
    codegen::{Backend, WindowsLlvm},
    source::SourceFile,
};
use std::{hint::black_box, time::Instant};
fn main() {
    let text = "Let sample be 0.\n".to_owned() + &"Set sample to sample + 1.\n".repeat(1000);
    let source = SourceFile::new(0, "benchmark.z", text);
    let iterations = 20;
    let mut totals = [0u128; 5];
    for _ in 0..iterations {
        let begin = Instant::now();
        let (tokens, errors) = hydrogen::lexer::lex(&source);
        assert!(errors.is_empty());
        totals[0] += begin.elapsed().as_micros();
        let begin = Instant::now();
        let (ast, errors) = hydrogen::parser::parse(&source, &tokens);
        assert!(errors.is_empty());
        totals[1] += begin.elapsed().as_micros();
        let begin = Instant::now();
        let hir = hydrogen::semantic::analyze(&ast).unwrap();
        totals[2] += begin.elapsed().as_micros();
        let begin = Instant::now();
        let ir = hydrogen::ir::lower(&hir, &source);
        totals[3] += begin.elapsed().as_micros();
        let begin = Instant::now();
        black_box(WindowsLlvm.emit(&ir));
        totals[4] += begin.elapsed().as_micros();
    }
    println!("1000 statements, {iterations} iterations; average microseconds per stage");
    for (name, total) in ["lex", "parse", "semantic", "solve/lower", "LLVM emission"]
        .iter()
        .zip(totals)
    {
        println!("{name}: {} us", total / iterations);
    }
}
