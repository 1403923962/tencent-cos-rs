//! Async COS client built on `reqwest`.

use crate::auth::sign;
use crate::error::{CosError, Result};
use reqwest::StatusCode;

/// Configuration for a COS bucket.
#[derive(Clone, Debug)]
pub struct CosConfig {
    pub secret_id: String,
    pub secret_key: String,
    pub bucket: String,
    pub region: String,
    /// Optional custom endpoint (e.g. accelerate domain). When set, overrides
    /// the default `{bucket}.cos.{region}.myqcloud.com`.
    pub endpoint: Option<String>,
}

impl CosConfig {
    pub fn new(
        secret_id: impl Into<String>,
        secret_key: impl Into<String>,
        bucket: impl Into<String>,
        region: impl Into<String>,
    ) -> Self {
        Self {
            secret_id: secret_id.into(),
            secret_key: secret_key.into(),
            bucket: bucket.into(),
            region: region.into(),
            endpoint: None,
        }
    }

    /// The host used for signing and for the `Host` header.
    pub fn host(&self) -> String {
        match &self.endpoint {
            Some(ep) => ep.clone(),
            None => format!("{}.cos.{}.myqcloud.com", self.bucket, self.region),
        }
    }
}

/// Multipart upload is required for objects > 5 MB on COS. We use 8 MiB parts
/// to stay well under the 5 GB per-part cap and keep request sizes reasonable.
const PART_SIZE: usize = 8 * 1024 * 1024;
const MULTIPART_THRESHOLD: usize = 5 * 1024 * 1024;

/// Async client for a single bucket.
pub struct CosClient {
    config: CosConfig,
    http: reqwest::Client,
}

impl CosClient {
    pub fn new(config: CosConfig) -> Self {
        let http = reqwest::Client::builder()
            .pool_max_idle_per_host(10)
            .build()
            .expect("failed to build http client");
        Self { config, http }
    }

    fn url(&self, key: &str) -> String {
        format!("https://{}/{}", self.config.host(), key)
    }

    /// Sign a set of `(name, value)` headers for a request to `key`.
    fn auth(&self, method: &str, key: &str, headers: &[(&str, &str)]) -> String {
        sign(
            &self.config.secret_id,
            &self.config.secret_key,
            method,
            key,
            headers,
            600,
        )
    }

    /// Uploads bytes as a single PUT (objects ≤ 5 MB).
    pub async fn put_object(
        &self,
        key: &str,
        data: &[u8],
        content_type: &str,
    ) -> Result<()> {
        let host = self.config.host();
        let auth = self.auth("put", key, &[("host", &host), ("content-type", content_type)]);

        let resp = self
            .http
            .put(self.url(key))
            .header("Authorization", &auth)
            .header("Host", &host)
            .header("Content-Type", content_type)
            .body(data.to_vec())
            .send()
            .await?;

        let status = resp.status();
        if status.is_success() {
            Ok(())
        } else {
            let body = resp.text().await.unwrap_or_default();
            Err(CosError::Cos { status, body })
        }
    }

    /// Uploads bytes, automatically choosing single PUT vs multipart upload.
    pub async fn put_object_auto(
        &self,
        key: &str,
        data: &[u8],
        content_type: &str,
    ) -> Result<()> {
        if data.len() <= MULTIPART_THRESHOLD {
            self.put_object(key, data, content_type).await
        } else {
            self.multipart_upload(key, data, content_type).await
        }
    }

    /// Downloads an object's bytes.
    pub async fn get_object(&self, key: &str) -> Result<Vec<u8>> {
        let host = self.config.host();
        let auth = self.auth("get", key, &[("host", &host)]);

        let resp = self
            .http
            .get(self.url(key))
            .header("Authorization", &auth)
            .header("Host", &host)
            .send()
            .await?;

        let status = resp.status();
        if status.is_success() {
            Ok(resp.bytes().await?.to_vec())
        } else {
            let body = resp.text().await.unwrap_or_default();
            Err(CosError::Cos { status, body })
        }
    }

    /// Deletes an object.
    pub async fn delete_object(&self, key: &str) -> Result<()> {
        let host = self.config.host();
        let auth = self.auth("delete", key, &[("host", &host)]);

        let resp = self
            .http
            .delete(self.url(key))
            .header("Authorization", &auth)
            .header("Host", &host)
            .send()
            .await?;

        let status = resp.status();
        if status.is_success() || status == StatusCode::NO_CONTENT {
            Ok(())
        } else {
            let body = resp.text().await.unwrap_or_default();
            Err(CosError::Cos { status, body })
        }
    }

    /// Returns object metadata (headers) without downloading the body.
    pub async fn head_object(&self, key: &str) -> Result<reqwest::Response> {
        let host = self.config.host();
        let auth = self.auth("head", key, &[("host", &host)]);

        let resp = self
            .http
            .head(self.url(key))
            .header("Authorization", &auth)
            .header("Host", &host)
            .send()
            .await?;

        let status = resp.status();
        if status.is_success() {
            Ok(resp)
        } else {
            let body = resp.text().await.unwrap_or_default();
            Err(CosError::Cos { status, body })
        }
    }

    /// Multipart upload for large objects.
    pub async fn multipart_upload(
        &self,
        key: &str,
        data: &[u8],
        content_type: &str,
    ) -> Result<()> {
        let host = self.config.host();

        // 1. Initiate
        let init_auth = self.auth("post", key, &[("host", &host), ("content-type", content_type)]);
        let init_resp = self
            .http
            .post(format!("{}?uploads", self.url(key)))
            .header("Authorization", &init_auth)
            .header("Host", &host)
            .header("Content-Type", content_type)
            .body(Vec::new())
            .send()
            .await?;

        let init_status = init_resp.status();
        let init_body = init_resp.text().await.unwrap_or_default();
        if !init_status.is_success() {
            return Err(CosError::Cos {
                status: init_status,
                body: init_body,
            });
        }
        let upload_id = parse_upload_id(&init_body)?;

        // 2. Upload parts
        let mut parts: Vec<(u64, String)> = Vec::new();
        let mut offset = 0usize;
        let mut part_number = 1u64;
        while offset < data.len() {
            let end = std::cmp::min(offset + PART_SIZE, data.len());
            let part = &data[offset..end];

            let part_auth = self.auth(
                "put",
                key,
                &[("host", &host), ("content-type", content_type)],
            );
            let part_resp = self
                .http
                .put(format!(
                    "{}?partNumber={}&uploadId={}",
                    self.url(key),
                    part_number,
                    upload_id
                ))
                .header("Authorization", &part_auth)
                .header("Host", &host)
                .header("Content-Type", content_type)
                .body(part.to_vec())
                .send()
                .await?;

            let part_status = part_resp.status();
            if !part_status.is_success() {
                let body = part_resp.text().await.unwrap_or_default();
                return Err(CosError::Cos {
                    status: part_status,
                    body,
                });
            }
            let etag = part_resp
                .headers()
                .get("ETag")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .trim_matches('"')
                .to_string();
            parts.push((part_number, etag));

            offset = end;
            part_number += 1;
        }

        // 3. Complete
        let complete_body = format!(
            "<CompleteMultipartUpload>{}</CompleteMultipartUpload>",
            parts
                .iter()
                .map(|(n, e)| format!("<Part><PartNumber>{}</PartNumber><ETag>{}</ETag></Part>", n, e))
                .collect::<String>()
        );
        let complete_auth = self.auth("post", key, &[("host", &host), ("content-type", "application/xml")]);
        let complete_resp = self
            .http
            .post(format!("{}?uploadId={}", self.url(key), upload_id))
            .header("Authorization", &complete_auth)
            .header("Host", &host)
            .header("Content-Type", "application/xml")
            .body(complete_body)
            .send()
            .await?;

        let complete_status = complete_resp.status();
        if complete_status.is_success() {
            Ok(())
        } else {
            let body = complete_resp.text().await.unwrap_or_default();
            Err(CosError::Cos {
                status: complete_status,
                body,
            })
        }
    }

    /// Returns a presigned URL for `GET` (download).
    pub fn presign_get_url(&self, key: &str, expire_secs: u64) -> String {
        let host = self.config.host();
        let auth = sign(
            &self.config.secret_id,
            &self.config.secret_key,
            "get",
            key,
            &[("host", &host)],
            expire_secs,
        );
        format!("https://{}/{}?{}", host, key, auth)
    }

    /// Returns a presigned URL for `PUT` (upload). The `content-type` is
    /// included in the signature, so the client must send the same header.
    pub fn presign_put_url(&self, key: &str, content_type: &str, expire_secs: u64) -> String {
        let host = self.config.host();
        let auth = sign(
            &self.config.secret_id,
            &self.config.secret_key,
            "put",
            key,
            &[("host", &host), ("content-type", content_type)],
            expire_secs,
        );
        format!("https://{}/{}?{}", host, key, auth)
    }

    /// Server-side copy from another bucket or key (byte-level copy happens
    /// inside COS; nothing is downloaded by the client).
    pub async fn copy_object(
        &self,
        src_bucket: &str,
        src_region: &str,
        src_key: &str,
        dst_key: &str,
    ) -> Result<()> {
        let host = self.config.host();
        let auth = self.auth("put", dst_key, &[("host", &host)]);
        let copy_source = format!("{}.cos.{}.myqcloud.com/{}", src_bucket, src_region, src_key);

        let resp = self
            .http
            .put(self.url(dst_key))
            .header("Authorization", &auth)
            .header("Host", &host)
            .header("x-cos-copy-source", &copy_source)
            .send()
            .await?;

        let status = resp.status();
        if status.is_success() {
            Ok(())
        } else {
            let body = resp.text().await.unwrap_or_default();
            Err(CosError::Cos { status, body })
        }
    }

    /// Lists object keys under `prefix`, handling pagination automatically.
    /// Returns the full list of keys.
    pub async fn list_objects(&self, prefix: &str) -> Result<Vec<String>> {
        let mut keys = Vec::new();
        let mut marker: Option<String> = None;

        loop {
            let host = self.config.host();
            let auth = self.auth("get", "", &[("host", &host)]);

            let mut url = format!("https://{}/?prefix={}", host, prefix);
            if let Some(m) = &marker {
                url.push_str(&format!("&marker={}", m));
            }

            let resp = self.http.get(&url).header("Authorization", &auth).header("Host", &host).send().await?;
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(CosError::Cos { status, body });
            }

            // Extract <Key> elements
            let mut rest = body.as_str();
            let mut truncated = false;
            let mut next_marker: Option<String> = None;

            while let Some(start) = rest.find("<Key>") {
                let start = start + "<Key>".len();
                let end = rest.find("</Key>").ok_or_else(|| CosError::Response("malformed list response".into()))?;
                keys.push(rest[start..end].to_string());
                rest = &rest[end + "</Key>".len()..];
            }
            if body.contains("<IsTruncated>true</IsTruncated>") {
                truncated = true;
            }
            if let Some(ns) = body.find("<NextMarker>") {
                let ns = ns + "<NextMarker>".len();
                let ne = body.find("</NextMarker>").unwrap_or(ns);
                next_marker = Some(body[ns..ne].to_string());
            }

            if !truncated || next_marker.is_none() {
                break;
            }
            marker = next_marker;
        }

        Ok(keys)
    }

    /// Deletes up to 1000 objects in a single request.
    pub async fn delete_objects(&self, keys: &[&str]) -> Result<()> {
        if keys.is_empty() {
            return Ok(());
        }
        let host = self.config.host();
        let auth = self.auth("post", "", &[("host", &host)]);

        let body = format!(
            "<Delete>{}</Delete>",
            keys.iter()
                .map(|k| format!("<Object><Key>{}</Key></Object>", k))
                .collect::<String>()
        );

        // COS requires a Content-MD5 header for the batch-delete request.
        use md5::Digest;
        let md5 = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            md5::Md5::digest(body.as_bytes()),
        );

        let resp = self
            .http
            .post(format!("https://{}/?delete", host))
            .header("Authorization", &auth)
            .header("Host", &host)
            .header("Content-Type", "application/xml")
            .header("Content-MD5", &md5)
            .body(body)
            .send()
            .await?;

        let status = resp.status();
        if status.is_success() {
            Ok(())
        } else {
            let body = resp.text().await.unwrap_or_default();
            Err(CosError::Cos { status, body })
        }
    }
}

/// Extracts `<UploadId>` from an initiate-multipart-upload XML response.
fn parse_upload_id(body: &str) -> Result<String> {
    let start = body
        .find("<UploadId>")
        .ok_or_else(|| CosError::Response("no UploadId in response".into()))?
        + "<UploadId>".len();
    let end = body
        .find("</UploadId>")
        .ok_or_else(|| CosError::Response("malformed UploadId response".into()))?;
    Ok(body[start..end].to_string())
}
