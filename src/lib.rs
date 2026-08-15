//! # tencent-cos-rs
//!
//! A lightweight, async Rust client for Tencent Cloud COS (Cloud Object Storage).
//!
//! This crate provides a minimal set of object operations backed by the V5
//! signature algorithm, with automatic multipart upload for large objects.
//!
//! ## Example
//!
//! ```no_run
//! use tencent_cos_rs::{CosConfig, CosClient};
//!
//! # async fn example() -> tencent_cos_rs::Result<()> {
//! let config = CosConfig::new(
//!     std::env::var("TENCENT_SECRET_ID")?,
//!     std::env::var("TENCENT_SECRET_KEY")?,
//!     "my-bucket-1250000000",
//!     "ap-shanghai",
//! );
//! let client = CosClient::new(config);
//!
//! client.put_object_auto(
//!     "path/to/object.jpg",
//!     b"image bytes...",
//!     "image/jpeg",
//! ).await?;
//!
//! let bytes = client.get_object("path/to/object.jpg").await?;
//! # Ok(())
//! # }
//! ```
//!
//! ## Features
//!
//! - V5 signature (q-sign-algorithm=sha1) — verified against the official SDK
//! - `put_object` / `get_object` / `delete_object` / `head_object`
//! - Automatic multipart upload for objects > 5 MB
//! - `rustls`-based TLS (no OpenSSL dependency)

mod auth;
mod client;
mod error;

pub use client::{CosClient, CosConfig};
pub use error::{CosError, Result};
