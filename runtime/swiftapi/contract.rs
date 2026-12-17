//! Attach query and response contracts, dependencies and group prefixes to routes.
use super::*;

#[derive(Clone, Default, Debug, PartialEq)]
pub(super) struct Contract {
    pub query: Option<Arc<Value>>,
    pub output: Option<Arc<Value>>,
    pub status: Option<StatusCode>,
    pub summary: String,
    pub tag: String,
    pub on_stream: Option<Callback>,
    pub layers: Vec<lifecycle::Layer>,
    pub needs: Vec<String>,
}
impl Contract {
    pub fn respond(&self, v: &Value) -> Response {
        if let Data::Record(name, f) = &v.data
            && name == "!swift:Headers"
        {
            return stream::headers(self.respond(&f[0].1), &f[1].1)
                .unwrap_or_else(|| StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
        if let Data::Record(name, _) = &v.data
            && name == "!swift:Response"
        {
            let res = model::response(v);
            if !res.status().is_success() || self.output.is_none() {
                return res;
            }
        }
        if let Some(prototype) = &self.output {
            let body = match &v.data {
                Data::Record(name, fields) if name == "!swift:Response" => &*fields[1].1,
                _ => v,
            };
            if let Some(json) = model::encode(body)
                && let Ok(valid) = model::decode(prototype, &json, vec!["response".into()])
            {
                return (
                    self.status.unwrap_or(StatusCode::OK),
                    axum::Json(model::encode(&valid)),
                )
                    .into_response();
            }
            eprintln!("SwiftAPI response violates contract '{}'", self.summary);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        if let Some(status @ (StatusCode::NO_CONTENT | StatusCode::RESET_CONTENT)) = self.status {
            return status.into_response();
        }
        let mut res = model::response(v);
        if let Some(status) = self.status
            && res.status() == StatusCode::OK
        {
            *res.status_mut() = status
        }
        res
    }
}

pub(super) fn collect(
    item: &Value,
    prefix: &str,
    contract: Contract,
    routes: &mut Vec<Route>,
) -> Result<(), String> {
    match &item.data {
        Data::Route(route) => {
            let mut r = route.as_ref().clone();
            r.path = format!("{prefix}{}", r.path);
            r.contract = contract;
            routes.push(r);
        }
        Data::List(items) => {
            for i in items {
                collect(i, prefix, contract.clone(), routes)?
            }
        }
        Data::Record(name, f) => {
            let mut c = contract;
            match name.as_str() {
                "!swift:Group" => {
                    let p = as_text(&f[0].1)?;
                    if !p.starts_with('/')
                        || p.ends_with('/')
                        || p.contains("//")
                        || !p
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"/_-".contains(&b))
                    {
                        return Err(format!("invalid group prefix '{p}'"));
                    }
                    c.tag = as_text(&f[1].1)?.into();
                    collect(&f[2].1, &format!("{prefix}{p}"), c, routes)?
                }
                "!swift:OnStream" => {
                    let Data::Callback(cb) = f[1].1.data else {
                        return Err("OnStream expects a notification callback".into());
                    };
                    c.on_stream = Some(cb);
                    collect(&f[0].1, prefix, c, routes)?
                }
                "!swift:Layer" => {
                    c.layers.push(lifecycle::layer(&f[1].1)?);
                    collect(&f[0].1, prefix, c, routes)?
                }
                "!swift:With" => {
                    c.needs.extend(lifecycle::names(&f[1].1)?);
                    collect(&f[0].1, prefix, c, routes)?
                }
                "!swift:Endpoint" => {
                    if !matches!(f[1].1.data, Data::Nothing) {
                        c.query = Some(f[1].1.clone());
                    }
                    if !matches!(f[2].1.data, Data::Nothing) {
                        c.output = Some(f[2].1.clone());
                    }
                    c.status = Some(match &f[3].1.data {
                        Data::Number(n) if n.is_integer() => n
                            .to_integer()
                            .to_u16()
                            .filter(|s| (200..300).contains(s))
                            .and_then(|s| StatusCode::from_u16(s).ok())
                            .ok_or("expected 2xx response status")?,
                        _ => return Err("expected integer status".into()),
                    });
                    if matches!(
                        c.status,
                        Some(StatusCode::NO_CONTENT | StatusCode::RESET_CONTENT)
                    ) && c.output.is_some()
                    {
                        return Err("empty status cannot have a response model".into());
                    }
                    c.summary = as_text(&f[4].1)?.into();
                    collect(&f[0].1, prefix, c, routes)?
                }
                _ => return Err(format!("unexpected route record '{name}'")),
            }
        }
        _ => return Err("expected a route, group or route list".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_response_and_empty_status() {
        let mut contract = Contract {
            output: Some(string("")),
            status: Some(StatusCode::CREATED),
            ..Default::default()
        };
        assert_eq!(
            contract.respond(&make(Data::Boolean(false), 0)).status(),
            500
        );
        assert_eq!(contract.respond(&string("ok")).status(), 201);
        contract.output = None;
        contract.status = Some(StatusCode::NO_CONTENT);
        assert_eq!(contract.respond(&string("ignored")).status(), 204);
    }
}
