//! Tencent Cloud COS signature (V5) — q-sign-algorithm=sha1.
//!
//! Implements the Authorization header signing algorithm described in
//! <https://cloud.tencent.com/document/product/436/7778>.

use hmac::{Hmac, Mac};
use sha1::{Digest, Sha1};
use std::time::{SystemTime, UNIX_EPOCH};

type HmacSha1 = Hmac<Sha1>;

/// Performs RFC 3986 percent-encoding, leaving `-_.~` and alphanumerics
/// unescaped. This matches Python's `quote(value, safe="-_.~")` which the
/// official SDK uses.
pub(crate) fn rfc3986_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn hmac_sha1(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha1::new_from_slice(key).expect("hmac accepts any key length");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn sha1_hex(data: &[u8]) -> String {
    hex::encode(Sha1::digest(data))
}

/// Builds the `Authorization` header value for a COS V5 request.
///
/// `headers` is a list of `(name, value)` pairs (names lowercase) that will
/// be included in the signature. At minimum this should contain `host`; add
/// `content-type`, `content-length`, or any `x-cos-*` headers you send so they
/// are covered by the signature.
pub fn sign(
    secret_id: &str,
    secret_key: &str,
    method: &str,
    key: &str,
    headers: &[(&str, &str)],
    expire_secs: u64,
) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before unix epoch")
        .as_secs();
    let start = now.saturating_sub(60);
    let end = now + expire_secs;
    let key_time = format!("{};{}", start, end);

    let path = if key.starts_with('/') {
        key.to_string()
    } else {
        format!("/{}", key)
    };

    // Sort headers by key; values are RFC3986-encoded (matching the SDK).
    let mut pairs: Vec<(String, String)> = headers
        .iter()
        .map(|(k, v)| (k.to_lowercase(), rfc3986_encode(v)))
        .collect();
    pairs.sort_by(|a, b| a.0.cmp(&b.0));

    let headers_joined = pairs
        .iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join("&");
    let header_keys = pairs
        .iter()
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>()
        .join(";");

    let http_string = format!(
        "{}\n{}\n{}\n{}\n",
        method.to_lowercase(),
        path,
        "",
        headers_joined
    );

    let hashed = sha1_hex(http_string.as_bytes());
    let string_to_sign = format!("sha1\n{}\n{}\n", key_time, hashed);

    // SignKey = hex(HMAC-SHA1(secret_key, KeyTime))
    let sign_key_hex = hex::encode(hmac_sha1(secret_key.as_bytes(), key_time.as_bytes()));
    // Signature = hex(HMAC-SHA1(SignKey_hex_as_string, StringToSign))
    let signature = hex::encode(hmac_sha1(sign_key_hex.as_bytes(), string_to_sign.as_bytes()));

    // NOTE: `;` and `:` in q-sign-time/q-key-time are NOT percent-encoded.
    // Encoding them (e.g. `%3B`) produces a 403 "Request has expired".
    format!(
        "q-sign-algorithm=sha1&q-ak={}&q-sign-time={}&q-key-time={}&q-header-list={}&q-url-param-list=&q-signature={}",
        secret_id, key_time, key_time, header_keys, signature
    )
}
