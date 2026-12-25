// The generator precedes this module with the running application's OpenAPI.
export class SwiftAPIError extends Error {
  constructor(kind, message, status, detail) {
    super(message);
    this.name = "SwiftAPIError";
    this.kind = kind;
    this.status = status;
    this.detail = detail;
  }
}

function invalid(path) {
  throw new SwiftAPIError("validation", "Invalid " + path);
}

function validate(schema, value, path) {
  if (schema.anyOf) {
    if (value === null) return;
    return validate(schema.anyOf[0], value, path);
  }
  if (schema["x-accepts-text"] && typeof value === "string") {
    try { value = JSON.parse(value); } catch { invalid(path); }
  }
  if (schema.enum && !schema.enum.includes(value)) invalid(path);
  if (schema.format === "binary") {
    if (!(value instanceof Blob || value instanceof Uint8Array)) invalid(path);
    if ((value.size ?? value.byteLength) > schema["x-maxBytes"]) invalid(path);
    return;
  }
  switch (schema.type) {
    case "object": {
      if (!value || typeof value !== "object" || Array.isArray(value)) invalid(path);
      for (const key of schema.required ?? []) {
        if (!Object.hasOwn(value, key)) invalid(path + "." + key);
      }
      for (const [key, item] of Object.entries(value)) {
        const prop = Object.hasOwn(schema.properties ?? {}, key)
          ? schema.properties[key] : schema.additionalProperties;
        if (!prop) invalid(path + "." + key);
        validate(prop, item, path + "." + key);
      }
      break;
    }
    case "array":
      if (!Array.isArray(value) || value.length < schema.minItems || value.length > schema.maxItems) invalid(path);
      for (let i = 0; i < value.length; i++) validate(schema.items, value[i], path + "." + i);
      break;
    case "string":
      if (typeof value !== "string") invalid(path);
      if (schema.minLength !== undefined || schema.maxLength !== undefined) {
        const length = Array.from(value).length;
        if (length < schema.minLength || length > schema.maxLength) invalid(path);
      }
      break;
    case "number":
    case "integer":
      if (!Number.isFinite(value) || (schema.type === "integer" && !Number.isSafeInteger(value))
          || value < schema.minimum || value > schema.maximum) invalid(path);
      break;
    case "boolean":
      if (typeof value !== "boolean") invalid(path);
      break;
    default:
      invalid(path);
  }
}

function encode(content, type, value, headers) {
  if (!Object.hasOwn(content, type)) invalid("media type");
  const schema = content[type].schema;
  validate(schema, value, "body");
  if (type === "multipart/form-data") {
    const form = new FormData();
    for (const [key, item] of Object.entries(value)) {
      form.append(key, item instanceof Uint8Array ? new Blob([item]) : item);
    }
    return form;
  }
  headers.set("content-type", type);
  if (type === "application/x-www-form-urlencoded") {
    if (Object.values(value).some(item => typeof item === "object")) invalid("form field");
    return new URLSearchParams(value);
  }
  return type === "application/json" ? JSON.stringify(value) : value;
}

export function createClient(origin) {
  const base = new URL(origin);
  if (!["http:", "https:"].includes(base.protocol) || base.username || base.password
      || base.pathname !== "/" || base.search || base.hash) invalid("origin");
  return async function request(method, path, options = {}) {
    const verb = method.toLowerCase();
    const op = Object.hasOwn(contract.paths, path) && contract.paths[path][verb];
    if (!op || !Object.hasOwn(contract.paths[path], verb)) invalid("operation");
    const {params = {}, query = {}, body, signal, timeoutMs = 12000} = options;
    if (!Number.isInteger(timeoutMs) || timeoutMs < 1 || timeoutMs > 2147483647) invalid("timeout");
    const url = new URL(base);
    const segments = new Map();
    for (const [group, values] of [["path",params], ["query",query]]) {
      const fields = op.parameters.filter(field => field.in === group);
      for (const key of Object.keys(values)) {
        if (!fields.some(field => field.name === key)) invalid(group + "." + key);
      }
      for (const field of fields) {
        const key = field.name;
        if (!Object.hasOwn(values, key)) {
          if (field.required) invalid(group + "." + key);
          continue;
        }
        const value = values[key];
        validate(field.schema, value, group + "." + key);
        if (group === "path") {
          if (["", ".", ".."].includes(value)) invalid("path." + key);
          segments.set(key, encodeURIComponent(value));
        } else {
          if (value !== null) url.searchParams.set(key, String(value));
        }
      }
    }
    url.pathname = path.replace(/\{([^}]+)\}/g, (_, name) => segments.get(name));
    const headers = new Headers();
    const content = op.requestBody?.content;
    if (!content && body !== undefined) invalid("body");
    if (content && ["get","head"].includes(verb)) invalid("browser request body");
    const payload = content && encode(content, options.contentType ?? Object.keys(content)[0], body, headers);
    const controller = new AbortController();
    let timedOut = false;
    const cancel = () => controller.abort();
    if (signal?.aborted) cancel();
    signal?.addEventListener("abort", cancel, {once:true});
    const timer = setTimeout(() => { timedOut = true; cancel(); }, timeoutMs);
    try {
      const response = await fetch(url, {method:verb.toUpperCase(), headers, body:payload,
        signal:controller.signal, redirect:"error"});
      if (response.status === 204 || response.status === 205 || verb === "head" && response.ok) return null;
      const type = response.headers.get("content-type")?.split(";")[0];
      const model = op.responses[response.status]?.content?.["application/json"]?.schema;
      if (!response.ok) {
        const detail = type === "application/json" ? await response.json() : await response.text();
        throw new SwiftAPIError("http", "HTTP " + response.status, response.status, detail);
      }
      if (model && type !== "application/json") throw new SwiftAPIError("decode", "Expected JSON", response.status);
      if (type === "application/json") {
        const value = await response.json();
        if (model) validate(model, value, "response");
        return value;
      }
      if (type?.startsWith("text/")) return await response.text();
      return new Uint8Array(await response.arrayBuffer());
    } catch (error) {
      if (controller.signal.aborted) throw new SwiftAPIError(timedOut ? "timeout" : "cancelled", "Request interrupted");
      if (error instanceof SwiftAPIError) throw error;
      if (error instanceof SyntaxError) throw new SwiftAPIError("decode", "Invalid JSON");
      throw new SwiftAPIError("transport", "Request failed");
    } finally {
      clearTimeout(timer);
      signal?.removeEventListener("abort", cancel);
    }
  };
}
