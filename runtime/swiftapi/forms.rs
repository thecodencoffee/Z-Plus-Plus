//! A flat model supplies the wire types, defaults, constraints and choices.
//! Explicit field specifications control presentation and order only.
use super::*;
use std::fmt::Write;

fn escape(s: &str) -> Option<String> {
    ui::escaped(&string(s))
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
    let props = schema["properties"].as_object()?;
    let Data::List(fields) = &f[2].1.data else {
        return None;
    };
    let mut order = Vec::new();
    for field in fields {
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
    for (key, label, placeholder, hint, control) in order {
        if !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return None;
        }
        let prop = &props[key];
        let nullable = prop["anyOf"].is_array();
        let rule = if nullable { &prop["anyOf"][0] } else { prop };
        let kind = rule["type"].as_str()?;
        let required = schema["required"]
            .as_array()
            .is_some_and(|a| a.iter().any(|x| x == key));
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
        let default = &prop["default"];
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
    }
    write!(
        out,
        "<button type=submit>{}</button><div role=status></div></form>",
        ui::escaped(&f[3].1)?
    )
    .ok()
}
