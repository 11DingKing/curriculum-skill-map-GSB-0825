//! 覆盖计算：每项毕业能力由哪些课程覆盖、能力缺口（含严重度与受影响岗位路径）、
//! 以及实践学时比例（整数分钟、四舍五入）。

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::graph::capability_graph;
use crate::model::Catalog;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Major,
    Critical,
}

impl Severity {
    fn rank(self) -> u8 {
        match self {
            Severity::Major => 1,
            Severity::Critical => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillCoverage {
    pub skill_code: String,
    /// 覆盖该能力的课程（去重、升序）；同一课程对同一能力的重复映射只计一次。
    pub course_codes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RolePath {
    pub role_code: String,
    /// 从岗位到缺口能力的最短路径，如 `["ROLE-SM-01", "PLC-L3"]`。
    pub path: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillGap {
    pub skill_code: String,
    pub severity: Severity,
    pub affected_roles: Vec<String>,
    pub affected_paths: Vec<RolePath>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeRatio {
    pub practice_minutes: u64,
    pub theory_minutes: u64,
    pub total_minutes: u64,
    /// 可计入毕业要求的课程：至少有一条课程成果映射的课程。
    pub counted_courses: Vec<String>,
    /// 实践占比百分比，整数分钟计算、四舍五入（half-up）。
    pub percent: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageReport {
    pub version: String,
    pub skill_coverage: Vec<SkillCoverage>,
    /// 缺口按 severity 降序、skill_code 升序稳定排列。
    pub gaps: Vec<SkillGap>,
    pub practice_ratio: PracticeRatio,
}

/// 实践占比百分比：`practice / total`，整数分钟、四舍五入（half-up）。
///
/// 公式：`(practice * 100 + total / 2) / total`；`total == 0` 时返回 0。
pub fn practice_percent(practice: u64, total: u64) -> u8 {
    if total == 0 {
        0
    } else {
        ((practice * 100 + total / 2) / total) as u8
    }
}

/// 计算一个版本的完整覆盖报告。
///
/// 复杂度 O((V + E) log V)（集合操作基于 BTreeMap/Set），无 I/O。
pub fn coverage_report(catalog: &Catalog) -> CoverageReport {
    let graph = capability_graph(catalog);

    // 课程成果：skill -> courses（同一课程对同一能力的重复映射只计一次）。
    let mut covers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut courses_with_outcome: BTreeSet<String> = BTreeSet::new();
    for o in &catalog.outcomes {
        covers
            .entry(o.skill_code.clone())
            .or_default()
            .insert(o.course_code.clone());
        courses_with_outcome.insert(o.course_code.clone());
    }

    // 实践/理论分钟：分母为所有可计入毕业要求（有成果映射）的课程分钟，每门课只计一次。
    let mut practice = 0u64;
    let mut theory = 0u64;
    let mut counted_courses: Vec<String> = Vec::new();
    for course in &catalog.courses {
        if courses_with_outcome.contains(&course.code) {
            counted_courses.push(course.code.clone());
            practice += u64::from(course.practice_minutes);
            theory += u64::from(course.theory_minutes);
        }
    }
    counted_courses.sort();
    let total = practice + theory;

    // 每项能力的覆盖课程。
    let mut skill_coverage: Vec<SkillCoverage> = catalog
        .skills
        .iter()
        .map(|s| {
            let course_codes = covers.get(&s.code).into_iter().flatten().cloned().collect();
            SkillCoverage {
                skill_code: s.code.clone(),
                course_codes,
            }
        })
        .collect();
    skill_coverage.sort_by(|a, b| a.skill_code.cmp(&b.skill_code));

    // 岗位要求闭包：角色沿岗位能力图正向可达的全部能力（每个岗位只 BFS 一次）。
    let role_reach: Vec<(String, std::collections::HashSet<String>)> = catalog
        .roles
        .iter()
        .map(|r| (r.code.clone(), graph.reachable(&r.code)))
        .collect();

    let mut gaps: Vec<SkillGap> = Vec::new();
    for skill in &catalog.skills {
        let covered = covers.get(&skill.code).is_some_and(|c| !c.is_empty());
        if covered {
            continue;
        }

        let mut direct = false;
        let mut affected: Vec<(String, Vec<String>)> = Vec::new();
        for (role_code, reach) in &role_reach {
            if !reach.contains(&skill.code) {
                continue;
            }
            let path = graph
                .shortest_path(role_code, &skill.code)
                .unwrap_or_else(|| vec![role_code.clone(), skill.code.clone()]);
            if path.len() == 2 {
                direct = true;
            }
            affected.push((role_code.clone(), path));
        }
        if affected.is_empty() {
            continue; // 无人要求的未覆盖能力由校验阶段作为孤立能力告警
        }
        affected.sort_by(|a, b| a.0.cmp(&b.0));

        let severity = if direct {
            Severity::Critical
        } else {
            Severity::Major
        };
        gaps.push(SkillGap {
            skill_code: skill.code.clone(),
            severity,
            affected_roles: affected.iter().map(|(r, _)| r.clone()).collect(),
            affected_paths: affected
                .into_iter()
                .map(|(role_code, path)| RolePath { role_code, path })
                .collect(),
        });
    }

    // 稳定排序：severity 降序、skill_code 升序。
    gaps.sort_by(|a, b| {
        b.severity
            .rank()
            .cmp(&a.severity.rank())
            .then_with(|| a.skill_code.cmp(&b.skill_code))
    });

    CoverageReport {
        version: catalog.version.clone(),
        skill_coverage,
        gaps,
        practice_ratio: PracticeRatio {
            practice_minutes: practice,
            theory_minutes: theory,
            total_minutes: total,
            counted_courses,
            percent: practice_percent(practice, total),
        },
    }
}
