//! Ordered fallback across (provider, model) targets (SRS 3.4).
//!
//! Free tiers run out or fail often, so a request walks the target list until
//! one answers. A target is skipped when it is cooling down after an error,
//! when the request is bigger than its free-tier limit, or when it has used
//! its daily request allowance (tracked by an optional [`UsageLedger`]).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::client::{Client, ProviderConfig, ProviderError, StreamEvent};
use crate::types::{estimate_tokens, Completion, Message, ToolSpec, Usage};

/// Capability metadata declared per model target (`FR-045`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCapabilities {
    pub tool_calling: bool,
    pub streaming: bool,
    pub vision: bool,
    pub structured_output: bool,
    pub context_tokens: u32,
}

impl Default for ProviderCapabilities {
    fn default() -> Self {
        Self {
            tool_calling: true,
            streaming: true,
            vision: false,
            structured_output: true,
            context_tokens: 16_384,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Target {
    pub provider: Arc<ProviderConfig>,
    pub model: String,
    /// Largest request (in estimated tokens) this model accepts on its free tier.
    pub max_input_tokens: Option<u32>,
    /// Free-tier requests per day; the target is skipped once it is used up.
    pub requests_per_day: Option<u32>,
    /// Date limits were last verified (YYYY-MM-DD).
    pub checked: Option<String>,
    /// Declared capability metadata for capability-aware routing (`FR-045`).
    pub capabilities: ProviderCapabilities,
}

impl Target {
    pub fn new(provider: Arc<ProviderConfig>, model: impl Into<String>) -> Self {
        let model_str: String = model.into();
        let lower = model_str.to_ascii_lowercase();
        let vision = lower.contains("vision")
            || lower.contains("llava")
            || lower.contains("gemini")
            || lower.contains("gpt-4o");
        Self {
            provider,
            model: model_str,
            max_input_tokens: None,
            requests_per_day: None,
            checked: None,
            capabilities: ProviderCapabilities {
                vision,
                ..Default::default()
            },
        }
    }

    pub fn label(&self) -> String {
        format!("{}/{}", self.provider.name, self.model)
    }

    /// True if this target runs on a local model daemon (Ollama / localhost / 127.0.0.1).
    pub fn is_local(&self) -> bool {
        let name = self.provider.name.to_ascii_lowercase();
        let url = self.provider.base_url.to_ascii_lowercase();
        name == "ollama"
            || name == "local"
            || url.contains("localhost")
            || url.contains("127.0.0.1")
            || url.contains("[::1]")
    }
}

/// Persistent record of how many requests each target made today.
pub trait UsageLedger: Send + Sync {
    fn requests_today(&self, label: &str) -> u64;
    fn record(&self, label: &str, usage: Option<&Usage>);
}

#[derive(Debug, thiserror::Error)]
#[error("every model failed:\n{}", .0.join("\n"))]
pub struct AllFailed(pub Vec<String>);

/// Circuit-breaker state for a provider target (`FR-047`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CircuitState {
    Closed,
    Open,
    HalfOpen,
}

/// Structured trace entry explaining why a target was selected or skipped (`FR-051`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutingTraceEntry {
    pub target: String,
    pub outcome: String,
    pub reason: String,
}

/// Snapshot returned by [`Router::probe_health`] (`FR-047`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderHealthProbe {
    pub label: String,
    pub circuit: CircuitState,
    pub consecutive_failures: u32,
    pub cooling_down: bool,
}

/// One row of `/models` output.
#[derive(Debug, Clone)]
pub struct TargetStatus {
    pub label: String,
    pub cooldown: Option<Duration>,
    pub used_today: Option<u64>,
    pub requests_per_day: Option<u32>,
    pub max_input_tokens: Option<u32>,
    pub checked: Option<String>,
}

/// Cooldowns, circuit breakers, cost spend, and routing traces shared by [`Router::share`].
#[derive(Default)]
struct Health {
    cooldown_until: HashMap<String, Instant>,
    /// Targets whose current cooldown came from a rate limit (worth waiting for).
    rate_limited: HashMap<String, Instant>,
    consecutive_failures: HashMap<String, u32>,
    circuit_open_until: HashMap<String, Instant>,
    spent_usd: f64,
    last_trace: Vec<RoutingTraceEntry>,
}

pub struct Router {
    client: Client,
    targets: Vec<Target>,
    health: Arc<Mutex<Health>>,
    default_cooldown: Duration,
    /// Longest single wait when every model is rate-limited; longer waits fail the request.
    max_wait: Duration,
    ledger: Option<Arc<dyn UsageLedger>>,
    circuit_failure_threshold: u32,
    circuit_open_duration: Duration,
    cost_cap_usd: Option<f64>,
}

impl Router {
    pub fn new(targets: Vec<Target>) -> Self {
        Self {
            client: Client::new(),
            targets,
            health: Arc::new(Mutex::new(Health::default())),
            default_cooldown: Duration::from_secs(60),
            max_wait: Duration::from_secs(65),
            ledger: None,
            circuit_failure_threshold: 3,
            circuit_open_duration: Duration::from_secs(60),
            cost_cap_usd: None,
        }
    }

    pub fn with_circuit_breaker(mut self, failure_threshold: u32, open_duration: Duration) -> Self {
        self.circuit_failure_threshold = failure_threshold.max(1);
        self.circuit_open_duration = open_duration;
        self
    }

    pub fn with_cost_cap(mut self, max_cost_usd: f64) -> Self {
        self.cost_cap_usd = Some(max_cost_usd.max(0.0));
        self
    }

    pub fn record_spend(&self, usd: f64) {
        self.health.lock().unwrap().spent_usd += usd.max(0.0);
    }

    pub fn clear_cooldown(&self, label: &str) {
        let mut h = self.health.lock().unwrap();
        h.cooldown_until.remove(label);
        h.rate_limited.remove(label);
    }

    pub fn circuit_state(&self, label: &str) -> CircuitState {
        let h = self.health.lock().unwrap();
        if let Some(until) = h.circuit_open_until.get(label) {
            if *until > Instant::now() {
                CircuitState::Open
            } else {
                CircuitState::HalfOpen
            }
        } else {
            CircuitState::Closed
        }
    }

    pub fn last_routing_trace(&self) -> Vec<RoutingTraceEntry> {
        self.health.lock().unwrap().last_trace.clone()
    }

    pub fn probe_health(&self) -> Vec<ProviderHealthProbe> {
        let now = Instant::now();
        let h = self.health.lock().unwrap();
        self.targets
            .iter()
            .map(|t| {
                let label = t.label();
                let circuit = match h.circuit_open_until.get(&label) {
                    Some(until) if *until > now => CircuitState::Open,
                    Some(_) => CircuitState::HalfOpen,
                    None => CircuitState::Closed,
                };
                let cooling_down = h
                    .cooldown_until
                    .get(&label)
                    .map(|u| *u > now)
                    .unwrap_or(false);
                ProviderHealthProbe {
                    consecutive_failures: *h.consecutive_failures.get(&label).unwrap_or(&0),
                    circuit,
                    cooling_down,
                    label,
                }
            })
            .collect()
    }

    pub fn with_max_wait(mut self, d: Duration) -> Self {
        self.max_wait = d;
        self
    }

    pub fn with_ledger(mut self, ledger: Arc<dyn UsageLedger>) -> Self {
        self.ledger = Some(ledger);
        self
    }

    /// A second router over the same targets that shares cooldowns and the
    /// usage ledger (for sub-agents and background summaries).
    pub fn share(&self) -> Router {
        Router {
            client: self.client.clone(),
            targets: self.targets.clone(),
            health: self.health.clone(),
            default_cooldown: self.default_cooldown,
            max_wait: self.max_wait,
            ledger: self.ledger.clone(),
            circuit_failure_threshold: self.circuit_failure_threshold,
            circuit_open_duration: self.circuit_open_duration,
            cost_cap_usd: self.cost_cap_usd,
        }
    }

    /// Move targets whose label contains `filter` to the front, keeping the
    /// rest as fallbacks. An empty filter or no match leaves the order alone.
    pub fn preferring(mut self, filter: &str) -> Router {
        if !filter.is_empty() {
            let (mut first, rest): (Vec<Target>, Vec<Target>) = self
                .targets
                .into_iter()
                .partition(|t| t.label().contains(filter));
            first.extend(rest);
            self.targets = first;
        }
        self
    }

    /// Filter and re-order targets based on routing patterns and offline/private status.
    pub fn for_patterns(mut self, patterns: &[String], offline_or_private: bool) -> Self {
        if offline_or_private {
            self.targets.retain(|t| t.is_local());
            return self;
        }

        if patterns.is_empty() {
            return self;
        }

        self.targets.sort_by_key(|t| {
            let label = t.label().to_ascii_lowercase();
            patterns
                .iter()
                .position(|pat| {
                    let p = pat.trim().to_ascii_lowercase();
                    if p == "*" {
                        true
                    } else if let Some(prefix) = p.strip_suffix('*') {
                        label.starts_with(prefix)
                    } else {
                        label == p
                    }
                })
                .unwrap_or(usize::MAX)
        });

        self
    }

    /// Excludes targets lacking required capabilities when compatible targets exist (`FR-045`).
    pub fn filter_capabilities(mut self, require_tools: bool, require_vision: bool) -> Self {
        let compatible: Vec<Target> = self
            .targets
            .iter()
            .filter(|t| {
                (!require_tools || t.capabilities.tool_calling)
                    && (!require_vision || t.capabilities.vision)
            })
            .cloned()
            .collect();
        if !compatible.is_empty() {
            self.targets = compatible;
        }
        self
    }

    pub fn targets(&self) -> &[Target] {
        &self.targets
    }

    /// The largest request any target accepts; `None` if some target has no limit.
    pub fn largest_input_budget(&self) -> Option<u32> {
        let mut best = 0;
        for t in &self.targets {
            best = best.max(t.max_input_tokens?);
        }
        (best > 0).then_some(best)
    }

    /// Keep only targets whose label contains `filter` (e.g. "groq" or "groq/openai/gpt-oss-120b").
    pub fn pin(&mut self, filter: &str) -> bool {
        let kept: Vec<Target> = self
            .targets
            .iter()
            .filter(|t| t.label().contains(filter))
            .cloned()
            .collect();
        if kept.is_empty() {
            return false;
        }
        self.targets = kept;
        true
    }

    pub fn status(&self) -> Vec<TargetStatus> {
        let now = Instant::now();
        self.targets
            .iter()
            .map(|t| {
                let label = t.label();
                TargetStatus {
                    cooldown: self
                        .health
                        .lock()
                        .unwrap()
                        .cooldown_until
                        .get(&label)
                        .and_then(|u| u.checked_duration_since(now)),
                    used_today: self.ledger.as_ref().map(|l| l.requests_today(&label)),
                    requests_per_day: t.requests_per_day,
                    max_input_tokens: t.max_input_tokens,
                    checked: t.checked.clone(),
                    label,
                }
            })
            .collect()
    }

    /// Try every target; if all of them are only briefly rate-limited (free
    /// tiers have small per-minute limits), wait as asked and try again.
    pub async fn complete(
        &mut self,
        messages: &[Message],
        tools: &[ToolSpec],
        on_event: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<Completion, AllFailed> {
        const MAX_ROUNDS: usize = 6;
        let mut round = 0;
        loop {
            round += 1;
            match self.try_once(messages, tools, on_event).await {
                Ok(c) => return Ok(c),
                Err(failures) => {
                    let now = Instant::now();
                    // Only worth waiting if some target is held back by a rate limit alone.
                    let wait = self
                        .health
                        .lock()
                        .unwrap()
                        .rate_limited
                        .iter()
                        .filter(|(label, _)| self.targets.iter().any(|t| &t.label() == *label))
                        .map(|(_, until)| until.saturating_duration_since(now))
                        .min();
                    match wait {
                        Some(w) if round < MAX_ROUNDS && w <= self.max_wait => {
                            // Round up and add a moment so the provider's window has really passed.
                            let secs = w.as_secs() + 1;
                            on_event(StreamEvent::Waiting { seconds: secs });
                            tokio::time::sleep(Duration::from_secs(secs)).await;
                        }
                        _ => return Err(failures),
                    }
                }
            }
        }
    }

    async fn try_once(
        &mut self,
        messages: &[Message],
        tools: &[ToolSpec],
        on_event: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<Completion, AllFailed> {
        let mut failures = Vec::new();
        let mut trace = Vec::new();
        let now = Instant::now();
        let size = estimate_tokens(messages, tools);

        if let Some(cap) = self.cost_cap_usd {
            let spent = self.health.lock().unwrap().spent_usd;
            if spent >= cap {
                let msg = format!("cost cap reached (${spent:.4} >= ${cap:.4})");
                trace.push(RoutingTraceEntry {
                    target: "router".into(),
                    outcome: "blocked".into(),
                    reason: msg.clone(),
                });
                self.health.lock().unwrap().last_trace = trace;
                failures.push(format!("  {msg}"));
                return Err(AllFailed(failures));
            }
        }

        let targets = self.targets.clone();
        for target in &targets {
            let label = target.label();
            let (cooling, circuit_open_until) = {
                let h = self.health.lock().unwrap();
                (
                    h.cooldown_until.get(&label).copied(),
                    h.circuit_open_until.get(&label).copied(),
                )
            };
            if let Some(until) = circuit_open_until {
                if until > now {
                    let secs = until.duration_since(now).as_secs();
                    let reason = format!("circuit open ({secs}s left)");
                    trace.push(RoutingTraceEntry {
                        target: label.clone(),
                        outcome: "skipped".into(),
                        reason: reason.clone(),
                    });
                    failures.push(format!("  {label}: {reason}"));
                    continue;
                }
            }
            if let Some(until) = cooling {
                if until > now {
                    let secs = until.duration_since(now).as_secs();
                    let reason = format!("cooling down ({secs}s left)");
                    trace.push(RoutingTraceEntry {
                        target: label.clone(),
                        outcome: "skipped".into(),
                        reason: reason.clone(),
                    });
                    failures.push(format!("  {label}: {reason}"));
                    continue;
                }
            }
            if let Some(max) = target.max_input_tokens {
                if size > max as usize {
                    let reason = format!("request too large (~{size} tokens, limit {max})");
                    trace.push(RoutingTraceEntry {
                        target: label.clone(),
                        outcome: "skipped".into(),
                        reason: reason.clone(),
                    });
                    failures.push(format!("  {label}: {reason}"));
                    continue;
                }
            }
            if let (Some(limit), Some(ledger)) = (target.requests_per_day, &self.ledger) {
                let used = ledger.requests_today(&label);
                if used >= limit as u64 {
                    let reason = format!("daily limit reached ({used}/{limit})");
                    trace.push(RoutingTraceEntry {
                        target: label.clone(),
                        outcome: "skipped".into(),
                        reason: reason.clone(),
                    });
                    failures.push(format!("  {label}: {reason}"));
                    continue;
                }
            }
            match self
                .client
                .complete(&target.provider, &target.model, messages, tools, on_event)
                .await
            {
                Ok(c) => {
                    {
                        let mut h = self.health.lock().unwrap();
                        h.cooldown_until.remove(&label);
                        h.rate_limited.remove(&label);
                        h.consecutive_failures.remove(&label);
                        h.circuit_open_until.remove(&label);
                        trace.push(RoutingTraceEntry {
                            target: label.clone(),
                            outcome: "selected".into(),
                            reason: "completed".into(),
                        });
                        h.last_trace = trace;
                    }
                    if let Some(l) = &self.ledger {
                        l.record(&label, c.usage.as_ref());
                    }
                    return Ok(c);
                }
                Err(err) => {
                    let cool = match &err {
                        ProviderError::RateLimited {
                            retry_after_secs, ..
                        } => Some(
                            retry_after_secs
                                .map(Duration::from_secs)
                                .unwrap_or(self.default_cooldown),
                        ),
                        // A bad key will not fix itself during this session.
                        ProviderError::Auth { .. } => Some(Duration::from_secs(3600)),
                        ProviderError::Server { .. } | ProviderError::Network(_) => {
                            Some(Duration::from_secs(15))
                        }
                        ProviderError::BadRequest { .. } | ProviderError::Protocol(_) => None,
                    };
                    let reason = err.to_string();
                    {
                        let mut h = self.health.lock().unwrap();
                        if let Some(d) = cool {
                            h.cooldown_until.insert(label.clone(), Instant::now() + d);
                        }
                        if matches!(err, ProviderError::RateLimited { .. }) {
                            let until = Instant::now() + cool.unwrap_or_default();
                            h.rate_limited.insert(label.clone(), until);
                        } else {
                            h.rate_limited.remove(&label);
                        }
                        let count = {
                            let entry = h.consecutive_failures.entry(label.clone()).or_insert(0);
                            *entry += 1;
                            *entry
                        };
                        if count >= self.circuit_failure_threshold {
                            h.circuit_open_until
                                .insert(label.clone(), Instant::now() + self.circuit_open_duration);
                        }
                    }
                    trace.push(RoutingTraceEntry {
                        target: label.clone(),
                        outcome: "failed".into(),
                        reason: reason.clone(),
                    });
                    on_event(StreamEvent::Fallback {
                        from: label.clone(),
                        reason: reason.clone(),
                    });
                    failures.push(format!("  {label}: {reason}"));
                }
            }
        }
        self.health.lock().unwrap().last_trace = trace;
        Err(AllFailed(failures))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MemLedger(Mutex<HashMap<String, u64>>);
    impl UsageLedger for MemLedger {
        fn requests_today(&self, label: &str) -> u64 {
            *self.0.lock().unwrap().get(label).unwrap_or(&0)
        }
        fn record(&self, label: &str, _u: Option<&Usage>) {
            *self.0.lock().unwrap().entry(label.into()).or_default() += 1;
        }
    }

    fn target(name: &str, max_in: Option<u32>, rpd: Option<u32>) -> Target {
        let p = Arc::new(ProviderConfig {
            name: name.into(),
            // Port 9 (discard) on localhost: connection refused, so a call fails fast.
            base_url: "http://127.0.0.1:9".into(),
            api_key: None,
            headers: vec![],
            stream_usage: false,
        });
        Target {
            max_input_tokens: max_in,
            requests_per_day: rpd,
            ..Target::new(p, "m")
        }
    }

    #[tokio::test]
    async fn skips_oversize_and_exhausted_targets_without_calling_them() {
        let ledger = Arc::new(MemLedger::default());
        ledger.0.lock().unwrap().insert("used/m".into(), 5);
        let mut r = Router::new(vec![
            target("small", Some(10), None),
            target("used", None, Some(5)),
        ])
        .with_ledger(ledger);
        let msgs = vec![Message::user("x".repeat(400))];
        let mut sink = |_e: StreamEvent| {};
        let err = r
            .complete(&msgs, &[], &mut sink)
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("small/m: request too large"), "{err}");
        assert!(err.contains("used/m: daily limit reached (5/5)"), "{err}");
    }

    #[test]
    fn preferring_reorders_and_share_keeps_cooldowns() {
        let r = Router::new(vec![
            target("groq", None, None),
            target("ollama", None, None),
            target("or", None, None),
        ]);
        let p = r.share().preferring("ollama");
        let labels: Vec<String> = p.targets().iter().map(|t| t.label()).collect();
        assert_eq!(labels, ["ollama/m", "groq/m", "or/m"]);
        r.health
            .lock()
            .unwrap()
            .cooldown_until
            .insert("groq/m".into(), Instant::now() + Duration::from_secs(30));
        assert!(p
            .status()
            .iter()
            .any(|s| s.label == "groq/m" && s.cooldown.is_some()));
        assert_eq!(r.share().preferring("").targets()[0].label(), "groq/m");
    }

    #[test]
    fn largest_budget() {
        let r = Router::new(vec![
            target("a", Some(8000), None),
            target("b", Some(100_000), None),
        ]);
        assert_eq!(r.largest_input_budget(), Some(100_000));
        let r = Router::new(vec![target("a", Some(8000), None), target("b", None, None)]);
        assert_eq!(r.largest_input_budget(), None);
    }

    #[test]
    fn filter_capabilities_excludes_unsupported_vision_targets() {
        let text_only = target("groq", None, None);
        let mut vision = target("gemini", None, None);
        vision.capabilities.vision = true;
        let r = Router::new(vec![text_only, vision]);
        let filtered = r.filter_capabilities(true, true);
        assert_eq!(filtered.targets().len(), 1);
        assert_eq!(filtered.targets()[0].label(), "gemini/m");
    }
}
