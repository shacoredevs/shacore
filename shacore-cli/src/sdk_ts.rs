//! TypeScript client generation from an OpenAPI document produced by
//! `shacore build`. Pure functions over `serde_json::Value`, no I/O, so
//! the whole thing is unit-testable.
//!
//! The output is one dependency-free file (`client.ts`) that uses the
//! platform `fetch`: a type per `components.schemas` entry, an `ApiError`
//! class mirroring the server's error body, and a `ShacoreClient` class
//! with one method per operation.

use anyhow::{bail, Result};
use serde_json::{Map, Value};
use std::fmt::Write as _;

/// `foo_bar` / `foo-bar` / `FooBar` -> `fooBar`.
fn camel(s: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for (i, c) in s.chars().enumerate() {
        if c == '_' || c == '-' || c == ' ' || c == '.' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else if i == 0 {
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// A safe TypeScript identifier for a schema or parameter name.
fn ident(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.chars().next().is_none_or(|c| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    const RESERVED: &[&str] = &[
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "default",
        "delete",
        "do",
        "else",
        "enum",
        "export",
        "extends",
        "false",
        "finally",
        "for",
        "function",
        "if",
        "import",
        "in",
        "instanceof",
        "new",
        "null",
        "return",
        "super",
        "switch",
        "this",
        "throw",
        "true",
        "try",
        "typeof",
        "var",
        "void",
        "while",
        "with",
        "yield",
        "let",
        "static",
        "await",
        "async",
    ];
    if RESERVED.contains(&out.as_str()) {
        out.push('_');
    }
    out
}

/// Quote a property key only when it isn't a plain identifier.
fn prop_key(k: &str) -> String {
    if !k.is_empty()
        && !k.chars().next().unwrap().is_ascii_digit()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
    {
        k.to_string()
    } else {
        serde_json::to_string(k).unwrap()
    }
}

/// Make text safe inside a `/** ... */` comment.
fn jsdoc(text: &str, indent: &str) -> String {
    let t = text.trim().replace("*/", "*\\/");
    if t.is_empty() {
        return String::new();
    }
    let mut out = format!("{indent}/**\n");
    for line in t.lines() {
        let _ = writeln!(out, "{indent} * {}", line.trim_end());
    }
    let _ = writeln!(out, "{indent} */");
    out
}

/// Convert one JSON-schema node to a TypeScript type expression.
pub fn schema_to_ts(schema: &Value) -> String {
    let Some(obj) = schema.as_object() else {
        return "unknown".into();
    };
    if let Some(r) = obj.get("$ref").and_then(Value::as_str) {
        return ident(r.rsplit('/').next().unwrap_or("unknown"));
    }
    let nullable_flag = obj
        .get("nullable")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut t = base_type(obj);
    if nullable_flag && !t.contains("null") {
        t = format!("{t} | null");
    }
    t
}

fn union(items: &[Value]) -> String {
    let parts: Vec<String> = items
        .iter()
        .map(|v| {
            let s = schema_to_ts(v);
            if s.contains(" | ") && !s.starts_with('(') && !s.starts_with('{') {
                format!("({s})")
            } else {
                s
            }
        })
        .collect();
    if parts.is_empty() {
        "unknown".into()
    } else {
        parts.join(" | ")
    }
}

fn base_type(obj: &Map<String, Value>) -> String {
    if let Some(e) = obj.get("enum").and_then(Value::as_array) {
        let lits: Vec<String> = e.iter().map(|v| v.to_string()).collect();
        if !lits.is_empty() {
            return lits.join(" | ");
        }
    }
    if let Some(c) = obj.get("const") {
        return c.to_string();
    }
    for key in ["oneOf", "anyOf"] {
        if let Some(a) = obj.get(key).and_then(Value::as_array) {
            return union(a);
        }
    }
    if let Some(a) = obj.get("allOf").and_then(Value::as_array) {
        let parts: Vec<String> = a.iter().map(schema_to_ts).collect();
        return if parts.is_empty() {
            "unknown".into()
        } else {
            parts.join(" & ")
        };
    }
    // `type` may be a string or an array like ["string", "null"].
    let types: Vec<&str> = match obj.get("type") {
        Some(Value::String(s)) => vec![s.as_str()],
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect(),
        _ => vec![],
    };
    if types.is_empty() {
        return if obj.contains_key("properties") || obj.contains_key("additionalProperties") {
            object_type(obj)
        } else {
            "unknown".into()
        };
    }
    let parts: Vec<String> = types
        .iter()
        .map(|t| match *t {
            "string" => "string".to_string(),
            "integer" | "number" => "number".to_string(),
            "boolean" => "boolean".to_string(),
            "null" => "null".to_string(),
            "array" => {
                let item = obj
                    .get("items")
                    .map(schema_to_ts)
                    .unwrap_or_else(|| "unknown".into());
                if item.contains(" | ") || item.contains(" & ") {
                    format!("({item})[]")
                } else {
                    format!("{item}[]")
                }
            }
            "object" => object_type(obj),
            _ => "unknown".to_string(),
        })
        .collect();
    parts.join(" | ")
}

fn object_type(obj: &Map<String, Value>) -> String {
    let required: Vec<&str> = obj
        .get("required")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut fields = Vec::new();
    if let Some(props) = obj.get("properties").and_then(Value::as_object) {
        for (k, v) in props {
            let opt = if required.contains(&k.as_str()) {
                ""
            } else {
                "?"
            };
            fields.push(format!("{}{opt}: {}", prop_key(k), schema_to_ts(v)));
        }
    }
    match obj.get("additionalProperties") {
        Some(Value::Object(_)) => {
            let v = schema_to_ts(&obj["additionalProperties"]);
            if fields.is_empty() {
                return format!("Record<string, {v}>");
            }
            fields.push(format!("[key: string]: {v}"));
        }
        Some(Value::Bool(true)) if fields.is_empty() => return "Record<string, unknown>".into(),
        _ => {}
    }
    if fields.is_empty() {
        return "Record<string, unknown>".into();
    }
    format!("{{ {} }}", fields.join("; "))
}

struct Param {
    name: String,
    ts_name: String,
    ty: String,
    required: bool,
    wildcard: bool,
}

const RUNTIME: &str = r#"
/** Error thrown for any non-2xx response. Mirrors the server's error body. */
export class ApiError extends Error {
  constructor(
    public readonly status: number,
    /** Machine-readable code, e.g. `not_found`; `unknown` if the body wasn't an API error. */
    public readonly code: string,
    message: string,
    public readonly details?: unknown,
  ) {
    super(message);
    this.name = "ApiError";
  }
}

export interface ClientOptions {
  /** Base URL of the service, e.g. `https://api.example.com`. */
  baseUrl: string;
  /** Bearer token, or a function returning one (called per request). */
  token?: string | (() => string | undefined | Promise<string | undefined>);
  /** Extra headers sent with every request. */
  headers?: Record<string, string>;
  /** Custom `fetch` (defaults to the global one). */
  fetch?: typeof fetch;
}

type Query = Record<string, unknown>;

export class ShacoreClient {
  private readonly baseUrl: string;
  private readonly opts: ClientOptions;

  constructor(opts: ClientOptions) {
    this.opts = opts;
    this.baseUrl = opts.baseUrl.replace(/\/+$/, "");
  }

  private async request(
    method: string,
    path: string,
    init: { query?: Query; body?: unknown; form?: FormData } = {},
  ): Promise<Response> {
    const url = new URL(this.baseUrl + path);
    for (const [k, v] of Object.entries(init.query ?? {})) {
      if (v === undefined || v === null) continue;
      if (Array.isArray(v)) v.forEach((x) => url.searchParams.append(k, String(x)));
      else url.searchParams.append(k, String(v));
    }
    const headers: Record<string, string> = { ...(this.opts.headers ?? {}) };
    const token = typeof this.opts.token === "function" ? await this.opts.token() : this.opts.token;
    if (token) headers["Authorization"] = `Bearer ${token}`;
    let body: string | FormData | undefined;
    if (init.form !== undefined) {
      body = init.form; // fetch sets the multipart boundary itself
    } else if (init.body !== undefined) {
      headers["Content-Type"] = "application/json";
      body = JSON.stringify(init.body);
    }
    const res = await (this.opts.fetch ?? fetch)(url.toString(), { method, headers, body });
    if (!res.ok) throw await toApiError(res);
    return res;
  }

  private async json<T>(res: Response): Promise<T> {
    return (await res.json()) as T;
  }
"#;

const ERROR_HELPER: &str = r#"
async function toApiError(res: Response): Promise<ApiError> {
  const text = await res.text();
  try {
    const b = JSON.parse(text);
    if (b && typeof b.code === "string" && typeof b.message === "string") {
      return new ApiError(res.status, b.code, b.message, b.details ?? undefined);
    }
  } catch {
    // not JSON
  }
  return new ApiError(res.status, "unknown", text || res.statusText);
}

/** Percent-encode each `/`-separated segment, keeping the slashes. */
function encodeWildcard(v: unknown): string {
  return String(v).split("/").map(encodeURIComponent).join("/");
}
"#;

/// Generate the TypeScript client for `spec`.
///
/// # Errors
///
/// Fails if `spec` is not an OpenAPI document with a `paths` object.
pub fn generate(spec: &Value) -> Result<String> {
    let Some(paths) = spec.get("paths").and_then(Value::as_object) else {
        bail!("not an OpenAPI document: missing `paths`");
    };
    let title = spec["info"]["title"].as_str().unwrap_or("service");
    let version = spec["info"]["version"].as_str().unwrap_or("0.0.0");

    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated by `shacore sdk` from the OpenAPI spec of {title} v{version}.\n// Do not edit by hand: regenerate instead.\n"
    );

    // --- types ----------------------------------------------------------
    if let Some(schemas) = spec["components"]["schemas"].as_object() {
        for (name, schema) in schemas {
            if let Some(d) = schema.get("description").and_then(Value::as_str) {
                out.push_str(&jsdoc(d, ""));
            }
            let _ = writeln!(
                out,
                "export type {} = {};\n",
                ident(name),
                schema_to_ts(schema)
            );
        }
    }

    out.push_str(RUNTIME);

    // --- operations -----------------------------------------------------
    const METHODS: [&str; 7] = ["get", "post", "put", "patch", "delete", "head", "options"];
    let mut seen_names: Vec<String> = Vec::new();
    for (path, item) in paths {
        let Some(item) = item.as_object() else {
            continue;
        };
        for method in METHODS {
            let Some(op) = item.get(method).and_then(Value::as_object) else {
                continue;
            };

            let base = op
                .get("operationId")
                .and_then(Value::as_str)
                .map(camel)
                .unwrap_or_else(|| camel(&format!("{method}_{path}")));
            let mut name = ident(&base);
            while seen_names.contains(&name) {
                name.push('_');
            }
            seen_names.push(name.clone());

            // parameters
            let mut path_params: Vec<Param> = Vec::new();
            let mut query_params: Vec<Param> = Vec::new();
            for p in op
                .get("parameters")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let pname = p["name"].as_str().unwrap_or("param").to_string();
                let param = Param {
                    ts_name: ident(&camel(&pname)),
                    ty: schema_to_ts(&p["schema"]),
                    required: p["required"].as_bool().unwrap_or(false),
                    wildcard: p["x-shacore-wildcard"].as_bool().unwrap_or(false),
                    name: pname,
                };
                match p["in"].as_str() {
                    Some("path") => path_params.push(param),
                    Some("query") => query_params.push(param),
                    _ => {}
                }
            }
            let req_content = op.get("requestBody").map(|b| &b["content"]);
            let body_ty = req_content
                .and_then(|c| c.get("application/json"))
                .map(|j| schema_to_ts(&j["schema"]));
            let is_form = req_content.is_some_and(|c| c.get("multipart/form-data").is_some());

            // signature
            let mut args: Vec<String> = Vec::new();
            for p in &path_params {
                args.push(format!("{}: {}", p.ts_name, p.ty));
            }
            if let Some(b) = &body_ty {
                args.push(format!("body: {b}"));
            } else if is_form {
                args.push("form: FormData".to_string());
            }
            let query_ty = if query_params.is_empty() {
                None
            } else {
                let fields: Vec<String> = query_params
                    .iter()
                    .map(|p| {
                        format!(
                            "{}{}: {}",
                            prop_key(&p.name),
                            if p.required { "" } else { "?" },
                            p.ty
                        )
                    })
                    .collect();
                Some(format!("{{ {} }}", fields.join("; ")))
            };
            if let Some(q) = &query_ty {
                let all_optional = query_params.iter().all(|p| !p.required);
                args.push(format!("query{}: {q}", if all_optional { "?" } else { "" }));
            }

            // response
            let ok = ["200", "201", "202", "203"]
                .iter()
                .find_map(|c| op["responses"].get(*c))
                .or_else(|| {
                    op["responses"]
                        .as_object()
                        .and_then(|r| r.iter().find(|(k, _)| k.starts_with('2')).map(|(_, v)| v))
                });
            let raw = op
                .get("x-shacore-raw")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (ret, tail) = match ok {
                Some(r) if r["content"]["application/json"].is_object() => {
                    let t = schema_to_ts(&r["content"]["application/json"]["schema"]);
                    (t.clone(), format!("return this.json<{t}>(res);"))
                }
                Some(r) if r["content"]["text/plain"].is_object() => {
                    ("string".to_string(), "return res.text();".to_string())
                }
                _ if raw => ("Response".to_string(), "return res;".to_string()),
                _ => ("void".to_string(), "void res;".to_string()),
            };

            // path template
            let mut url_expr = String::new();
            let mut rest = path.as_str();
            while let Some(i) = rest.find('{') {
                let Some(j) = rest[i..].find('}') else { break };
                url_expr.push_str(&rest[..i].replace('`', "\\`"));
                let pname = &rest[i + 1..i + j];
                let p = path_params.iter().find(|p| p.name == pname);
                match p {
                    Some(p) if p.wildcard => {
                        let _ = write!(url_expr, "${{encodeWildcard({})}}", p.ts_name);
                    }
                    Some(p) => {
                        let _ = write!(url_expr, "${{encodeURIComponent(String({}))}}", p.ts_name);
                    }
                    None => url_expr.push_str(&rest[i..=i + j]),
                }
                rest = &rest[i + j + 1..];
            }
            url_expr.push_str(&rest.replace('`', "\\`"));

            // docs
            let mut doc = String::new();
            if let Some(s) = op.get("summary").and_then(Value::as_str) {
                doc.push_str(s);
                doc.push('\n');
            }
            if let Some(d) = op.get("description").and_then(Value::as_str) {
                if !doc.is_empty() {
                    doc.push('\n');
                }
                doc.push_str(d);
                doc.push('\n');
            }
            if !doc.is_empty() {
                doc.push('\n');
            }
            let needs_auth = op.get("security").is_some();
            let _ = write!(
                doc,
                "`{} {}`{}",
                method.to_uppercase(),
                path,
                if needs_auth {
                    " — requires a bearer token"
                } else {
                    ""
                }
            );
            out.push('\n');
            out.push_str(&jsdoc(&doc, "  "));

            let call_opts = {
                let mut parts = Vec::new();
                if query_ty.is_some() {
                    parts.push("query");
                }
                if body_ty.is_some() {
                    parts.push("body");
                }
                if is_form {
                    parts.push("form");
                }
                if parts.is_empty() {
                    String::new()
                } else {
                    format!(", {{ {} }}", parts.join(", "))
                }
            };
            let _ = writeln!(
                out,
                "  async {name}({}): Promise<{ret}> {{",
                args.join(", ")
            );
            let _ = writeln!(
                out,
                "    const res = await this.request(\"{}\", `{url_expr}`{call_opts});",
                method.to_uppercase()
            );
            let _ = writeln!(out, "    {tail}");
            let _ = writeln!(out, "  }}");
        }
    }
    out.push_str("}\n");
    out.push_str(ERROR_HELPER);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn converts_common_schemas() {
        assert_eq!(schema_to_ts(&json!({"type":"integer"})), "number");
        assert_eq!(
            schema_to_ts(&json!({"$ref":"#/components/schemas/Widget"})),
            "Widget"
        );
        assert_eq!(
            schema_to_ts(&json!({"type":"array","items":{"type":"string"}})),
            "string[]"
        );
        assert_eq!(
            schema_to_ts(&json!({"type":"string","nullable":true})),
            "string | null"
        );
        assert_eq!(
            schema_to_ts(&json!({"type":["string","null"]})),
            "string | null"
        );
        assert_eq!(schema_to_ts(&json!({"enum":["a","b"]})), "\"a\" | \"b\"");
        assert_eq!(schema_to_ts(&json!({})), "unknown");
        assert_eq!(
            schema_to_ts(
                &json!({"type":"object","required":["a"],"properties":{"a":{"type":"string"},"b-c":{"type":"boolean"}}})
            ),
            "{ a: string; \"b-c\"?: boolean }"
        );
        assert_eq!(
            schema_to_ts(
                &json!({"type":"array","items":{"anyOf":[{"type":"string"},{"type":"integer"}]}})
            ),
            "(string | number)[]"
        );
    }

    #[test]
    fn generates_methods_with_params_body_and_auth() {
        let spec = json!({
            "openapi": "3.0.3",
            "info": {"title": "demo", "version": "1.2.3"},
            "paths": {
                "/widgets/{id}": {"get": {
                    "operationId": "get_widget",
                    "summary": "Fetch one.",
                    "parameters": [{"name":"id","in":"path","required":true,"schema":{"type":"integer"}}],
                    "security": [{"bearerAuth": []}],
                    "responses": {"200": {"content": {"application/json": {"schema": {"$ref":"#/components/schemas/Widget"}}}}}
                }},
                "/widgets": {"post": {
                    "operationId": "create_widget",
                    "requestBody": {"content": {"application/json": {"schema": {"$ref":"#/components/schemas/NewWidget"}}}},
                    "responses": {"200": {"content": {"application/json": {"schema": {"$ref":"#/components/schemas/Widget"}}}}}
                }, "get": {
                    "operationId": "list_widgets",
                    "parameters": [{"name":"limit","in":"query","required":false,"schema":{"type":"integer"}}],
                    "responses": {"200": {"content": {"application/json": {"schema": {"type":"array","items":{"$ref":"#/components/schemas/Widget"}}}}}}
                }},
                "/files/{key}": {"get": {
                    "operationId": "download",
                    "x-shacore-raw": true,
                    "parameters": [{"name":"key","in":"path","required":true,"x-shacore-wildcard":true,"schema":{"type":"string"}}],
                    "responses": {"200": {"description": "ok"}}
                }},
                "/ping": {"get": {"operationId": "ping", "responses": {"200": {"description":"ok"}}}}
            },
            "components": {"schemas": {
                "Widget": {"type":"object","required":["id"],"properties":{"id":{"type":"integer"}}},
                "NewWidget": {"type":"object","required":["name"],"properties":{"name":{"type":"string"}}}
            }}
        });
        let ts = generate(&spec).unwrap();
        assert!(ts.contains("export type Widget = { id: number };"), "{ts}");
        assert!(
            ts.contains("async getWidget(id: number): Promise<Widget>"),
            "{ts}"
        );
        assert!(ts.contains("encodeURIComponent(String(id))"));
        assert!(ts.contains("requires a bearer token"));
        assert!(ts.contains("async createWidget(body: NewWidget): Promise<Widget>"));
        assert!(ts.contains("async listWidgets(query?: { limit?: number }): Promise<Widget[]>"));
        assert!(ts.contains("async download(key: string): Promise<Response>"));
        assert!(ts.contains("encodeWildcard(key)"));
        assert!(ts.contains("async ping(): Promise<void>"));
    }

    #[test]
    fn rejects_non_openapi_input() {
        assert!(generate(&json!({"hello": 1})).is_err());
    }

    #[test]
    fn names_are_safe_identifiers() {
        assert_eq!(camel("get_widget_by-id"), "getWidgetById");
        assert_eq!(ident("class"), "class_");
        assert_eq!(ident("1abc"), "_1abc");
        assert_eq!(ident("a.b"), "a_b");
    }
}
