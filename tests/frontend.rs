use hydrogen::{
    ast::StatementKind,
    lexer::{self, Kind},
    source::SourceFile,
};
use num_bigint::BigInt;
use num_rational::BigRational as Rational;

fn source(text: &str) -> SourceFile {
    SourceFile::new(7, "test.z", text.into())
}
fn output(text: &str) -> String {
    let c = hydrogen::compile(&source(text)).unwrap();
    c.hir.functions[0]
        .body
        .statements
        .iter()
        .map(|s| {
            let hydrogen::semantic::StatementKind::Print(e) = &s.kind else {
                panic!("expected print")
            };
            let hydrogen::semantic::ExprKind::Text(s) = &e.kind else {
                panic!("expected compatibility constant")
            };
            format!("{s}\n")
        })
        .collect()
}
#[test]
fn acceptance() {
    assert_eq!(
        output("# Inequalities\nFind inequalities of 2x+1 > 0.\n"),
        "x > -1/2\n"
    );
}
#[test]
fn unseen_coefficients() {
    assert_eq!(
        output("Find inequalities of 983x+71 > -23."),
        "x > -94/983\n"
    );
}
#[test]
fn titles_are_ast_nodes() {
    for text in ["# Mathematics", "# Mathematics.", "# 数学 🚀."] {
        let c = hydrogen::compile(&source(text)).unwrap();
        assert!(matches!(&c.ast.statements[0].kind, StatementKind::Title(_)));
        assert!(c.hir.functions[0].body.statements.is_empty());
    }
}
#[test]
fn decimal_and_string_tokens() {
    for (text, expected) in [
        ("0.", vec![Kind::Number, Kind::Period]),
        ("0.5.", vec![Kind::Number, Kind::Period]),
        ("10.25.", vec![Kind::Number, Kind::Period]),
        ("100.0001.", vec![Kind::Number, Kind::Period]),
        ("\"Version 1.0.\".", vec![Kind::Text, Kind::Period]),
    ] {
        let (tokens, errors) = lexer::lex(&source(text));
        assert!(errors.is_empty());
        assert_eq!(
            tokens[..tokens.len() - 1]
                .iter()
                .map(|t| t.kind)
                .collect::<Vec<_>>(),
            expected
        );
    }
}
#[test]
fn exact_decimals() {
    assert_eq!(output("Find inequalities of 0.1x+0.2 <= 0.3."), "x <= 1\n");
}
#[test]
fn arithmetic_and_precedence() {
    assert_eq!(
        output("Find inequalities of -(2*x + 3)/4 >= +5 - 2*3."),
        "x <= 1/2\n"
    );
    assert_eq!(output("Find inequalities of x - 8/2/2 > 0."), "x > 2\n");
}
#[test]
fn negative_coefficient() {
    assert_eq!(output("Find inequalities of -3x+2 > 7."), "x < -5/3\n");
}
#[test]
fn both_sides() {
    assert_eq!(output("Find inequalities of 5x-2 < 3x+9."), "x < 11/2\n");
}
#[test]
fn degeneracy() {
    for (s, expected) in [
        ("x-x > 0", "no solution"),
        ("x-x >= 0", "all real numbers"),
        ("2 < 3", "all real numbers"),
        ("0x+3 <= 2", "no solution"),
    ] {
        assert_eq!(
            output(&format!("Find inequalities of {s}.")),
            format!("{expected}\n")
        );
    }
}
#[test]
fn newline_styles() {
    for nl in ["\n", "\r\n", "\r"] {
        assert_eq!(
            output(&format!("# T{nl}Find inequalities of x>0.{nl}")),
            "x > 0\n"
        );
    }
}
#[test]
fn malformed_programs() {
    for text in [
        "Find inequalitiesof 2x+1 > 0.",
        "Find inequalities of2x > 0.",
        "Find inequalities of 2(x+1)>0.",
        "Find inequalities of (x+1)(x-1)>0.",
        "Find inequalities of 2 x>0.",
        "Find inequalities of x>0,.",
        "Find inequalities of x>0..",
        "Find inequalities of x>0. Find inequalities of x<0.",
        "Find inequalities of \"Hello.\".",
        "#Title",
        "Find inequalities of (x>0.",
        "Find inequalities of x > .",
    ] {
        assert!(hydrogen::compile(&source(text)).is_err(), "accepted {text}");
    }
}
#[test]
fn semantic_failures() {
    for text in ["x+y>0", "x*x>0", "x/0>0", "x/(x+1)>0", "xy>0"] {
        let errors =
            hydrogen::compile(&source(&format!("Find inequalities of {text}."))).unwrap_err();
        assert!(errors[0].code.starts_with("Z2"));
    }
}
#[test]
fn lexical_failures() {
    for text in ["\"unterminated", "@", "\0"] {
        let (_, errors) = lexer::lex(&source(text));
        assert!(!errors.is_empty());
    }
}
#[test]
fn parser_recovery() {
    let errors = hydrogen::compile(&source(
        "Find inequalities of x>0\nFind inequalities of x<1\n",
    ))
    .unwrap_err();
    assert_eq!(errors.len(), 2);
    assert!(errors.iter().all(|e| e.code == "Z1001"));
}
#[test]
fn missing_period_golden() {
    let s = source("Find inequalities of 2x+1 > 0");
    let errors = hydrogen::compile(&s).unwrap_err();
    assert_eq!(errors[0].span.start, s.text.len());
    assert_eq!(
        errors[0].render(&s),
        "error[Z1001]: expected '.' at the end of the statement\n --> test.z:1:30\n1 | Find inequalities of 2x+1 > 0\n  |                              ^\nhelp: every executable Hydrogen line must end with a full stop\n"
    );
}
#[test]
fn unicode_offsets() {
    let s = source("# 🚀数学\nFind inequalities of x>0");
    let e = hydrogen::compile(&s).unwrap_err();
    assert_eq!(e[0].json(&s)["range"]["start"]["line"], 1);
    let s = source("🚀x");
    assert_eq!(s.position(4), (0, 1));
    assert_eq!(s.utf16_position(4), (0, 2));
}
#[test]
fn tokens_preserve_every_byte() {
    let s = source("# 标题.\r\nFind\tinequalities of 12.3x + 1 > 0.\n");
    let (tokens, errors) = lexer::lex(&s);
    assert!(errors.is_empty());
    assert_eq!(
        tokens
            .iter()
            .map(|t| &s.text[t.span.start..t.span.end])
            .collect::<String>(),
        s.text
    );
}
#[test]
fn rational_beyond_machine_integer() {
    assert_eq!(
        output(
            "Find inequalities of 999999999999999999999999999999999999999999999999999999999999x > 1."
        ),
        "x > 1/999999999999999999999999999999999999999999999999999999999999\n"
    );
}
#[test]
fn algebra_oracle() {
    for a in -20..=20 {
        for b in -9..=9 {
            for c in -7..=7 {
                if a == 0 {
                    continue;
                }
                let actual = output(&format!("Find inequalities of {a}x+({b}) > {c}."));
                let parts: Vec<_> = actual.split_whitespace().collect();
                let value = parts[2].parse::<Rational>().unwrap();
                let rat = |v: i64| Rational::from_integer(BigInt::from(v));
                assert_eq!(rat(a) * &value + rat(b), rat(c));
                assert_eq!(parts[1], if a > 0 { ">" } else { "<" });
                assert_eq!(rat(a) * (value + rat(1)) + rat(b) > rat(c), a > 0);
            }
        }
    }
}
#[test]
fn bounded_fuzz_smoke() {
    let alphabet = [
        'F', 'i', 'n', 'd', 'x', '0', '1', '.', ',', ' ', '\n', '\r', '"', '#', '+', '-', '*', '/',
        '(', ')', '>', '<', '🚀', '\0',
    ];
    let mut state = 123456789u64;
    for _ in 0..5000 {
        let mut text = String::new();
        for _ in 0..(state % 150) {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            text.push(alphabet[(state as usize >> 16) % alphabet.len()]);
        }
        let _ = hydrogen::compile(&source(&text));
    }
}
#[test]
fn excessive_nesting_is_diagnostic() {
    let text = format!(
        "Find inequalities of {}x{}>0.",
        "(".repeat(200),
        ")".repeat(200)
    );
    assert_eq!(
        hydrogen::compile(&source(&text)).unwrap_err()[0].code,
        "Z1005"
    );
}

#[test]
fn token_growth_and_sparse_titles_preserve_unicode_and_physical_lines() {
    let title = "🚀".repeat(10_000);
    let input = source(&format!("# {title}\r\n{}\rPrint 2.\n", "+".repeat(40_000)));
    let (tokens, errors) = lexer::lex(&input);
    assert!(errors.is_empty());
    assert_eq!(tokens[1].kind, Kind::TitleText);
    assert_eq!(input.utf16_position(tokens[1].span.end), (0, 20_002));
    assert_eq!(
        tokens.iter().filter(|t| t.kind == Kind::Plus).count(),
        40_000
    );
    assert_eq!(input.utf16_position(usize::MAX), (3, 0));
    assert_eq!(tokens.last().unwrap().span.start, input.text.len());
}
