//! Integration tests for the HTTP server and in-memory repository.
//!
//! These do not require Docker or PostgreSQL — they exercise the in-memory
//! backend through the real Axum router and the repository trait.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use curriculum_domain::fixture;
use curriculum_domain::model::VersionStatus;
use curriculum_server::api::router;
use curriculum_server::repo::{CatalogRepository, InMemoryRepo};
use std::sync::Arc;
use tower::ServiceExt;

fn app() -> axum::Router {
    router(Arc::new(InMemoryRepo::new()))
}

#[tokio::test]
async fn health_endpoint_returns_ok() {
    let app = app();
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn openapi_json_is_served() {
    let app = app();
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/openapi.json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["openapi"], "3.1.0");
    assert!(v["paths"]["/api/versions"].is_object());
}

#[tokio::test]
async fn create_and_get_version() {
    let app = app();
    let input = fixture::v1_input();

    let create_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/versions")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&input).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_resp.status(), StatusCode::CREATED);
    let body = axum::body::to_bytes(create_resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let version: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let id = version["id"].as_str().unwrap().to_string();
    assert_eq!(version["status"], "Draft");

    let get_resp = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/versions/{id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(get_resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn create_version_with_cyclic_graph_returns_422() {
    let app = app();
    let mut input = fixture::v1_input();
    input.label = "cyclic".to_string();
    // Introduce a cycle: L2 -> L3 when L3 -> L2 already exists.
    input.skill_prereq_edges.push((
        fixture::SKILL_PLC_L2.to_string(),
        fixture::SKILL_PLC_L3.to_string(),
    ));

    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/versions")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&input).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn coverage_endpoint_reports_v1_complete_and_v2_gap() {
    let repo = Arc::new(InMemoryRepo::new());
    let v1 = repo.create_version(fixture::v1_input()).await.unwrap();

    let app = router(repo.clone());
    let resp = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/versions/{}/coverage", v1.id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(report["practice_ratio"]["practice_percent"], 55);
    assert!(report["gaps"].as_array().unwrap().is_empty());

    // Derive v2 (with LAB mapping removed) from published v1.
    repo.publish_version(&v1.id).await.unwrap();
    let v2 = repo
        .derive_version(&v1.id, fixture::v2_input())
        .await
        .unwrap();
    let app = router(repo);
    let resp = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/versions/{}/coverage", v2.id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(report["practice_ratio"]["practice_percent"], 40);
    let gaps = report["gaps"].as_array().unwrap();
    assert_eq!(gaps.len(), 1);
    assert_eq!(gaps[0]["skill_code"], fixture::SKILL_PLC_L3);
}

#[tokio::test]
async fn diff_endpoint_reports_changes() {
    let repo = Arc::new(InMemoryRepo::new());
    let v1 = repo.create_version(fixture::v1_input()).await.unwrap();
    repo.publish_version(&v1.id).await.unwrap();
    let v2 = repo
        .derive_version(&v1.id, fixture::v2_input())
        .await
        .unwrap();

    let app = router(repo);
    let resp = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/diff?from={}&to={}", v1.id, v2.id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        v["diff"]["practice_ratio_change"]["practice_percent_delta"],
        -15
    );
    let affected = v["diff"]["affected_role_paths"].as_array().unwrap();
    assert!(
        affected
            .iter()
            .any(|p| p["skill_code"] == fixture::SKILL_PLC_L3
                && p["role_code"] == fixture::ROLE_SM_01)
    );
}

#[tokio::test]
async fn concurrent_publish_only_one_succeeds() {
    let repo = Arc::new(InMemoryRepo::new());
    let v1 = repo.create_version(fixture::v1_input()).await.unwrap();
    let id = Arc::new(v1.id.clone());

    let mut handles = Vec::new();
    for _ in 0..2 {
        let repo = repo.clone();
        let id = id.clone();
        handles.push(tokio::spawn(async move { repo.publish_version(&id).await }));
    }

    let mut ok = 0;
    let mut conflict = 0;
    for h in handles {
        match h.await.unwrap() {
            Ok(v) => {
                assert_eq!(v.status, VersionStatus::Published);
                ok += 1;
            }
            Err(curriculum_server::error::ApiError::AlreadyPublished(_)) => conflict += 1,
            Err(e) => panic!("unexpected error: {e:?}"),
        }
    }
    assert_eq!(ok, 1, "exactly one publish should succeed");
    assert_eq!(conflict, 1, "the other should be a conflict");
}

#[tokio::test]
async fn derive_from_unpublished_version_is_rejected() {
    let repo = Arc::new(InMemoryRepo::new());
    let draft = repo.create_version(fixture::v1_input()).await.unwrap();
    let result = repo.derive_version(&draft.id, fixture::v2_input()).await;
    assert!(matches!(
        result,
        Err(curriculum_server::error::ApiError::ParentNotPublished(_))
    ));
}

#[tokio::test]
async fn published_version_cannot_be_modified_only_derived() {
    let repo = Arc::new(InMemoryRepo::new());
    let v1 = repo.create_version(fixture::v1_input()).await.unwrap();
    repo.publish_version(&v1.id).await.unwrap();

    // Second publish must fail.
    let second = repo.publish_version(&v1.id).await;
    assert!(matches!(
        second,
        Err(curriculum_server::error::ApiError::AlreadyPublished(_))
    ));

    // Deriving a new version works.
    let derived = repo
        .derive_version(&v1.id, fixture::v2_input())
        .await
        .unwrap();
    assert_eq!(derived.derived_from.as_deref(), Some(v1.id.as_str()));
    assert_eq!(derived.status, VersionStatus::Draft);
}

#[tokio::test]
async fn duplicate_label_is_rejected() {
    let repo = Arc::new(InMemoryRepo::new());
    repo.create_version(fixture::v1_input()).await.unwrap();
    let duplicate = repo.create_version(fixture::v1_input()).await;
    assert!(matches!(
        duplicate,
        Err(curriculum_server::error::ApiError::VersionExists(_))
    ));
}

#[tokio::test]
async fn list_versions_returns_all() {
    let repo = Arc::new(InMemoryRepo::new());
    repo.create_version(fixture::v1_input()).await.unwrap();
    let all = repo.list_versions().await.unwrap();
    assert_eq!(all.len(), 1);
}

#[tokio::test]
async fn get_nonexistent_version_returns_404() {
    let app = app();
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/versions/does-not-exist")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}
