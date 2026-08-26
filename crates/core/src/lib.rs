//! # curriculum-core
//!
//! 版本化课程能力映射的**纯领域库**：图解析、环检测、引用完整性校验、
//! 覆盖计算与版本 diff 全部无 I/O，不依赖任何 HTTP/SQL 类型。
//! HTTP 与 SQL adapter 只依赖本 crate 的公开接口，依赖方向单向。

pub mod coverage;
pub mod diff;
pub mod graph;
pub mod model;
pub mod seed;
pub mod validate;

pub use coverage::{
    CoverageReport, PracticeRatio, RolePath, Severity, SkillCoverage, SkillGap, coverage_report,
    practice_percent,
};
pub use diff::{AffectedPath, CoverageChange, RatioChange, VersionDiff, diff};
pub use graph::{DiGraph, capability_graph, prereq_graph};
pub use model::{
    Catalog, Course, CourseOutcome, Prereq, Role, RoleSkill, Skill, SkillDep, Standard,
    StandardSkill,
};
pub use validate::{
    EdgeKind, GraphKind, NodeKind, ValidationError, ValidationReport, ValidationWarning, validate,
};

/// 从一个已存在的快照派生下一版：深拷贝并改版本号/来源；默认不带任何成果删除，
/// 调用方（或导入接口）在派生副本上修改后作为新版本导入。
pub fn derive_catalog(base: &Catalog, new_version: impl Into<String>) -> Catalog {
    let mut copy = base.clone();
    copy.version = new_version.into();
    copy.derived_from = Some(base.version.clone());
    copy
}
