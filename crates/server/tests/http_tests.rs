//! HTTP 层集成测试：使用内存存储 + tower oneshot，全程不需要 Docker / 数据库。

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

use curriculum_core::seed;
use curriculum_core::{Catalog, Skill, SkillDep};
use curriculum_server::http::router;
use curriculum_server::repo::InMemoryRepo;
use curriculum_server::service::Service;

async fn seeded_app() -> Router {
    let service = Arc::new(Service::new(InMemoryRepo::new()));
    service.seed_fixture().await.expect("seed");
    router(service)
}

fn get(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}

fn post(uri: &str, value: &serde_json::Value) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(value.to_string()))
        .unwrap()
}

async fn json(resp: axum::http::Response<Body>) -> serde_json::Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        let body = String::from_utf8_lossy(&bytes);
        panic!("invalid JSON body: {e}; body={body}")
    })
}

#[tokio::test]
async fn health_and_openapi() {
    let app = seeded_app().await;
    let resp = app.clone().oneshot(get("/health")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = app.oneshot(get("/openapi.json")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json(resp).await;
    assert_eq!(body["openapi"], "3.1.0");
}

#[tokio::test]
async fn seed_versions_listed() {
    let app = seeded_app().await;
    let resp = app.oneshot(get("/versions")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json(resp).await;
    let versions = body.as_array().unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0]["version"], "v1");
    assert_eq!(versions[0]["status"], "published");
    assert_eq!(versions[1]["version"], "v2");
    assert_eq!(versions[1]["status"], "draft");
    assert_eq!(versions[1]["derived_from"], "v1");
}

#[tokio::test]
async fn v1_coverage_complete_55_percent() {
    let app = seeded_app().await;
    let resp = app.oneshot(get("/versions/v1/coverage")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json(resp).await;
    assert!(body["gaps"].as_array().unwrap().is_empty());
    assert_eq!(body["practice_ratio"]["percent"], 55);
    assert_eq!(body["practice_ratio"]["practice_minutes"], 550);
    assert_eq!(body["practice_ratio"]["total_minutes"], 1000);
}

#[tokio::test]
async fn v2_coverage_reports_plc_l3_gap() {
    let app = seeded_app().await;
    let resp = app.oneshot(get("/versions/v2/coverage")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json(resp).await;
    let gaps = body["gaps"].as_array().unwrap();
    assert_eq!(gaps.len(), 1);
    assert_eq!(gaps[0]["skill_code"], seed::SKILL_PLC_L3);
    assert_eq!(gaps[0]["severity"], "critical");
    assert_eq!(gaps[0]["affected_roles"][0], seed::ROLE_SM_01);
    assert_eq!(
        gaps[0]["affected_paths"][0]["path"],
        serde_json::json!([seed::ROLE_SM_01, seed::SKILL_PLC_L3])
    );
    assert_eq!(body["practice_ratio"]["percent"], 20);
}

#[tokio::test]
async fn diff_v1_to_v2_shows_ratio_drop_and_affected_path() {
    let app = seeded_app().await;
    let resp = app.oneshot(get("/diff?from=v1&to=v2")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json(resp).await;
    assert_eq!(body["practice_ratio"]["delta_percent"], -35);
    assert_eq!(body["practice_ratio"]["from_percent"], 55);
    assert_eq!(body["practice_ratio"]["to_percent"], 20);
    let changes = body["coverage_changes"].as_array().unwrap();
    let plc = changes
        .iter()
        .find(|c| c["skill_code"] == seed::SKILL_PLC_L3)
        .unwrap();
    assert_eq!(plc["removed_courses"][0], seed::COURSE_LAB_220);
    assert_eq!(body["affected_paths"][0]["gap_skill"], seed::SKILL_PLC_L3);
    assert_eq!(body["affected_paths"][0]["role_code"], seed::ROLE_SM_01);
}

#[tokio::test]
async fn cyclic_import_is_rejected_with_400() {
    let app = seeded_app().await;
    let mut catalog = seed::catalog_v1();
    catalog.version = "v-cycle".to_string();
    catalog.skills = vec![Skill {
        code: "SKILL-LOOP".into(),
        name: "loop".into(),
        level: 1,
    }];
    catalog.skill_deps = vec![SkillDep {
        skill_code: "SKILL-LOOP".into(),
        requires_code: "SKILL-LOOP".into(),
    }];
    catalog.courses = vec![];
    catalog.outcomes = vec![];
    catalog.prereqs = vec![];
    catalog.role_skills = vec![];
    let value = serde_json::to_value(&catalog).unwrap();

    let resp = app.oneshot(post("/versions", &value)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let body = json(resp).await;
    let errors = body["validation"]["errors"].as_array().unwrap();
    assert!(
        errors
            .iter()
            .any(|e| e["type"] == "cycle" && e["graph"] == "capability")
    );
}

#[tokio::test]
async fn valid_import_then_conflict_and_404() {
    let app = seeded_app().await;

    // 缺失版本 -> 404
    let resp = app
        .clone()
        .oneshot(get("/versions/nope/coverage"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    let mut catalog = seed::catalog_v1();
    catalog.version = "v3".to_string();
    let value = serde_json::to_value(&catalog).unwrap();

    let resp = app
        .clone()
        .oneshot(post("/versions", &value))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    // 再次导入同版本 -> 409
    let resp = app.oneshot(post("/versions", &value)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn publish_is_idempotently_conflicting() {
    let app = seeded_app().await;
    let resp = app
        .clone()
        .oneshot(post("/versions/v2/publish", &serde_json::json!({})))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json(resp).await;
    assert_eq!(body["status"], "published");

    // 重复发布 -> 409（已发布版本不可修改）
    let resp = app
        .oneshot(post("/versions/v2/publish", &serde_json::json!({})))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn derive_only_from_published() {
    let app = seeded_app().await;

    // 从已发布 v1 派生 -> 201
    let resp = app
        .clone()
        .oneshot(post(
            "/versions/v1/derive",
            &serde_json::json!({ "new_version": "v1x" }),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = json(resp).await;
    assert_eq!(body["version"], "v1x");
    assert_eq!(body["derived_from"], "v1");

    // 从草稿 v2 派生 -> 409
    let resp = app
        .oneshot(post(
            "/versions/v2/derive",
            &serde_json::json!({ "new_version": "v2x" }),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn concurrent_publish_only_one_wins() {
    let app = seeded_app().await;

    // 先准备一个新草稿 v9。
    let mut draft: Catalog = seed::catalog_v1();
    draft.version = "v9".to_string();
    let value = serde_json::to_value(&draft).unwrap();
    let resp = app
        .clone()
        .oneshot(post("/versions", &value))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    // 两个请求并发发布同一版本。
    let app2 = app.clone();
    let req1 = post("/versions/v9/publish", &serde_json::json!({}));
    let req2 = post("/versions/v9/publish", &serde_json::json!({}));
    let (r1, r2) = tokio::join!(app.oneshot(req1), app2.oneshot(req2));
    let (s1, s2) = (r1.unwrap().status(), r2.unwrap().status());

    let ok = [s1, s2].iter().filter(|s| **s == StatusCode::OK).count();
    let conflict = [s1, s2]
        .iter()
        .filter(|s| **s == StatusCode::CONFLICT)
        .count();
    assert_eq!(ok, 1, "exactly one publish must succeed: {s1} {s2}");
    assert_eq!(conflict, 1, "the loser must see 409: {s1} {s2}");
}
