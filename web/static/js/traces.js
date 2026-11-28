// traces.js - Trace Viewer & Step-by-Step Replay (Month 10)

(function () {
    "use strict";

    function getToken() {
        if (window.__JARVIS_TOKEN) return window.__JARVIS_TOKEN;
        const hash = window.location.hash || "";
        const m = hash.match(/t=([^&]+)/);
        if (m) return m[1];
        const search = window.location.search || "";
        const s = search.match(/[?&]t=([^&]+)/);
        if (s) return s[1];
        const meta = document.querySelector('meta[name="jarvis-token"]');
        if (meta && meta.content) return meta.content;
        return "";
    }

    function authHeaders() {
        const token = getToken();
        const headers = { "Content-Type": "application/json" };
        if (token) {
            headers["x-oblivion-token"] = token;
            headers["x-jarvis-token"] = token;
        }
        return headers;
    }

    function authUrl(url) {
        const token = getToken();
        if (!token) return url;
        const sep = url.includes("?") ? "&" : "?";
        return `${url}${sep}t=${encodeURIComponent(token)}`;
    }

    function escapeHtml(str) {
        if (!str) return "";
        return String(str)
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
            .replace(/'/g, "&#039;");
    }

    function formatTime(isoStr) {
        if (!isoStr) return "--:--:--";
        try {
            const d = new Date(isoStr);
            return d.toLocaleTimeString();
        } catch {
            return isoStr;
        }
    }

    // State
    let currentTrace = null;
    let currentStepIndex = 0;
    let playTimer = null;
    let isPlaying = false;

    // Elements
    const modal = document.getElementById("traceViewerModal");
    const closeBtn = document.getElementById("close-trace-modal-btn");
    const dockBtn = document.getElementById("open-traces-dock-btn");
    const selector = document.getElementById("trace-selector");
    const refreshBtn = document.getElementById("trace-refresh-btn");

    const runIdBadge = document.getElementById("trace-run-id-badge");
    const outcomeBadge = document.getElementById("trace-outcome-badge");
    const promptText = document.getElementById("trace-prompt-text");
    const modelMetric = document.getElementById("trace-model-metric");
    const durationMetric = document.getElementById("trace-duration-metric");
    const tokensMetric = document.getElementById("trace-tokens-metric");

    const btnFirst = document.getElementById("trace-btn-first");
    const btnPrev = document.getElementById("trace-btn-prev");
    const btnPlay = document.getElementById("trace-btn-play");
    const btnNext = document.getElementById("trace-btn-next");
    const btnLast = document.getElementById("trace-btn-last");
    const stepSlider = document.getElementById("trace-step-slider");
    const stepIndicator = document.getElementById("trace-step-indicator");
    const speedSelect = document.getElementById("trace-speed-select");

    const stepsList = document.getElementById("trace-steps-list");
    const stepEmpty = document.getElementById("trace-step-empty");
    const stepDetailCard = document.getElementById("trace-step-detail-card");

    const stepTypePill = document.getElementById("step-type-pill");
    const stepTitleText = document.getElementById("step-title-text");
    const stepOffsetBadge = document.getElementById("step-offset-badge");
    const stepTimestampText = document.getElementById("step-timestamp-text");
    const stepSummaryBox = document.getElementById("step-summary-box");
    const stepArgsSection = document.getElementById("step-args-section");
    const stepArgsLabel = document.getElementById("step-args-label");
    const stepArgsBox = document.getElementById("step-args-box");
    const stepOutputSection = document.getElementById("step-output-section");
    const stepOutputLabel = document.getElementById("step-output-label");
    const stepOutputBox = document.getElementById("step-output-box");
    const stepApprovalSection = document.getElementById("step-approval-section");
    const stepApprovalBox = document.getElementById("step-approval-box");
    const stepDurationItem = document.getElementById("step-duration-item");
    const stepStatusItem = document.getElementById("step-status-item");
    const stepSaveEvalBtn = document.getElementById("step-save-eval-btn");

    function openModal() {
        if (!modal) return;
        modal.classList.add("active");
        if (dockBtn) dockBtn.classList.add("active");
        loadTracesList();
    }

    function closeModal() {
        if (!modal) return;
        modal.classList.remove("active");
        if (dockBtn) dockBtn.classList.remove("active");
        stopPlayback();
    }

    async function loadTracesList(targetRunId = null) {
        if (!selector) return;
        selector.innerHTML = `<option value="">Loading traces...</option>`;
        try {
            const res = await fetch(authUrl("/api/oblivion/traces?limit=30"), {
                headers: authHeaders(),
            });
            if (!res.ok) {
                throw new Error(`HTTP ${res.status}`);
            }
            const summaries = await res.json();
            if (!summaries || summaries.length === 0) {
                selector.innerHTML = `<option value="">No traces recorded yet</option>`;
                return;
            }

            selector.innerHTML = "";
            summaries.forEach((s) => {
                const opt = document.createElement("option");
                opt.value = s.run_id;
                const pShort = s.prompt.length > 35 ? s.prompt.slice(0, 34) + "…" : s.prompt;
                opt.textContent = `[${s.outcome.toUpperCase()}] ${pShort} (${s.run_id.slice(-8)})`;
                selector.appendChild(opt);
            });

            const toLoad = targetRunId || summaries[0].run_id;
            selector.value = toLoad;
            loadTraceDetail(toLoad);
        } catch (err) {
            console.error("Failed to load traces:", err);
            selector.innerHTML = `<option value="">Error loading traces</option>`;
        }
    }

    async function loadTraceDetail(runId) {
        if (!runId) return;
        stopPlayback();
        try {
            const res = await fetch(authUrl(`/api/oblivion/traces/${encodeURIComponent(runId)}`), {
                headers: authHeaders(),
            });
            if (!res.ok) {
                throw new Error(`HTTP ${res.status}`);
            }
            const trace = await res.json();
            currentTrace = trace;
            renderTraceOverview(trace);
            renderStepsTimeline(trace);
            if (trace.steps && trace.steps.length > 0) {
                selectStep(0);
            } else {
                showEmptyStep();
            }
        } catch (err) {
            console.error("Failed to load trace run:", err);
        }
    }

    function renderTraceOverview(trace) {
        if (runIdBadge) runIdBadge.textContent = trace.run_id;
        if (outcomeBadge) {
            outcomeBadge.textContent = trace.outcome.toUpperCase();
            outcomeBadge.className = "trace-outcome-badge " + (trace.outcome === "done" ? "success" : "failed");
        }
        if (promptText) promptText.textContent = trace.prompt || "(No prompt text)";
        if (modelMetric) modelMetric.textContent = `Model: ${trace.model || "default"}`;
        if (durationMetric) durationMetric.textContent = `Duration: ${trace.duration_ms} ms`;
        if (tokensMetric) {
            const totalTokens = (trace.prompt_tokens || 0) + (trace.completion_tokens || 0);
            tokensMetric.textContent = `Tokens: ${totalTokens} (${trace.prompt_tokens || 0} in / ${trace.completion_tokens || 0} out)`;
        }

        const total = (trace.steps && trace.steps.length) || 0;
        if (stepSlider) {
            stepSlider.min = "0";
            stepSlider.max = String(Math.max(0, total - 1));
            stepSlider.value = "0";
        }
        updateStepIndicator(0, total);
    }

    function getStepIcon(stepType) {
        switch (stepType) {
            case "start": return "💬";
            case "model": return "🤖";
            case "fallback": return "⚠️";
            case "tool": return "🛠️";
            case "approval": return "🛡️";
            case "turn_end": return "🏁";
            case "notice": return "ℹ️";
            case "overflow": return "⚠️";
            default: return "•";
        }
    }

    function renderStepsTimeline(trace) {
        if (!stepsList) return;
        stepsList.innerHTML = "";
        const steps = trace.steps || [];
        if (steps.length === 0) {
            stepsList.innerHTML = `<div class="trace-empty-hint">No steps in this trace.</div>`;
            return;
        }

        steps.forEach((s, idx) => {
            const item = document.createElement("div");
            item.className = "trace-step-item" + (idx === currentStepIndex ? " active" : "") + (s.is_error ? " has-error" : "");
            item.dataset.index = String(idx);
            const icon = getStepIcon(s.step_type);
            const offsetSec = (s.offset_ms / 1000).toFixed(2);

            item.innerHTML = `
                <div class="step-item-left">
                    <span class="step-item-index">${idx + 1}</span>
                    <span class="step-item-icon">${icon}</span>
                </div>
                <div class="step-item-info">
                    <div class="step-item-title">${escapeHtml(s.title)}</div>
                    <div class="step-item-summary">${escapeHtml(s.summary || "")}</div>
                </div>
                <div class="step-item-right">
                    <span class="step-item-time">+${offsetSec}s</span>
                </div>
            `;

            item.addEventListener("click", () => {
                selectStep(idx);
            });
            stepsList.appendChild(item);
        });
    }

    function selectStep(index) {
        if (!currentTrace || !currentTrace.steps || currentTrace.steps.length === 0) {
            showEmptyStep();
            return;
        }

        const steps = currentTrace.steps;
        const bounded = Math.max(0, Math.min(index, steps.length - 1));
        currentStepIndex = bounded;
        const s = steps[bounded];

        // Update slider & indicator
        if (stepSlider) stepSlider.value = String(bounded);
        updateStepIndicator(bounded + 1, steps.length);

        // Highlight in sidebar & scroll into view
        if (stepsList) {
            const items = stepsList.querySelectorAll(".trace-step-item");
            items.forEach((it, i) => {
                it.classList.toggle("active", i === bounded);
                if (i === bounded) {
                    it.scrollIntoView({ block: "nearest", behavior: "smooth" });
                }
            });
        }

        // Render Inspector Panel
        if (stepEmpty) stepEmpty.classList.add("hidden");
        if (stepDetailCard) stepDetailCard.classList.remove("hidden");

        if (stepTypePill) {
            stepTypePill.textContent = s.step_type.toUpperCase();
            stepTypePill.className = "step-type-pill " + s.step_type + (s.is_error ? " error" : "");
        }
        if (stepTitleText) stepTitleText.textContent = s.title;
        if (stepOffsetBadge) stepOffsetBadge.textContent = `+${(s.offset_ms / 1000).toFixed(2)}s`;
        if (stepTimestampText) stepTimestampText.textContent = formatTime(s.timestamp);
        if (stepSummaryBox) stepSummaryBox.textContent = s.summary || "--";

        // Input / Args
        if (stepArgsSection && stepArgsBox) {
            const hasArgs = !!s.tool_args || (s.step_type === "start" && !!s.detail);
            if (hasArgs) {
                stepArgsSection.classList.remove("hidden");
                stepArgsLabel.textContent = s.step_type === "start" ? "User Prompt" : "Input Arguments";
                stepArgsBox.textContent = s.tool_args || s.detail || "";
            } else {
                stepArgsSection.classList.add("hidden");
            }
        }

        // Output / Preview
        if (stepOutputSection && stepOutputBox) {
            if (s.tool_output) {
                stepOutputSection.classList.remove("hidden");
                stepOutputLabel.textContent = s.is_error ? "Execution Error" : "Tool Result";
                stepOutputBox.textContent = s.tool_output;
                stepOutputBox.classList.toggle("is-error", s.is_error);
            } else {
                stepOutputSection.classList.add("hidden");
            }
        }

        // Approval
        if (stepApprovalSection && stepApprovalBox) {
            if (s.approval_decision) {
                stepApprovalSection.classList.remove("hidden");
                const isDeny = s.approval_decision.toLowerCase().includes("den");
                stepApprovalBox.innerHTML = `
                    <span class="approval-decision-badge ${isDeny ? 'denied' : 'allowed'}">
                        ${isDeny ? '✕ DENIED' : '✓ ALLOWED'}
                    </span>
                    <span class="approval-detail-text">${escapeHtml(s.summary)}</span>
                `;
            } else {
                stepApprovalSection.classList.add("hidden");
            }
        }

        // Footer items
        if (stepDurationItem) {
            stepDurationItem.textContent = s.duration_ms != null ? `⏱ ${s.duration_ms} ms` : `⏱ –`;
        }
        if (stepStatusItem) {
            stepStatusItem.textContent = s.is_error ? "✕ Failed" : "✓ Passed";
            stepStatusItem.className = "step-footer-item " + (s.is_error ? "error" : "success");
        }
        if (stepSaveEvalBtn) {
            stepSaveEvalBtn.onclick = () => {
                if (window.saveRunAsEval && currentTrace) {
                    window.saveRunAsEval(currentTrace.run_id, stepSaveEvalBtn);
                }
            };
        }
    }

    function showEmptyStep() {
        if (stepEmpty) stepEmpty.classList.remove("hidden");
        if (stepDetailCard) stepDetailCard.classList.add("hidden");
        updateStepIndicator(0, 0);
    }

    function updateStepIndicator(current, total) {
        if (stepIndicator) {
            stepIndicator.textContent = `Step ${current} of ${total}`;
        }
    }

    // Playback Controller
    function startPlayback() {
        if (!currentTrace || !currentTrace.steps || currentTrace.steps.length === 0) return;
        isPlaying = true;
        if (btnPlay) {
            btnPlay.textContent = "⏸ Pause";
            btnPlay.classList.add("playing");
        }
        const delay = parseInt(speedSelect ? speedSelect.value : "250", 10) || 250;
        playTimer = setInterval(() => {
            if (!currentTrace || !currentTrace.steps) {
                stopPlayback();
                return;
            }
            if (currentStepIndex >= currentTrace.steps.length - 1) {
                stopPlayback();
                return;
            }
            selectStep(currentStepIndex + 1);
        }, delay);
    }

    function stopPlayback() {
        isPlaying = false;
        if (playTimer) {
            clearInterval(playTimer);
            playTimer = null;
        }
        if (btnPlay) {
            btnPlay.textContent = "▶ Play";
            btnPlay.classList.remove("playing");
        }
    }

    function togglePlayback() {
        if (isPlaying) {
            stopPlayback();
        } else {
            if (currentTrace && currentTrace.steps && currentStepIndex >= currentTrace.steps.length - 1) {
                selectStep(0);
            }
            startPlayback();
        }
    }

    // Event Listeners
    if (closeBtn) closeBtn.addEventListener("click", closeModal);
    if (dockBtn) {
        dockBtn.addEventListener("click", (e) => {
            e.stopPropagation();
            if (modal && modal.classList.contains("active")) {
                closeModal();
            } else {
                openModal();
            }
        });
    }

    if (selector) {
        selector.addEventListener("change", (e) => {
            if (e.target.value) {
                loadTraceDetail(e.target.value);
            }
        });
    }

    if (refreshBtn) {
        refreshBtn.addEventListener("click", () => {
            loadTracesList(selector ? selector.value : null);
        });
    }

    if (btnFirst) btnFirst.addEventListener("click", () => { stopPlayback(); selectStep(0); });
    if (btnPrev) btnPrev.addEventListener("click", () => { stopPlayback(); selectStep(currentStepIndex - 1); });
    if (btnPlay) btnPlay.addEventListener("click", togglePlayback);
    if (btnNext) btnNext.addEventListener("click", () => { stopPlayback(); selectStep(currentStepIndex + 1); });
    if (btnLast) btnLast.addEventListener("click", () => {
        stopPlayback();
        if (currentTrace && currentTrace.steps) selectStep(currentTrace.steps.length - 1);
    });

    if (stepSlider) {
        stepSlider.addEventListener("input", (e) => {
            stopPlayback();
            selectStep(parseInt(e.target.value, 10));
        });
    }

    if (speedSelect) {
        speedSelect.addEventListener("change", () => {
            if (isPlaying) {
                stopPlayback();
                startPlayback();
            }
        });
    }

    // Keyboard Shortcuts when modal is active
    document.addEventListener("keydown", (e) => {
        if (!modal || !modal.classList.contains("active")) return;
        if (e.target.tagName === "INPUT" || e.target.tagName === "TEXTAREA" || e.target.tagName === "SELECT") return;

        switch (e.key) {
            case "ArrowLeft":
                e.preventDefault();
                stopPlayback();
                selectStep(currentStepIndex - 1);
                break;
            case "ArrowRight":
                e.preventDefault();
                stopPlayback();
                selectStep(currentStepIndex + 1);
                break;
            case " ":
                e.preventDefault();
                togglePlayback();
                break;
            case "Home":
                e.preventDefault();
                stopPlayback();
                selectStep(0);
                break;
            case "End":
                e.preventDefault();
                stopPlayback();
                if (currentTrace && currentTrace.steps) selectStep(currentTrace.steps.length - 1);
                break;
            case "Escape":
                e.preventDefault();
                closeModal();
                break;
        }
    });

    // Global helper exposed to window
    window.openTraceViewer = function (runId) {
        openModal();
        if (runId) {
            loadTracesList(runId);
        }
    };
})();
