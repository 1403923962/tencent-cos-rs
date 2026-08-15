//! End-to-end example: upload, download, and delete an object.
//!
//! Run with:
//! ```sh
//! TENCENT_SECRET_ID=... TENCENT_SECRET_KEY=... TENCENT_BUCKET=... TENCENT_REGION=... \
//!   cargo run --example basic
//! ```

use tencent_cos_rs::{CosClient, CosConfig};

#[tokio::main]
async fn main() -> tencent_cos_rs::Result<()> {
    let secret_id = std::env::var("TENCENT_SECRET_ID")
        .map_err(|_| tencent_cos_rs::CosError::Config("TENCENT_SECRET_ID not set".into()))?;
    let secret_key = std::env::var("TENCENT_SECRET_KEY")
        .map_err(|_| tencent_cos_rs::CosError::Config("TENCENT_SECRET_KEY not set".into()))?;
    let bucket = std::env::var("TENCENT_BUCKET")
        .map_err(|_| tencent_cos_rs::CosError::Config("TENCENT_BUCKET not set".into()))?;
    let region = std::env::var("TENCENT_REGION").unwrap_or_else(|_| "ap-shanghai".into());

    let config = CosConfig::new(secret_id, secret_key, bucket, region);
    let client = CosClient::new(config);

    let key = "examples/basic-test.txt";
    let content = b"hello from tencent-cos-rs";

    println!("uploading to {key}");
    client.put_object(key, content, "text/plain").await?;

    println!("downloading from {key}");
    let bytes = client.get_object(key).await?;
    assert_eq!(bytes, content);
    println!("round-trip OK: {}", String::from_utf8_lossy(&bytes));

    println!("deleting {key}");
    client.delete_object(key).await?;

    println!("done");
    Ok(())
}
