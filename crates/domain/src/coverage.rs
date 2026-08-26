//! Coverage computation, gap analysis and practice/theory ratio.
//!
//! All arithmetic is integer-based (minutes as `u64`) to avoid floating-point
//! rounding drift across versions.

use crate::graph::{roles_requiring_skill, skills_required_by_role};
use crate::model::CatalogVersion;
use indexmap::IndexSet;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A single skill that is required by at least one role but not covered by
/// any course.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillGap {
    pub skill_code: String,
    /// Number of distinct roles that transitively require this skill.
    /// Higher means more severe.
    pub severity: u32,
    /// The roles affected by this gap.
    pub affected_roles: BTreeSet<String>,
}

/// Coverage of a single skill by courses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillCoverage {
    pub skill_code: String,
    /// Distinct course codes that cover this skill (duplicates removed).
    pub covering_courses: BTreeSet<String>,
    /// Roles that transitively require this skill.
    pub required_by_roles: BTreeSet<String>,
    /// True when at least one course covers this skill.
    pub covered: bool,
}

/// Practice / theory ratio for a catalog version.
///
/// The denominator is the sum of theory + practice minutes of every course
/// that covers at least one graduation-required skill. The numerator is the
/// practice-minutes portion of those same courses. Duplicate course-skill
/// mappings do not cause a course to be counted twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeRatio {
    pub practice_minutes: u64,
    pub theory_minutes: u64,
    pub total_minutes: u64,
    /// `practice_minutes * 100 / total_minutes`, rounded down.
    pub practice_percent: u32,
}

/// The full coverage report for a validated catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageReport {
    pub skill_coverage: Vec<SkillCoverage>,
    pub gaps: Vec<SkillGap>,
    pub practice_ratio: PracticeRatio,
}

/// Deduplicate course-skill mappings: the same course mapping to the same
/// skill only counts once. Returns a map skill -> set of courses.
pub fn dedup_course_skill_map(catalog: &CatalogVersion) -> BTreeMap<String, IndexSet<String>> {
    let mut map: BTreeMap<String, IndexSet<String>> = BTreeMap::new();
    for (course, skill) in &catalog.course_skill_mappings {
        map.entry(skill.clone()).or_default().insert(course.clone());
    }
    map
}

/// Return the set of skills that are required by at least one role
/// (transitively, following the prerequisite graph).
pub fn graduation_required_skills(catalog: &CatalogVersion) -> BTreeSet<String> {
    let mut required: BTreeSet<String> = BTreeSet::new();
    for role in &catalog.roles {
        let reqs = skills_required_by_role(catalog, &role.code);
        required.extend(reqs);
    }
    required
}

/// Compute the set of courses that "count toward graduation": courses that
/// cover at least one graduation-required skill. A course appears at most
/// once regardless of how many mappings it has.
pub fn graduation_counting_courses(catalog: &CatalogVersion) -> BTreeSet<String> {
    let required = graduation_required_skills(catalog);
    let mut courses: BTreeSet<String> = BTreeSet::new();
    for (course, skill) in &catalog.course_skill_mappings {
        if required.contains(skill) {
            courses.insert(course.clone());
        }
    }
    courses
}

/// Compute the practice ratio using integer minutes.
pub fn compute_practice_ratio(catalog: &CatalogVersion) -> PracticeRatio {
    let counting = graduation_counting_courses(catalog);
    let mut practice: u64 = 0;
    let mut theory: u64 = 0;
    for course in &catalog.courses {
        if counting.contains(&course.code) {
            practice += u64::from(course.practice_minutes);
            theory += u64::from(course.theory_minutes);
        }
    }
    let total = practice + theory;
    let percent = if total == 0 {
        0
    } else {
        ((practice * 100) / total) as u32
    };
    PracticeRatio {
        practice_minutes: practice,
        theory_minutes: theory,
        total_minutes: total,
        practice_percent: percent,
    }
}

/// Build the full coverage report: per-skill coverage, gaps (sorted by
/// severity descending then `skill_code` ascending), and practice ratio.
pub fn compute_coverage(catalog: &CatalogVersion) -> CoverageReport {
    let coverage_map = dedup_course_skill_map(catalog);
    let required = graduation_required_skills(catalog);

    let mut skill_coverage: Vec<SkillCoverage> = Vec::new();
    let mut gaps: Vec<SkillGap> = Vec::new();

    for skill_code in &required {
        let covering_courses: BTreeSet<String> = coverage_map
            .get(skill_code)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default();
        let required_by_roles = roles_requiring_skill(catalog, skill_code);
        let covered = !covering_courses.is_empty();

        skill_coverage.push(SkillCoverage {
            skill_code: skill_code.clone(),
            covering_courses: covering_courses.clone(),
            required_by_roles: required_by_roles.clone(),
            covered,
        });

        if !covered {
            gaps.push(SkillGap {
                skill_code: skill_code.clone(),
                severity: required_by_roles.len() as u32,
                affected_roles: required_by_roles,
            });
        }
    }

    // Stable ordering: severity descending, then skill_code ascending.
    gaps.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.skill_code.cmp(&b.skill_code))
    });
    skill_coverage.sort_by(|a, b| a.skill_code.cmp(&b.skill_code));

    let practice_ratio = compute_practice_ratio(catalog);

    CoverageReport {
        skill_coverage,
        gaps,
        practice_ratio,
    }
}
