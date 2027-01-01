//! Virtual standard-library declarations shared by semantic checks and editor tooling.
#[path = "../runtime/swiftapi/style.rs"]
mod style;
pub const RECORDS: &[(&str, &[&str])] = &[
    (
        "!swift:Query",
        &["columns", "filter", "order", "limit", "offset", "join"],
    ),
    ("!swift:Compare", &["column", "operation", "value"]),
    ("!swift:Combine", &["operation", "predicates"]),
    ("!swift:Order", &["column", "direction"]),
    ("!swift:Join", &["reference", "kind"]),
    ("!swift:Table", &["name", "model", "references"]),
    ("!swift:Versioned", &["model"]),
    ("!swift:Revision", &["id", "token"]),
    ("!swift:Reference", &["field", "table"]),
    ("!swift:Cluster", &["primary", "listeners"]),
    ("!swift:Listener", &["application", "port", "state"]),
    (
        "!swift:Application",
        &["title", "version", "description", "routes"],
    ),
    (
        "!swift:Migration",
        &["version", "previous", "model", "upgrade"],
    ),
    ("!swift:Response", &["status", "body"]),
    (
        "!swift:Endpoint",
        &["route", "query", "output", "status", "summary"],
    ),
    ("!swift:Group", &["prefix", "tag", "routes"]),
    ("!swift:With", &["route", "dependencies"]),
    (
        "!swift:Service",
        &["name", "scope", "dependencies", "factory", "release"],
    ),
    ("!swift:Override", &["name", "factory", "release"]),
    ("!swift:Lifecycle", &["startup", "shutdown"]),
    ("!swift:Failure", &["message"]),
    ("!swift:Middleware", &["before", "after"]),
    ("!swift:Default", &["model", "value"]),
    ("!swift:Optional", &["model"]),
    ("!swift:Bounds", &["model", "minimum", "maximum"]),
    ("!swift:Choice", &["choices"]),
    ("!swift:Dictionary", &["model"]),
    ("!swift:Validate", &["model", "predicate", "message"]),
    ("!swift:Coerce", &["model"]),
    ("!swift:Layer", &["routes", "middleware"]),
    ("!swift:Upload", &["maximum"]),
    ("!swift:IncomingStream", &["chunkBytes", "totalBytes"]),
    (
        "!swift:MultipartStream",
        &["chunkBytes", "totalBytes", "partBytes"],
    ),
    ("!swift:Headers", &["body", "headers"]),
    ("!swift:Header", &["name", "value"]),
    ("!swift:OnStream", &["routes", "notify"]),
    ("!swift:Stream", &["contentType", "next"]),
    ("!swift:BinaryChunk", &["base64"]),
    ("!swift:Form", &["model"]),
    ("!swift:Redirect", &["path"]),
    ("!swift:Html", &["markup"]),
    ("!swift:Asset", &["filename"]),
    ("!swift:Download", &["filename"]),
    (
        "!ui:Columns",
        &["desktop", "tablet", "mobile", "gap", "children"],
    ),
    ("!ui:Reactive", &["definitions", "children"]),
    ("!ui:Signal", &["name", "initial"]),
    ("!ui:Shared", &["name", "entry", "endpoint"]),
    ("!ui:Publish", &["source", "label", "target"]),
    ("!ui:Derived", &["name", "left", "operation", "right"]),
    ("!ui:Read", &["name", "label"]),
    ("!ui:Edit", &["name", "label"]),
    ("!ui:Event", &["source", "label", "event", "path", "target"]),
    ("!ui:Style", &["property", "value", "screen"]),
    ("!ui:Box", &["styles", "children"]),
    ("!ui:Image", &["source", "description"]),
    ("!ui:Stylesheet", &["path"]),
    (
        "!ui:Field",
        &["name", "label", "placeholder", "hint", "control"],
    ),
    (
        "!ui:SubmitForm",
        &["endpoint", "model", "fields", "submit", "success"],
    ),
    ("!ui:When", &["source", "field"]),
    ("!ui:State", &["session", "initial", "children"]),
    ("!ui:Display", &["label"]),
    ("!ui:Adjust", &["label", "delta", "variant"]),
    ("!ui:Report", &["title", "metrics"]),
    ("!ui:Metric", &["label", "category", "value", "details"]),
    ("!ui:ThemeSwitch", &[]),
    ("!ui:Navigation", &["children"]),
    ("!ui:Row", &["children"]),
    ("!ui:Column", &["children"]),
    ("!ui:Progress", &["label", "percent"]),
    ("!ui:Page", &["title", "children"]),
    ("!ui:Grid", &["children"]),
    ("!ui:Card", &["children"]),
    ("!ui:Heading", &["content"]),
    ("!ui:Text", &["content"]),
    ("!ui:Counter", &["label", "initial"]),
    ("!ui:Collection", &["endpoint", "model"]),
    ("!ui:Link", &["label", "path"]),
];
pub const FUNCTIONS: &[(&str, &str)] = &[
    ("route", "method, path, handler [, body]"),
    ("serve", "application, port [, state]"),
    ("lookup", "record, key, fallback"),
    ("readChunk", "stream"),
    ("readChunkAsync", "stream"),
    ("decodeUtf8", "bytes"),
    ("readTextChunk", "stream"),
    ("nextPart", "stream"),
    ("byteLength", "bytes"),
    ("byteAt", "bytes, index"),
    ("cancelStream", "stream"),
    ("callback", "functionName"),
    ("query", "store, query"),
    ("pageAfter", "store, cursor, limit"),
    ("insertBatch", "store, values"),
    ("openStore", "path, model"),
    ("insert", "store, value"),
    ("entries", "store"),
    ("fetch", "store, id"),
    ("replace", "store, id, value"),
    ("remove", "store, id"),
];
pub fn fields(name: &str) -> Option<&'static [&'static str]> {
    RECORDS.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)
}

/// Check only facts visible at construction. Computed values are checked again at runtime.
pub(crate) fn check_record(
    name: &str,
    args: &[crate::ast::Expr],
) -> Result<(), crate::diagnostic::Diagnostic> {
    use crate::{ast::ExprKind, diagnostic::Diagnostic};
    let literal = |i: usize| match &args[i].kind {
        ExprKind::Number(n) => n.parse::<i64>().ok(),
        _ => None,
    };
    let error = |i: usize, msg: &str| Diagnostic::new("Z2206", msg, args[i].span);
    match name {
        "!swift:IncomingStream" | "!swift:MultipartStream" => {
            if name == "!swift:MultipartStream"
                && let Some(part) = literal(2)
                && (!(1..=16777216).contains(&part) || literal(1).is_some_and(|total| part > total))
            {
                return Err(error(
                    2,
                    "partBytes must be within 1..16 MiB and the total byte limit",
                ));
            }
            if let Some(chunk) = literal(0)
                && !(1..=16_384).contains(&chunk)
            {
                return Err(error(0, "choose a stream chunk size from 1 to 16384 bytes"));
            }
            if let Some(total) = literal(1)
                && !(1..=1_073_741_824).contains(&total)
            {
                return Err(error(1, "choose a stream total limit from 1 byte to 1 GiB"));
            }
            if let (Some(chunk), Some(total)) = (literal(0), literal(1))
                && chunk > total
            {
                return Err(error(0, "stream chunks cannot exceed the total size limit"));
            }
        }
        "!swift:Upload" if literal(0).is_some_and(|n| !(1..=16777216).contains(&n)) => {
            return Err(error(0, "choose a file limit between 1 and 16777216 bytes"));
        }
        "!swift:Listener" if literal(1).is_some_and(|n| !(0..=65535).contains(&n)) => {
            return Err(error(1, "choose a port between 0 and 65535"));
        }
        "!swift:Service" => {
            if let ExprKind::Text(scope) = &args[1].kind
                && !matches!(scope.as_str(), "application" | "request" | "transient")
            {
                return Err(error(1, "choose application, request or transient scope"));
            }
            if let (ExprKind::Text(key), ExprKind::List(deps)) = (&args[0].kind, &args[2].kind)
                && deps
                    .iter()
                    .any(|d| matches!(&d.kind,ExprKind::Text(n) if n==key))
            {
                return Err(error(2, "a service cannot depend on itself"));
            }
        }
        "!swift:Bounds" if matches!((literal(1),literal(2)),(Some(a),Some(b)) if a>b) => {
            return Err(error(1, "the minimum must be at most the maximum"));
        }
        "!swift:Endpoint" if literal(3).is_some_and(|s| !(200..300).contains(&s)) => {
            return Err(error(3, "declare a successful status from 200 to 299"));
        }
        "!swift:Response" if literal(0).is_some_and(|s| !(200..600).contains(&s)) => {
            return Err(error(0, "response status must be between 200 and 599"));
        }
        "!ui:Derived" if matches!(&args[2].kind,ExprKind::Text(op) if !matches!(op.as_str(),"plus"|"minus"|"times"|"choose")) =>
        {
            return Err(error(2, "choose plus, minus, times or choose"));
        }
        "!ui:Derived"
            if matches!(&args[2].kind,ExprKind::Text(op) if op=="choose")
                && matches!(&args[3].kind,ExprKind::List(items) if items.len()!=2) =>
        {
            return Err(error(3, "choose requires two alternative signal names"));
        }
        "!ui:Event" if matches!(&args[2].kind,ExprKind::Text(op) if !matches!(op.as_str(),"load"|"input"|"change"|"focus"|"blur"|"enter"|"click")) =>
        {
            return Err(error(
                2,
                "choose load, input, change, focus, blur, enter or click",
            ));
        }
        "!ui:Style" => {
            if let (ExprKind::Text(name), ExprKind::Text(value)) = (&args[0].kind, &args[1].kind) {
                style::validate(name, value).map_err(|e| error(0, e))?;
            }
            if matches!(&args[2].kind,ExprKind::Text(v) if !matches!(v.as_str(),"all"|"tablet"|"mobile"))
            {
                return Err(error(2, "use all, tablet or mobile"));
            }
        }
        "!ui:Field" if matches!(&args[4].kind,ExprKind::Text(v) if !matches!(v.as_str(),"auto"|"email"|"textarea"|"radio"|"tel"|"date")) =>
        {
            return Err(error(4, "use auto, email, textarea, radio, tel or date"));
        }
        "!ui:Columns" => {
            for i in 0..3 {
                if literal(i).is_some_and(|v| !(1..=12).contains(&v)) {
                    return Err(error(i, "choose 1 to 12 columns"));
                }
            }
            if literal(3).is_some_and(|v| !(0..=128).contains(&v)) {
                return Err(error(3, "choose a gap between 0 and 128 pixels"));
            }
        }
        "!ui:Adjust" if matches!(&args[2].kind,ExprKind::Text(s) if !matches!(s.as_str(),"primary"|"secondary"|"outlined"|"subtle"|"destructive"|"text")) =>
        {
            return Err(error(
                2,
                "button variant must be primary, secondary, outlined, subtle, destructive or text",
            ));
        }
        "!ui:Progress" if literal(1).is_some_and(|s| !(0..=100).contains(&s)) => {
            return Err(error(1, "progress must be between 0 and 100"));
        }
        "!ui:Card" | "!ui:Grid" | "!ui:Page" | "!ui:Navigation" | "!ui:Row" | "!ui:Column" => {
            let i = usize::from(name == "!ui:Page");
            if let ExprKind::List(children) = &args[i].kind {
                for child in children {
                    if let ExprKind::New(n, _) = &child.kind
                        && (!n.starts_with("!ui:")
                            || matches!(
                                n.as_str(),
                                "!ui:Page" | "!ui:Metric" | "!ui:Style" | "!ui:Field"
                            ))
                    {
                        return Err(Diagnostic::new(
                            "Z2207",
                            "use a display component here. Page is a root and Metric belongs in Report",
                            child.span,
                        ));
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}

pub(crate) mod graph;
