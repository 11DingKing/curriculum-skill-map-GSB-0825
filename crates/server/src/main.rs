//! Curriculum skill-map HTTP server entry point.
//!
//! # Backend selection
//!
//! * If `DATABASE_URL` is set, the server uses PostgreSQL 16 via SQLx and
//!   runs migrations automatically.
//! * Otherwise it falls back to an in-memory repository seeded with the
//!   built-in smart-manufacturing fixtures, so `cargo run --bin server`
//!   works immediately without any external database or Docker.

use std::net::SocketAddr;
use std::sync::Arc;

use curriculum_server::api;
use curriculum_server::pg::PgRepo;
use curriculum_server::repo::{CatalogRepository, InMemoryRepo};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3000);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));

    match std::env::var("DATABASE_URL") {
        Ok(url) if !url.is_empty() => {
            tracing::info!("using PostgreSQL backend at {}", redact_url(&url));
            let pg = PgRepo::connect(&url)
                .await
                .expect("failed to connect to PostgreSQL");
            pg.seed_fixtures().await.expect("failed to seed fixtures");
            serve(Arc::new(pg), addr).await;
        }
        _ => {
            tracing::info!("DATABASE_URL not set, using in-memory backend (seeded)");
            let mem = Arc::new(InMemoryRepo::seeded());
            serve(mem, addr).await;
        }
    }
}

async fn serve<R: CatalogRepository + 'static>(repo: Arc<R>, addr: SocketAddr) {
    let app = api::router(repo);
    let listener = TcpListener::bind(addr).await.expect("bind failed");
    tracing::info!("listening on http://{addr}");
    tracing::info!("OpenAPI spec at http://{addr}/openapi.json");
    axum::serve(listener, app).await.expect("server error");
}

fn redact_url(url: &str) -> String {
    if let Some(pos) = url.find('@')
        && let Some(scheme_end) = url.find("://")
    {
        return format!("{}://***@{}", &url[..scheme_end], &url[pos + 1..]);
    }
    url.to_string()
}
