use parking_lot::{Mutex, RwLock};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::Arc;

use crate::domain::space::Space;
use crate::domain::tetra::{MemoryPayload, TetraId, Tetrahedron};
use crate::engine::vector::VectorLayer;

fn strip_session_prefix(text: &str) -> &str {
    let trimmed = text.trim_start();
    if !trimmed.starts_with('[') {
        return text;
    }
    if let Some(end) = trimmed.find(']') {
        let bracket = &trimmed[..end + 1];
        if bracket.starts_with("[session_")
            || bracket.starts_with("[session|")
            || bracket.starts_with("[finding]")
            || bracket.starts_with("[decision]")
            || bracket.starts_with("[pattern]")
            || bracket.starts_with("[preference]")
        {
            return trimmed[end + 1..].trim_start();
        }
        if bracket.contains("|")
            && (bracket.contains("am") || bracket.contains("pm"))
            && bracket.len() < 80
        {
            let after = trimmed[end + 1..].trim_start();
            if !after.is_empty() {
                return after;
            }
        }
    }
    text
}

use super::cognitive::CognitiveEngine;
use super::embedding::EmbeddingService;
use super::hnsw::HnswIndex;
use super::knowledge::KnowledgeGraph;

pub struct SearchEngineState {
    pub hnsw: RwLock<HnswIndex>,
    pub search_total: AtomicU64,
    pub search_hits: AtomicU64,
    pub search_miss_queries: Mutex<std::collections::VecDeque<String>>,
    pub search_top_labels: Mutex<HashMap<String, u32>>,
    pub access_counts: Mutex<HashMap<TetraId, u32>>,
    df_cache: Mutex<Option<DfCache>>,
    /// Document tokens are reused only within the searchable-memory revision.
    doc_token_cache: Mutex<DocTokenCache>,
    /// P3-2 SR 谱网格码索引(与 HNSW 同步重建)。
    /// PPR BFS 只覆盖 3 跳/2000 节点, 谱检索覆盖全图——补全远距离关联。
    pub spectral: RwLock<Option<super::spectral::SpectralIndex>>,
}

struct DfCache {
    search_revision: u64,
    df_map: Arc<HashMap<String, usize>>,
    doc_count: usize,
    avg_dl: f64,
}

#[derive(Default)]
struct DocTokenCache {
    search_revision: Option<u64>,
    documents: HashMap<TetraId, (Vec<String>, usize)>,
}

struct DfSearchData {
    df_map: Arc<HashMap<String, usize>>,
    doc_count: usize,
    avg_dl: f64,
    search_revision: u64,
    space_snapshot: Option<Vec<Tetrahedron>>,
}

impl SearchEngineState {
    #[allow(clippy::type_complexity)] // 集成清偿: 类型别名重构另立
    pub fn new(hnsw: HnswIndex) -> Self {
        Self {
            hnsw: RwLock::new(hnsw),
            search_total: AtomicU64::new(0),
            search_hits: AtomicU64::new(0),
            search_miss_queries: Mutex::new(std::collections::VecDeque::new()),
            search_top_labels: Mutex::new(HashMap::new()),
            access_counts: Mutex::new(HashMap::new()),
            df_cache: Mutex::new(None),
            doc_token_cache: Mutex::new(DocTokenCache::default()),
            spectral: RwLock::new(None),
        }
    }

    pub fn access_counts_snapshot(&self) -> Vec<(TetraId, u32)> {
        self.access_counts
            .lock()
            .iter()
            .map(|(k, v)| (*k, *v))
            .collect()
    }

    pub fn invalidate_df_cache(&self) {
        *self.df_cache.lock() = None;
        *self.doc_token_cache.lock() = DocTokenCache::default();
    }

    /// 获取或构建文档 token（缓存），避免 BM25 评分时对同一文档重复 tokenize
    fn get_doc_tokens(
        &self,
        tetra_id: TetraId,
        content: &str,
        aliases: &[String],
        search_revision: u64,
    ) -> Vec<String> {
        {
            let mut cache = self.doc_token_cache.lock();
            if cache.search_revision != Some(search_revision) {
                cache.search_revision = Some(search_revision);
                cache.documents.clear();
            }
            if let Some((tokens, _)) = cache.documents.get(&tetra_id) {
                return tokens.clone();
            }
        }
        let content_lower = strip_session_prefix(content).to_lowercase();
        let alias_text = aliases.join(" ").to_lowercase();
        let doc_text = format!("{} {}", content_lower, alias_text);
        let tokens = tokenize(&doc_text);
        let mut cache = self.doc_token_cache.lock();
        if cache.search_revision == Some(search_revision) {
            cache
                .documents
                .insert(tetra_id, (tokens.clone(), tokens.len()));
        }
        tokens
    }

    fn get_or_build_df(
        &self,
        search_revision: u64,
        load_snapshot: impl FnOnce() -> (u64, Vec<Tetrahedron>),
    ) -> DfSearchData {
        if let Some(cached) = self.cached_df(search_revision) {
            return cached;
        }

        let (search_revision, tetras) = load_snapshot();
        self.get_or_build_df_from_snapshot(search_revision, tetras)
    }

    fn cached_df(&self, search_revision: u64) -> Option<DfSearchData> {
        let cached = {
            let cache = self.df_cache.lock();
            cache
                .as_ref()
                .filter(|c| c.search_revision == search_revision)
                .map(|c| DfSearchData {
                    df_map: Arc::clone(&c.df_map),
                    doc_count: c.doc_count,
                    avg_dl: c.avg_dl,
                    search_revision: c.search_revision,
                    space_snapshot: None,
                })
        };
        cached
    }

    fn get_or_build_df_from_snapshot(
        &self,
        search_revision: u64,
        tetras: Vec<Tetrahedron>,
    ) -> DfSearchData {
        if let Some(cached) = self.cached_df(search_revision) {
            return DfSearchData {
                space_snapshot: Some(tetras),
                ..cached
            };
        }

        // Revisions invalidate tokens as well as corpus statistics, including
        // same-size content edits that the old tetra-count key could not detect.
        {
            let mut cache = self.doc_token_cache.lock();
            if cache.search_revision != Some(search_revision) {
                cache.search_revision = Some(search_revision);
                cache.documents.clear();
            }
        }

        let mut df: HashMap<String, usize> = HashMap::new();
        let mut total_dl: f64 = 0.0;
        let doc_count = tetras.len();
        for t in &tetras {
            let doc_tokens =
                self.get_doc_tokens(t.id, &t.data.content, &t.data.aliases, search_revision);
            total_dl += doc_tokens.len() as f64;
            let mut seen = HashSet::new();
            for term in doc_tokens {
                if seen.insert(term.clone()) {
                    *df.entry(term).or_insert(0) += 1;
                }
            }
        }
        let avg_dl = if doc_count > 0 {
            total_dl / doc_count as f64
        } else {
            0.0
        };
        let df_map = Arc::new(df);
        let mut cache = self.df_cache.lock();
        *cache = Some(DfCache {
            search_revision,
            df_map: Arc::clone(&df_map),
            doc_count,
            avg_dl,
        });
        DfSearchData {
            df_map,
            doc_count,
            avg_dl,
            search_revision,
            space_snapshot: Some(tetras),
        }
    }
}

pub struct SearchCtx<'a> {
    pub state: &'a SearchEngineState,
    pub space: &'a Space,
    pub knowledge: &'a KnowledgeGraph,
    pub cognitive: &'a CognitiveEngine,
    pub embedding: &'a EmbeddingService,
    pub label_index: &'a Mutex<HashMap<String, Vec<TetraId>>>,
    /// S4 M6 (#398): in-process Space4 mirror (grey dial "mirror").
    /// None → SearchMode::Space4 falls back to Hybrid.
    pub space4_mirror: Option<&'a crate::engine::space4_mirror::Space4Mirror>,
}

/// Phase 1 检索可信度重建:搜索模式控制评分通道
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchMode {
    /// 账号默认(请求未指定 mode)。M10 (#398): 4D 档位为 `live` 时由 space4 通道排序、
    /// Hybrid 只回填尾部(召回下限与 4D 出现前相同); 档位为 mirror/off 时即 Hybrid。
    #[default]
    Default,
    /// 向量 + BM25 混合(显式指定时的行为, 向后兼容)
    Hybrid,
    /// 纯 BM25×10, alias 置顶, 不向量回填, 短路语义展开与 rerank
    /// 用于精确 token 检索: 搜索结构化标识符/自身内容/已知短语
    Exact,
    /// 纯向量(关 BM25), 适合概念相似性查询
    Semantic,
    /// Hybrid seed retrieval + knowledge-graph PPR expansion.
    Graph,
    /// D2.2 模式路由器: 按查询形态自动选 semantic 或 graph+PPR
    Auto,
    /// D2.2b RRF融合: semantic+graph双跑, 排序倒数融合(Reciprocal Rank Fusion, k=60)
    /// 规则路由失败(55.0%)后的正确答案——不预测类型, 直接取两模式之长
    Fusion,
    /// S4 M6 (#398): 4D 几何检索——文本→标签桥 → as_of 切片 → era 邻近种子
    /// → 空间 PPR(顶点共享图) → 融合。需要 space4_enabled 为 mirror 或 live;
    /// 未开启时退回 Hybrid, 标签桥为空时返回空(显式模式的纯语义)。
    /// S1 判决: n=1000 多种子 5/5 显著优于生产 (#369)。
    Space4,
}

impl SearchMode {
    /// 从字符串解析(用于 MCP / REST 参数)
    pub fn from_str_lossy(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "exact" => SearchMode::Exact,
            "semantic" => SearchMode::Semantic,
            "graph" => SearchMode::Graph,
            "auto" => SearchMode::Auto,
            "fusion" => SearchMode::Fusion,
            "space4" => SearchMode::Space4,
            "default" => SearchMode::Default,
            _ => SearchMode::Hybrid,
        }
    }
}

/// S4 M6: 文本→标签桥 — 自由文本查询对空间标签词表做最长优先匹配
/// (S1 判决验证的方案: 429 词表、109/130 真实查询可桥接, L1 三盲显著)。
///
/// ASCII 标签按整词匹配(大小写不敏感): 标签的字母/数字两端必须是词边界——
/// 标点、空格、CJK 文字、查询首尾都算边界。子串匹配会让 `digital` 桥到
/// `git`、`email` 桥到 `ai`、`storage` 桥到 `rag`, 4D 通道随即返回一整页
/// 无关记忆(v2.15.4 及之前的行为)。至少 4 个字符、以字母结尾的标签允许
/// 词尾延伸: 数字(`python3`、`user2`)或规则屈折(`databases`、`deployed`、
/// `archiving`、`priorities`); 短标签是缩写, 只按整词。非 ASCII 标签保持
/// 子串匹配。返回按长度降序的命中标签(最多 6 个)。
pub fn bridge_query_labels(
    query: &str,
    label_index: &Mutex<HashMap<String, Vec<TetraId>>>,
) -> Vec<String> {
    const MAX_LABELS: usize = 6;
    let guard = label_index.lock();
    let mut vocab: Vec<&String> = guard.keys().collect();
    vocab.sort_by_key(|l| std::cmp::Reverse(l.len()));
    let low = query.to_lowercase();
    let mut found: Vec<String> = Vec::new();
    for lab in vocab {
        if found.len() >= MAX_LABELS {
            break;
        }
        let hit = if lab.is_ascii() {
            ascii_label_in_query(&low, lab)
        } else {
            query.contains(lab.as_str())
        };
        if hit
            && !found
                .iter()
                .any(|f: &String| f.contains(lab.as_str()) || lab.contains(f.as_str()))
        {
            found.push(lab.clone());
        }
    }
    found
}

/// A byte that continues an ASCII word: a letter or a digit.
fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric()
}

/// Is the lowercased ASCII label `needle` present in the lowercased query
/// `low` at a word of its own — or heading a word that continues with a
/// number (`numbered`) or one of `tails`?
fn label_heads_word(low: &str, needle: &str, tails: &[&str], numbered: bool) -> bool {
    let (hay, needle) = (low.as_bytes(), needle.as_bytes());
    if needle.is_empty() {
        return false;
    }
    hay.windows(needle.len())
        .enumerate()
        .filter(|(_, w)| w.eq_ignore_ascii_case(needle))
        .any(|(start, _)| {
            let end = start + needle.len();
            // Only a letter/digit end needs a non-word neighbour: punctuation,
            // a space, CJK text and the end of the query all delimit a word.
            let left = !is_word_byte(hay[start]) || start == 0 || !is_word_byte(hay[start - 1]);
            let right = !is_word_byte(hay[end - 1]) || {
                let word_end = end + hay[end..].iter().take_while(|b| is_word_byte(**b)).count();
                let tail = &hay[end..word_end];
                tail.is_empty()
                    || (numbered && tail.iter().all(|b| b.is_ascii_digit()))
                    || tails.iter().any(|t| t.as_bytes() == tail)
            };
            left && right
        })
}

fn ascii_label_in_query(low: &str, lab: &str) -> bool {
    let needle = lab.to_ascii_lowercase();
    if needle.len() < 4 || !needle.ends_with(|c: char| c.is_ascii_alphabetic()) {
        return label_heads_word(low, &needle, &[], false);
    }
    if let Some(stem) = needle.strip_suffix('e') {
        // the silent e drops before -ing / -er: archiving, archiver
        return label_heads_word(low, stem, &["ing", "er", "ers"], false)
            // archives, archived, archive2
            || label_heads_word(low, &needle, &["s", "d"], true);
    }
    // -ies after a consonant + y: priorities, identities
    if let Some(stem) = needle.strip_suffix('y') {
        let consonant = stem.ends_with(|c: char| {
            c.is_ascii_alphabetic() && !matches!(c, 'a' | 'e' | 'i' | 'o' | 'u')
        });
        if consonant && label_heads_word(low, stem, &["ies"], false) {
            return true;
        }
    }
    if label_heads_word(low, &needle, &["s", "ed", "ing", "er", "ers"], true) {
        return true;
    }
    // -es after a sibilant: businesses
    let sibilant =
        needle.ends_with(['s', 'x', 'z']) || needle.ends_with("ch") || needle.ends_with("sh");
    sibilant && label_heads_word(low, &needle, &["es"], false)
}

/// D2.2: 查询是否需要图扩散(时序推理/跨会话聚合特征)
/// 启发式线索表 — 由 LongMemEval 分类别成绩背书
fn query_needs_diffusion(query: &str) -> bool {
    const TEMPORAL_CUES: &[&str] = &[
        "first",
        "before",
        "after",
        "when did",
        "when was",
        "how many days",
        "how long",
        "used to",
        "previously",
        "no longer",
        "switched",
        "changed",
        "moved to",
        "最初",
        "之前",
        "之后",
        "先",
        "几月",
        "哪年",
        "什么时候",
        "多久",
        "换了",
        "改了",
    ];
    const AGGREGATION_CUES: &[&str] = &[
        "total",
        "both",
        "combined",
        "all the",
        "how many",
        "in total",
        "altogether",
        "一共",
        "总共",
        "都",
        "哪些",
    ];
    let q = query.to_lowercase();
    TEMPORAL_CUES.iter().any(|c| q.contains(c)) || AGGREGATION_CUES.iter().any(|c| q.contains(c))
}

/// 每条搜索结果的命中来源(可解释性, Phase 1)
/// 记录这条结果是通过哪些信号命中的, 便于调用方判断可信度
pub type MatchedBy = Vec<&'static str>;

#[derive(Debug, Default)]
pub struct SearchFilters {
    pub labels: Option<Vec<String>>,
    pub min_importance: Option<f64>,
    pub max_importance: Option<f64>,
    pub since_ts: Option<i64>,
    pub until_ts: Option<i64>,
    pub project: Option<String>,
    /// Phase 1: 搜索模式(默认 SearchMode::Default = 账号默认, 见 SearchMode)
    pub mode: SearchMode,
    /// Phase 1: 严格过滤模式 — 只返回精确匹配过滤条件的结果, 不做语义回填
    pub strict_filter: bool,
    /// D4: 时点查询 — 只返回 as_of 时刻有效的记忆
    /// (valid_from <= as_of 且 (valid_to为空 或 valid_to > as_of))
    pub as_of: Option<i64>,
}

fn is_cjk(ch: char) -> bool {
    let cp = ch as u32;
    (0x4E00..=0x9FFF).contains(&cp)
        || (0x3400..=0x4DBF).contains(&cp)
        || (0x3000..=0x303F).contains(&cp)
        || (0x3040..=0x309F).contains(&cp)
        || (0x30A0..=0x30FF).contains(&cp)
        || (0xAC00..=0xD7AF).contains(&cp)
}

fn is_real_english_word(word: &str) -> bool {
    const COMMON: &[&str] = &[
        "the",
        "be",
        "to",
        "of",
        "and",
        "a",
        "in",
        "that",
        "have",
        "i",
        "it",
        "for",
        "not",
        "on",
        "with",
        "he",
        "as",
        "you",
        "do",
        "at",
        "this",
        "but",
        "his",
        "by",
        "from",
        "they",
        "we",
        "say",
        "her",
        "she",
        "or",
        "an",
        "will",
        "my",
        "one",
        "all",
        "would",
        "there",
        "their",
        "what",
        "so",
        "up",
        "out",
        "if",
        "about",
        "who",
        "get",
        "which",
        "go",
        "me",
        "when",
        "make",
        "can",
        "like",
        "time",
        "no",
        "just",
        "him",
        "know",
        "take",
        "people",
        "into",
        "year",
        "your",
        "good",
        "some",
        "could",
        "them",
        "see",
        "other",
        "than",
        "then",
        "now",
        "look",
        "only",
        "come",
        "its",
        "over",
        "think",
        "also",
        "back",
        "after",
        "use",
        "two",
        "how",
        "our",
        "work",
        "first",
        "well",
        "way",
        "even",
        "new",
        "want",
        "because",
        "any",
        "these",
        "give",
        "day",
        "most",
        "us",
        "search",
        "query",
        "memory",
        "find",
        "data",
        "list",
        "create",
        "update",
        "delete",
        "pattern",
        "skill",
        "recall",
        "context",
        "session",
        "summary",
        "decision",
        "feedback",
        "identity",
        "knowledge",
        "reasoning",
        "error",
        "help",
        "test",
        "rust",
        "code",
        "build",
        "run",
        "start",
        "stop",
        "config",
        "log",
        "debug",
        "info",
        "warn",
        "trace",
        "system",
        "admin",
        "user",
        "name",
        "type",
        "value",
        "key",
        "token",
        "api",
    ];
    let lower = word.to_lowercase();
    COMMON.contains(&lower.as_str())
}

fn looks_like_keyboard_smash(word: &str) -> bool {
    if word.len() < 5 {
        return false;
    }
    let lower = word.to_lowercase();
    if lower.contains("asdf") || lower.contains("qwer") || lower.contains("zxcv") {
        return true;
    }
    if lower.contains("1234") || lower.contains("aaaa") || lower.contains("qqqq") {
        return true;
    }
    let bytes = lower.as_bytes();
    let mut consecutive_consonants = 0;
    let mut max_consecutive = 0;
    for &b in bytes {
        if b.is_ascii_alphabetic() && !"aeiou".contains(b as char) {
            consecutive_consonants += 1;
            max_consecutive = max_consecutive.max(consecutive_consonants);
        } else {
            consecutive_consonants = 0;
        }
    }
    // rust-1.100 clippy::needless_bool: 直接返回比较表达式
    max_consecutive >= 5
}

pub fn is_low_quality_query(query: &str) -> bool {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return true;
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let has_cjk = chars.iter().any(|c| is_cjk(*c));
    if has_cjk {
        return false;
    }
    let alpha_count = chars.iter().filter(|c| c.is_alphabetic()).count() as f64;
    let total = chars.len() as f64;
    if total < 3.0 {
        return true;
    }
    if alpha_count / total < 0.5 {
        return true;
    }
    let tokens = tokenize(trimmed);
    if tokens.is_empty() {
        return true;
    }
    if tokens.iter().any(|t| is_real_english_word(t)) {
        return false;
    }
    if tokens.len() == 1 {
        let t = &tokens[0];
        if looks_like_keyboard_smash(t) {
            return true;
        }
        let unique_chars: std::collections::HashSet<char> = t.chars().collect();
        if t.len() >= 3 && unique_chars.len() <= 2 {
            return true;
        }
    }
    false
}

pub fn tokenize(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut tokens = Vec::new();
    let mut word_buf = String::new();
    let mut cjk_buf = String::new();

    for ch in lower.chars() {
        if ch.is_whitespace() {
            if !word_buf.is_empty() {
                tokens.push(word_buf.clone());
                word_buf.clear();
            }
            if !cjk_buf.is_empty() {
                flush_cjk(&cjk_buf, &mut tokens);
                cjk_buf.clear();
            }
        } else if is_cjk(ch) {
            if !word_buf.is_empty() {
                tokens.push(word_buf.clone());
                word_buf.clear();
            }
            cjk_buf.push(ch);
        } else if ch.is_alphanumeric()
            || ch == '-'
            || ch == '_'
            || ch == '.'
            || ch == '/'
            || ch == ':'
        {
            if !cjk_buf.is_empty() {
                flush_cjk(&cjk_buf, &mut tokens);
                cjk_buf.clear();
            }
            word_buf.push(ch);
        } else {
            if !word_buf.is_empty() {
                tokens.push(word_buf.clone());
                word_buf.clear();
            }
            if !cjk_buf.is_empty() {
                flush_cjk(&cjk_buf, &mut tokens);
                cjk_buf.clear();
            }
        }
    }
    if !word_buf.is_empty() {
        tokens.push(word_buf);
    }
    if !cjk_buf.is_empty() {
        flush_cjk(&cjk_buf, &mut tokens);
    }

    tokens
}

fn flush_cjk(buf: &str, tokens: &mut Vec<String>) {
    let chars: Vec<char> = buf.chars().collect();
    if chars.is_empty() {
        return;
    }
    if chars.len() == 1 {
        tokens.push(chars[0].to_string());
        return;
    }
    for w in chars.windows(2) {
        tokens.push(format!("{}{}", w[0], w[1]));
    }
    if chars.len() <= 3 {
        tokens.push(buf.to_string());
    }
}

/// Phase 1+: camelCase 子 token 扩展(exact 模式 query 端, 不破坏 df_cache)
///
/// 问题: tokenize 把 "MarkdownText.tsx" 当成一个 token "markdowntext.tsx"。
/// 如果记忆里存的是 "MarkdownText.tsx"(小写后一致)能命中, 但如果记忆里是
/// "MarkdownText"(无 .tsx)或分开写的就匹配不上。
///
/// 解法: 对 camelCase token(含大小写边界)额外拆出子 token。
/// 例: "DashboardCognitive" → 原始 + "dashboard" + "cognitive"
/// 原始 token 保留(完整标识符命中), 子 token 补充(部分匹配命中)。
///
/// 关键: 只在 query 端扩展, 不改 tokenize(否则 df_cache/doc_token_cache 全部失效)。
fn expand_camel_query_tokens(tokens: &[String]) -> Vec<String> {
    let mut expanded = Vec::with_capacity(tokens.len() * 2);
    for tok in tokens {
        expanded.push(tok.clone()); // 保留原始 token
        let lower = tok.to_lowercase();
        // 检测 camelCase 边界: 小写→大写 的转换点
        let chars: Vec<char> = tok.chars().collect();
        if chars.len() < 4 {
            continue; // 太短不值得拆(如 "HNSW" 是缩写不是 camelCase)
        }
        let mut start = 0;
        let mut has_split = false;
        for i in 1..chars.len() {
            // 小写→大写 边界(如 "markdown|Text")
            if chars[i - 1].is_lowercase() && chars[i].is_uppercase() {
                let sub: String = chars[start..i].iter().collect::<String>().to_lowercase();
                if sub.len() >= 2 && sub != lower {
                    expanded.push(sub);
                    has_split = true;
                }
                start = i;
            }
        }
        // 尾部子 token
        if has_split && start < chars.len() {
            let sub: String = chars[start..].iter().collect::<String>().to_lowercase();
            if sub.len() >= 2 {
                expanded.push(sub);
            }
        }
        // 处理 .tsx/.rs/.js 后缀: 把 "markdowntext.tsx" 拆成 "markdowntext" + "tsx"
        // 这样即使记忆里存的是 "MarkdownText"(无后缀)也能命中
        if let Some(dot_pos) = lower.find('.') {
            let base = &lower[..dot_pos];
            let ext_raw = &lower[dot_pos + 1..];
            // ext 去掉尾部标点(记忆里 "MarkdownText.tsx:" → tokenize 生成 "markdowntext.tsx:",
            // 文档侧 token 带冒号, query 侧 "tsx" 不带; 反之亦然。生成纯净 ext)
            let ext: String = ext_raw
                .chars()
                .take_while(|c| c.is_alphanumeric())
                .collect();
            if base.len() >= 3 && !expanded.contains(&base.to_string()) {
                expanded.push(base.to_string());
            }
            if ext.len() >= 2 && !expanded.contains(&ext) {
                expanded.push(ext);
            }
        }
        // 通用尾部清理: 去掉尾部非字母数字字符(: ; , 等)
        // 记忆里 "file.rs:" → token "file.rs:", query "file.rs" 不匹配
        let trimmed: String = lower
            .trim_end_matches(|c: char| !c.is_alphanumeric() && c != '.' && c != '-')
            .to_string();
        if trimmed.len() >= 3 && trimmed != lower && !expanded.contains(&trimmed) {
            expanded.push(trimmed);
        }
    }
    expanded
}

/// Phase 1: 搜索结果带命中来源(5-tuple), exact 模式专用返回类型
pub type ScoredWithMatch = (TetraId, f64, f64, MemoryPayload, MatchedBy);

/// Phase 1 检索可信度重建: 带模式的搜索入口
///
/// 路由:
/// - Exact → search_exact() 纯 BM25, 不向量, 返回 matched_by
/// - Hybrid → legacy hybrid search; Semantic/Graph/Auto/Fusion retain their source projections.
///
/// gateway 层调用此函数; 老 search() 保留向后兼容(内部调本函数丢 matched_by)
pub fn search_with_mode(
    ctx: &SearchCtx,
    query: &str,
    k: usize,
    vector: Option<&crate::engine::vector::VectorLayer>,
    filters: Option<&SearchFilters>,
    mode: SearchMode,
) -> Result<Vec<ScoredWithMatch>, String> {
    match mode {
        SearchMode::Exact => {
            // exact 模式: 不做 cognitive translate_and_expand(会语义展开), 用原始 query
            let scored = search_exact(ctx, query, k, filters)?;
            Ok(scored)
        }
        SearchMode::Semantic => search_semantic(ctx, query, k, vector, filters),
        SearchMode::Graph => search_graph(ctx, query, k, vector, filters),
        // D2.2 模式路由器: 路由表由 LongMemEval 全量500题实测定义——
        // 时序/聚合类查询 → graph+PPR(temporal 57.9/multi-session 57.9 优于 semantic 49.6/47.4),
        // 其余(知识/事实类) → semantic(91.0/89.3/85.7 占优, 且 p50 52ms vs 254ms)
        // D2.2b: RRF融合 — 双模式并行, score(d)=Σ 1/(60+rank_i), 无路由智能取两模式之长
        SearchMode::Fusion => {
            let sem = search_semantic(ctx, query, k, vector, filters)?;
            let grp = search_graph(ctx, query, k, vector, filters)?;
            let mut rrf: std::collections::HashMap<u64, (f64, usize, usize)> =
                std::collections::HashMap::new();
            let mut payloads: std::collections::HashMap<
                u64,
                (f64, crate::domain::tetra::MemoryPayload, Vec<&'static str>),
            > = std::collections::HashMap::new();
            for (rank, (id, _sim, mass, payload, src)) in sem.into_iter().enumerate() {
                let e = rrf.entry(id).or_insert((0.0, rank, usize::MAX));
                e.0 += 1.0 / (60.0 + rank as f64);
                if rank < e.1 {
                    e.1 = rank;
                }
                payloads.insert(id, (mass, payload, src.clone()));
                if let Some(p) = payloads.get_mut(&id) {
                    p.2 = src.clone();
                }
            }
            for (rank, (id, _sim, mass, payload, src)) in grp.into_iter().enumerate() {
                let e = rrf.entry(id).or_insert((0.0, usize::MAX, rank));
                e.0 += 1.0 / (60.0 + rank as f64);
                if rank < e.2 {
                    e.2 = rank;
                }
                payloads.entry(id).or_insert((mass, payload, src.clone()));
                if let Some(p) = payloads.get_mut(&id) {
                    p.2.extend(src);
                }
            }
            #[allow(clippy::type_complexity)] // 集成清偿: 类型别名重构另立
            let mut fused: Vec<(
                u64,
                f64,
                (f64, crate::domain::tetra::MemoryPayload, Vec<&'static str>),
            )> = rrf
                .into_iter()
                .map(|(id, (score, _, _))| (id, score, payloads.remove(&id).unwrap()))
                .collect();
            fused.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            Ok(fused
                .into_iter()
                .take(k)
                .map(|(id, score, (mass, payload, src))| (id, score, mass, payload, src))
                .collect())
        }
        SearchMode::Auto => {
            if query_needs_diffusion(query) {
                tracing::debug!("[Search] auto-routed: graph+PPR (temporal/aggregation cues)");
                search_graph(ctx, query, k, vector, filters)
            } else {
                tracing::debug!("[Search] auto-routed: semantic (fact/knowledge query)");
                search_semantic(ctx, query, k, vector, filters)
            }
        }
        SearchMode::Hybrid => search_hybrid_scored(ctx, query, k, vector, filters),
        SearchMode::Default => search_account_default(ctx, query, k, vector, filters),
        SearchMode::Space4 => search_space4(ctx, query, k, filters),
    }
}

/// Hybrid 的 5 元组投影(不带 matched_by: 来源由 SMRP 按模式给出)。
fn search_hybrid_scored(
    ctx: &SearchCtx,
    query: &str,
    k: usize,
    vector: Option<&crate::engine::vector::VectorLayer>,
    filters: Option<&SearchFilters>,
) -> Result<Vec<ScoredWithMatch>, String> {
    let results = search(ctx, query, k, vector, filters)?;
    Ok(results
        .into_iter()
        .map(|(id, s, m, p)| (id, s, m, p, Vec::new()))
        .collect())
}

/// M10 (#398): 账号默认通道。4D 档位为 `live` 时就是 4D 排序本身——S1 判决量的
/// 排序原样返回; 档位为 mirror/off 时是原来的 Hybrid。
///
/// 一页不满时的 Hybrid 回填不在这里做: 回填与否取决于治理过滤(失效/隔离)之后
/// 还剩几条、以调用方真实的 limit 为准, 那是调度层的事
/// (`scheduler::api::backfill_default`)。按这里的 k 判断不行——调用方为了吸收
/// 治理过滤把抓取量放大成 limit×3, 而 4D 每题的命中数远小于那个数, 回填就会
/// 几乎每次都跑, 4D 的时延优势没了(生产实测: 4D 满页的查询 2ms, 默认档 150ms)。
fn search_account_default(
    ctx: &SearchCtx,
    query: &str,
    k: usize,
    vector: Option<&crate::engine::vector::VectorLayer>,
    filters: Option<&SearchFilters>,
) -> Result<Vec<ScoredWithMatch>, String> {
    if ctx.space4_mirror.is_some_and(|m| m.live()) {
        search_space4(ctx, query, k, filters)
    } else {
        search_hybrid_scored(ctx, query, k, vector, filters)
    }
}

/// S4 M6: the 4D geometric retrieval channel. Text→label bridge → mirror
/// slice/seed/PPR/fusion → payloads resolved from the 3D system of record.
/// Falls back to Hybrid when the dial is off (no mirror attached); a query that
/// bridges to no label yields an empty result (the explicit mode is pure 4D —
/// the account default is backfilled after governance, by the scheduler).
fn search_space4(
    ctx: &SearchCtx,
    query: &str,
    k: usize,
    filters: Option<&SearchFilters>,
) -> Result<Vec<ScoredWithMatch>, String> {
    let Some(mirror) = ctx.space4_mirror else {
        tracing::debug!("[Search] space4 mode requested but mirror is off — Hybrid fallback");
        let results = search(ctx, query, k, None, filters)?;
        return Ok(results
            .into_iter()
            .map(|(id, s, m, p)| (id, s, m, p, Vec::new()))
            .collect());
    };
    let q_labels = bridge_query_labels(query, ctx.label_index);
    if q_labels.is_empty() {
        tracing::debug!("[Search] space4: query bridged to no labels — empty result");
        return Ok(Vec::new());
    }
    let now = chrono::Utc::now().timestamp();
    // A time-anchored request slices the space at its own `as_of`: the era
    // proximity of the seeds is measured against the moment the question is
    // about, and cells that did not exist yet stay out of the slice. Slicing
    // at "now" and filtering afterwards threw that away (and emptied most
    // historical queries) — the 109 real S1 queries overlapped the shadow
    // engine's ranking on 2.15 of their top 5 until this was fixed.
    let as_of = filters
        .and_then(|f| f.as_of)
        .filter(|t| *t > 0)
        .unwrap_or(now);
    let hits = mirror.search_labels(&q_labels, as_of, k);
    let now_filter = now;
    let mut out: Vec<ScoredWithMatch> = Vec::with_capacity(hits.len());
    for (id, score) in hits {
        // The 3D space stays the system of record: apply the same
        // bitemporal/superseded filters the other channels honor, and the
        // caller's labels/importance/project/time filters like they do.
        if let Some(t) = ctx.space.get_tetrahedron(id) {
            let expired = t.data.valid_to.is_some_and(|v| v <= now_filter);
            let superseded = t.data.labels.iter().any(|l| l == "superseded");
            if expired || superseded || !passes_filters(&t, filters) {
                continue;
            }
            out.push((id, score, t.mass, t.data, vec!["space4"]));
        }
    }
    Ok(out)
}

fn search_semantic(
    ctx: &SearchCtx,
    query: &str,
    k: usize,
    vector: Option<&crate::engine::vector::VectorLayer>,
    filters: Option<&SearchFilters>,
) -> Result<Vec<ScoredWithMatch>, String> {
    let qe = match compute_query_embedding(query, vector, ctx.embedding).filter(|e| !e.is_empty()) {
        Some(e) => e,
        None => {
            tracing::info!("[Search] semantic mode has no query embedding, returning empty");
            return Ok(vec![]);
        }
    };
    let hnsw = ctx.state.hnsw.read();
    let hits = hnsw.search_knn(&qe, (k * 3).max(30), (k * 5).max(80));
    drop(hnsw);
    let mut out = Vec::new();
    for (id, sim) in hits {
        if let Some(t) = ctx.space.get_tetrahedron(id) {
            if !passes_filters(&t, filters) {
                continue;
            }
            out.push((id, sim, t.mass, t.data, vec!["vector"]));
        }
    }
    out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    out.truncate(k);
    Ok(out)
}

fn search_graph(
    ctx: &SearchCtx,
    query: &str,
    k: usize,
    vector: Option<&crate::engine::vector::VectorLayer>,
    filters: Option<&SearchFilters>,
) -> Result<Vec<ScoredWithMatch>, String> {
    let seeds = search(ctx, query, k.max(16), vector, filters)?;

    // ── D2.1: Personalized PageRank 海马式扩散激活(HippoRAG式) ──
    // 曾为单跳邻居扩展: gsim=seed_sim×strength, 深层关联记忆永远够不到。
    // PPR: rank = 0.15·seed + 0.85·M·rank, 受限BFS建邻接(3跳/2000节点封顶), 15次幂迭代
    // 融合: final = 0.6·ppr_norm + 0.4·seed_norm (检索精度与扩散召回的平衡)
    const PPR_RESTART: f64 = 0.15;
    const PPR_ITER: usize = 15;
    const PPR_FRONTIER: usize = 2000;

    let seed_vec: Vec<(u64, f64)> = seeds.iter().take(16).map(|r| (r.0, r.1)).collect();
    let seed_sum: f64 = seed_vec.iter().map(|r| r.1).sum();
    if seed_sum <= 0.0 || ctx.knowledge.relation_count() == 0 {
        // 无KG或零分种子: 退化为纯base检索
        return Ok(seeds
            .into_iter()
            .take(k)
            .map(|(id, sim, mass, payload)| (id, sim, mass, payload, vec!["hybrid"]))
            .collect());
    }
    let mut seed_dist: HashMap<u64, f64> = HashMap::new();
    for (id, s) in &seed_vec {
        seed_dist.insert(*id, s / seed_sum);
    }

    // 1) 受限BFS建邻接(含过滤: 无效记忆不入图)
    let mut adj: HashMap<u64, Vec<(u64, f64)>> = HashMap::new();
    let mut frontier: Vec<u64> = seed_dist.keys().copied().collect();
    let mut node_count = frontier.len();
    for _hop in 0..3 {
        let mut next_frontier: Vec<u64> = Vec::new();
        for u in &frontier {
            if adj.contains_key(u) {
                continue;
            }
            let edges: Vec<(u64, f64)> = ctx
                .knowledge
                .query_relations_directed(*u)
                .into_iter()
                .filter(|(v, _, _)| passes_filters_id(ctx, *v, filters))
                .map(|(v, _, w)| (v, w.max(0.05)))
                .collect();
            for (v, _) in &edges {
                if !adj.contains_key(v) && node_count < PPR_FRONTIER {
                    next_frontier.push(*v);
                    node_count += 1;
                }
            }
            adj.insert(*u, edges);
        }
        if next_frontier.is_empty() || node_count >= PPR_FRONTIER {
            break;
        }
        frontier = next_frontier;
    }
    // 叶子节点的空邻接(幂迭代需要)
    let leaf_targets: Vec<u64> = {
        let mut v: Vec<u64> = Vec::new();
        for edges in adj.values() {
            for (t, _) in edges {
                v.push(*t);
            }
        }
        v
    };
    for t in leaf_targets {
        adj.entry(t).or_default();
    }

    // 检索强化(记忆巩固/时间效性): 移至幂迭代后——只回报实际承载扩散质量的边
    // (见下方 trunk-road 阈值), 死边/双向重复不再被强化。

    // 2) 幂迭代
    let mut rank: HashMap<u64, f64> = seed_dist.clone();
    for _ in 0..PPR_ITER {
        let mut next: HashMap<u64, f64> = HashMap::with_capacity(rank.len());
        for (u, edges) in &adj {
            let ru = *rank.get(u).unwrap_or(&0.0);
            if ru <= 1e-12 || edges.is_empty() {
                continue;
            }
            let wsum: f64 = edges.iter().map(|(_, w)| *w).sum();
            if wsum <= 0.0 {
                continue;
            }
            for (v, w) in edges {
                *next.entry(*v).or_insert(0.0) += ru * w / wsum;
            }
        }
        for v in next.values_mut() {
            *v *= 1.0 - PPR_RESTART;
        }
        for (s, v) in &seed_dist {
            *next.entry(*s).or_insert(0.0) += PPR_RESTART * v;
        }
        rank = next;
    }

    // 3) 融合与输出
    let ppr_max = rank.values().cloned().fold(0.0_f64, f64::max).max(1e-9);

    // 检索强化(记忆巩固/时间效性): 只强化本轮实际承载扩散质量的"主干道"——
    // 两端 rank ≥ PPR_REINFORCE_MIN(相对 ppr_max 的 1%)才算走过; 去重防止 (u,v)/(v,u) 双计。
    // BFS 建图扫到的全邻域边不再被强化, 避免邻域级富者愈富把衰减通道焊死。
    {
        const PPR_REINFORCE_MIN_FRAC: f64 = 0.01;
        let min_rank = ppr_max * PPR_REINFORCE_MIN_FRAC;
        let mut seen: std::collections::HashSet<(u64, u64)> = std::collections::HashSet::new();
        let mut pairs: Vec<(u64, u64)> = Vec::new();
        for (u, es) in &adj {
            if rank.get(u).copied().unwrap_or(0.0) < min_rank {
                continue;
            }
            for (v, _) in es {
                if rank.get(v).copied().unwrap_or(0.0) < min_rank {
                    continue;
                }
                if seen.insert((*u, *v)) {
                    pairs.push((*u, *v));
                }
            }
        }
        if !pairs.is_empty() {
            ctx.knowledge.reinforce_edges(&pairs);
        }
    }

    let seed_max = seed_vec
        .iter()
        .map(|r| r.1)
        .fold(0.0_f64, f64::max)
        .max(1e-9);
    let mut scored: Vec<(u64, f64, bool)> = Vec::new();
    for (id, p) in &rank {
        let s = seed_vec
            .iter()
            .find(|r| r.0 == *id)
            .map(|r| r.1)
            .unwrap_or(0.0);
        scored.push((*id, 0.6 * (p / ppr_max) + 0.4 * (s / seed_max), s > 0.0));
    }
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let mut out: Vec<ScoredWithMatch> = Vec::new();

    // P3-2 SR 谱网格码补全: PPR BFS 只覆盖 3 跳/2000 节点——远端同主题记忆
    // 无法到达。谱检索从预计算特征基重建全图 PPR 近似, 补入 PPR 错过的节点。
    // 谱-only 命中给 0.35 权重(有图论证据的 PPR 命中保持 0.6+ 权重优势)。
    {
        let spectral_idx = ctx.state.spectral.read();
        if let Some(ref idx) = *spectral_idx {
            if idx.is_ready(ctx.knowledge) {
                let code = idx.project(&seed_vec);
                let spectral_results = idx.retrieve(&code, k);
                let in_ppr: std::collections::HashSet<u64> =
                    scored.iter().map(|(id, _, _)| *id).collect();
                let mut additions: Vec<(u64, f64, bool)> = Vec::new();
                for (id, spec_score) in spectral_results {
                    if !in_ppr.contains(&id)
                        && passes_filters_id(ctx, id, filters)
                        && spec_score > 0.15
                    {
                        additions.push((id, spec_score * 0.35, false));
                    }
                }
                if !additions.is_empty() {
                    tracing::debug!(
                        "[Search] spectral grid-code: +{} remote nodes beyond PPR frontier",
                        additions.len()
                    );
                    scored.extend(additions);
                    scored
                        .sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                }
            }
        }
    }

    for (id, score, is_seed) in scored.into_iter().take(k) {
        if let Some(t) = ctx.space.get_tetrahedron(id) {
            // 可塑性回写: PPR 命中与 base 检索命中同权进入 access_counts 缓存,
            // 由 scheduler::flush_access_counts 统一落盘并重置复习节拍(遗忘曲线)。
            // 此前图模式 ~30% 检索流量绕过该回路, 扩散命中的记忆永不"被复习"。
            if score > 0.25 {
                *ctx.state.access_counts.lock().entry(id).or_insert(0) += 1;
            }
            let src: Vec<&str> = if is_seed {
                vec!["hybrid", "kg-ppr"]
            } else {
                vec!["kg-ppr"]
            };
            out.push((id, score, t.mass, t.data, src));
        }
    }
    Ok(out)
}

/// PPR辅助: 按id过滤(建图阶段剔除无效记忆, 防扩散污染)
fn passes_filters_id(ctx: &SearchCtx, id: u64, filters: Option<&SearchFilters>) -> bool {
    match ctx.space.get_tetrahedron(id) {
        Some(t) => passes_filters(&t, filters),
        None => false,
    }
}

fn candidate_tetrahedrons(
    state: &SearchEngineState,
    space: &Space,
    search_data: &mut DfSearchData,
    candidate_ids: &HashSet<TetraId>,
) -> Vec<Tetrahedron> {
    if let Some(tetras) = search_data.space_snapshot.take() {
        return tetras
            .into_iter()
            .filter(|tetra| candidate_ids.contains(&tetra.id))
            .collect();
    }
    if let Some(tetras) =
        space.get_tetrahedrons_by_ids_at_search_revision(candidate_ids, search_data.search_revision)
    {
        return tetras;
    }
    full_space_tetrahedrons(state, space, search_data)
        .into_iter()
        .filter(|tetra| candidate_ids.contains(&tetra.id))
        .collect()
}

fn first_tetrahedrons(
    state: &SearchEngineState,
    space: &Space,
    search_data: &mut DfSearchData,
    limit: usize,
) -> Vec<Tetrahedron> {
    if let Some(tetras) = search_data.space_snapshot.take() {
        return tetras.into_iter().take(limit).collect();
    }
    if let Some(tetras) =
        space.first_tetrahedrons_at_search_revision(limit, search_data.search_revision)
    {
        return tetras;
    }
    full_space_tetrahedrons(state, space, search_data)
        .into_iter()
        .take(limit)
        .collect()
}

fn full_space_tetrahedrons(
    state: &SearchEngineState,
    space: &Space,
    search_data: &mut DfSearchData,
) -> Vec<Tetrahedron> {
    if let Some(tetras) = search_data.space_snapshot.take() {
        return tetras;
    }
    let (search_revision, tetras) = space.all_tetrahedrons_with_search_revision();
    *search_data = state.get_or_build_df_from_snapshot(search_revision, tetras);
    search_data
        .space_snapshot
        .take()
        .expect("a full corpus snapshot is retained while rebuilding its search statistics")
}

/// Phase 1 检索可信度重建: Exact 模式专用搜索
///
/// 契约:
/// - 跳过 query_embedding 计算(省 ONNX/HTTP 调用)
/// - 跳过 HNSW 向量召回(完全旁路向量通道)
/// - 走 label_index 倒排索引找候选 + 全量 BM25 fallback
/// - score_tetra_exact 评分(无精确命中归零)
/// - 返回 matched_by 命中来源
fn search_exact(
    ctx: &SearchCtx,
    query: &str,
    k: usize,
    filters: Option<&SearchFilters>,
) -> Result<Vec<ScoredWithMatch>, String> {
    // exact 模式不做 gibberish 检测 — 精确标识符(如 "tm-3fc7bdde")可能被误判
    let raw_tokens = tokenize(query);
    if raw_tokens.is_empty() {
        return Ok(vec![]);
    }
    // Phase 1+: camelCase 子 token 扩展, 让 "MarkdownText.tsx" 也能命中存了
    // "MarkdownText" 或 "markdown" 的记忆(query 端扩展, 不破坏 df_cache)
    let query_tokens = expand_camel_query_tokens(&raw_tokens);

    let mut search_data = ctx.state.get_or_build_df(ctx.space.search_revision(), || {
        ctx.space.all_tetrahedrons_with_search_revision()
    });
    let _access_counts_snapshot = ctx.state.access_counts.lock().clone();

    // 候选集: label_index 倒排(精确 token 命中的记忆) + label 子串匹配
    let label_idx = ctx.label_index.lock();
    let mut candidate_ids: HashSet<u64> = HashSet::new();
    for tok in &query_tokens {
        if let Some(ids) = label_idx.get(tok) {
            for &id in ids {
                candidate_ids.insert(id);
            }
        }
    }
    // label 本身作为 token 出现在 query 里
    for (label, ids) in label_idx.iter() {
        let label_lower = label.to_lowercase();
        if query_tokens
            .iter()
            .any(|w| label_lower.contains(w.as_str()))
        {
            for &id in ids {
                candidate_ids.insert(id);
            }
        }
    }
    drop(label_idx);

    // strict_filter 模式: 如果设了 label/project 过滤, 只在这些过滤集里找(不 fallback 全量)
    let strict = filters.map(|f| f.strict_filter).unwrap_or(false);

    // Exact mode retains its full BM25 fallback when no label candidate exists.
    let candidates = if candidate_ids.is_empty() {
        if strict {
            Vec::new()
        } else {
            full_space_tetrahedrons(ctx.state, ctx.space, &mut search_data)
        }
    } else {
        candidate_tetrahedrons(ctx.state, ctx.space, &mut search_data, &candidate_ids)
    };
    let df_map_ref = search_data.df_map.as_ref();
    let doc_count = search_data.doc_count;
    let avg_dl = search_data.avg_dl;
    let search_revision = search_data.search_revision;
    let scored: Vec<ScoredWithMatch> = candidates
        .into_iter()
        .filter(|t| passes_filters(t, filters))
        .map(|t| {
            let doc_tokens =
                ctx.state
                    .get_doc_tokens(t.id, &t.data.content, &t.data.aliases, search_revision);
            score_tetra_exact(
                &t,
                &query_tokens,
                avg_dl,
                doc_count,
                df_map_ref,
                &doc_tokens,
            )
        })
        .collect();

    // 排序: 分数降序
    let mut sorted = scored;
    sorted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    // 过滤掉 0 分结果(无精确命中的)
    sorted.retain(|(_, score, _, _, _)| *score > 0.0);

    // 统计
    ctx.state.search_total.fetch_add(1, AtomicOrdering::Relaxed);
    if let Some((id, score, _, payload, _)) = sorted.first() {
        if *score > 0.25 {
            ctx.state.search_hits.fetch_add(1, AtomicOrdering::Relaxed);
            {
                let mut top_labels = ctx.state.search_top_labels.lock();
                for label in &payload.labels {
                    *top_labels.entry(label.clone()).or_insert(0) += 1;
                }
                if top_labels.len() > 200 {
                    let mut s: Vec<_> = top_labels.iter().map(|(k, v)| (k.clone(), *v)).collect();
                    s.sort_by_key(|a| std::cmp::Reverse(a.1));
                    s.truncate(150);
                    top_labels.clear();
                    for (k, v) in s {
                        top_labels.insert(k, v);
                    }
                }
            }
            *ctx.state.access_counts.lock().entry(*id).or_insert(0) += 1;
        }
    }

    sorted.truncate(k);
    Ok(sorted)
}

pub fn search(
    ctx: &SearchCtx,
    query: &str,
    k: usize,
    vector: Option<&crate::engine::vector::VectorLayer>,
    filters: Option<&SearchFilters>,
) -> Result<Vec<(TetraId, f64, f64, MemoryPayload)>, String> {
    let search_query = if ctx.cognitive.enabled() {
        match ctx.cognitive.translate_and_expand(query) {
            Ok((en, _translated)) => en,
            Err(e) => {
                tracing::debug!(
                    "[Gateway] translate_and_expand failed: {}, using raw query",
                    e
                );
                query.to_string()
            }
        }
    } else {
        query.to_string()
    };
    let gibberish_query = is_low_quality_query(&search_query);
    if gibberish_query {
        tracing::warn!("[Search] low quality query detected: {:?}", query);
    }
    let query_embedding = compute_query_embedding(&search_query, vector, ctx.embedding);
    // 检索突破：防御ONNX超时返回空向量（vec![]），空向量进HNSW会导致所有distance=0→随机召回
    let query_embedding = query_embedding.filter(|qe| !qe.is_empty());

    let hnsw_candidates = if let Some(ref qe) = query_embedding {
        let hnsw = ctx.state.hnsw.read();
        let candidate_k = (k * 5).max(50);
        let ef = (k * 5).max(100);
        hnsw.search_knn(qe, candidate_k, ef)
    } else {
        vec![]
    };

    let mut search_data = ctx.state.get_or_build_df(ctx.space.search_revision(), || {
        ctx.space.all_tetrahedrons_with_search_revision()
    });

    // 预计算 query tokens 一次，所有评分函数复用（避免每候选重复 tokenize 6+ 次）
    let query_tokens = tokenize(&search_query);
    let query_tokens_ref = &query_tokens;
    // M8修复:一次搜索内"当前时间"是常量,取一次传给 score_tetra(避免每候选系统调用)
    let now_ts_search = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as f64;

    let state_ref = &ctx.state;
    // P1修复:评分前 clone access_counts 快照后立即释放锁,
    // 避免全程持锁跨评分+排序+LLM rerank 阻塞并发搜索和 flush。
    let access_counts_snapshot = ctx.state.access_counts.lock().clone();
    let (candidates, use_bm25) = if !hnsw_candidates.is_empty() {
        // HNSW 路径：只取候选 tetra，避免遍历全部
        let candidate_set: HashSet<TetraId> = hnsw_candidates.iter().map(|(id, _)| *id).collect();
        (
            candidate_tetrahedrons(ctx.state, ctx.space, &mut search_data, &candidate_set),
            false,
        )
    } else {
        let label_idx = ctx.label_index.lock();
        let mut candidate_ids: HashSet<TetraId> = HashSet::new();
        for tok in query_tokens_ref {
            if let Some(ids) = label_idx.get(tok) {
                for &id in ids {
                    candidate_ids.insert(id);
                }
            }
        }
        // 预计算 label 小写形式避免重复 to_lowercase
        for (label, ids) in label_idx.iter() {
            let label_lower = label.to_lowercase();
            if query_tokens_ref
                .iter()
                .any(|w| label_lower.contains(w.as_str()))
            {
                for &id in ids {
                    candidate_ids.insert(id);
                }
            }
        }
        drop(label_idx);

        let candidates = if candidate_ids.is_empty() {
            const FALLBACK_LIMIT: usize = 2000;
            let fallback =
                first_tetrahedrons(ctx.state, ctx.space, &mut search_data, FALLBACK_LIMIT);
            tracing::warn!(
                "[Search] no label candidates, using first {} of {} tetras as fallback",
                FALLBACK_LIMIT,
                search_data.doc_count
            );
            fallback
        } else {
            candidate_tetrahedrons(ctx.state, ctx.space, &mut search_data, &candidate_ids)
        };
        (candidates, true)
    };
    let df_map_ref = search_data.df_map.as_ref();
    let doc_count = search_data.doc_count;
    let avg_dl = search_data.avg_dl;
    let search_revision = search_data.search_revision;
    let mut scored: Vec<(TetraId, f64, f64, MemoryPayload)> = candidates
        .into_iter()
        .filter(|t| passes_filters(t, filters))
        .map(|t| {
            let doc_tokens =
                state_ref.get_doc_tokens(t.id, &t.data.content, &t.data.aliases, search_revision);
            score_tetra(
                &t,
                &query_embedding,
                query_tokens_ref,
                avg_dl,
                doc_count,
                df_map_ref,
                use_bm25,
                &access_counts_snapshot,
                gibberish_query,
                &doc_tokens,
                now_ts_search,
            )
        })
        .collect();

    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    // ── Spatial cluster boost: 强匹配的同簇邻居获得加分 ──
    // 四面体因标签相似被放置到同一簇（共享顶点），簇内记忆天然语义相关。
    // 当某个记忆是强匹配 (score > 0.5) 时，其空间邻居应获得提升。
    // 这是四面体几何第一次直接影响检索排序。
    if scored.len() > 1 {
        const SPATIAL_BOOST_THRESHOLD: f64 = 0.5;
        const SPATIAL_BOOST_AMOUNT: f64 = 0.08;
        const SPATIAL_BOOST_MAX_NEIGHBORS: usize = 20;
        let strong_matches: Vec<TetraId> = scored
            .iter()
            .filter(|(_, s, _, _)| *s > SPATIAL_BOOST_THRESHOLD)
            .map(|(id, _, _, _)| *id)
            .take(3) // 最多从 top-3 强匹配扩展
            .collect();

        if !strong_matches.is_empty() {
            let mut boost_map: HashMap<TetraId, f64> = HashMap::new();
            for &sid in &strong_matches {
                for nid in ctx.space.neighbors_of(sid) {
                    if let Some(entry) = boost_map.get_mut(&nid) {
                        *entry += SPATIAL_BOOST_AMOUNT;
                    } else if boost_map.len() < SPATIAL_BOOST_MAX_NEIGHBORS {
                        boost_map.insert(nid, SPATIAL_BOOST_AMOUNT);
                    }
                }
            }

            if !boost_map.is_empty() {
                let boosted_count = scored
                    .iter()
                    .filter(|(id, _, _, _)| boost_map.contains_key(id))
                    .count();
                if boosted_count > 0 {
                    tracing::debug!(
                        "[Search] spatial cluster boost: {} strong matches, {} neighbors boosted (+{:.2} each)",
                        strong_matches.len(),
                        boosted_count,
                        SPATIAL_BOOST_AMOUNT
                    );
                }
                for item in scored.iter_mut() {
                    if let Some(boost) = boost_map.get(&item.0) {
                        item.1 = (item.1 + boost).min(1.0);
                    }
                }
                // 重新排序（boost 可能改变排序）
                scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            }
        }
    }

    let best_sim = scored.first().map(|s| s.1).unwrap_or(0.0);
    if gibberish_query && best_sim < 0.25 {
        tracing::info!(
            "[Search] gibberish query '{}' best_sim={:.3} below threshold, returning empty",
            query,
            best_sim
        );
        return Ok(vec![]);
    }
    let need_rerank = {
        // 检索突破：放宽 LLM rerank 触发——只要 best_sim < 0.30 就触发（去掉歧义约束）
        // 之前要求 |best_sim - runner_up| < 0.05（歧义），导致"低分但决定性"的命中永远拿不到 LLM 救场
        best_sim < 0.30 && ctx.cognitive.enabled() && scored.len() > 1
    };
    if need_rerank {
        let rerank_n = scored.len().min(10);
        let cand_text: Vec<String> = scored
            .iter()
            .take(rerank_n)
            .enumerate()
            .map(|(i, (_id, sim, _mass, payload))| {
                let preview: String = payload.content.chars().take(120).collect();
                let labels = payload.labels.join(",");
                let alias_str = if payload.aliases.is_empty() {
                    String::new()
                } else {
                    let a: Vec<String> = payload.aliases.iter().take(3).cloned().collect();
                    format!(" [{}]", a.join("; "))
                };
                format!(
                    "[{}] [{}] sim={:.3}{} {}",
                    i, labels, sim, alias_str, preview
                )
            })
            .collect();
        let cand_joined = cand_text.join("\n");
        match ctx.cognitive.rerank(query, &cand_joined) {
            Ok(ranked_indices) => {
                let mut reranked: Vec<(TetraId, f64, f64, MemoryPayload)> = Vec::new();
                for idx in ranked_indices {
                    if (idx as usize) < rerank_n {
                        reranked.push(scored[idx as usize].clone());
                    }
                }
                for item in scored.into_iter().skip(rerank_n) {
                    reranked.push(item);
                }
                scored = reranked;
            }
            Err(e) => {
                tracing::debug!("[Gateway] LLM rerank failed: {}", e);
            }
        }
    }

    scored.truncate(k);

    ctx.state.search_total.fetch_add(1, AtomicOrdering::Relaxed);
    if let Some((id, sim, _, payload)) = scored.first() {
        if *sim > 0.25 {
            ctx.state.search_hits.fetch_add(1, AtomicOrdering::Relaxed);
            // search_top_labels: 上限 200 个 label，超过时清理低频项
            {
                let mut top_labels = ctx.state.search_top_labels.lock();
                for label in &payload.labels {
                    *top_labels.entry(label.clone()).or_insert(0) += 1;
                }
                if top_labels.len() > 200 {
                    // 保留 top 150 by count
                    let mut sorted: Vec<_> =
                        top_labels.iter().map(|(k, v)| (k.clone(), *v)).collect();
                    sorted.sort_by_key(|a| std::cmp::Reverse(a.1));
                    sorted.truncate(150);
                    top_labels.clear();
                    for (k, v) in sorted {
                        top_labels.insert(k, v);
                    }
                }
            }
            *ctx.state.access_counts.lock().entry(*id).or_insert(0) += 1;
        }
    }
    if scored.is_empty() || scored.first().map(|s| s.1).unwrap_or(0.0) < 0.15 {
        let mut miss = ctx.state.search_miss_queries.lock();
        miss.push_back(query.to_string());
        while miss.len() > 50 {
            miss.pop_front();
        }
    }

    Ok(scored)
}

fn passes_filters(t: &crate::domain::tetra::Tetrahedron, filters: Option<&SearchFilters>) -> bool {
    let Some(f) = filters else { return true };
    if let Some(ref labels) = f.labels {
        if !labels.is_empty() {
            let has_any = labels.iter().any(|l| t.data.labels.contains(l));
            if !has_any {
                return false;
            }
        }
    }
    if let Some(min) = f.min_importance {
        if t.data.importance < min {
            return false;
        }
    }
    if let Some(max) = f.max_importance {
        if t.data.importance > max {
            return false;
        }
    }
    if let Some(since) = f.since_ts {
        if t.data.timestamp < since {
            return false;
        }
    }
    if let Some(until) = f.until_ts {
        if t.data.timestamp > until {
            return false;
        }
    }
    // D4: 时点有效性 — 存在锚点 = valid_from>0 ? valid_from : timestamp(旧数据valid_from恒0, timestamp即故事时间)
    if let Some(as_of) = f.as_of {
        let from_anchor = if t.data.valid_from > 0 {
            t.data.valid_from
        } else {
            t.data.timestamp
        };
        if from_anchor > as_of {
            return false;
        }
        if let Some(vt) = t.data.valid_to {
            if vt <= as_of {
                return false;
            }
        }
    }
    if let Some(ref project) = f.project {
        let has_project = t
            .data
            .labels
            .iter()
            .any(|l| l == project || l.starts_with(&format!("project:{}", project)));
        if !has_project {
            return false;
        }
    }
    true
}

/// P1 搜索硬化: MemoryPayload 版本的 passes_filters (D1-D3 修复)
pub fn passes_filters_pub(
    payload: &crate::domain::tetra::MemoryPayload,
    f: &SearchFilters,
) -> bool {
    if let Some(ref labels) = f.labels {
        if !labels.is_empty() {
            let has_any = labels.iter().any(|l| payload.labels.contains(l));
            if !has_any {
                return false;
            }
        }
    }
    if let Some(min) = f.min_importance {
        if payload.importance < min {
            return false;
        }
    }
    if let Some(ref project) = f.project {
        let has_project = payload
            .labels
            .iter()
            .any(|l| l == project || l.starts_with(&format!("project:{}", project)));
        if !has_project {
            return false;
        }
    }
    if let Some(since) = f.since_ts {
        if payload.timestamp < since {
            return false;
        }
    }
    true
}

fn compute_query_embedding(
    text: &str,
    vector: Option<&crate::engine::vector::VectorLayer>,
    embedding: &EmbeddingService,
) -> Option<Vec<f64>> {
    if let Some(vl) = vector {
        match vl.embed(text) {
            Ok(emb) => return Some(emb),
            Err(e) => tracing::warn!("[Gateway] ONNX query embed failed: {}", e),
        }
    }
    if embedding.enabled() {
        match embedding.embed(text) {
            Ok(emb) => return Some(emb),
            Err(e) => tracing::warn!("[Gateway] HTTP query embed failed: {}", e),
        }
    }
    None
}

fn hash_string(s: &str) -> u64 {
    let mut h: u64 = 14695981039346656037;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

pub fn hash_content(s: &str) -> u64 {
    hash_string(s)
}

fn keyword_score(query_tokens: &[String], payload: &MemoryPayload) -> f64 {
    if query_tokens.is_empty() {
        return 0.0;
    }
    let content_lower = payload.content.to_lowercase();
    let alias_text = payload.aliases.join(" ").to_lowercase();
    let searchable = format!("{} {}", content_lower, alias_text);
    let matched = query_tokens
        .iter()
        .filter(|w| searchable.contains(w.as_str()))
        .count();
    matched as f64 / query_tokens.len() as f64
}

fn compute_label_boost(query_tokens: &[String], labels: &[String]) -> f64 {
    if query_tokens.is_empty() || labels.is_empty() {
        return 0.0;
    }
    // P2-1 正交化: 排除 entity: 前缀标签——它们由 entity_boost 独立通道计分。
    // 旧版两通道都匹配同一 entity 标签文本(双计), 同一命中拿两份加分。
    let label_text = labels
        .iter()
        .filter(|l| !l.starts_with("entity:"))
        .map(|l| l.as_str())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    if label_text.is_empty() {
        return 0.0;
    }
    let label_match = query_tokens
        .iter()
        .filter(|w| label_text.contains(w.as_str()))
        .count();
    label_match as f64 / query_tokens.len() as f64
}

fn compute_entity_boost(query_tokens: &[String], labels: &[String]) -> f64 {
    if query_tokens.is_empty() {
        return 0.0;
    }
    let entity_labels: Vec<&String> = labels.iter().filter(|l| l.starts_with("entity:")).collect();
    if entity_labels.is_empty() {
        return 0.0;
    }
    let entity_text = entity_labels
        .iter()
        .map(|l| l.trim_start_matches("entity:").to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    let matched = query_tokens
        .iter()
        .filter(|w| entity_text.contains(w.as_str()))
        .count();
    matched as f64 / query_tokens.len() as f64
}

fn compute_alias_boost(query_tokens: &[String], aliases: &[String]) -> f64 {
    if aliases.is_empty() {
        return 0.0;
    }
    if query_tokens.is_empty() {
        return 0.0;
    }
    let alias_text = aliases.join(" ").to_lowercase();
    let matched = query_tokens
        .iter()
        .filter(|w| alias_text.contains(w.as_str()))
        .count();
    matched as f64 / query_tokens.len() as f64
}

fn bm25_score(
    query_tokens: &[String],
    doc_tokens: &[String],
    dl: f64,
    avg_dl: f64,
    doc_count: usize,
    df_map: &std::collections::HashMap<String, usize>,
) -> f64 {
    if query_tokens.is_empty() {
        return 0.0;
    }

    let k1 = 1.2;
    let b = 0.75;
    let n = doc_count.max(1) as f64;

    // 预计算 query term frequency map，避免 O(n*m) 嵌套扫描
    let mut tf_map: HashMap<&String, f64> = HashMap::new();
    for token in doc_tokens {
        *tf_map.entry(token).or_insert(0.0) += 1.0;
    }

    let mut score = 0.0;
    for term in query_tokens {
        let tf = *tf_map.get(term).unwrap_or(&0.0);
        if tf == 0.0 {
            continue;
        }
        let df = *df_map.get(term).unwrap_or(&1) as f64;
        let idf = ((n - df + 0.5) / (df + 0.5) + 1.0).ln();
        let tf_norm = (tf * (k1 + 1.0)) / (tf + k1 * (1.0 - b + b * dl / avg_dl));
        score += idf * tf_norm;
    }
    score
}

fn is_auto_generated(labels: &[String]) -> bool {
    labels.iter().any(|l| {
        l == "reflect"
            || l == "session-summary"
            || l == "auto-extracted"
            || l == "ctx-finding"
            || l == "cognitive-output"
            || l == "auto-generated"
            || l == "dream-insight"
    })
}

fn is_noise_label(labels: &[String]) -> bool {
    labels.iter().any(|l| {
        let lower = l.to_lowercase();
        lower == "test"
            || lower == "testing"
            || lower == "junk"
            || lower == "scratch"
            || lower == "tmp"
            || lower == "temp"
    })
}

fn is_noise_content(content: &str) -> bool {
    let lower = content.to_lowercase();
    let trimmed = content.trim();
    if trimmed.len() < 10 {
        return true;
    }
    let noise_phrases = [
        "test",
        "testing 123",
        "hello world",
        "测试中文",
        "测试内容",
        "test content",
    ];
    for phrase in &noise_phrases {
        if lower == *phrase || trimmed.eq_ignore_ascii_case(phrase) {
            return true;
        }
    }
    if lower.starts_with("[session]") && lower.contains("| accomplished: test") {
        return true;
    }
    if lower.starts_with("[finding]") && lower.contains("| test") {
        return true;
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn score_tetra(
    t: &crate::domain::tetra::Tetrahedron,
    query_embedding: &Option<Vec<f64>>,
    query_tokens: &[String],
    avg_dl: f64,
    doc_count: usize,
    df_map: &HashMap<String, usize>,
    keyword_fallback: bool,
    access_counts: &HashMap<TetraId, u32>,
    _gibberish_query: bool,
    doc_tokens: &[String],
    now_ts: f64,
) -> (TetraId, f64, f64, MemoryPayload) {
    let vec_sim = if let Some(ref qe) = query_embedding {
        if !t.data.embedding.is_empty() && t.data.embedding.len() == qe.len() {
            VectorLayer::cosine_similarity(qe, &t.data.embedding)
        } else if keyword_fallback {
            keyword_score(query_tokens, &t.data)
        } else {
            0.0
        }
    } else if keyword_fallback {
        keyword_score(query_tokens, &t.data)
    } else {
        0.0
    };
    let dl = doc_tokens.len() as f64;
    let bm25 = bm25_score(query_tokens, doc_tokens, dl, avg_dl, doc_count, df_map);
    let has_exact_match = has_exact_keyword_match(query_tokens, &t.data);
    let bm25_norm = (bm25 / (bm25 + 1.0)) * if has_exact_match { 0.40 } else { 0.30 }; // 检索突破：无精确匹配从0.20→0.35，让BM25能补偿向量失败
    let hybrid = vec_sim * 0.55 + bm25_norm;
    let label_boost = compute_label_boost(query_tokens, &t.data.labels);
    let entity_boost = compute_entity_boost(query_tokens, &t.data.labels);
    let alias_boost = compute_alias_boost(query_tokens, &t.data.aliases);
    // 检索突破：从乘性 penalty 链改为加性信号融合
    // 乘性链问题：0.3 * 0.84 * 0.5 * 0.7 = 0.088——弱向量匹配被 importance/recency/auto_penalty 压到接近 0
    // 加性模型：各信号独立贡献，不会互相压制
    let age_days = ((now_ts - t.data.timestamp as f64) / 86400.0).max(0.0);
    // P2-1: recency 独立项删除——exp(-age×0.001) 半衰期 693 天(30 天记忆仅差 0.0005 分,
    // 死信号), 且与 P1-3 派生 importance 的时间衰减语义重复(复习节拍才是正确的
    // 时间信号)。其 0.04 权重并入 importance 通道。
    // P1-3: 检索读侧用派生重要性(时间衰减+复习稳定性, 读侧推导不落盘),
    // 并 clamp 到活地板——宪法: 记忆可被降籍, 不可被检索除名。
    let importance_norm = (t
        .data
        .derived_importance()
        .max(super::governor::IMPORTANCE_FLOOR)
        / 3.5)
        .min(1.0);
    let access_count = *access_counts.get(&t.id).unwrap_or(&0) as f64;
    let access_bonus = (access_count / (access_count + 5.0)) * 0.1;

    // 检索突破2: 精确子串匹配加分 — 当查询文本直接出现在记忆内容中时给予强加分
    // 这是自引用检索的最强信号：搜索记忆自身内容时必定触发
    let exact_substring_boost = {
        if query_tokens.len() >= 3 {
            // 重建查询原文（取前8个token拼接，用于子串检测）
            let query_fragment: String = query_tokens
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            let content_lower = t.data.content.to_lowercase();
            // 检查查询片段是否作为子串出现在内容中
            if query_fragment.len() > 10 && content_lower.contains(&query_fragment) {
                0.25 // 检索突破3: 强加分提升到0.25——足以压过向量噪声
            } else {
                // 也检查token级别的重合度（无序匹配）
                let content_tokens = doc_tokens;
                let query_set: std::collections::HashSet<&str> =
                    query_tokens.iter().take(10).map(|s| s.as_str()).collect();
                let doc_set: std::collections::HashSet<&str> =
                    content_tokens.iter().map(|s| s.as_str()).collect();
                let overlap = query_set.intersection(&doc_set).count();
                let overlap_ratio = overlap as f64 / query_set.len().max(1) as f64;
                if overlap_ratio > 0.5 {
                    // 50%+ token重合（降低阈值捕获更多匹配）
                    0.12 * overlap_ratio // 检索突破3: token重叠信号增强
                } else {
                    0.0
                }
            }
        } else {
            0.0
        }
    };

    // 加性融合：向量+BM25 混合分作为主体（55%），信号作为加分项
    // 检索突破3: exact_substring匹配时hybrid权重×1.2（让精确匹配的记忆更靠前）
    let hybrid_weight = if exact_substring_boost > 0.15 {
        0.60
    } else {
        0.50
    };
    let mut score = hybrid * hybrid_weight;
    // P2-1 信号清单(8 个正交通道): hybrid(向量+BM25) / label(主题标签) /
    // entity(抽取实体, 已与 label 正交) / alias / importance(派生, 含时间) /
    // access / exact_substring / curiosity 探索分。
    score += label_boost * 0.10;
    score += entity_boost * 0.10;
    score += alias_boost * 0.08;
    score += importance_norm * 0.12;
    score += access_bonus;
    score += exact_substring_boost;
    // O-E 复习反马太: 终身零复习且>7天的记忆给微小探索分(curiosity采样) —
    // 生产实证: 88%记忆从未被检索, access/recency正反馈形成复习贵族制
    if t.data.last_reviewed_ts.is_none() && age_days > 7.0 {
        score += 0.03;
    }

    // 惩罚项改为减法（而非乘法），避免归零
    let penalty = if t.data.labels.iter().any(|l| l.starts_with("meta-")) {
        0.1
    } else {
        0.0
    };
    let noise_penalty = if is_noise_label(&t.data.labels) || is_noise_content(&t.data.content) {
        0.2
    } else {
        0.0
    };
    let auto_penalty = if is_auto_generated(&t.data.labels) {
        0.05
    } else {
        0.0
    };
    let validity_penalty = if t.data.valid_to.is_some() { 0.3 } else { 0.0 };
    score -= penalty + noise_penalty + auto_penalty + validity_penalty;
    score = score.clamp(0.0, 1.0);

    (t.id, score, t.mass, t.data.clone())
}

fn has_exact_keyword_match(query_tokens: &[String], payload: &MemoryPayload) -> bool {
    if query_tokens.is_empty() {
        return false;
    }
    let content_lower = payload.content.to_lowercase();
    let all_text = format!(
        "{} {} {}",
        content_lower,
        payload.aliases.join(" ").to_lowercase(),
        payload.labels.join(" ").to_lowercase()
    );
    let match_count = query_tokens
        .iter()
        .filter(|t| all_text.contains(t.as_str()))
        .count();
    match_count as f64 / query_tokens.len() as f64 > 0.5
}

/// Phase 1+: exact 模式专用 — 只要任一 token 命中即返回 true
///
/// 与 has_exact_keyword_match 的区别:后者要求 >50% token 命中(适合 hybrid 区分相关度),
/// exact 模式契约是"包含特定标识符的记忆都要返回",所以任一命中即可。
/// BM25 分数自然决定排序(含更多 token 的分数更高)。
fn has_any_token_match(query_tokens: &[String], payload: &MemoryPayload) -> bool {
    if query_tokens.is_empty() {
        return false;
    }
    let content_lower = payload.content.to_lowercase();
    let all_text = format!(
        "{} {} {}",
        content_lower,
        payload.aliases.join(" ").to_lowercase(),
        payload.labels.join(" ").to_lowercase()
    );
    query_tokens.iter().any(|t| all_text.contains(t.as_str()))
}

/// Phase 1: 计算一条结果的命中来源(可解释性)
/// 返回哪些信号匹配了查询 token, 用于 exact 模式的 matched_by 字段
fn compute_matched_by(
    query_tokens: &[String],
    payload: &MemoryPayload,
    doc_tokens: &[String],
) -> MatchedBy {
    let mut sources: MatchedBy = Vec::new();
    if query_tokens.is_empty() {
        return sources;
    }

    // BM25 命中: query token 出现在文档 token 集合里
    let doc_set: HashSet<&str> = doc_tokens.iter().map(|s| s.as_str()).collect();
    let bm25_hits = query_tokens
        .iter()
        .filter(|t| doc_set.contains(t.as_str()))
        .count();
    if bm25_hits > 0 {
        sources.push("bm25");
    }

    // alias 命中
    if !payload.aliases.is_empty() {
        let alias_text = payload.aliases.join(" ").to_lowercase();
        let alias_hits = query_tokens
            .iter()
            .filter(|t| alias_text.contains(t.as_str()))
            .count();
        if alias_hits > 0 {
            sources.push("alias");
        }
    }

    // label 命中
    if !payload.labels.is_empty() {
        let label_text = payload.labels.join(" ").to_lowercase();
        let label_hits = query_tokens
            .iter()
            .filter(|t| label_text.contains(t.as_str()))
            .count();
        if label_hits > 0 {
            sources.push("label");
        }
    }

    // 精确子串命中(最强信号): query 原文片段出现在 content 里
    if query_tokens.len() >= 2 {
        let query_fragment: String = query_tokens
            .iter()
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        let content_lower = payload.content.to_lowercase();
        if query_fragment.len() > 8 && content_lower.contains(&query_fragment) {
            sources.push("exact_substring");
        }
    }

    sources
}

/// Phase 1 检索可信度重建: Exact 模式专用评分函数
///
/// 设计契约:
/// - 纯 BM25 评分, 完全旁路向量通道(不读 embedding, 不算 cosine)
/// - BM25×10 后用饱和函数归一化到 0-1(bm25/(bm25+5.0), 软拐点=5)
/// - 无精确 keyword 命中直接归零(要么精确命中要么不返回)
/// - alias 命中给予强加权(置顶效果)
/// - 返回 5-tuple, 末尾带 MatchedBy 命中来源
#[allow(clippy::too_many_arguments)]
fn score_tetra_exact(
    t: &crate::domain::tetra::Tetrahedron,
    query_tokens: &[String],
    avg_dl: f64,
    doc_count: usize,
    df_map: &HashMap<String, usize>,
    doc_tokens: &[String],
) -> (TetraId, f64, f64, MemoryPayload, MatchedBy) {
    let dl = doc_tokens.len() as f64;
    let bm25 = bm25_score(query_tokens, doc_tokens, dl, avg_dl, doc_count, df_map);
    let has_exact = has_any_token_match(query_tokens, &t.data);

    // 无精确命中直接归零 — exact 模式的核心契约(任一 token 命中即可)
    if !has_exact {
        return (t.id, 0.0, t.mass, t.data.clone(), Vec::new());
    }

    // BM25×10 饱和归一化: bm25 原始分约 0-10, ×10 后 0-100, 用 /(x+5.0) 归一化
    // bm25=5 → 0.5, bm25=20 → 0.8, bm25=50 → 0.91
    let bm25_boosted = bm25 * 10.0;
    let mut score = bm25_boosted / (bm25_boosted + 5.0);

    // alias 命中置顶: alias 命中额外 +0.3(足以让 alias 命中的排到纯 content 命中前面)
    let alias_boost = compute_alias_boost(query_tokens, &t.data.aliases);
    if alias_boost > 0.0 {
        score += alias_boost * 0.3;
    }

    // label 命中小幅加权
    let label_boost = compute_label_boost(query_tokens, &t.data.labels);
    if label_boost > 0.0 {
        score += label_boost * 0.05;
    }

    // 惩罚项(与 hybrid 一致: 噪声/过期记忆降权)
    let noise_penalty = if is_noise_label(&t.data.labels) || is_noise_content(&t.data.content) {
        0.3
    } else {
        0.0
    };
    let validity_penalty = if t.data.valid_to.is_some() { 0.3 } else { 0.0 };
    score -= noise_penalty + validity_penalty;
    score = score.clamp(0.0, 1.0);

    let matched_by = compute_matched_by(query_tokens, &t.data, doc_tokens);
    (t.id, score, t.mass, t.data.clone(), matched_by)
}

#[cfg(test)]
mod search_mode_tests {
    use super::{candidate_tetrahedrons, SearchEngineState, SearchMode, TetraId};
    use crate::domain::space::Space;
    use crate::domain::tetra::{MemoryPayload, Tetrahedron};
    use crate::domain::vertex::Point3;
    use crate::engine::hnsw::HnswIndex;
    use std::cell::Cell;
    use std::collections::HashSet;
    use std::sync::Arc;

    fn document(id: TetraId, content: &str) -> Tetrahedron {
        let data = MemoryPayload {
            content: content.to_string(),
            ..MemoryPayload::default()
        };
        Tetrahedron {
            id,
            vertex_ids: [0; 4],
            core: Point3::zero(),
            data,
            mass: 1.0,
        }
    }

    fn insert_document(space: &Space, content: &str, center: Point3) -> TetraId {
        let tetra = document(0, content);
        space
            .add_tetrahedron(&tetra, &Tetrahedron::compute_vertices(center))
            .unwrap()
    }

    #[test]
    fn public_search_modes_parse_to_their_implemented_variants() {
        assert_eq!(SearchMode::default(), SearchMode::Default);
        assert_eq!(SearchMode::from_str_lossy("default"), SearchMode::Default);
        assert_eq!(SearchMode::from_str_lossy("hybrid"), SearchMode::Hybrid);
        assert_eq!(SearchMode::from_str_lossy("exact"), SearchMode::Exact);
        assert_eq!(SearchMode::from_str_lossy("semantic"), SearchMode::Semantic);
        assert_eq!(SearchMode::from_str_lossy("graph"), SearchMode::Graph);
        assert_eq!(SearchMode::from_str_lossy("auto"), SearchMode::Auto);
        assert_eq!(SearchMode::from_str_lossy("fusion"), SearchMode::Fusion);
        assert_eq!(SearchMode::from_str_lossy("space4"), SearchMode::Space4);
    }

    #[test]
    fn search_bm25_cache_reuses_snapshot_until_revision_changes() {
        let state = SearchEngineState::new(HnswIndex::new(4, 2, 10));
        let space = Space::new();
        let id = insert_document(&space, "alpha", Point3::zero());
        let snapshot_loads = Cell::new(0);
        let first = state.get_or_build_df(space.search_revision(), || {
            snapshot_loads.set(snapshot_loads.get() + 1);
            space.all_tetrahedrons_with_search_revision()
        });

        assert_eq!(snapshot_loads.get(), 1);
        assert_eq!(first.doc_count, 1);
        assert_eq!(first.df_map.get("alpha"), Some(&1));
        assert!(first.space_snapshot.is_some());

        let warm = state.get_or_build_df(space.search_revision(), || {
            snapshot_loads.set(snapshot_loads.get() + 1);
            space.all_tetrahedrons_with_search_revision()
        });
        assert_eq!(snapshot_loads.get(), 1);
        assert!(warm.space_snapshot.is_none());
        assert!(Arc::ptr_eq(&first.df_map, &warm.df_map));

        let mut payload = space.get_tetrahedron(id).unwrap().data;
        payload.content = "beta".to_string();
        space.update_payload(id, payload).unwrap();
        let updated = state.get_or_build_df(space.search_revision(), || {
            snapshot_loads.set(snapshot_loads.get() + 1);
            space.all_tetrahedrons_with_search_revision()
        });
        assert_eq!(snapshot_loads.get(), 2);
        assert_eq!(updated.doc_count, 1);
        assert_eq!(updated.df_map.get("beta"), Some(&1));
        assert!(!updated.df_map.contains_key("alpha"));
    }

    #[test]
    fn search_warm_candidate_selection_matches_the_snapshot_path() {
        let state = SearchEngineState::new(HnswIndex::new(4, 2, 10));
        let space = Space::new();
        insert_document(&space, "first", Point3::zero());
        let target_id = insert_document(&space, "target", Point3::new(10.0, 0.0, 0.0));
        let candidate_ids = HashSet::from([target_id]);

        let _cold = state.get_or_build_df(space.search_revision(), || {
            space.all_tetrahedrons_with_search_revision()
        });
        let mut warm_data = state.get_or_build_df(space.search_revision(), || {
            space.all_tetrahedrons_with_search_revision()
        });
        let warm_candidates =
            candidate_tetrahedrons(&state, &space, &mut warm_data, &candidate_ids);

        state.invalidate_df_cache();
        let mut cold_data = state.get_or_build_df(space.search_revision(), || {
            space.all_tetrahedrons_with_search_revision()
        });
        let snapshot_candidates =
            candidate_tetrahedrons(&state, &space, &mut cold_data, &candidate_ids);

        assert_eq!(warm_candidates.len(), 1);
        assert_eq!(warm_candidates[0].id, target_id);
        assert_eq!(warm_candidates[0].data.content, "target");
        assert_eq!(
            warm_candidates
                .iter()
                .map(|tetra| tetra.id)
                .collect::<Vec<_>>(),
            snapshot_candidates
                .iter()
                .map(|tetra| tetra.id)
                .collect::<Vec<_>>()
        );

        let mut stale_data = state.get_or_build_df(space.search_revision(), || {
            space.all_tetrahedrons_with_search_revision()
        });
        let mut payload = space.get_tetrahedron(target_id).unwrap().data;
        payload.content = "updated".to_string();
        space.update_payload(target_id, payload).unwrap();
        let refreshed = candidate_tetrahedrons(&state, &space, &mut stale_data, &candidate_ids);
        assert_eq!(refreshed[0].data.content, "updated");
        assert_eq!(stale_data.search_revision, space.search_revision());
        assert_eq!(stale_data.df_map.get("updated"), Some(&1));
    }
}
