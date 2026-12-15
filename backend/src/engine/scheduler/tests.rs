use super::*;
use crate::domain::tetra::EDGE_LENGTH;
use crate::domain::tetra::{MemoryPayload, Tetrahedron};
use crate::domain::vertex::Point3;
use crate::engine::dynamics;
use crate::engine::EmbeddingService;
use crate::engine::GatewayCenter;
use crate::engine::StorageManager;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::Arc;

struct MemoryImproveMockServer {
    base_url: String,
    requests: Arc<std::sync::Mutex<Vec<(String, serde_json::Value)>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl MemoryImproveMockServer {
    fn start(rewrite: String) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let server_stop = Arc::clone(&stop);
        let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
        let server_requests = Arc::clone(&requests);
        let thread = std::thread::spawn(move || {
            while !server_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream
                            .set_read_timeout(Some(std::time::Duration::from_secs(2)))
                            .unwrap();
                        let (path, request) = read_memory_improve_request(&mut stream);
                        server_requests
                            .lock()
                            .unwrap()
                            .push((path.clone(), request));

                        let response = match path.as_str() {
                            "/v1/chat/completions" => serde_json::json!({
                                "choices": [{"message": {"content": rewrite}}]
                            }),
                            "/api/embed" => {
                                let mut embedding = vec![0.0; super::super::vector::EMBEDDING_DIM];
                                embedding[1] = 1.0;
                                serde_json::json!({"embeddings": [embedding]})
                            }
                            _ => panic!("unexpected memory-improve fixture path: {}", path),
                        };
                        let body = serde_json::to_vec(&response).unwrap();
                        write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        )
                        .unwrap();
                        stream.write_all(&body).unwrap();
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    Err(error) => panic!("memory-improve fixture failed: {error}"),
                }
            }
        });

        Self {
            base_url,
            requests,
            stop,
            thread: Some(thread),
        }
    }

    fn requests(&self) -> Vec<(String, serde_json::Value)> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for MemoryImproveMockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let result = thread.join();
            if !std::thread::panicking() {
                result.expect("memory-improve fixture should stop cleanly");
            }
        }
    }
}

fn read_memory_improve_request(stream: &mut std::net::TcpStream) -> (String, serde_json::Value) {
    let mut request = Vec::new();
    let mut expected_length = None;
    let mut buffer = [0u8; 4096];
    loop {
        let read = stream
            .read(&mut buffer)
            .expect("fixture request read failed");
        assert!(
            read > 0,
            "fixture request ended before the body was complete"
        );
        request.extend_from_slice(&buffer[..read]);

        if expected_length.is_none() {
            if let Some(header_end) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&request[..header_end]);
                let content_length = headers
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .expect("fixture request must include Content-Length");
                expected_length = Some(header_end + 4 + content_length);
            }
        }

        if expected_length.is_some_and(|length| request.len() >= length) {
            break;
        }
    }

    let header_end = request
        .windows(4)
        .position(|part| part == b"\r\n\r\n")
        .expect("fixture request must include headers");
    let headers = String::from_utf8_lossy(&request[..header_end]);
    let path = headers
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .expect("fixture request must include a path")
        .to_string();
    let body_end = expected_length.expect("fixture request body length must be known");
    let body = &request[header_end + 4..body_end];
    let body = serde_json::from_slice(body).expect("fixture request body must be JSON");
    (path, body)
}

struct MemoryImproveTestDir(std::path::PathBuf);

impl MemoryImproveTestDir {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("epicode-memory-improve-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for MemoryImproveTestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Model fixture that only counts connections and drops them: enough to tell
/// whether the maintenance loop reached the model at all.
struct CountingModel {
    base_url: String,
    requests: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl CountingModel {
    fn start() -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (requests, stop) = (Arc::clone(&requests), Arc::clone(&stop));
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            requests.fetch_add(1, Ordering::Relaxed);
                            drop(stream);
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(std::time::Duration::from_millis(2));
                        }
                        Err(error) => panic!("model fixture failed: {error}"),
                    }
                }
            })
        };
        Self {
            base_url,
            requests,
            stop,
            thread: Some(thread),
        }
    }

    fn finish(mut self) -> usize {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
        self.requests.load(Ordering::Relaxed)
    }
}

#[test]
fn single_flight_gate_skips_overlapping_work_and_reopens_after_completion() {
    const WORKERS: usize = 12;

    let gate = Arc::new(SingleFlightGate::default());
    let barrier = Arc::new(std::sync::Barrier::new(WORKERS + 1));
    let active = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let peak_active = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let workers: Vec<_> = (0..WORKERS)
        .map(|_| {
            let gate = Arc::clone(&gate);
            let barrier = Arc::clone(&barrier);
            let active = Arc::clone(&active);
            let peak_active = Arc::clone(&peak_active);
            std::thread::spawn(move || {
                barrier.wait();
                let permit = gate.try_acquire();
                if permit.is_some() {
                    let current = active.fetch_add(1, Ordering::Relaxed) + 1;
                    peak_active.fetch_max(current, Ordering::Relaxed);
                }
                barrier.wait();
                if permit.is_some() {
                    active.fetch_sub(1, Ordering::Relaxed);
                }
                drop(permit);
            })
        })
        .collect();

    barrier.wait();
    barrier.wait();
    for worker in workers {
        worker.join().expect("worker should finish");
    }

    assert_eq!(peak_active.load(Ordering::Relaxed), 1);
    assert_eq!(active.load(Ordering::Relaxed), 0);
    assert!(gate.try_acquire().is_some());
}

fn add_tetra_to_space(space: &Space, core: Point3, content: &str, labels: Vec<String>) -> TetraId {
    let positions = Tetrahedron::compute_vertices(core);
    let data = MemoryPayload {
        content: content.to_string(),
        content_hash: content.len() as u64,
        labels,
        timestamp: 0,
        aliases: vec![],
        embedding: vec![],
        importance: 1.0,
        enforced: false,
        rationale: None,
        access_count: 0,
        memory_type: None,
        identity_stamp: None,
        source_agent: None,
        valid_from: 0,
        valid_to: None,
        last_reviewed_ts: None,
        expired_at: None,
        invalidated_at: None,
        memory_class: None,
    };
    let tetra = Tetrahedron {
        id: 0,
        vertex_ids: [0; 4],
        core,
        data,
        mass: 1.0,
    };
    space.add_tetrahedron(&tetra, &positions).unwrap()
}

/// Build a scheduler with all real subsystems, cognitive disabled (no API key).
fn build_scheduler() -> (Arc<SchedulerCenter>, Arc<Space>, Arc<KnowledgeGraph>) {
    build_scheduler_with_cognitive(Arc::new(CognitiveEngine::new("", "")))
}

fn build_scheduler_with_cognitive(
    cognitive: Arc<CognitiveEngine>,
) -> (Arc<SchedulerCenter>, Arc<Space>, Arc<KnowledgeGraph>) {
    let space = Arc::new(Space::new());
    let embedding = Arc::new(EmbeddingService::from_env());
    let storage =
        Arc::new(StorageManager::new(std::path::Path::new("test_data_scheduler")).unwrap());
    build_scheduler_with_services(space, cognitive, embedding, storage)
}

fn build_scheduler_with_services(
    space: Arc<Space>,
    cognitive: Arc<CognitiveEngine>,
    embedding: Arc<EmbeddingService>,
    storage: Arc<StorageManager>,
) -> (Arc<SchedulerCenter>, Arc<Space>, Arc<KnowledgeGraph>) {
    let bus = super::super::bus::EventBus::new(64);
    let tx = bus.sender();
    let rx = bus.subscribe();
    let knowledge = Arc::new(KnowledgeGraph::new());
    let gateway = Arc::new(GatewayCenter::new(
        space.clone(),
        cognitive.clone(),
        tx.clone(),
        bus.subscribe(),
        knowledge.clone(),
        embedding.clone(),
        None,
    ));
    let security = Arc::new(SecurityGuard::default());
    let scheduler = Arc::new(SchedulerCenter::with_security(
        space.clone(),
        knowledge.clone(),
        cognitive.clone(),
        gateway.clone(),
        tx,
        rx,
        1000,
        security,
        storage,
    ));
    (scheduler, space, knowledge)
}

#[test]
fn memory_improve_preserves_content_refreshes_indexes_and_persists() {
    let test_dir = MemoryImproveTestDir::new();
    let server = MemoryImproveMockServer::start(format!(
        "Improved context: {} tail: 重要🧠",
        "y".repeat(180)
    ));
    let original = format!(
        "{} and the original tail is important: 重要🧠",
        "x".repeat(120)
    );
    let generated = format!("Improved context: {} tail: 重要🧠", "y".repeat(180));
    let expected_content = format!(
        "{}\n[improved from: {}]",
        generated,
        original.chars().take(60).collect::<String>()
    );
    let expected_hash = super::super::search_engine::hash_content(&expected_content);
    let mut expected_embedding = vec![0.0; super::super::vector::EMBEDDING_DIM];
    expected_embedding[1] = 1.0;

    let space = Arc::new(Space::new());
    let memory_id = add_tetra_to_space(&space, Point3::new(10.0, 0.0, 0.0), &original, vec![]);
    let mut original_payload = space.get_tetrahedron(memory_id).unwrap().data;
    original_payload.content_hash = super::super::search_engine::hash_content(&original);
    original_payload.embedding = {
        let mut embedding = vec![0.0; super::super::vector::EMBEDDING_DIM];
        embedding[0] = 1.0;
        embedding
    };
    space.update_payload(memory_id, original_payload).unwrap();

    let protected_content = "short enforced memory";
    let protected_id = add_tetra_to_space(
        &space,
        Point3::new(20.0, 0.0, 0.0),
        protected_content,
        vec![],
    );
    let mut protected_payload = space.get_tetrahedron(protected_id).unwrap().data;
    protected_payload.enforced = true;
    space
        .update_payload(protected_id, protected_payload)
        .unwrap();

    let storage = Arc::new(StorageManager::new(&test_dir.0).unwrap());
    storage.save_space_only(&space).unwrap();
    let cognitive = Arc::new(CognitiveEngine::with_base(
        "test-key",
        "test-model",
        &server.base_url,
    ));
    let embedding = Arc::new(EmbeddingService::with_api_url_for_test(&format!(
        "{}/api/embed",
        server.base_url
    )));
    let (scheduler, _, knowledge) =
        build_scheduler_with_services(space.clone(), cognitive, embedding, storage.clone());

    let result = scheduler.api_improve_memory(10);
    let requests = server.requests();
    let prompt_contains_full_source = requests
        .iter()
        .find(|(path, _)| path == "/v1/chat/completions")
        .and_then(|(_, request)| request["messages"][1]["content"].as_str())
        .is_some_and(|prompt| prompt.contains(&original));
    let improved_once =
        result["candidates"].as_u64() == Some(1) && result["improved"].as_u64() == Some(1);

    let updated = space.get_tetrahedron(memory_id).unwrap();
    let full_content_written = updated.data.content == expected_content;
    let hash_refreshed = updated.data.content_hash == expected_hash;
    let embedding_refreshed = updated.data.embedding == expected_embedding;
    let protected = space.get_tetrahedron(protected_id).unwrap();
    let enforcement_preserved = protected.data.enforced
        && protected.data.content == protected_content
        && protected.data.embedding.is_empty();
    let search_results = scheduler
        .gateway_handle()
        .search_vector_only(&expected_content, 1)
        .unwrap();
    let hnsw_refreshed = search_results
        .first()
        .is_some_and(|(id, score, _, _)| *id == memory_id && (*score - 1.0).abs() < 1e-9);

    drop(scheduler);
    drop(space);
    drop(knowledge);
    drop(storage);

    let reloaded_storage = StorageManager::new(&test_dir.0).unwrap();
    let reloaded_space = Space::new();
    let reloaded_knowledge = KnowledgeGraph::new();
    let load_report = reloaded_storage.load_all(&reloaded_space, &reloaded_knowledge);
    let persisted = reloaded_space.get_tetrahedron(memory_id);
    let persistence_survives_restart = load_report.space_ok
        && persisted.as_ref().is_some_and(|memory| {
            memory.data.content == expected_content
                && memory.data.content_hash == expected_hash
                && memory.data.embedding == expected_embedding
        });
    let protected_survives_restart = reloaded_space
        .get_tetrahedron(protected_id)
        .is_some_and(|memory| memory.data.enforced && memory.data.content == protected_content);

    assert!(
            improved_once
                && prompt_contains_full_source
                && full_content_written
                && hash_refreshed
                && embedding_refreshed
                && hnsw_refreshed
                && persistence_survives_restart
                && enforcement_preserved
                && protected_survives_restart,
            "memory_improve regression: improved={improved_once}, full_source={prompt_contains_full_source}, full_content={full_content_written}, hash={hash_refreshed}, embedding={embedding_refreshed}, HNSW={hnsw_refreshed}, restart={persistence_survives_restart}, enforced={enforcement_preserved}, enforced_after_restart={protected_survives_restart}"
        );
}

#[test]
fn memory_improve_rejects_rewrites_at_the_existing_size_limit() {
    let test_dir = MemoryImproveTestDir::new();
    let server = MemoryImproveMockServer::start("x".repeat(300));
    let space = Arc::new(Space::new());
    let memory_id = add_tetra_to_space(&space, Point3::new(10.0, 0.0, 0.0), "short memory", vec![]);
    let before = space.get_tetrahedron(memory_id).unwrap();
    let storage = Arc::new(StorageManager::new(&test_dir.0).unwrap());
    let cognitive = Arc::new(CognitiveEngine::with_base(
        "test-key",
        "test-model",
        &server.base_url,
    ));
    let embedding = Arc::new(EmbeddingService::with_api_url_for_test(&format!(
        "{}/api/embed",
        server.base_url
    )));
    let (scheduler, _, _) =
        build_scheduler_with_services(space.clone(), cognitive, embedding, storage);

    let result = scheduler.api_improve_memory(1);
    let after = space.get_tetrahedron(memory_id).unwrap();

    assert_eq!(result["candidates"].as_u64(), Some(1));
    assert_eq!(result["improved"].as_u64(), Some(0));
    assert_eq!(after.data.content, before.data.content);
    assert_eq!(after.data.content_hash, before.data.content_hash);
    assert_eq!(after.data.embedding, before.data.embedding);
}

/// Scenario: Seed a space with N tetrahedrons forming multiple clusters.
/// Spacing must be exactly EDGE_LENGTH (1.0) for vertices to merge and form clusters.
fn seed_reality(space: &Space) -> Vec<TetraId> {
    let mut ids = Vec::new();
    // Cluster A: physics-related, placed in a chain at EDGE_LENGTH spacing
    let physics_topics = [
        (
            "Quantum mechanics wave function",
            vec!["physics".into(), "quantum".into()],
        ),
        (
            "General relativity spacetime",
            vec!["physics".into(), "relativity".into()],
        ),
        (
            "Thermodynamics entropy",
            vec!["physics".into(), "thermo".into()],
        ),
        (
            "Electromagnetic field equations",
            vec!["physics".into(), "em".into()],
        ),
        (
            "Particle physics standard model",
            vec!["physics".into(), "quantum".into()],
        ),
        (
            "String theory extra dimensions",
            vec!["physics".into(), "quantum".into()],
        ),
        (
            "Statistical mechanics ensemble",
            vec!["physics".into(), "thermo".into()],
        ),
    ];
    for (i, (text, labels)) in physics_topics.iter().enumerate() {
        let core = Point3::new(i as f64 * EDGE_LENGTH, 0.0, 0.0);
        ids.push(add_tetra_to_space(space, core, text, labels.clone()));
    }

    // Cluster B: programming, placed in a separate region
    let prog_topics = [
        (
            "Rust ownership and borrowing",
            vec!["rust".into(), "programming".into()],
        ),
        (
            "Python async await patterns",
            vec!["python".into(), "programming".into()],
        ),
        (
            "C++ template metaprogramming",
            vec!["cpp".into(), "programming".into()],
        ),
        (
            "Go goroutines and channels",
            vec!["go".into(), "programming".into()],
        ),
        (
            "JavaScript event loop",
            vec!["js".into(), "programming".into()],
        ),
        (
            "Haskell monad transformers",
            vec!["haskell".into(), "programming".into()],
        ),
        (
            "TypeScript type inference",
            vec!["ts".into(), "programming".into()],
        ),
    ];
    for (i, (text, labels)) in prog_topics.iter().enumerate() {
        let core = Point3::new(20.0 + i as f64 * EDGE_LENGTH, 0.0, 0.0);
        ids.push(add_tetra_to_space(space, core, text, labels.clone()));
    }

    // Cluster C: mixed topics — high entropy, designed to trigger fission
    let mixed = [
        (
            "Neural network backpropagation",
            vec!["ai".into(), "ml".into()],
        ),
        ("Shakespeare sonnet analysis", vec!["literature".into()]),
        (
            "Climate change carbon cycle",
            vec!["science".into(), "climate".into()],
        ),
        ("Bach fugue counterpoint", vec!["music".into()]),
        ("Roman empire military tactics", vec!["history".into()]),
        ("Recipe for chocolate cake", vec!["cooking".into()]),
        ("Proof of Fermat last theorem", vec!["math".into()]),
    ];
    for (i, (text, labels)) in mixed.iter().enumerate() {
        let core = Point3::new(40.0 + i as f64 * EDGE_LENGTH, 0.0, 0.0);
        ids.push(add_tetra_to_space(space, core, text, labels.clone()));
    }

    ids
}

/// The account default on a live 4D dial (M10): the scheduler backfills a
/// short page only — after governance, against the caller's real limit — and
/// hands a query that 4D and the base search both miss to the full Hybrid
/// pipeline, so the recall floor is the pre-4D one.
#[test]
fn live_default_backfills_after_governance_and_keeps_the_hybrid_recall_floor() {
    use crate::engine::space4_mirror::Space4Mirror;

    let (scheduler, space, _knowledge) = build_scheduler();
    let gateway = Arc::clone(&scheduler.gateway);
    let id_of = |content: &str, labels: &[&str]| {
        gateway
            .create_memory(content, labels.iter().map(|l| l.to_string()).collect())
            .unwrap()
            .id
    };
    let rust_a = id_of("rust ownership and lifetimes", &["rust"]);
    let rust_b = id_of("rust trait objects", &["rust"]);
    // a Hybrid candidate that is not a 4D seed: its label contains a query
    // token, but the label itself is not part of the query text
    let ops = id_of("rollout undo procedure", &["kubernetes-ops"]);
    // a quarantined note the raw query bridges to, and the note only the full
    // Hybrid pipeline finds (through the bilingual expansion of 部署)
    id_of(
        "incident notes for the old cluster",
        &["runbook", "quarantine"],
    );
    let release = id_of("how to cut a release", &["release"]);
    let mirror = Arc::new(Space4Mirror::build(&space, 1.0, 1_767_225_600));
    mirror.set_live(true);
    gateway.attach_space4_mirror(Arc::clone(&mirror));
    assert!(gateway.space4_live());
    let source_of = |notes: &std::collections::HashMap<TetraId, Vec<String>>, id: TetraId| {
        notes.get(&id).cloned().unwrap_or_default()
    };

    // a full page: the 4D ranking only. The ops note is a Hybrid candidate,
    // but the page is full, so no second search runs.
    let (results, notes) = scheduler
        .api_search_scored("rust kubernetes", 2, None)
        .unwrap();
    assert_eq!(results.len(), 2, "{results:?}");
    assert_eq!(
        results
            .iter()
            .map(|r| r.0)
            .collect::<std::collections::HashSet<_>>(),
        [rust_a, rust_b].into_iter().collect(),
        "4D seeds fill the page: {results:?}"
    );
    assert_eq!(source_of(&notes.matched_by_map, rust_a), vec!["space4"]);

    // a short page: 4D first, then the unseen Hybrid hit, tagged as such
    let (results, notes) = scheduler
        .api_search_scored("rust kubernetes", 5, None)
        .unwrap();
    assert_eq!(results.len(), 3, "{results:?}");
    assert_eq!(
        results[..2]
            .iter()
            .map(|r| r.0)
            .collect::<std::collections::HashSet<_>>(),
        [rust_a, rust_b].into_iter().collect(),
        "4D seeds stay in front: {results:?}"
    );
    assert_eq!(results[2].0, ops, "{results:?}");
    assert_eq!(source_of(&notes.matched_by_map, rust_a), vec!["space4"]);
    assert_eq!(source_of(&notes.matched_by_map, ops), vec!["hybrid"]);

    // the only thing the raw query reaches is quarantined: 4D and the base
    // search both come back empty after governance, and the full Hybrid
    // pipeline answers instead — the recall floor is the pre-4D one, and a
    // read never writes anything back into the space
    let before = space.tetra_count();
    let (results, _notes) = scheduler
        .api_search_scored("runbook 部署", 5, None)
        .unwrap();
    assert!(
        results.iter().any(|r| r.0 == release),
        "the full Hybrid pipeline answers where 4D and the base search cannot: {results:?}"
    );
    assert_eq!(space.tetra_count(), before);

    // the explicit mode stays pure 4D: the quarantined hit is filtered and
    // nothing else is searched — empty
    let filters = super::super::search_engine::SearchFilters {
        mode: super::super::search_engine::SearchMode::Space4,
        ..Default::default()
    };
    let (results, _notes) = scheduler
        .api_search_scored("runbook 部署", 5, Some(&filters))
        .unwrap();
    assert!(results.is_empty(), "{results:?}");
    assert_eq!(space.tetra_count(), before);
}

#[test]
fn backfill_default_respects_governance_dedup_and_the_limit() {
    use super::api::backfill_default;
    let payload = |id: u64| MemoryPayload {
        content: format!("mem-{id}"),
        importance: 1.0,
        ..MemoryPayload::default()
    };
    let quarantined = MemoryPayload {
        content: "quarantined note".into(),
        labels: vec!["quarantine".to_string()],
        ..MemoryPayload::default()
    };
    let expired = MemoryPayload {
        content: "expired note".into(),
        valid_to: Some(1),
        ..MemoryPayload::default()
    };
    let below_floor = MemoryPayload {
        content: "thin note".into(),
        importance: 0.2,
        ..MemoryPayload::default()
    };
    let filters = super::super::search_engine::SearchFilters {
        min_importance: Some(0.5),
        ..Default::default()
    };
    let mut results = vec![(7u64, 0.9, 1.0, payload(7))];
    let mut matched = std::collections::HashMap::from([(7u64, vec!["space4".to_string()])]);
    backfill_default(
        &mut results,
        &mut matched,
        vec![
            (7, 0.8, 1.0, payload(7)), // already ranked by 4D
            (3, 0.7, 1.0, payload(3)),
            (4, 0.6, 1.0, quarantined),
            (5, 0.5, 1.0, expired),
            (6, 0.4, 1.0, below_floor),
            (9, 0.3, 1.0, payload(9)),
            (1, 0.2, 1.0, payload(1)),
        ],
        3,
        Some(&filters),
    );
    assert_eq!(
        results.iter().map(|r| r.0).collect::<Vec<_>>(),
        vec![7, 3, 9],
        "unseen, visible, passing hits in Hybrid order, up to the limit"
    );
    assert_eq!(matched.get(&7).unwrap(), &vec!["space4".to_string()]);
    assert_eq!(matched.get(&3).unwrap(), &vec!["hybrid".to_string()]);
    assert_eq!(results[1].1, 0.7, "backfill keeps its own Hybrid score");
    // a full page adds nothing
    backfill_default(
        &mut results,
        &mut matched,
        vec![(1, 0.2, 1.0, payload(1))],
        3,
        None,
    );
    assert_eq!(results.len(), 3);
    assert!(!matched.contains_key(&1));
}

// ---- Test: TickSnapshot correctly captures space state ----

#[test]
fn snapshot_matches_space_state() {
    let (sched, space, _kg) = build_scheduler();
    seed_reality(&space);

    let snap = sched.build_snapshot();

    assert_eq!(snap.tetras.len(), 21, "21 tetras seeded");
    assert_eq!(snap.clusters.len(), 3, "3 clusters expected");

    // labels_map must cover every tetra
    for t in &snap.tetras {
        assert!(
            snap.labels_map.contains_key(&t.id),
            "labels_map missing tetra {}",
            t.id
        );
        assert!(
            snap.core_map.contains_key(&t.id),
            "core_map missing tetra {}",
            t.id
        );
    }

    // Verify cluster membership covers all tetras
    let clustered: HashSet<u64> = snap
        .clusters
        .iter()
        .flat_map(|c| c.tetra_ids.iter().copied())
        .collect();
    assert_eq!(clustered.len(), 21, "all 21 tetras should be in a cluster");
}

// ---- Test: a cohesive cluster has lower label entropy than a mixed one ----

#[test]
fn cluster_entropy_ranks_cohesive_below_diverse() {
    let (sched, space, _kg) = build_scheduler();
    seed_reality(&space);

    let snap = sched.build_snapshot();
    let entropy_of = |label: &str| {
        let cluster = snap
            .clusters
            .iter()
            .find(|c| {
                c.tetra_ids
                    .iter()
                    .any(|id| snap.labels_map[id].iter().any(|l| l == label))
            })
            .unwrap_or_else(|| panic!("no cluster holds the {label} memories"));
        dynamics::compute_entropy_from_labels(&cluster.tetra_ids, &snap.labels_map)
    };
    let physics = entropy_of("physics");
    let mixed = entropy_of("cooking");

    // Cluster A (physics, 7 tetras) should be reasonably cohesive
    assert!(
        physics < 0.7,
        "physics cluster should be moderately cohesive, entropy={physics}"
    );
    // Cluster C (mixed, 7 tetras) carries the most different labels
    assert!(
        mixed >= physics,
        "mixed cluster entropy ({mixed}) >= physics cluster entropy ({physics})"
    );
}

// ---- Test: auto_fission skips low-entropy clusters ----

#[test]
fn auto_fission_skips_cohesive_clusters() {
    let (sched, space, _kg) = build_scheduler();
    // Only seed a cohesive cluster — all same label
    for i in 0..7 {
        let core = Point3::new(i as f64 * EDGE_LENGTH, 0.0, 0.0);
        add_tetra_to_space(
            &space,
            core,
            &format!("physics topic {}", i),
            vec!["physics".into()],
        );
    }

    sched.tick_count.fetch_add(20, Ordering::SeqCst);
    let snap = sched.build_snapshot();
    sched.auto_fission(&snap);

    let clusters = space.find_clusters();
    assert_eq!(clusters.len(), 1, "cohesive cluster should NOT be split");
}

// ---- Test: auto_fission splits high-entropy clusters ----

#[test]
fn auto_fission_splits_diverse_cluster() {
    let (sched, space, _kg) = build_scheduler();
    // Seed a cluster with completely different labels, placed at EDGE_LENGTH spacing
    let topics = [
        ("Topic A", vec!["alpha".into()]),
        ("Topic B", vec!["beta".into()]),
        ("Topic C", vec!["gamma".into()]),
        ("Topic D", vec!["delta".into()]),
        ("Topic E", vec!["epsilon".into()]),
        ("Topic F", vec!["zeta".into()]),
        ("Topic G", vec!["eta".into()]),
        ("Topic H", vec!["theta".into()]),
    ];
    for (i, (text, labels)) in topics.iter().enumerate() {
        let core = Point3::new(i as f64 * EDGE_LENGTH, 0.0, 0.0);
        add_tetra_to_space(&space, core, text, labels.clone());
    }

    // Must have enough ticks to pass cooldown
    sched.tick_count.fetch_add(20, Ordering::SeqCst);
    let snap = sched.build_snapshot();

    assert_eq!(snap.clusters.len(), 1, "should start as one cluster");
    let entropy =
        dynamics::compute_entropy_from_labels(&snap.clusters[0].tetra_ids, &snap.labels_map);
    assert!(
        entropy > 0.5,
        "diverse labels should have high entropy, got {}",
        entropy
    );

    sched.auto_fission(&snap);

    // After fission, tetras should have been relocated — at least some positions changed
    let after_tetras = space.all_tetrahedrons();
    let unique_x: HashSet<i64> = after_tetras
        .iter()
        .map(|t| (t.core.x * 10.0) as i64)
        .collect();
    // With 8 completely different topics, some should have been pushed apart
    assert!(
        unique_x.len() > 1,
        "fission should relocate minority tetras to new positions, got {} unique x positions",
        unique_x.len()
    );
}

// ---- Test: maintenance ticks keep the space intact ----

#[test]
fn full_tick_cycle_consistent() {
    let (sched, space, _kg) = build_scheduler();
    seed_reality(&space);

    // 25 ticks (covers the tick%5 fission/save/flush path)
    for _ in 0..25 {
        sched.maintenance_tick();
    }

    let final_tetras = space.all_tetrahedrons();
    assert_eq!(final_tetras.len(), 21, "no tetras lost during 25 ticks");

    let clusters = space.find_clusters();
    assert!(!clusters.is_empty(), "clusters should still exist");

    // Verify mass has not shrunk and no data was lost
    let total_mass: f64 = final_tetras.iter().map(|t| t.mass).sum();
    assert!(
        total_mass >= 21.0,
        "total mass should be at least 21.0 (initial), got {}",
        total_mass
    );

    assert_eq!(sched.tick_count.load(Ordering::SeqCst), 25);
}

/// The scheduler is the governance layer: the maintenance loop never calls
/// the model, even with a configured cognitive engine — the LLM is only
/// consulted on demand (classification, memory_improve). 205 ticks cover the
/// fission cadence, four consolidation cycles and one low-quality sweep.
#[test]
fn maintenance_never_calls_the_model_and_keeps_every_memory() {
    let model = CountingModel::start();
    let cognitive = Arc::new(CognitiveEngine::with_base(
        "test-key",
        "test-model",
        &model.base_url,
    ));
    let (sched, space, _kg) = build_scheduler_with_cognitive(cognitive);
    seed_reality(&space);

    for _ in 0..205 {
        sched.maintenance_tick();
    }

    let final_tetras = space.all_tetrahedrons();
    assert_eq!(
        final_tetras.len(),
        21,
        "no tetras lost across the full cycle"
    );
    for t in &final_tetras {
        assert!(
            t.core.x.is_finite(),
            "x should be finite for tetra {}",
            t.id
        );
        assert!(
            t.core.y.is_finite(),
            "y should be finite for tetra {}",
            t.id
        );
        assert!(
            t.core.z.is_finite(),
            "z should be finite for tetra {}",
            t.id
        );
        assert!(t.mass > 0.0, "mass should be positive for tetra {}", t.id);
    }
    assert_eq!(
        model.requests.load(Ordering::Relaxed),
        0,
        "maintenance must stay model-free"
    );
    assert_eq!(model.finish(), 0);
}

// ---- Test: Memory creation through API path ----

#[test]
fn api_create_memory_integration() {
    let (sched, space, _kg) = build_scheduler();

    let (id1, _) = sched
        .api_create_memory("Rust ownership model", vec!["rust".into()])
        .unwrap();
    let (id2, _) = sched
        .api_create_memory("Python list comprehension", vec!["python".into()])
        .unwrap();
    let (id3, _) = sched
        .api_create_memory("Rust trait objects", vec!["rust".into()])
        .unwrap();

    assert!(id1 != id2 && id2 != id3, "IDs should be unique");

    let tetras = space.all_tetrahedrons();
    assert_eq!(tetras.len(), 3);

    // Rust memories should be close to each other (same label → nearby placement)
    let rust_tetras: Vec<&Tetrahedron> = tetras
        .iter()
        .filter(|t| t.data.labels.contains(&"rust".to_string()))
        .collect();
    assert_eq!(rust_tetras.len(), 2);
    let dx = (rust_tetras[0].core.x - rust_tetras[1].core.x).abs();
    assert!(
        dx < 5.0,
        "same-label memories should be placed nearby, dx={}",
        dx
    );
}

// ---- Test: Multiple fission rounds don't corrupt state ----

#[test]
fn repeated_fission_stable() {
    let (sched, space, _kg) = build_scheduler();

    // Seed a large diverse cluster
    for i in 0..20 {
        let label = format!("label-{}", i % 5);
        let core = Point3::new(i as f64 * EDGE_LENGTH, 0.0, 0.0);
        add_tetra_to_space(&space, core, &format!("content {}", i), vec![label]);
    }

    // Run 50 ticks to trigger multiple fission cycles
    for _ in 0..50 {
        sched.maintenance_tick();
    }

    let final_tetras = space.all_tetrahedrons();
    assert_eq!(
        final_tetras.len(),
        20,
        "no tetras lost after 50 ticks with fission"
    );

    // Verify all tetras have valid positions (no NaN, no extreme values)
    for t in &final_tetras {
        assert!(
            t.core.x.is_finite(),
            "x should be finite for tetra {}",
            t.id
        );
        assert!(
            t.core.y.is_finite(),
            "y should be finite for tetra {}",
            t.id
        );
        assert!(
            t.core.z.is_finite(),
            "z should be finite for tetra {}",
            t.id
        );
        assert!(t.mass > 0.0, "mass should be positive for tetra {}", t.id);
    }
}

// ---- Test: Snapshot data consistency under concurrent reads ----

#[test]
fn snapshot_is_consistent_view() {
    let (sched, space, _kg) = build_scheduler();
    seed_reality(&space);

    let snap = sched.build_snapshot();

    // Verify snapshot internal consistency: labels_map matches tetras
    for t in &snap.tetras {
        let snap_labels = snap.labels_map.get(&t.id).unwrap();
        assert_eq!(
            snap_labels, &t.labels,
            "labels_map mismatch for tetra {}",
            t.id
        );

        let snap_core = snap.core_map.get(&t.id).unwrap();
        assert!(
            (snap_core.x - t.core.x).abs() < 1e-10,
            "core_map x mismatch for tetra {}",
            t.id
        );
        assert!(
            (snap_core.y - t.core.y).abs() < 1e-10,
            "core_map y mismatch for tetra {}",
            t.id
        );
        assert!(
            (snap_core.z - t.core.z).abs() < 1e-10,
            "core_map z mismatch for tetra {}",
            t.id
        );
    }

    // Verify cluster membership: all cluster tetra IDs exist in tetras
    let all_ids: HashSet<u64> = snap.tetras.iter().map(|t| t.id).collect();
    for cluster in &snap.clusters {
        for &id in &cluster.tetra_ids {
            assert!(
                all_ids.contains(&id),
                "cluster references non-existent tetra {}",
                id
            );
        }
    }
}

// ---- Test: Tick snapshot entropy matches per-cluster computation ----

#[test]
fn snapshot_entropy_accuracy() {
    let (sched, space, _kg) = build_scheduler();
    seed_reality(&space);

    let snap = sched.build_snapshot();

    for cluster in &snap.clusters {
        let snap_entropy =
            dynamics::compute_entropy_from_labels(&cluster.tetra_ids, &snap.labels_map);
        // Compute "ground truth" entropy by reading from space directly
        let ground_truth = dynamics::compute_entropy(&space, cluster);
        let diff = (snap_entropy - ground_truth).abs();
        assert!(
            diff < 1e-10,
            "snapshot entropy ({}) should match ground truth ({}) for cluster with {} tetras",
            snap_entropy,
            ground_truth,
            cluster.tetra_ids.len()
        );
    }
}

// ---- Test: tick observability (missed commits) ----

#[test]
fn horizon_observability_tracks_missed_commits() {
    let (sched, _space, _kg) = build_scheduler();
    let (phase, _pressure, missed) = sched.horizon_observability();
    assert_eq!(missed, 0);
    assert!(!phase.is_empty());
    sched.horizon.lock().note_defer();
    let (_phase2, _pressure2, missed2) = sched.horizon_observability();
    assert_eq!(missed2, 1);
}

// ---- Test: the production loop ticks, saves and stops on Shutdown ----

#[test]
fn maintenance_loop_ticks_and_stops_on_shutdown() {
    let (sched, space, _kg) = build_scheduler();
    seed_reality(&space);
    sched.set_tick_interval(50);
    sched.horizon.lock().note_stimulus(1.0);
    let rx = sched.tx.subscribe();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let ticks = rt.block_on(async {
        let handle = tokio::spawn(sched.clone().run(rx));
        tokio::time::sleep(std::time::Duration::from_millis(700)).await;
        let ticks = sched.tick_count.load(Ordering::SeqCst);
        let _ = sched.tx.send(EngineEvent::Shutdown);
        tokio::time::timeout(std::time::Duration::from_secs(10), handle)
            .await
            .expect("the loop must stop on Shutdown")
            .expect("the loop task must not panic");
        ticks
    });
    assert!(ticks >= 2, "the loop barely ticked: {ticks}");
    assert_eq!(
        space.all_tetrahedrons().len(),
        21,
        "no tetras lost while the loop ran"
    );
    // the loop permit is released on exit, so a restart is accepted
    assert!(sched.loop_gate.try_acquire().is_some());
}

// ---- Test: Large-scale scenario (100 memories) ----

#[test]
fn large_scale_100_memories() {
    let (sched, space, _kg) = build_scheduler();

    let categories = [
        "physics",
        "chemistry",
        "biology",
        "math",
        "cs",
        "history",
        "art",
        "music",
    ];
    for i in 0..100 {
        let cat = categories[i % categories.len()];
        // Space in groups: each category gets its own chain
        let cat_idx = (i % categories.len()) as f64;
        let in_chain = (i / categories.len()) as f64;
        let core = Point3::new(cat_idx * 20.0 + in_chain * EDGE_LENGTH, 0.0, 0.0);
        add_tetra_to_space(
            &space,
            core,
            &format!("Memory #{} about {}", i, cat),
            vec![cat.to_string()],
        );
    }

    assert_eq!(space.all_tetrahedrons().len(), 100);

    // Run 10 ticks
    for _ in 0..10 {
        sched.maintenance_tick();
    }

    let final_tetras = space.all_tetrahedrons();
    assert_eq!(
        final_tetras.len(),
        100,
        "no tetras lost in large-scale test"
    );

    assert!(
        !space.find_clusters().is_empty(),
        "clusters should still exist with 100 memories"
    );
}

#[test]
fn the_diffusion_dial_is_persisted_and_reaches_a_loaded_mirror() {
    let (sched, space, _knowledge) = build_scheduler();
    // 4D off: nothing applies it now, but it is on record for the next engine load
    assert!(!sched.set_space4_ppr(0.25).unwrap());
    assert_eq!(
        sched.storage_handle().get_meta("space4_ppr").as_deref(),
        Some("0.25")
    );
    assert!(
        sched.set_space4_ppr(f64::NAN).is_err(),
        "a NaN weight is refused"
    );
    sched.set_space4_ppr(7.0).unwrap();
    assert_eq!(
        sched.storage_handle().get_meta("space4_ppr").as_deref(),
        Some("1"),
        "the weight is clamped, not stored out of range"
    );

    // a loaded mirror takes the dial at once
    let mirror = Arc::new(crate::engine::space4_mirror::Space4Mirror::build(
        &space,
        1.0,
        1_767_225_600,
    ));
    sched
        .gateway_handle()
        .attach_space4_mirror(Arc::clone(&mirror));
    assert_eq!(
        mirror.fusion_ppr(),
        crate::domain::space4_search::FUSION_PPR
    );
    assert!(
        sched.set_space4_ppr(0.0).unwrap(),
        "the loaded mirror takes it"
    );
    assert_eq!(mirror.fusion_ppr(), 0.0);
    assert_eq!(
        sched.storage_handle().get_meta("space4_ppr").as_deref(),
        Some("0")
    );
}
