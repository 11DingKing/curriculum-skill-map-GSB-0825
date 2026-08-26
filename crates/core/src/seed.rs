//! 内置智能制造夹具：岗位 `ROLE-SM-01`、能力 `PLC-L3`、课程 `COURSE-PLC-201`
//! 与 `COURSE-LAB-220`。
//!
//! - v1：覆盖完整，实践占比 55%（实践 550 分钟 / 总计 1000 分钟）。
//! - v2：从 v1 派生，删除 `COURSE-LAB-220 -> PLC-L3` 的成果映射，
//!   `PLC-L3` 出现 critical 缺口、岗位 `ROLE-SM-01` 受影响，实践占比降至 20%。

use crate::model::{
    Catalog, Course, CourseOutcome, Prereq, Role, RoleSkill, Skill, SkillDep, Standard,
    StandardSkill,
};

pub const ROLE_SM_01: &str = "ROLE-SM-01";
pub const SKILL_PLC_L2: &str = "PLC-L2";
pub const SKILL_PLC_L3: &str = "PLC-L3";
pub const COURSE_PLC_201: &str = "COURSE-PLC-201";
pub const COURSE_LAB_220: &str = "COURSE-LAB-220";
pub const STD_IEC_61131: &str = "STD-IEC-61131-3";

fn role() -> Role {
    Role {
        code: ROLE_SM_01.to_string(),
        name: "智能制造系统集成工程师".to_string(),
        description: "负责智能产线 PLC 编程、调试与系统集成".to_string(),
    }
}

fn skills() -> Vec<Skill> {
    vec![
        Skill {
            code: SKILL_PLC_L2.to_string(),
            name: "PLC 应用基础".to_string(),
            level: 2,
        },
        Skill {
            code: SKILL_PLC_L3.to_string(),
            name: "PLC 编程与产线调试".to_string(),
            level: 3,
        },
    ]
}

fn courses() -> Vec<Course> {
    vec![
        Course {
            code: COURSE_PLC_201.to_string(),
            name: "PLC 原理与应用".to_string(),
            theory_minutes: 400,
            practice_minutes: 100,
        },
        Course {
            code: COURSE_LAB_220.to_string(),
            name: "智能制造 PLC 综合实训".to_string(),
            theory_minutes: 50,
            practice_minutes: 450,
        },
    ]
}

fn standards() -> Vec<Standard> {
    vec![Standard {
        code: STD_IEC_61131.to_string(),
        name: "IEC 61131-3 可编程控制器编程语言标准".to_string(),
    }]
}

/// v1：完整覆盖版本。
pub fn catalog_v1() -> Catalog {
    Catalog {
        version: "v1".to_string(),
        derived_from: None,
        roles: vec![role()],
        skills: skills(),
        role_skills: vec![RoleSkill {
            role_code: ROLE_SM_01.to_string(),
            skill_code: SKILL_PLC_L3.to_string(),
        }],
        skill_deps: vec![SkillDep {
            skill_code: SKILL_PLC_L3.to_string(),
            requires_code: SKILL_PLC_L2.to_string(),
        }],
        courses: courses(),
        outcomes: vec![
            CourseOutcome {
                course_code: COURSE_PLC_201.to_string(),
                skill_code: SKILL_PLC_L2.to_string(),
            },
            CourseOutcome {
                course_code: COURSE_LAB_220.to_string(),
                skill_code: SKILL_PLC_L3.to_string(),
            },
        ],
        prereqs: vec![Prereq {
            course_code: COURSE_LAB_220.to_string(),
            requires_code: COURSE_PLC_201.to_string(),
        }],
        standards: standards(),
        standard_skills: vec![
            StandardSkill {
                standard_code: STD_IEC_61131.to_string(),
                skill_code: SKILL_PLC_L2.to_string(),
            },
            StandardSkill {
                standard_code: STD_IEC_61131.to_string(),
                skill_code: SKILL_PLC_L3.to_string(),
            },
        ],
    }
}

/// v2：删除 LAB 实训对 `PLC-L3` 的成果映射后的改版。
pub fn catalog_v2() -> Catalog {
    let mut c = catalog_v1();
    c.version = "v2".to_string();
    c.derived_from = Some("v1".to_string());
    c.outcomes.retain(|o| o.course_code != COURSE_LAB_220);
    c
}
