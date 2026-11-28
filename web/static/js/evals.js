// evals.js - Self-improvement loop and weekly pass-rate reporting (Month 9)

(function () {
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

    function showToast(message, isError = false) {
        let container = document.getElementById("toast-container");
        if (!container) {
            container = document.createElement("div");
            container.id = "toast-container";
            container.className = "toast-container";
            document.body.appendChild(container);
        }
        const toast = document.createElement("div");
        toast.className = `toast-message ${isError ? "toast-error" : "toast-success"}`;
        toast.innerHTML = `<span class="toast-icon">${isError ? "✕" : "✓"}</span> <span class="toast-text">${escapeHtml(message)}</span>`;
        container.appendChild(toast);
        setTimeout(() => {
            toast.classList.add("fade-out");
            setTimeout(() => toast.remove(), 400);
        }, 4000);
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

    async function loadWeeklyReport() {
        const contentEl = document.getElementById("eval-report-content");
        if (!contentEl) return;

        contentEl.innerHTML = `
            <div class="eval-loading-state">
                <div class="loading-spinner"></div>
                <div class="loading-text">Analyzing models, skills, and test traces...</div>
            </div>
        `;

        try {
            const res = await fetch(authUrl("/api/oblivion/evals/report?days=7"), {
                headers: authHeaders(),
            });
            if (!res.ok) {
                throw new Error(`Failed to fetch weekly report: HTTP ${res.status}`);
            }
            const report = await res.json();
            renderReport(report);
        } catch (err) {
            contentEl.innerHTML = `
                <div class="connectors-empty-state">
                    <div class="empty-icon">⚠️</div>
                    <div class="empty-text">Failed to load weekly report: ${escapeHtml(err.message)}</div>
                    <button class="mem-btn" onclick="window.loadWeeklyReport()">Retry</button>
                </div>
            `;
        }
    }

    function renderReport(report) {
        const contentEl = document.getElementById("eval-report-content");
        if (!contentEl) return;

        const rate = report.overall_pass_rate || 0;
        let rateBadgeClass = "rate-high";
        if (rate < 80) rateBadgeClass = "rate-med";
        if (rate < 60) rateBadgeClass = "rate-low";

        let html = `
            <!-- Top Metric Cards -->
            <div class="eval-metrics-row">
                <div class="eval-metric-card">
                    <div class="metric-label">Overall Pass Rate</div>
                    <div class="metric-value-wrap">
                        <span class="metric-large-num ${rateBadgeClass}">${rate.toFixed(1)}%</span>
                        <span class="metric-badge ${rateBadgeClass}">${rate >= 90 ? "Excellent" : (rate >= 75 ? "Good" : "Needs Review")}</span>
                    </div>
                    <div class="metric-sub">${report.total_passed} passed of ${report.total_runs} total runs</div>
                </div>
                <div class="eval-metric-card">
                    <div class="metric-label">Evaluation Period</div>
                    <div class="metric-value-wrap">
                        <span class="metric-large-num">Last ${report.days} Days</span>
                    </div>
                    <div class="metric-sub">${(report.period_start || "").substring(0, 10)} to ${(report.period_end || "").substring(0, 10)}</div>
                </div>
                <div class="eval-metric-card">
                    <div class="metric-label">Failed / Undone Runs</div>
                    <div class="metric-value-wrap">
                        <span class="metric-large-num ${report.total_failed > 0 ? "rate-low" : "rate-high"}">${report.total_failed}</span>
                        <span class="metric-badge ${report.total_failed > 0 ? "rate-low" : "rate-high"}">${report.total_failed} Issues</span>
                    </div>
                    <div class="metric-sub">Eligible for one-click eval case saving</div>
                </div>
            </div>

            <!-- Pass Rate Per Model -->
            <div class="eval-section">
                <div class="eval-section-header">
                    <div class="eval-section-title">🤖 Pass Rate Per Model</div>
                    <div class="eval-section-desc">Performance breakdown across local and cloud LLMs</div>
                </div>
                <div class="eval-table-wrap">
                    <table class="eval-table">
                        <thead>
                            <tr>
                                <th>Model Label</th>
                                <th>Total Runs</th>
                                <th>Passed</th>
                                <th>Failed</th>
                                <th>Pass Rate</th>
                            </tr>
                        </thead>
                        <tbody>
        `;

        if (!report.by_model || report.by_model.length === 0) {
            html += `<tr><td colspan="5" class="eval-empty-row">No model evaluations recorded in this period</td></tr>`;
        } else {
            for (const m of report.by_model) {
                const mRate = m.pass_rate || 0;
                let bClass = "rate-high";
                if (mRate < 80) bClass = "rate-med";
                if (mRate < 60) bClass = "rate-low";

                html += `
                    <tr>
                        <td class="eval-col-name font-mono">${escapeHtml(m.model)}</td>
                        <td>${m.total}</td>
                        <td class="text-success">${m.passed}</td>
                        <td class="${m.failed > 0 ? "text-danger" : ""}">${m.failed}</td>
                        <td>
                            <span class="pass-rate-pill ${bClass}">${mRate.toFixed(1)}%</span>
                        </td>
                    </tr>
                `;
            }
        }

        html += `
                        </tbody>
                    </table>
                </div>
            </div>

            <!-- Pass Rate Per Skill -->
            <div class="eval-section">
                <div class="eval-section-header">
                    <div class="eval-section-title">⚡ Pass Rate Per Skill</div>
                    <div class="eval-section-desc">Task success rates categorized by capability domain</div>
                </div>
                <div class="eval-table-wrap">
                    <table class="eval-table">
                        <thead>
                            <tr>
                                <th>Skill / Domain</th>
                                <th>Total Tasks</th>
                                <th>Passed</th>
                                <th>Failed</th>
                                <th>Pass Rate</th>
                            </tr>
                        </thead>
                        <tbody>
        `;

        if (!report.by_skill || report.by_skill.length === 0) {
            html += `<tr><td colspan="5" class="eval-empty-row">No skill evaluations recorded in this period</td></tr>`;
        } else {
            for (const s of report.by_skill) {
                const sRate = s.pass_rate || 0;
                let bClass = "rate-high";
                if (sRate < 80) bClass = "rate-med";
                if (sRate < 60) bClass = "rate-low";

                html += `
                    <tr>
                        <td class="eval-col-name font-semibold">${escapeHtml(s.skill)}</td>
                        <td>${s.total}</td>
                        <td class="text-success">${s.passed}</td>
                        <td class="${s.failed > 0 ? "text-danger" : ""}">${s.failed}</td>
                        <td>
                            <span class="pass-rate-pill ${bClass}">${sRate.toFixed(1)}%</span>
                        </td>
                    </tr>
                `;
            }
        }

        html += `
                        </tbody>
                    </table>
                </div>
            </div>

            <!-- Recent Failures & One-Click Save -->
            <div class="eval-section">
                <div class="eval-section-header">
                    <div class="eval-section-title">🔬 Failed &amp; Undone Runs (Self-Improvement Loop)</div>
                    <div class="eval-section-desc">Save real user failures into reproducible eval cases with one click</div>
                </div>
                <div class="eval-failures-list">
        `;

        if (!report.recent_failures || report.recent_failures.length === 0) {
            html += `
                <div class="eval-empty-card">
                    <span class="empty-check">✓</span> Zero failed runs in this reporting window. All agent runs succeeded!
                </div>
            `;
        } else {
            for (const f of report.recent_failures) {
                const isSaved = f.already_saved;
                html += `
                    <div class="eval-failure-card" id="failure-${f.run_id}">
                        <div class="failure-card-main">
                            <div class="failure-card-header">
                                <span class="failure-run-id font-mono">${escapeHtml(f.run_id)}</span>
                                <span class="failure-skill-tag">${escapeHtml(f.skill)}</span>
                                <span class="failure-model-tag font-mono">${escapeHtml(f.model)}</span>
                            </div>
                            <div class="failure-prompt">"${escapeHtml(f.prompt)}"</div>
                            ${f.error ? `<div class="failure-error font-mono">⚠️ ${escapeHtml(f.error)}</div>` : ""}
                        </div>
                        <div class="failure-card-actions">
                            ${
                                isSaved
                                    ? `<button class="save-eval-btn saved" disabled>✓ Saved as Eval</button>`
                                    : `<button class="save-eval-btn" onclick="window.saveRunAsEval('${escapeHtml(f.run_id)}', this)">⚡ Save as Eval Case</button>`
                            }
                        </div>
                    </div>
                `;
            }
        }

        html += `
                </div>
            </div>
        `;

        contentEl.innerHTML = html;
    }

    async function saveRunAsEval(runId, buttonEl) {
        if (!runId) return;
        if (buttonEl) {
            buttonEl.disabled = true;
            buttonEl.innerText = "Saving...";
        }

        try {
            const res = await fetch(authUrl("/api/oblivion/evals/save"), {
                method: "POST",
                headers: authHeaders(),
                body: JSON.stringify({ run_id: runId }),
            });

            if (!res.ok) {
                const errJson = await res.json().catch(() => ({}));
                throw new Error(errJson.error || `HTTP ${res.status}`);
            }

            const data = await res.json();
            showToast(`✓ Saved failed run as eval case: ${data.task_id}`);

            if (buttonEl) {
                buttonEl.innerText = "✓ Saved as Eval";
                buttonEl.classList.add("saved");
            }
        } catch (err) {
            showToast(`Failed to save eval: ${err.message}`, true);
            if (buttonEl) {
                buttonEl.disabled = false;
                buttonEl.innerText = "⚡ Save as Eval Case";
            }
        }
    }

    function openEvalReportModal() {
        const modal = document.getElementById("evalReportModal");
        if (modal) {
            modal.classList.add("active");
            loadWeeklyReport();
        }
    }

    function closeEvalReportModal() {
        const modal = document.getElementById("evalReportModal");
        if (modal) {
            modal.classList.remove("active");
        }
    }

    // Expose globals
    window.openEvalReportModal = openEvalReportModal;
    window.closeEvalReportModal = closeEvalReportModal;
    window.loadWeeklyReport = loadWeeklyReport;
    window.saveRunAsEval = saveRunAsEval;

    // Wire DOM listeners
    document.addEventListener("DOMContentLoaded", () => {
        const closeBtn = document.getElementById("close-eval-report-modal-btn");
        if (closeBtn) {
            closeBtn.addEventListener("click", closeEvalReportModal);
        }
        const refreshBtn = document.getElementById("eval-report-refresh-btn");
        if (refreshBtn) {
            refreshBtn.addEventListener("click", loadWeeklyReport);
        }

        // Deep-link trigger via query param ?evals=1
        if (window.location.search.includes("evals=1") || window.location.hash.includes("evals")) {
            setTimeout(openEvalReportModal, 300);
        }
    });
})();
