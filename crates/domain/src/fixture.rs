//! Built-in smart-manufacturing fixture data used for seeding and tests.
//!
//! * **v1** — complete coverage of `PLC-L3` with a 55% practice ratio.
//! * **v2** — derived from v1 with the `COURSE-LAB-220 -> PLC-L3` mapping
//!   removed, producing an explicit `PLC-L3` gap that affects `ROLE-SM-01`.

use crate::model::{
    CatalogInput, CatalogVersion, Course, IndustryStandard, Role, Skill, SkillLevel, VersionStatus,
};

/// Role code for the smart-manufacturing fixture.
pub const ROLE_SM_01: &str = "ROLE-SM-01";
/// The L3 PLC skill whose coverage is the focus of the fixture.
pub const SKILL_PLC_L3: &str = "PLC-L3";
/// The L2 PLC prerequisite skill.
pub const SKILL_PLC_L2: &str = "PLC-L2";
/// Theory-heavy PLC course covering the L2 prerequisite.
pub const COURSE_PLC_201: &str = "COURSE-PLC-201";
/// Lab course covering L3 in v1, removed in v2.
pub const COURSE_LAB_220: &str = "COURSE-LAB-220";

fn skills() -> Vec<Skill> {
    vec![
        Skill {
            code: SKILL_PLC_L2.to_string(),
            name: "PLC Programming Fundamentals".to_string(),
            description: "Basic ladder logic and PLC hardware familiarity.".to_string(),
            level: SkillLevel::L2,
        },
        Skill {
            code: SKILL_PLC_L3.to_string(),
            name: "PLC Systems Integration".to_string(),
            description: "Integrate PLCs with HMI, sensors and actuators.".to_string(),
            level: SkillLevel::L3,
        },
    ]
}

fn roles() -> Vec<Role> {
    vec![Role {
        code: ROLE_SM_01.to_string(),
        name: "Smart Manufacturing Technician".to_string(),
        description: "Operates and maintains automated production lines.".to_string(),
    }]
}

fn courses() -> Vec<Course> {
    vec![
        Course {
            code: COURSE_PLC_201.to_string(),
            name: "PLC Programming 201".to_string(),
            theory_minutes: 900,
            practice_minutes: 600,
        },
        Course {
            code: COURSE_LAB_220.to_string(),
            name: "PLC Integration Lab 220".to_string(),
            theory_minutes: 0,
            practice_minutes: 500,
        },
    ]
}

fn standards() -> Vec<IndustryStandard> {
    vec![IndustryStandard {
        id: "STD-IEC-61131".to_string(),
        name: "IEC 61131-3 Programmable Controllers".to_string(),
        external_ref: "IEC 61131-3:2013".to_string(),
        skill_code: SKILL_PLC_L3.to_string(),
    }]
}

/// The v1 catalog input: complete coverage, 55% practice.
///
/// Minutes:
/// * `COURSE-PLC-201` — 900 theory / 600 practice
/// * `COURSE-LAB-220` — 0 theory / 500 practice
///
/// Practice ratio = 1100 / 2000 = 55%.
pub fn v1_input() -> CatalogInput {
    CatalogInput {
        label: "smart-manufacturing-v1".to_string(),
        derived_from: None,
        skills: skills(),
        roles: roles(),
        courses: courses(),
        standards: standards(),
        role_skill_edges: vec![(ROLE_SM_01.to_string(), SKILL_PLC_L3.to_string())],
        skill_prereq_edges: vec![(SKILL_PLC_L3.to_string(), SKILL_PLC_L2.to_string())],
        course_skill_mappings: vec![
            (COURSE_PLC_201.to_string(), SKILL_PLC_L2.to_string()),
            (COURSE_LAB_220.to_string(), SKILL_PLC_L3.to_string()),
        ],
    }
}

/// The v2 catalog input: derived from v1 with the LAB -> PLC-L3 mapping
/// removed. This creates the `PLC-L3` gap.
pub fn v2_input() -> CatalogInput {
    let mut input = v1_input();
    input.label = "smart-manufacturing-v2".to_string();
    input.derived_from = Some("v1".to_string());
    input
        .course_skill_mappings
        .retain(|(course, _)| course != COURSE_LAB_220);
    input
}

/// Build a fully-formed v1 [`CatalogVersion`] with the given id.
pub fn v1_version(id: impl Into<String>) -> CatalogVersion {
    let input = v1_input();
    CatalogVersion {
        id: id.into(),
        label: input.label,
        status: VersionStatus::Published,
        derived_from: input.derived_from,
        created_at: "2026-01-15T00:00:00Z".to_string(),
        skills: input.skills,
        roles: input.roles,
        courses: input.courses,
        standards: input.standards,
        role_skill_edges: input.role_skill_edges,
        skill_prereq_edges: input.skill_prereq_edges,
        course_skill_mappings: input.course_skill_mappings,
    }
}

/// Build a fully-formed v2 [`CatalogVersion`] with the given id, derived from
/// the supplied parent version id.
pub fn v2_version(id: impl Into<String>, derived_from: impl Into<String>) -> CatalogVersion {
    let input = v2_input();
    CatalogVersion {
        id: id.into(),
        label: input.label,
        status: VersionStatus::Draft,
        derived_from: Some(derived_from.into()),
        created_at: "2026-02-20T00:00:00Z".to_string(),
        skills: input.skills,
        roles: input.roles,
        courses: input.courses,
        standards: input.standards,
        role_skill_edges: input.role_skill_edges,
        skill_prereq_edges: input.skill_prereq_edges,
        course_skill_mappings: input.course_skill_mappings,
    }
}
