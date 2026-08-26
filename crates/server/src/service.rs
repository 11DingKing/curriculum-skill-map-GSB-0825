//! 应用服务：编排 core 的无 I/O 领域逻辑与 `CatalogRepo` 端口。
//! HTTP 层只调用本服务，不直接接触任何存储细节。

use curriculum_core::{
    Catalog, CoverageReport, ValidationReport, VersionDiff, coverage_report, derive_catalog, diff,
    validate,
};
use thiserror::Error;

use crate::repo::{CatalogRepo, RepoError, VersionInfo, VersionStatus};

#[derive(Debug, Error)]
pub enum ServiceError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("invalid catalog")]
    Invalid(ValidationReport),
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("internal error: {0}")]
    Internal(String),
}

impl From<RepoError> for ServiceError {
    fn from(e: RepoError) -> Self {
        match e {
            RepoError::NotFound => ServiceError::NotFound("version not found".to_string()),
            RepoError::Conflict => ServiceError::Conflict("version already exists".to_string()),
            RepoError::Other(msg) => ServiceError::Internal(msg),
        }
    }
}

pub struct Service<R> {
    repo: R,
}

impl<R: CatalogRepo> Service<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    /// 导入新版本：先跑引用完整性 + 双图无环校验，通过后以草稿落库。
    pub async fn import(
        &self,
        catalog: Catalog,
    ) -> Result<(ValidationReport, VersionInfo), ServiceError> {
        if catalog.version.trim().is_empty() {
            return Err(ServiceError::BadRequest("version must be non-empty".into()));
        }
        let report = validate(&catalog);
        if !report.is_valid() {
            return Err(ServiceError::Invalid(report));
        }
        self.repo
            .insert_catalog(&catalog, VersionStatus::Draft)
            .await?;
        Ok((
            report,
            VersionInfo {
                version: catalog.version,
                status: VersionStatus::Draft,
                derived_from: catalog.derived_from,
            },
        ))
    }

    pub async fn list(&self) -> Result<Vec<VersionInfo>, ServiceError> {
        Ok(self.repo.list_versions().await?)
    }

    pub async fn get(&self, version: &str) -> Result<Catalog, ServiceError> {
        self.repo
            .get_catalog(version)
            .await?
            .map(|(c, _)| c)
            .ok_or_else(|| ServiceError::NotFound(version.to_string()))
    }

    /// 发布草稿：原子 compare-and-set；并发发布只有一个成功。
    pub async fn publish(&self, version: &str) -> Result<VersionInfo, ServiceError> {
        match self.repo.publish(version).await {
            Ok(status) => Ok(VersionInfo {
                version: version.to_string(),
                status,
                derived_from: self
                    .repo
                    .get_catalog(version)
                    .await?
                    .and_then(|(c, _)| c.derived_from),
            }),
            Err(RepoError::NotFound) => Err(ServiceError::NotFound(version.to_string())),
            Err(RepoError::Conflict) => Err(ServiceError::Conflict(format!(
                "version {version} is already published"
            ))),
            Err(e) => Err(e.into()),
        }
    }

    /// 从**已发布**版本派生下一版草稿。
    pub async fn derive(&self, from: &str, new_version: String) -> Result<Catalog, ServiceError> {
        if new_version.trim().is_empty() {
            return Err(ServiceError::BadRequest(
                "new_version must be non-empty".into(),
            ));
        }
        let (base, status) = self
            .repo
            .get_catalog(from)
            .await?
            .ok_or_else(|| ServiceError::NotFound(from.to_string()))?;
        if status != VersionStatus::Published {
            return Err(ServiceError::Conflict(format!(
                "can only derive from a published version; {from} is {}",
                status.as_str()
            )));
        }
        let derived = derive_catalog(&base, new_version);
        self.repo
            .insert_catalog(&derived, VersionStatus::Draft)
            .await?;
        Ok(derived)
    }

    pub async fn coverage(&self, version: &str) -> Result<CoverageReport, ServiceError> {
        let catalog = self.get(version).await?;
        Ok(coverage_report(&catalog))
    }

    pub async fn diff(&self, from: &str, to: &str) -> Result<VersionDiff, ServiceError> {
        let a = self.get(from).await?;
        let b = self.get(to).await?;
        Ok(diff(&a, &b))
    }

    /// 启动时播种：内置智能制造夹具 v1（已发布）与 v2（删除 LAB 映射的草稿）。
    pub async fn seed_fixture(&self) -> Result<(), ServiceError> {
        if !self.repo.list_versions().await?.is_empty() {
            return Ok(());
        }
        let v1 = curriculum_core::seed::catalog_v1();
        let v2 = curriculum_core::seed::catalog_v2();
        self.repo
            .insert_catalog(&v1, VersionStatus::Published)
            .await?;
        self.repo.insert_catalog(&v2, VersionStatus::Draft).await?;
        Ok(())
    }
}
