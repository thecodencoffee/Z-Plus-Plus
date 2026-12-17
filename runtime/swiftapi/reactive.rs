//! Scoped integer signals and topologically ordered derived expressions.
//! SSR uses the same signed 64-bit checked operations as browser hydration.
use super::*;
use serde_json::json;
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Graph {
    values: HashMap<String, i64>,
    writable: HashSet<String>,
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
                    (name, ui::int(&f[1].1)?)
                }
                "!ui:Derived" => {
                    let name = key(&f[0].1)?;
                    let left = key(&f[1].1)?;
                    let op = as_text(&f[2].1).ok()?;
                    let right = key(&f[3].1)?;
                    let a = *graph.values.get(left)?;
                    let b = *graph.values.get(right)?;
                    let initial = match op {
                        "plus" => a.checked_add(b)?,
                        "minus" => a.checked_sub(b)?,
                        "times" => a.checked_mul(b)?,
                        _ => return None,
                    };
                    metadata.push(json!([name, left, op, right]));
                    (name, initial)
                }
                _ => return None,
            };
            if graph.values.insert(name.to_string(), initial).is_some() {
                return None;
            }
        }
        let values = graph
            .values
            .iter()
            .map(|(k, v)| (k, v.to_string()))
            .collect::<std::collections::BTreeMap<_, _>>();
        let data = json!({"values":values,"expressions":metadata});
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
        if kind == "!ui:Read" {
            return write!(out,"<label>{label} <output aria-live=polite data-read='{name}'>{value}</output></label>").ok();
        }
        if !self.writable.contains(name) {
            return None;
        }
        if kind == "!ui:Edit" {
            return write!(out,"<label>{label} <input type=number required step=1 data-edit='{name}' value='{value}'></label>").ok();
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
