//! 导入校验：节点唯一性、边的引用完整性、两张图的无环性与孤立能力告警。

use serde::{Deserialize, Serialize};

use crate::graph::{capability_graph, prereq_graph};
use crate::model::Catalog;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    Role,
    Skill,
    Course,
    Standard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    RoleSkill,
    SkillDep,
    CourseOutcome,
    Prereq,
    StandardSkill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphKind {
    /// 岗位能力图（岗位→能力、能力→先修能力）。
    Capability,
    /// 课程先修图（课程→先修课程）。
    Prerequisite,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ValidationError {
    DuplicateNode {
        kind: NodeKind,
        code: String,
    },
    DanglingReference {
        edge: EdgeKind,
        from: String,
        to: String,
    },
    Cycle {
        graph: GraphKind,
        path: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ValidationWarning {
    /// 能力没有任何岗位要求、也没有被其他能力依赖。
    OrphanSkill { code: String },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationReport {
    pub errors: Vec<ValidationError>,
    pub warnings: Vec<ValidationWarning>,
}

impl ValidationReport {
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }
}

fn duplicates(codes: &[String]) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    let mut dups = std::collections::BTreeSet::new();
    for code in codes {
        if !seen.insert(code.clone()) {
            dups.insert(code.clone());
        }
    }
    dups.into_iter().collect()
}

/// 校验一个待导入的版本快照。
///
/// 复杂度 O(V + E)：建集合、查引用、DFS/BFS 均为线性。
pub fn validate(catalog: &Catalog) -> ValidationReport {
    let mut errors = Vec::new();

    let role_codes: Vec<String> = catalog.roles.iter().map(|r| r.code.clone()).collect();
    let skill_codes: Vec<String> = catalog.skills.iter().map(|s| s.code.clone()).collect();
    let course_codes: Vec<String> = catalog.courses.iter().map(|c| c.code.clone()).collect();
    let standard_codes: Vec<String> = catalog.standards.iter().map(|s| s.code.clone()).collect();

    for code in duplicates(&role_codes) {
        errors.push(ValidationError::DuplicateNode {
            kind: NodeKind::Role,
            code,
        });
    }
    for code in duplicates(&skill_codes) {
        errors.push(ValidationError::DuplicateNode {
            kind: NodeKind::Skill,
            code,
        });
    }
    for code in duplicates(&course_codes) {
        errors.push(ValidationError::DuplicateNode {
            kind: NodeKind::Course,
            code,
        });
    }
    for code in duplicates(&standard_codes) {
        errors.push(ValidationError::DuplicateNode {
            kind: NodeKind::Standard,
            code,
        });
    }

    let roles: std::collections::BTreeSet<&str> = role_codes.iter().map(String::as_str).collect();
    let skills: std::collections::BTreeSet<&str> = skill_codes.iter().map(String::as_str).collect();
    let courses: std::collections::BTreeSet<&str> =
        course_codes.iter().map(String::as_str).collect();
    let standards: std::collections::BTreeSet<&str> =
        standard_codes.iter().map(String::as_str).collect();

    let mut check_ref = |edge: EdgeKind, from: &str, to: &str, from_ok: bool, to_ok: bool| {
        if !from_ok || !to_ok {
            errors.push(ValidationError::DanglingReference {
                edge,
                from: from.to_string(),
                to: to.to_string(),
            });
        }
    };

    for e in &catalog.role_skills {
        check_ref(
            EdgeKind::RoleSkill,
            &e.role_code,
            &e.skill_code,
            roles.contains(e.role_code.as_str()),
            skills.contains(e.skill_code.as_str()),
        );
    }
    for e in &catalog.skill_deps {
        check_ref(
            EdgeKind::SkillDep,
            &e.skill_code,
            &e.requires_code,
            skills.contains(e.skill_code.as_str()),
            skills.contains(e.requires_code.as_str()),
        );
    }
    for e in &catalog.outcomes {
        check_ref(
            EdgeKind::CourseOutcome,
            &e.course_code,
            &e.skill_code,
            courses.contains(e.course_code.as_str()),
            skills.contains(e.skill_code.as_str()),
        );
    }
    for e in &catalog.prereqs {
        check_ref(
            EdgeKind::Prereq,
            &e.course_code,
            &e.requires_code,
            courses.contains(e.course_code.as_str()),
            courses.contains(e.requires_code.as_str()),
        );
    }
    for e in &catalog.standard_skills {
        check_ref(
            EdgeKind::StandardSkill,
            &e.standard_code,
            &e.skill_code,
            standards.contains(e.standard_code.as_str()),
            skills.contains(e.skill_code.as_str()),
        );
    }

    // 环检测：图解析会把悬空端点也登记为节点，但引用错误已在上面记录；
    // 环检测对整图进行，互不影响。
    for path in capability_graph(catalog).cycles() {
        errors.push(ValidationError::Cycle {
            graph: GraphKind::Capability,
            path,
        });
    }
    for path in prereq_graph(catalog).cycles() {
        errors.push(ValidationError::Cycle {
            graph: GraphKind::Prerequisite,
            path,
        });
    }

    // 孤立能力：无入边（没有岗位要求、也没有被高阶能力依赖）。
    let mut required: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    for e in &catalog.role_skills {
        required.insert(e.skill_code.as_str());
    }
    for e in &catalog.skill_deps {
        required.insert(e.requires_code.as_str());
    }
    let mut warnings = Vec::new();
    for skill in &catalog.skills {
        if !required.contains(skill.code.as_str()) {
            warnings.push(ValidationWarning::OrphanSkill {
                code: skill.code.clone(),
            });
        }
    }

    errors.sort_by_key(error_key);
    ValidationReport { errors, warnings }
}

fn error_key(e: &ValidationError) -> String {
    match e {
        ValidationError::DuplicateNode { kind, code } => format!("0:{kind:?}:{code}"),
        ValidationError::DanglingReference { edge, from, to } => {
            format!("1:{edge:?}:{from}:{to}")
        }
        ValidationError::Cycle { graph, path } => format!("2:{graph:?}:{}", path.join(",")),
    }
}
