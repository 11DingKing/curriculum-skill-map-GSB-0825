//! HTTP handlers and router construction.
//!
//! The router is generic over [`CatalogRepository`] so the same wiring serves
//! the in-memory backend and the PostgreSQL backend.

use crate::error::{ApiError, ApiResult};
use crate::openapi;
use crate::repo::CatalogRepository;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use curriculum_domain::{
    coverage, diff,
    model::{CatalogInput, CatalogVersion},
};
use serde::Deserialize;
use std::sync::Arc;

/// Application state shared across handlers.
pub struct AppState<R: CatalogRepository> {
    pub repo: Arc<R>,
}

/// Build the Axum router.
pub fn router<R: CatalogRepository + 'static>(repo: Arc<R>) -> Router {
    let state = Arc::new(AppState { repo });
    Router::new()
        .route("/health", get(health))
        .route("/openapi.json", get(openapi_json))
        .route(
            "/api/versions",
            get(list_versions::<R>).post(create_version::<R>),
        )
        .route("/api/versions/{id}", get(get_version::<R>))
        .route("/api/versions/{id}/publish", post(publish_version::<R>))
        .route("/api/versions/{id}/derive", post(derive_version::<R>))
        .route("/api/versions/{id}/coverage", get(coverage_report::<R>))
        .route("/api/diff", get(diff_versions::<R>))
        .with_state(state)
}

async fn health() -> impl IntoResponse {
    (StatusCode::OK, "ok")
}

async fn openapi_json() -> impl IntoResponse {
    Json(openapi::spec())
}

async fn list_versions<R: CatalogRepository>(
    State(state): State<Arc<AppState<R>>>,
) -> ApiResult<impl IntoResponse> {
    let versions = state.repo.list_versions().await?;
    Ok(Json(versions))
}

async fn create_version<R: CatalogRepository>(
    State(state): State<Arc<AppState<R>>>,
    Json(input): Json<CatalogInput>,
) -> ApiResult<impl IntoResponse> {
    let version = state.repo.create_version(input).await?;
    Ok((StatusCode::CREATED, Json(version)))
}

async fn get_version<R: CatalogRepository>(
    State(state): State<Arc<AppState<R>>>,
    Path(id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    let version = state
        .repo
        .get_version(&id)
        .await?
        .ok_or(ApiError::NotFound(id))?;
    Ok(Json(version))
}

async fn publish_version<R: CatalogRepository>(
    State(state): State<Arc<AppState<R>>>,
    Path(id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    let version = state.repo.publish_version(&id).await?;
    Ok(Json(version))
}

async fn derive_version<R: CatalogRepository>(
    State(state): State<Arc<AppState<R>>>,
    Path(id): Path<String>,
    Json(input): Json<CatalogInput>,
) -> ApiResult<impl IntoResponse> {
    let version = state.repo.derive_version(&id, input).await?;
    Ok((StatusCode::CREATED, Json(version)))
}

async fn coverage_report<R: CatalogRepository>(
    State(state): State<Arc<AppState<R>>>,
    Path(id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    let version = state
        .repo
        .get_version(&id)
        .await?
        .ok_or(ApiError::NotFound(id))?;
    let report = coverage::compute_coverage(&version);
    Ok(Json(report))
}

#[derive(Debug, Deserialize)]
struct DiffQuery {
    from: String,
    to: String,
}

async fn diff_versions<R: CatalogRepository>(
    State(state): State<Arc<AppState<R>>>,
    Query(q): Query<DiffQuery>,
) -> ApiResult<impl IntoResponse> {
    let from: CatalogVersion = state
        .repo
        .get_version(&q.from)
        .await?
        .ok_or_else(|| ApiError::NotFound(q.from.clone()))?;
    let to: CatalogVersion = state
        .repo
        .get_version(&q.to)
        .await?
        .ok_or_else(|| ApiError::NotFound(q.to.clone()))?;
    let result = diff::diff_with_coverage(&from, &to);
    Ok(Json(serde_json::json!({
        "diff": result.0,
        "from_coverage": result.1,
        "to_coverage": result.2,
    })))
}
