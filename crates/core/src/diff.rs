//! 版本比较：能力增减、覆盖课程变化、实践学时比例变化、受影响岗位路径。

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::coverage::{Severity, coverage_report};
use crate::model::Catalog;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageChange {
    pub skill_code: String,
    pub added_courses: Vec<String>,
    pub removed_courses: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatioChange {
    pub from_percent: u8,
    pub to_percent: u8,
    /// `to - from`，负数表示实践占比被压缩。
    pub delta_percent: i32,
    pub from_practice_minutes: u64,
    pub from_total_minutes: u64,
    pub to_practice_minutes: u64,
    pub to_total_minutes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffectedPath {
    pub role_code: String,
    pub path: Vec<String>,
    pub gap_skill: String,
    pub severity: Severity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionDiff {
    pub from_version: String,
    pub to_version: String,
    pub added_skills: Vec<String>,
    pub removed_skills: Vec<String>,
    pub coverage_changes: Vec<CoverageChange>,
    pub practice_ratio: RatioChange,
    /// 目标版本中仍有缺口、受影响的岗位路径（severity 降序、岗位与能力升序）。
    pub affected_paths: Vec<AffectedPath>,
}

fn coverage_map(catalog: &Catalog) -> std::collections::BTreeMap<String, BTreeSet<String>> {
    let mut map: std::collections::BTreeMap<String, BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for o in &catalog.outcomes {
        map.entry(o.skill_code.clone())
            .or_default()
            .insert(o.course_code.clone());
    }
    map
}

/// 比较两个版本快照。复杂度 O(N log N)，N 为两版节点/边数量之和。
pub fn diff(from: &Catalog, to: &Catalog) -> VersionDiff {
    let from_skills: BTreeSet<&str> = from.skills.iter().map(|s| s.code.as_str()).collect();
    let to_skills: BTreeSet<&str> = to.skills.iter().map(|s| s.code.as_str()).collect();

    let added_skills: Vec<String> = to_skills
        .difference(&from_skills)
        .map(|s| s.to_string())
        .collect();
    let removed_skills: Vec<String> = from_skills
        .difference(&to_skills)
        .map(|s| s.to_string())
        .collect();

    let from_cov = coverage_map(from);
    let to_cov = coverage_map(to);

    let mut coverage_changes: Vec<CoverageChange> = Vec::new();
    for skill in from_skills.intersection(&to_skills) {
        let empty = BTreeSet::new();
        let before = from_cov.get(*skill).unwrap_or(&empty);
        let after = to_cov.get(*skill).unwrap_or(&empty);
        let added_courses: Vec<String> = after.difference(before).map(String::to_string).collect();
        let removed_courses: Vec<String> =
            before.difference(after).map(String::to_string).collect();
        if !added_courses.is_empty() || !removed_courses.is_empty() {
            coverage_changes.push(CoverageChange {
                skill_code: skill.to_string(),
                added_courses,
                removed_courses,
            });
        }
    }

    let from_report = coverage_report(from);
    let to_report = coverage_report(to);
    let rp = &from_report.practice_ratio;
    let rq = &to_report.practice_ratio;

    let mut affected_paths: Vec<AffectedPath> = to_report
        .gaps
        .iter()
        .flat_map(|gap| {
            gap.affected_paths.iter().map(move |p| AffectedPath {
                role_code: p.role_code.clone(),
                path: p.path.clone(),
                gap_skill: gap.skill_code.clone(),
                severity: gap.severity,
            })
        })
        .collect();
    affected_paths.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.role_code.cmp(&b.role_code))
            .then_with(|| a.gap_skill.cmp(&b.gap_skill))
            .then_with(|| a.path.cmp(&b.path))
    });

    VersionDiff {
        from_version: from.version.clone(),
        to_version: to.version.clone(),
        added_skills,
        removed_skills,
        coverage_changes,
        practice_ratio: RatioChange {
            from_percent: rp.percent,
            to_percent: rq.percent,
            delta_percent: i32::from(rq.percent) - i32::from(rp.percent),
            from_practice_minutes: rp.practice_minutes,
            from_total_minutes: rp.total_minutes,
            to_practice_minutes: rq.practice_minutes,
            to_total_minutes: rq.total_minutes,
        },
        affected_paths,
    }
}
