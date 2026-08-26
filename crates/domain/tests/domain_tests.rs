//! Integration tests for the I/O-free domain crate.
//!
//! These exercise the public API only: validation, cycle detection, coverage,
//! gap analysis, practice ratio, version diff and the built-in fixtures.

use curriculum_domain::{
    coverage, diff, fixture, graph,
    model::{CatalogVersion, Course, IndustryStandard, Role, Skill, SkillLevel, VersionStatus},
};

fn v1() -> CatalogVersion {
    fixture::v1_version("v1")
}
fn v2() -> CatalogVersion {
    fixture::v2_version("v2", "v1")
}

// ── Fixture: v1 complete, 55 % practice ────────────────────────────────────

#[test]
fn v1_is_valid_and_complete() {
    let cat = v1();
    let validated = graph::validate(&cat).expect("v1 must validate");
    assert_eq!(validated.skill_codes().len(), 2);
    assert_eq!(validated.role_codes().len(), 1);

    let report = coverage::compute_coverage(&cat);
    assert!(report.gaps.is_empty(), "v1 should have no gaps: {report:?}");
    assert_eq!(report.practice_ratio.practice_minutes, 1100);
    assert_eq!(report.practice_ratio.theory_minutes, 900);
    assert_eq!(report.practice_ratio.total_minutes, 2000);
    assert_eq!(report.practice_ratio.practice_percent, 55);
}

#[test]
fn v1_skills_are_covered_by_expected_courses() {
    let cat = v1();
    let report = coverage::compute_coverage(&cat);
    let plc_l3 = report
        .skill_coverage
        .iter()
        .find(|s| s.skill_code == fixture::SKILL_PLC_L3)
        .expect("PLC-L3 coverage entry");
    assert!(plc_l3.covered);
    assert!(plc_l3.covering_courses.contains(fixture::COURSE_LAB_220));
    let plc_l2 = report
        .skill_coverage
        .iter()
        .find(|s| s.skill_code == fixture::SKILL_PLC_L2)
        .expect("PLC-L2 coverage entry");
    assert!(plc_l2.covered);
    assert!(plc_l2.covering_courses.contains(fixture::COURSE_PLC_201));
}

// ── Fixture: v2 gap ────────────────────────────────────────────────────────

#[test]
fn v2_reports_plc_l3_gap_and_affected_role() {
    let cat = v2();
    graph::validate(&cat).expect("v2 must validate (acyclic, refs complete)");

    let report = coverage::compute_coverage(&cat);
    assert_eq!(report.gaps.len(), 1);
    let gap = &report.gaps[0];
    assert_eq!(gap.skill_code, fixture::SKILL_PLC_L3);
    assert_eq!(gap.severity, 1);
    assert!(gap.affected_roles.contains(fixture::ROLE_SM_01));
}

#[test]
fn v2_practice_ratio_drops_to_40_percent() {
    let cat = v2();
    let ratio = coverage::compute_practice_ratio(&cat);
    // LAB-220 no longer maps to a required skill, so its minutes drop out.
    assert_eq!(ratio.practice_minutes, 600);
    assert_eq!(ratio.theory_minutes, 900);
    assert_eq!(ratio.total_minutes, 1500);
    assert_eq!(ratio.practice_percent, 40);
}

#[test]
fn diff_v1_to_v2_reports_gap_and_practice_delta() {
    let from = v1();
    let to = v2();
    let d = diff::diff(&from, &to);

    let change = d
        .coverage_changes
        .iter()
        .find(|c| c.skill_code == fixture::SKILL_PLC_L3)
        .expect("PLC-L3 coverage change");
    assert!(change.newly_gapped);
    assert!(change.removed_courses.contains(fixture::COURSE_LAB_220));

    assert_eq!(d.practice_ratio_change.practice_percent_delta, -15);
    assert!(
        d.affected_role_paths
            .iter()
            .any(|p| p.role_code == fixture::ROLE_SM_01 && p.skill_code == fixture::SKILL_PLC_L3)
    );
}

// ── Duplicate course-skill mappings counted once ───────────────────────────

#[test]
fn duplicate_course_skill_mapping_counts_once() {
    let mut cat = v1();
    // Duplicate the same mapping; it must not double-count minutes or courses.
    cat.course_skill_mappings.push((
        fixture::COURSE_LAB_220.to_string(),
        fixture::SKILL_PLC_L3.to_string(),
    ));
    cat.course_skill_mappings.push((
        fixture::COURSE_LAB_220.to_string(),
        fixture::SKILL_PLC_L3.to_string(),
    ));

    let report = coverage::compute_coverage(&cat);
    let l3 = report
        .skill_coverage
        .iter()
        .find(|s| s.skill_code == fixture::SKILL_PLC_L3)
        .unwrap();
    assert_eq!(l3.covering_courses.len(), 1);
    assert_eq!(report.practice_ratio.practice_minutes, 1100);
    assert_eq!(report.practice_ratio.practice_percent, 55);
}

// ── Cycle detection (multiple shapes) ──────────────────────────────────────

#[test]
fn detects_simple_two_node_cycle() {
    let edges = vec![
        ("A".to_string(), "B".to_string()),
        ("B".to_string(), "A".to_string()),
    ];
    let cyc = graph::detect_cycle(&edges).expect("should detect cycle");
    assert!(cyc.contains(&"A".to_string()));
    assert!(cyc.contains(&"B".to_string()));
}

#[test]
fn detects_three_node_cycle() {
    let edges = vec![
        ("A".to_string(), "B".to_string()),
        ("B".to_string(), "C".to_string()),
        ("C".to_string(), "A".to_string()),
    ];
    assert!(graph::detect_cycle(&edges).is_some());
}

#[test]
fn detects_self_loop() {
    let edges = vec![("A".to_string(), "A".to_string())];
    let cyc = graph::detect_cycle(&edges).expect("self-loop is a cycle");
    assert!(cyc.contains(&"A".to_string()));
}

#[test]
fn acyclic_graph_has_no_cycle_and_toposorts() {
    let edges = vec![
        ("A".to_string(), "B".to_string()),
        ("B".to_string(), "C".to_string()),
        ("A".to_string(), "C".to_string()),
    ];
    assert!(graph::detect_cycle(&edges).is_none());
    let order = graph::topological_sort(&edges).expect("toposort");
    // A must precede B, B must precede C.
    let pos = |x: &str| order.iter().position(|n| n == x).unwrap();
    assert!(pos("A") < pos("B"));
    assert!(pos("B") < pos("C"));
}

#[test]
fn validate_rejects_cyclic_prerequisites() {
    let mut cat = v1();
    cat.skill_prereq_edges.push((
        fixture::SKILL_PLC_L2.to_string(),
        fixture::SKILL_PLC_L3.to_string(),
    ));
    let errs = graph::validate(&cat).expect_err("cycle must fail validation");
    assert!(
        errs.iter()
            .any(|e| matches!(e, graph::GraphError::Cycle(_)))
    );
}

// ── Diamond dependency ─────────────────────────────────────────────────────

#[test]
fn diamond_dependency_is_acyclic_and_traversed_once() {
    // SKILL-D requires B and C; B and C both require A. (A is the diamond bottom.)
    let mut cat = base_catalog("diamond");
    cat.skills = vec![
        skill("A", "A"),
        skill("B", "B"),
        skill("C", "C"),
        skill("D", "D"),
    ];
    cat.skill_prereq_edges = vec![
        ("D".to_string(), "B".to_string()),
        ("D".to_string(), "C".to_string()),
        ("B".to_string(), "A".to_string()),
        ("C".to_string(), "A".to_string()),
    ];
    cat.role_skill_edges = vec![("R1".to_string(), "D".to_string())];
    cat.roles = vec![role("R1")];
    cat.courses = vec![
        Course {
            code: "C1".to_string(),
            name: "C1".to_string(),
            theory_minutes: 10,
            practice_minutes: 10,
        },
        Course {
            code: "C2".to_string(),
            name: "C2".to_string(),
            theory_minutes: 10,
            practice_minutes: 10,
        },
        Course {
            code: "C3".to_string(),
            name: "C3".to_string(),
            theory_minutes: 10,
            practice_minutes: 10,
        },
        Course {
            code: "C4".to_string(),
            name: "C4".to_string(),
            theory_minutes: 10,
            practice_minutes: 10,
        },
    ];
    cat.course_skill_mappings = vec![
        ("C1".to_string(), "A".to_string()),
        ("C2".to_string(), "B".to_string()),
        ("C3".to_string(), "C".to_string()),
        ("C4".to_string(), "D".to_string()),
    ];

    graph::validate(&cat).expect("diamond must validate");
    let required = graph::skills_required_by_role(&cat, "R1");
    assert_eq!(
        required,
        ["A", "B", "C", "D"].into_iter().map(String::from).collect()
    );
    let report = coverage::compute_coverage(&cat);
    assert!(report.gaps.is_empty(), "diamond fully covered: {report:?}");
}

// ── Orphan skills ──────────────────────────────────────────────────────────

#[test]
fn orphan_skills_are_detected() {
    let mut cat = v1();
    cat.skills.push(Skill {
        code: "ORPHAN-1".to_string(),
        name: "Unused Skill".to_string(),
        description: "Not required by any role".to_string(),
        level: SkillLevel::L1,
    });
    graph::validate(&cat).expect("orphan is still structurally valid");
    let orphans = graph::orphan_skills(&cat);
    assert!(orphans.contains("ORPHAN-1"));
    assert!(!orphans.contains(fixture::SKILL_PLC_L3));

    // An orphan skill that has no course mapping must NOT appear as a gap
    // (gaps only concern graduation-required skills).
    let report = coverage::compute_coverage(&cat);
    assert!(report.gaps.is_empty());
}

// ── Dangling references ────────────────────────────────────────────────────

#[test]
fn validate_rejects_dangling_prereq_reference() {
    let mut cat = v1();
    cat.skill_prereq_edges
        .push(("PLC-L3".to_string(), "DOES-NOT-EXIST".to_string()));
    let errs = graph::validate(&cat).expect_err("dangling ref must fail");
    assert!(
        errs.iter()
            .any(|e| matches!(e, graph::GraphError::UnknownSkillRef { .. }))
    );
}

#[test]
fn validate_rejects_dangling_course_reference() {
    let mut cat = v1();
    cat.course_skill_mappings
        .push(("GHOST-101".to_string(), "PLC-L3".to_string()));
    let errs = graph::validate(&cat).expect_err("dangling course must fail");
    assert!(
        errs.iter()
            .any(|e| matches!(e, graph::GraphError::UnknownCourseRef(_)))
    );
}

#[test]
fn validate_rejects_dangling_role_reference() {
    let mut cat = v1();
    cat.role_skill_edges
        .push(("GHOST-ROLE".to_string(), "PLC-L3".to_string()));
    let errs = graph::validate(&cat).expect_err("dangling role must fail");
    assert!(
        errs.iter()
            .any(|e| matches!(e, graph::GraphError::UnknownRoleRef(_)))
    );
}

#[test]
fn validate_rejects_duplicate_skill_code() {
    let mut cat = v1();
    cat.skills.push(Skill {
        code: fixture::SKILL_PLC_L3.to_string(),
        name: "Duplicate".to_string(),
        description: String::new(),
        level: SkillLevel::L1,
    });
    let errs = graph::validate(&cat).expect_err("dup code must fail");
    assert!(
        errs.iter().any(
            |e| matches!(e, graph::GraphError::DuplicateCode(c) if c == fixture::SKILL_PLC_L3)
        )
    );
}

// ── Integer rounding ───────────────────────────────────────────────────────

#[test]
fn practice_ratio_rounds_down_integer_percent() {
    // 1 practice / 3 total => 33.333...% => 33 (integer floor).
    let mut cat = base_catalog("rounding");
    cat.skills = vec![skill("S1", "S1")];
    cat.roles = vec![role("R1")];
    cat.role_skill_edges = vec![("R1".to_string(), "S1".to_string())];
    cat.courses = vec![Course {
        code: "C1".to_string(),
        name: "C1".to_string(),
        theory_minutes: 2,
        practice_minutes: 1,
    }];
    cat.course_skill_mappings = vec![("C1".to_string(), "S1".to_string())];
    let ratio = coverage::compute_practice_ratio(&cat);
    assert_eq!(ratio.practice_percent, 33);
    assert_eq!(ratio.total_minutes, 3);
}

#[test]
fn practice_ratio_exactly_50_percent() {
    let mut cat = base_catalog("rounding-50");
    cat.skills = vec![skill("S1", "S1")];
    cat.roles = vec![role("R1")];
    cat.role_skill_edges = vec![("R1".to_string(), "S1".to_string())];
    cat.courses = vec![
        Course {
            code: "C1".to_string(),
            name: "C1".to_string(),
            theory_minutes: 500,
            practice_minutes: 500,
        },
        Course {
            code: "C2".to_string(),
            name: "C2".to_string(),
            theory_minutes: 500,
            practice_minutes: 500,
        },
    ];
    cat.course_skill_mappings = vec![
        ("C1".to_string(), "S1".to_string()),
        ("C2".to_string(), "S1".to_string()),
    ];
    let ratio = coverage::compute_practice_ratio(&cat);
    assert_eq!(ratio.practice_percent, 50);
    assert_eq!(ratio.total_minutes, 2000);
}

#[test]
fn practice_ratio_zero_when_no_graduation_courses() {
    let mut cat = base_catalog("zero");
    cat.skills = vec![skill("S1", "S1")];
    cat.roles = vec![role("R1")];
    cat.role_skill_edges = vec![("R1".to_string(), "S1".to_string())];
    // No course mappings at all.
    let ratio = coverage::compute_practice_ratio(&cat);
    assert_eq!(ratio.total_minutes, 0);
    assert_eq!(ratio.practice_percent, 0);
}

// ── Gap sorting: severity desc, skill_code asc ─────────────────────────────

#[test]
fn gaps_sorted_by_severity_desc_then_skill_code_asc() {
    // Two roles requiring different skills; leave two uncovered.
    let mut cat = base_catalog("gap-sort");
    cat.skills = vec![
        skill("SKILL-A", "A"),
        skill("SKILL-B", "B"),
        skill("SKILL-C", "C"),
    ];
    cat.roles = vec![role("R1"), role("R2")];
    // R1 requires A and B; R2 requires A. So A has severity 2, B severity 1.
    cat.role_skill_edges = vec![
        ("R1".to_string(), "SKILL-A".to_string()),
        ("R1".to_string(), "SKILL-B".to_string()),
        ("R2".to_string(), "SKILL-A".to_string()),
    ];
    // Cover only C (which no role requires) so A and B are gaps.
    cat.course_skill_mappings = vec![("C1".to_string(), "SKILL-C".to_string())];
    cat.courses = vec![Course {
        code: "C1".to_string(),
        name: "C1".to_string(),
        theory_minutes: 10,
        practice_minutes: 10,
    }];

    let report = coverage::compute_coverage(&cat);
    assert_eq!(report.gaps.len(), 2);
    assert_eq!(report.gaps[0].skill_code, "SKILL-A");
    assert_eq!(report.gaps[0].severity, 2);
    assert_eq!(report.gaps[1].skill_code, "SKILL-B");
    assert_eq!(report.gaps[1].severity, 1);
}

#[test]
fn gaps_same_severity_sorted_by_skill_code_asc() {
    let mut cat = base_catalog("gap-sort-code");
    cat.skills = vec![skill("ZETA", "Z"), skill("ALPHA", "A")];
    cat.roles = vec![role("R1")];
    cat.role_skill_edges = vec![
        ("R1".to_string(), "ZETA".to_string()),
        ("R1".to_string(), "ALPHA".to_string()),
    ];
    let report = coverage::compute_coverage(&cat);
    assert_eq!(report.gaps.len(), 2);
    assert_eq!(report.gaps[0].skill_code, "ALPHA");
    assert_eq!(report.gaps[1].skill_code, "ZETA");
}

// ── 5000-node graph performance / correctness ──────────────────────────────

#[test]
fn large_graph_5000_nodes_validates_and_computes_coverage() {
    const N: usize = 5000;
    let mut cat = base_catalog("large-5000");
    cat.skills = (0..N)
        .map(|i| skill(&format!("S{i:04}"), &format!("Skill {i}")))
        .collect();
    cat.roles = vec![role("R1")];
    // Chain: S0 -> S1 -> ... -> S4999 (S(i) requires S(i+1) as prereq)
    cat.skill_prereq_edges = (0..N - 1)
        .map(|i| (format!("S{i:04}"), format!("S{:04}", i + 1)))
        .collect();
    cat.role_skill_edges = vec![("R1".to_string(), "S0000".to_string())];
    // Every skill is covered by a dedicated course.
    cat.courses = (0..N)
        .map(|i| Course {
            code: format!("C{i:04}"),
            name: format!("Course {i}"),
            theory_minutes: 60,
            practice_minutes: 60,
        })
        .collect();
    cat.course_skill_mappings = (0..N)
        .map(|i| (format!("C{i:04}"), format!("S{i:04}")))
        .collect();

    graph::validate(&cat).expect("large chain must validate");
    let required = graph::skills_required_by_role(&cat, "R1");
    assert_eq!(required.len(), N);

    let report = coverage::compute_coverage(&cat);
    assert!(
        report.gaps.is_empty(),
        "large graph should be fully covered"
    );
    // 5000 courses * 120 minutes = 600_000 total, practice = 300_000 = 50%.
    assert_eq!(report.practice_ratio.total_minutes, 600_000);
    assert_eq!(report.practice_ratio.practice_minutes, 300_000);
    assert_eq!(report.practice_ratio.practice_percent, 50);
}

#[test]
fn large_graph_5000_nodes_detects_introduced_cycle() {
    const N: usize = 5000;
    let mut cat = base_catalog("large-5000-cycle");
    cat.skills = (0..N)
        .map(|i| skill(&format!("S{i:04}"), &format!("Skill {i}")))
        .collect();
    cat.roles = vec![role("R1")];
    cat.skill_prereq_edges = (0..N - 1)
        .map(|i| (format!("S{i:04}"), format!("S{:04}", i + 1)))
        .collect();
    cat.role_skill_edges = vec![("R1".to_string(), "S0000".to_string())];
    // Introduce a back-edge from the last node to the first -> huge cycle.
    cat.skill_prereq_edges
        .push((format!("S{:04}", N - 1), "S0000".to_string()));

    let cyc = graph::detect_cycle(&cat.skill_prereq_edges);
    assert!(cyc.is_some(), "must detect cycle in 5000-node graph");
}

// ── Affected roles across prereq closure ───────────────────────────────────

#[test]
fn roles_requiring_skill_follows_prereq_chain() {
    let cat = v1();
    // PLC-L2 is a prereq of PLC-L3, which ROLE-SM-01 requires.
    let roles = graph::roles_requiring_skill(&cat, fixture::SKILL_PLC_L2);
    assert!(roles.contains(fixture::ROLE_SM_01));
    let roles_l3 = graph::roles_requiring_skill(&cat, fixture::SKILL_PLC_L3);
    assert!(roles_l3.contains(fixture::ROLE_SM_01));
}

// ── Diff: added / removed skills ───────────────────────────────────────────

#[test]
fn diff_detects_added_and_removed_skills() {
    let mut from = v1();
    from.id = "from".to_string();
    let mut to = v1();
    to.id = "to".to_string();
    to.skills.push(Skill {
        code: "NEW-L4".to_string(),
        name: "New".to_string(),
        description: String::new(),
        level: SkillLevel::L4,
    });
    // Remove PLC-L2 from to (but also remove its prereq edge to stay valid).
    to.skills.retain(|s| s.code != fixture::SKILL_PLC_L2);
    to.skill_prereq_edges.clear();

    let d = diff::diff(&from, &to);
    assert!(d.added_skills.contains("NEW-L4"));
    assert!(d.removed_skills.contains(fixture::SKILL_PLC_L2));
}

// ── Concurrency: domain logic is Send + Sync and deterministic ─────────────

#[test]
fn domain_logic_is_safe_to_call_concurrently() {
    use std::sync::Arc;
    use std::thread;

    let cat = Arc::new(v1());
    let mut handles = Vec::new();
    for _ in 0..8 {
        let cat = Arc::clone(&cat);
        handles.push(thread::spawn(move || {
            let report = coverage::compute_coverage(&cat);
            assert_eq!(report.practice_ratio.practice_percent, 55);
            assert!(report.gaps.is_empty());
            let _ = graph::validate(&cat).unwrap();
            let _ = diff::diff(&cat, &cat);
        }));
    }
    for h in handles {
        h.join().expect("thread panicked");
    }
}

// ── Industry standards reference validation ────────────────────────────────

#[test]
fn validate_rejects_standard_referencing_missing_skill() {
    let mut cat = v1();
    cat.standards.push(IndustryStandard {
        id: "STD-X".to_string(),
        name: "X".to_string(),
        external_ref: "X".to_string(),
        skill_code: "NO-SUCH-SKILL".to_string(),
    });
    let errs = graph::validate(&cat).expect_err("bad standard ref must fail");
    assert!(
        errs.iter()
            .any(|e| matches!(e, graph::GraphError::UnknownSkillRef { .. }))
    );
}

// ── Helpers ────────────────────────────────────────────────────────────────

fn base_catalog(id: &str) -> CatalogVersion {
    CatalogVersion {
        id: id.to_string(),
        label: id.to_string(),
        status: VersionStatus::Draft,
        derived_from: None,
        created_at: "2026-01-01T00:00:00Z".to_string(),
        skills: Vec::new(),
        roles: Vec::new(),
        courses: Vec::new(),
        standards: Vec::new(),
        role_skill_edges: Vec::new(),
        skill_prereq_edges: Vec::new(),
        course_skill_mappings: Vec::new(),
    }
}

fn skill(code: &str, name: &str) -> Skill {
    Skill {
        code: code.to_string(),
        name: name.to_string(),
        description: String::new(),
        level: SkillLevel::L1,
    }
}

fn role(code: &str) -> Role {
    Role {
        code: code.to_string(),
        name: code.to_string(),
        description: String::new(),
    }
}
