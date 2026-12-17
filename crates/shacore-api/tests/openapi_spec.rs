//! The OpenAPI document produced from REAL `#[shacore::api]` and
//! `#[shacore::service]` expansions: parameters, bodies, responses,
//! auth, tags and schema fallbacks are all derived from handler signatures.

use serde_json::Value;
use shacore::api::axum::extract::{Path, Query};
use shacore::api::axum::Json;
use shacore::api::error::ApiError;
use shacore::api::schemars::JsonSchema;

#[derive(serde::Deserialize, JsonSchema)]
#[schemars(crate = "shacore::api::schemars")]
struct NewThing {
    #[schemars(length(min = 1, max = 20))]
    name: String,
}

#[derive(serde::Serialize, JsonSchema)]
#[schemars(crate = "shacore::api::schemars")]
struct Thing {
    id: u64,
    name: String,
    note: Option<String>,
}

#[derive(serde::Deserialize, JsonSchema)]
#[schemars(crate = "shacore::api::schemars")]
struct ListQuery {
    #[allow(dead_code)]
    limit: Option<u32>,
    #[allow(dead_code)]
    owner: String,
}

/// Not `JsonSchema`: must degrade to a plain object, not fail to compile.
#[derive(serde::Serialize)]
struct Opaque {
    x: u8,
}

#[derive(Clone)]
struct User;

#[shacore::auth]
async fn authenticate(_h: shacore::api::axum::http::HeaderMap) -> Result<User, ApiError> {
    Ok(User)
}

#[shacore::service(name = "things")]
mod things {
    use super::*;

    /// Create a thing.
    ///
    /// Longer description here.
    #[shacore::api(method = POST, path = "/things", status = 201, public)]
    pub async fn create_thing(Json(b): Json<NewThing>) -> Result<Json<Thing>, ApiError> {
        Ok(Json(Thing {
            id: 1,
            name: b.name,
            note: None,
        }))
    }

    /// List things.
    #[shacore::api(method = GET, path = "/things", public)]
    pub async fn list_things(Query(_q): Query<ListQuery>) -> Json<Vec<Thing>> {
        Json(vec![])
    }

    /// Fetch one.
    #[shacore::api(method = GET, path = "/things/:id", public)]
    pub async fn get_thing(Path(_id): Path<u64>) -> Result<Json<Thing>, ApiError> {
        Err(ApiError::not_found("nope"))
    }

    pub mod nested {
        use super::*;

        #[shacore::api(method = GET, path = "/things/:id/parts/:part", public)]
        pub async fn get_part(
            Path((_id, _part)): Path<(u64, String)>,
        ) -> Result<Json<Opaque>, ApiError> {
            Ok(Json(Opaque { x: 1 }))
        }
    }
}

#[shacore::api(method = GET, path = "/secret")]
async fn secret(shacore::api::auth::AuthData(_u): shacore::api::auth::AuthData<User>) -> String {
    "s".into()
}

#[shacore::api(method = GET, path = "/maybe", public)]
async fn maybe(_u: Option<shacore::api::auth::AuthData<User>>) -> &'static str {
    "m"
}

#[shacore::api(method = GET, path = "/files/*key", public)]
async fn files(Path(_k): Path<String>) -> impl shacore::api::axum::response::IntoResponse {
    "bytes"
}

#[shacore::api(method = DELETE, path = "/things/:id", public)]
async fn delete_thing(Path(_id): Path<u64>) -> shacore::api::axum::http::StatusCode {
    shacore::api::axum::http::StatusCode::NO_CONTENT
}

fn spec() -> Value {
    shacore::api::openapi::build_spec_for("test-svc", "9.9.9")
}

#[test]
fn info_and_determinism() {
    let a = spec();
    assert_eq!(a["info"]["title"], "test-svc");
    assert_eq!(a["info"]["version"], "9.9.9");
    assert_eq!(a, spec(), "output must be deterministic");
}

#[test]
fn body_response_docs_and_status() {
    let s = spec();
    let op = &s["paths"]["/things"]["post"];
    assert_eq!(op["operationId"], "create_thing");
    assert_eq!(op["summary"], "Create a thing.");
    assert_eq!(op["description"], "Longer description here.");
    assert_eq!(
        op["requestBody"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/NewThing"
    );
    assert_eq!(
        op["responses"]["201"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/Thing"
    );
    assert!(op["responses"].get("200").is_none());
    assert_eq!(
        op["responses"]["default"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/ApiErrorBody"
    );
}

#[test]
fn schemas_carry_constraints_and_nullability() {
    let s = spec();
    let new_thing = &s["components"]["schemas"]["NewThing"];
    assert_eq!(new_thing["properties"]["name"]["minLength"], 1);
    assert_eq!(new_thing["properties"]["name"]["maxLength"], 20);
    assert_eq!(new_thing["required"][0], "name");
    let thing = &s["components"]["schemas"]["Thing"];
    assert_eq!(thing["properties"]["note"]["nullable"], true);
    assert!(!thing["required"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v == "note"));
}

#[test]
fn query_params_flatten_with_required_flags() {
    let s = spec();
    let params = s["paths"]["/things"]["get"]["parameters"]
        .as_array()
        .unwrap();
    let find = |n: &str| params.iter().find(|p| p["name"] == n).unwrap();
    assert_eq!(find("owner")["in"], "query");
    assert_eq!(find("owner")["required"], true);
    assert_eq!(find("limit")["required"], false);
    // The list response is an array of Thing.
    assert_eq!(
        s["paths"]["/things"]["get"]["responses"]["200"]["content"]["application/json"]["schema"]
            ["items"]["$ref"],
        "#/components/schemas/Thing"
    );
}

#[test]
fn path_params_are_typed_and_templated() {
    let s = spec();
    let p = &s["paths"]["/things/{id}"]["get"]["parameters"][0];
    assert_eq!(
        (p["name"].as_str(), p["in"].as_str()),
        (Some("id"), Some("path"))
    );
    assert_eq!(p["schema"]["type"], "integer");
    // Tuple extractor: each parameter gets its own type.
    let ps = s["paths"]["/things/{id}/parts/{part}"]["get"]["parameters"]
        .as_array()
        .unwrap();
    assert_eq!(ps[0]["schema"]["type"], "integer");
    assert_eq!(ps[1]["schema"]["type"], "string");
}

#[test]
fn wildcard_param_is_flagged() {
    let s = spec();
    let p = &s["paths"]["/files/{key}"]["get"]["parameters"][0];
    assert_eq!(p["x-shacore-wildcard"], true);
    assert_eq!(s["paths"]["/files/{key}"]["get"]["x-shacore-raw"], true);
}

#[test]
fn auth_required_vs_optional_vs_none() {
    let s = spec();
    assert_eq!(
        s["paths"]["/secret"]["get"]["security"][0]["bearerAuth"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert!(s["paths"]["/secret"]["get"]["responses"]
        .get("401")
        .is_some());
    let maybe = s["paths"]["/maybe"]["get"]["security"].as_array().unwrap();
    assert_eq!(maybe.len(), 2, "optional auth allows anonymous: {maybe:?}");
    assert!(s["paths"]["/maybe"]["get"]["responses"]
        .get("401")
        .is_none());
    assert!(s["paths"]["/things"]["get"].get("security").is_none());
    assert_eq!(
        s["components"]["securitySchemes"]["bearerAuth"]["scheme"],
        "bearer"
    );
}

#[test]
fn service_tags_nested_routes_too() {
    let s = spec();
    assert_eq!(s["paths"]["/things"]["post"]["tags"][0], "things");
    assert_eq!(
        s["paths"]["/things/{id}/parts/{part}"]["get"]["tags"][0],
        "things"
    );
    assert!(s["paths"]["/secret"]["get"].get("tags").is_none());
    assert_eq!(s["tags"][0]["name"], "things");
}

#[test]
fn types_without_json_schema_degrade_and_other_return_kinds() {
    let s = spec();
    let schema = &s["paths"]["/things/{id}/parts/{part}"]["get"]["responses"]["200"]["content"]
        ["application/json"]["schema"];
    assert!(
        schema["type"] == "object" || schema.get("$ref").is_some(),
        "{schema}"
    );
    assert_eq!(
        s["paths"]["/maybe"]["get"]["responses"]["200"]["content"]["text/plain"]["schema"]["type"],
        "string"
    );
    let del = &s["paths"]["/things/{id}"]["delete"]["responses"]["200"];
    assert!(del.get("content").is_none());
}

/// With `SHACORE_SPEC_OUT=path`, writes the spec there so an external
/// OpenAPI validator can check it (see PRODUCTION.md). No-op otherwise.
#[test]
fn optionally_dump_spec_for_external_validation() {
    if let Ok(path) = std::env::var("SHACORE_SPEC_OUT") {
        std::fs::write(path, serde_json::to_string_pretty(&spec()).unwrap()).unwrap();
    }
}
