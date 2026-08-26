//! 无 I/O 的有向图：图解析、环检测（DFS 三色）、可达性与最短岗位路径（BFS）。
//!
//! 所有算法复杂度均为 O(V + E)（路径枚举按角色数 × BFS 计），不接触任何 I/O。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use crate::model::Catalog;

/// 以字符串为节点标识的有向图。邻接表去重且有序，保证输出确定性。
#[derive(Debug, Clone)]
pub struct DiGraph {
    adj: BTreeMap<String, BTreeSet<String>>,
}

impl Default for DiGraph {
    fn default() -> Self {
        Self::new()
    }
}

impl DiGraph {
    pub fn new() -> Self {
        Self {
            adj: BTreeMap::new(),
        }
    }

    /// 声明一个节点；已存在则无副作用。
    pub fn add_node(&mut self, node: impl Into<String>) {
        self.adj.entry(node.into()).or_default();
    }

    /// 添加一条有向边 `from -> to`；端点会自动登记为节点。重复边只计一次。
    pub fn add_edge(&mut self, from: impl Into<String>, to: impl Into<String>) {
        let from = from.into();
        let to = to.into();
        self.adj.entry(to.clone()).or_default();
        self.adj.entry(from).or_default().insert(to);
    }

    pub fn nodes(&self) -> impl Iterator<Item = &str> {
        self.adj.keys().map(String::as_str)
    }

    pub fn contains(&self, node: &str) -> bool {
        self.adj.contains_key(node)
    }

    pub fn out_edges(&self, node: &str) -> &BTreeSet<String> {
        static EMPTY: BTreeSet<String> = BTreeSet::new();
        self.adj.get(node).unwrap_or(&EMPTY)
    }

    /// 图中是否存在环。
    pub fn is_acyclic(&self) -> bool {
        self.cycles().is_empty()
    }

    /// 返回图中检测到的环，每个环表示为闭合节点序列（首节点在末尾重复）。
    ///
    /// 使用迭代式 DFS 三色标记（显式栈，避免长链上的递归栈溢出）：遇到灰色
    /// （在当前路径中）节点即发现一条回边，从路径中切出环。结果按环的字典序
    /// 去重并排序，保证稳定输出。
    pub fn cycles(&self) -> Vec<Vec<String>> {
        let mut color: HashMap<&str, u8> = HashMap::new(); // 0=白 1=灰 2=黑
        let mut path: Vec<&str> = Vec::new();
        let mut stack: Vec<(&str, Vec<&str>, usize)> = Vec::new();
        let mut found: BTreeSet<Vec<String>> = BTreeSet::new();

        enum Action<'a> {
            Advance(&'a str),
            Finish(&'a str),
        }

        for root in self.adj.keys() {
            if color.get(root.as_str()).copied().unwrap_or(0) != 0 {
                continue;
            }
            color.insert(root.as_str(), 1);
            path.push(root.as_str());
            stack.push((
                root.as_str(),
                self.out_edges(root).iter().map(String::as_str).collect(),
                0,
            ));

            loop {
                let action = {
                    let Some((node, edges, idx)) = stack.last_mut() else {
                        break;
                    };
                    if *idx < edges.len() {
                        let next = edges[*idx];
                        *idx += 1;
                        Action::Advance(next)
                    } else {
                        Action::Finish(node)
                    }
                };
                match action {
                    Action::Advance(next) => match color.get(next).copied().unwrap_or(0) {
                        0 => {
                            color.insert(next, 1);
                            path.push(next);
                            stack.push((
                                next,
                                self.out_edges(next).iter().map(String::as_str).collect(),
                                0,
                            ));
                        }
                        1 => {
                            let pos = path.iter().position(|n| *n == next).unwrap_or(0);
                            let mut cycle: Vec<String> =
                                path[pos..].iter().map(|n| n.to_string()).collect();
                            cycle.push(next.to_string());
                            found.insert(normalize_cycle(cycle));
                        }
                        _ => {}
                    },
                    Action::Finish(node) => {
                        color.insert(node, 2);
                        path.pop();
                        stack.pop();
                    }
                }
            }
        }
        found.into_iter().collect()
    }

    /// 从 `start` 出发沿边正向可达的全部节点（不含 start 自身）。
    pub fn reachable(&self, start: &str) -> HashSet<String> {
        let mut seen = HashSet::new();
        let mut queue = VecDeque::new();
        queue.push_back(start.to_string());
        while let Some(node) = queue.pop_front() {
            for next in self.out_edges(&node) {
                if seen.insert(next.clone()) {
                    queue.push_back(next.clone());
                }
            }
        }
        seen
    }

    /// BFS 求 `from -> to` 的最短路径（含两端）。边按字典序遍历，路径确定。
    pub fn shortest_path(&self, from: &str, to: &str) -> Option<Vec<String>> {
        if from == to {
            return Some(vec![from.to_string()]);
        }
        let mut prev: HashMap<String, String> = HashMap::new();
        let mut queue: VecDeque<String> = VecDeque::new();
        let mut seen = HashSet::new();
        seen.insert(from.to_string());
        queue.push_back(from.to_string());
        while let Some(node) = queue.pop_front() {
            for next in self.out_edges(&node) {
                if seen.insert(next.clone()) {
                    prev.insert(next.clone(), node.clone());
                    if next == to {
                        let mut path = vec![to.to_string()];
                        let mut cur = next.clone();
                        while let Some(p) = prev.get(&cur) {
                            path.push(p.clone());
                            cur = p.clone();
                        }
                        path.reverse();
                        return Some(path);
                    }
                    queue.push_back(next.clone());
                }
            }
        }
        None
    }
}

/// 把环旋转到字典序最小的起点，使同一环的不同切法去重。
fn normalize_cycle(mut cycle: Vec<String>) -> Vec<String> {
    cycle.pop(); // 去掉末尾重复的闭合节点
    let mut min_idx = 0;
    for (i, node) in cycle.iter().enumerate().skip(1) {
        if node < &cycle[min_idx] {
            min_idx = i;
        }
    }
    cycle.rotate_left(min_idx);
    cycle.push(cycle[0].clone());
    cycle
}

/// 岗位能力图：节点为岗位与能力；边为 `岗位 -> 能力` 与 `能力 -> 先修能力`。
pub fn capability_graph(catalog: &Catalog) -> DiGraph {
    let mut g = DiGraph::new();
    for role in &catalog.roles {
        g.add_node(role.code.clone());
    }
    for skill in &catalog.skills {
        g.add_node(skill.code.clone());
    }
    for e in &catalog.role_skills {
        g.add_edge(e.role_code.clone(), e.skill_code.clone());
    }
    for e in &catalog.skill_deps {
        g.add_edge(e.skill_code.clone(), e.requires_code.clone());
    }
    g
}

/// 课程先修图：节点为课程；边为 `后续课程 -> 先修课程`。
pub fn prereq_graph(catalog: &Catalog) -> DiGraph {
    let mut g = DiGraph::new();
    for course in &catalog.courses {
        g.add_node(course.code.clone());
    }
    for e in &catalog.prereqs {
        g.add_edge(e.course_code.clone(), e.requires_code.clone());
    }
    g
}
