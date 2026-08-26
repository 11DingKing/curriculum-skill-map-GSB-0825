//! 服务启动入口。
//!
//! 设置 `DATABASE_URL`（PostgreSQL 16）时使用 SQLx adapter，启动自动执行迁移；
//! 未设置时使用进程内内存 adapter，`cargo run` / 测试均无需 Docker。
//! 两种模式启动时都会播种内置智能制造夹具（v1 已发布、v2 草稿）。

use std::error::Error;
use std::net::SocketAddr;
use std::sync::Arc;

use curriculum_server::http;
use curriculum_server::repo::InMemoryRepo;
use curriculum_server::service::Service;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let addr: SocketAddr = std::env::var("BIND_ADDR")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], 3000)));

    let app = match std::env::var("DATABASE_URL") {
        Ok(url) if !url.is_empty() => {
            tracing::info!("backend: PostgreSQL via DATABASE_URL; running migrations");
            let repo = curriculum_server::db::PgRepo::connect(&url).await?;
            let service = Arc::new(Service::new(repo));
            service.seed_fixture().await?;
            http::router(service)
        }
        _ => {
            tracing::info!("backend: in-memory (set DATABASE_URL to use PostgreSQL 16)");
            let repo = InMemoryRepo::new();
            let service = Arc::new(Service::new(repo));
            service.seed_fixture().await?;
            http::router(service)
        }
    };

    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("curriculum-skill-map listening on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}
