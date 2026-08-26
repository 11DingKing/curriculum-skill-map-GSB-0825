//! Version diffing: compare two catalog versions and report what changed in
//! skills, course coverage, practice ratio and affected role paths.

use crate::coverage::{self, CoverageReport, PracticeRatio};
use crate::graph::roles_requiring_skill;
use crate::model::CatalogVersion;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// How coverage of a single skill changed between versions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageChange {
    pub skill_code: String,
    pub added_courses: BTreeSet<String>,
    pub removed_courses: BTreeSet<String>,
    /// True if the skill was covered in `from` but uncovered in `to`.
    pub newly_gapped: bool,
    /// True if the skill was uncovered in `from` but covered in `to`.
    pub newly_covered: bool,
}

/// How the practice ratio changed between versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeRatioChange {
    pub from: PracticeRatio,
    pub to: PracticeRatio,
    pub practice_percent_delta: i32,
}

/// A role path impacted by a change between versions, carrying the role code
/// and the skill whose coverage changed along the path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffectedRolePath {
    pub role_code: String,
    pub skill_code: String,
    pub reason: String,
}

/// The complete diff between two catalog versions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionDiff {
    pub from_version: String,
    pub to_version: String,
    pub added_skills: BTreeSet<String>,
    pub removed_skills: BTreeSet<String>,
    pub coverage_changes: Vec<CoverageChange>,
    pub practice_ratio_change: PracticeRatioChange,
    pub affected_role_paths: Vec<AffectedRolePath>,
}

fn skill_set(catalog: &CatalogVersion) -> BTreeSet<String> {
    catalog.skills.iter().map(|s| s.code.clone()).collect()
}

fn course_coverage_set(
    catalog: &CatalogVersion,
) -> std::collections::BTreeMap<String, BTreeSet<String>> {
    let mut map: std::collections::BTreeMap<String, BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for (course, skill) in &catalog.course_skill_mappings {
        map.entry(skill.clone()).or_default().insert(course.clone());
    }
    map
}

/// Compare two catalog versions and produce a structured diff.
///
/// `from` is the older version, `to` is the newer version.
pub fn diff(from: &CatalogVersion, to: &CatalogVersion) -> VersionDiff {
    let from_skills = skill_set(from);
    let to_skills = skill_set(to);

    let added_skills: BTreeSet<String> = to_skills.difference(&from_skills).cloned().collect();
    let removed_skills: BTreeSet<String> = from_skills.difference(&to_skills).cloned().collect();

    let from_cov = course_coverage_set(from);
    let to_cov = course_coverage_set(to);

    // Consider skills present in either version for coverage changes.
    let mut all_skills: BTreeSet<String> = BTreeSet::new();
    all_skills.extend(from_skills.iter().cloned());
    all_skills.extend(to_skills.iter().cloned());

    let mut coverage_changes: Vec<CoverageChange> = Vec::new();
    for skill in &all_skills {
        let from_courses = from_cov.get(skill).cloned().unwrap_or_default();
        let to_courses = to_cov.get(skill).cloned().unwrap_or_default();
        let added_courses: BTreeSet<String> =
            to_courses.difference(&from_courses).cloned().collect();
        let removed_courses: BTreeSet<String> =
            from_courses.difference(&to_courses).cloned().collect();

        let was_covered = !from_courses.is_empty();
        let is_covered = !to_courses.is_empty();
        let newly_gapped = was_covered && !is_covered;
        let newly_covered = !was_covered && is_covered;

        if !added_courses.is_empty()
            || !removed_courses.is_empty()
            || newly_gapped
            || newly_covered
            || added_skills.contains(skill)
            || removed_skills.contains(skill)
        {
            coverage_changes.push(CoverageChange {
                skill_code: skill.clone(),
                added_courses,
                removed_courses,
                newly_gapped,
                newly_covered,
            });
        }
    }
    coverage_changes.sort_by(|a, b| a.skill_code.cmp(&b.skill_code));

    let from_ratio = coverage::compute_practice_ratio(from);
    let to_ratio = coverage::compute_practice_ratio(to);
    let practice_ratio_change = PracticeRatioChange {
        from: from_ratio,
        to: to_ratio,
        practice_percent_delta: i32::try_from(to_ratio.practice_percent).unwrap_or(0)
            - i32::try_from(from_ratio.practice_percent).unwrap_or(0),
    };

    // Determine affected role paths. A role path is affected when:
    //  - a skill it requires was removed,
    //  - a skill it requires was added,
    //  - coverage of a skill it requires changed (new gap or new coverage).
    let mut affected: Vec<AffectedRolePath> = Vec::new();
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();

    let push_if_needed = |affected: &mut Vec<AffectedRolePath>,
                          seen: &mut BTreeSet<(String, String)>,
                          catalog: &CatalogVersion,
                          skill: &str,
                          reason: &str| {
        for role in roles_requiring_skill(catalog, skill) {
            let key = (role.clone(), skill.to_string());
            if seen.insert(key) {
                affected.push(AffectedRolePath {
                    role_code: role,
                    skill_code: skill.to_string(),
                    reason: reason.to_string(),
                });
            }
        }
    };

    for skill in &removed_skills {
        push_if_needed(
            &mut affected,
            &mut seen,
            from,
            skill,
            "skill removed from catalog",
        );
    }
    for skill in &added_skills {
        push_if_needed(
            &mut affected,
            &mut seen,
            to,
            skill,
            "skill added to catalog",
        );
    }
    for change in &coverage_changes {
        if change.newly_gapped {
            push_if_needed(
                &mut affected,
                &mut seen,
                to,
                &change.skill_code,
                "skill became uncovered (practice coverage removed)",
            );
        }
        if change.newly_covered {
            push_if_needed(
                &mut affected,
                &mut seen,
                to,
                &change.skill_code,
                "skill became covered",
            );
        }
    }
    affected.sort_by(|a, b| {
        a.role_code
            .cmp(&b.role_code)
            .then_with(|| a.skill_code.cmp(&b.skill_code))
    });

    VersionDiff {
        from_version: from.id.clone(),
        to_version: to.id.clone(),
        added_skills,
        removed_skills,
        coverage_changes,
        practice_ratio_change,
        affected_role_paths: affected,
    }
}

/// Convenience: compute coverage reports for both versions alongside the diff.
pub fn diff_with_coverage(
    from: &CatalogVersion,
    to: &CatalogVersion,
) -> (VersionDiff, CoverageReport, CoverageReport) {
    let d = diff(from, to);
    let from_report = coverage::compute_coverage(from);
    let to_report = coverage::compute_coverage(to);
    (d, from_report, to_report)
}
