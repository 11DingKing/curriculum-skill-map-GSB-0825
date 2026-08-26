//! # curriculum-domain
//!
//! I/O-free core of the curriculum-skill-map service. It contains:
//!
//! * [`model`] — owned domain types (`CatalogVersion`, `Skill`, `Course`, …).
//! * [`graph`] — reference validation, cycle detection (iterative DFS),
//!   topological sort (Kahn's algorithm), and transitive traversal of the
//!   role-competency and prerequisite graphs.
//! * [`coverage`] — per-skill course coverage, gap analysis (sorted by
//!   severity desc / skill_code asc), and integer-minute practice ratio.
//! * [`diff`] — version comparison: added/removed skills, coverage changes,
//!   practice-ratio delta and affected role paths.
//! * [`fixture`] — the built-in smart-manufacturing v1/v2 dataset.
//!
//! The HTTP and SQL adapters depend only on this crate's public interface;
//! this crate never depends on Axum, SQLx or Tokio.

pub mod coverage;
pub mod diff;
pub mod fixture;
pub mod graph;
pub mod model;

pub use coverage::{
    CoverageReport, PracticeRatio, SkillCoverage, SkillGap, compute_coverage,
    compute_practice_ratio,
};
pub use diff::{VersionDiff, diff, diff_with_coverage};
pub use graph::{
    GraphError, detect_cycle, roles_requiring_skill, skills_required_by_role, topological_sort,
    validate,
};
pub use model::{
    CatalogInput, CatalogVersion, Course, IndustryStandard, Role, Skill, SkillLevel,
    ValidatedCatalog, VersionStatus,
};
