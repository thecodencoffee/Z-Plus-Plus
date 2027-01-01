//! A record model supplies the wire types, defaults, constraints and choices.
//! Explicit field specifications control presentation and order only.
use super::*;
use std::fmt::Write;

fn escape(s: &str) -> Option<String> {
    ui::escaped(&string(s))
}
// Keep the existing Field contract. Dotted keys address nested record
// leaves. A scalar list uses the same leaf controls in a repeatable template.
type Properties<'a> = std::collections::BTreeMap<String, (&'a serde_json::Value, bool)>;
type Groups<'a> = std::collections::BTreeMap<String, &'a serde_json::Value>;

fn leaves<'a>(
    schema: &'a serde_json::Value,
    prefix: &str,
    out: &mut Properties<'a>,
    groups: &mut Groups<'a>,
    inside_group: bool,
) -> Option<()> {
    for (name, prop) in schema["properties"].as_object()? {
        if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return None;
        }
        let key = format!("{prefix}{name}");
        let required = schema["required"]
            .as_array()
            .is_some_and(|a| a.iter().any(|x| x == name));
        if prop["type"] == "object" {
            leaves(prop, &format!("{key}."), out, groups, inside_group)?;
        } else if prop["type"] == "array" && prop["items"]["type"] == "object" {
            if inside_group {
                return None;
            }
            groups.insert(key.clone(), prop);
            leaves(&prop["items"], &format!("{key}."), out, groups, true)?;
        } else {
            if inside_group && prop["type"] == "array" {
                return None;
            }
            out.insert(key, (prop, required));
        }
    }
    Some(())
}

pub(super) fn render(out: &mut String, f: &[(String, Arc<Value>)]) -> Option<()> {
    let path = as_text(&f[0].1).ok()?;
    if !path.starts_with('/')
        || path.contains("//")
        || !path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_-".contains(&b))
    {
        return None;
    }
    let schema = model::schema(&f[1].1).ok()?;
    let mut props = std::collections::BTreeMap::new();
    let mut groups = Groups::new();
    leaves(&schema, "", &mut props, &mut groups, false)?;
    let Data::List(fields) = &f[2].1.data else {
        return None;
    };
    let mut order = Vec::new();
    let mut conditions = HashMap::new();
    for field in fields {
        let (field, condition) = match &field.data {
            Data::Record(name, fields) if name == "!ui:When" => {
                (&fields[1].1, Some(as_text(&fields[0].1).ok()?))
            }
            _ => (field, None),
        };
        let Data::Record(n, s) = &field.data else {
            return None;
        };
        if n != "!ui:Field" {
            return None;
        }
        let key = as_text(&s[0].1).ok()?;
        if !props.contains_key(key) || order.iter().any(|&(k, _, _, _, _)| k == key) {
            return None;
        }
        if let Some(source) = condition {
            let (control, _) = props.get(source)?;
            let (target, required) = props[key];
            if control["type"] != "boolean"
                || required
                || !target["anyOf"].is_array()
                || target["anyOf"][0]["type"] == "array"
                || groups.keys().any(|g| {
                    key.starts_with(&format!("{g}.")) || source.starts_with(&format!("{g}."))
                })
            {
                return None;
            }
            conditions.insert(key, source);
        }
        order.push((
            key,
            ui::escaped(&s[1].1)?,
            ui::escaped(&s[2].1)?,
            ui::escaped(&s[3].1)?,
            as_text(&s[4].1).ok()?,
        ));
    }
    for key in props.keys() {
        if !order.iter().any(|x| x.0 == key) {
            order.push((key, escape(key)?, String::new(), String::new(), "auto"))
        }
    }
    write!(
        out,
        "<form data-submit='{path}' data-success='{}'>",
        ui::escaped(&f[4].1)?
    )
    .ok()?;
    // A repeated record has one template, even when its explicit fields
    // are interspersed with other controls in the supplied order.
    let group_for = |key: &str| {
        groups.keys().find(|path| {
            key.strip_prefix(path.as_str())
                .is_some_and(|rest| rest.starts_with('.'))
        })
    };
    let mut rendered = HashSet::new();
    for (key, label, placeholder, hint, control) in &order {
        if let Some(group) = group_for(key) {
            if !rendered.insert(group) {
                continue;
            }
            open_list(out, group, &escape(group)?, groups[group])?;
            for (field, label, placeholder, hint, control) in &order {
                if group_for(field) == Some(group) {
                    render_field(out, field, label, placeholder, hint, control, props[*field])?;
                }
            }
            close_list(out);
        } else {
            if let Some(source) = conditions.get(key) {
                write!(out, "<fieldset data-when='{source}' hidden disabled>").ok()?;
            }
            render_field(out, key, label, placeholder, hint, control, props[*key])?;
            if conditions.contains_key(key) {
                out.push_str("</fieldset>");
            }
        }
    }
    write!(
        out,
        "<button type=submit>{}</button><div role=status></div></form>",
        ui::escaped(&f[3].1)?
    )
    .ok()
}

fn open_list(out: &mut String, key: &str, label: &str, prop: &serde_json::Value) -> Option<()> {
    let maximum = prop["maxItems"].as_u64().unwrap_or(100).min(100);
    let minimum = prop["minItems"].as_u64().unwrap_or(0);
    if minimum > maximum {
        return None;
    }
    write!(out,"<fieldset data-list='{key}' data-min='{minimum}' data-max='{maximum}'><legend>{label}</legend><template>").ok()
}

fn close_list(out: &mut String) {
    out.push_str("<button type=button data-remove>Remove</button></template><button type=button data-add>Add</button><small role=alert></small></fieldset>");
}

fn render_field(
    out: &mut String,
    key: &str,
    label: &str,
    placeholder: &str,
    hint: &str,
    control: &str,
    (prop, required): (&serde_json::Value, bool),
) -> Option<()> {
    let nullable = prop["anyOf"].is_array();
    let rule = if nullable { &prop["anyOf"][0] } else { prop };
    let repeated = rule["type"] == "array";
    let rule = if repeated { &rule["items"] } else { rule };
    let kind = rule["type"].as_str()?;
    if repeated {
        if control == "radio" {
            return None;
        }
        open_list(out, key, label, prop)?;
    }
    let mut attrs = format!("name='{key}'");
    if required && kind != "boolean" {
        attrs.push_str(" required")
    }
    for (name, attr) in [
        ("minimum", "min"),
        ("maximum", "max"),
        ("minLength", "minlength"),
        ("maxLength", "maxlength"),
    ] {
        if let Some(n) = rule[name].as_i64() {
            write!(attrs, " {attr}={n}").ok()?
        }
    }
    let default = if repeated {
        &rule["default"]
    } else {
        &prop["default"]
    };
    let initial = if default.is_null() {
        String::new()
    } else if let Some(v) = default.as_str() {
        escape(v)?
    } else {
        escape(&default.to_string())?
    };
    write!(
        out,
        "<div data-key='{key}' data-kind='{kind}' data-nullable='{nullable}'>"
    )
    .ok()?;
    if control == "radio" {
        write!(out, "<fieldset><legend>{label}</legend>").ok()?;
        for option in rule["enum"].as_array()? {
            let v = escape(option.as_str()?)?;
            let checked = if default == option { " checked" } else { "" };
            write!(
                out,
                "<label><input type=radio {attrs} value='{v}'{checked}>{v}</label>"
            )
            .ok()?;
        }
        out.push_str("</fieldset>");
    } else {
        write!(out, "<label>{label} ").ok()?;
        if let Some(options) = rule["enum"].as_array() {
            write!(out, "<select {attrs}>").ok()?;
            if nullable {
                out.push_str("<option value=''></option>")
            }
            for option in options {
                let v = escape(option.as_str()?)?;
                let selected = if default == option { " selected" } else { "" };
                write!(out, "<option{selected}>{v}</option>").ok()?;
            }
            out.push_str("</select>");
        } else if kind == "string" && control == "textarea" {
            write!(
                out,
                "<textarea {attrs} placeholder='{placeholder}'>{initial}</textarea>"
            )
            .ok()?;
        } else {
            let ty = match (kind, control) {
                ("string", "auto") => "text",
                ("string", "email" | "date" | "tel") => control,
                ("integer" | "number", "auto") => "number",
                ("boolean", "auto") => "checkbox",
                _ => return None,
            };
            if default == true {
                attrs.push_str(" checked")
            }
            if kind == "number" {
                attrs.push_str(" step=any")
            }
            write!(
                out,
                "<input {attrs} type='{ty}' value='{initial}' placeholder='{placeholder}'>"
            )
            .ok()?;
        }
        out.push_str("</label>");
    }
    write!(out, "<small>{hint}</small><small role=alert></small></div>").ok()?;
    if repeated {
        close_list(out);
    }
    Some(())
}
