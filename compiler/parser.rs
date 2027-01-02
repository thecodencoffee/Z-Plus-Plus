use crate::{
    ast::*,
    diagnostic::Diagnostic,
    lexer::{Kind, Token},
    source::{SourceFile, Span},
};
pub fn parse(source: &SourceFile, tokens: &[Token]) -> (Program, Vec<Diagnostic>) {
    let mut p = Parser {
        source,
        tokens: tokens.iter().filter(|t| t.kind != Kind::Space).collect(),
        pos: 0,
        terms: 0,
        symbolic: false,
    };
    let mut program = Program {
        structures: Vec::new(),
        statements: Vec::new(),
        functions: Vec::new(),
        imports: Vec::new(),
        exports: Vec::new(),
    };
    let mut errors = Vec::new();
    while p.peek().kind != Kind::Eof {
        if p.peek().kind == Kind::Newline {
            p.pos += 1;
            continue;
        }
        let result = if p.word("Structure") {
            p.structure().map(|s| program.structures.push(s))
        } else if p.word("Use") {
            p.import().map(|i| program.imports.push(i))
        } else if p.word("Export") {
            p.export().map(|e| program.exports.push(e))
        } else if p.word("Function") || p.word("Async") {
            p.function().map(|f| program.functions.push(f))
        } else {
            p.statement(0).map(|s| program.statements.push(s))
        };
        if let Err(error) = result {
            errors.push(error);
            while !matches!(p.peek().kind, Kind::Newline | Kind::Eof) {
                p.pos += 1;
            }
        }
    }
    (program, errors)
}
struct Parser<'a> {
    source: &'a SourceFile,
    tokens: Vec<&'a Token>,
    pos: usize,
    terms: usize,
    symbolic: bool,
}
impl Parser<'_> {
    fn structure(&mut self) -> Result<Structure, Diagnostic> {
        let start = self.keyword("Structure")?.span;
        let name = self.name()?;
        let mut fields = Vec::new();
        if self.word("with") {
            self.take();
            fields.push(self.name()?);
            while self.peek().kind == Kind::Comma {
                self.take();
                fields.push(self.name()?);
            }
        }
        let end = self.period()?;
        Ok(Structure {
            name,
            fields,
            span: start.join(end),
        })
    }
    fn import(&mut self) -> Result<Import, Diagnostic> {
        let start = self.keyword("Use")?.span;
        let token = self.expect(Kind::Text, "expected quoted relative module path")?;
        let path = serde_json::from_str(self.text(&token))
            .map_err(|_| self.error("Z1002", "invalid module path"))?;
        self.keyword("as")?;
        let alias = self.name()?;
        let end = self.period()?;
        Ok(Import {
            path,
            alias,
            span: start.join(end),
        })
    }
    fn export(&mut self) -> Result<(String, Span), Diagnostic> {
        let start = self.keyword("Export")?.span;
        let name = self.name()?;
        let end = self.period()?;
        Ok((name, start.join(end)))
    }
    fn peek(&self) -> &Token {
        self.tokens[self.pos]
    }
    fn text(&self, t: &Token) -> &str {
        &self.source.text[t.span.start..t.span.end]
    }
    fn word(&self, w: &str) -> bool {
        self.peek().kind == Kind::Word && self.text(self.peek()) == w
    }
    fn take(&mut self) -> Token {
        let t = self.peek().clone();
        if t.kind != Kind::Eof {
            self.pos += 1;
        }
        t
    }
    fn error(&self, code: &'static str, message: &str) -> Diagnostic {
        Diagnostic::new(code, message, self.peek().span)
    }
    fn expect(&mut self, kind: Kind, message: &str) -> Result<Token, Diagnostic> {
        if self.peek().kind == kind {
            Ok(self.take())
        } else {
            Err(self.error("Z1002", message))
        }
    }
    fn keyword(&mut self, w: &str) -> Result<Token, Diagnostic> {
        if self.word(w) {
            Ok(self.take())
        } else {
            Err(self.error("Z1002", &format!("expected '{w}'")))
        }
    }
    fn name(&mut self) -> Result<String, Diagnostic> {
        let t = self.expect(Kind::Word, "expected an English identifier")?;
        let s = self.text(&t);
        if [
            "Let",
            "Set",
            "Print",
            "If",
            "Else",
            "While",
            "Function",
            "Return",
            "Break",
            "Continue",
            "Call",
            "End",
            "be",
            "to",
            "using",
            "with",
            "call",
            "list",
            "empty",
            "item",
            "of",
            "is",
            "not",
            "and",
            "or",
            "true",
            "false",
            "nothing",
            "For",
            "each",
            "in",
            "Use",
            "as",
            "Export",
            "from",
            "Structure",
            "new",
            "field",
        ]
        .contains(&s)
        {
            return Err(Diagnostic::new(
                "Z1002",
                "reserved grammar word cannot be used as a name",
                t.span,
            ));
        }
        Ok(s.into())
    }
    fn period(&mut self) -> Result<Span, Diagnostic> {
        if self.peek().kind != Kind::Period {
            let mut e = self.error("Z1001", "expected '.' at the end of the statement");
            e.help = Some("every executable Hydrogen line must end with a full stop".into());
            return Err(e);
        }
        let t = self.take();
        if !matches!(self.peek().kind, Kind::Newline | Kind::Eof) {
            return Err(self.error("Z1002", "expected a physical line boundary after '.'"));
        }
        if self.peek().kind == Kind::Newline {
            self.take();
        }
        Ok(t.span)
    }
    fn function(&mut self) -> Result<Function, Diagnostic> {
        let asynchronous = self.word("Async");
        let start = if asynchronous {
            let start = self.take().span;
            self.keyword("function")?;
            start
        } else {
            self.keyword("Function")?.span
        };
        let name = self.name()?;
        let mut parameters = Vec::new();
        if self.word("using") {
            self.take();
            parameters.push(self.name()?);
            while self.peek().kind == Kind::Comma {
                self.take();
                parameters.push(self.name()?);
            }
        }
        if parameters.len() > 64 {
            return Err(self.error("Z1005", "functions support at most 64 parameters"));
        }
        self.period()?;
        let body = self.body(1)?;
        self.keyword("End")?;
        self.keyword("function")?;
        let end = self.period()?;
        Ok(Function {
            asynchronous,
            name,
            parameters,
            body,
            span: start.join(end),
        })
    }
    fn body(&mut self, depth: usize) -> Result<Vec<Statement>, Diagnostic> {
        if depth > 64 {
            return Err(self.error("Z1005", "block nesting exceeds 64"));
        }
        let mut body = Vec::new();
        while self.peek().kind != Kind::Eof && !self.word("End") && !self.word("Else") {
            if self.peek().kind == Kind::Newline {
                self.take();
                continue;
            }
            body.push(self.statement(depth)?);
        }
        Ok(body)
    }
    fn statement(&mut self, depth: usize) -> Result<Statement, Diagnostic> {
        self.terms = 0;
        self.symbolic = false;
        let start = self.peek().span;
        if self.peek().kind == Kind::Hash {
            self.take();
            let title = self.expect(Kind::TitleText, "expected title text")?;
            let text = self.text(&title);
            if !text.starts_with([' ', '\t']) || text.trim().is_empty() {
                return Err(Diagnostic::new(
                    "Z1004",
                    "expected a space and title after '#'",
                    title.span,
                ));
            }
            return Ok(Statement {
                kind: StatementKind::Title(text.trim().into()),
                span: start.join(title.span),
            });
        }
        let kind = if self.word("Find") {
            self.take();
            self.keyword("inequalities")?;
            self.keyword("of")?;
            self.symbolic = true;
            let e = self.expression(0, 0)?;
            self.symbolic = false;
            StatementKind::Solve(e)
        } else if self.word("Let") {
            self.take();
            let name = self.name()?;
            self.keyword("be")?;
            StatementKind::Let(name, self.expression(0, 0)?)
        } else if self.word("Set") {
            self.take();
            if self.word("field") {
                self.take();
                let field = self.name()?;
                self.keyword("of")?;
                let name = self.name()?;
                self.keyword("to")?;
                StatementKind::SetField(name, field, self.expression(0, 0)?)
            } else if self.word("item") {
                self.take();
                let index = self.expression(0, 0)?;
                self.keyword("of")?;
                let name = self.name()?;
                self.keyword("to")?;
                StatementKind::SetItem(name, index, self.expression(0, 0)?)
            } else {
                let name = self.name()?;
                self.keyword("to")?;
                StatementKind::Set(name, self.expression(0, 0)?)
            }
        } else if self.word("Print") {
            self.take();
            StatementKind::Print(self.expression(0, 0)?)
        } else if self.word("Call") {
            self.take();
            StatementKind::Evaluate(self.call(start, 0)?)
        } else if self.word("Return") {
            self.take();
            StatementKind::Return(if self.peek().kind == Kind::Period {
                None
            } else {
                Some(self.expression(0, 0)?)
            })
        } else if self.word("Break") {
            self.take();
            StatementKind::Break
        } else if self.word("Continue") {
            self.take();
            StatementKind::Continue
        } else if self.word("If") {
            self.take();
            let condition = self.expression(0, 0)?;
            self.period()?;
            let yes = self.body(depth + 1)?;
            let no = if self.word("Else") {
                self.take();
                self.period()?;
                self.body(depth + 1)?
            } else {
                Vec::new()
            };
            self.keyword("End")?;
            self.keyword("if")?;
            StatementKind::If(condition, yes, no)
        } else if self.word("For") {
            self.take();
            self.keyword("each")?;
            let name = self.name()?;
            self.keyword("in")?;
            let collection = self.expression(0, 0)?;
            self.period()?;
            let body = self.body(depth + 1)?;
            self.keyword("End")?;
            self.keyword("for")?;
            StatementKind::For(name, collection, body)
        } else if self.word("While") {
            self.take();
            let condition = self.expression(0, 0)?;
            self.period()?;
            let body = self.body(depth + 1)?;
            self.keyword("End")?;
            self.keyword("while")?;
            StatementKind::While(condition, body)
        } else {
            return Err(self.error("Z1002","expected an English statement: Let, Set, Print, If, While, Function, Call, or Return"));
        };
        let end = self.period()?;
        Ok(Statement {
            kind,
            span: start.join(end),
        })
    }
    fn arguments(&mut self, depth: usize) -> Result<Vec<Expr>, Diagnostic> {
        let mut args = vec![self.expression(0, depth + 1)?];
        while self.peek().kind == Kind::Comma {
            self.take();
            args.push(self.expression(0, depth + 1)?);
            if args.len() > 256 {
                return Err(self.error("Z1005", "argument list exceeds 256 entries"));
            }
        }
        Ok(args)
    }
    fn call(&mut self, start: Span, depth: usize) -> Result<Expr, Diagnostic> {
        let mut name = self.name()?;
        if self.word("from") {
            self.take();
            let module = self.name()?;
            name = format!("{module}::{name}");
        }
        let args = if self.word("with") {
            self.take();
            self.arguments(depth)?
        } else {
            Vec::new()
        };
        let end = self.tokens[self.pos - 1].span;
        Ok(Expr {
            kind: ExprKind::Call(name, args),
            span: start.join(end),
        })
    }
    fn expression(&mut self, min: u8, depth: usize) -> Result<Expr, Diagnostic> {
        self.terms += 1;
        if depth > 64 || self.terms > 256 {
            return Err(self.error("Z1005", "expression complexity limit exceeded"));
        }
        if matches!(self.peek().kind, Kind::Newline | Kind::Eof) {
            return Err(self.error("Z1003", "expected expression before line boundary"));
        }
        let token = self.take();
        let raw = self.text(&token).to_owned();
        let mut left = match token.kind {
            Kind::Number => Expr {
                kind: ExprKind::Number(raw),
                span: token.span,
            },
            Kind::Text => Expr {
                kind: ExprKind::Text(
                    serde_json::from_str(&raw)
                        .map_err(|_| Diagnostic::new("Z0002", "invalid quoted text", token.span))?,
                ),
                span: token.span,
            },
            Kind::Plus | Kind::Minus => {
                let value = self.expression(70, depth + 1)?;
                let span = token.span.join(value.span);
                Expr {
                    kind: ExprKind::Unary(
                        if token.kind == Kind::Plus {
                            UnaryOp::Positive
                        } else {
                            UnaryOp::Negate
                        },
                        Box::new(value),
                    ),
                    span,
                }
            }
            Kind::LeftParen => {
                let mut value = self.expression(0, depth + 1)?;
                let end = self.expect(Kind::RightParen, "expected ')' to close expression")?;
                value.span = token.span.join(end.span);
                value
            }
            Kind::Word => match raw.as_str() {
                "true" | "false" => Expr {
                    kind: ExprKind::Boolean(raw == "true"),
                    span: token.span,
                },
                "nothing" => Expr {
                    kind: ExprKind::Nothing,
                    span: token.span,
                },
                "not" => {
                    let value = self.expression(30, depth + 1)?;
                    let span = token.span.join(value.span);
                    Expr {
                        kind: ExprKind::Unary(UnaryOp::Not, Box::new(value)),
                        span,
                    }
                }
                "await"
                    if matches!(
                        self.peek().kind,
                        Kind::LeftParen | Kind::Number | Kind::Text
                    ) || (self.peek().kind == Kind::Word
                        && !matches!(
                            self.text(self.peek()),
                            "is" | "and" | "or" | "of" | "to"
                        )) =>
                {
                    let value = self.expression(70, depth + 1)?;
                    Expr {
                        span: token.span.join(value.span),
                        kind: ExprKind::Await(Box::new(value)),
                    }
                }
                "call" => self.call(token.span, depth + 1)?,
                "new" => {
                    let mut expression = self.call(token.span, depth + 1)?;
                    if let ExprKind::Call(name, args) = expression.kind {
                        expression.kind = ExprKind::New(name, args);
                    }
                    expression
                }
                "field" => {
                    let name = self.name()?;
                    self.keyword("of")?;
                    let record = self.expression(70, depth + 1)?;
                    let span = token.span.join(record.span);
                    Expr {
                        kind: ExprKind::Field(Box::new(record), name),
                        span,
                    }
                }
                "empty" => {
                    let end = self.keyword("list")?;
                    Expr {
                        kind: ExprKind::List(Vec::new()),
                        span: token.span.join(end.span),
                    }
                }
                "list" => {
                    self.keyword("of")?;
                    let args = self.arguments(depth + 1)?;
                    let end = args.last().unwrap().span;
                    Expr {
                        kind: ExprKind::List(args),
                        span: token.span.join(end),
                    }
                }
                "item" => {
                    let index = self.expression(0, depth + 1)?;
                    self.keyword("of")?;
                    let collection = self.expression(70, depth + 1)?;
                    let span = token.span.join(collection.span);
                    Expr {
                        kind: ExprKind::Item(Box::new(collection), Box::new(index)),
                        span,
                    }
                }
                _ => Expr {
                    kind: ExprKind::Name(raw),
                    span: token.span,
                },
            },
            _ => {
                return Err(Diagnostic::new(
                    "Z1003",
                    "expected a value, name, mathematical expression, or English call",
                    token.span,
                ));
            }
        };
        if self.symbolic
            && token.kind == Kind::Number
            && self.peek().kind == Kind::Word
            && left.span.end == self.peek().span.start
        {
            let symbol = self.take();
            let right = Expr {
                kind: ExprKind::Name(self.text(&symbol).into()),
                span: symbol.span,
            };
            let span = left.span.join(right.span);
            left = Expr {
                kind: ExprKind::Binary(BinaryOp::Multiply, Box::new(left), Box::new(right)),
                span,
            };
        }
        let mut compared = false;
        loop {
            let candidate = match self.peek().kind {
                Kind::Plus => Some((BinaryOp::Add, 50)),
                Kind::Minus => Some((BinaryOp::Subtract, 50)),
                Kind::Star => Some((BinaryOp::Multiply, 60)),
                Kind::Slash => Some((BinaryOp::Divide, 60)),
                Kind::Percent => Some((BinaryOp::Remainder, 60)),
                Kind::Equal => Some((BinaryOp::Equal, 40)),
                Kind::NotEqual => Some((BinaryOp::NotEqual, 40)),
                Kind::Greater => Some((BinaryOp::Greater, 40)),
                Kind::GreaterEqual => Some((BinaryOp::GreaterEqual, 40)),
                Kind::Less => Some((BinaryOp::Less, 40)),
                Kind::LessEqual => Some((BinaryOp::LessEqual, 40)),
                Kind::Word if self.word("and") => Some((BinaryOp::And, 20)),
                Kind::Word if self.word("or") => Some((BinaryOp::Or, 10)),
                Kind::Word if self.word("is") => Some((BinaryOp::Equal, 40)),
                _ => None,
            };
            let Some((mut op, binding)) = candidate else {
                break;
            };
            if binding < min {
                break;
            }
            if binding == 40 && compared {
                return Err(self.error("Z1003", "comparisons cannot be chained; use 'and'"));
            }
            if self.word("is") {
                self.take();
                op = if self.word("not") {
                    self.take();
                    self.keyword("equal")?;
                    self.keyword("to")?;
                    BinaryOp::NotEqual
                } else if self.word("equal") {
                    self.take();
                    self.keyword("to")?;
                    BinaryOp::Equal
                } else if self.word("greater") {
                    self.take();
                    self.keyword("than")?;
                    BinaryOp::Greater
                } else if self.word("less") {
                    self.take();
                    self.keyword("than")?;
                    BinaryOp::Less
                } else {
                    self.keyword("at")?;
                    if self.word("least") {
                        self.take();
                        BinaryOp::GreaterEqual
                    } else {
                        self.keyword("most")?;
                        BinaryOp::LessEqual
                    }
                };
            } else {
                self.take();
            }
            let right = self.expression(binding + 1, depth + 1)?;
            let span = left.span.join(right.span);
            left = Expr {
                kind: ExprKind::Binary(op, Box::new(left), Box::new(right)),
                span,
            };
            if binding == 40 {
                compared = true;
            }
        }
        Ok(left)
    }
}
