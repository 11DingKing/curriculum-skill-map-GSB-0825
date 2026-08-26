//! server crate：HTTP（Axum）与 SQL（SQLx/PostgreSQL）适配器。
//!
//! 仅依赖 `curriculum_core` 的公开接口；core 不依赖本 crate。
//! 二进制入口见 `src/main.rs`。

pub mod db;
pub mod http;
pub mod repo;
pub mod service;
