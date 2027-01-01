//! TypeScript declarations from the same effective route contract as client.mjs.
use serde_json::Value;
use std::fmt::Write;

fn quote(s: &str) -> String {
    serde_json::to_string(s).expect("strings serialize")
}

fn shape(schema: &Value, output: bool) -> String {
    if let Some(items) = schema["anyOf"].as_array() {
        return items
            .iter()
            .map(|item| shape(item, output))
            .collect::<Vec<_>>()
            .join(" | ");
    }
    if let Some(values) = schema["enum"].as_array() {
        return values
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join(" | ");
    }
    if schema["x-partBytes"].is_number() {
        return "Record<string, string | Blob | Uint8Array>".into();
    }
    if schema["format"] == "binary" {
        return "Blob | Uint8Array".into();
    }
    let mut result = match schema["type"].as_str() {
        Some("object") => {
            if let Some(properties) = schema["properties"].as_object() {
                let mut fields = Vec::new();
                for (name, value) in properties {
                    let required = output
                        || schema["required"]
                            .as_array()
                            .is_some_and(|a| a.iter().any(|x| x == name));
                    fields.push(format!(
                        "{}{}: {}",
                        quote(name),
                        if required { "" } else { "?" },
                        shape(value, output)
                    ));
                }
                format!("{{ {} }}", fields.join("; "))
            } else {
                format!(
                    "Record<string, {}>",
                    shape(&schema["additionalProperties"], output)
                )
            }
        }
        Some("array") => format!("Array<{}>", shape(&schema["items"], output)),
        Some("integer" | "number") => "number".into(),
        Some("string") => "string".into(),
        Some("boolean") => "boolean".into(),
        Some("null") => "null".into(),
        _ => "unknown".into(),
    };
    if !output && schema["x-accepts-text"] == true {
        result.push_str(" | string");
    }
    result
}

fn options(operation: &Value) -> (String, bool) {
    let mut fields = vec![
        "signal?: AbortSignal".to_owned(),
        "timeoutMs?: number".to_owned(),
        "maxResponseBytes?: number".to_owned(),
    ];
    let mut required = false;
    for (key, group) in [("params", "path"), ("query", "query")] {
        let mut properties = Vec::new();
        let mut mandatory = false;
        for field in operation["parameters"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["in"] == group)
        {
            let needed = field["required"] == true;
            mandatory |= needed;
            properties.push(format!(
                "{}{}: {}",
                field["name"],
                if needed { "" } else { "?" },
                shape(&field["schema"], false)
            ));
        }
        if !properties.is_empty() {
            required |= mandatory;
            fields.push(format!(
                "{key}{}: {{ {} }}",
                if mandatory { "" } else { "?" },
                properties.join("; ")
            ));
        }
    }
    let common = fields.join("; ");
    if let Some(content) = operation["requestBody"]["content"].as_object() {
        let variants = content
            .iter()
            .enumerate()
            .map(|(i, (mime, body))| {
                format!(
                    "{{ {common}; contentType{}: {}; body: {} }}",
                    if i == 0 { "?" } else { "" },
                    quote(mime),
                    shape(&body["schema"], false)
                )
            })
            .collect::<Vec<_>>();
        (variants.join(" | "), true)
    } else {
        (format!("{{ {common} }}"), required)
    }
}

pub(super) fn declarations(doc: &Value) -> Result<String, &'static str> {
    let mut result = String::from(
        "export const contract: Readonly<Record<string, unknown>>;\nexport class SwiftAPIError extends Error {\n  kind: 'http' | 'validation' | 'timeout' | 'cancelled' | 'decode' | 'transport';\n  status?: number;\n  detail?: unknown;\n}\nexport interface Client {\n",
    );
    for (path, methods) in doc["paths"].as_object().ok_or("invalid OpenAPI paths")? {
        for (method, op) in methods.as_object().ok_or("invalid operations")? {
            let (input, required) = options(op);
            let mut output = Vec::new();
            for (code, response) in op["responses"].as_object().ok_or("invalid responses")? {
                if !code.starts_with('2') {
                    continue;
                }
                let model = &response["content"]["application/json"]["schema"];
                output.push(
                    if method == "head" || matches!(code.as_str(), "204" | "205") {
                        "null".into()
                    } else if model.is_null() {
                        "unknown".into()
                    } else {
                        shape(model, true)
                    },
                );
            }
            if output.is_empty() {
                output.push("unknown".into());
            }
            writeln!(
                result,
                "  (method: {} | {}, path: {}, options{}: {}): Promise<{}>;",
                quote(&method.to_ascii_uppercase()),
                quote(method),
                quote(path),
                if required { "" } else { "?" },
                input,
                output.join(" | ")
            )
            .unwrap();
        }
    }
    result.push_str("}\nexport function createClient(origin: string | URL): Client;\n");
    Ok(result)
}
