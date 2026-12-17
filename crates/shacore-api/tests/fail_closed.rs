//! With a private route but no `#[shacore::auth]` function, building the
//! router must refuse (fail closed) instead of serving the route openly.

use shacore::prelude::Context;

#[shacore::api(method = GET, path = "/orders")]
async fn orders() -> &'static str {
    "orders"
}

#[shacore::api(method = GET, path = "/health-ish", public)]
async fn open() -> &'static str {
    "ok"
}

#[test]
fn building_without_an_auth_function_panics_and_names_the_route() {
    let err = std::panic::catch_unwind(|| shacore::api::router::build(Context::new("t")))
        .expect_err("must refuse to build");
    let msg = err
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| err.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap();
    assert!(msg.contains("GET /orders"), "{msg}");
    assert!(
        !msg.contains("/health-ish"),
        "public routes are not listed: {msg}"
    );
    assert!(msg.contains("#[shacore::auth]"), "{msg}");
}
