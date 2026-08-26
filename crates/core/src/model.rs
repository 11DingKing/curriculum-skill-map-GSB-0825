//! 领域模型：一个 `catalog_version` 快照中的岗位能力图、课程成果、先修图与外部标准。

use serde::{Deserialize, Serialize};

/// 一个培养方案版本（不可变快照）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalog {
    /// 版本号，例如 `v1`、`v2`，全局唯一。
    pub version: String,
    /// 派生来源版本；首个版本为 `None`。
    #[serde(default)]
    pub derived_from: Option<String>,
    #[serde(default)]
    pub roles: Vec<Role>,
    #[serde(default)]
    pub skills: Vec<Skill>,
    /// 岗位 → 能力 边。
    #[serde(default)]
    pub role_skills: Vec<RoleSkill>,
    /// 能力 → 先修能力 边（能力进阶图）。
    #[serde(default)]
    pub skill_deps: Vec<SkillDep>,
    #[serde(default)]
    pub courses: Vec<Course>,
    /// 课程成果：课程 → 能力 的覆盖映射。
    #[serde(default)]
    pub outcomes: Vec<CourseOutcome>,
    /// 课程 → 先修课程 边（先修图）。
    #[serde(default)]
    pub prereqs: Vec<Prereq>,
    /// 外部行业标准。
    #[serde(default)]
    pub standards: Vec<Standard>,
    /// 外部标准 → 能力 的对标边。
    #[serde(default)]
    pub standard_skills: Vec<StandardSkill>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Role {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skill {
    pub code: String,
    pub name: String,
    /// 能力层级，1-4（L1 入门 … L4 专家）。
    pub level: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleSkill {
    pub role_code: String,
    pub skill_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillDep {
    /// 高阶能力。
    pub skill_code: String,
    /// 它依赖的低阶能力。
    pub requires_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Course {
    pub code: String,
    pub name: String,
    /// 理论学时（分钟，整数）。
    pub theory_minutes: u32,
    /// 实践学时（分钟，整数）。
    pub practice_minutes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourseOutcome {
    pub course_code: String,
    pub skill_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prereq {
    /// 后续课程。
    pub course_code: String,
    /// 先修课程。
    pub requires_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Standard {
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandardSkill {
    pub standard_code: String,
    pub skill_code: String,
}
