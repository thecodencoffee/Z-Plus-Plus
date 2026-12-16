//! Strict request schemas derived from ordinary Z++ record prototypes.
use super::*;
use serde_json::{Value as Json, json};

pub(super) fn schema(v: &Value) -> Result<Json, String> {
    Ok(match &v.data {
        Data::Text(_) => json!({"type":"string"}),
        Data::Boolean(_) => json!({"type":"boolean"}),
        Data::Number(n) if n.is_integer() => json!({"type":"integer","format":"int64"}),
        Data::Number(_) => json!({"type":"number"}),
        Data::Record(_, fields) => {
            let mut properties = json!({});
            for (key, field) in fields {
                properties[key] = schema(field)?;
            }
            let mut s =
                json!({"type":"object","additionalProperties":false,"properties":properties});
            if !fields.is_empty() {
                s["required"] = json!(fields.iter().map(|p| &p.0).collect::<Vec<_>>())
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
        Data::Record(name, fields) => {
            let obj = j.as_object().ok_or_else(|| err("expected object"))?;
            let mut out = vec![];
            for (k, ty) in fields {
                let p = child(k.clone());
                let val = obj
                    .get(k)
                    .ok_or_else(|| Box::new(invalid(p.clone(), "required field missing")))?;
                out.push((k.clone(), decode(ty, val, p)?))
            }
            if out.len() != obj.len() {
                return Err(err("unexpected field"));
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
