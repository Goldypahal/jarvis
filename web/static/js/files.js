// Jarvis Workspace Files & Knowledge Collections Manager (B7 & Month 7)
// Manages the #filesModal and #addCollectionModal windows:
// - Knowledge Collections (Research Papers, Documents, custom folders, indexing, and citations)
// - Workspace Files (real files created and modified in the workspace)

(function () {
    let currentTab = 'collections';
    let collectionsData = [];
    let activeCollection = null;
    let filesData = [];
    let activeFilter = 'all';

    function getToken() {
        return document.querySelector('meta[name="jarvis-token"]')?.content
            || window.Oblivion?.token
            || new URLSearchParams(window.location.search).get('t')
            || window.JARVIS_TOKEN
            || '';
    }

    function authHeaders() {
        const token = getToken();
        return {
            'Content-Type': 'application/json',
            ...(token ? { 'X-Jarvis-Token': token, 'x-oblivion-token': token } : {})
        };
    }

    function init() {
        const modal = document.getElementById('filesModal');
        const closeBtn = document.getElementById('close-files-modal-btn');
        const searchInput = document.getElementById('files-search-input');
        const filterPills = document.querySelectorAll('.files-pill');
        const tabBtns = document.querySelectorAll('.files-tab-btn');

        if (closeBtn && modal) {
            closeBtn.addEventListener('click', () => modal.classList.remove('active'));
        }

        if (modal) {
            modal.addEventListener('click', (e) => {
                if (e.target === modal) modal.classList.remove('active');
            });
        }

        tabBtns.forEach(btn => {
            btn.addEventListener('click', () => {
                switchTab(btn.dataset.tab);
            });
        });

        // Collections toolbar & search
        const colSearchInput = document.getElementById('collections-search-input');
        const colSearchClear = document.getElementById('collections-search-clear');
        let searchDebounce = null;
        if (colSearchInput) {
            colSearchInput.addEventListener('input', () => {
                const q = colSearchInput.value.trim();
                if (colSearchClear) colSearchClear.style.display = q ? 'block' : 'none';
                clearTimeout(searchDebounce);
                searchDebounce = setTimeout(() => {
                    searchCollections(q);
                }, 200);
            });
        }
        if (colSearchClear && colSearchInput) {
            colSearchClear.addEventListener('click', () => {
                colSearchInput.value = '';
                colSearchClear.style.display = 'none';
                searchCollections('');
            });
        }

        // Add collection modal wiring
        const addColBtn = document.getElementById('add-collection-btn');
        const addCustomDesktopBtn = document.getElementById('add-custom-icon-btn');
        const addColModal = document.getElementById('addCollectionModal');
        const closeAddColBtn = document.getElementById('close-add-collection-btn');
        const cancelAddColBtn = document.getElementById('cancel-add-col-btn');
        const submitAddColBtn = document.getElementById('submit-add-col-btn');

        if (addColBtn) addColBtn.addEventListener('click', () => openAddCollectionModal());
        if (addCustomDesktopBtn) addCustomDesktopBtn.addEventListener('click', () => openAddCollectionModal());
        if (closeAddColBtn && addColModal) closeAddColBtn.addEventListener('click', () => closeAddCollectionModal());
        if (cancelAddColBtn && addColModal) cancelAddColBtn.addEventListener('click', () => closeAddCollectionModal());
        if (submitAddColBtn) submitAddColBtn.addEventListener('click', () => submitAddCollection());

        // Collection detail controls
        const closeDetailBtn = document.getElementById('close-detail-btn');
        if (closeDetailBtn) {
            closeDetailBtn.addEventListener('click', () => {
                hideCollectionDetail();
            });
        }

        const detailReindexBtn = document.getElementById('detail-reindex-btn');
        if (detailReindexBtn) {
            detailReindexBtn.addEventListener('click', () => {
                if (activeCollection) reindexCollection(activeCollection.id);
            });
        }

        const detailDeleteBtn = document.getElementById('detail-delete-btn');
        if (detailDeleteBtn) {
            detailDeleteBtn.addEventListener('click', () => {
                if (activeCollection && confirm(`Are you sure you want to delete collection "${activeCollection.name}"?`)) {
                    deleteCollection(activeCollection.id);
                }
            });
        }

        // Workspace files search & filter
        if (searchInput) {
            searchInput.addEventListener('input', () => renderFiles());
        }

        filterPills.forEach(pill => {
            pill.addEventListener('click', () => {
                filterPills.forEach(p => p.classList.remove('active'));
                pill.classList.add('active');
                activeFilter = pill.dataset.filter || 'all';
                renderFiles();
            });
        });

        // Load initial data
        loadCollections();
        loadFiles();
    }

    function switchTab(tab) {
        currentTab = tab || 'collections';
        document.querySelectorAll('.files-tab-btn').forEach(b => {
            b.classList.toggle('active', b.dataset.tab === currentTab);
        });

        const collectionsPanel = document.getElementById('collections-view-panel');
        const workspacePanel = document.getElementById('workspace-files-panel');
        const countBadge = document.getElementById('files-modal-count-badge');

        if (collectionsPanel && workspacePanel) {
            if (currentTab === 'collections') {
                collectionsPanel.style.display = 'flex';
                workspacePanel.style.display = 'none';
                if (countBadge) countBadge.textContent = `${collectionsData.length} collections`;
            } else {
                collectionsPanel.style.display = 'none';
                workspacePanel.style.display = 'flex';
                if (countBadge) countBadge.textContent = `${filesData.length} files`;
            }
        }
    }

    // ---------- Collections API & Rendering ----------

    async function loadCollections() {
        try {
            const token = getToken();
            const url = token ? `/api/oblivion/collections?t=${encodeURIComponent(token)}` : '/api/oblivion/collections';
            const res = await fetch(url, { headers: authHeaders() });
            if (res.ok) {
                collectionsData = await res.json();

                // If no collections exist yet, seed default Research Papers and Documents
                if (collectionsData.length === 0) {
                    await seedDefaultCollections();
                    return;
                }

                renderCollections();
                updateDesktopCollectionIcons();
            } else {
                renderCollectionsError('Could not load knowledge collections.');
            }
        } catch (err) {
            console.error('Error loading collections:', err);
            renderCollectionsError('Failed to fetch knowledge collections.');
        }
    }

    async function seedDefaultCollections() {
        try {
            // Seed Research Papers
            const res1 = await fetch('/api/oblivion/collections', {
                method: 'POST',
                headers: authHeaders(),
                body: JSON.stringify({ name: 'Research Papers', folder_path: 'docs' })
            });
            if (res1.ok) {
                const c1 = await res1.json();
                fetch(`/api/oblivion/collections/${c1.id}/index`, { method: 'POST', headers: authHeaders() }).catch(() => {});
            }

            // Seed Documents Shared
            const res2 = await fetch('/api/oblivion/collections', {
                method: 'POST',
                headers: authHeaders(),
                body: JSON.stringify({ name: 'Documents Shared', folder_path: 'docs' })
            });
            if (res2.ok) {
                const c2 = await res2.json();
                fetch(`/api/oblivion/collections/${c2.id}/index`, { method: 'POST', headers: authHeaders() }).catch(() => {});
            }

            // Reload
            const listRes = await fetch('/api/oblivion/collections', { headers: authHeaders() });
            if (listRes.ok) {
                collectionsData = await listRes.json();
                renderCollections();
                updateDesktopCollectionIcons();
            }
        } catch (err) {
            console.error('Error seeding default collections:', err);
        }
    }

    function renderCollections() {
        const grid = document.getElementById('collections-cards-grid');
        const countBadge = document.getElementById('files-modal-count-badge');
        if (!grid) return;

        if (countBadge && currentTab === 'collections') {
            countBadge.textContent = `${collectionsData.length} collections`;
        }

        if (collectionsData.length === 0) {
            grid.innerHTML = `
                <div class="files-empty-state">
                    <div class="empty-icon">📁</div>
                    <div class="empty-text">No collections yet. Click "+ Add Collection" to index any folder on your computer.</div>
                </div>
            `;
            return;
        }

        grid.innerHTML = collectionsData.map(col => {
            const isIndexing = col.status === 'indexing';
            const icon = col.name.toLowerCase().includes('paper') ? '📄' : '📁';
            const lastIndexed = col.last_indexed_at ? formatDate(col.last_indexed_at) : 'Never';

            return `
                <div class="collection-card" data-col-id="${escapeHtml(col.id)}">
                    <div class="col-card-head">
                        <div class="col-card-title-group">
                            <span class="col-card-icon">${icon}</span>
                            <div class="col-card-name" title="${escapeHtml(col.name)}">${escapeHtml(col.name)}</div>
                        </div>
                        <span class="col-status-pill ${isIndexing ? 'indexing' : 'idle'}">
                            ${isIndexing ? '🔄 Indexing...' : '✓ Indexed'}
                        </span>
                    </div>
                    <div class="col-card-path" title="${escapeHtml(col.folder_path)}">📁 ${escapeHtml(col.folder_path)}</div>
                    <div class="col-card-stats">
                        <span>${col.file_count || 0} document(s)</span>
                        <span>·</span>
                        <span>Updated: ${lastIndexed}</span>
                    </div>
                    <div class="col-card-actions">
                        <button class="file-action-btn view-col-docs-btn" data-id="${escapeHtml(col.id)}">Browse Files</button>
                        <button class="file-action-btn reindex-col-btn" data-id="${escapeHtml(col.id)}">🔄 Re-index</button>
                        <button class="file-action-btn danger delete-col-btn" data-id="${escapeHtml(col.id)}" title="Delete collection">🗑️</button>
                    </div>
                </div>
            `;
        }).join('');

        // Attach action handlers
        grid.querySelectorAll('.view-col-docs-btn').forEach(btn => {
            btn.addEventListener('click', () => {
                const colId = btn.dataset.id;
                const col = collectionsData.find(c => c.id === colId);
                if (col) showCollectionDetail(col);
            });
        });

        grid.querySelectorAll('.reindex-col-btn').forEach(btn => {
            btn.addEventListener('click', (e) => {
                e.stopPropagation();
                reindexCollection(btn.dataset.id);
            });
        });

        grid.querySelectorAll('.delete-col-btn').forEach(btn => {
            btn.addEventListener('click', (e) => {
                e.stopPropagation();
                const col = collectionsData.find(c => c.id === btn.dataset.id);
                if (col && confirm(`Are you sure you want to delete collection "${col.name}"?`)) {
                    deleteCollection(col.id);
                }
            });
        });
    }

    function renderCollectionsError(msg) {
        const grid = document.getElementById('collections-cards-grid');
        if (grid) {
            grid.innerHTML = `
                <div class="files-empty-state">
                    <div class="empty-icon">⚠️</div>
                    <div class="empty-text">${escapeHtml(msg)}</div>
                </div>
            `;
        }
    }

    async function showCollectionDetail(col) {
        activeCollection = col;
        const grid = document.getElementById('collections-cards-grid');
        const detailSec = document.getElementById('collection-detail-section');
        const nameEl = document.getElementById('detail-collection-name');
        const pathEl = document.getElementById('detail-collection-path');
        const docsList = document.getElementById('collection-docs-list');

        if (grid) grid.style.display = 'none';
        if (detailSec) detailSec.style.display = 'flex';
        if (nameEl) nameEl.textContent = col.name;
        if (pathEl) pathEl.textContent = `Path: ${col.folder_path}`;

        if (docsList) {
            docsList.innerHTML = `
                <div class="files-empty-state">
                    <div class="empty-text">Loading indexed documents...</div>
                </div>
            `;
        }

        try {
            const token = getToken();
            const url = token
                ? `/api/oblivion/collections/${col.id}/documents?t=${encodeURIComponent(token)}`
                : `/api/oblivion/collections/${col.id}/documents`;
            const res = await fetch(url, { headers: authHeaders() });
            if (res.ok) {
                const docs = await res.json();
                renderCollectionDocs(docs);
            } else {
                if (docsList) docsList.innerHTML = `<div class="files-empty-state"><div class="empty-text">Could not load documents.</div></div>`;
            }
        } catch (err) {
            console.error('Error loading collection documents:', err);
            if (docsList) docsList.innerHTML = `<div class="files-empty-state"><div class="empty-text">Failed to fetch documents.</div></div>`;
        }
    }

    function hideCollectionDetail() {
        activeCollection = null;
        const grid = document.getElementById('collections-cards-grid');
        const detailSec = document.getElementById('collection-detail-section');
        if (grid) grid.style.display = 'grid';
        if (detailSec) detailSec.style.display = 'none';
    }

    function renderCollectionDocs(docs) {
        const docsList = document.getElementById('collection-docs-list');
        if (!docsList) return;

        if (docs.length === 0) {
            docsList.innerHTML = `
                <div class="files-empty-state">
                    <div class="empty-icon">📄</div>
                    <div class="empty-text">No indexed documents found in this folder yet. Click "🔄 Re-index" above to parse supported files.</div>
                </div>
            `;
            return;
        }

        docsList.innerHTML = docs.map(d => {
            const extIcon = getDocExtIcon(d.file_type || d.file_name);
            const chunksInfo = d.total_chunks ? `${d.total_chunks} chunk(s)` : '';
            const sizeInfo = d.file_size ? formatBytes(d.file_size) : '';
            const metaParts = [chunksInfo, sizeInfo, formatDate(d.mtime)].filter(Boolean).join(' · ');

            return `
                <div class="collection-doc-item">
                    <div class="doc-item-left">
                        <span class="file-card-icon">${extIcon}</span>
                        <div class="doc-item-info">
                            <div class="doc-item-title" title="${escapeHtml(d.file_path)}">${escapeHtml(d.file_name)}</div>
                            <div class="doc-item-meta">${metaParts}</div>
                        </div>
                    </div>
                    <div class="file-card-actions">
                        <button class="file-action-btn open-file-btn" title="Open with OS default application" data-path="${escapeHtml(d.file_path)}">Open</button>
                        <button class="file-action-btn view-file-btn" title="Inspect with Oblivion" data-path="${escapeHtml(d.file_path)}">Inspect</button>
                    </div>
                </div>
            `;
        }).join('');

        // Wire Open & Inspect buttons
        docsList.querySelectorAll('.open-file-btn').forEach(btn => {
            btn.addEventListener('click', (e) => {
                e.stopPropagation();
                const path = btn.dataset.path;
                if (window.Oblivion?.openFile) {
                    window.Oblivion.openFile(path);
                } else {
                    fetch('/api/oblivion/files/open', {
                        method: 'POST',
                        headers: authHeaders(),
                        body: JSON.stringify({ path })
                    });
                }
            });
        });

        docsList.querySelectorAll('.view-file-btn').forEach(btn => {
            btn.addEventListener('click', (e) => {
                e.stopPropagation();
                const path = btn.dataset.path;
                const modal = document.getElementById('filesModal');
                if (modal) modal.classList.remove('active');
                if (window.openSplitModalWithContext) {
                    window.openSplitModalWithContext(`Read and inspect workspace file: ${path}`);
                }
            });
        });
    }

    function getDocExtIcon(filenameOrType) {
        const lower = (filenameOrType || '').toLowerCase();
        if (lower.endsWith('.pdf') || lower === 'pdf') return '📄';
        if (lower.endsWith('.docx') || lower.endsWith('.doc') || lower === 'docx') return '📝';
        if (lower.endsWith('.pptx') || lower.endsWith('.ppt') || lower === 'pptx') return '📊';
        if (lower.endsWith('.md') || lower === 'markdown') return '📑';
        return '📄';
    }

    async function reindexCollection(id) {
        try {
            const btn = document.querySelector(`.reindex-col-btn[data-id="${id}"]`) || document.getElementById('detail-reindex-btn');
            if (btn) {
                btn.textContent = '⏳ Indexing...';
                btn.disabled = true;
            }

            const res = await fetch(`/api/oblivion/collections/${id}/index`, {
                method: 'POST',
                headers: authHeaders()
            });

            if (btn) {
                btn.textContent = '🔄 Re-index';
                btn.disabled = false;
            }

            if (res.ok) {
                const stats = await res.json();
                await loadCollections();
                if (activeCollection && activeCollection.id === id) {
                    const updated = collectionsData.find(c => c.id === id);
                    if (updated) showCollectionDetail(updated);
                }
                if (window.Oblivion?.isOpen && window.Oblivion.isOpen()) {
                    // Small feedback toast
                }
            } else {
                alert('Re-indexing failed: ' + res.statusText);
            }
        } catch (err) {
            console.error('Error re-indexing collection:', err);
        }
    }

    async function deleteCollection(id) {
        try {
            const res = await fetch(`/api/oblivion/collections/${id}`, {
                method: 'DELETE',
                headers: authHeaders()
            });
            if (res.ok) {
                hideCollectionDetail();
                await loadCollections();
            } else {
                alert('Could not delete collection.');
            }
        } catch (err) {
            console.error('Error deleting collection:', err);
        }
    }

    async function searchCollections(query) {
        const resultsBox = document.getElementById('collections-search-results');
        const resultsList = document.getElementById('collections-search-items');
        if (!resultsBox || !resultsList) return;

        if (!query) {
            resultsBox.style.display = 'none';
            resultsList.innerHTML = '';
            return;
        }

        resultsBox.style.display = 'flex';
        resultsList.innerHTML = '<div class="empty-text">Searching documents with citations...</div>';

        try {
            const token = getToken();
            const colParam = activeCollection ? `&collection=${encodeURIComponent(activeCollection.id)}` : '';
            const url = token
                ? `/api/oblivion/collections/search?q=${encodeURIComponent(query)}${colParam}&t=${encodeURIComponent(token)}`
                : `/api/oblivion/collections/search?q=${encodeURIComponent(query)}${colParam}`;

            const res = await fetch(url, { headers: authHeaders() });
            if (res.ok) {
                const hits = await res.json();
                if (hits.length === 0) {
                    resultsList.innerHTML = `<div class="empty-text">No matches found for "${escapeHtml(query)}".</div>`;
                    return;
                }
                resultsList.innerHTML = hits.map(h => `
                    <div class="collection-search-hit">
                        <div class="hit-header">
                            <a href="#" class="citation-chip" data-path="${escapeHtml(h.file_path)}" title="Open file in system viewer">
                                ${escapeHtml(h.citation || h.file_name)}
                            </a>
                            <button class="file-action-btn open-file-btn" data-path="${escapeHtml(h.file_path)}">Open</button>
                        </div>
                        <div class="hit-snippet">${escapeHtml(h.snippet || h.content)}</div>
                    </div>
                `).join('');

                resultsList.querySelectorAll('.open-file-btn, .citation-chip').forEach(el => {
                    el.addEventListener('click', (e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        const p = el.dataset.path;
                        if (window.Oblivion?.openFile) {
                            window.Oblivion.openFile(p);
                        } else {
                            fetch('/api/oblivion/files/open', {
                                method: 'POST',
                                headers: authHeaders(),
                                body: JSON.stringify({ path: p })
                            });
                        }
                    });
                });
            } else {
                resultsList.innerHTML = '<div class="empty-text">Search failed.</div>';
            }
        } catch (err) {
            console.error('Error searching collections:', err);
            resultsList.innerHTML = '<div class="empty-text">Search error.</div>';
        }
    }

    function openAddCollectionModal() {
        const modal = document.getElementById('addCollectionModal');
        const err = document.getElementById('add-col-error');
        if (err) err.style.display = 'none';
        if (modal) {
            modal.classList.add('active');
            setTimeout(() => document.getElementById('new-col-name')?.focus(), 150);
        }
    }

    function closeAddCollectionModal() {
        const modal = document.getElementById('addCollectionModal');
        if (modal) modal.classList.remove('active');
    }

    async function submitAddCollection() {
        const nameInput = document.getElementById('new-col-name');
        const pathInput = document.getElementById('new-col-path');
        const errEl = document.getElementById('add-col-error');
        const submitBtn = document.getElementById('submit-add-col-btn');

        const name = (nameInput?.value || '').trim();
        const folder_path = (pathInput?.value || '').trim();

        if (!name || !folder_path) {
            if (errEl) {
                errEl.textContent = 'Please enter both a collection name and a folder path.';
                errEl.style.display = 'block';
            }
            return;
        }

        try {
            if (submitBtn) {
                submitBtn.disabled = true;
                submitBtn.textContent = 'Creating...';
            }
            if (errEl) errEl.style.display = 'none';

            const res = await fetch('/api/oblivion/collections', {
                method: 'POST',
                headers: authHeaders(),
                body: JSON.stringify({ name, folder_path })
            });

            if (res.ok) {
                const created = await res.json();
                // Trigger initial background indexing
                fetch(`/api/oblivion/collections/${created.id}/index`, {
                    method: 'POST',
                    headers: authHeaders()
                }).catch(() => {});

                if (nameInput) nameInput.value = '';
                if (pathInput) pathInput.value = '';
                closeAddCollectionModal();
                await loadCollections();
                openCollection(created.name);
            } else {
                const data = await res.json().catch(() => ({}));
                if (errEl) {
                    errEl.textContent = data.error || 'Failed to create collection.';
                    errEl.style.display = 'block';
                }
            }
        } catch (err) {
            console.error('Error creating collection:', err);
            if (errEl) {
                errEl.textContent = 'Network or server error creating collection.';
                errEl.style.display = 'block';
            }
        } finally {
            if (submitBtn) {
                submitBtn.disabled = false;
                submitBtn.textContent = 'Create & Index';
            }
        }
    }

    function updateDesktopCollectionIcons() {
        const container = document.getElementById('custom-collections-icons');
        if (!container) return;

        // Custom collections that are not standard Research Papers / Documents
        const customCols = collectionsData.filter(c => {
            const n = c.name.toLowerCase();
            return !n.includes('research paper') && !n.includes('document');
        });

        container.innerHTML = customCols.map(col => `
            <div class="desktop-icon-item custom-col-icon" data-col-id="${escapeHtml(col.id)}">
                <div class="icon-img-box"><svg viewBox="0 0 72 60" aria-hidden="true"><use href="#os-folder"/><use href="#g-doc" x="24" y="24" width="24" height="24"/></svg></div>
                <span class="icon-label" title="${escapeHtml(col.name)}">${escapeHtml(col.name)}</span>
            </div>
        `).join('');

        container.querySelectorAll('.custom-col-icon').forEach(item => {
            item.addEventListener('click', () => {
                openCollection(item.dataset.colId);
            });
        });
    }

    // ---------- Workspace Files Rendering ----------

    async function loadFiles() {
        try {
            const token = getToken();
            const url = token ? `/api/oblivion/dashboard?t=${encodeURIComponent(token)}` : '/api/oblivion/dashboard';
            const res = await fetch(url, { headers: authHeaders() });
            if (res.ok) {
                const data = await res.json();
                filesData = data.recent_files || [];
                renderFiles();
            } else {
                renderFilesError('Could not load workspace files.');
            }
        } catch (err) {
            console.error('Error loading files:', err);
            renderFilesError('Failed to fetch workspace files.');
        }
    }

    function formatBytes(bytes) {
        if (!bytes || bytes === 0) return '0 B';
        const k = 1024;
        const sizes = ['B', 'KB', 'MB', 'GB'];
        const i = Math.floor(Math.log(bytes) / Math.log(k));
        return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + ' ' + sizes[i];
    }

    function formatDate(secs) {
        if (!secs) return '';
        const d = new Date(secs * 1000);
        return d.toLocaleDateString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
    }

    function getCategoryIcon(cat) {
        switch (cat) {
            case 'paper': return '📄';
            case 'picture': return '🎨';
            case 'document': return '📁';
            case 'notebook': return '📓';
            case 'case-study': return '📂';
            case 'code': return '💻';
            default: return '📄';
        }
    }

    function renderFiles() {
        const container = document.getElementById('files-items-container');
        const badge = document.getElementById('files-modal-count-badge');
        const searchInput = document.getElementById('files-search-input');
        const query = (searchInput?.value || '').toLowerCase().trim();

        if (!container) return;

        let filtered = filesData;
        if (activeFilter && activeFilter !== 'all') {
            filtered = filtered.filter(f => f.category === activeFilter);
        }

        if (query) {
            filtered = filtered.filter(f =>
                f.name.toLowerCase().includes(query) || f.path.toLowerCase().includes(query)
            );
        }

        if (badge && currentTab === 'workspace') {
            badge.textContent = `${filtered.length} of ${filesData.length} files`;
        }

        if (filtered.length === 0) {
            container.innerHTML = `
                <div class="files-empty-state">
                    <div class="empty-icon">📁</div>
                    <div class="empty-text">${filesData.length === 0 ? 'No files created in workspace yet.' : 'No files match your search.'}</div>
                </div>
            `;
            return;
        }

        container.innerHTML = filtered.map(f => `
            <div class="file-card-item" data-path="${escapeHtml(f.path)}">
                <div class="file-card-icon">${getCategoryIcon(f.category)}</div>
                <div class="file-card-info">
                    <div class="file-card-name" title="${escapeHtml(f.name)}">${escapeHtml(f.name)}</div>
                    <div class="file-card-path" title="${escapeHtml(f.path)}">${escapeHtml(f.path)}</div>
                    <div class="file-card-meta">
                        <span class="file-card-size">${formatBytes(f.size)}</span>
                        <span class="file-card-dot">·</span>
                        <span class="file-card-date">${formatDate(f.modified)}</span>
                        <span class="file-card-cat-badge">${escapeHtml(f.category)}</span>
                    </div>
                </div>
                <div class="file-card-actions">
                    <button class="file-action-btn open-file-btn" title="Open in default desktop viewer" data-path="${escapeHtml(f.path)}">Open</button>
                    <button class="file-action-btn view-file-btn" title="Inspect with Oblivion" data-path="${escapeHtml(f.path)}">Inspect</button>
                </div>
            </div>
        `).join('');

        // Attach action handlers
        container.querySelectorAll('.open-file-btn').forEach(btn => {
            btn.addEventListener('click', async (e) => {
                e.stopPropagation();
                const path = btn.dataset.path;
                if (window.Oblivion?.openFile) {
                    window.Oblivion.openFile(path);
                } else {
                    fetch('/api/oblivion/files/open', {
                        method: 'POST',
                        headers: authHeaders(),
                        body: JSON.stringify({ path })
                    });
                }
            });
        });

        container.querySelectorAll('.view-file-btn').forEach(btn => {
            btn.addEventListener('click', (e) => {
                e.stopPropagation();
                const path = btn.dataset.path;
                const modal = document.getElementById('filesModal');
                if (modal) modal.classList.remove('active');
                if (window.openSplitModalWithContext) {
                    window.openSplitModalWithContext(`Read and inspect workspace file: ${path}`);
                }
            });
        });
    }

    function renderFilesError(msg) {
        const container = document.getElementById('files-items-container');
        if (container) {
            container.innerHTML = `
                <div class="files-empty-state">
                    <div class="empty-icon">⚠️</div>
                    <div class="empty-text">${escapeHtml(msg)}</div>
                </div>
            `;
        }
    }

    function open(filter) {
        const modal = document.getElementById('filesModal');
        if (modal) {
            modal.classList.add('active');
            if (filter) {
                switchTab('workspace');
                activeFilter = filter;
                document.querySelectorAll('.files-pill').forEach(pill => {
                    pill.classList.toggle('active', pill.dataset.filter === filter);
                });
                renderFiles();
            } else {
                switchTab('collections');
                loadCollections();
            }
        }
    }

    function openWithFilter(filter) {
        open(filter);
    }

    function openCollection(nameOrId) {
        const modal = document.getElementById('filesModal');
        if (modal) modal.classList.add('active');
        switchTab('collections');

        const col = collectionsData.find(c =>
            c.id === nameOrId ||
            c.name.toLowerCase() === (nameOrId || '').toLowerCase() ||
            c.name.toLowerCase().includes((nameOrId || '').toLowerCase())
        );

        if (col) {
            showCollectionDetail(col);
        } else {
            hideCollectionDetail();
        }
    }

    function escapeHtml(str) {
        return (str || '').replace(/[&<>"']/g, function (m) {
            return {
                '&': '&amp;',
                '<': '&lt;',
                '>': '&gt;',
                '"': '&quot;',
                "'": '&#039;'
            }[m];
        });
    }

    document.addEventListener('DOMContentLoaded', init);

    window.FilesManager = {
        open,
        openWithFilter,
        openCollection,
        openAddCollectionModal,
        loadCollections,
        loadFiles
    };
})();
