//! `ServiceClient` against a real local HTTP server (no external network).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use shacore::clients::ServiceClient;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A tiny keep-alive HTTP/1.1 server. `handler` maps the request line to a
/// full response. Returns the address plus counters of accepted connections
/// and of requests served.
async fn serve(handler: fn(&str) -> String) -> (String, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let conns = Arc::new(AtomicUsize::new(0));
    let reqs = Arc::new(AtomicUsize::new(0));
    let (c2, r2) = (conns.clone(), reqs.clone());
    tokio::spawn(async move {
        loop {
            let (mut sock, _) = listener.accept().await.unwrap();
            c2.fetch_add(1, Ordering::SeqCst);
            let r3 = r2.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 2048];
                loop {
                    let n = match sock.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => n,
                    };
                    buf.extend_from_slice(&chunk[..n]);
                    while let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&buf[..end]).to_string();
                        buf.drain(..end + 4);
                        r3.fetch_add(1, Ordering::SeqCst);
                        let line = head.lines().next().unwrap_or("").to_string();
                        if sock.write_all(handler(&line).as_bytes()).await.is_err() {
                            return;
                        }
                    }
                }
            });
        }
    });
    (format!("http://{addr}"), conns, reqs)
}

fn ok(line: &str) -> String {
    let body = format!("you asked: {line}");
    format!(
        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\ncontent-type: text/plain\r\n\r\n{body}",
        body.len()
    )
}

#[tokio::test]
async fn calls_a_configured_service() {
    static SVC: ServiceClient = ServiceClient::new("clients-it-basic");
    let (base, _, _) = serve(ok).await;
    std::env::set_var("SHACORE_SERVICE_CLIENTS_IT_BASIC_URL", format!("{base}/"));

    SVC.check().unwrap();
    let body = SVC
        .get("/invoices?limit=2")
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(body, "you asked: GET /invoices?limit=2 HTTP/1.1");
}

#[tokio::test]
async fn every_client_shares_one_connection_pool() {
    static A: ServiceClient = ServiceClient::new("clients-it-pool-a");
    static B: ServiceClient = ServiceClient::new("clients-it-pool-b");
    let (base, conns, reqs) = serve(ok).await;
    std::env::set_var("SHACORE_SERVICE_CLIENTS_IT_POOL_A_URL", &base);
    std::env::set_var("SHACORE_SERVICE_CLIENTS_IT_POOL_B_URL", &base);

    A.get("/one").send().await.unwrap().text().await.unwrap();
    B.get("/two").send().await.unwrap().text().await.unwrap();
    A.get("/three").send().await.unwrap().text().await.unwrap();

    assert_eq!(reqs.load(Ordering::SeqCst), 3);
    assert_eq!(
        conns.load(Ordering::SeqCst),
        1,
        "two clients and three requests must reuse a single pooled connection"
    );
}

#[tokio::test]
async fn redirects_are_not_followed() {
    static SVC: ServiceClient = ServiceClient::new("clients-it-redirect");
    let (target, _, target_reqs) = serve(ok).await;
    // Leak the target address into a fn pointer via a static.
    static TARGET: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TARGET.set(target).unwrap();
    fn redirect(_: &str) -> String {
        format!(
            "HTTP/1.1 302 Found\r\nlocation: {}/stolen\r\ncontent-length: 0\r\n\r\n",
            TARGET.get().unwrap()
        )
    }
    let (base, _, _) = serve(redirect).await;
    std::env::set_var("SHACORE_SERVICE_CLIENTS_IT_REDIRECT_URL", base);

    let resp = SVC
        .get("/go")
        .bearer_auth("super-secret-token")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 302);
    assert_eq!(
        target_reqs.load(Ordering::SeqCst),
        0,
        "the redirect target must never be contacted"
    );
}

#[tokio::test]
async fn host_changing_paths_never_reach_the_network() {
    static SVC: ServiceClient = ServiceClient::new("clients-it-paths");
    let (base, conns, _) = serve(ok).await;
    std::env::set_var("SHACORE_SERVICE_CLIENTS_IT_PATHS_URL", &base);
    let (evil, evil_conns, _) = serve(ok).await;

    for bad in [
        format!("//{}/x", evil.trim_start_matches("http://")),
        evil.clone(),
        "/../admin".to_string(),
        "no-leading-slash".to_string(),
    ] {
        let err = SVC.get(&bad).send().await.unwrap_err();
        assert!(err.is_builder(), "{bad}: {err}");
    }
    assert_eq!(conns.load(Ordering::SeqCst), 0);
    assert_eq!(evil_conns.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn missing_or_bad_configuration_fails_cleanly() {
    static MISSING: ServiceClient = ServiceClient::new("clients-it-missing");
    static BAD: ServiceClient = ServiceClient::new("clients-it-bad");
    std::env::remove_var("SHACORE_SERVICE_CLIENTS_IT_MISSING_URL");
    std::env::set_var(
        "SHACORE_SERVICE_CLIENTS_IT_BAD_URL",
        "http://user:hunter2@example.test",
    );

    let e = MISSING.check().unwrap_err().to_string();
    assert!(e.contains("SHACORE_SERVICE_CLIENTS_IT_MISSING_URL"), "{e}");
    assert!(MISSING.get("/x").send().await.unwrap_err().is_builder());

    let e = BAD.check().unwrap_err().to_string();
    assert!(e.contains("credentials"), "{e}");
    assert!(!e.contains("hunter2"), "secret leaked: {e}");
    assert!(BAD.get("/x").send().await.unwrap_err().is_builder());
}
