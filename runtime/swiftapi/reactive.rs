//! Scoped signals and topologically ordered integer expressions.
//! SSR uses the same signed 64-bit checked operations as browser hydration.
use super::*;
use serde_json::json;
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Graph {
    values: HashMap<String, serde_json::Value>,
    integers: HashSet<String>,
    writable: HashSet<String>,
}
fn safe_numbers(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Number(n) => n
            .as_f64()
            .is_some_and(|n| n.abs() <= 9_007_199_254_740_991.0),
        serde_json::Value::Array(a) => a.iter().all(safe_numbers),
        serde_json::Value::Object(o) => o.values().all(safe_numbers),
        _ => true,
    }
}

fn key(v: &Value) -> Option<&str> {
    let s = as_text(v).ok()?;
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).then_some(s)
}
impl Graph {
    pub fn open(out: &mut String, definitions: &Value) -> Option<Self> {
        let Data::List(items) = &definitions.data else {
            return None;
        };
        let mut graph = Self::default();
        let mut metadata = vec![];
        for item in items {
            let Data::Record(n, f) = &item.data else {
                return None;
            };
            let (name, initial) = match n.as_str() {
                "!ui:Signal" => {
                    let name = key(&f[0].1)?;
                    graph.writable.insert(name.to_string());
                    let initial = if let Some(n) = ui::int(&f[1].1) {
                        graph.integers.insert(name.to_owned());
                        json!(n.to_string())
                    } else {
                        let value = model::encode(&f[1].1)?;
                        if !safe_numbers(&value) {
                            return None;
                        }
                        value
                    };
                    (name, initial)
                }
                "!ui:Derived" => {
                    let name = key(&f[0].1)?;
                    let left = key(&f[1].1)?;
                    let op = as_text(&f[2].1).ok()?;
                    let right = key(&f[3].1)?;
                    if !graph.integers.contains(left) || !graph.integers.contains(right) {
                        return None;
                    }
                    let a: i64 = graph.values.get(left)?.as_str()?.parse().ok()?;
                    let b: i64 = graph.values.get(right)?.as_str()?.parse().ok()?;
                    let initial = match op {
                        "plus" => a.checked_add(b)?,
                        "minus" => a.checked_sub(b)?,
                        "times" => a.checked_mul(b)?,
                        _ => return None,
                    };
                    metadata.push(json!([name, left, op, right]));
                    graph.integers.insert(name.to_owned());
                    (name, json!(initial.to_string()))
                }
                _ => return None,
            };
            if graph.values.insert(name.to_string(), initial).is_some() {
                return None;
            }
        }
        let data = json!({"values":graph.values,"expressions":metadata,"integers":graph.integers});
        write!(
            out,
            "<section class=column data-graph='{}'>",
            ui::escaped(&string(&data.to_string()))?
        )
        .ok()?;
        Some(graph)
    }
    pub fn component(
        &self,
        out: &mut String,
        kind: &str,
        f: &[(String, Arc<Value>)],
    ) -> Option<()> {
        let name = key(&f[0].1)?;
        let value = self.values.get(name)?;
        let label = ui::escaped(&f[1].1)?;
        let rendered = value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| value.to_string());
        let rendered = ui::escaped(&string(&rendered))?;
        if kind == "!ui:Read" {
            return write!(out,"<label>{label} <output aria-live=polite data-read='{name}'>{rendered}</output></label>").ok();
        }
        if !self.writable.contains(name) {
            return None;
        }
        if kind == "!ui:Edit" {
            let attrs = if self.integers.contains(name) {
                format!("type=number required step=1 value='{rendered}'")
            } else if value.is_boolean() {
                format!(
                    "type=checkbox {}",
                    if value == true { "checked" } else { "" }
                )
            } else if value.is_string() {
                format!("type=text value='{rendered}'")
            } else {
                return None;
            };
            return write!(
                out,
                "<label>{label} <input {attrs} data-edit='{name}'></label>"
            )
            .ok();
        }
        let event = as_text(&f[2].1).ok()?;
        let path = as_text(&f[3].1).ok()?;
        if !path.starts_with('/')
            || path.contains("//")
            || !path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/_-".contains(&b))
        {
            return None;
        }
        let target = key(&f[4].1)?;
        if !self.writable.contains(target) {
            return None;
        }
        let attrs = format!(
            "data-event='{event}' data-source='{name}' data-target='{target}' data-path='{path}'"
        );
        match event {
            "click" => write!(out, "<button type=button {attrs}>{label}</button>").ok(),
            "load" | "input" | "change" | "focus" | "blur" | "enter" => {
                write!(out, "<span hidden {attrs}></span>").ok()
            }
            _ => None,
        }
    }
}
