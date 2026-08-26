//! PostgreSQL / SQLx implementation of [`CatalogRepository`].
//!
//! Catalog versions are stored as a JSONB blob plus a few indexed columns
//! (`status`, `label`) for querying and concurrency control. The publish
//! operation is an atomic `UPDATE … WHERE status = 'Draft'` so that two
//! concurrent publish requests cannot both succeed.

use crate::error::{ApiError, ApiResult};
use crate::repo::{CatalogRepository, build_version};
use curriculum_domain::model::{CatalogInput, CatalogVersion, VersionStatus};
use sqlx::postgres::{PgPool, PgPoolOptions};
use uuid::Uuid;

/// PostgreSQL-backed repository.
#[derive(Clone)]
pub struct PgRepo {
    pool: PgPool,
}

impl PgRepo {
    /// Connect to the database and run migrations.
    pub async fn connect(database_url: &str) -> ApiResult<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect(database_url)
            .await
            .map_err(|e| ApiError::Database(e.to_string()))?;
        sqlx::migrate!("../../migrations")
            .run(&pool)
            .await
            .map_err(|e| ApiError::Database(format!("migration failed: {e}")))?;
        Ok(Self { pool })
    }

    /// Seed the database with the built-in fixtures if not already present.
    pub async fn seed_fixtures(&self) -> ApiResult<()> {
        let v1 = curriculum_domain::fixture::v1_version(Uuid::new_v4().to_string());
        let v2 = curriculum_domain::fixture::v2_version(Uuid::new_v4().to_string(), v1.id.clone());
        for version in [v1, v2] {
            let exists: Option<(String,)> =
                sqlx::query_as("SELECT id FROM catalog_versions WHERE label = $1")
                    .bind(&version.label)
                    .fetch_optional(&self.pool)
                    .await
                    .map_err(|e| ApiError::Database(e.to_string()))?;
            if exists.is_none() {
                let data = serde_json::to_value(&version).expect("serialize version");
                sqlx::query(
                    "INSERT INTO catalog_versions (id, label, status, derived_from, created_at, data)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(&version.id)
                .bind(&version.label)
                .bind(status_str(version.status))
                .bind(&version.derived_from)
                .bind(&version.created_at)
                .bind(&data)
                .execute(&self.pool)
                .await
                .map_err(|e| ApiError::Database(e.to_string()))?;
            }
        }
        Ok(())
    }
}

fn status_str(s: VersionStatus) -> &'static str {
    match s {
        VersionStatus::Draft => "Draft",
        VersionStatus::Published => "Published",
    }
}

fn parse_status(s: &str) -> VersionStatus {
    match s {
        "Published" => VersionStatus::Published,
        _ => VersionStatus::Draft,
    }
}

fn row_to_version(row: &PgVersionRow) -> ApiResult<CatalogVersion> {
    let mut version: CatalogVersion =
        serde_json::from_value(row.data.clone()).map_err(|e| ApiError::Database(e.to_string()))?;
    version.status = parse_status(&row.status);
    Ok(version)
}

#[derive(sqlx::FromRow)]
struct PgVersionRow {
    status: String,
    data: serde_json::Value,
}

impl CatalogRepository for PgRepo {
    async fn create_version(&self, input: CatalogInput) -> ApiResult<CatalogVersion> {
        let version = build_version(Uuid::new_v4().to_string(), input, VersionStatus::Draft)?;
        let label = version.label.clone();
        let data = serde_json::to_value(&version).expect("serialize version");
        sqlx::query(
            "INSERT INTO catalog_versions (id, label, status, derived_from, created_at, data)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&version.id)
        .bind(&version.label)
        .bind(status_str(version.status))
        .bind(&version.derived_from)
        .bind(&version.created_at)
        .bind(&data)
        .execute(&self.pool)
        .await
        .map_err(|e| {
            if let Some(db) = e.as_database_error()
                && db.is_unique_violation()
            {
                return ApiError::VersionExists(label);
            }
            ApiError::Database(e.to_string())
        })?;
        Ok(version)
    }

    async fn get_version(&self, id: &str) -> ApiResult<Option<CatalogVersion>> {
        let row: Option<PgVersionRow> =
            sqlx::query_as("SELECT status, data FROM catalog_versions WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ApiError::Database(e.to_string()))?;
        row.as_ref().map(row_to_version).transpose()
    }

    async fn list_versions(&self) -> ApiResult<Vec<CatalogVersion>> {
        let rows: Vec<PgVersionRow> =
            sqlx::query_as("SELECT status, data FROM catalog_versions ORDER BY created_at")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ApiError::Database(e.to_string()))?;
        rows.iter().map(row_to_version).collect()
    }

    async fn publish_version(&self, id: &str) -> ApiResult<CatalogVersion> {
        // Atomic compare-and-set: only flip Draft -> Published.
        let row: Option<PgVersionRow> = sqlx::query_as(
            "UPDATE catalog_versions
                SET status = 'Published',
                    data = jsonb_set(data, '{status}', '\"Published\"')
              WHERE id = $1 AND status = 'Draft'
            RETURNING status, data",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;

        match row {
            Some(r) => row_to_version(&r),
            None => {
                // Either the version doesn't exist, or it was already published.
                let exists: Option<(String,)> =
                    sqlx::query_as("SELECT id FROM catalog_versions WHERE id = $1")
                        .bind(id)
                        .fetch_optional(&self.pool)
                        .await
                        .map_err(|e| ApiError::Database(e.to_string()))?;
                match exists {
                    Some(_) => Err(ApiError::AlreadyPublished(id.to_string())),
                    None => Err(ApiError::NotFound(id.to_string())),
                }
            }
        }
    }

    async fn derive_version(
        &self,
        parent_id: &str,
        input: CatalogInput,
    ) -> ApiResult<CatalogVersion> {
        let parent = self
            .get_version(parent_id)
            .await?
            .ok_or_else(|| ApiError::NotFound(parent_id.to_string()))?;
        if parent.status != VersionStatus::Published {
            return Err(ApiError::ParentNotPublished(parent_id.to_string()));
        }
        let mut input = input;
        input.derived_from = Some(parent.id);
        self.create_version(input).await
    }
}
