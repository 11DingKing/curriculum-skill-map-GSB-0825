//! 持久化端口：`CatalogRepo` trait（由内存实现与 SQLx/Postgres 实现各自适配）。
//!
//! 该端口只引用 `curriculum_core` 的公开类型；core 不反向依赖本 crate。

use std::collections::HashMap;
use std::future::Future;
use std::sync::Mutex;

use curriculum_core::Catalog;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VersionStatus {
    Draft,
    Published,
}

impl VersionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            VersionStatus::Draft => "draft",
            VersionStatus::Published => "published",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "draft" => Some(VersionStatus::Draft),
            "published" => Some(VersionStatus::Published),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct VersionInfo {
    pub version: String,
    pub status: VersionStatus,
    pub derived_from: Option<String>,
}

#[derive(Debug, Error)]
pub enum RepoError {
    #[error("version not found")]
    NotFound,
    #[error("version already exists or already published")]
    Conflict,
    #[error("storage error: {0}")]
    Other(String),
}

/// 版本快照存储端口。所有方法都是短事务；实现需保证并发安全。
pub trait CatalogRepo: Send + Sync {
    /// 插入一个新版本快照；版本号已存在时返回 `Conflict`。
    fn insert_catalog(
        &self,
        catalog: &Catalog,
        status: VersionStatus,
    ) -> impl Future<Output = Result<(), RepoError>> + Send;

    fn get_catalog(
        &self,
        version: &str,
    ) -> impl Future<Output = Result<Option<(Catalog, VersionStatus)>, RepoError>> + Send;

    fn list_versions(&self) -> impl Future<Output = Result<Vec<VersionInfo>, RepoError>> + Send;

    /// 把草稿置为已发布。草稿不存在返回 `NotFound`；已发布返回 `Conflict`。
    /// 必须是原子 compare-and-set（两个并发发布只有一个成功）。
    fn publish(
        &self,
        version: &str,
    ) -> impl Future<Output = Result<VersionStatus, RepoError>> + Send;
}

struct Record {
    catalog: Catalog,
    status: VersionStatus,
}

/// 进程内内存存储：测试与 `cargo run`（未设置 `DATABASE_URL`）时使用，无需 Docker。
#[derive(Default)]
pub struct InMemoryRepo {
    inner: Mutex<HashMap<String, Record>>,
}

impl InMemoryRepo {
    pub fn new() -> Self {
        Self::default()
    }
}

impl CatalogRepo for InMemoryRepo {
    async fn insert_catalog(
        &self,
        catalog: &Catalog,
        status: VersionStatus,
    ) -> Result<(), RepoError> {
        let mut guard = self.inner.lock().expect("repo mutex poisoned");
        if guard.contains_key(&catalog.version) {
            return Err(RepoError::Conflict);
        }
        guard.insert(
            catalog.version.clone(),
            Record {
                catalog: catalog.clone(),
                status,
            },
        );
        Ok(())
    }

    async fn get_catalog(
        &self,
        version: &str,
    ) -> Result<Option<(Catalog, VersionStatus)>, RepoError> {
        let guard = self.inner.lock().expect("repo mutex poisoned");
        Ok(guard.get(version).map(|r| (r.catalog.clone(), r.status)))
    }

    async fn list_versions(&self) -> Result<Vec<VersionInfo>, RepoError> {
        let guard = self.inner.lock().expect("repo mutex poisoned");
        let mut infos: Vec<VersionInfo> = guard
            .values()
            .map(|r| VersionInfo {
                version: r.catalog.version.clone(),
                status: r.status,
                derived_from: r.catalog.derived_from.clone(),
            })
            .collect();
        infos.sort_by(|a, b| a.version.cmp(&b.version));
        Ok(infos)
    }

    async fn publish(&self, version: &str) -> Result<VersionStatus, RepoError> {
        let mut guard = self.inner.lock().expect("repo mutex poisoned");
        let Some(record) = guard.get_mut(version) else {
            return Err(RepoError::NotFound);
        };
        match record.status {
            VersionStatus::Published => Err(RepoError::Conflict),
            VersionStatus::Draft => {
                record.status = VersionStatus::Published;
                Ok(VersionStatus::Published)
            }
        }
    }
}
