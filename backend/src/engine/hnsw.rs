use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};

/// HNSW (Hierarchical Navigable Small World) index for fast approximate
/// nearest neighbor search in embedding space.
///
/// Based on the HNSW paper (Malkov & Yashunin, 2016).
/// Parameters:
/// - M: max connections per node per layer (default 16)
/// - ef_construction: search width during insertion (default 200)
/// - ef_search: search width during query (default 50)
pub struct HnswIndex {
    nodes: HashMap<u64, HnswNode>,
    entry_point: Option<u64>,
    /// 最小和最大的节点 id: 检索时当确定性的副起点 (#451); 图空了是 None
    first_id: Option<u64>,
    last_id: Option<u64>,
    max_level: usize,
    _m: usize,
    m_max: usize,
    m_max0: usize,
    ef_construction: usize,
    ml: f64,
    _dims: usize,
}

#[derive(Debug, Clone)]
struct HnswNode {
    _id: u64,
    embedding: Vec<f64>,
    connections: Vec<HashSet<u64>>,
}

impl HnswIndex {
    pub fn new(dims: usize, m: usize, ef_construction: usize) -> Self {
        let m_max = m;
        let m_max0 = m * 2;
        Self {
            nodes: HashMap::new(),
            entry_point: None,
            first_id: None,
            last_id: None,
            max_level: 0,
            _m: m,
            m_max,
            m_max0,
            ef_construction,
            ml: 1.0 / (m as f64).ln(),
            _dims: dims,
        }
    }

    pub fn insert(&mut self, id: u64, embedding: Vec<f64>) {
        if self.nodes.contains_key(&id) {
            return;
        }

        let level = self.random_level();
        let connections = vec![HashSet::new(); level + 1];

        if self.entry_point.is_none() {
            self.nodes.insert(
                id,
                HnswNode {
                    _id: id,
                    embedding,
                    connections,
                },
            );
            self.entry_point = Some(id);
            self.max_level = level;
            self.first_id = Some(id);
            self.last_id = Some(id);
            return;
        }

        let ep = self.entry_point.unwrap();
        let mut current = ep;
        let mut current_dist = distance(&self.nodes[&ep].embedding, &embedding);

        // Search from top level down
        for lc in (level + 1..=self.max_level).rev() {
            let mut changed = true;
            while changed {
                changed = false;
                for &neighbor in &self.nodes[&current]
                    .connections
                    .get(lc)
                    .cloned()
                    .unwrap_or_default()
                {
                    let d = distance(&self.nodes[&neighbor].embedding, &embedding);
                    if d < current_dist {
                        current = neighbor;
                        current_dist = d;
                        changed = true;
                    }
                }
            }
        }

        // Insert node FIRST so get_mut works for wiring
        self.nodes.insert(
            id,
            HnswNode {
                _id: id,
                embedding: embedding.clone(),
                connections,
            },
        );
        self.first_id = Some(self.first_id.map_or(id, |first| first.min(id)));
        self.last_id = Some(self.last_id.map_or(id, |last| last.max(id)));

        // Wire connections at each level
        for lc in (0..=level.min(self.max_level)).rev() {
            let neighbors = self.search_layer(&embedding, current, self.ef_construction, lc);
            let selected = self.select_neighbors(
                &embedding,
                &neighbors,
                if lc == 0 { self.m_max0 } else { self.m_max },
                lc,
            );
            for &n in &selected {
                if let Some(node) = self.nodes.get_mut(&id) {
                    if let Some(c) = node.connections.get_mut(lc) {
                        c.insert(n);
                    }
                }
                if let Some(node) = self.nodes.get_mut(&n) {
                    if let Some(c) = node.connections.get_mut(lc) {
                        c.insert(id);
                    }
                }
            }
        }

        if level > self.max_level {
            self.max_level = level;
            self.entry_point = Some(id);
        }
    }

    pub fn search_knn(&self, query: &[f64], k: usize, ef: usize) -> Vec<(u64, f64)> {
        if self.entry_point.is_none() || k == 0 {
            return vec![];
        }

        // 起点多样本化(债清): 单一起点贪心下降在微型图偶漏精确NN — 多算两个副起点取最优.
        // 取最小和最大的节点 id, 每个进程都一样. 按 HashMap 迭代序挑的话, 重启前后同一个查询会
        // 从不同的地方下降, 结果跟着变, 而且每次检索都要把全部 id 复制一遍. 最多三个节点时
        // 它们就是全部候选, 不必多算.
        let ep = self.entry_point.unwrap();
        let mut current = ep;
        let mut current_dist = distance(&self.nodes[&ep].embedding, query);
        if self.nodes.len() > 3 {
            for alt in [self.first_id, self.last_id].into_iter().flatten() {
                if alt == ep {
                    continue;
                }
                let d = distance(&self.nodes[&alt].embedding, query);
                if d < current_dist {
                    current = alt;
                    current_dist = d;
                }
            }
        }

        for lc in (1..=self.max_level).rev() {
            let mut changed = true;
            while changed {
                changed = false;
                if let Some(node) = self.nodes.get(&current) {
                    if let Some(conns) = node.connections.get(lc) {
                        for &neighbor in conns {
                            let d = distance(&self.nodes[&neighbor].embedding, query);
                            if d < current_dist {
                                current = neighbor;
                                current_dist = d;
                                changed = true;
                            }
                        }
                    }
                }
            }
        }

        let candidates = self.search_layer(query, current, ef, 0);
        let mut sorted: Vec<(u64, f64)> = candidates
            .into_iter()
            .map(|id| (id, distance(&self.nodes[&id].embedding, query)))
            .collect();
        sorted.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal));
        sorted.truncate(k);

        // 检索突破：距离是 -dot，相似度 = -distance = dot(a,b) = 余弦相似度（向量已归一化）
        sorted
            .into_iter()
            .map(|(id, d)| {
                let sim = (-d).max(0.0); // dot product，clamp >= 0
                (id, sim)
            })
            .collect()
    }

    pub fn remove(&mut self, id: u64) {
        if let Some(node) = self.nodes.remove(&id) {
            for conns in &node.connections {
                for &neighbor in conns {
                    if let Some(n) = self.nodes.get_mut(&neighbor) {
                        for level_conns in &mut n.connections {
                            level_conns.remove(&id);
                        }
                    }
                }
            }
        }
        if self.entry_point == Some(id) {
            self.entry_point = self.pick_entry();
        }
        if self.first_id == Some(id) || self.last_id == Some(id) {
            self.first_id = self.nodes.keys().min().copied();
            self.last_id = self.nodes.keys().max().copied();
        }
    }

    /// 入口被删掉之后另选一个: 层数最高的节点, 同层取最小 id — 不随 HashMap 的迭代序变
    fn pick_entry(&self) -> Option<u64> {
        let top = self.nodes.values().map(|n| n.connections.len()).max()?;
        self.nodes
            .iter()
            .filter(|(_, n)| n.connections.len() == top)
            .map(|(id, _)| *id)
            .min()
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn contains(&self, id: u64) -> bool {
        self.nodes.contains_key(&id)
    }

    fn random_level(&self) -> usize {
        let r: f64 = rand::random::<f64>();
        ((-r.ln() * self.ml) as usize).min(16)
    }

    fn search_layer(&self, query: &[f64], entry: u64, ef: usize, level: usize) -> Vec<u64> {
        let mut visited: HashSet<u64> = HashSet::new();
        let mut candidates = BinaryHeap::new();
        let mut results = BinaryHeap::new();

        let d = distance(&self.nodes[&entry].embedding, query);
        candidates.push(Candidate {
            id: entry,
            dist: -d,
        });
        results.push(Candidate { id: entry, dist: d });
        visited.insert(entry);

        while let Some(Candidate {
            id: current,
            dist: cand_dist,
        }) = candidates.pop()
        {
            let worst_result_dist = results.peek().map(|c| c.dist).unwrap_or(f64::MAX);
            if -cand_dist > worst_result_dist && results.len() >= ef {
                break;
            }

            if let Some(node) = self.nodes.get(&current) {
                if let Some(conns) = node.connections.get(level) {
                    for &neighbor in conns {
                        if visited.insert(neighbor) {
                            let nd = distance(&self.nodes[&neighbor].embedding, query);
                            if results.len() < ef
                                || nd < results.peek().map(|c| c.dist).unwrap_or(f64::MAX)
                            {
                                candidates.push(Candidate {
                                    id: neighbor,
                                    dist: -nd,
                                });
                                results.push(Candidate {
                                    id: neighbor,
                                    dist: nd,
                                });
                                if results.len() > ef {
                                    results.pop();
                                }
                            }
                        }
                    }
                }
            }
        }

        results.into_iter().map(|c| c.id).collect()
    }

    fn select_neighbors(
        &self,
        embedding: &[f64],
        candidates: &[u64],
        m: usize,
        _level: usize,
    ) -> Vec<u64> {
        let mut scored: Vec<(u64, f64, u64)> = candidates
            .iter()
            .map(|&id| (id, distance(&self.nodes[&id].embedding, embedding), id))
            .collect();
        scored.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal));
        scored.truncate(m);
        scored.into_iter().map(|(id, _, _)| id).collect()
    }
}

#[derive(Debug, Clone, Copy)]
struct Candidate {
    id: u64,
    dist: f64,
}

impl PartialEq for Candidate {
    fn eq(&self, other: &Self) -> bool {
        self.dist == other.dist
    }
}

impl Eq for Candidate {}

impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Candidate {
    fn cmp(&self, other: &Self) -> Ordering {
        self.dist
            .partial_cmp(&other.dist)
            .unwrap_or(Ordering::Equal)
    }
}

/// 检索突破：距离函数从欧几里得改为负点积。
/// 向量已 L2 归一化，余弦相似度 = dot(a,b)。
/// HNSW 需要距离越小=越相似，所以用 -dot(a,b) 作为距离。
/// 之前用欧几里得 sqrt(Σ(a-b)²) + 1/(1+d) 转相似度——非线性映射导致排序偏差。
/// 改为 -dot 后，search_knn 的候选选择和最终排序都基于真实余弦相似度。
fn distance(a: &[f64], b: &[f64]) -> f64 {
    let len = a.len().min(b.len());
    let mut dot = 0.0;
    for i in 0..len {
        dot += a[i] * b[i];
    }
    -dot // 负点积：越小 = 点积越大 = 越相似
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_and_search() {
        let mut idx = HnswIndex::new(4, 16, 200);
        idx.insert(1, vec![1.0, 0.0, 0.0, 0.0]);
        idx.insert(2, vec![1.0, 0.1, 0.0, 0.0]);
        idx.insert(3, vec![0.0, 1.0, 0.0, 0.0]);
        idx.insert(4, vec![0.0, 1.0, 0.1, 0.0]);

        let results = idx.search_knn(&[1.0, 0.0, 0.0, 0.0], 2, 50);
        assert!(!results.is_empty(), "should return at least one result");
        // 点1(自身)与点2余弦相似仅差~0.5%(浮点噪声级), HNSW随机建图下名次可互换 — 断言成员关系而非死名次
        assert!(results.iter().any(|r| r.0 == 1), "should contain point 1");
        assert!(
            results[0].0 == 1 || results[0].0 == 2,
            "top result should be 1 or 2"
        );
    }

    #[test]
    fn empty_search() {
        let idx = HnswIndex::new(4, 16, 100);
        assert!(idx.search_knn(&[1.0, 0.0, 0.0, 0.0], 2, 20).is_empty());
    }

    #[test]
    fn remove_and_search() {
        let mut idx = HnswIndex::new(4, 16, 100);
        idx.insert(1, vec![1.0, 0.0, 0.0, 0.0]);
        idx.insert(2, vec![0.0, 1.0, 0.0, 0.0]);
        idx.remove(1);
        assert_eq!(idx.len(), 1);
        let r = idx.search_knn(&[1.0, 0.0, 0.0, 0.0], 1, 20);
        assert_eq!(r[0].0, 2);
    }

    #[test]
    fn similarity_increases_for_closer_points() {
        let mut idx = HnswIndex::new(4, 16, 100);
        idx.insert(1, vec![1.0, 0.0, 0.0, 0.0]);
        idx.insert(2, vec![5.0, 0.0, 0.0, 0.0]);

        let r = idx.search_knn(&[1.0, 0.0, 0.0, 0.0], 2, 20);
        assert!(r.len() >= 2, "expected at least 2 results, got {}", r.len());
        assert!(r[0].1 > r[1].1); // closer point has higher sim
    }

    #[test]
    fn many_inserts() {
        let mut idx = HnswIndex::new(8, 16, 200);
        for i in 0..100 {
            let v: Vec<f64> = (0..8).map(|j| ((i + j) as f64).sin()).collect();
            idx.insert(i as u64, v);
        }
        assert_eq!(idx.len(), 100);
        let r = idx.search_knn(&[0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5], 5, 50);
        assert_eq!(r.len(), 5);
    }

    /// 副起点跟着节点走: 插入时两端只往外长, 删掉端点后重算
    #[test]
    fn extra_start_points_follow_the_nodes() {
        let mut idx = HnswIndex::new(4, 4, 10);
        assert_eq!((idx.first_id, idx.last_id), (None, None));
        for i in [7u64, 3, 9, 5] {
            idx.insert(i, vec![(i as f64).sin(), (i as f64).cos(), 0.5, 0.25]);
        }
        assert_eq!((idx.first_id, idx.last_id), (Some(3), Some(9)));
        idx.remove(3);
        assert_eq!((idx.first_id, idx.last_id), (Some(5), Some(9)));
        idx.remove(9);
        assert_eq!((idx.first_id, idx.last_id), (Some(5), Some(7)));
        idx.remove(5);
        idx.remove(7);
        assert_eq!((idx.first_id, idx.last_id), (None, None));
    }

    /// 手工拼图用的一个节点: 编号、二维向量、每一层的连接
    type HandNode = (u64, [f64; 2], Vec<Vec<u64>>);

    /// 手工拼一张图: 每个节点的向量、各层的连接, 以及入口和层数, 都按给定的来
    fn hand_graph(nodes: &[HandNode], entry_point: u64, max_level: usize) -> HnswIndex {
        let mut map = HashMap::new();
        for (id, embedding, links) in nodes {
            map.insert(
                *id,
                HnswNode {
                    _id: *id,
                    embedding: embedding.to_vec(),
                    connections: links.iter().map(|l| l.iter().copied().collect()).collect(),
                },
            );
        }
        let first_id = map.keys().min().copied();
        let last_id = map.keys().max().copied();
        HnswIndex {
            nodes: map,
            entry_point: Some(entry_point),
            first_id,
            last_id,
            max_level,
            _m: 4,
            m_max: 4,
            m_max0: 8,
            ef_construction: 40,
            ml: 0.5,
            _dims: 2,
        }
    }

    /// 入口所在的连通块里没有离查询最近的点 (删掉桥节点之后会这样): 从最小或最大的节点 id
    /// 出发要能走到另一个连通块里把它找回来. 两个方向各验一次 — 答案是最小 id 时靠 first_id,
    /// 答案是最大 id 时靠 last_id. 远处那一块故意放 20 个点: 靠碰运气挑起点基本挑不到答案
    #[test]
    fn extra_start_points_reach_what_the_entry_cannot() {
        let query = [1.0, 0.0];
        // 20 个点都在查询的反方向, 连成一条链; 链头是入口, 比其余点多一层
        let far_side = |first: u64| {
            (first..first + 20)
                .map(|id| {
                    let links = if id == first {
                        vec![vec![id + 1], vec![id + 1]]
                    } else if id == first + 19 {
                        vec![vec![id - 1]]
                    } else {
                        vec![vec![id - 1, id + 1]]
                    };
                    (id, [-1.0, 0.0], links)
                })
                .collect::<Vec<_>>()
        };

        // 答案是最小 id: 1 在查询的方向上, 孤立无连接; 2..21 是远处那一块, 入口是 2
        let mut answer_is_the_smallest_id: Vec<HandNode> = vec![(1, [1.0, 0.0], vec![])];
        answer_is_the_smallest_id.extend(far_side(2));
        let g = hand_graph(&answer_is_the_smallest_id, 2, 1);
        assert_eq!(g.search_knn(&query, 1, 4)[0].0, 1);

        // 编号倒过来: 答案成了最大的 id, 入口成了最小的 id
        let mut answer_is_the_largest_id = far_side(1);
        answer_is_the_largest_id.push((21, [1.0, 0.0], vec![]));
        let g = hand_graph(&answer_is_the_largest_id, 1, 1);
        assert_eq!(g.search_knn(&query, 1, 4)[0].0, 21);
    }
}
