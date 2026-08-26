//! SQLx / PostgreSQL 16 适配器。
//!
//! 全部使用运行时查询（`sqlx::query`，非 `query!` 宏），因此**编译、测试、
//! 启动都不需要数据库连接或 Docker**；仅当设置了 `DATABASE_URL` 时才连库。
//! 迁移通过 `sqlx::migrate!` 内嵌，启动时自动执行。

use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Row};

use curriculum_core::{
    Catalog, Course, CourseOutcome, Prereq, Role, RoleSkill, Skill, SkillDep, Standard,
    StandardSkill,
};

use crate::repo::{CatalogRepo, RepoError, VersionInfo, VersionStatus};

pub struct PgRepo {
    pool: PgPool,
}

impl PgRepo {
    /// 连接 PostgreSQL 并执行内嵌迁移。
    pub async fn connect(database_url: &str) -> Result<Self, sqlx::Error> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .connect(database_url)
            .await?;
        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .map_err(|e| sqlx::Error::Protocol(format!("migration failed: {e}")))?;
        Ok(Self { pool })
    }
}

trait RepoResultExt<T> {
    fn map_repo(self) -> Result<T, RepoError>;
}

impl<T> RepoResultExt<T> for Result<T, sqlx::Error> {
    fn map_repo(self) -> Result<T, RepoError> {
        self.map_err(|e| match &e {
            sqlx::Error::Database(db) if db.is_unique_violation() => RepoError::Conflict,
            sqlx::Error::RowNotFound => RepoError::NotFound,
            other => RepoError::Other(other.to_string()),
        })
    }
}

impl CatalogRepo for PgRepo {
    async fn insert_catalog(
        &self,
        catalog: &Catalog,
        status: VersionStatus,
    ) -> Result<(), RepoError> {
        let mut tx = self.pool.begin().await.map_repo()?;

        sqlx::query(
            "INSERT INTO catalog_versions (version, status, derived_from) VALUES ($1, $2, $3)",
        )
        .bind(&catalog.version)
        .bind(status.as_str())
        .bind(catalog.derived_from.as_deref())
        .execute(&mut *tx)
        .await
        .map_repo()?;

        for r in &catalog.roles {
            sqlx::query(
                "INSERT INTO roles (version, code, name, description) VALUES ($1,$2,$3,$4)",
            )
            .bind(&catalog.version)
            .bind(&r.code)
            .bind(&r.name)
            .bind(&r.description)
            .execute(&mut *tx)
            .await
            .map_repo()?;
        }
        for s in &catalog.skills {
            sqlx::query("INSERT INTO skills (version, code, name, level) VALUES ($1,$2,$3,$4)")
                .bind(&catalog.version)
                .bind(&s.code)
                .bind(&s.name)
                .bind(i32::from(s.level))
                .execute(&mut *tx)
                .await
                .map_repo()?;
        }
        for c in &catalog.courses {
            sqlx::query(
                "INSERT INTO courses (version, code, name, theory_minutes, practice_minutes) \
                 VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(&catalog.version)
            .bind(&c.code)
            .bind(&c.name)
            .bind(i32::try_from(c.theory_minutes).unwrap_or(i32::MAX))
            .bind(i32::try_from(c.practice_minutes).unwrap_or(i32::MAX))
            .execute(&mut *tx)
            .await
            .map_repo()?;
        }
        for s in &catalog.standards {
            sqlx::query("INSERT INTO standards (version, code, name) VALUES ($1,$2,$3)")
                .bind(&catalog.version)
                .bind(&s.code)
                .bind(&s.name)
                .execute(&mut *tx)
                .await
                .map_repo()?;
        }

        for e in &catalog.role_skills {
            sqlx::query(
                "INSERT INTO role_skills (version, role_code, skill_code) VALUES ($1,$2,$3)",
            )
            .bind(&catalog.version)
            .bind(&e.role_code)
            .bind(&e.skill_code)
            .execute(&mut *tx)
            .await
            .map_repo()?;
        }
        for e in &catalog.skill_deps {
            sqlx::query(
                "INSERT INTO skill_deps (version, skill_code, requires_code) VALUES ($1,$2,$3)",
            )
            .bind(&catalog.version)
            .bind(&e.skill_code)
            .bind(&e.requires_code)
            .execute(&mut *tx)
            .await
            .map_repo()?;
        }
        for o in &catalog.outcomes {
            sqlx::query(
                "INSERT INTO course_outcomes (version, course_code, skill_code) VALUES ($1,$2,$3)",
            )
            .bind(&catalog.version)
            .bind(&o.course_code)
            .bind(&o.skill_code)
            .execute(&mut *tx)
            .await
            .map_repo()?;
        }
        for p in &catalog.prereqs {
            sqlx::query(
                "INSERT INTO prereqs (version, course_code, requires_code) VALUES ($1,$2,$3)",
            )
            .bind(&catalog.version)
            .bind(&p.course_code)
            .bind(&p.requires_code)
            .execute(&mut *tx)
            .await
            .map_repo()?;
        }
        for e in &catalog.standard_skills {
            sqlx::query(
                "INSERT INTO standard_skills (version, standard_code, skill_code) VALUES ($1,$2,$3)",
            )
            .bind(&catalog.version)
            .bind(&e.standard_code)
            .bind(&e.skill_code)
            .execute(&mut *tx)
            .await
            .map_repo()?;
        }

        tx.commit().await.map_repo()?;
        Ok(())
    }

    async fn get_catalog(
        &self,
        version: &str,
    ) -> Result<Option<(Catalog, VersionStatus)>, RepoError> {
        let row =
            sqlx::query("SELECT status, derived_from FROM catalog_versions WHERE version = $1")
                .bind(version)
                .fetch_optional(&self.pool)
                .await
                .map_repo()?;
        let Some(row) = row else {
            return Ok(None);
        };
        let status_str: String = row.try_get("status").map_repo()?;
        let status = VersionStatus::parse(&status_str)
            .ok_or_else(|| RepoError::Other(format!("unknown status: {status_str}")))?;
        let derived_from: Option<String> = row.try_get("derived_from").map_repo()?;

        let roles = sqlx::query(
            "SELECT code, name, description FROM roles WHERE version = $1 ORDER BY code",
        )
        .bind(version)
        .fetch_all(&self.pool)
        .await
        .map_repo()?
        .into_iter()
        .map(|r| Role {
            code: r.try_get("code").unwrap_or_default(),
            name: r.try_get("name").unwrap_or_default(),
            description: r.try_get("description").unwrap_or_default(),
        })
        .collect();
        let skills =
            sqlx::query("SELECT code, name, level FROM skills WHERE version = $1 ORDER BY code")
                .bind(version)
                .fetch_all(&self.pool)
                .await
                .map_repo()?
                .into_iter()
                .map(|r| Skill {
                    code: r.try_get("code").unwrap_or_default(),
                    name: r.try_get("name").unwrap_or_default(),
                    level: r.try_get::<i32, _>("level").unwrap_or_default() as u8,
                })
                .collect();
        let courses = sqlx::query(
            "SELECT code, name, theory_minutes, practice_minutes FROM courses WHERE version = $1 ORDER BY code",
        )
        .bind(version)
        .fetch_all(&self.pool)
        .await
        .map_repo()?
        .into_iter()
        .map(|r| Course {
            code: r.try_get("code").unwrap_or_default(),
            name: r.try_get("name").unwrap_or_default(),
            theory_minutes: r.try_get::<i32, _>("theory_minutes").unwrap_or_default() as u32,
            practice_minutes: r.try_get::<i32, _>("practice_minutes").unwrap_or_default() as u32,
        })
        .collect();
        let standards =
            sqlx::query("SELECT code, name FROM standards WHERE version = $1 ORDER BY code")
                .bind(version)
                .fetch_all(&self.pool)
                .await
                .map_repo()?
                .into_iter()
                .map(|r| Standard {
                    code: r.try_get("code").unwrap_or_default(),
                    name: r.try_get("name").unwrap_or_default(),
                })
                .collect();

        let role_skills = sqlx::query(
            "SELECT role_code, skill_code FROM role_skills WHERE version = $1 ORDER BY role_code, skill_code",
        )
        .bind(version)
        .fetch_all(&self.pool)
        .await
        .map_repo()?
        .into_iter()
        .map(|r| RoleSkill {
            role_code: r.try_get("role_code").unwrap_or_default(),
            skill_code: r.try_get("skill_code").unwrap_or_default(),
        })
        .collect();
        let skill_deps = sqlx::query(
            "SELECT skill_code, requires_code FROM skill_deps WHERE version = $1 ORDER BY skill_code, requires_code",
        )
        .bind(version)
        .fetch_all(&self.pool)
        .await
        .map_repo()?
        .into_iter()
        .map(|r| SkillDep {
            skill_code: r.try_get("skill_code").unwrap_or_default(),
            requires_code: r.try_get("requires_code").unwrap_or_default(),
        })
        .collect();
        let outcomes = sqlx::query(
            "SELECT course_code, skill_code FROM course_outcomes WHERE version = $1 ORDER BY course_code, skill_code",
        )
        .bind(version)
        .fetch_all(&self.pool)
        .await
        .map_repo()?
        .into_iter()
        .map(|r| CourseOutcome {
            course_code: r.try_get("course_code").unwrap_or_default(),
            skill_code: r.try_get("skill_code").unwrap_or_default(),
        })
        .collect();
        let prereqs = sqlx::query(
            "SELECT course_code, requires_code FROM prereqs WHERE version = $1 ORDER BY course_code, requires_code",
        )
        .bind(version)
        .fetch_all(&self.pool)
        .await
        .map_repo()?
        .into_iter()
        .map(|r| Prereq {
            course_code: r.try_get("course_code").unwrap_or_default(),
            requires_code: r.try_get("requires_code").unwrap_or_default(),
        })
        .collect();
        let standard_skills = sqlx::query(
            "SELECT standard_code, skill_code FROM standard_skills WHERE version = $1 ORDER BY standard_code, skill_code",
        )
        .bind(version)
        .fetch_all(&self.pool)
        .await
        .map_repo()?
        .into_iter()
        .map(|r| StandardSkill {
            standard_code: r.try_get("standard_code").unwrap_or_default(),
            skill_code: r.try_get("skill_code").unwrap_or_default(),
        })
        .collect();

        Ok(Some((
            Catalog {
                version: version.to_string(),
                derived_from,
                roles,
                skills,
                role_skills,
                skill_deps,
                courses,
                outcomes,
                prereqs,
                standards,
                standard_skills,
            },
            status,
        )))
    }

    async fn list_versions(&self) -> Result<Vec<VersionInfo>, RepoError> {
        let rows = sqlx::query(
            "SELECT version, status, derived_from FROM catalog_versions ORDER BY version",
        )
        .fetch_all(&self.pool)
        .await
        .map_repo()?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let status_str: String = row.try_get("status").map_repo()?;
            out.push(VersionInfo {
                version: row.try_get("version").map_repo()?,
                status: VersionStatus::parse(&status_str)
                    .ok_or_else(|| RepoError::Other(format!("unknown status: {status_str}")))?,
                derived_from: row.try_get("derived_from").map_repo()?,
            });
        }
        Ok(out)
    }

    async fn publish(&self, version: &str) -> Result<VersionStatus, RepoError> {
        let result = sqlx::query(
            "UPDATE catalog_versions SET status = 'published', published_at = now() \
             WHERE version = $1 AND status = 'draft'",
        )
        .bind(version)
        .execute(&self.pool)
        .await
        .map_repo()?;
        if result.rows_affected() == 1 {
            return Ok(VersionStatus::Published);
        }
        // 区分 404（版本不存在）与 409（已发布）。
        let exists = sqlx::query("SELECT 1 AS one FROM catalog_versions WHERE version = $1")
            .bind(version)
            .fetch_optional(&self.pool)
            .await
            .map_repo()?;
        if exists.is_some() {
            Err(RepoError::Conflict)
        } else {
            Err(RepoError::NotFound)
        }
    }
}
