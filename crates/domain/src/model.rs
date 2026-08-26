use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Proficiency level for a skill, from awareness (L1) to expert (L5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SkillLevel {
    L1,
    L2,
    L3,
    L4,
    L5,
}

/// Lifecycle status of a catalog version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VersionStatus {
    Draft,
    Published,
}

/// A competency / skill that may be required by a role and covered by a course.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skill {
    pub code: String,
    pub name: String,
    pub description: String,
    pub level: SkillLevel,
}

/// A job role that requires skills.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Role {
    pub code: String,
    pub name: String,
    pub description: String,
}

/// A course with theory and practice minutes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Course {
    pub code: String,
    pub name: String,
    pub theory_minutes: u32,
    pub practice_minutes: u32,
}

/// An external industry standard (e.g. an IEC or national standard) that
/// references a skill, kept for traceability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndustryStandard {
    pub id: String,
    pub name: String,
    pub external_ref: String,
    pub skill_code: String,
}

/// A directed edge in the role-competency graph: `role_code` requires `skill_code`.
pub type RoleSkillEdge = (String, String);

/// A directed edge in the prerequisite graph: `skill_code` has prerequisite `prereq_code`.
pub type SkillPrereqEdge = (String, String);

/// A mapping: `course_code` covers `skill_code`.
pub type CourseSkillMapping = (String, String);

/// An immutable snapshot of a complete curriculum catalog at a given version.
///
/// Two directed graphs live here:
/// * the **role-competency graph** (role → skill), and
/// * the **prerequisite graph** (skill → prerequisite skill).
///
/// Both are validated for reference completeness and acyclicity on import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogVersion {
    pub id: String,
    pub label: String,
    pub status: VersionStatus,
    pub derived_from: Option<String>,
    pub created_at: String,

    pub skills: Vec<Skill>,
    pub roles: Vec<Role>,
    pub courses: Vec<Course>,
    pub standards: Vec<IndustryStandard>,

    pub role_skill_edges: Vec<RoleSkillEdge>,
    pub skill_prereq_edges: Vec<SkillPrereqEdge>,
    pub course_skill_mappings: Vec<CourseSkillMapping>,
}

/// Input payload for creating a new catalog version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogInput {
    pub label: String,
    pub derived_from: Option<String>,
    pub skills: Vec<Skill>,
    pub roles: Vec<Role>,
    pub courses: Vec<Course>,
    pub standards: Vec<IndustryStandard>,
    pub role_skill_edges: Vec<RoleSkillEdge>,
    pub skill_prereq_edges: Vec<SkillPrereqEdge>,
    pub course_skill_mappings: Vec<CourseSkillMapping>,
}

/// Result of validating a catalog's graphs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedCatalog<'a> {
    pub catalog: &'a CatalogVersion,
    pub(crate) skill_codes: BTreeSet<String>,
    pub(crate) role_codes: BTreeSet<String>,
    pub(crate) course_codes: BTreeSet<String>,
}

impl<'a> ValidatedCatalog<'a> {
    pub fn skill_codes(&self) -> &BTreeSet<String> {
        &self.skill_codes
    }
    pub fn role_codes(&self) -> &BTreeSet<String> {
        &self.role_codes
    }
    pub fn course_codes(&self) -> &BTreeSet<String> {
        &self.course_codes
    }
}

impl CatalogVersion {
    /// Build the indexed set of codes used for reference validation.
    pub fn index_codes(&self) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
        let skills: BTreeSet<String> = self.skills.iter().map(|s| s.code.clone()).collect();
        let roles: BTreeSet<String> = self.roles.iter().map(|r| r.code.clone()).collect();
        let courses: BTreeSet<String> = self.courses.iter().map(|c| c.code.clone()).collect();
        (skills, roles, courses)
    }
}
