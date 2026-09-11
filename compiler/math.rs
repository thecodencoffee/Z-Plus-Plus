//! Compatibility-only symbolic algebra over the shared expression AST.
//! This is a pure specialized library; ordinary program arithmetic uses runtime values.
use crate::{
    ast::{BinaryOp, Expr, ExprKind, UnaryOp},
    diagnostic::Diagnostic,
};
use num_bigint::BigInt;
use num_rational::BigRational as Rational;
use num_traits::{One, Signed, Zero};
use std::collections::BTreeSet;
#[derive(Clone)]
struct Affine {
    a: Rational,
    b: Rational,
}
fn normalize(e: &Expr, symbols: &mut BTreeSet<String>) -> Result<Affine, Diagnostic> {
    let error = |message: &str| Diagnostic::new("Z2008", message, e.span);
    match &e.kind {
        ExprKind::Number(s) => {
            let (a, b) = s.split_once('.').unwrap_or((s, ""));
            let n = BigInt::parse_bytes(format!("{a}{b}").as_bytes(), 10)
                .ok_or_else(|| error("invalid exact literal"))?;
            Ok(Affine {
                a: Rational::zero(),
                b: Rational::new(n, BigInt::from(10u8).pow(b.len() as u32)),
            })
        }
        ExprKind::Name(s) => {
            if s.len() != 1 || !s.as_bytes()[0].is_ascii_alphabetic() {
                return Err(error("symbolic unknowns must be single ASCII letters"));
            }
            symbols.insert(s.clone());
            Ok(Affine {
                a: Rational::one(),
                b: Rational::zero(),
            })
        }
        ExprKind::Unary(op, e) => {
            let mut v = normalize(e, symbols)?;
            match op {
                UnaryOp::Negate => {
                    v.a = -v.a;
                    v.b = -v.b;
                }
                UnaryOp::Positive => {}
                _ => return Err(error("Boolean operators are not symbolic arithmetic")),
            }
            Ok(v)
        }
        ExprKind::Binary(op, l, r) => {
            let l = normalize(l, symbols)?;
            let r = normalize(r, symbols)?;
            Ok(match op {
                BinaryOp::Add => Affine {
                    a: l.a + r.a,
                    b: l.b + r.b,
                },
                BinaryOp::Subtract => Affine {
                    a: l.a - r.a,
                    b: l.b - r.b,
                },
                BinaryOp::Multiply => {
                    if !l.a.is_zero() && !r.a.is_zero() {
                        return Err(error("nonlinear symbolic multiplication is unsupported"));
                    }
                    Affine {
                        a: l.a * &r.b + &l.b * r.a,
                        b: l.b * r.b,
                    }
                }
                BinaryOp::Divide => {
                    if !r.a.is_zero() {
                        return Err(error("variable denominator is unsupported"));
                    }
                    if r.b.is_zero() {
                        return Err(error("division by zero"));
                    }
                    Affine {
                        a: l.a / &r.b,
                        b: l.b / r.b,
                    }
                }
                _ => return Err(error("unsupported symbolic operator")),
            })
        }
        _ => Err(error(
            "symbolic expressions accept only numbers, unknowns, and arithmetic",
        )),
    }
}
pub fn solve(e: &Expr) -> Result<String, Diagnostic> {
    let ExprKind::Binary(op, l, r) = &e.kind else {
        return Err(Diagnostic::new(
            "Z2008",
            "expected a symbolic comparison",
            e.span,
        ));
    };
    if !matches!(
        op,
        BinaryOp::Greater | BinaryOp::GreaterEqual | BinaryOp::Less | BinaryOp::LessEqual
    ) {
        return Err(Diagnostic::new("Z2008", "expected >, >=, <, or <=", e.span));
    }
    let mut symbols = BTreeSet::new();
    let l = normalize(l, &mut symbols)?;
    let r = normalize(r, &mut symbols)?;
    if symbols.len() > 1 {
        return Err(Diagnostic::new(
            "Z2008",
            "only one symbolic unknown is supported",
            e.span,
        ));
    }
    let a = l.a - r.a;
    let b = l.b - r.b;
    if a.is_zero() {
        let truth = match op {
            BinaryOp::Greater => b.is_positive(),
            BinaryOp::GreaterEqual => !b.is_negative(),
            BinaryOp::Less => b.is_negative(),
            _ => !b.is_positive(),
        };
        return Ok(if truth {
            "all real numbers"
        } else {
            "no solution"
        }
        .into());
    }
    let sign = match (op, a.is_negative()) {
        (BinaryOp::Greater, false) | (BinaryOp::Less, true) => ">",
        (BinaryOp::GreaterEqual, false) | (BinaryOp::LessEqual, true) => ">=",
        (BinaryOp::Less, false) | (BinaryOp::Greater, true) => "<",
        _ => "<=",
    };
    Ok(format!(
        "{} {sign} {}",
        symbols.into_iter().next().unwrap(),
        -b / a
    ))
}
