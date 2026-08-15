//! Multipart upload test with a > 5 MB object.
//!
//! Run with the same env vars as `basic`.

use tencent_cos_rs::{CosClient, CosConfig};

#[tokio::main]
async fn main() -> tencent_cos_rs::Result<()> {
    let secret_id = std::env::var("TENCENT_SECRET_ID").unwrap();
    let secret_key = std::env::var("TENCENT_SECRET_KEY").unwrap();
    let bucket = std::env::var("TENCENT_BUCKET").unwrap();
    let region = std::env::var("TENCENT_REGION").unwrap_or_else(|_| "ap-shanghai".into());

    let client = CosClient::new(CosConfig::new(secret_id, secret_key, bucket, region));

    // 15 MB of pseudo-random-ish data (deterministic, so we can verify).
    let size = 15 * 1024 * 1024;
    let mut data = Vec::with_capacity(size);
    for i in 0..size {
        data.push((i % 251) as u8);
    }
    let key = "examples/multipart-test.bin";

    println!("uploading {size} bytes via multipart...");
    client.put_object_auto(key, &data, "application/octet-stream").await?;

    println!("downloading and verifying...");
    let downloaded = client.get_object(key).await?;
    assert_eq!(downloaded.len(), size, "size mismatch");
    assert_eq!(downloaded, data, "content mismatch");
    println!("round-trip OK ({size} bytes)");

    client.delete_object(key).await?;
    println!("deleted");
    Ok(())
}
