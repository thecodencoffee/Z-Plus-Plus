//! Server-rendered SwiftUI records. Only interactive controls require hydration.
use super::*;
use std::fmt::Write as _;
pub(super) fn escaped(v: &Value) -> Option<String> {
    let Data::Text(s) = &v.data else { return None };
    Some(
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;"),
    )
}
pub(super) fn int(v: &Value) -> Option<i64> {
    let Data::Number(n) = &v.data else {
        return None;
    };
    n.to_integer().to_i64().filter(|_| n.is_integer())
}
struct Page {
    styles: layout::Styles,
    forms: bool,
    reactive: bool,
    graph: Option<reactive::Graph>,
    state: Option<i64>,
    bindings: bool,
    sessions: HashSet<String>,
    html: String,
    interactive: bool,
    collections: bool,
    widgets: bool,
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
                "!ui:Reactive" => {
                    self.reactive = true;
                    let parent = self.graph.replace(reactive::Graph::open(out, &f[0].1)?);
                    self.children(&f[1].1)?;
                    self.graph = parent;
                    self.html
                        .push_str("<span data-feedback role=status></span></section>");
                }
                "!ui:Read" | "!ui:Edit" | "!ui:Event" | "!ui:Publish" => {
                    self.graph.as_ref()?.component(out, name, f)?
                }
                "!ui:Box" => {
                    let class = self.styles.class(&f[0].1)?;
                    write!(out, "<div class='hydro{class}'>").ok()?;
                    self.children(&f[1].1)?;
                    self.html.push_str("</div>");
                }
                "!ui:Image" | "!ui:Stylesheet" => {
                    let path = as_text(&f[0].1).ok()?;
                    if !path.starts_with('/')
                        || path.contains("//")
                        || !path
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"/-._".contains(&b))
                    {
                        return None;
                    }
                    if name == "!ui:Image" {
                        write!(
                            out,
                            "<img loading=lazy src='{path}' alt='{}'>",
                            escaped(&f[1].1)?
                        )
                        .ok()?;
                    } else {
                        write!(out, "<link rel=stylesheet href='{path}'>").ok()?;
                    }
                }
                "!ui:SubmitForm" => {
                    self.forms = true;
                    super::forms::render(out, f)?;
                }
                "!ui:Columns" => {
                    let count = |i: usize| int(&f[i].1).filter(|n| (1..=12).contains(n));
                    let gap = int(&f[3].1).filter(|n| (0..=128).contains(n))?;
                    write!(out,"<div class='grid columns' style='--desktop:{};--tablet:{};--mobile:{};gap:{gap}px'>",count(0)?,count(1)?,count(2)?).ok()?;
                    self.children(&f[4].1)?;
                    self.html.push_str("</div>");
                }
                "!ui:State" => {
                    let key = escaped(&f[0].1)?;
                    if !key.is_empty() && !self.sessions.insert(key.clone()) {
                        return None;
                    }
                    let initial = int(&f[1].1)?;
                    let parent = self.state.replace(initial);
                    self.bindings = true;
                    write!(
                        out,
                        "<div class=row data-initial='{initial}' data-session='{key}'>"
                    )
                    .ok()?;
                    self.children(&f[2].1)?;
                    self.state = parent;
                    self.html.push_str("</div>");
                }
                "!ui:Display" => write!(
                    out,
                    "<output data-display aria-live=polite aria-label='{}'>{}</output>",
                    escaped(&f[0].1)?,
                    self.state?
                )
                .ok()?,
                "!ui:Adjust" => {
                    self.state?;
                    let style = as_text(&f[2].1).ok()?;
                    if !matches!(
                        style,
                        "primary" | "secondary" | "outlined" | "subtle" | "destructive" | "text"
                    ) {
                        return None;
                    }
                    write!(
                        out,
                        "<button type=button class='{style}' data-adjust='{}'>{}</button>",
                        int(&f[1].1)?,
                        escaped(&f[0].1)?
                    )
                    .ok()?;
                }
                "!ui:Heading" => write!(out, "<h2>{}</h2>", escaped(&f[0].1)?).ok()?,
                "!ui:Text" => write!(out, "<p>{}</p>", escaped(&f[0].1)?).ok()?,
                "!ui:ThemeSwitch" => {
                    self.widgets = true;
                    out.push_str("<button type=button data-theme-button>Theme</button>");
                }
                "!ui:Report" => {
                    self.widgets = true;
                    widgets::report(out, &f[0].1, &f[1].1)?;
                }
                "!ui:Progress" => {
                    let Data::Number(n) = &f[1].1.data else {
                        return None;
                    };
                    let percent = n
                        .to_integer()
                        .to_u8()
                        .filter(|v| n.is_integer() && *v <= 100)?;
                    write!(out,"<label>{} <progress max=100 value={percent}></progress> {percent}%</label>",escaped(&f[0].1)?).ok()?;
                }
                "!ui:Navigation" | "!ui:Row" | "!ui:Column" => {
                    let (open, close) = match name.as_str() {
                        "!ui:Navigation" => ("<nav>", "</nav>"),
                        "!ui:Row" => ("<div class=row>", "</div>"),
                        _ => ("<div class=column>", "</div>"),
                    };
                    out.push_str(open);
                    self.children(&f[0].1)?;
                    self.html.push_str(close);
                }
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
                        write!(out, "<label>{name} ").ok()?;
                        if let Some(options) = field["enum"].as_array() {
                            write!(out, "<select name='{name}'>").ok()?;
                            for option in options {
                                let value = escaped(&string(option.as_str()?))?;
                                let selected = if field["default"] == *option {
                                    " selected"
                                } else {
                                    ""
                                };
                                write!(out, "<option{selected}>{value}</option>").ok()?;
                            }
                            out.push_str("</select>");
                        } else {
                            let kind = match field["type"].as_str()? {
                                "boolean" => "checkbox",
                                "string" => "text",
                                "integer" => "number",
                                _ => return None,
                            };
                            write!(out, "<input name='{name}' type={kind}").ok()?;
                            if kind != "checkbox"
                                && schema["required"]
                                    .as_array()
                                    .is_some_and(|keys| keys.iter().any(|k| k == name))
                            {
                                out.push_str(" required")
                            }
                            for (rule, attr) in [
                                ("minimum", "min"),
                                ("maximum", "max"),
                                ("minLength", "minlength"),
                                ("maxLength", "maxlength"),
                            ] {
                                if let Some(n) = field[rule].as_i64() {
                                    write!(out, " {attr}={n}").ok()?;
                                }
                            }
                            if let Some(v) = field.get("default") {
                                if v == true {
                                    out.push_str(" checked")
                                } else if !v.is_boolean() {
                                    let value = escaped(&string(
                                        &v.as_str()
                                            .map(str::to_owned)
                                            .unwrap_or_else(|| v.to_string()),
                                    ))?;
                                    write!(out, " value='{value}'").ok()?;
                                }
                            }
                            out.push('>');
                        }
                        out.push_str("<small role=alert></small></label>");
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
        styles: layout::Styles::default(),
        forms: false,
        reactive: false,
        graph: None,
        interactive: false,
        state: None,
        bindings: false,
        sessions: HashSet::new(),
        collections: false,
        widgets: false,
    };
    page.children(&fields[1].1)?;
    if !page.styles.css.is_empty() {
        page.html
            .insert_str(page.html.find("</style>")?, &page.styles.css);
    }
    page.html.push_str("</main>");
    if page.reactive {
        page.html.push_str(include_str!("reactive.html"));
    }
    if page.forms {
        page.html.push_str(include_str!("forms.html"));
    }
    if page.interactive {
        page.html.push_str("<script>for(const button of document.querySelectorAll('.counter button')){const output=button.previousElementSibling;button.onclick=()=>{output.value=String(BigInt(output.value)+1n)}}</script>")
    }
    if page.bindings {
        page.html.push_str(include_str!("state.html"));
    }
    if page.widgets {
        page.html.push_str(include_str!("widgets.html"));
    }
    if page.collections {
        page.html.push_str(include_str!("collection.html"));
    }
    page.html.push_str("</html>");
    Some(page.html)
}
