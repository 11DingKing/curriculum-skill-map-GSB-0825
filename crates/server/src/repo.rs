//! Repository abstraction and the in-memory implementation.
//!
//! The [`CatalogRepository`] trait is the only contract the HTTP layer depends
//! on. The PostgreSQL adapter in [`crate::pg`] also implements it. The trait
//! uses native async-fn-in-traits (stable since Rust 1.75).

use crate::error::{ApiError, ApiResult};
use curriculum_domain::graph;
use curriculum_domain::model::{CatalogInput, CatalogVersion, VersionStatus};
use std::collections::BTreeMap;
use std::sync::Mutex;
use uuid::Uuid;

/// Persistence contract for catalog versions.
pub trait CatalogRepository: Send + Sync {
    fn create_version(
        &self,
        input: CatalogInput,
    ) -> impl Future<Output = ApiResult<CatalogVersion>> + Send;
    fn get_version(
        &self,
        id: &str,
    ) -> impl Future<Output = ApiResult<Option<CatalogVersion>>> + Send;
    fn list_versions(&self) -> impl Future<Output = ApiResult<Vec<CatalogVersion>>> + Send;
    fn publish_version(&self, id: &str) -> impl Future<Output = ApiResult<CatalogVersion>> + Send;
    fn derive_version(
        &self,
        parent_id: &str,
        input: CatalogInput,
    ) -> impl Future<Output = ApiResult<CatalogVersion>> + Send;
}

/// Convert a [`CatalogInput`] into a stored [`CatalogVersion`], running graph
/// validation first. This is shared by all repository backends.
pub fn build_version(
    id: String,
    input: CatalogInput,
    forced_status: VersionStatus,
) -> ApiResult<CatalogVersion> {
    let version = CatalogVersion {
        id,
        label: input.label,
        status: forced_status,
        derived_from: input.derived_from,
        created_at: now_iso8601(),
        skills: input.skills,
        roles: input.roles,
        courses: input.courses,
        standards: input.standards,
        role_skill_edges: input.role_skill_edges,
        skill_prereq_edges: input.skill_prereq_edges,
        course_skill_mappings: input.course_skill_mappings,
    };
    graph::validate(&version).map_err(|errs| {
        ApiError::Validation(
            errs.into_iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("; "),
        )
    })?;
    Ok(version)
}

fn now_iso8601() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// Thread-safe in-memory repository, seeded with the smart-manufacturing
/// fixtures. Used for tests and as the zero-config default backend.
#[derive(Default)]
pub struct InMemoryRepo {
    inner: Mutex<BTreeMap<String, CatalogVersion>>,
}

impl InMemoryRepo {
    /// Create a new empty in-memory repository.
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(BTreeMap::new()),
        }
    }

    /// Create a repository pre-seeded with published v1 and draft v2.
    pub fn seeded() -> Self {
        let repo = Self::new();
        {
            let mut guard = repo.inner.lock().expect("repo mutex poisoned");
            let v1 = curriculum_domain::fixture::v1_version(Uuid::new_v4().to_string());
            let v2 =
                curriculum_domain::fixture::v2_version(Uuid::new_v4().to_string(), v1.id.clone());
            guard.insert(v1.id.clone(), v1);
            guard.insert(v2.id.clone(), v2);
        }
        repo
    }

    fn insert(&self, mut version: CatalogVersion) -> ApiResult<CatalogVersion> {
        let mut guard = self.inner.lock().expect("repo mutex poisoned");
        if guard.values().any(|v| v.label == version.label) {
            return Err(ApiError::VersionExists(version.label));
        }
        if version.id.is_empty() {
            version.id = Uuid::new_v4().to_string();
        }
        guard.insert(version.id.clone(), version.clone());
        Ok(version)
    }
}

impl CatalogRepository for InMemoryRepo {
    async fn create_version(&self, input: CatalogInput) -> ApiResult<CatalogVersion> {
        let version = build_version(Uuid::new_v4().to_string(), input, VersionStatus::Draft)?;
        self.insert(version)
    }

    async fn get_version(&self, id: &str) -> ApiResult<Option<CatalogVersion>> {
        let guard = self.inner.lock().expect("repo mutex poisoned");
        Ok(guard.get(id).cloned())
    }

    async fn list_versions(&self) -> ApiResult<Vec<CatalogVersion>> {
        let guard = self.inner.lock().expect("repo mutex poisoned");
        Ok(guard.values().cloned().collect())
    }

    async fn publish_version(&self, id: &str) -> ApiResult<CatalogVersion> {
        let mut guard = self.inner.lock().expect("repo mutex poisoned");
        let version = guard
            .get_mut(id)
            .ok_or_else(|| ApiError::NotFound(id.to_string()))?;
        if version.status == VersionStatus::Published {
            return Err(ApiError::AlreadyPublished(id.to_string()));
        }
        version.status = VersionStatus::Published;
        Ok(version.clone())
    }

    async fn derive_version(
        &self,
        parent_id: &str,
        input: CatalogInput,
    ) -> ApiResult<CatalogVersion> {
        let parent = {
            let guard = self.inner.lock().expect("repo mutex poisoned");
            guard
                .get(parent_id)
                .cloned()
                .ok_or_else(|| ApiError::NotFound(parent_id.to_string()))?
        };
        if parent.status != VersionStatus::Published {
            return Err(ApiError::ParentNotPublished(parent_id.to_string()));
        }
        let mut input = input;
        input.derived_from = Some(parent.id.clone());
        let version = build_version(Uuid::new_v4().to_string(), input, VersionStatus::Draft)?;
        self.insert(version)
    }
}
