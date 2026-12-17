# shacore-storage

`Bucket`: upload/download/delete/exists over any `object_store` backend (S3, GCS, Azure, local disk, in-memory). `publish = false` for now.

## Example

```rust
use shacore_storage::Bucket;

let bucket = Bucket::local("uploads")?; // creates the directory if missing
bucket.upload("a/b.txt", "hello").await?;
assert_eq!(&bucket.download("a/b.txt").await?[..], b"hello");
```

## Cloud buckets and credentials

Enable the `s3`, `gcs` and/or `azure` features, then `Bucket::from_env()` (reads `SHACORE_STORAGE=s3|gcs|azure|local|memory` and the `SHACORE_STORAGE_*` variables) or `Bucket::from_config(&StorageConfig::..)`. Credentials can be ambient (IAM role / workload identity; preferred in production), explicit (key pairs, service-account key, SAS token) or anonymous. Secrets are `Secret`s (redacted `Debug`), scrubbed from errors, and placeholders like `REPLACE_ME` are rejected at startup. `Bucket::check_access()` verifies the credentials and bucket at startup.

Verified with dummy credentials against a local fake endpoint (request signing, secret handling, error scrubbing); **never run against real S3, GCS or Azure.** See `shacore_storage::config` for every option and `PRODUCTION.md` for what is and isn't verified.

Part of the [shacore](../../README.md) workspace; start with [`GETTING_STARTED.md`](../../GETTING_STARTED.md).

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or [MIT license](../../LICENSE-MIT) at your option.
