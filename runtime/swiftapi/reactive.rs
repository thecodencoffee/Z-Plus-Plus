//! Scoped signals and topologically ordered derived values.
//! SSR uses the same signed 64-bit checked operations as browser hydration.
use super::*;
use serde_json::json;
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Graph {
    values: HashMap<String, serde_json::Value>,
    integers: HashSet<String>,
    writable: HashSet<String>,
    shared: HashMap<String, serde_json::Value>,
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

fn same_shape(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    use serde_json::Value as Json;
    match (a, b) {
        (Json::Object(a), Json::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| same_shape(value, other)))
        }
        (Json::Array(a), Json::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_shape(a, b))
        }
        (Json::Number(a), Json::Number(b)) => a.is_f64() == b.is_f64(),
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

fn key(v: &Value) -> Option<&str> {
    let s = as_text(v).ok()?;
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).then_some(s)
}
fn endpoint(path: &str) -> bool {
    path.starts_with('/')
        && !path.contains("//")
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_-".contains(&b))
}

impl Graph {
    pub fn open(out: &mut String, definitions: &Value) -> Option<Self> {
        let Data::List(items) = &definitions.data else {
            return None;
        };
        if items.len() > 256 {
            return None;
        }
        let mut graph = Self::default();
        let mut metadata = vec![];
        let mut remaining = MAX_BYTES;
        for item in items {
            let Data::Record(n, f) = &item.data else {
                return None;
            };
            let (name, initial) = match n.as_str() {
                "!ui:Signal" | "!ui:Shared" => {
                    let name = key(&f[0].1)?;
                    let source = if n == "!ui:Shared" {
                        let Data::Record(entry, fields) = &f[1].1.data else {
                            return None;
                        };
                        let [(id_key, id), (value_key, value), (revision_key, revision)] =
                            fields.as_slice()
                        else {
                            return None;
                        };
                        if entry != "Entry"
                            || id_key != "id"
                            || value_key != "value"
                            || revision_key != "revision"
                        {
                            return None;
                        }
                        let id = ui::int(id)?;
                        let token = as_text(revision).ok()?;
                        let version = token
                            .strip_prefix('"')?
                            .strip_suffix('"')?
                            .parse::<i64>()
                            .ok()?;
                        let path = as_text(&f[2].1).ok()?;
                        if !(1..=9_007_199_254_740_991).contains(&id)
                            || version <= 0
                            || token != format!("\"{version}\"")
                            || !endpoint(path)
                        {
                            return None;
                        }
                        graph.shared.insert(
                            name.to_string(),
                            json!({"id":id,"revision":token,"path":path}),
                        );
                        value
                    } else {
                        graph.writable.insert(name.to_string());
                        &f[1].1
                    };
                    let initial = if let Some(n) = ui::int(source) {
                        graph.integers.insert(name.to_owned());
                        json!(n.to_string())
                    } else {
                        let value = model::encode(source)?;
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
                    if op == "choose" {
                        let condition = graph.values.get(left)?.as_bool()?;
                        let Data::List(options) = &f[3].1.data else {
                            return None;
                        };
                        let [yes, no] = options.as_slice() else {
                            return None;
                        };
                        let yes = key(yes)?;
                        let no = key(no)?;
                        let first = graph.values.get(yes)?;
                        let second = graph.values.get(no)?;
                        if graph.integers.contains(yes) != graph.integers.contains(no)
                            || !same_shape(first, second)
                        {
                            return None;
                        }
                        if graph.integers.contains(yes) {
                            graph.integers.insert(name.into());
                        }
                        metadata.push(json!([name, left, op, [yes, no]]));
                        let selected = if condition { first } else { second };
                        remaining = remaining.checked_sub(selected.to_string().len())?;
                        if graph
                            .values
                            .insert(name.to_owned(), selected.clone())
                            .is_some()
                        {
                            return None;
                        }
                        continue;
                    }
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
            remaining = remaining.checked_sub(initial.to_string().len())?;
            if graph.values.insert(name.to_string(), initial).is_some() {
                return None;
            }
        }
        let data = json!({"values":graph.values,"expressions":metadata,"integers":graph.integers,"shared":graph.shared});
        let data = data.to_string();
        if data.len() > MAX_BYTES {
            return None;
        }
        let live = if graph.shared.is_empty() {
            ""
        } else {
            " data-shared=true"
        };
        write!(
            out,
            "<section class=column{live} data-graph='{}'>",
            ui::escaped(&string(&data))?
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
        let name = as_text(&f[0].1).ok()?;
        let mut path = name.split('.');
        let root = path.next()?;
        let mut value = self.values.get(root)?;
        for field in path {
            if field.is_empty()
                || !field
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return None;
            }
            value = if value.is_array() {
                let index = field.parse::<usize>().ok()?;
                if index.to_string() != field {
                    return None;
                }
                value.get(index)?
            } else {
                value.get(field)?
            };
        }
        let nested = root != name;
        if nested && !matches!(kind, "!ui:Edit" | "!ui:Read") {
            return None;
        }
        let label = ui::escaped(&f[1].1)?;
        let rendered = value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| value.to_string());
        let rendered = ui::escaped(&string(&rendered))?;
        if kind == "!ui:Read" {
            return write!(out,"<label>{label} <output aria-live=polite data-read='{name}'>{rendered}</output></label>").ok();
        }
        if !self.writable.contains(root) {
            return None;
        }
        if kind == "!ui:Edit" {
            let attrs = if self.integers.contains(name) {
                format!("type=number required step=1 value='{rendered}'")
            } else if nested && value.is_number() {
                let step = if value.is_i64() || value.is_u64() {
                    "1"
                } else {
                    "any"
                };
                format!("type=number required step={step} value='{rendered}'")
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
        if kind == "!ui:Publish" {
            let target = key(&f[2].1)?;
            if !self.shared.contains_key(target)
                || self.integers.contains(name) != self.integers.contains(target)
                || self.values.get(target)? != value
            {
                return None;
            }
            return write!(out, "<button type=button data-publish='{target}' data-draft='{name}'>{label}</button><button type=button data-reset='{target}' hidden>Use current value</button>").ok();
        }
        let event = as_text(&f[2].1).ok()?;
        let path = as_text(&f[3].1).ok()?;
        if !endpoint(path) {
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
