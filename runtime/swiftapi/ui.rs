//! Server-rendered SwiftUI records. Only interactive controls require hydration.
use super::*;
use std::fmt::Write as _;
fn escaped(v: &Value) -> Option<String> {
    let Data::Text(s) = &v.data else { return None };
    Some(
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;"),
    )
}
struct Page {
    html: String,
    interactive: bool,
    collections: bool,
}
impl Page {
    fn children(&mut self, v: &Value) -> Option<()> {
        let Data::List(items) = &v.data else {
            return None;
        };
        for item in items {
            let Data::Record(name, f) = &item.data else {
                return None;
            };
            let out = &mut self.html;
            match name.as_str() {
                "!ui:Heading" => write!(out, "<h2>{}</h2>", escaped(&f[0].1)?).ok()?,
                "!ui:Text" => write!(out, "<p>{}</p>", escaped(&f[0].1)?).ok()?,
                "!ui:Grid" | "!ui:Card" => {
                    let class = if name == "!ui:Grid" { "grid" } else { "card" };
                    write!(out, "<div class=\"{class}\">").ok()?;
                    self.children(&f[0].1)?;
                    self.html.push_str("</div>");
                }
                "!ui:Link" => {
                    let path = escaped(&f[1].1)?;
                    if !path.starts_with('/')
                        || path.starts_with("//")
                        || path.contains('\\')
                        || path.chars().any(char::is_control)
                    {
                        return None;
                    }
                    write!(out, "<a href=\"{path}\">{}</a>", escaped(&f[0].1)?).ok()?
                }
                "!ui:Collection" => {
                    let Data::Text(endpoint) = &f[0].1.data else {
                        return None;
                    };
                    if !endpoint.starts_with('/')
                        || endpoint.contains("//")
                        || !endpoint
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"/_-".contains(&b))
                    {
                        return None;
                    }
                    let schema = model::schema(&f[1].1).ok()?;
                    write!(
                        out,
                        "<section data-collection='{endpoint}'><form><fieldset>"
                    )
                    .ok()?;
                    for (name, field) in schema["properties"].as_object()? {
                        if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                            return None;
                        }
                        let kind = match field["type"].as_str()? {
                            "boolean" => "checkbox",
                            "string" => "text required maxlength=512",
                            "integer" => "number required step=1",
                            _ => return None,
                        };
                        write!(
                            out,
                            "<label>{name} <input name='{name}' type={kind}></label>"
                        )
                        .ok()?;
                    }
                    out.push_str("<button>Add</button></fieldset></form><p role=status></p><ul></ul></section>");
                    self.collections = true;
                }
                "!ui:Counter" => {
                    let Data::Number(n) = &f[1].1.data else {
                        return None;
                    };
                    if !n.is_integer() {
                        return None;
                    }
                    self.interactive = true;
                    write!(out,"<div class=counter><output aria-live=polite>{}</output><button type=button>{}</button></div>",n.to_integer().to_i64()?,escaped(&f[0].1)?).ok()?
                }
                _ => return None,
            }
            if self.html.len() > MAX_BYTES {
                return None;
            }
        }
        Some(())
    }
}
pub(super) fn render(fields: &[(String, Arc<Value>)]) -> Option<String> {
    let title = escaped(&fields[0].1)?;
    let css = include_str!("ui.css");
    let mut page = Page {
        html: format!(
            "<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><title>{title}</title><style>{css}</style><main><h1>{title}</h1>"
        ),
        interactive: false,
        collections: false,
    };
    page.children(&fields[1].1)?;
    page.html.push_str("</main>");
    if page.interactive {
        page.html.push_str("<script>for(const button of document.querySelectorAll('.counter button')){const output=button.previousElementSibling;button.onclick=()=>{output.value=String(BigInt(output.value)+1n)}}</script>")
    }
    if page.collections {
        page.html.push_str(include_str!("collection.html"));
    }
    page.html.push_str("</html>");
    Some(page.html)
}
