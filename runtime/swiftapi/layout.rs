//! Compile repeated responsive layouts to one rule per distinct declaration list.
use super::*;
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Styles {
    classes: HashMap<[String; 3], usize>,
    pub css: String,
}
impl Styles {
    pub fn class(&mut self, props: &Value) -> Option<usize> {
        let Data::List(items) = &props.data else {
            return None;
        };
        let mut declarations = [String::new(), String::new(), String::new()];
        for item in items {
            let Data::Record(kind, f) = &item.data else {
                return None;
            };
            if kind != "!ui:Style" {
                return None;
            }
            let name = as_text(&f[0].1).ok()?;
            let value = as_text(&f[1].1).ok()?;
            style::validate(name, value).ok()?;
            let screen = match as_text(&f[2].1).ok()? {
                "all" => 0,
                "tablet" => 1,
                "mobile" => 2,
                _ => return None,
            };
            write!(declarations[screen], "{name}:{value};").ok()?;
            if declarations[screen].len() > 65536 {
                return None;
            }
        }
        if let Some(id) = self.classes.get(&declarations) {
            return Some(*id);
        }
        let id = self.classes.len();
        for (i, rule) in declarations.iter().enumerate() {
            if rule.is_empty() {
                continue;
            }
            if i > 0 {
                write!(
                    self.css,
                    "@media(max-width:{}rem){{",
                    if i == 1 { 60 } else { 40 }
                )
                .ok()?
            }
            write!(self.css, ".hydro{id}{{{rule}}}").ok()?;
            if i > 0 {
                self.css.push('}')
            }
        }
        if self.css.len() > MAX_BYTES {
            return None;
        }
        self.classes.insert(declarations, id);
        Some(id)
    }
}
