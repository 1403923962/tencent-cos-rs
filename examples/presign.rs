//! Test presign URLs, list, and server-side copy.

use tencent_cos_rs::{CosClient, CosConfig};

#[tokio::main]
async fn main() -> tencent_cos_rs::Result<()> {
    let secret_id = std::env::var("TENCENT_SECRET_ID").unwrap();
    let secret_key = std::env::var("TENCENT_SECRET_KEY").unwrap();
    let bucket = std::env::var("TENCENT_BUCKET").unwrap();
    let region = std::env::var("TENCENT_REGION").unwrap_or_else(|_| "ap-shanghai".into());
    let client = CosClient::new(CosConfig::new(secret_id, secret_key, bucket.clone(), region.clone()));

    // 1. presign PUT + 用 presign URL 上传（模拟浏览器直传）
    let key = "examples/presign-test.txt";
    let presign_put = client.presign_put_url(key, "text/plain", 300);
    println!("presign PUT url: {}", &presign_put[..presign_put.len().min(80)]);

    let resp = reqwest::Client::new()
        .put(&presign_put)
        .header("Content-Type", "text/plain")
        .body(b"via presign".to_vec())
        .send()
        .await?;
    println!("presign PUT status: {}", resp.status());

    // 2. presign GET 下载
    let presign_get = client.presign_get_url(key, 300);
    println!("presign GET url: {}", &presign_get[..presign_get.len().min(80)]);
    let g = reqwest::Client::new().get(&presign_get).send().await?;
    println!("presign GET status: {}", g.status());
    let body = g.bytes().await?;
    println!("downloaded via presign: {}", String::from_utf8_lossy(&body));

    // 3. list objects
    let keys = client.list_objects("examples/").await?;
    println!("list_objects('examples/') 返回 {} 个 key:", keys.len());
    for k in keys.iter().take(10) {
        println!("  - {k}");
    }

    // 4. server-side copy
    let dst = "examples/presign-copy.txt";
    client.copy_object(&bucket, &region, key, dst).await?;
    println!("copy_object OK: {key} -> {dst}");

    // 5. batch delete
    client.delete_objects(&[key, dst]).await?;
    println!("delete_objects OK");

    Ok(())
}
