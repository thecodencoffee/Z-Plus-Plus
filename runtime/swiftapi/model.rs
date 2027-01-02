//! Strict request schemas derived from ordinary Hydrogen record prototypes.
use super::*;
use serde_json::{Value as Json, json};

fn missing(v: &Value) -> Option<Json> {
    match &v.data {
        Data::Record(name, _) if name == "!swift:Optional" => Some(Json::Null),
        Data::Record(name, f) if name == "!swift:Default" => encode(&f[1].1),
        _ => None,
    }
}
pub(super) fn fields_json(v: &Value, values: HashMap<String, String>) -> Json {
    let mut object = json!({});
    let Ok(s) = schema(v) else { return object };
    for (k, raw) in values {
        let prop = &s["properties"][&k];
        let kind = prop["type"]
            .as_str()
            .or_else(|| prop["anyOf"][0]["type"].as_str());
        object[k] = match kind {
            Some("integer") => raw.parse::<i64>().ok().map(Json::from),
            Some("number") => raw
                .parse::<f64>()
                .ok()
                .and_then(serde_json::Number::from_f64)
                .map(Json::Number),
            Some("boolean") => raw.parse::<bool>().ok().map(Json::from),
            _ => None,
        }
        .unwrap_or(Json::String(raw));
    }
    object
}
fn rule_schema(kind: &str, f: &[(String, Arc<Value>)]) -> Result<Json, String> {
    if kind == "!swift:MultipartStream" {
        let (chunk, total, part) =
            input::multipart_limits(&make(Data::Record(kind.into(), f.to_vec()), 0))?;
        return Ok(
            json!({"type":"object","additionalProperties":true,"x-chunkBytes":chunk,"x-maxBytes":total,"x-partBytes":part}),
        );
    }
    if kind == "!swift:IncomingStream" {
        let (chunk, total) = input::limits(&make(Data::Record(kind.into(), f.to_vec()), 0))?;
        return Ok(
            json!({"type":"string","format":"binary","x-chunkBytes":chunk,"x-maxBytes":total}),
        );
    }
    if kind == "!swift:Choice" {
        let choices = encode(&f[0].1).ok_or("expected choices")?;
        let list = choices
            .as_array()
            .ok_or("expected a list of text choices")?;
        if list.is_empty() || list.iter().any(|v| !v.is_string()) {
            return Err("choices must be nonempty and contain text".into());
        }
        return Ok(json!({"type":"string","enum":choices}));
    }
    if kind == "!swift:Upload" {
        return Ok(json!({"type":"string","format":"binary","x-maxBytes":upload_limit(&f[0].1)?}));
    }
    let mut s = schema(&f[0].1)?;
    match kind {
        "!swift:Validate" => {
            if !matches!(f[1].1.data, Data::Callback(Callback::Sync(_))) {
                return Err("Validate requires a predicate callback".into());
            }
            s["description"] = json!(as_text(&f[2].1)?);
        }
        "!swift:Coerce" => {
            if !matches!(s["type"].as_str(), Some("integer" | "number" | "boolean")) {
                return Err("Coerce needs a number or boolean prototype".into());
            }
            s["x-accepts-text"] = json!(true);
        }
        "!swift:Form" => {
            if s["type"] != "object" {
                return Err("form requires a record".into());
            }
        }
        "!swift:Optional" => return Ok(json!({"anyOf":[s,{"type":"null"}]})),
        "!swift:Dictionary" => return Ok(json!({"type":"object","additionalProperties":s})),
        "!swift:Default" => {
            let default = encode(&f[1].1).ok_or("invalid default")?;
            decode(&f[0].1, &default, vec![]).map_err(|_| "default violates model")?;
            s["default"] = default;
        }
        "!swift:Bounds" => {
            let (lo, hi) = bounds(f)?;
            let keys = match s["type"].as_str() {
                Some("string") if lo >= 0 => ["minLength", "maxLength"],
                Some("array") if lo >= 0 => ["minItems", "maxItems"],
                Some("integer" | "number") => ["minimum", "maximum"],
                _ => return Err("use numeric bounds or nonnegative text/list lengths".into()),
            };
            s[keys[0]] = lo.into();
            s[keys[1]] = hi.into();
        }
        _ => return Err(format!("unsupported model {kind}")),
    }
    Ok(s)
}
fn bounds(f: &[(String, Arc<Value>)]) -> Result<(i64, i64), String> {
    let integer = |v: &Value| match &v.data {
        Data::Number(n) if n.is_integer() => n.to_integer().to_i64(),
        _ => None,
    };
    match (integer(&f[1].1), integer(&f[2].1)) {
        (Some(lo), Some(hi)) if lo <= hi => Ok((lo, hi)),
        _ => Err("expected integer minimum <= maximum".into()),
    }
}

pub(super) fn schema(v: &Value) -> Result<Json, String> {
    Ok(match &v.data {
        Data::Text(_) => json!({"type":"string"}),
        Data::Boolean(_) => json!({"type":"boolean"}),
        Data::Number(n) if n.is_integer() => json!({"type":"integer","format":"int64"}),
        Data::Number(_) => json!({"type":"number"}),
        Data::Record(kind, f) if kind.starts_with("!swift:") => rule_schema(kind, f)?,
        Data::Record(_, fields) => {
            let mut properties = json!({});
            for (key, field) in fields {
                properties[key] = schema(field)?;
            }
            let mut s =
                json!({"type":"object","additionalProperties":false,"properties":properties});
            let required = fields
                .iter()
                .filter(|p| missing(&p.1).is_none())
                .map(|p| &p.0)
                .collect::<Vec<_>>();
            if !required.is_empty() {
                s["required"] = json!(required)
            }
            s
        }
        Data::List(items) if items.len() == 1 => json!({"type":"array","items":schema(&items[0])?}),
        _ => {
            return Err(
                "use a text, boolean, numeric, record or single-item list prototype".into(),
            );
        }
    })
}

pub(super) fn invalid(location: Vec<String>, message: &str) -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        axum::Json(
            json!({"detail":[{"location":location,"message":message,"type":"validation_error"}]}),
        ),
    )
        .into_response()
}
pub(super) fn decode(v: &Value, j: &Json, path: Vec<String>) -> Result<Arc<Value>, Box<Response>> {
    let err = |msg| Box::new(invalid(path.clone(), msg));
    let child = |key: String| {
        let mut p = path.clone();
        p.push(key);
        p
    };
    let d = match &v.data {
        Data::Text(_) => Data::Text(j.as_str().ok_or_else(|| err("expected text"))?.into()),
        Data::Boolean(_) => Data::Boolean(j.as_bool().ok_or_else(|| err("expected boolean"))?),
        Data::Number(n) if n.is_integer() => Data::Number(BigRational::from_integer(
            j.as_i64()
                .ok_or_else(|| err("expected signed 64-bit integer"))?
                .into(),
        )),
        Data::Number(_) => Data::Number(
            j.as_f64()
                .and_then(BigRational::from_float)
                .ok_or_else(|| err("expected finite number"))?,
        ),
        Data::Record(kind, f) if kind.starts_with("!swift:") => match kind.as_str() {
            "!swift:Upload" => {
                use base64::{Engine, engine::general_purpose::STANDARD};
                let obj = j.as_object().ok_or_else(|| err("expected uploaded file"))?;
                let encoded = obj
                    .get("base64")
                    .and_then(Json::as_str)
                    .ok_or_else(|| err("missing file bytes"))?;
                let limit = upload_limit(&f[0].1).map_err(|_| err("invalid file limit"))?;
                if encoded.len() > (limit / 3 + 1) * 4 + 4 {
                    return Err(err("file exceeds limit"));
                }
                let bytes = STANDARD
                    .decode(encoded)
                    .map_err(|_| err("invalid file bytes"))?;
                if bytes.len() > limit {
                    return Err(err("file exceeds limit"));
                }
                let name = obj
                    .get("filename")
                    .and_then(Json::as_str)
                    .ok_or_else(|| err("missing filename"))?;
                let kind = obj
                    .get("contentType")
                    .and_then(Json::as_str)
                    .ok_or_else(|| err("missing content type"))?;
                if obj.len() != 3 {
                    return Err(err("unexpected file property"));
                }
                return Ok(make(
                    Data::Record(
                        "Upload".into(),
                        vec![
                            ("filename".into(), string(name)),
                            ("contentType".into(), string(kind)),
                            (
                                "size".into(),
                                make(
                                    Data::Number(BigRational::from_integer(bytes.len().into())),
                                    0,
                                ),
                            ),
                            ("base64".into(), string(encoded)),
                        ],
                    ),
                    0,
                ));
            }
            "!swift:Validate" => {
                let val = decode(&f[0].1, j, path.clone())?;
                let Data::Callback(check) = f[1].1.data else {
                    return Err(err("invalid predicate"));
                };
                match check.call(&val).data {
                    Data::Boolean(true) => return Ok(val),
                    Data::Boolean(false) => {
                        return Err(err(as_text(&f[2].1).unwrap_or("validation failed")));
                    }
                    _ => return Err(Box::new(StatusCode::INTERNAL_SERVER_ERROR.into_response())),
                }
            }
            "!swift:Coerce" => {
                if let Some(raw) = j.as_str() {
                    let converted = serde_json::from_str::<Json>(raw)
                        .map_err(|_| err("expected numeric or boolean text"))?;
                    if !converted.is_number() && !converted.is_boolean() {
                        return Err(err("expected numeric or boolean text"));
                    }
                    return decode(&f[0].1, &converted, path);
                }
                return decode(&f[0].1, j, path);
            }
            "!swift:Optional" if j.is_null() => Data::Nothing,
            "!swift:Choice" => {
                if !encode(&f[0].1)
                    .and_then(|a| a.as_array().map(|a| a.contains(j)))
                    .unwrap_or(false)
                {
                    return Err(err("value is not an allowed choice"));
                }
                Data::Text(j.as_str().ok_or_else(|| err("expected text"))?.into())
            }
            "!swift:Dictionary" => {
                let obj = j.as_object().ok_or_else(|| err("expected dictionary"))?;
                let mut out = vec![];
                for (key, val) in obj {
                    out.push((key.clone(), decode(&f[0].1, val, child(key.clone()))?))
                }
                Data::Record("Dictionary".into(), out)
            }
            "!swift:Bounds" => {
                let (lo, hi) = bounds(f).map_err(|_| err("invalid bounds"))?;
                let val = decode(&f[0].1, j, path.clone())?;
                let size = match &val.data {
                    Data::Text(s) => BigRational::from_integer(s.chars().count().into()),
                    Data::List(list) => BigRational::from_integer(list.len().into()),
                    Data::Number(n) => n.clone(),
                    _ => return Err(err("expected number, text or list")),
                };
                if size < BigRational::from_integer(lo.into())
                    || size > BigRational::from_integer(hi.into())
                {
                    return Err(Box::new(invalid(
                        path,
                        &format!("expected value or length between {lo} and {hi}"),
                    )));
                }
                return Ok(val);
            }
            "!swift:Default" | "!swift:Optional" | "!swift:Form" => {
                return decode(&f[0].1, j, path);
            }
            _ => return Err(err("unsupported model")),
        },
        Data::Record(name, fields) => {
            let obj = j.as_object().ok_or_else(|| err("expected object"))?;
            let mut out = vec![];
            for (k, ty) in fields {
                let p = child(k.clone());
                let fallback = missing(ty);
                let val = obj
                    .get(k)
                    .or(fallback.as_ref())
                    .ok_or_else(|| Box::new(invalid(p.clone(), "required field missing")))?;
                out.push((k.clone(), decode(ty, val, p)?))
            }
            if let Some(key) = obj
                .keys()
                .find(|k| !fields.iter().any(|(key, _)| key == *k))
            {
                return Err(Box::new(invalid(child(key.clone()), "unexpected field")));
            }
            Data::Record(name.clone(), out)
        }
        Data::List(items) => {
            let a = j.as_array().ok_or_else(|| err("expected array"))?;
            Data::List(
                a.iter()
                    .enumerate()
                    .map(|(i, x)| decode(&items[0], x, child(i.to_string())))
                    .collect::<Result<_, _>>()?,
            )
        }
        _ => return Err(err("unsupported model")),
    };
    Ok(make(d, 0))
}

pub(super) fn encode(v: &Value) -> Option<Json> {
    Some(match &v.data {
        Data::Text(s) => json!(s),
        Data::Boolean(b) => json!(b),
        Data::Number(n) if n.is_integer() => json!(n.to_integer().to_i64()?),
        Data::Number(n) => Json::Number(serde_json::Number::from_f64(n.to_f64()?)?),
        Data::Nothing => Json::Null,
        Data::Record(_, fields) => Json::Object(
            fields
                .iter()
                .map(|(k, v)| Some((k.clone(), encode(v)?)))
                .collect::<Option<_>>()?,
        ),
        Data::List(items) => Json::Array(items.iter().map(|v| encode(v)).collect::<Option<_>>()?),
        _ => return None,
    })
}
pub(super) fn response(v: &Value) -> Response {
    match &v.data {
        Data::Record(name, f) if name == "!swift:Stream" => stream::response(&f[0].1, &f[1].1)
            .unwrap_or_else(|| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        Data::Record(name, f) if name == "!swift:Headers" => {
            stream::headers(response(&f[0].1), &f[1].1)
                .unwrap_or_else(|| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Data::Record(name, f) if name == "!swift:Html" => match &f[0].1.data {
            Data::Text(s) => axum::response::Html(s.clone()).into_response(),
            _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        },
        Data::Record(name, f) if name == "!swift:Redirect" => {
            if let Data::Text(s) = &f[0].1.data
                && s.starts_with('/')
                && !s.starts_with("//")
                && !s.contains('\\')
                && let Ok(location) = axum::http::HeaderValue::from_str(s)
            {
                (
                    StatusCode::SEE_OTHER,
                    [(axum::http::header::LOCATION, location)],
                )
                    .into_response()
            } else {
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        }
        Data::Record(name, f) if name == "!swift:Download" => download(&f[0].1, false),
        Data::Record(name, f) if name == "!swift:Asset" => download(&f[0].1, true),
        Data::Record(name, fields) if name == "!ui:Page" => ui::render(fields)
            .map(|html| axum::response::Html(html).into_response())
            .unwrap_or_else(|| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        Data::Record(name, fields) if name == "!swift:Response" => {
            let Data::Number(n) = &fields[0].1.data else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            let Some(status) = n
                .to_integer()
                .to_u16()
                .filter(|s| n.is_integer() && (200..600).contains(s))
                .and_then(|s| StatusCode::from_u16(s).ok())
            else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            if matches!(status.as_u16(), 204 | 205 | 304) {
                return status.into_response();
            }
            let mut r = response(&fields[1].1);
            if !r.status().is_server_error() {
                *r.status_mut() = status
            }
            r
        }
        Data::Text(s) => s.clone().into_response(),
        Data::Nothing => StatusCode::NO_CONTENT.into_response(),
        _ => encode(v)
            .map(|v| axum::Json(v).into_response())
            .unwrap_or_else(|| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
    }
}

fn download(v: &Value, inline: bool) -> Response {
    let Data::Text(name) = &v.data else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if name.is_empty()
        || name.starts_with('.')
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(dir) = std::env::var_os("HYDROGEN_SWIFT_ASSETS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            let exe = std::env::current_exe().ok()?;
            Some(exe.parent()?.join("assets"))
        })
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let path = std::path::Path::new(&dir).join(name);
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Ok(file) = std::fs::File::open(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let stream = tokio_util::io::ReaderStream::new(tokio::fs::File::from_std(file));
    use axum::http::header;
    let mut res = axum::body::Body::from_stream(stream).into_response();
    let headers = res.headers_mut();
    if inline {
        let kind = match name.rsplit_once('.').map(|(_, ext)| ext) {
            Some("css") => "text/css; charset=utf-8",
            Some("png") => "image/png",
            Some("jpg" | "jpeg") => "image/jpeg",
            Some("webp") => "image/webp",
            Some("avif") => "image/avif",
            Some("gif") => "image/gif",
            Some("ico") => "image/x-icon",
            Some("woff2") => "font/woff2",
            Some("woff") => "font/woff",
            Some("ttf") => "font/ttf",
            _ => return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response(),
        };
        headers.insert(header::CONTENT_TYPE, header::HeaderValue::from_static(kind));
        headers.insert(
            header::CACHE_CONTROL,
            header::HeaderValue::from_static("public, max-age=3600"),
        );
        headers.insert(
            header::X_CONTENT_TYPE_OPTIONS,
            header::HeaderValue::from_static("nosniff"),
        );
    } else {
        headers.insert(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\"")
                .parse()
                .expect("ascii filename"),
        );
        headers.insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("application/octet-stream"),
        );
    }
    res
}

pub(super) fn upload_limit(v: &Value) -> Result<usize, String> {
    if let Data::Number(n) = &v.data
        && n.is_integer()
        && let Some(size) = n.to_integer().to_usize()
        && (1..=MAX_BYTES).contains(&size)
    {
        return Ok(size);
    }
    Err("expected upload limit of 1 to 16777216 bytes".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_records_share_schema_and_validation() {
        let row = make(
            Data::Record(
                "Row".into(),
                vec![("active".into(), make(Data::Boolean(false), 0))],
            ),
            0,
        );
        let prototype = make(Data::List(vec![row]), 0);
        assert_eq!(
            schema(&prototype).unwrap()["items"]["properties"]["active"]["type"],
            "boolean"
        );
        let good = json!([{"active":true},{"active":false}]);
        let parsed = decode(&prototype, &good, vec![]).unwrap();
        assert_eq!(encode(&parsed), Some(good));
        for bad in [
            json!([{}]),
            json!([{"active":"true"}]),
            json!([{"active":true,"extra":0}]),
        ] {
            assert_eq!(decode(&prototype, &bad, vec![]).unwrap_err().status(), 422);
        }
    }
}
