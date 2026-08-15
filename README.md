# tencent-cos-rs

A lightweight, async Rust client for [Tencent Cloud COS](https://cloud.tencent.com/product/cos) (Cloud Object Storage).

Tencent Cloud has no official Rust SDK. Existing community crates are mostly
unfinished skeletons. This crate aims to provide a small, correct, and
maintainable core: V5 signing plus the object operations most people need,
with automatic multipart upload for large objects.

## Features

- ✅ **V5 signature** (`q-sign-algorithm=sha1`), verified against the official Python SDK
- ✅ `put_object` / `get_object` / `delete_object` / `head_object`
- ✅ **Automatic multipart upload** for objects > 5 MB
- ✅ Async (`reqwest` + `tokio`)
- ✅ Pure-Rust TLS (`rustls`) — no OpenSSL system dependency

## Install

```toml
[dependencies]
tencent-cos-rs = "0.1"
```

## Quick start

```rust
use tencent_cos_rs::{CosClient, CosConfig};

#[tokio::main]
async fn main() -> tencent_cos_rs::Result<()> {
    let config = CosConfig::new(
        std::env::var("TENCENT_SECRET_ID")?,
        std::env::var("TENCENT_SECRET_KEY")?,
        "my-bucket-1250000000",
        "ap-shanghai",
    );
    let client = CosClient::new(config);

    // Auto-chooses single PUT or multipart upload based on size.
    client.put_object_auto("photos/cat.jpg", b"jpeg bytes...", "image/jpeg").await?;

    let bytes = client.get_object("photos/cat.jpg").await?;

    client.delete_object("photos/cat.jpg").await?;
    Ok(())
}
```

Set `TENCENT_SECRET_ID` / `TENCENT_SECRET_KEY` in your environment — never
hard-code credentials.

## Why another COS crate?

The signature algorithm has a subtle footgun that breaks many hand-rolled
implementations: the `;` in `q-sign-time` / `q-key-time` **must not** be
percent-encoded. Encoding it as `%3B` produces a confusing
`403 AccessDenied — Request has expired` error even though the timestamps are
valid. This crate gets that detail right and is tested end-to-end against a
live bucket.

## Supported operations

| Operation | Status |
|-----------|--------|
| `put_object` (≤ 5 MB) | ✅ |
| `multipart_upload` (> 5 MB) | ✅ |
| `get_object` | ✅ |
| `delete_object` | ✅ |
| `head_object` | ✅ |
| bucket list / ACL / lifecycle | not yet |

## License

MIT
