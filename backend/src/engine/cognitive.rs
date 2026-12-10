//! LLM 客户端。模型只在需要时被调用: 写入时的自动分类、检索热路径上的 rerank、
//! 可选的查询翻译展开, 以及 memory_improve 的改写。模型不驱动调度——维护节奏
//! 与模型无关, 任何一次调用失败都只降级对应的那一个功能。

use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};

pub const DEEPSEEK_BASE: &str = "https://api.deepseek.com";

fn truncate_str(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn extract_json_response(raw: &str) -> String {
    let cleaned = if raw.contains("<think>") {
        let after_think = match raw.find("</think>") {
            Some(pos) => &raw[pos + 8..],
            None => raw,
        };
        after_think.trim()
    } else {
        raw.trim()
    };
    if let Some(start) = cleaned.find('{') {
        if let Some(end) = cleaned[start..].rfind('}') {
            return cleaned[start..=start + end].to_string();
        }
    }
    if let Some(start) = raw.find('{') {
        if let Some(end) = raw[start..].rfind('}') {
            return raw[start..=start + end].to_string();
        }
    }
    String::new()
}

pub struct CognitiveEngine {
    client: ureq::Agent,
    api_key: String,
    model: String,
    base_url: String,
    enabled: bool,
    translate_cache: Mutex<HashMap<String, String>>,
    translate_cache_order: Mutex<Vec<String>>,
    consecutive_failures: AtomicU32,
    rerank_breaker: RerankBreaker,
    rerank_timeout: std::time::Duration,
}

const DEGRADED_THRESHOLD: u32 = 5;

/// rerank 自己的熔断, 与认知引擎的通用失败计数分开。
///
/// rerank 跑在检索热路径上, 预算 1.5 s。推理模型过不了这个预算 —— rerank 超时
/// 不是"LLM 挂了"的证据, 不该把引擎打成降级 (#429: 2026-12-05 生产上每个进程的
/// 前 5 个低相似度查询各付约 1.5 s)。
///
/// 连续失败两次进入冷却, 冷却期内 rerank 直接跳过; 冷却结束放一次探测, 再失败则
/// 冷却变长 (60 s → 300 s → 1800 s 封顶); 一次成功即复位。
#[derive(Default)]
struct RerankBreaker {
    consecutive_failures: AtomicU32,
    skip_until_ms: AtomicI64,
}

/// 第 n 次连续失败之后的冷却时长
fn rerank_cooldown_secs(consecutive: u32) -> u64 {
    match consecutive {
        0 | 1 => 0,
        2 => 60,
        3 => 300,
        _ => 1800,
    }
}

fn unix_time_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// rerank 的单次预算, 毫秒; 默认 1500, 夹到 100 ms – 10 s
fn parse_rerank_timeout(raw: Option<&str>) -> std::time::Duration {
    let ms = raw
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(1500)
        .clamp(100, 10_000);
    std::time::Duration::from_millis(ms)
}

impl RerankBreaker {
    /// 冷却剩余秒数; 不在冷却中返回 None
    fn remaining_secs(&self, now_ms: i64) -> Option<u64> {
        let until = self.skip_until_ms.load(Ordering::Relaxed);
        if until > now_ms {
            Some(((until - now_ms) as u64).div_ceil(1000))
        } else {
            None
        }
    }

    /// 记一次失败, 返回 (连续失败次数, 冷却秒数)
    fn record_failure(&self, now_ms: i64) -> (u32, u64) {
        let n = self.consecutive_failures.fetch_add(1, Ordering::Relaxed) + 1;
        let secs = rerank_cooldown_secs(n);
        self.skip_until_ms
            .store(now_ms + (secs as i64) * 1000, Ordering::Relaxed);
        (n, secs)
    }

    /// 记一次成功, 返回复位前的连续失败次数
    fn record_success(&self) -> u32 {
        self.skip_until_ms.store(0, Ordering::Relaxed);
        self.consecutive_failures.swap(0, Ordering::Relaxed)
    }
}

impl CognitiveEngine {
    pub fn new(api_key: &str, model: &str) -> Self {
        Self::with_base(api_key, model, DEEPSEEK_BASE)
    }

    pub fn with_base(api_key: &str, model: &str, base_url: &str) -> Self {
        Self {
            client: ureq::Agent::config_builder()
                .timeout_per_read(Some(std::time::Duration::from_secs(30)))
                .timeout_per_write(Some(std::time::Duration::from_secs(30)))
                .build()
                .into(),
            api_key: api_key.to_string(),
            model: model.to_string(),
            base_url: base_url.to_string(),
            enabled: !api_key.is_empty(),
            translate_cache: Mutex::new(HashMap::new()),
            translate_cache_order: Mutex::new(Vec::new()),
            consecutive_failures: AtomicU32::new(0),
            rerank_breaker: RerankBreaker::default(),
            rerank_timeout: parse_rerank_timeout(
                std::env::var("EPICODE_RERANK_TIMEOUT_MS").ok().as_deref(),
            ),
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// 连续失败达到阈值: 自动分类与 rerank 暂停调用模型, 直到下一次成功复位。
    pub fn is_degraded(&self) -> bool {
        self.consecutive_failures.load(Ordering::Relaxed) >= DEGRADED_THRESHOLD
    }

    fn track_success(&self) {
        let prev = self.consecutive_failures.swap(0, Ordering::Relaxed);
        if prev >= DEGRADED_THRESHOLD {
            tracing::warn!(
                "[Cognitive] LLM recovered after {} consecutive failures",
                prev
            );
        }
    }

    fn track_failure(&self) {
        let count = self.consecutive_failures.fetch_add(1, Ordering::Relaxed) + 1;
        if count == DEGRADED_THRESHOLD {
            tracing::error!(
                "[Cognitive] LLM degraded mode activated after {} failures",
                count
            );
        }
    }

    /// 写入时的自动分类。`owner` 是账户的名字(身份只保留这一项): 与名字有关的
    /// 内容标成 identity 锚点(受删除保护), 其余按领域分类。
    pub fn classify_content(
        &self,
        content: &str,
        owner: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let local = Self::classify_local(content, owner);
        if !local.is_empty() {
            return Ok(local);
        }
        if !self.enabled || self.is_degraded() {
            return Ok(vec!["general".to_string()]);
        }
        self.classify_via_llm(content)
    }

    fn classify_local(content: &str, owner: Option<&str>) -> Vec<String> {
        let c = content.to_lowercase();
        // Identity rules checked first — highest priority
        let about_owner = owner
            .map(str::to_lowercase)
            .filter(|owner| !owner.is_empty())
            .is_some_and(|owner| {
                c.contains(&format!("i am {owner}"))
                    || c.contains(&format!("i'm {owner}"))
                    || c.contains(&format!("{owner} identity"))
            });
        if about_owner || c.contains("my identity") {
            return vec!["identity".to_string(), "system".to_string()];
        }
        let system_rules: &[(&[&str], &[&str])] = &[
            (
                &[
                    "tetramem uses",
                    "tetramem v14",
                    "tetramem architecture",
                    "cylinder hub",
                    "central cylinder",
                    "pulseengine",
                    "dreamengine",
                    "gatewaycenter",
                    "scheduler",
                    "cognitive engine",
                    "knowledge graph",
                    "hnsw",
                    "vector layer",
                    "spaceinner",
                    "space inner",
                    "decisioncenter",
                    "fission",
                    "lock contention",
                    "read locks",
                    "write lock",
                ],
                &["system", "architecture"],
            ),
            (
                &[
                    "edge length is fixed",
                    "vertex merge epsilon",
                    "vertex merge",
                    "regular tetrahedron",
                    "tetrahedrons in 3d",
                ],
                &["system", "geometry"],
            ),
        ];
        for (keywords, labels) in system_rules {
            if keywords.iter().any(|kw| c.contains(kw)) {
                return labels.iter().map(|s| s.to_string()).collect();
            }
        }

        let rules: &[(&[&str], &[&str])] = &[
            (
                &[
                    "rust",
                    "borrow",
                    "trait",
                    "closure",
                    "async",
                    "cargo",
                    "lifetime",
                    "macro",
                    "ownership",
                    "unsafe",
                    "arc",
                    "mutex",
                    "rwlock",
                ],
                &["programming", "rust"],
            ),
            (
                &[
                    "python",
                    "list comprehension",
                    "decorator",
                    "generator",
                    "gil",
                    "context manager",
                    "asyncio",
                    "dataclass",
                    "pandas",
                    "numpy",
                    "flask",
                    "django",
                ],
                &["programming", "python"],
            ),
            (
                &[
                    "javascript",
                    "typescript",
                    "node",
                    "promise",
                    "react",
                    "vue",
                    "angular",
                    "webpack",
                    "npm",
                    "event loop",
                    "closure",
                ],
                &["programming", "javascript"],
            ),
            (
                &[
                    "haskell",
                    "monad",
                    "lazy evaluation",
                    "algebraic data type",
                    "functor",
                    "type class",
                    "purescript",
                ],
                &["programming", "haskell"],
            ),
            (
                &[
                    "goroutine",
                    "channel",
                    "golang",
                    "go module",
                    "defer",
                    "interface",
                ],
                &["programming", "go"],
            ),
            (
                &[
                    "java ", "spring", "jvm", "kotlin", "gradle", "maven", "servlet",
                ],
                &["programming", "java"],
            ),
            (
                &[
                    "quantum",
                    "entangle",
                    "superposition",
                    "heisenberg",
                    "wave-particle",
                    "tunneling",
                    "qubit",
                    "qpu",
                ],
                &["physics", "quantum"],
            ),
            (
                &[
                    "relativity",
                    "spacetime",
                    "einstein",
                    "gravitational",
                    "light speed",
                    "lorentz",
                ],
                &["physics", "relativity"],
            ),
            (
                &["thermodynamic", "entropy", "heat ", "boltzmann", "carnot"],
                &["physics", "thermodynamics"],
            ),
            (
                &[
                    "mount everest",
                    "mariana trench",
                    "k2 ",
                    "dead sea",
                    "amazon river",
                    "lake baikal",
                    "barrier reef",
                    "mountain",
                    "trench",
                    "geography",
                    "volcano",
                    "earthquake",
                    "tectonic",
                ],
                &["geography", "earth"],
            ),
            (
                &[
                    "tcp ",
                    "udp ",
                    "http",
                    "quic",
                    "dns ",
                    "websocket",
                    "bgp",
                    "routing",
                    "firewall",
                    "socket",
                    "protocol",
                    "packet",
                    "bandwidth",
                ],
                &["networking", "protocol"],
            ),
            (
                &[
                    "bitcoin",
                    "ethereum",
                    "litecoin",
                    "solana",
                    "polkadot",
                    "defi",
                    "nft",
                    "blockchain",
                    "crypto",
                    "smart contract",
                    "satoshi",
                ],
                &["cryptocurrency", "blockchain"],
            ),
            (
                &[
                    "photosynthesis",
                    "mitochondria",
                    "dna ",
                    "rna ",
                    "crispr",
                    "gene",
                    "protein",
                    "cell ",
                    "evolution",
                    "species",
                    "ecosystem",
                    "biodiversity",
                    "waggle",
                    "octopus",
                ],
                &["biology", "life"],
            ),
            (
                &[
                    "fibonacci",
                    "golden ratio",
                    "fractal",
                    "chaos theory",
                    "mandelbrot",
                    "prime number",
                ],
                &["mathematics", "patterns"],
            ),
            (
                &[
                    "coffee",
                    "wine ",
                    "chocolate",
                    "cacao",
                    "fermentation",
                    "beer ",
                    "tea ",
                ],
                &["food", "beverage"],
            ),
            (
                &[
                    "lithium",
                    "graphene",
                    "neutron star",
                    "black hole",
                    "supernova",
                    "quasar",
                    "dark matter",
                    "dark energy",
                    "photon",
                    "electron",
                    "proton",
                    "neutrino",
                ],
                &["physics", "astronomy"],
            ),
            (
                &[
                    "climate",
                    "carbon",
                    "emission",
                    "renewable",
                    "pollution",
                    "global warming",
                    "greenhouse",
                    "sustainability",
                    "environmental",
                ],
                &["geography", "earth"],
            ),
            (
                &[
                    "history",
                    "ancient",
                    "medieval",
                    "renaissance",
                    "revolution",
                    "war ",
                    "empire",
                    "dynasty",
                    "civilization",
                ],
                &["humanities", "history"],
            ),
            (
                &[
                    "philosophy",
                    "consciousness",
                    "ethics",
                    "moral",
                    "existence",
                    "metaphysics",
                    "nietzsche",
                    "kant",
                    "aristotle",
                    "plato",
                    "descartes",
                ],
                &["humanities", "philosophy"],
            ),
            (
                &[
                    "economy",
                    "market",
                    "stock",
                    "trade",
                    "finance",
                    "investment",
                    "gdp",
                    "inflation",
                    "business",
                    "startup",
                    "revenue",
                ],
                &["business", "economy"],
            ),
            (
                &[
                    "music",
                    "art ",
                    "painting",
                    "literature",
                    "poetry",
                    "novel",
                    "film",
                    "cinema",
                    "creative",
                ],
                &["humanities", "arts"],
            ),
            (
                &[
                    "ai ",
                    "machine learning",
                    "neural network",
                    "deep learning",
                    "transformer",
                    "gpt",
                    "bert",
                    "llm",
                    "embedding",
                    "training",
                    "inference",
                ],
                &["ai", "ml"],
            ),
            (
                &[
                    "database",
                    "sql",
                    "nosql",
                    "redis",
                    "postgres",
                    "mysql",
                    "mongodb",
                    "query",
                    "index",
                    "transaction",
                ],
                &["database", "storage"],
            ),
            (
                &[
                    "docker",
                    "kubernetes",
                    "container",
                    "k8s",
                    "microservice",
                    "devops",
                    "ci/cd",
                    "terraform",
                ],
                &["devops", "infrastructure"],
            ),
            (
                &[
                    "security",
                    "encryption",
                    "authentication",
                    "vulnerability",
                    "exploit",
                    "firewall",
                    "ssl",
                    "tls",
                    "oauth",
                ],
                &["security", "cyber"],
            ),
            (
                &[
                    "architecture",
                    "design pattern",
                    "refactor",
                    "clean code",
                    "solid ",
                    "dry ",
                    "kiss ",
                ],
                &["architecture", "engineering"],
            ),
        ];
        for (keywords, labels) in rules {
            if keywords.iter().any(|kw| c.contains(kw)) {
                return labels.iter().map(|s| s.to_string()).collect();
            }
        }
        Vec::new()
    }

    fn classify_via_llm(&self, content: &str) -> Result<Vec<String>, String> {
        let r = self.classify_via_llm_llm(content);
        match &r {
            Ok(_) => self.track_success(),
            Err(_) => self.track_failure(),
        }
        r
    }
    fn classify_via_llm_llm(&self, content: &str) -> Result<Vec<String>, String> {
        let url = format!("{}/v1/chat/completions", self.base_url);
        let resp: serde_json::Value = self.client
            .post(&url)
            .config()
            .timeout_global(Some(std::time::Duration::from_secs(8)))
            .build()
            .header("Authorization", &format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .send_json(serde_json::json!({
                "model": self.model,
                "messages": [
                    {"role": "system", "content": "You classify memory content for Epicode, a spatial AI memory system.\n\nDomain rules:\n- Content about the account owner's own identity (their name, who they are, self-description) or Epicode system internals → [\"identity\", \"system\"]\n- Content about Epicode architecture (scheduler, space, cylinder, pipeline, fission, dream) → [\"system\", \"architecture\"]\n- Content that is documentation or design specs (imported from .md files) → [\"documentation\", <topic>]\n- Programming: Rust/Python/JS/Go/Java etc → [\"programming\", <language>]\n- AI/ML techniques (not just mentioning AI) → [\"ai\", \"ml\"]\n- Databases, storage, SQL → [\"database\", \"storage\"]\n- Networking, protocols, security → [\"networking\", \"security\"] or [\"security\", \"cyber\"]\n- Biology, life sciences, ecology → [\"biology\", \"life\"]\n- Physics, astronomy, chemistry → [\"science\", <subfield>]\n- Mathematics → [\"mathematics\", <subfield>]\n- Geography, earth science, climate → [\"geography\", \"earth\"]\n- History, philosophy, humanities → [\"humanities\", <field>]\n- Business, finance, economy → [\"business\", <field>]\n- Deployment, DevOps, CI/CD → [\"devops\", \"infrastructure\"]\n- Otherwise: pick 2 domain-specific labels.\n\nRules:\n1. Pick the DOMAIN, not the format (don't use \"text\" or \"note\")\n2. Non-technical content should NOT get programming labels\n3. Return exactly 2 labels\n\nReturn JSON: {\"labels\": [\"label1\", \"label2\"]}"},
                    {"role": "user", "content": content.chars().take(200).collect::<String>()}
                ],
                "temperature": 0.0,
                "max_tokens": 512,
                "response_format": {"type": "json_object"}
            }))
            .map_err(|e| format!("classify HTTP: {}", e))?
            .body_mut()
            .read_json()
            .map_err(|e| format!("classify JSON: {}", e))?;

        let body = extract_json_response(
            resp["choices"][0]["message"]["content"]
                .as_str()
                .ok_or("no content in classify response")?,
        );

        let parsed: serde_json::Value =
            serde_json::from_str(&body).map_err(|e| format!("parse classify: {}", e))?;

        parsed["labels"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .ok_or_else(|| "no labels array".into())
    }

    /// memory_improve 用: 把一条低质量记忆改写得更清楚、更完整, 不改变原意。
    pub fn rewrite_memory(&self, original: &str) -> Result<String, String> {
        if !self.enabled {
            return Err("cognitive engine disabled".into());
        }

        let url = format!("{}/v1/chat/completions", self.base_url);
        let resp: serde_json::Value = self.client
            .post(&url)
            .config()
            .timeout_global(Some(std::time::Duration::from_secs(30)))
            .build()
            .header("Authorization", &format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .send_json(serde_json::json!({
                "model": self.model,
                "messages": [
                    {"role": "system", "content": "You rewrite memories of Epicode, a spatial AI memory system, so they are clearer and more complete.\n\nRules:\n1. Keep the original meaning; add only context the original already implies. Never fabricate facts.\n2. Keep it under 200 characters and in the language of the original.\n3. Output only the rewritten memory."},
                    {"role": "user", "content": original.chars().take(2000).collect::<String>()}
                ],
                "temperature": 0.3,
                "max_tokens": 1024
            }))
            .map_err(|e| format!("rewrite HTTP: {}", e))?
            .body_mut()
            .read_json()
            .map_err(|e| format!("rewrite JSON: {}", e))?;

        resp["choices"][0]["message"]["content"]
            .as_str()
            .map(|s| s.to_string())
            .ok_or_else(|| "no content in rewrite response".into())
    }

    /// 检索热路径上的 LLM rerank。失败只进 rerank 自己的熔断 (见 RerankBreaker),
    /// 不计入认知引擎的通用失败计数。
    pub fn rerank(&self, query: &str, candidates: &str) -> Result<Vec<u64>, String> {
        if !self.enabled || self.is_degraded() {
            return Err("cognitive engine disabled".into());
        }
        let now_ms = unix_time_ms();
        if let Some(secs) = self.rerank_breaker.remaining_secs(now_ms) {
            return Err(format!("LLM rerank cooling down for {}s more", secs));
        }
        let r = self.rerank_llm(query, candidates);
        match &r {
            Ok(_) => {
                let missed = self.rerank_breaker.record_success();
                if missed > 0 {
                    tracing::info!(
                        "[Cognitive] LLM rerank back after {} failed attempts",
                        missed
                    );
                }
            }
            Err(e) => {
                let (n, secs) = self.rerank_breaker.record_failure(now_ms);
                if secs > 0 {
                    tracing::warn!(
                        "[Cognitive] LLM rerank failed ({}); skipping it for the next {}s (attempt {})",
                        e,
                        secs,
                        n
                    );
                }
            }
        }
        r
    }
    fn rerank_llm(&self, query: &str, candidates: &str) -> Result<Vec<u64>, String> {
        let url = format!("{}/v1/chat/completions", self.base_url);
        let resp: serde_json::Value = self.client
            .post(&url)
            .header("Authorization", &format!("Bearer {}", self.api_key))
            .config()
            .timeout_global(Some(self.rerank_timeout))
            .build()
            .header("Content-Type", "application/json")
            .send_json(serde_json::json!({
                "model": self.model,
                "messages": [
                    {"role": "system", "content": "Rank candidates by SEMANTIC relevance to the query. Focus on the USER'S INTENT, not keyword overlap. A query about 'preventing concurrent access' wants the SOLUTION (single writer pattern), not the BUG. A query about 'why cant we move tetrahedrons' wants the REASON (fission breaks topology), not the DESCRIPTION. For Chinese queries, translate first. Return ONLY 0-based position indices sorted by relevance. JSON: {\"ranking\": [0, 3, 1]}"},
                    {"role": "user", "content": format!("Query: \"{}\"\n\nCandidates:\n{}", query, candidates)}
                ],
                "temperature": 0.0,
                "max_tokens": 512,
                "response_format": {"type": "json_object"}
            }))
            .map_err(|e| format!("rerank HTTP: {}", e))?
            .body_mut()
            .read_json()
            .map_err(|e| format!("rerank JSON: {}", e))?;

        let content = resp["choices"][0]["message"]["content"]
            .as_str()
            .ok_or("no content in rerank response")?;

        let parsed: serde_json::Value = serde_json::from_str(content)
            .map_err(|e| format!("parse rerank: {} | raw: {}", e, truncate_str(content, 200)))?;

        parsed["ranking"]
            .as_array()
            .map(|arr| arr.iter().filter_map(|v| v.as_u64()).collect())
            .ok_or_else(|| "no ranking array".into())
    }

    pub fn translate_and_expand(&self, query: &str) -> Result<(String, bool), String> {
        if !self.enabled {
            return Ok((query.to_string(), false));
        }

        // The embedding model (bge-m3) is multilingual and encodes CJK directly, so an LLM
        // translate+expand round-trip is redundant on the search hot path (it was the p95 floor
        // under concurrency). Default to the fast path; set TETRAMEM_QUERY_EXPAND=1 to opt back in.
        let expand_enabled = std::env::var("TETRAMEM_QUERY_EXPAND")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        if !expand_enabled {
            return Ok((query.to_string(), false));
        }

        let has_cjk = query.chars().any(|c| c > '\u{2E80}' || c > '\u{3000}');
        let needs_translate = has_cjk;

        if !needs_translate {
            return Ok((query.to_string(), false));
        }

        {
            let cache = self.translate_cache.lock();
            if let Some(cached) = cache.get(&format!("te:{}", query)) {
                tracing::debug!("[Cognitive] translate_and_expand cache hit: '{}'", query);
                return Ok((cached.clone(), cached != query));
            }
        }

        if !has_cjk {
            let key = format!("te:{}", query);
            let mut cache = self.translate_cache.lock();
            let mut order = self.translate_cache_order.lock();
            cache.insert(key.clone(), query.to_string());
            order.push(key);
            return Ok((query.to_string(), false));
        }

        let system_prompt = "Translate this Chinese query to English for semantic search. If it's a short/ambiguous query, expand into a descriptive sentence (1-2 sentences). Return JSON: {\"result\": \"...\"}";

        let url = format!("{}/v1/chat/completions", self.base_url);
        let resp: serde_json::Value = self
            .client
            .post(&url)
            .header("Authorization", &format!("Bearer {}", self.api_key))
            .config()
            .timeout_global(Some(std::time::Duration::from_millis(1500)))
            .build()
            .header("Content-Type", "application/json")
            .send_json(serde_json::json!({
                "model": self.model,
                "messages": [
                    {"role": "system", "content": system_prompt},
                    {"role": "user", "content": query}
                ],
                "temperature": 0.0,
                "max_tokens": 512,
                "response_format": {"type": "json_object"}
            }))
            .map_err(|e| format!("translate_expand HTTP: {}", e))?
            .body_mut()
            .read_json()
            .map_err(|e| format!("translate_expand JSON: {}", e))?;

        let content = resp["choices"][0]["message"]["content"]
            .as_str()
            .ok_or("no content in translate_expand response")?;

        let parsed: serde_json::Value =
            serde_json::from_str(content).map_err(|e| format!("parse translate_expand: {}", e))?;

        let result = parsed["result"]
            .as_str()
            .map(|s| s.to_string())
            .unwrap_or_else(|| query.to_string());

        let was_translated = has_cjk && result != query;

        {
            let key = format!("te:{}", query);
            let mut cache = self.translate_cache.lock();
            let mut order = self.translate_cache_order.lock();
            cache.insert(key.clone(), result.clone());
            order.push(key);
            while cache.len() > 500 {
                if order.is_empty() {
                    break;
                }
                let old = order.remove(0);
                cache.remove(&old);
            }
        }

        tracing::info!(
            "[Cognitive] translate_and_expand: '{}' -> '{}' (translated={})",
            query,
            result,
            was_translated
        );
        Ok((result, was_translated))
    }
}

impl Drop for CognitiveEngine {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.api_key.zeroize();
    }
}

#[cfg(test)]
mod rerank_breaker_tests {
    use super::{parse_rerank_timeout, rerank_cooldown_secs, RerankBreaker};

    #[test]
    fn one_failure_does_not_cool_down_two_do() {
        let b = RerankBreaker::default();
        assert_eq!(b.remaining_secs(1_000), None);
        assert_eq!(b.record_failure(1_000), (1, 0));
        assert_eq!(b.remaining_secs(1_000), None);
        assert_eq!(b.record_failure(2_000), (2, 60));
        assert_eq!(b.remaining_secs(2_000), Some(60));
        assert_eq!(b.remaining_secs(61_999), Some(1));
        assert_eq!(b.remaining_secs(62_000), None);
    }

    #[test]
    fn cooldown_grows_and_caps_at_half_an_hour() {
        assert_eq!(
            (1..=6).map(rerank_cooldown_secs).collect::<Vec<_>>(),
            vec![0, 60, 300, 1800, 1800, 1800]
        );
        let b = RerankBreaker::default();
        for _ in 0..2 {
            b.record_failure(0);
        }
        assert_eq!(b.record_failure(0), (3, 300));
        assert_eq!(b.record_failure(0), (4, 1800));
        assert_eq!(b.record_failure(0), (5, 1800));
        // 冷却到期即放行
        assert_eq!(b.remaining_secs(1_799_999), Some(1));
        assert_eq!(b.remaining_secs(1_800_000), None);
    }

    #[test]
    fn success_resets_the_breaker() {
        let b = RerankBreaker::default();
        for _ in 0..4 {
            b.record_failure(0);
        }
        assert!(b.remaining_secs(1_000).is_some());
        assert_eq!(b.record_success(), 4);
        assert_eq!(b.remaining_secs(1_000), None);
        // 复位后重新从第一次失败数起
        assert_eq!(b.record_failure(5_000), (1, 0));
    }

    #[test]
    fn rerank_timeout_env_is_clamped() {
        assert_eq!(parse_rerank_timeout(None).as_millis(), 1500);
        assert_eq!(parse_rerank_timeout(Some(" 3000 ")).as_millis(), 3000);
        assert_eq!(parse_rerank_timeout(Some("soon")).as_millis(), 1500);
        assert_eq!(parse_rerank_timeout(Some("1")).as_millis(), 100);
        assert_eq!(parse_rerank_timeout(Some("999999")).as_millis(), 10_000);
    }
}
