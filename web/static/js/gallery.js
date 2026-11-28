/**
 * Skill & Connector Gallery with Permission Preview (Month 9).
 *
 * Provides desktop browsing, permission inspection, installation, updating,
 * and removal for skills and Model Context Protocol (MCP) connectors.
 */

(function () {
    "use strict";

    let galleryItems = [];
    let activeTab = "all";
    let searchQuery = "";
    let selectedItem = null;

    function $(id) {
        return document.getElementById(id);
    }

    function getToken() {
        const meta = document.querySelector('meta[name="jarvis-token"]');
        let t = meta ? meta.getAttribute('content') : '';
        if (!t) {
            const hash = window.location.hash || '';
            const m = hash.match(/[#&]t=([a-f0-9]+)/i);
            if (m) t = m[1];
        }
        if (!t) {
            const params = new URLSearchParams(window.location.search);
            t = params.get('t') || '';
        }
        return t || window.Oblivion?.token || '';
    }

    function authHeaders() {
        const t = getToken();
        const headers = { 'Content-Type': 'application/json' };
        if (t) {
            headers['X-Jarvis-Token'] = t;
            headers['X-Oblivion-Token'] = t;
        }
        return headers;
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

    async function loadGallery() {
        const grid = $("gallery-cards-grid");
        const badge = $("gallery-count-badge");
        if (grid && galleryItems.length === 0) {
            grid.innerHTML = `
                <div class="connectors-empty-state">
                    <div class="empty-icon">📦</div>
                    <div class="empty-text">Loading skill and connector catalog...</div>
                </div>`;
        }

        try {
            const t = getToken();
            const url = t ? `/api/oblivion/gallery?t=${encodeURIComponent(t)}` : "/api/oblivion/gallery";
            const res = await fetch(url, { headers: authHeaders() });
            if (!res.ok) throw new Error(`HTTP error ${res.status}`);
            const data = await res.json();
            galleryItems = Array.isArray(data) ? data : [];
            renderGallery();
        } catch (err) {
            console.error("Failed to load gallery:", err);
            if (grid) {
                grid.innerHTML = `
                    <div class="connectors-empty-state">
                        <div class="empty-icon">⚠️</div>
                        <div class="empty-text">Failed to load gallery</div>
                        <div class="empty-sub">${escapeHtml(err.message)}</div>
                    </div>`;
            }
        }
    }

    function renderGallery() {
        const grid = $("gallery-cards-grid");
        const badge = $("gallery-count-badge");
        if (!grid) return;

        let filtered = galleryItems.slice();

        // 1. Filter by Tab
        if (activeTab === "skill") {
            filtered = filtered.filter(i => i.item_type === "skill");
        } else if (activeTab === "connector") {
            filtered = filtered.filter(i => i.item_type === "connector");
        } else if (activeTab === "installed") {
            filtered = filtered.filter(i => i.status === "installed");
        }

        // 2. Filter by Search Query
        if (searchQuery.trim()) {
            const q = searchQuery.toLowerCase();
            filtered = filtered.filter(i =>
                i.name.toLowerCase().includes(q) ||
                i.display_name.toLowerCase().includes(q) ||
                i.description.toLowerCase().includes(q) ||
                i.category.toLowerCase().includes(q) ||
                (i.tags && i.tags.some(t => t.toLowerCase().includes(q)))
            );
        }

        // Update count badge
        const installedCount = galleryItems.filter(i => i.status === "installed").length;
        if (badge) {
            badge.textContent = `${galleryItems.length} items (${installedCount} installed)`;
        }

        if (filtered.length === 0) {
            grid.innerHTML = `
                <div class="connectors-empty-state">
                    <div class="empty-icon">🔍</div>
                    <div class="empty-text">No matching items found</div>
                    <div class="empty-sub">Try adjusting your search query or tab filter.</div>
                </div>`;
            return;
        }

        grid.innerHTML = "";
        filtered.forEach(item => {
            const card = document.createElement("div");
            card.className = `gallery-card ${item.status === 'installed' ? 'installed' : ''}`;
            card.dataset.id = item.id;

            const isSkill = item.item_type === "skill";
            const iconSvg = isSkill
                ? `<svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor"><path d="M18 2H6c-1.1 0-2 .9-2 2v16c0 1.1.9 2 2 2h12c1.1 0 2-.9 2-2V4c0-1.1-.9-2-2-2zM6 4h5v8l-2.5-1.5L6 12V4z"/></svg>`
                : `<svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor"><path d="M16 7V3h-2v4h-4V3H8v4H6c-1.1 0-2 .9-2 2v5c0 3.31 2.69 6 6 6v2h4v-2c3.31 0 6-2.69 6-6V9c0-1.1-.9-2-2-2h-2z"/></svg>`;

            const maxRisk = item.permissions.some(p => p.level === "risky")
                ? "risky"
                : item.permissions.every(p => p.level === "safe")
                    ? "safe"
                    : "moderate";

            const riskBadge = maxRisk === "risky"
                ? `<span class="gallery-risk-pill risk-risky">Risky</span>`
                : maxRisk === "safe"
                    ? `<span class="gallery-risk-pill risk-safe">Safe</span>`
                    : `<span class="gallery-risk-pill risk-moderate">Moderate</span>`;

            const statusBadge = item.status === "installed"
                ? `<span class="gallery-status-badge status-installed">Installed</span>`
                : `<span class="gallery-status-badge status-available">Available</span>`;

            const tagsHtml = (item.tags || []).slice(0, 3).map(t =>
                `<span class="gallery-tag-chip">${escapeHtml(t)}</span>`
            ).join("");

            card.innerHTML = `
                <div class="gallery-card-header">
                    <div class="gallery-card-identity">
                        <div class="gallery-card-icon ${isSkill ? 'icon-skill' : 'icon-connector'}">${iconSvg}</div>
                        <div>
                            <div class="gallery-card-title">${escapeHtml(item.display_name)}</div>
                            <div class="gallery-card-sub">${escapeHtml(item.category)} • v${escapeHtml(item.version)}</div>
                        </div>
                    </div>
                    <div class="gallery-card-badges">
                        ${statusBadge}
                        ${riskBadge}
                    </div>
                </div>

                <div class="gallery-card-body">
                    <div class="gallery-card-desc">${escapeHtml(item.description)}</div>
                    <div class="gallery-card-tags">${tagsHtml}</div>
                </div>

                <div class="gallery-card-footer">
                    <button class="gallery-preview-btn" data-action="preview" data-id="${escapeHtml(item.id)}">
                        🛡️ Preview Permissions
                    </button>
                    <div class="gallery-card-actions">
                        ${item.status === 'installed'
                            ? `<button class="gallery-action-btn btn-update" data-action="update" data-id="${escapeHtml(item.id)}" title="Update to latest">Update</button>
                               <button class="gallery-action-btn btn-remove" data-action="remove" data-id="${escapeHtml(item.id)}" title="Remove or disable">Remove</button>`
                            : `<button class="gallery-action-btn btn-install" data-action="install" data-id="${escapeHtml(item.id)}">Install</button>`
                        }
                    </div>
                </div>
            `;

            grid.appendChild(card);
        });

        // Attach action handlers
        grid.querySelectorAll("[data-action]").forEach(btn => {
            btn.addEventListener("click", handleCardAction);
        });
    }

    async function handleCardAction(e) {
        e.stopPropagation();
        const btn = e.currentTarget;
        const action = btn.dataset.action;
        const id = btn.dataset.id;
        const item = galleryItems.find(i => i.id === id);

        if (!item) return;

        if (action === "preview") {
            openPermissionPreview(item);
        } else if (action === "install") {
            await executeItemAction(item, "install", btn);
        } else if (action === "update") {
            await executeItemAction(item, "update", btn);
        } else if (action === "remove") {
            await executeItemAction(item, "remove", btn);
        }
    }

    async function executeItemAction(item, action, btn) {
        const origText = btn.textContent;
        btn.disabled = true;
        btn.textContent = action === "install" ? "Installing..." : action === "update" ? "Updating..." : "Removing...";

        try {
            const t = getToken();
            const url = t
                ? `/api/oblivion/gallery/${encodeURIComponent(item.id)}/${action}?t=${encodeURIComponent(t)}`
                : `/api/oblivion/gallery/${encodeURIComponent(item.id)}/${action}`;
            const res = await fetch(url, {
                method: "POST",
                headers: authHeaders()
            });
            if (!res.ok) {
                const errJson = await res.json().catch(() => ({}));
                throw new Error(errJson.error || `Failed to ${action} ${item.name}`);
            }

            const updated = await res.json();
            const idx = galleryItems.findIndex(i => i.id === item.id);
            if (idx !== -1) {
                galleryItems[idx] = updated;
            }
            renderGallery();

            if (selectedItem && selectedItem.id === item.id) {
                closePermissionPreview();
            }

            showToast(`Successfully ${action === "install" ? "installed" : action === "update" ? "updated" : "removed"} ${item.display_name}`);
        } catch (err) {
            console.error(`Error during ${action}:`, err);
            alert(`Error: ${err.message}`);
            btn.disabled = false;
            btn.textContent = origText;
        }
    }

    function openPermissionPreview(item) {
        selectedItem = item;
        const modal = $("permissionPreviewModal");
        const body = $("permission-preview-body");
        const title = $("permission-preview-title");
        const sub = $("permission-preview-sub");
        const installBtn = $("perm-install-btn");

        if (!modal || !body) return;

        if (title) title.textContent = `Permissions: ${item.display_name}`;
        if (sub) sub.textContent = `${item.item_type.toUpperCase()} • ${item.category} • Licensed under ${item.license || "MIT"}`;

        const isSkill = item.item_type === "skill";
        let toolsHtml = "";
        if (item.tools_required && item.tools_required.length > 0) {
            toolsHtml = `
                <div class="perm-tools-section">
                    <div class="perm-section-title">Tools &amp; Capabilities Invoked</div>
                    <div class="perm-tools-chips">
                        ${item.tools_required.map(t => `<span class="perm-tool-chip"><code>${escapeHtml(t)}</code></span>`).join("")}
                    </div>
                </div>`;
        }

        const permsHtml = item.permissions.map(p => {
            const levelClass = p.level === "risky" ? "level-risky" : p.level === "safe" ? "level-safe" : "level-moderate";
            return `
                <div class="perm-preview-row">
                    <div class="perm-row-left">
                        <span class="perm-level-badge ${levelClass}">${escapeHtml(p.level.toUpperCase())}</span>
                        <span class="perm-category-tag">${escapeHtml(p.category)}</span>
                    </div>
                    <div class="perm-row-right">
                        <div class="perm-item-name">${escapeHtml(p.name)}</div>
                        <div class="perm-item-desc">${escapeHtml(p.description)}</div>
                    </div>
                </div>`;
        }).join("");

        body.innerHTML = `
            <div class="perm-preview-container">
                <div class="perm-meta-banner">
                    <div class="perm-banner-desc">${escapeHtml(item.description)}</div>
                </div>
                ${toolsHtml}
                <div class="perm-list-section">
                    <div class="perm-section-title">What this ${item.item_type} is allowed to do</div>
                    <div class="perm-rows-list">
                        ${permsHtml}
                    </div>
                </div>
            </div>`;

        if (installBtn) {
            if (item.status === "installed") {
                installBtn.textContent = "Reinstall / Update";
                installBtn.className = "mem-btn mem-btn-primary";
                installBtn.onclick = () => executeItemAction(item, "update", installBtn);
            } else {
                installBtn.textContent = "Grant Permissions & Install";
                installBtn.className = "mem-btn mem-btn-primary";
                installBtn.onclick = () => executeItemAction(item, "install", installBtn);
            }
        }

        modal.classList.add("active");
    }

    function closePermissionPreview() {
        const modal = $("permissionPreviewModal");
        if (modal) modal.classList.remove("active");
        selectedItem = null;
    }

    function openGallery() {
        const loader = document.getElementById("loader");
        if (loader) loader.classList.add("hide");
        const modal = $("galleryModal");
        if (!modal) return;
        modal.classList.add("active");
        loadGallery();
    }

    function closeGallery() {
        const modal = $("galleryModal");
        if (!modal) return;
        modal.classList.remove("active");
        closePermissionPreview();
    }

    function showToast(msg) {
        let toast = $("gallery-toast");
        if (!toast) {
            toast = document.createElement("div");
            toast.id = "gallery-toast";
            toast.className = "gallery-toast";
            document.body.appendChild(toast);
        }
        toast.textContent = msg;
        toast.classList.add("show");
        setTimeout(() => toast.classList.remove("show"), 3200);
    }

    function initGallery() {
        // Dock buttons
        document.querySelectorAll('.dock-app-btn[data-action="skills"], .dock-app-btn[data-action="gallery"]').forEach(btn => {
            btn.addEventListener("click", (e) => {
                e.preventDefault();
                openGallery();
            });
        });

        // Close modal buttons
        const closeBtn = $("close-gallery-modal-btn");
        if (closeBtn) closeBtn.addEventListener("click", closeGallery);

        const closePermBtn = $("close-perm-modal-btn");
        if (closePermBtn) closePermBtn.addEventListener("click", closePermissionPreview);

        const closePermFooterBtn = $("close-perm-footer-btn");
        if (closePermFooterBtn) closePermFooterBtn.addEventListener("click", closePermissionPreview);

        // Refresh button
        const refreshBtn = $("gallery-refresh-btn");
        if (refreshBtn) {
            refreshBtn.addEventListener("click", () => {
                galleryItems = [];
                loadGallery();
            });
        }

        // Search input
        const searchInput = $("gallery-search-input");
        if (searchInput) {
            searchInput.addEventListener("input", (e) => {
                searchQuery = e.target.value;
                renderGallery();
            });
        }

        // Tabs
        document.querySelectorAll(".gallery-tab-btn").forEach(tab => {
            tab.addEventListener("click", () => {
                document.querySelectorAll(".gallery-tab-btn").forEach(t => t.classList.remove("active"));
                tab.classList.add("active");
                activeTab = tab.dataset.tab;
                renderGallery();
            });
        });

        // Keyboard Escape
        document.addEventListener("keydown", (e) => {
            if (e.key === "Escape") {
                const permModal = $("permissionPreviewModal");
                if (permModal && permModal.classList.contains("active")) {
                    closePermissionPreview();
                    e.stopPropagation();
                    return;
                }
                const modal = $("galleryModal");
                if (modal && modal.classList.contains("active")) {
                    closeGallery();
                }
            }
        });
        // Auto-open via URL parameters or hash
        const params = new URLSearchParams(window.location.search);
        if (params.get("theme")) {
            document.body.setAttribute("data-theme", params.get("theme"));
        }
        if (params.get("gallery") === "1" || window.location.hash.includes("gallery")) {
            openGallery();
            if (params.get("tab")) {
                activeTab = params.get("tab");
                document.querySelectorAll(".gallery-tab-btn").forEach(t => {
                    t.classList.toggle("active", t.dataset.tab === activeTab);
                });
            }
            if (params.get("perm")) {
                const targetPerm = params.get("perm");
                setTimeout(() => {
                    const item = galleryItems.find(i => i.name === targetPerm || i.id === targetPerm || i.id === `skill:${targetPerm}`);
                    if (item) openPermissionPreview(item);
                }, 300);
            }
        }
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", initGallery);
    } else {
        initGallery();
    }

    window.openGalleryModal = openGallery;
    window.closeGalleryModal = closeGallery;
})();
