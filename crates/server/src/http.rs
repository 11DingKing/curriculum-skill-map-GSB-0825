//! Axum HTTP 适配器：只调用 `Service`（后者只依赖 core 公开接口），
//! 不直接接触 SQL；路由与 `openapi.json` 描述一致。

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;

use curriculum_core::{Catalog, CoverageReport, VersionDiff};

use crate::repo::CatalogRepo;
use crate::service::{Service, ServiceError};

pub fn router<R: CatalogRepo + 'static>(service: Arc<Service<R>>) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/openapi.json", get(openapi_spec))
        .route(
            "/versions",
            get(list_versions::<R>).post(import_version::<R>),
        )
        .route("/versions/{version}", get(get_version::<R>))
        .route("/versions/{version}/publish", post(publish_version::<R>))
        .route("/versions/{version}/derive", post(derive_version::<R>))
        .route("/versions/{version}/coverage", get(coverage::<R>))
        .route("/diff", get(diff_versions::<R>))
        .with_state(service)
}

async fn health() -> &'static str {
    "ok\n"
}

async fn openapi_spec() -> impl IntoResponse {
    (
        [(CONTENT_TYPE, "application/json")],
        include_str!("../openapi.json"),
    )
}

async fn list_versions<R: CatalogRepo>(
    State(service): State<Arc<Service<R>>>,
) -> Result<impl IntoResponse, ServiceError> {
    Ok(Json(service.list().await?))
}

async fn import_version<R: CatalogRepo>(
    State(service): State<Arc<Service<R>>>,
    Json(catalog): Json<Catalog>,
) -> Result<impl IntoResponse, ServiceError> {
    let (report, info) = service.import(catalog).await?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "version": info, "validation": report })),
    ))
}

async fn get_version<R: CatalogRepo>(
    State(service): State<Arc<Service<R>>>,
    Path(version): Path<String>,
) -> Result<Json<Catalog>, ServiceError> {
    Ok(Json(service.get(&version).await?))
}

async fn publish_version<R: CatalogRepo>(
    State(service): State<Arc<Service<R>>>,
    Path(version): Path<String>,
) -> Result<impl IntoResponse, ServiceError> {
    let info = service.publish(&version).await?;
    Ok(Json(info))
}

#[derive(Debug, Deserialize)]
struct DeriveRequest {
    new_version: String,
}

async fn derive_version<R: CatalogRepo>(
    State(service): State<Arc<Service<R>>>,
    Path(version): Path<String>,
    Json(req): Json<DeriveRequest>,
) -> Result<impl IntoResponse, ServiceError> {
    let derived = service.derive(&version, req.new_version).await?;
    Ok((StatusCode::CREATED, Json(derived)))
}

async fn coverage<R: CatalogRepo>(
    State(service): State<Arc<Service<R>>>,
    Path(version): Path<String>,
) -> Result<Json<CoverageReport>, ServiceError> {
    Ok(Json(service.coverage(&version).await?))
}

#[derive(Debug, Deserialize)]
struct DiffQuery {
    from: String,
    to: String,
}

async fn diff_versions<R: CatalogRepo>(
    State(service): State<Arc<Service<R>>>,
    Query(query): Query<DiffQuery>,
) -> Result<Json<VersionDiff>, ServiceError> {
    Ok(Json(service.diff(&query.from, &query.to).await?))
}

impl IntoResponse for ServiceError {
    fn into_response(self) -> Response {
        let (status, message) = match &self {
            ServiceError::NotFound(m) => (StatusCode::NOT_FOUND, m.clone()),
            ServiceError::Conflict(m) => (StatusCode::CONFLICT, m.clone()),
            ServiceError::BadRequest(m) => (StatusCode::BAD_REQUEST, m.clone()),
            ServiceError::Internal(m) => (StatusCode::INTERNAL_SERVER_ERROR, m.clone()),
            ServiceError::Invalid(_) => (
                StatusCode::BAD_REQUEST,
                "catalog validation failed".to_string(),
            ),
        };
        let mut body = serde_json::json!({ "error": message });
        if let ServiceError::Invalid(report) = &self {
            body["validation"] = serde_json::to_value(report).unwrap_or_default();
        }
        (status, Json(body)).into_response()
    }
}
