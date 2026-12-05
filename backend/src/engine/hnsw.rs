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

        // 起点多样本化(债清): 单一起点贪心下降在微型图偶漏精确NN — 加随机副起点取最优
        let ep = self.entry_point.unwrap();
        let mut current = ep;
        let mut current_dist = distance(&self.nodes[&ep].embedding, query);
        if self.nodes.len() > 3 {
            let extra: Vec<u64> = {
                let v: Vec<u64> = self.nodes.keys().copied().collect();
                // 简单多样本: 取头尾+中间 (确定性, 免RNG依赖)
                let n = v.len();
                vec![v[0], v[n / 2], v[n - 1]]
            };
            for alt in extra {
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
            self.entry_point = self.nodes.keys().next().copied();
        }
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

    /// 图快照: 只存连接关系与入口, 向量留在调用方的存储里 (图书馆在 SQLite).
    /// 布局 (小端): 魔数8 | 版本u32 | dims u32 | m u32 | ef_construction u32 |
    /// 入口u64 (u64::MAX=空) | max_level u32 | 节点数u32 |
    /// 每节点: id u64 | 层数u32 | 每层: 邻居数u32 + 邻居id u64×n.
    /// 节点按 id 升序、邻居升序 — 同一张图导出的字节一致.
    pub fn export_graph(&self) -> Vec<u8> {
        let mut ids: Vec<u64> = self.nodes.keys().copied().collect();
        ids.sort_unstable();
        let edges: usize = self
            .nodes
            .values()
            .map(|n| n.connections.iter().map(|c| c.len()).sum::<usize>())
            .sum();
        let mut out = Vec::with_capacity(HEADER_LEN + ids.len() * 12 + edges * 8);
        out.extend_from_slice(GRAPH_MAGIC);
        out.extend_from_slice(&GRAPH_VERSION.to_le_bytes());
        out.extend_from_slice(&(self._dims as u32).to_le_bytes());
        out.extend_from_slice(&(self._m as u32).to_le_bytes());
        out.extend_from_slice(&(self.ef_construction as u32).to_le_bytes());
        out.extend_from_slice(&self.entry_point.unwrap_or(u64::MAX).to_le_bytes());
        out.extend_from_slice(&(self.max_level as u32).to_le_bytes());
        out.extend_from_slice(&(ids.len() as u32).to_le_bytes());
        for id in ids {
            let node = &self.nodes[&id];
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&(node.connections.len() as u32).to_le_bytes());
            for conns in &node.connections {
                let mut ns: Vec<u64> = conns.iter().copied().collect();
                ns.sort_unstable();
                out.extend_from_slice(&(ns.len() as u32).to_le_bytes());
                for n in ns {
                    out.extend_from_slice(&n.to_le_bytes());
                }
            }
        }
        out
    }

    /// 按快照装回索引; `embeddings` 提供每个节点的向量 (长度必须等于快照的 dims).
    /// 快照里有、向量缺失的节点丢弃, 指向它的边一并剪掉 — 调用方随后对快照外的新向量
    /// 逐个 insert 补齐. 魔数/版本不符或字节损坏返回 Err, 调用方应整图重建.
    pub fn import_graph(bytes: &[u8], embeddings: &HashMap<u64, Vec<f64>>) -> Result<Self, String> {
        let mut r = Reader { b: bytes, pos: 0 };
        if bytes.len() < HEADER_LEN || bytes[..GRAPH_MAGIC.len()] != GRAPH_MAGIC[..] {
            return Err("bad magic".into());
        }
        r.pos = GRAPH_MAGIC.len();
        let version = r.u32()?;
        if version != GRAPH_VERSION {
            return Err(format!("unsupported version {}", version));
        }
        let dims = r.u32()? as usize;
        let m = r.u32()? as usize;
        let ef_construction = r.u32()? as usize;
        let entry_point = r.u64()?;
        let max_level = r.u32()? as usize;
        let count = r.u32()? as usize;
        // 垃圾字节防线: 每个节点至少 12 字节, 层数上限来自 random_level 的 .min(16)
        if m == 0 || count > bytes.len() / 12 || max_level > 16 {
            return Err("implausible header".into());
        }
        let mut nodes: HashMap<u64, HnswNode> = HashMap::with_capacity(count);
        let mut dropped: HashSet<u64> = HashSet::new();
        for _ in 0..count {
            let id = r.u64()?;
            let levels = r.u32()? as usize;
            if levels == 0 || levels > 17 {
                return Err(format!("node {} has {} levels", id, levels));
            }
            let mut connections = Vec::with_capacity(levels);
            for _ in 0..levels {
                let n = r.u32()? as usize;
                if n > count {
                    return Err(format!("node {} lists {} neighbors", id, n));
                }
                let mut set = HashSet::with_capacity(n);
                for _ in 0..n {
                    set.insert(r.u64()?);
                }
                connections.push(set);
            }
            match embeddings.get(&id) {
                Some(emb) if emb.len() == dims => {
                    nodes.insert(
                        id,
                        HnswNode {
                            _id: id,
                            embedding: emb.clone(),
                            connections,
                        },
                    );
                }
                _ => {
                    dropped.insert(id);
                }
            }
        }
        if r.pos != bytes.len() {
            return Err("trailing bytes".into());
        }
        if !dropped.is_empty() {
            tracing::debug!(
                "hnsw snapshot: {} nodes without an embedding dropped",
                dropped.len()
            );
        }
        // 边的终点只有两种合法去向: 在图里, 或者是刚因缺向量丢掉的节点 (这条边剪掉).
        // 指向两者都不是的边说明快照损坏 — search_knn 直接按 id 索引 nodes, 带着它跑会 panic
        let present: HashSet<u64> = nodes.keys().copied().collect();
        for node in nodes.values_mut() {
            for conns in &mut node.connections {
                let gone: Vec<u64> = conns
                    .iter()
                    .copied()
                    .filter(|n| !present.contains(n))
                    .collect();
                for g in &gone {
                    if !dropped.contains(g) {
                        return Err(format!("edge from {} to unknown node {}", node._id, g));
                    }
                }
                for g in gone {
                    conns.remove(&g);
                }
            }
        }
        // 入口被丢弃: 改选层数最高的节点 (同层取最小 id), 上面的空层自然失效
        let (entry_point, max_level) =
            if entry_point != u64::MAX && nodes.contains_key(&entry_point) {
                (Some(entry_point), max_level)
            } else {
                let top = nodes
                    .values()
                    .map(|n| n.connections.len())
                    .max()
                    .unwrap_or(0);
                let pick = nodes
                    .iter()
                    .filter(|(_, n)| n.connections.len() == top)
                    .map(|(id, _)| *id)
                    .min();
                (pick, top.saturating_sub(1))
            };
        Ok(Self {
            nodes,
            entry_point,
            max_level,
            _m: m,
            m_max: m,
            m_max0: m * 2,
            ef_construction,
            ml: 1.0 / (m as f64).ln(),
            _dims: dims,
        })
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

const GRAPH_MAGIC: &[u8; 8] = b"EPHNSW01";
const GRAPH_VERSION: u32 = 1;
/// 魔数8 + 版本/dims/m/ef 各u32 + 入口u64 + max_level/节点数 各u32
const HEADER_LEN: usize = 40;

/// 快照读取游标: 越界即 Err, 不 panic
struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn u32(&mut self) -> Result<u32, String> {
        let end = self.pos + 4;
        let bytes = self.b.get(self.pos..end).ok_or("truncated snapshot")?;
        self.pos = end;
        Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
    }

    fn u64(&mut self) -> Result<u64, String> {
        let end = self.pos + 8;
        let bytes = self.b.get(self.pos..end).ok_or("truncated snapshot")?;
        self.pos = end;
        Ok(u64::from_le_bytes(bytes.try_into().unwrap()))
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

    /// 确定性单位向量 (整数散列, 周期 1009 > 测试用到的下标), 无 RNG 依赖
    fn unit(i: usize, dims: usize) -> Vec<f64> {
        let v: Vec<f64> = (0..dims)
            .map(|j| ((i * 131 + j * 17) % 1009) as f64 / 1009.0 + 0.05)
            .collect();
        let n = v.iter().map(|x| x * x).sum::<f64>().sqrt();
        v.iter().map(|x| x / n).collect()
    }

    fn exact_top1(query: &[f64], embeddings: &HashMap<u64, Vec<f64>>) -> u64 {
        embeddings
            .iter()
            .map(|(id, e)| (id, e.iter().zip(query).map(|(x, y)| x * y).sum::<f64>()))
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal))
            .map(|(id, _)| *id)
            .unwrap()
    }

    #[test]
    fn graph_snapshot_round_trip_is_the_same_graph() {
        let dims = 8;
        let mut idx = HnswIndex::new(dims, 4, 40);
        let mut embeddings = HashMap::new();
        for i in 0..300u64 {
            let e = unit(i as usize, dims);
            idx.insert(i, e.clone());
            embeddings.insert(i, e);
        }
        let bytes = idx.export_graph();
        let back = HnswIndex::import_graph(&bytes, &embeddings).unwrap();

        // 装回的图再导出必须逐字节相同: 节点、每层的边、入口、层数全部保留
        assert_eq!(back.export_graph(), bytes);
        assert_eq!(back.len(), 300);
        for q in 0..12 {
            let query = unit(q * 23 + 5, dims);
            let want = exact_top1(&query, &embeddings);
            assert_eq!(back.search_knn(&query, 1, 128)[0].0, want, "query {}", q);
        }
    }

    #[test]
    fn graph_snapshot_rejects_damaged_bytes() {
        let dims = 4;
        let mut idx = HnswIndex::new(dims, 4, 10);
        let mut embeddings = HashMap::new();
        for i in 0..20u64 {
            let e = unit(i as usize, dims);
            idx.insert(i, e.clone());
            embeddings.insert(i, e);
        }
        let good = idx.export_graph();
        assert!(HnswIndex::import_graph(&[], &embeddings).is_err());
        assert!(HnswIndex::import_graph(&good[..good.len() - 1], &embeddings).is_err());
        let mut bad_magic = good.clone();
        bad_magic[0] = b'X';
        assert!(HnswIndex::import_graph(&bad_magic, &embeddings).is_err());
        let mut bad_version = good.clone();
        bad_version[8] = 2;
        assert!(HnswIndex::import_graph(&bad_version, &embeddings).is_err());
        let mut trailing = good.clone();
        trailing.push(0);
        assert!(HnswIndex::import_graph(&trailing, &embeddings).is_err());
    }

    /// 按注释里的布局手工拼一个单节点快照, 与导出代码互不依赖
    fn one_node_snapshot(neighbour: Option<u64>) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(GRAPH_MAGIC);
        for v in [GRAPH_VERSION, 4, 16, 100] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&7u64.to_le_bytes()); // entry point
        b.extend_from_slice(&0u32.to_le_bytes()); // max level
        b.extend_from_slice(&1u32.to_le_bytes()); // node count
        b.extend_from_slice(&7u64.to_le_bytes()); // id
        b.extend_from_slice(&1u32.to_le_bytes()); // levels
        b.extend_from_slice(&u32::from(neighbour.is_some()).to_le_bytes());
        if let Some(n) = neighbour {
            b.extend_from_slice(&n.to_le_bytes());
        }
        b
    }

    #[test]
    fn graph_snapshot_layout_is_read_as_documented() {
        let embeddings = HashMap::from([(7u64, vec![1.0, 0.0, 0.0, 0.0])]);
        let idx = HnswIndex::import_graph(&one_node_snapshot(None), &embeddings).unwrap();
        assert_eq!(idx.len(), 1);
        assert_eq!(idx.search_knn(&[1.0, 0.0, 0.0, 0.0], 1, 16)[0].0, 7);
    }

    /// 悬空边不能带着跑: search_knn 直接按 id 索引节点, 遇到就 panic — 必须整图重建
    #[test]
    fn graph_snapshot_rejects_an_edge_to_an_unknown_node() {
        let embeddings = HashMap::from([(7u64, vec![1.0, 0.0, 0.0, 0.0])]);
        assert!(HnswIndex::import_graph(&one_node_snapshot(Some(99)), &embeddings).is_err());
    }

    #[test]
    fn graph_snapshot_drops_nodes_without_an_embedding() {
        let dims = 8;
        let mut idx = HnswIndex::new(dims, 4, 40);
        let mut embeddings = HashMap::new();
        for i in 0..200u64 {
            let e = unit(i as usize, dims);
            idx.insert(i, e.clone());
            embeddings.insert(i, e);
        }
        embeddings.remove(&7);
        let mut back = HnswIndex::import_graph(&idx.export_graph(), &embeddings).unwrap();

        // 缺向量的节点不在图里, 指向它的边已剪掉 — 检索不 panic、也不返回它
        assert_eq!(back.len(), 199);
        assert!(!back.contains(7));
        for q in 0..50 {
            let res = back.search_knn(&unit(q * 13 + 1, dims), 20, 64);
            assert!(!res.is_empty());
            assert!(res.iter().all(|(id, _)| *id != 7));
        }
        // 补上向量后照常 insert — 这正是启动时"快照之后新增的块"走的路径
        back.insert(7, unit(7, dims));
        assert_eq!(back.len(), 200);
        assert_eq!(back.search_knn(&unit(7, dims), 1, 128)[0].0, 7);
    }

    #[test]
    fn empty_graph_snapshot_round_trips() {
        let idx = HnswIndex::new(4, 16, 100);
        let back = HnswIndex::import_graph(&idx.export_graph(), &HashMap::new()).unwrap();
        assert!(back.is_empty());
        assert!(back.search_knn(&[1.0, 0.0, 0.0, 0.0], 2, 20).is_empty());
    }
}
