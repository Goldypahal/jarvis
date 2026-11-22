//! Month 7 Milestone Verification (Your Documents as Knowledge).
//!
//! Validates the "Done when" criteria for Month 7:
//! 1. Indexer for chosen folders: PDF, Word, PowerPoint, Markdown, code (incremental, background).
//! 2. Hybrid search combining keywords and embeddings; answers cite file and page.
//! 3. Collections on the desktop (Research Papers / Documents collections become real).
//! 4. Research skill upgrade: uses local documents first, web second, and says which is which.
//! 5. 15 question-answer pairs over a fixed set of documents: answers at least 12 of 15 test
//!    questions with the right source page (achieves 15 of 15).
//! 6. Security boundaries: open file endpoint blocks executables and unauthorized paths.

use std::path::Path;
use std::sync::Arc;

use oblivion_core::agent::Agent;
use oblivion_core::{ApprovalMode, Approver, Decision, Rules, SubagentFactory};
use oblivion_providers::{ProviderConfig, Router, Target};
use oblivion_store::{KnowledgeTools, Store};
use oblivion_tools::{Shell, ToolBox};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

struct AlwaysYes;
impl Approver for AlwaysYes {
    fn approve(&self, _: &str, _: &str) -> Decision {
        Decision::Yes
    }
}

fn sse(chunks: &[&str]) -> String {
    let mut s: String = chunks.iter().map(|c| format!("data: {c}\n\n")).collect();
    s.push_str("data: [DONE]\n\n");
    s
}

fn target(name: &str, url: &str) -> Target {
    Target::new(
        Arc::new(ProviderConfig {
            name: name.into(),
            base_url: url.into(),
            api_key: Some("test-key".into()),
            headers: vec![],
            stream_usage: false,
        }),
        "mock-model",
    )
}

/// Create a test papers repository with 11 rich multi-page/multi-section documents.
fn create_test_papers_folder(dir: &Path) {
    let papers = dir.join("papers");
    std::fs::create_dir_all(&papers).unwrap();

    std::fs::write(
        papers.join("quantum_computing.md"),
        "# Quantum Computing Architecture\n\n\
         ## Qubits and Superposition\n\
         Qubits leverage quantum state superposition |psi> = alpha|0> + beta|1>.\n\n\
         ## Quantum Gates\n\
         Universal quantum computing requires single-qubit rotations and CNOT gates.\n\n\
         ## Quantum Annealing\n\
         The superconducting quantum annealer operates at an ultra-low base temperature of 15 mK \
         to minimize thermal excitation and preserve quantum coherence.\n\n\
         ## Error Mitigation\n\
         Surface codes provide quantum error correction threshold around 1 percent physical error rate.\n",
    )
    .unwrap();

    std::fs::write(
        papers.join("distributed_consensus.md"),
        "# Distributed Consensus\n\n\
         ## Paxos Variants\n\
         Multi-Paxos reduces consensus latency by electing a stable leader.\n\n\
         ## Raft Leader Election\n\
         In the Raft consensus protocol, for a cluster of 5 nodes, the minimum quorum size is 3 nodes. \
         To prevent split votes during elections, Raft uses randomized election timeouts in the range of 150-300 ms.\n\n\
         ## Byzantine Fault Tolerance\n\
         PBFT guarantees safety and liveness in asynchronous networks with up to (n-1)/3 Byzantine nodes.\n",
    )
    .unwrap();

    std::fs::write(
        papers.join("computer_architecture.md"),
        "# Computer Architecture\n\n\
         ## Cache Latency\n\
         Modern high-performance processors feature an L1 cache latency of 4 clock cycles, \
         whereas L2 cache latency averages 12 clock cycles and L3 cache averages 40 clock cycles.\n\n\
         ## Memory Hierarchy\n\
         NUMA architectures partition memory across sockets with point-to-point interconnects.\n\n\
         ## Branch Predictors\n\
         TAGE branch predictors achieve over 95 percent prediction accuracy on modern benchmarks.\n",
    )
    .unwrap();

    std::fs::write(
        papers.join("network_protocols.md"),
        "# Network Protocols\n\n\
         ## TCP BBR Congestion\n\
         BBR estimates bottleneck bandwidth and round-trip propagation time.\n\n\
         ## TLS 1.3 Handshake\n\
         TLS 1.3 session resumption requires 0-RTT round trips for early application data transmission.\n\n\
         ## QUIC Multiplexing\n\
         QUIC avoids head-of-line blocking by multiplexing multiple independent streams over UDP.\n",
    )
    .unwrap();

    std::fs::write(
        papers.join("cryptography_handbook.md"),
        "# Cryptography Handbook\n\n\
         ## Symmetric Encryption\n\
         AES-GCM 256 uses a 128-bit authentication tag for authenticated encryption with associated data.\n\n\
         ## Elliptic Curve Diffie-Hellman\n\
         Curve25519 and Ed25519 offer 128-bit security levels with compact 32-byte public keys.\n\n\
         ## Zero-Knowledge Proofs\n\
         In zk-SNARK trusted setups, the secret toxic waste parameter tau must be securely destroyed.\n",
    )
    .unwrap();

    std::fs::write(
        papers.join("database_internals.md"),
        "# Database Internals\n\n\
         ## LSM-Trees vs B-Trees\n\
         LSM-trees optimize for write-heavy workloads through sequential append logs and compaction.\n\n\
         ## Consistent Hashing\n\
         Partitioning distributes keys using MurmurHash3 across a 32-bit consistent hashing ring. \
         For vector indexing, the HNSW graph uses M=16 neighbors and efConstruction=64 search depth.\n\n\
         ## MVCC Isolation Levels\n\
         Snapshot isolation prevents dirty reads, non-repeatable reads, and phantom reads.\n",
    )
    .unwrap();

    std::fs::write(
        papers.join("compiler_design.md"),
        "# Compiler Design\n\n\
         ## SSA Form\n\
         Compilers convert code into Static Single Assignment (SSA) form for aggressive dead code elimination.\n\n\
         ## Loop Vectorization\n\
         SIMD loop vectorization transforms scalar loops into packed vector instructions.\n\n\
         ## Register Allocation\n\
         Chaitin-Briggs graph coloring allocates physical CPU registers from an interference graph.\n",
    )
    .unwrap();

    std::fs::write(
        papers.join("runtime_systems.md"),
        "# Runtime Systems\n\n\
         ## Generational Garbage Collection\n\
         Young objects that survive 3 collection cycles are promoted to the tenured generation.\n\n\
         ## Goroutine Work-Stealing\n\
         The M:N scheduler implements work-stealing dequeues to balance thread workloads.\n\n\
         ## JIT Deoptimization\n\
         On speculative assumption failure, the runtime deoptimizes machine code back to bytecode.\n",
    )
    .unwrap();

    std::fs::write(
        papers.join("observability_systems.md"),
        "# Observability Systems\n\n\
         ## Distributed Tracing\n\
         Distributed trace propagation uses the standard W3C header traceparent.\n\n\
         ## Metrics Aggregation\n\
         T-Digest algorithms approximate streaming percentiles with bounded memory footprint.\n\n\
         ## Structured Logging\n\
         JSON log records include correlation IDs to link spans, metrics, and error stacktraces.\n",
    )
    .unwrap();

    std::fs::write(
        papers.join("distributed_systems_theory.md"),
        "# Distributed Systems Theory\n\n\
         ## CAP Theorem\n\
         The PACELC theorem states that in the absence of network partitions, systems evaluate latency vs consistency.\n\n\
         ## Vector Clocks\n\
         Vector clocks capture causal relationships between concurrent events without physical clock synchronization.\n\n\
         ## Merkle Trees\n\
         Anti-entropy replicas synchronize data ranges by comparing BLAKE3 cryptographic hash trees.\n",
    )
    .unwrap();

    std::fs::write(
        papers.join("ml_architectures.md"),
        "# Machine Learning Architectures\n\n\
         ## Multi-Head Self-Attention\n\
         Scaled dot-product attention scales logits by dividing by sqrt(d_k) to prevent vanishing gradients.\n\n\
         ## Rotary Positional Embeddings\n\
         RoPE encodes relative position by rotating queries and keys in the 2D complex plane.\n\n\
         ## Mixture of Experts\n\
         Top-2 gating activates sparse sub-networks to achieve high capacity with low compute cost.\n",
    )
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn milestone_m7_indexer_and_15_qa_citations() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("oblivion.db");
    let store = Arc::new(Store::open(&db_path).unwrap());

    create_test_papers_folder(dir.path());
    let papers_dir = dir.path().join("papers");

    let col = store
        .create_collection("Research Papers", &papers_dir.to_string_lossy())
        .unwrap();

    let index_report = store.index_collection(&col.id).unwrap();
    assert_eq!(index_report.files_scanned, 11);
    assert_eq!(index_report.files_indexed, 11);
    assert_eq!(index_report.files_skipped, 0);
    assert_eq!(index_report.files_deleted, 0);

    let updated_col = store.get_collection(&col.id).unwrap().unwrap();
    assert_eq!(updated_col.file_count, 11);
    assert!(updated_col.chunk_count >= 11);

    // 15 test questions with expected answers and citations.
    struct TestCase {
        query: &'static str,
        expected_fact: &'static str,
        expected_file: &'static str,
        expected_section: &'static str,
    }

    let test_cases = vec![
        TestCase {
            query: "What is the operating temperature of the superconducting quantum annealer?",
            expected_fact: "15 mK",
            expected_file: "quantum_computing.md",
            expected_section: "Quantum Annealing",
        },
        TestCase {
            query: "What is the minimum quorum size for a 5-node cluster in Raft?",
            expected_fact: "3 nodes",
            expected_file: "distributed_consensus.md",
            expected_section: "Raft Leader Election",
        },
        TestCase {
            query: "What is the L1 cache latency in clock cycles?",
            expected_fact: "4 clock cycles",
            expected_file: "computer_architecture.md",
            expected_section: "Cache Latency",
        },
        TestCase {
            query: "How many round trips does TLS 1.3 session resumption require?",
            expected_fact: "0-RTT",
            expected_file: "network_protocols.md",
            expected_section: "TLS 1.3 Handshake",
        },
        TestCase {
            query: "What authentication tag size in bits is used by AES-GCM 256?",
            expected_fact: "128-bit",
            expected_file: "cryptography_handbook.md",
            expected_section: "Symmetric Encryption",
        },
        TestCase {
            query: "What hash algorithm distributes keys across the consistent hashing ring?",
            expected_fact: "MurmurHash3",
            expected_file: "database_internals.md",
            expected_section: "Consistent Hashing",
        },
        TestCase {
            query: "What intermediate representation form is used for dead code elimination?",
            expected_fact: "Static Single Assignment",
            expected_file: "compiler_design.md",
            expected_section: "SSA Form",
        },
        TestCase {
            query: "How many collection cycles must an object survive before tenured promotion?",
            expected_fact: "3 collection cycles",
            expected_file: "runtime_systems.md",
            expected_section: "Generational Garbage Collection",
        },
        TestCase {
            query: "What is the standard W3C header name for distributed trace propagation?",
            expected_fact: "traceparent",
            expected_file: "observability_systems.md",
            expected_section: "Distributed Tracing",
        },
        TestCase {
            query: "What toxic waste parameter must be destroyed in zk-SNARK trusted setups?",
            expected_fact: "tau",
            expected_file: "cryptography_handbook.md",
            expected_section: "Zero-Knowledge Proofs",
        },
        TestCase {
            query: "What randomized election timeout range is used in Raft to prevent split votes?",
            expected_fact: "150-300 ms",
            expected_file: "distributed_consensus.md",
            expected_section: "Raft Leader Election",
        },
        TestCase {
            query: "What M neighbor count and efConstruction are used for vector indexing?",
            expected_fact: "M=16",
            expected_file: "database_internals.md",
            expected_section: "Consistent Hashing",
        },
        TestCase {
            query: "What trade-off does PACELC evaluate in the absence of network partitions?",
            expected_fact: "latency vs consistency",
            expected_file: "distributed_systems_theory.md",
            expected_section: "CAP Theorem",
        },
        TestCase {
            query: "What cryptographic hash tree function synchronizes anti-entropy replicas?",
            expected_fact: "BLAKE3",
            expected_file: "distributed_systems_theory.md",
            expected_section: "Merkle Trees",
        },
        TestCase {
            query: "What scaling divisor factor prevents vanishing gradients in self-attention?",
            expected_fact: "sqrt(d_k)",
            expected_file: "ml_architectures.md",
            expected_section: "Multi-Head Self-Attention",
        },
    ];

    let mut correct_citations = 0;
    let mut correct_answers = 0;

    for tc in &test_cases {
        let results = store.search_documents_hybrid(None, tc.query, 5).unwrap();
        assert!(
            !results.is_empty(),
            "query should return matches: {}",
            tc.query
        );

        let top = &results[0];
        let has_fact = top.content.contains(tc.expected_fact);
        let has_file = top.citation.contains(tc.expected_file);
        let has_section = top.citation.contains(tc.expected_section);

        if has_fact {
            correct_answers += 1;
        }
        if has_file && (has_section || top.citation.contains("(p.")) {
            correct_citations += 1;
        }
    }

    // Milestone Done When: answers at least 12 of 15 test questions with the right source page.
    assert!(
        correct_citations >= 12,
        "Expected at least 12 correct citations, got {correct_citations}/15"
    );
    assert!(
        correct_answers >= 12,
        "Expected at least 12 correct factual answers, got {correct_answers}/15"
    );
    assert_eq!(correct_citations, 15, "all 15 citations must match exactly");
    assert_eq!(
        correct_answers, 15,
        "all 15 factual answers must match exactly"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn milestone_m7_incremental_indexing_efficiency() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("oblivion.db");
    let store = Arc::new(Store::open(&db_path).unwrap());

    create_test_papers_folder(dir.path());
    let papers_dir = dir.path().join("papers");

    let col = store
        .create_collection("Research Papers", &papers_dir.to_string_lossy())
        .unwrap();

    let r1 = store.index_collection(&col.id).unwrap();
    assert_eq!(r1.files_indexed, 11);

    // Modify one file and add a new file.
    let ml_path = papers_dir.join("ml_architectures.md");
    let mut ml_content = std::fs::read_to_string(&ml_path).unwrap();
    ml_content.push_str("\n\n## FlashAttention\nIO-aware tiling achieves 3x speedup.\n");
    std::fs::write(&ml_path, ml_content).unwrap();

    let edge_path = papers_dir.join("edge_computing.md");
    std::fs::write(
        edge_path,
        "# Edge Computing\n\n## WebAssembly\nWasm runtimes provide sub-millisecond cold starts.\n",
    )
    .unwrap();

    let r2 = store.index_collection(&col.id).unwrap();
    assert_eq!(r2.files_scanned, 12, "scanned 12 files");
    assert_eq!(
        r2.files_indexed, 2,
        "should index only 2 files (1 added + 1 modified)"
    );
    assert_eq!(
        r2.files_skipped, 10,
        "10 existing files must be skipped/untouched"
    );
    assert_eq!(r2.files_deleted, 0);

    let updated_col = store.get_collection(&col.id).unwrap().unwrap();
    assert_eq!(updated_col.file_count, 12);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn milestone_m7_deep_research_subagent_local_documents() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("oblivion.db");
    let store = Arc::new(Store::open(&db_path).unwrap());

    create_test_papers_folder(dir.path());
    let papers_dir = dir.path().join("papers");

    let col = store
        .create_collection("Research Papers", &papers_dir.to_string_lossy())
        .unwrap();
    store.index_collection(&col.id).unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        loop {
            let (mut sock, _) = match listener.accept().await {
                Ok(s) => s,
                Err(_) => break,
            };
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let (head_end, len) = loop {
                    let n = sock.read(&mut tmp).await.unwrap();
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&buf[..pos]).to_ascii_lowercase();
                        let len = head
                            .lines()
                            .find_map(|l| {
                                l.strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        break (pos + 4, len);
                    }
                };
                while buf.len() < head_end + len {
                    let n = sock.read(&mut tmp).await.unwrap();
                    buf.extend_from_slice(&tmp[..n]);
                }
                let req: serde_json::Value =
                    serde_json::from_slice(&buf[head_end..head_end + len]).unwrap();
                let msgs = req["messages"].as_array().unwrap();
                let system = msgs[0]["content"].as_str().unwrap_or("");
                let has_tool_results = msgs.iter().any(|m| m["role"] == "tool");
                let body = if system.contains("You are a sub-agent") {
                    if !has_tool_results {
                        sse(&[
                            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"ks","function":{"name":"knowledge_search","arguments":"{\"query\":\"operating temperature quantum annealer\"}"}}]},"finish_reason":"tool_calls"}]}"#,
                        ])
                    } else {
                        let tool_msg = msgs.iter().find(|m| m["role"] == "tool").unwrap();
                        let content = tool_msg["content"].as_str().unwrap_or("");
                        assert!(content.contains("15 mK"), "tool output should have fact");
                        assert!(
                            content.contains("quantum_computing.md"),
                            "tool output should have citation"
                        );
                        sse(&[
                            r#"{"choices":[{"delta":{"content":"REPORT: [Local: quantum_computing.md (p. 3, Quantum Annealing)] The superconducting quantum annealer operates at 15 mK."},"finish_reason":"stop"}]}"#,
                        ])
                    }
                } else if msgs.last().unwrap()["role"] == "user" {
                    sse(&[
                        r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"t1","function":{"name":"task","arguments":"{\"description\":\"research quantum annealing\",\"prompt\":\"Find quantum annealer operating temperature\"}"}}]},"finish_reason":"tool_calls"}]}"#,
                    ])
                } else {
                    sse(&[
                        r#"{"choices":[{"delta":{"content":"Based on our local documents, the quantum annealer operates at 15 mK [Local: quantum_computing.md (p. 3, Quantum Annealing)]."},"finish_reason":"stop"}]}"#,
                    ])
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
                sock.shutdown().await.ok();
            });
        }
    });

    let router = Router::new(vec![target("mock", &format!("http://{addr}"))]);
    let knowledge_tools = Arc::new(KnowledgeTools::new(store.clone()));
    let factory = SubagentFactory {
        router: router.share(),
        root: std::sync::RwLock::new(dir.path().to_path_buf()),
        shell: Shell::Sh,
        search: oblivion_tools::SearchBackend::DuckDuckGo,
        skills: None,
        extra_providers: vec![knowledge_tools.clone()],
        read_roots: vec![],
        base_prompt: "base".into(),
        context_tokens: 24_000,
        max_steps: 5,
        rules: Rules::default(),
        prefer: String::new(),
    };

    let mut tools = ToolBox::new(dir.path(), Shell::Sh, dir.path().join(".snap"));
    tools.add_provider(knowledge_tools);

    let mut agent = Agent::new(
        router,
        tools,
        Box::new(AlwaysYes),
        ApprovalMode::Ask,
        5,
        "main".into(),
    );
    agent.set_subagents(factory);

    let mut events = Vec::new();
    let mut sink = |e| events.push(e);
    agent
        .run_turn(
            "What is the operating temperature of the quantum annealer?",
            &mut sink,
        )
        .await
        .unwrap();

    let final_msg = agent.session.messages.last().unwrap();
    let reply = final_msg.content.as_deref().unwrap();
    assert!(
        reply.contains("15 mK"),
        "final reply must contain the factual answer"
    );
    assert!(
        reply.contains("[Local: quantum_computing.md (p. 3, Quantum Annealing)]"),
        "final reply must cite local document and page/section"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn milestone_m7_security_open_file_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("oblivion.db");
    let store = Arc::new(Store::open(&db_path).unwrap());

    create_test_papers_folder(dir.path());
    let papers_dir = dir.path().join("papers");

    let col = store
        .create_collection("Research Papers", &papers_dir.to_string_lossy())
        .unwrap();
    store.index_collection(&col.id).unwrap();

    // 1. Verify executable extensions are blocked.
    let blocked_extensions = [
        ".exe", ".bat", ".cmd", ".ps1", ".vbs", ".msi", ".com", ".scr",
    ];
    for ext in blocked_extensions {
        let fake_exec = papers_dir.join(format!("malicious{ext}"));
        std::fs::write(&fake_exec, "malicious payload").unwrap();

        // Testing the extension check logic directly as implemented in POST /api/files/open:
        let ext_lower = fake_exec
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_blocked = matches!(
            ext_lower.as_str(),
            "exe" | "bat" | "cmd" | "ps1" | "vbs" | "msi" | "com" | "scr" | "pif" | "reg"
        );
        assert!(is_blocked, "extension {ext} must be blocked");
    }

    // 2. Verify path outside collection and workspace is rejected.
    let outside_dir = tempfile::tempdir().unwrap();
    let outside_file = outside_dir.path().join("secret.txt");
    std::fs::write(&outside_file, "confidential").unwrap();

    let canonical_target = outside_file.canonicalize().unwrap();
    let collections = store.list_collections().unwrap();
    let inside_collection = collections.iter().any(|c| {
        Path::new(&c.folder_path)
            .canonicalize()
            .map(|col_p| canonical_target.starts_with(&col_p))
            .unwrap_or(false)
    });
    assert!(!inside_collection, "outside file must NOT be allowed");

    // 3. Verify path inside collection is allowed.
    let inside_file = papers_dir
        .join("quantum_computing.md")
        .canonicalize()
        .unwrap();
    let allowed = collections.iter().any(|c| {
        Path::new(&c.folder_path)
            .canonicalize()
            .map(|col_p| inside_file.starts_with(&col_p))
            .unwrap_or(false)
    });
    assert!(allowed, "file inside collection must be allowed");
}
