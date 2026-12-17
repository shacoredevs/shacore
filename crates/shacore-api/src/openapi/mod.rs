//! OpenAPI 3.0 spec generation, fed by the same [`RouteMeta`](crate::router::RouteMeta) registry
//! [`crate::router::build`] consumes.
//!
//! # What the spec contains
//!
//! For every `#[shacore::api]`, taken from the handler's *signature*
//! at compile time:
//!
//! - **Path parameters** from the route pattern (`:id`, `*key`), typed from
//!   a `Path<T>` extractor when there is one.
//! - **Query parameters** from a `Query<T>` extractor (one parameter per
//!   field of `T`).
//! - **Request body** from a `Json<T>` extractor.
//! - **Response** from the return type (`Json<T>`, `Result<Json<T>, _>`,
//!   `String`/`&str`, `()`/`StatusCode`), with the success status from
//!   `status = ...` on the attribute (default 200).
//! - **Security**: `AuthData<_>` makes the operation require the
//!   `bearerAuth` scheme; `Option<AuthData<_>>` makes it optional.
//! - **Errors**: fallible handlers and routes with inputs/auth document the
//!   `ApiError` JSON body, plus `400`/`401` where they can occur.
//! - **Summary / description** from the handler's doc comment.
//! - **Tags** from the enclosing `#[shacore::service]`, if any.
//!
//! # Schemas need `JsonSchema`
//!
//! Field-level schemas come from [`schemars`]: derive `JsonSchema` on a
//! type used in `Json`/`Query`/`Path` and it appears under
//! `components.schemas`. A type *without* the derive degrades to a bare
//! `{"type": "object"}` instead of failing to compile, so adopting this is
//! incremental. Validation rules from `garde` are not inferred; mirror the
//! important ones with `#[schemars(length(min = 1))]` and friends.

use std::collections::BTreeMap;
use std::marker::PhantomData;

use schemars::generate::SchemaSettings;
use schemars::{Schema, SchemaGenerator};
use serde_json::{json, Map, Value};

use crate::router::RouteMeta;

/// Produces the schema for one Rust type; emitted by `#[shacore::api]`.
pub type SchemaFn = fn(&mut SchemaGenerator) -> Schema;

/// Whether (and how) an operation needs authentication.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthDoc {
    /// No `AuthData` extractor.
    None,
    /// `AuthData<_>`: requests without valid credentials get `401`.
    Required,
    /// `Option<AuthData<_>>`: works with or without credentials.
    Optional,
}

/// The `Path<T>` extractor, if the handler has one.
#[derive(Clone, Copy)]
pub enum PathDoc {
    /// No `Path` extractor: parameters are documented as strings.
    None,
    /// `Path<T>` where `T` is a scalar (single parameter) or a struct.
    Single(SchemaFn),
    /// `Path<(A, B, ..)>`: one type per parameter, in route order.
    Tuple(&'static [SchemaFn]),
}

/// What the handler returns.
#[derive(Clone, Copy)]
pub enum ResponseDoc {
    /// `Json<T>`, possibly inside `Result` or a tuple.
    Json(SchemaFn),
    /// `String` / `&str`: `text/plain`.
    Text,
    /// `()` or `StatusCode`: no body.
    Empty,
    /// Anything else (`impl IntoResponse`, streams, bytes): shape unknown.
    /// Marked `x-shacore-raw` so the SDK hands back the raw response.
    Raw,
}

/// Everything the macro could learn about a handler from its signature.
#[derive(Clone, Copy)]
pub struct OperationDoc {
    /// The handler's function name, used as the `operationId`.
    pub operation_id: &'static str,
    /// The handler's doc comment (first paragraph = summary).
    pub docs: &'static str,
    /// `Path<..>` extractor.
    pub path: PathDoc,
    /// `Query<T>` extractor.
    pub query: Option<SchemaFn>,
    /// `Json<T>` request body.
    pub body: Option<SchemaFn>,
    /// A `Multipart` extractor: the body is `multipart/form-data`.
    pub multipart: bool,
    /// Return type.
    pub response: ResponseDoc,
    /// Success status code.
    pub status: u16,
    /// Whether the handler returns `Result<_, _>`.
    pub fallible: bool,
    /// Whether the operation needs authentication.
    pub auth: AuthDoc,
    /// Roles allowed to call it (empty: any authenticated caller, or anyone
    /// when `auth` is [`AuthDoc::None`]).
    pub roles: &'static [&'static str],
}

/// Registered by `#[shacore::service]`: routes defined in (or below)
/// `module` are tagged with `name`.
pub struct ServiceMeta {
    /// `module_path!()` of the annotated module.
    pub module: &'static str,
    /// The service name.
    pub name: &'static str,
}

inventory::collect!(ServiceMeta);

/// Autoref-specialisation probe behind `#[shacore::api]`: uses the
/// real `JsonSchema` when the type has one, otherwise a bare object. Not
/// public API.
#[doc(hidden)]
pub mod __private {
    use super::*;

    pub struct Probe<T>(PhantomData<T>);

    impl<T> Probe<T> {
        pub const fn new() -> Self {
            Probe(PhantomData)
        }
    }

    impl<T> Default for Probe<T> {
        fn default() -> Self {
            Self::new()
        }
    }

    pub trait HasSchema {
        fn schema_of(&self, g: &mut SchemaGenerator) -> Schema;
    }
    impl<T: schemars::JsonSchema> HasSchema for Probe<T> {
        fn schema_of(&self, g: &mut SchemaGenerator) -> Schema {
            g.subschema_for::<T>()
        }
    }

    pub trait NoSchema {
        fn schema_of(&self, g: &mut SchemaGenerator) -> Schema;
    }
    impl<T> NoSchema for &Probe<T> {
        fn schema_of(&self, _g: &mut SchemaGenerator) -> Schema {
            Schema::try_from(json!({ "type": "object" })).expect("static schema")
        }
    }
}

/// The JSON body every [`ApiError`](crate::error::ApiError) serialises to.
fn error_schema() -> Value {
    json!({
        "type": "object",
        "required": ["code", "message"],
        "properties": {
            "code": { "type": "string", "description": "Machine-readable error code, e.g. `not_found`." },
            "message": { "type": "string" },
            "details": { "description": "Optional structured detail, e.g. per-field validation errors." }
        }
    })
}

const ERROR_REF: &str = "#/components/schemas/ApiErrorBody";

/// Parameter names in a route pattern, in order (`:id` and `*key`).
fn path_param_names(path: &str) -> Vec<&str> {
    path.split('/')
        .filter_map(|seg| seg.strip_prefix(':').or_else(|| seg.strip_prefix('*')))
        .collect()
}

/// Axum pattern -> OpenAPI template: `/a/:id/*rest` -> `/a/{id}/{rest}`.
fn openapi_path(path: &str) -> String {
    path.split('/')
        .map(
            |seg| match seg.strip_prefix(':').or_else(|| seg.strip_prefix('*')) {
                Some(name) => format!("{{{name}}}"),
                None => seg.to_string(),
            },
        )
        .collect::<Vec<_>>()
        .join("/")
}

/// Split a doc comment into (summary, description).
fn split_docs(docs: &str) -> (String, String) {
    let docs = docs.trim();
    // A doc comment that opens with a heading (`# Errors`) has no summary.
    if docs.starts_with('#') {
        return (String::new(), docs.to_string());
    }
    match docs.split_once("\n\n") {
        Some((a, b)) => (
            a.replace('\n', " ").trim().to_string(),
            b.trim().to_string(),
        ),
        None => (docs.replace('\n', " "), String::new()),
    }
}

fn to_value(s: Schema) -> Value {
    let mut v = serde_json::to_value(s).unwrap_or_else(|_| json!({}));
    fix_schema(&mut v);
    v
}

/// OpenAPI 3.0 has no boolean schemas, but JSON Schema (and schemars, for
/// e.g. `serde_json::Value`) does: `true` means "anything", `false` "nothing".
/// Rewrite them to `{}` / `{"not": {}}` wherever a schema is expected.
fn fix_schema(v: &mut Value) {
    match v {
        Value::Bool(true) => *v = json!({}),
        Value::Bool(false) => *v = json!({ "not": {} }),
        Value::Object(o) => {
            // OpenAPI 3.0 has no `type: [X, "null"]`; it spells that
            // `type: X` + `nullable: true`. (schemars only applies its own
            // conversion to whole documents, not to the sub-schemas we pull.)
            if let Some(Value::Array(types)) = o.get("type") {
                let non_null: Vec<Value> = types.iter().filter(|t| *t != "null").cloned().collect();
                if non_null.len() != types.len() && non_null.len() == 1 {
                    o.insert("type".into(), non_null[0].clone());
                    o.insert("nullable".into(), json!(true));
                }
            }
            for key in ["items", "not"] {
                if let Some(x) = o.get_mut(key) {
                    fix_schema(x);
                }
            }
            for key in ["properties", "patternProperties"] {
                if let Some(Value::Object(m)) = o.get_mut(key) {
                    m.values_mut().for_each(fix_schema);
                }
            }
            for key in ["allOf", "anyOf", "oneOf"] {
                if let Some(Value::Array(a)) = o.get_mut(key) {
                    a.iter_mut().for_each(fix_schema);
                }
            }
            // `additionalProperties: true/false` IS valid in 3.0; only fix
            // the schema form.
            if let Some(x @ Value::Object(_)) = o.get_mut("additionalProperties") {
                fix_schema(x);
            }
        }
        _ => {}
    }
}

/// The tag for a route: the service whose module is the closest enclosing
/// module of the route.
fn service_for(module: &str, services: &[&ServiceMeta]) -> Option<&'static str> {
    services
        .iter()
        .filter(|s| module == s.module || module.starts_with(&format!("{}::", s.module)))
        .max_by_key(|s| s.module.len())
        .map(|s| s.name)
}

/// Assemble an OpenAPI 3.0 document describing every registered route.
///
/// Title comes from `SHACORE_SERVICE_NAME` (default `shacore-service`) and
/// version from `SHACORE_API_VERSION` (default `0.1.0`). Output is
/// deterministic: routes are sorted by path then method.
pub fn build_spec() -> Value {
    let title = std::env::var("SHACORE_SERVICE_NAME").unwrap_or_else(|_| "shacore-service".into());
    let version = std::env::var("SHACORE_API_VERSION").unwrap_or_else(|_| "0.1.0".into());
    build_spec_for(&title, &version)
}

/// [`build_spec`] with an explicit title and version.
pub fn build_spec_for(title: &str, version: &str) -> Value {
    let mut generator = SchemaSettings::openapi3().into_generator();
    let mut inline = SchemaSettings::openapi3()
        .with(|s| s.inline_subschemas = true)
        .into_generator();

    let services: Vec<&ServiceMeta> = inventory::iter::<ServiceMeta>.into_iter().collect();
    let mut routes: Vec<&RouteMeta> = inventory::iter::<RouteMeta>.into_iter().collect();
    routes.sort_by_key(|r| (r.path, r.method));

    let mut paths: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    let mut tags: BTreeMap<&'static str, ()> = BTreeMap::new();
    let mut used_ids: BTreeMap<String, u32> = BTreeMap::new();
    let mut any_auth = false;
    let mut any_error = false;

    for route in routes {
        let doc = &route.doc;
        let names = path_param_names(route.path);
        let (summary, description) = split_docs(doc.docs);

        // --- parameters -------------------------------------------------
        let mut parameters: Vec<Value> = Vec::new();
        let string_schema = json!({ "type": "string" });
        let path_schemas: Vec<Value> = match doc.path {
            PathDoc::None => names.iter().map(|_| string_schema.clone()).collect(),
            PathDoc::Tuple(fns) => names
                .iter()
                .enumerate()
                .map(|(i, _)| match fns.get(i) {
                    Some(f) => to_value(f(&mut generator)),
                    None => string_schema.clone(),
                })
                .collect(),
            PathDoc::Single(f) => {
                let whole = to_value(f(&mut inline));
                names
                    .iter()
                    .map(|n| {
                        whole
                            .get("properties")
                            .and_then(|p| p.get(*n))
                            .cloned()
                            .unwrap_or_else(|| {
                                if names.len() == 1 && whole.get("properties").is_none() {
                                    to_value(f(&mut generator))
                                } else {
                                    string_schema.clone()
                                }
                            })
                    })
                    .collect()
            }
        };
        let wildcards: Vec<&str> = route
            .path
            .split('/')
            .filter_map(|s| s.strip_prefix('*'))
            .collect();
        for (name, schema) in names.iter().zip(path_schemas) {
            let mut param =
                json!({ "name": name, "in": "path", "required": true, "schema": schema });
            if wildcards.contains(name) {
                // The value may contain `/`; SDKs must not escape it.
                param["x-shacore-wildcard"] = json!(true);
            }
            parameters.push(param);
        }
        if let Some(q) = doc.query {
            let whole = to_value(q(&mut inline));
            let required: Vec<&str> = whole
                .get("required")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            if let Some(props) = whole.get("properties").and_then(Value::as_object) {
                for (name, schema) in props {
                    parameters.push(json!({
                        "name": name,
                        "in": "query",
                        "required": required.contains(&name.as_str()),
                        "schema": schema,
                    }));
                }
            }
        }

        // --- responses --------------------------------------------------
        let mut responses = Map::new();
        let status = doc.status.to_string();
        match doc.response {
            ResponseDoc::Json(f) => {
                responses.insert(
                    status.clone(),
                    json!({
                        "description": "Success",
                        "content": { "application/json": { "schema": to_value(f(&mut generator)) } }
                    }),
                );
            }
            ResponseDoc::Text => {
                responses.insert(
                    status.clone(),
                    json!({
                        "description": "Success",
                        "content": { "text/plain": { "schema": { "type": "string" } } }
                    }),
                );
            }
            ResponseDoc::Empty => {
                responses.insert(status.clone(), json!({ "description": "Success" }));
            }
            ResponseDoc::Raw => {
                responses.insert(status.clone(), json!({ "description": "Success" }));
            }
        }
        let has_input = !parameters.is_empty() || doc.body.is_some() || doc.multipart;
        let err = json!({
            "description": "Error",
            "content": { "application/json": { "schema": { "$ref": ERROR_REF } } }
        });
        if doc.auth == AuthDoc::Required {
            responses.insert("401".into(), err.clone());
            any_auth = true;
        }
        if doc.auth != AuthDoc::None {
            any_auth = true;
        }
        if !doc.roles.is_empty() {
            responses.insert("403".into(), err.clone());
        }
        if has_input && doc.fallible {
            responses.insert("400".into(), err.clone());
        }
        if doc.fallible || doc.auth == AuthDoc::Required {
            responses.insert("default".into(), err);
            any_error = true;
        }

        // --- operation --------------------------------------------------
        let id_count = used_ids.entry(doc.operation_id.to_string()).or_insert(0);
        *id_count += 1;
        let operation_id = if *id_count == 1 {
            doc.operation_id.to_string()
        } else {
            format!("{}_{}", doc.operation_id, id_count)
        };

        let mut op = Map::new();
        op.insert("operationId".into(), json!(operation_id));
        if !doc.roles.is_empty() {
            op.insert("x-shacore-roles".into(), json!(doc.roles));
        }
        if !summary.is_empty() {
            op.insert("summary".into(), json!(summary));
        }
        if !description.is_empty() {
            op.insert("description".into(), json!(description));
        }
        if let Some(tag) = service_for(route.module, &services) {
            op.insert("tags".into(), json!([tag]));
            tags.insert(tag, ());
        }
        if !parameters.is_empty() {
            op.insert("parameters".into(), Value::Array(parameters));
        }
        if doc.multipart && doc.body.is_none() {
            op.insert(
                "requestBody".into(),
                json!({
                    "required": true,
                    "content": { "multipart/form-data": { "schema": { "type": "object" } } }
                }),
            );
        }
        if let Some(b) = doc.body {
            op.insert(
                "requestBody".into(),
                json!({
                    "required": true,
                    "content": { "application/json": { "schema": to_value(b(&mut generator)) } }
                }),
            );
        }
        match doc.auth {
            AuthDoc::Required => {
                op.insert("security".into(), json!([{ "bearerAuth": [] }]));
            }
            AuthDoc::Optional => {
                op.insert("security".into(), json!([{ "bearerAuth": [] }, {}]));
            }
            AuthDoc::None => {}
        }
        if matches!(doc.response, ResponseDoc::Raw) {
            op.insert("x-shacore-raw".into(), json!(true));
        }
        op.insert("responses".into(), Value::Object(responses));

        paths
            .entry(openapi_path(route.path))
            .or_default()
            .insert(route.method.to_lowercase(), Value::Object(op));
    }

    // --- components -----------------------------------------------------
    let mut schemas = generator.take_definitions(true);
    schemas.values_mut().for_each(fix_schema);
    if any_error {
        schemas.insert("ApiErrorBody".into(), error_schema());
    }
    let mut components = Map::new();
    if !schemas.is_empty() {
        components.insert("schemas".into(), Value::Object(schemas));
    }
    if any_auth {
        components.insert(
            "securitySchemes".into(),
            json!({ "bearerAuth": { "type": "http", "scheme": "bearer", "bearerFormat": "JWT" } }),
        );
    }

    let mut spec = Map::new();
    spec.insert("openapi".into(), json!("3.0.3"));
    spec.insert("info".into(), json!({ "title": title, "version": version }));
    if !tags.is_empty() {
        spec.insert(
            "tags".into(),
            Value::Array(tags.keys().map(|t| json!({ "name": t })).collect()),
        );
    }
    spec.insert(
        "paths".into(),
        Value::Object(
            paths
                .into_iter()
                .map(|(k, v)| (k, Value::Object(v)))
                .collect(),
        ),
    );
    if !components.is_empty() {
        spec.insert("components".into(), Value::Object(components));
    }
    Value::Object(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_is_always_valid_even_with_zero_registered_routes() {
        let spec = build_spec();
        assert_eq!(spec["openapi"], "3.0.3");
        assert!(spec["paths"].is_object());
        assert!(spec["info"]["title"].is_string());
    }

    #[test]
    fn boolean_schemas_are_rewritten_for_openapi_30() {
        let mut v = json!({
            "properties": { "any": true, "never": false },
            "items": true,
            "additionalProperties": true,
            "anyOf": [true, { "type": "string" }]
        });
        fix_schema(&mut v);
        assert_eq!(v["properties"]["any"], json!({}));
        assert_eq!(v["properties"]["never"], json!({ "not": {} }));
        assert_eq!(v["items"], json!({}));
        assert_eq!(v["additionalProperties"], json!(true)); // valid as-is
        assert_eq!(v["anyOf"][0], json!({}));

        let mut n = json!({ "type": ["integer", "null"], "minimum": 0 });
        fix_schema(&mut n);
        assert_eq!(
            n,
            json!({ "type": "integer", "nullable": true, "minimum": 0 })
        );
    }

    #[test]
    fn path_templates() {
        assert_eq!(openapi_path("/a/:id/b/*rest"), "/a/{id}/b/{rest}");
        assert_eq!(path_param_names("/a/:id/b/*rest"), vec!["id", "rest"]);
        assert!(path_param_names("/plain").is_empty());
    }

    #[test]
    fn docs_split_into_summary_and_description() {
        assert_eq!(split_docs("One line."), ("One line.".into(), String::new()));
        let (s, d) = split_docs("Wrapped\nsummary.\n\nLonger text.");
        assert_eq!(s, "Wrapped summary.");
        assert_eq!(d, "Longer text.");
        let (s, d) = split_docs("# Errors\n\n- x");
        assert!(s.is_empty() && d.starts_with("# Errors"));
    }

    #[test]
    fn nearest_enclosing_service_wins() {
        let outer = ServiceMeta {
            module: "app::billing",
            name: "billing",
        };
        let inner = ServiceMeta {
            module: "app::billing::invoices",
            name: "invoices",
        };
        let other = ServiceMeta {
            module: "app::bill",
            name: "bill",
        };
        let all = [&outer, &inner, &other];
        assert_eq!(
            service_for("app::billing::invoices::x", &all),
            Some("invoices")
        );
        assert_eq!(service_for("app::billing", &all), Some("billing"));
        // `app::billing_extra` must not match `app::billing`.
        assert_eq!(service_for("app::billing_extra", &all), None);
        assert_eq!(service_for("app::other", &all), None);
    }

    #[test]
    fn types_without_json_schema_degrade_to_object() {
        use __private::{HasSchema as _, NoSchema as _, Probe};
        struct Plain;
        let mut g = SchemaSettings::openapi3().into_generator();
        #[allow(clippy::needless_borrow)]
        let v = to_value((&Probe::<Plain>::new()).schema_of(&mut g));
        assert_eq!(v["type"], "object");
        #[allow(clippy::needless_borrow)] // the borrow is what selects the impl
        let v = to_value((&Probe::<u32>::new()).schema_of(&mut g));
        assert_eq!(v["type"], "integer");
    }
}
