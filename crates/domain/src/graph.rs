//! Directed-graph utilities used by both the role-competency graph and the
//! prerequisite graph.
//!
//! Everything in this module is pure: it borrows input data and returns
//! newly-allocated results, with no I/O.

use crate::model::{CatalogVersion, ValidatedCatalog};
use indexmap::IndexSet;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use thiserror::Error;

/// A graph-level validation failure.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GraphError {
    #[error("dangling reference: edge `{from} -> {to}` references unknown code `{unknown}`")]
    DanglingReference {
        from: String,
        to: String,
        unknown: String,
    },
    #[error("duplicate node code: `{0}`")]
    DuplicateCode(String),
    #[error("cycle detected involving: {}", .0.join(" -> "))]
    Cycle(Vec<String>),
    #[error("edge references unknown skill `{unknown}` in `{from} -> {to}`")]
    UnknownSkillRef {
        from: String,
        to: String,
        unknown: String,
    },
    #[error("edge references unknown role `{0}`")]
    UnknownRoleRef(String),
    #[error("edge references unknown course `{0}`")]
    UnknownCourseRef(String),
}

/// Validate a catalog: check that every edge endpoint references an existing
/// code, that node codes are unique, and that **both** directed graphs are
/// acyclic.
pub fn validate(catalog: &CatalogVersion) -> Result<ValidatedCatalog<'_>, Vec<GraphError>> {
    let mut errors: Vec<GraphError> = Vec::new();

    // Duplicate-code detection.
    let mut seen_skills: BTreeSet<&str> = BTreeSet::new();
    for s in &catalog.skills {
        if !seen_skills.insert(s.code.as_str()) {
            errors.push(GraphError::DuplicateCode(s.code.clone()));
        }
    }
    let mut seen_roles: BTreeSet<&str> = BTreeSet::new();
    for r in &catalog.roles {
        if !seen_roles.insert(r.code.as_str()) {
            errors.push(GraphError::DuplicateCode(r.code.clone()));
        }
    }
    let mut seen_courses: BTreeSet<&str> = BTreeSet::new();
    for c in &catalog.courses {
        if !seen_courses.insert(c.code.as_str()) {
            errors.push(GraphError::DuplicateCode(c.code.clone()));
        }
    }

    let (skill_codes, role_codes, course_codes) = catalog.index_codes();

    // Role-competency graph reference completeness.
    for (role, skill) in &catalog.role_skill_edges {
        if !role_codes.contains(role) {
            errors.push(GraphError::UnknownRoleRef(role.clone()));
        }
        if !skill_codes.contains(skill) {
            errors.push(GraphError::UnknownSkillRef {
                from: role.clone(),
                to: skill.clone(),
                unknown: skill.clone(),
            });
        }
    }

    // Prerequisite graph reference completeness.
    for (skill, prereq) in &catalog.skill_prereq_edges {
        if !skill_codes.contains(skill) {
            errors.push(GraphError::UnknownSkillRef {
                from: skill.clone(),
                to: prereq.clone(),
                unknown: skill.clone(),
            });
        }
        if !skill_codes.contains(prereq) {
            errors.push(GraphError::UnknownSkillRef {
                from: skill.clone(),
                to: prereq.clone(),
                unknown: prereq.clone(),
            });
        }
    }

    // Course-skill mapping reference completeness.
    for (course, skill) in &catalog.course_skill_mappings {
        if !course_codes.contains(course) {
            errors.push(GraphError::UnknownCourseRef(course.clone()));
        }
        if !skill_codes.contains(skill) {
            errors.push(GraphError::UnknownSkillRef {
                from: course.clone(),
                to: skill.clone(),
                unknown: skill.clone(),
            });
        }
    }

    // Standards reference completeness.
    for std in &catalog.standards {
        if !skill_codes.contains(&std.skill_code) {
            errors.push(GraphError::UnknownSkillRef {
                from: std.id.clone(),
                to: std.skill_code.clone(),
                unknown: std.skill_code.clone(),
            });
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    // Acyclicity checks (only meaningful once references are valid).
    if let Err(cycle) = check_acyclic_role_skill(catalog) {
        errors.push(cycle);
    }
    if let Err(cycle) = check_acyclic_prereq(catalog) {
        errors.push(cycle);
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(ValidatedCatalog {
        catalog,
        skill_codes,
        role_codes,
        course_codes,
    })
}

/// Build an adjacency list from a list of `(from, to)` edges.
pub fn adjacency(edges: &[(String, String)]) -> BTreeMap<String, Vec<String>> {
    let mut adj: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (from, to) in edges {
        adj.entry(from.clone()).or_default().push(to.clone());
        adj.entry(to.clone()).or_default();
    }
    adj
}

/// Detect a cycle in a directed graph represented by edges.
///
/// Uses iterative DFS with three-colour marking to avoid recursion-depth
/// panics on large graphs. Returns the first cycle found as a path of node
/// codes.
pub fn detect_cycle(edges: &[(String, String)]) -> Option<Vec<String>> {
    let adj = adjacency(edges);
    let nodes: Vec<&String> = adj.keys().collect();

    // 0 = white (unvisited), 1 = grey (in current DFS stack), 2 = black (done)
    let mut colour: BTreeMap<&str, u8> = BTreeMap::new();
    for n in &nodes {
        colour.insert(n.as_str(), 0);
    }

    for &start in &nodes {
        if *colour.get(start.as_str()).unwrap_or(&0) != 0 {
            continue;
        }
        // Stack of (node, iterator index into its neighbours)
        let mut stack: Vec<(&str, usize)> = vec![(start.as_str(), 0)];
        // Parallel path recording for cycle extraction.
        let mut path: Vec<&str> = vec![start.as_str()];
        colour.insert(start.as_str(), 1);

        while let Some(&(node, idx)) = stack.last() {
            let neighbours: &Vec<String> = adj.get(node).expect("node in adj");
            if idx < neighbours.len() {
                let next = neighbours[idx].as_str();
                // Advance the iterator index.
                stack.last_mut().unwrap().1 += 1;
                match colour.get(next).copied().unwrap_or(0) {
                    0 => {
                        colour.insert(next, 1);
                        stack.push((next, 0));
                        path.push(next);
                    }
                    1 => {
                        // Found a back-edge -> cycle. Extract the cycle from `path`.
                        if let Some(start_pos) = path.iter().position(|n| *n == next) {
                            let mut cyc: Vec<String> =
                                path[start_pos..].iter().map(|s| s.to_string()).collect();
                            cyc.push(next.to_string());
                            return Some(cyc);
                        }
                        // Fallback (should not happen): report the edge.
                        return Some(vec![node.to_string(), next.to_string()]);
                    }
                    _ => {}
                }
            } else {
                colour.insert(node, 2);
                stack.pop();
                path.pop();
            }
        }
    }
    None
}

/// Kahn's algorithm topological sort. Returns `None` if the graph has a cycle.
/// The graph is given as edges `(from, to)` meaning `from` must come before `to`.
pub fn topological_sort(edges: &[(String, String)]) -> Option<Vec<String>> {
    let adj = adjacency(edges);
    let mut indegree: BTreeMap<&str, usize> = BTreeMap::new();
    for n in adj.keys() {
        indegree.insert(n.as_str(), 0);
    }
    for (_, to) in edges {
        *indegree.entry(to.as_str()).or_default() += 1;
    }

    let mut queue: VecDeque<&str> = indegree
        .iter()
        .filter(|(_, d)| **d == 0)
        .map(|(n, _)| *n)
        .collect();
    let mut order: Vec<String> = Vec::new();

    while let Some(node) = queue.pop_front() {
        order.push(node.to_string());
        if let Some(neighbours) = adj.get(node) {
            for nb in neighbours {
                let d = indegree.get_mut(nb.as_str()).unwrap();
                *d -= 1;
                if *d == 0 {
                    queue.push_back(nb.as_str());
                }
            }
        }
    }

    if order.len() == adj.len() {
        Some(order)
    } else {
        None
    }
}

fn check_acyclic_role_skill(catalog: &CatalogVersion) -> Result<(), GraphError> {
    // The role-skill graph is bipartite (role -> skill). A cycle would require
    // a path from a skill back to a role, which structurally cannot happen
    // because edges only go role -> skill. We still validate for completeness
    // and treat any detected cycle as an error defensively.
    if let Some(cyc) = detect_cycle(&catalog.role_skill_edges) {
        return Err(GraphError::Cycle(cyc));
    }
    Ok(())
}

fn check_acyclic_prereq(catalog: &CatalogVersion) -> Result<(), GraphError> {
    if let Some(cyc) = detect_cycle(&catalog.skill_prereq_edges) {
        return Err(GraphError::Cycle(cyc));
    }
    Ok(())
}

/// Return the set of skills transitively required by a role, following
/// role -> skill edges and skill -> prerequisite edges.
pub fn skills_required_by_role(catalog: &CatalogVersion, role_code: &str) -> BTreeSet<String> {
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();

    // Direct skills of the role.
    for (role, skill) in &catalog.role_skill_edges {
        if role == role_code && visited.insert(skill.clone()) {
            queue.push_back(skill.clone());
        }
    }

    // Build prereq adjacency (skill -> its prerequisites).
    let prereq_adj = prereq_adjacency(catalog);

    while let Some(skill) = queue.pop_front() {
        if let Some(prereqs) = prereq_adj.get(&skill) {
            for p in prereqs {
                if visited.insert(p.clone()) {
                    queue.push_back(p.clone());
                }
            }
        }
    }
    visited
}

/// Adjacency map skill -> prerequisite skills.
pub fn prereq_adjacency(catalog: &CatalogVersion) -> BTreeMap<String, Vec<String>> {
    let mut adj: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for s in &catalog.skills {
        adj.entry(s.code.clone()).or_default();
    }
    for (skill, prereq) in &catalog.skill_prereq_edges {
        adj.entry(skill.clone()).or_default().push(prereq.clone());
    }
    adj
}

/// Return the set of role codes that transitively depend on `skill_code`.
///
/// A role depends on a skill if it directly requires it, or if it requires
/// another skill that (transitively) has `skill_code` as a prerequisite.
pub fn roles_requiring_skill(catalog: &CatalogVersion, skill_code: &str) -> BTreeSet<String> {
    // First compute the reverse-prereq closure: which skills have skill_code
    // as a (transitive) prerequisite.
    let mut depending_skills: BTreeSet<String> = BTreeSet::new();
    let mut stack: Vec<&str> = vec![skill_code];
    // reverse prereq: prereq -> skills that depend on it
    let mut reverse: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (skill, prereq) in &catalog.skill_prereq_edges {
        reverse
            .entry(prereq.as_str())
            .or_default()
            .push(skill.as_str());
    }
    while let Some(s) = stack.pop() {
        if let Some(dependents) = reverse.get(s) {
            for &d in dependents {
                if depending_skills.insert(d.to_string()) {
                    stack.push(d);
                }
            }
        }
    }
    depending_skills.insert(skill_code.to_string());

    // Now find every role that directly requires any of those skills.
    let mut roles: BTreeSet<String> = BTreeSet::new();
    for (role, skill) in &catalog.role_skill_edges {
        if depending_skills.contains(skill) {
            roles.insert(role.clone());
        }
    }
    roles
}

/// All skills that appear as a prerequisite target but are not themselves
/// required by any role (orphan / unreachable from roles). Useful for
/// diagnostics.
pub fn orphan_skills(catalog: &CatalogVersion) -> BTreeSet<String> {
    let mut reachable: BTreeSet<String> = BTreeSet::new();
    for role in &catalog.roles {
        let reqs = skills_required_by_role(catalog, &role.code);
        reachable.extend(reqs);
    }
    catalog
        .skills
        .iter()
        .map(|s| s.code.clone())
        .filter(|c| !reachable.contains(c))
        .collect()
}

/// Collect every distinct course code that participates in a course-skill
/// mapping.
pub fn mapped_courses(catalog: &CatalogVersion) -> IndexSet<String> {
    let mut set = IndexSet::new();
    for (course, _) in &catalog.course_skill_mappings {
        set.insert(course.clone());
    }
    set
}
