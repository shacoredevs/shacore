//! Credential handling for the cloud backends, verified WITHOUT any cloud
//! account: a local TCP listener plays the storage endpoint, records the
//! raw HTTP request it receives and answers with a canned status.
//!
//! What this proves: the configured credentials really are used to sign the
//! request, the *secret* never goes on the wire, anonymous access sends no
//! signature, a rejected credential surfaces as an error, and no error text
//! ever contains a secret. What it does NOT prove: that real S3/GCS/Azure
//! accept these requests (that needs real accounts).
#![cfg(all(feature = "s3", feature = "gcs", feature = "azure"))]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use shacore_storage::{
    AzureConfig, AzureCredentials, Bucket, GcsConfig, GcsCredentials, S3Config, S3Credentials,
    Secret, StorageConfig,
};

/// A fake storage endpoint. Answers every request with `status`.
struct Fake {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Fake {
    fn start(status: u16) -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let seen = seen.clone();
                thread::spawn(move || {
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 4096];
                    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                        match stream.read(&mut chunk) {
                            Ok(0) | Err(_) => return,
                            Ok(n) => buf.extend_from_slice(&chunk[..n]),
                        }
                    }
                    seen.lock()
                        .unwrap()
                        .push(String::from_utf8_lossy(&buf).to_string());
                    let reason = match status {
                        200 => "OK",
                        403 => "Forbidden",
                        _ => "Not Found",
                    };
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status} {reason}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                });
            }
        });
        Fake { url, requests }
    }

    fn first(&self) -> String {
        for _ in 0..50 {
            if let Some(r) = self.requests.lock().unwrap().first() {
                return r.clone();
            }
            thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the fake endpoint received no request");
    }
}

const SECRET: &str = "dummy-secret-for-tests-0123456789";
const TOKEN: &str = "dummy-session-token-abcdef";

fn s3(fake: &Fake, creds: S3Credentials) -> Bucket {
    Bucket::from_config(&StorageConfig::S3(S3Config {
        bucket: "test-bucket".into(),
        region: Some("eu-west-1".into()),
        endpoint: Some(fake.url.clone()),
        allow_http: true,
        credentials: creds,
    }))
    .unwrap()
}

fn static_creds() -> S3Credentials {
    S3Credentials::Static {
        access_key_id: "AKIATESTONLYKEY".into(),
        secret_access_key: Secret::new(SECRET),
        session_token: Some(Secret::new(TOKEN)),
    }
}

#[tokio::test]
async fn s3_static_credentials_sign_the_request_and_the_secret_never_leaves() {
    let fake = Fake::start(404); // "not found" == authenticated fine
    s3(&fake, static_creds())
        .check_access()
        .await
        .expect("404 means access is fine");
    let req = fake.first();
    let lower = req.to_ascii_lowercase();
    assert!(req.starts_with("HEAD /test-bucket/"), "{req}");
    assert!(
        lower.contains("authorization: aws4-hmac-sha256 credential=akiatestonlykey/"),
        "{req}"
    );
    assert!(lower.contains("/eu-west-1/s3/aws4_request"), "{req}");
    assert!(
        lower.contains(&format!("x-amz-security-token: {TOKEN}")),
        "{req}"
    );
    assert!(
        !req.contains(SECRET),
        "the secret access key must never be sent: {req}"
    );
}

#[tokio::test]
async fn s3_rejected_credentials_are_an_error_that_does_not_contain_the_secret() {
    let fake = Fake::start(403);
    let err = s3(&fake, static_creds())
        .check_access()
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("403"), "{err}");
    assert!(!err.contains(SECRET) && !err.contains(TOKEN), "{err}");
}

#[tokio::test]
async fn s3_anonymous_sends_no_signature() {
    let fake = Fake::start(404);
    s3(&fake, S3Credentials::Anonymous)
        .check_access()
        .await
        .unwrap();
    let req = fake.first().to_ascii_lowercase();
    assert!(!req.contains("authorization:"), "{req}");
    assert!(!req.contains("x-amz-security-token"), "{req}");
}

#[tokio::test]
async fn azure_access_key_signs_with_sharedkey_and_sas_secrets_are_scrubbed_from_errors() {
    // Account key: must be valid base64.
    let fake = Fake::start(404);
    let b = Bucket::from_config(&StorageConfig::Azure(AzureConfig {
        endpoint: Some(fake.url.clone()),
        allow_http: true,
        credentials: AzureCredentials::AccessKey(Secret::new("ZHVtbXkta2V5LWZvci10ZXN0cw==")),
        ..AzureConfig::new("testacct", "testcontainer")
    }))
    .unwrap();
    b.check_access().await.unwrap();
    let req = fake.first().to_ascii_lowercase();
    assert!(req.contains("authorization: sharedkey testacct:"), "{req}");
    assert!(
        !req.contains("zhvtbxkta2v5lwzvci10zxn0cw"),
        "account key sent in clear: {req}"
    );

    // SAS token: it IS sent (as the query string, that's how SAS works),
    // but must never come back out in an error message.
    let fake = Fake::start(403);
    let sas = "sv=2022-11-02&sp=rl&sig=SIGNATUREVALUE0123456789";
    let b = Bucket::from_config(&StorageConfig::Azure(AzureConfig {
        endpoint: Some(fake.url.clone()),
        allow_http: true,
        credentials: AzureCredentials::SasToken(Secret::new(sas)),
        ..AzureConfig::new("testacct", "testcontainer")
    }))
    .unwrap();
    let err = b.check_access().await.unwrap_err().to_string();
    assert!(
        fake.first().contains("sig=SIGNATUREVALUE0123456789"),
        "SAS was not sent"
    );
    assert!(err.contains("403"), "{err}");
    assert!(
        !err.contains("SIGNATUREVALUE"),
        "SAS signature leaked: {err}"
    );
}

#[test]
fn gcs_bad_service_account_material_is_a_config_error_that_never_echoes_it() {
    let junk = "this is {{ not json NOTAREALKEYMATERIAL";
    let err = Bucket::from_config(&StorageConfig::Gcs(GcsConfig {
        credentials: GcsCredentials::ServiceAccountKey(Secret::new(junk)),
        ..GcsConfig::new("b")
    }))
    .err()
    .expect("junk key must be rejected")
    .to_string();
    assert!(!err.contains("NOTAREALKEYMATERIAL"), "{err}");
}

#[test]
fn placeholder_credentials_stop_startup_before_any_network_call() {
    let err = Bucket::from_config(&StorageConfig::S3(S3Config {
        credentials: S3Credentials::Static {
            access_key_id: "AKIATESTONLYKEY".into(),
            secret_access_key: Secret::new("REPLACE_ME"),
            session_token: None,
        },
        ..S3Config::new("b")
    }))
    .err()
    .unwrap()
    .to_string();
    assert!(err.contains("placeholder"), "{err}");
}
