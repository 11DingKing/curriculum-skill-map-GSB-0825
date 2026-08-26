use curriculum_core::{
    Severity, coverage_report, diff,
    model::{Catalog, Course, CourseOutcome, Prereq, Role, RoleSkill, Skill, SkillDep},
    practice_percent, seed, validate,
    validate::{EdgeKind, GraphKind, ValidationError},
};

fn v1() -> Catalog {
    seed::catalog_v1()
}

#[test]
fn fixture_v1_is_complete_and_55_percent_practice() {
    let c = v1();
    let report = validate(&c);
    assert!(report.is_valid(), "v1 must validate: {report:?}");

    let cov = coverage_report(&c);
    assert!(cov.gaps.is_empty(), "v1 must have no gaps: {cov:?}");
    assert_eq!(cov.practice_ratio.percent, 55);
    assert_eq!(cov.practice_ratio.practice_minutes, 550);
    assert_eq!(cov.practice_ratio.theory_minutes, 450);
    assert_eq!(cov.practice_ratio.total_minutes, 1000);
    assert_eq!(
        cov.practice_ratio.counted_courses,
        vec![
            seed::COURSE_LAB_220.to_string(),
            seed::COURSE_PLC_201.to_string()
        ]
    );

    let plc_l3 = cov
        .skill_coverage
        .iter()
        .find(|s| s.skill_code == seed::SKILL_PLC_L3)
        .unwrap();
    assert_eq!(plc_l3.course_codes, vec![seed::COURSE_LAB_220]);
}

#[test]
fn fixture_v2_reports_plc_l3_gap_affected_role_and_ratio_drop() {
    let c = seed::catalog_v2();
    let report = validate(&c);
    assert!(report.is_valid(), "v2 must still validate: {report:?}");

    let cov = coverage_report(&c);
    assert_eq!(cov.gaps.len(), 1, "expected exactly one gap: {cov:?}");
    let gap = &cov.gaps[0];
    assert_eq!(gap.skill_code, seed::SKILL_PLC_L3);
    assert_eq!(gap.severity, Severity::Critical);
    assert_eq!(gap.affected_roles, vec![seed::ROLE_SM_01]);
    assert_eq!(gap.affected_paths.len(), 1);
    assert_eq!(
        gap.affected_paths[0].path,
        vec![seed::ROLE_SM_01.to_string(), seed::SKILL_PLC_L3.to_string()]
    );

    // LAB 失去成果映射后不再计入毕业要求：实践占比 55% -> 20%。
    assert_eq!(cov.practice_ratio.percent, 20);
    assert_eq!(cov.practice_ratio.practice_minutes, 100);
    assert_eq!(cov.practice_ratio.total_minutes, 500);
    assert_eq!(
        cov.practice_ratio.counted_courses,
        vec![seed::COURSE_PLC_201.to_string()]
    );

    let d = diff(&v1(), &c);
    assert!(d.added_skills.is_empty());
    assert!(d.removed_skills.is_empty());
    let change = d
        .coverage_changes
        .iter()
        .find(|ch| ch.skill_code == seed::SKILL_PLC_L3)
        .unwrap();
    assert_eq!(change.removed_courses, vec![seed::COURSE_LAB_220]);
    assert!(change.added_courses.is_empty());
    assert_eq!(d.practice_ratio.from_percent, 55);
    assert_eq!(d.practice_ratio.to_percent, 20);
    assert_eq!(d.practice_ratio.delta_percent, -35);
    assert_eq!(d.affected_paths.len(), 1);
    assert_eq!(d.affected_paths[0].role_code, seed::ROLE_SM_01);
    assert_eq!(d.affected_paths[0].gap_skill, seed::SKILL_PLC_L3);
    assert_eq!(d.affected_paths[0].severity, Severity::Critical);
}

#[test]
fn multiple_cycles_are_detected_in_both_graphs() {
    let mut c = base_catalog("cyc");
    // 能力图两处成环：A<->B，C->D->E->C
    c.skills = vec![
        skill("SKILL-A", 1),
        skill("SKILL-B", 1),
        skill("SKILL-C", 1),
        skill("SKILL-D", 1),
        skill("SKILL-E", 1),
    ];
    c.skill_deps = vec![
        dep("SKILL-A", "SKILL-B"),
        dep("SKILL-B", "SKILL-A"),
        dep("SKILL-C", "SKILL-D"),
        dep("SKILL-D", "SKILL-E"),
        dep("SKILL-E", "SKILL-C"),
        dep("SKILL-A", "SKILL-A"), // 自环
    ];
    // 先修图一处成环：C1<->C2
    c.courses = vec![course("COURSE-C1", 10, 10), course("COURSE-C2", 10, 10)];
    c.prereqs = vec![
        Prereq {
            course_code: "COURSE-C1".into(),
            requires_code: "COURSE-C2".into(),
        },
        Prereq {
            course_code: "COURSE-C2".into(),
            requires_code: "COURSE-C1".into(),
        },
    ];

    let report = validate(&c);
    let cap_cycles: Vec<_> = report
        .errors
        .iter()
        .filter(|e| {
            matches!(
                e,
                ValidationError::Cycle {
                    graph: GraphKind::Capability,
                    ..
                }
            )
        })
        .collect();
    let pre_cycles: Vec<_> = report
        .errors
        .iter()
        .filter(|e| {
            matches!(
                e,
                ValidationError::Cycle {
                    graph: GraphKind::Prerequisite,
                    ..
                }
            )
        })
        .collect();
    assert!(cap_cycles.len() >= 2, "capability cycles: {cap_cycles:?}");
    assert_eq!(pre_cycles.len(), 1, "prereq cycles: {pre_cycles:?}");

    // 环路径闭合（首尾相同）。
    for e in &report.errors {
        if let ValidationError::Cycle { path, .. } = e {
            assert_eq!(path.first(), path.last(), "cycle must close: {path:?}");
        }
    }
}

#[test]
fn diamond_dependency_is_acyclic_and_counts_base_once() {
    let mut c = base_catalog("diamond");
    c.roles = vec![role("ROLE-R")];
    c.skills = vec![
        skill("SKILL-TOP", 3),
        skill("SKILL-M1", 2),
        skill("SKILL-M2", 2),
        skill("SKILL-BASE", 1),
    ];
    c.role_skills = vec![RoleSkill {
        role_code: "ROLE-R".into(),
        skill_code: "SKILL-TOP".into(),
    }];
    // TOP -> M1, M2 -> BASE（菱形）
    c.skill_deps = vec![
        dep("SKILL-TOP", "SKILL-M1"),
        dep("SKILL-TOP", "SKILL-M2"),
        dep("SKILL-M1", "SKILL-BASE"),
        dep("SKILL-M2", "SKILL-BASE"),
    ];
    c.courses = vec![course("COURSE-BASE", 100, 100)];
    c.outcomes = vec![CourseOutcome {
        course_code: "COURSE-BASE".into(),
        skill_code: "SKILL-BASE".into(),
    }];

    let report = validate(&c);
    assert!(report.is_valid(), "diamond must be acyclic: {report:?}");

    let cov = coverage_report(&c);
    // TOP 直接被岗位要求 -> critical；M1/M2 仅传递性要求 -> major；BASE 有覆盖。
    let mut codes: Vec<_> = cov.gaps.iter().map(|g| g.skill_code.as_str()).collect();
    codes.sort_unstable();
    assert_eq!(codes, vec!["SKILL-M1", "SKILL-M2", "SKILL-TOP"]);
    let top = cov
        .gaps
        .iter()
        .find(|g| g.skill_code == "SKILL-TOP")
        .unwrap();
    assert_eq!(top.severity, Severity::Critical);
    for mid in ["SKILL-M1", "SKILL-M2"] {
        let g = cov.gaps.iter().find(|g| g.skill_code == mid).unwrap();
        assert_eq!(g.severity, Severity::Major);
        assert_eq!(g.affected_roles, vec!["ROLE-R".to_string()]);
    }
    // 菱形路径：到 BASE 的最短岗位路径为 ROLE-R -> TOP -> M1 -> BASE（BFS 字典序）。
    let base = cov
        .skill_coverage
        .iter()
        .find(|s| s.skill_code == "SKILL-BASE")
        .unwrap();
    assert_eq!(base.course_codes, vec!["COURSE-BASE".to_string()]);
}

#[test]
fn orphan_skill_warns_but_is_not_a_gap() {
    let mut c = base_catalog("orphan");
    c.roles = vec![role("ROLE-R")];
    c.skills = vec![skill("SKILL-USED", 1), skill("SKILL-ORPHAN", 1)];
    c.role_skills = vec![RoleSkill {
        role_code: "ROLE-R".into(),
        skill_code: "SKILL-USED".into(),
    }];
    c.courses = vec![course("COURSE-C", 10, 10)];
    c.outcomes = vec![CourseOutcome {
        course_code: "COURSE-C".into(),
        skill_code: "SKILL-USED".into(),
    }];

    let report = validate(&c);
    assert!(report.is_valid());
    assert!(report
        .warnings
        .iter()
        .any(|w| matches!(w, curriculum_core::ValidationWarning::OrphanSkill { code } if code == "SKILL-ORPHAN")));

    let cov = coverage_report(&c);
    assert!(cov.gaps.is_empty(), "orphan must not be a gap: {cov:?}");
}

#[test]
fn dangling_reference_is_rejected() {
    let mut c = base_catalog("dangling");
    c.roles = vec![role("ROLE-R")];
    c.skills = vec![skill("SKILL-X", 1)];
    c.role_skills = vec![
        RoleSkill {
            role_code: "ROLE-R".into(),
            skill_code: "SKILL-MISSING".into(),
        },
        RoleSkill {
            role_code: "ROLE-GHOST".into(),
            skill_code: "SKILL-X".into(),
        },
    ];
    let report = validate(&c);
    assert!(!report.is_valid());
    let dangling: Vec<_> = report
        .errors
        .iter()
        .filter_map(|e| match e {
            ValidationError::DanglingReference { edge, .. } => Some(edge),
            _ => None,
        })
        .collect();
    assert!(dangling.contains(&&EdgeKind::RoleSkill));
    assert_eq!(dangling.len(), 2);
}

#[test]
fn duplicate_outcome_maps_once_for_coverage_and_minutes() {
    let mut c = base_catalog("dup");
    c.roles = vec![role("ROLE-R")];
    c.skills = vec![skill("SKILL-X", 1)];
    c.role_skills = vec![RoleSkill {
        role_code: "ROLE-R".into(),
        skill_code: "SKILL-X".into(),
    }];
    c.courses = vec![course("COURSE-C", 300, 200)];
    // 同一课程对同一能力重复映射三次。
    c.outcomes = (0..3)
        .map(|_| CourseOutcome {
            course_code: "COURSE-C".into(),
            skill_code: "SKILL-X".into(),
        })
        .collect();

    let cov = coverage_report(&c);
    assert!(cov.gaps.is_empty());
    let sc = &cov.skill_coverage[0];
    assert_eq!(sc.course_codes, vec!["COURSE-C".to_string()]);
    assert_eq!(cov.practice_ratio.practice_minutes, 200);
    assert_eq!(cov.practice_ratio.total_minutes, 500);
}

#[test]
fn gaps_are_sorted_by_severity_desc_then_skill_code_asc() {
    let mut c = base_catalog("order");
    c.roles = vec![role("ROLE-R")];
    c.skills = vec![
        skill("SKILL-ZETA", 3),
        skill("SKILL-ALPHA", 3),
        skill("SKILL-MAJOR", 2),
    ];
    // ZETA、ALPHA 直接被岗位要求（critical）；MAJOR 仅被 ALPHA 传递依赖（major）。
    c.role_skills = vec![
        RoleSkill {
            role_code: "ROLE-R".into(),
            skill_code: "SKILL-ZETA".into(),
        },
        RoleSkill {
            role_code: "ROLE-R".into(),
            skill_code: "SKILL-ALPHA".into(),
        },
    ];
    c.skill_deps = vec![dep("SKILL-ALPHA", "SKILL-MAJOR")];

    let cov = coverage_report(&c);
    let order: Vec<_> = cov.gaps.iter().map(|g| g.skill_code.as_str()).collect();
    assert_eq!(order, vec!["SKILL-ALPHA", "SKILL-ZETA", "SKILL-MAJOR"]);
    assert_eq!(cov.gaps[0].severity, Severity::Critical);
    assert_eq!(cov.gaps[2].severity, Severity::Major);
}

#[test]
fn integer_minutes_rounding_is_half_up() {
    assert_eq!(practice_percent(0, 0), 0);
    assert_eq!(practice_percent(0, 100), 0);
    assert_eq!(practice_percent(1, 1), 100);
    assert_eq!(practice_percent(550, 1000), 55);
    assert_eq!(practice_percent(100, 500), 20);
    assert_eq!(practice_percent(1, 3), 33); // 33.33 -> 33
    assert_eq!(practice_percent(2, 3), 67); // 66.67 -> 67
    assert_eq!(practice_percent(1, 2), 50); // 0.5 -> 50（half-up）
    assert_eq!(practice_percent(1, 8), 13); // 12.5 -> 13（half-up）
    assert_eq!(practice_percent(1, 200), 1); // 0.5% -> 1
    assert_eq!(practice_percent(3, 8), 38); // 37.5 -> 38
}

#[test]
fn large_graph_5000_nodes_is_fast_and_cycle_is_caught() {
    let n = 5000usize;
    let build = |close_cycle: bool| -> Catalog {
        let mut c = base_catalog("big");
        c.roles = vec![role("ROLE-BIG")];
        c.skills = (0..n).map(|i| skill(&format!("SKILL-{i:04}"), 1)).collect();
        c.courses = (0..n)
            .map(|i| course(&format!("COURSE-{i:04}"), 60, 40))
            .collect();
        c.role_skills = vec![RoleSkill {
            role_code: "ROLE-BIG".into(),
            skill_code: format!("SKILL-{:04}", n - 1),
        }];
        // 能力链：SKILL-i 依赖 SKILL-(i-1)
        c.skill_deps = (1..n)
            .map(|i| dep(&format!("SKILL-{i:04}"), &format!("SKILL-{:04}", i - 1)))
            .collect();
        if close_cycle {
            // 链尾回边，制造大环
            c.skill_deps
                .push(dep("SKILL-0000", &format!("SKILL-{:04}", n - 1)));
        }
        // 每门课覆盖对应能力
        c.outcomes = (0..n)
            .map(|i| CourseOutcome {
                course_code: format!("COURSE-{i:04}"),
                skill_code: format!("SKILL-{i:04}"),
            })
            .collect();
        // 先修链：COURSE-i 需要 COURSE-(i-1)
        c.prereqs = (1..n)
            .map(|i| Prereq {
                course_code: format!("COURSE-{i:04}"),
                requires_code: format!("COURSE-{:04}", i - 1),
            })
            .collect();
        c
    };

    let ok = build(false);
    let started = std::time::Instant::now();
    let report = validate(&ok);
    assert!(report.is_valid(), "5000-node chain must be acyclic");
    let cov = coverage_report(&ok);
    assert!(cov.gaps.is_empty(), "all skills covered");
    assert_eq!(cov.skill_coverage.len(), n);
    assert_eq!(cov.practice_ratio.percent, 40); // 40/(60+40)
    let d = diff(&ok, &ok);
    assert!(d.coverage_changes.is_empty());
    assert!(d.affected_paths.is_empty());
    let elapsed = started.elapsed();
    assert!(
        elapsed.as_secs() < 5,
        "validate+coverage+diff too slow: {elapsed:?}"
    );

    let cyclic = build(true);
    let report = validate(&cyclic);
    assert!(!report.is_valid(), "closed chain must be a cycle");
    assert!(report.errors.iter().any(|e| matches!(
        e,
        ValidationError::Cycle {
            graph: GraphKind::Capability,
            ..
        }
    )));
}

// ---------- builders ----------

fn base_catalog(version: &str) -> Catalog {
    Catalog {
        version: version.to_string(),
        derived_from: None,
        roles: vec![],
        skills: vec![],
        role_skills: vec![],
        skill_deps: vec![],
        courses: vec![],
        outcomes: vec![],
        prereqs: vec![],
        standards: vec![],
        standard_skills: vec![],
    }
}

fn skill(code: &str, level: u8) -> Skill {
    Skill {
        code: code.to_string(),
        name: code.to_string(),
        level,
    }
}

fn role(code: &str) -> Role {
    Role {
        code: code.to_string(),
        name: code.to_string(),
        description: String::new(),
    }
}

fn course(code: &str, theory: u32, practice: u32) -> Course {
    Course {
        code: code.to_string(),
        name: code.to_string(),
        theory_minutes: theory,
        practice_minutes: practice,
    }
}

fn dep(skill_code: &str, requires_code: &str) -> SkillDep {
    SkillDep {
        skill_code: skill_code.to_string(),
        requires_code: requires_code.to_string(),
    }
}
