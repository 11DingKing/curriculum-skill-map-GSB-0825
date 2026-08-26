//! Curriculum skill-map server library.
//!
//! Exposes the HTTP [`api`], the repository abstraction ([`repo`]), the
//! PostgreSQL adapter ([`pg`]), error types ([`error`]) and the OpenAPI
//! spec ([`openapi`]). The binary in `main.rs` is a thin entry point.

pub mod api;
pub mod error;
pub mod openapi;
pub mod pg;
pub mod repo;
