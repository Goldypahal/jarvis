/**
 * Worktree Sub-Agents & Review Management (Month 9)
 * Handles listing worktree subagents, diff inspection, merging into base repo,
 * and rejection cleanup via /api/oblivion/worktrees.
 */
(() => {
    'use strict';

    let worktreesList = [];
    let isLoading = false;

    function getToken() {
        const meta = document.querySelector('meta[name="jarvis-token"]');
        return meta ? meta.getAttribute('content') : '';
    }

    function authHeaders() {
        return {
            'Content-Type': 'application/json',
            'X-Jarvis-Token': getToken()
        };
    }

    function escapeHtml(str) {
        if (!str) return '';
        return String(str)
            .replace(/&/g, '&amp;')
            .replace(/</g, '&lt;')
            .replace(/>/g, '&gt;')
            .replace(/"/g, '&quot;')
            .replace(/'/g, '&#39;');
    }

    function showToast(message, type = 'info', title = 'Worktree Review') {
        const container = document.getElementById('toast-container');
        if (!container) return;

        let icon = '🌿';
        if (type === 'success') icon = '✅';
        else if (type === 'error') icon = '❌';
        else if (type === 'warning') icon = '⚠️';

        const toast = document.createElement('div');
        toast.className = 'toast-card';
        toast.innerHTML = `
            <div class="toast-icon">${icon}</div>
            <div class="toast-body">
                <div class="toast-title">${escapeHtml(title)}</div>
                <div class="toast-message">${escapeHtml(message)}</div>
            </div>
            <button class="toast-close-btn" type="button" aria-label="Close">✕</button>
        `;

        const closeBtn = toast.querySelector('.toast-close-btn');
        if (closeBtn) {
            closeBtn.addEventListener('click', () => toast.remove());
        }

        container.appendChild(toast);
        setTimeout(() => {
            if (toast.parentElement) toast.remove();
        }, 5000);
    }

    async function fetchWorktrees() {
        if (isLoading) return;
        isLoading = true;

        const refreshBtn = document.getElementById('review-refresh-btn');
        if (refreshBtn) refreshBtn.classList.add('loading');

        try {
            const res = await fetch('/api/oblivion/worktrees', {
                headers: authHeaders()
            });

            if (!res.ok) {
                console.warn('Failed to load worktrees:', res.status);
                return;
            }

            worktreesList = await res.json();
            renderWorktrees();
            updateReviewBadges();
        } catch (err) {
            console.error('Error fetching worktrees:', err);
        } finally {
            isLoading = false;
            if (refreshBtn) refreshBtn.classList.remove('loading');
        }
    }

    function updateReviewBadges() {
        const readyCount = worktreesList.filter(w => w.status === 'ready_for_review').length;
        const totalCount = worktreesList.length;

        const countBadge = document.getElementById('review-count-badge');
        if (countBadge) {
            countBadge.textContent = `${totalCount} worktree${totalCount === 1 ? '' : 's'}`;
        }

        const dockBadge = document.getElementById('dock-review-badge');
        if (dockBadge) {
            if (readyCount > 0) {
                dockBadge.textContent = readyCount > 99 ? '99+' : readyCount;
                dockBadge.style.display = 'flex';
            } else {
                dockBadge.style.display = 'none';
            }
        }
    }

    function formatTime(isoStr) {
        if (!isoStr) return '';
        try {
            const d = new Date(isoStr);
            return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) + ' ' + d.toLocaleDateString();
        } catch {
            return isoStr;
        }
    }

    function renderDiffHtml(diffText) {
        if (!diffText || !diffText.trim()) {
            return '<div class="diff-empty">No file modifications detected.</div>';
        }

        const lines = diffText.split('\n');
        return lines.map(line => {
            const escaped = escapeHtml(line);
            if (line.startsWith('+++') || line.startsWith('---')) {
                return `<div class="diff-line diff-file-header">${escaped}</div>`;
            } else if (line.startsWith('@@')) {
                return `<div class="diff-line diff-chunk-header">${escaped}</div>`;
            } else if (line.startsWith('+')) {
                return `<div class="diff-line diff-added">${escaped}</div>`;
            } else if (line.startsWith('-')) {
                return `<div class="diff-line diff-removed">${escaped}</div>`;
            } else {
                return `<div class="diff-line diff-context">${escaped}</div>`;
            }
        }).join('');
    }

    async function viewDiff(id, taskName) {
        const diffViewer = document.getElementById('review-diff-viewer');
        const diffTitle = document.getElementById('diff-viewer-title');
        const diffContent = document.getElementById('diff-viewer-content');

        if (!diffViewer || !diffContent) return;

        diffViewer.style.display = 'block';
        if (diffTitle) {
            diffTitle.textContent = `Diff: ${taskName || id} (${id})`;
        }
        diffContent.innerHTML = '<div class="diff-loading">Loading diff...</div>';

        try {
            const res = await fetch(`/api/oblivion/worktrees/${encodeURIComponent(id)}/diff`, {
                headers: authHeaders()
            });

            if (!res.ok) {
                diffContent.innerHTML = `<div class="diff-error">Failed to load diff: HTTP ${res.status}</div>`;
                return;
            }

            const data = await res.json();
            diffContent.innerHTML = renderDiffHtml(data.diff || data.error);
        } catch (err) {
            diffContent.innerHTML = `<div class="diff-error">Error: ${escapeHtml(err.message)}</div>`;
        }
    }

    function closeDiffViewer() {
        const diffViewer = document.getElementById('review-diff-viewer');
        if (diffViewer) diffViewer.style.display = 'none';
    }

    async function mergeWorktree(id, taskName) {
        if (!confirm(`Merge changes from worktree '${taskName || id}' into the base branch?`)) {
            return;
        }

        try {
            const res = await fetch(`/api/oblivion/worktrees/${encodeURIComponent(id)}/merge`, {
                method: 'POST',
                headers: authHeaders()
            });

            const data = await res.json();
            if (res.ok && data.success) {
                showToast(`Worktree '${taskName || id}' successfully merged!`, 'success');
                closeDiffViewer();
                fetchWorktrees();
            } else {
                showToast(`Merge failed: ${data.error || 'Conflict detected'}`, 'error');
            }
        } catch (err) {
            showToast(`Merge error: ${err.message}`, 'error');
        }
    }

    async function rejectWorktree(id, taskName) {
        if (!confirm(`Reject and delete worktree '${taskName || id}' and discard all its changes?`)) {
            return;
        }

        try {
            const res = await fetch(`/api/oblivion/worktrees/${encodeURIComponent(id)}/reject`, {
                method: 'POST',
                headers: authHeaders()
            });

            const data = await res.json();
            if (res.ok && data.success) {
                showToast(`Worktree '${taskName || id}' rejected and discarded.`, 'info');
                closeDiffViewer();
                fetchWorktrees();
            } else {
                showToast(`Rejection failed: ${data.error || 'Unknown error'}`, 'error');
            }
        } catch (err) {
            showToast(`Reject error: ${err.message}`, 'error');
        }
    }

    function renderWorktrees() {
        const grid = document.getElementById('review-cards-grid');
        if (!grid) return;

        if (worktreesList.length === 0) {
            grid.innerHTML = `
                <div class="connectors-empty-state">
                    <div class="empty-icon">🌿</div>
                    <div class="empty-text">No active or pending worktrees.</div>
                    <div class="empty-sub">When write-capable subagents run, their changes appear here for review and merge.</div>
                </div>
            `;
            return;
        }

        grid.innerHTML = worktreesList.map(w => {
            let statusBadge = '';
            let isReady = false;
            let isRunning = false;

            if (w.status === 'ready_for_review') {
                statusBadge = '<span class="status-badge ready">Ready for Review</span>';
                isReady = true;
            } else if (w.status === 'running') {
                statusBadge = '<span class="status-badge running">Running…</span>';
                isRunning = true;
            } else if (w.status === 'merged') {
                statusBadge = '<span class="status-badge merged">Merged ✓</span>';
            } else if (w.status === 'rejected') {
                statusBadge = '<span class="status-badge rejected">Rejected</span>';
            } else {
                statusBadge = `<span class="status-badge failed">Failed</span>`;
            }

            const diffStat = w.diff_stat ? `<div class="wt-stat">${escapeHtml(w.diff_stat.trim())}</div>` : '';

            return `
                <div class="review-card ${isReady ? 'ready' : ''}" data-id="${escapeHtml(w.id)}">
                    <div class="review-card-header">
                        <div class="review-identity">
                            <div class="review-icon">🌿</div>
                            <div>
                                <div class="review-name">${escapeHtml(w.task_name)}</div>
                                <div class="review-branch">Branch: <code>${escapeHtml(w.branch)}</code> · ID: <code>${escapeHtml(w.id)}</code></div>
                            </div>
                        </div>
                        <div class="review-status-area">
                            ${statusBadge}
                            <div class="review-time">${formatTime(w.created_at)}</div>
                        </div>
                    </div>

                    ${diffStat}

                    <div class="review-actions">
                        <button class="mem-btn small review-diff-btn" data-id="${escapeHtml(w.id)}" data-name="${escapeHtml(w.task_name)}" type="button">
                            👁️ Inspect Diff
                        </button>
                        ${isReady ? `
                            <button class="mem-btn small success review-merge-btn" data-id="${escapeHtml(w.id)}" data-name="${escapeHtml(w.task_name)}" type="button">
                                🔀 Merge
                            </button>
                            <button class="mem-btn small danger review-reject-btn" data-id="${escapeHtml(w.id)}" data-name="${escapeHtml(w.task_name)}" type="button">
                                🗑️ Reject
                            </button>
                        ` : ''}
                    </div>
                </div>
            `;
        }).join('');

        // Wire event handlers
        grid.querySelectorAll('.review-diff-btn').forEach(btn => {
            btn.addEventListener('click', () => {
                viewDiff(btn.dataset.id, btn.dataset.name);
            });
        });

        grid.querySelectorAll('.review-merge-btn').forEach(btn => {
            btn.addEventListener('click', () => {
                mergeWorktree(btn.dataset.id, btn.dataset.name);
            });
        });

        grid.querySelectorAll('.review-reject-btn').forEach(btn => {
            btn.addEventListener('click', () => {
                rejectWorktree(btn.dataset.id, btn.dataset.name);
            });
        });
    }

    function openModal() {
        const modal = document.getElementById('reviewModal');
        if (!modal) return;
        modal.classList.add('active');
        fetchWorktrees();
    }

    function closeModal() {
        const modal = document.getElementById('reviewModal');
        if (!modal) return;
        modal.classList.remove('active');
        closeDiffViewer();
    }

    function initReview() {
        const dockBtn = document.getElementById('open-review-dock-btn');
        const closeBtn = document.getElementById('close-review-modal-btn');
        const refreshBtn = document.getElementById('review-refresh-btn');
        const closeDiffBtn = document.getElementById('close-diff-viewer-btn');
        const modal = document.getElementById('reviewModal');

        if (dockBtn) {
            dockBtn.addEventListener('click', (e) => {
                e.preventDefault();
                openModal();
            });
        }

        if (closeBtn) {
            closeBtn.addEventListener('click', (e) => {
                e.preventDefault();
                closeModal();
            });
        }

        if (closeDiffBtn) {
            closeDiffBtn.addEventListener('click', (e) => {
                e.preventDefault();
                closeDiffViewer();
            });
        }

        if (refreshBtn) {
            refreshBtn.addEventListener('click', (e) => {
                e.preventDefault();
                fetchWorktrees();
            });
        }

        if (modal) {
            modal.addEventListener('click', (e) => {
                if (e.target === modal) {
                    closeModal();
                }
            });
        }

        document.addEventListener('keydown', (e) => {
            if (e.key === 'Escape' && modal && modal.classList.contains('active')) {
                closeModal();
            }
        });

        // Periodic background poll for active worktrees
        setInterval(() => {
            const m = document.getElementById('reviewModal');
            if (m && m.classList.contains('active')) {
                fetchWorktrees();
            }
        }, 10000);
    }

    window.JarvisReview = {
        open: openModal,
        close: closeModal,
        refresh: fetchWorktrees,
        merge: mergeWorktree,
        reject: rejectWorktree,
        viewDiff: viewDiff
    };

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', initReview);
    } else {
        initReview();
    }
})();
