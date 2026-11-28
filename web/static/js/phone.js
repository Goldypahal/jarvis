/**
 * Jarvis Desktop - Phone Link & QR Pairing (Month 10)
 * Allows desktop user to generate a pairing QR code, inspect paired mobile devices,
 * and revoke access.
 */

(function () {
    const modal = document.getElementById('phonePairModal');
    const closeBtn = document.getElementById('close-phone-modal-btn');
    const refreshBtn = document.getElementById('phone-refresh-btn');
    const dockBtn = document.getElementById('open-phone-dock-btn');
    const qrContainer = document.getElementById('phone-qr-container');
    const pairingCodeEl = document.getElementById('phone-pairing-code');
    const pairingUrlEl = document.getElementById('phone-pairing-url');
    const devicesList = document.getElementById('phone-devices-list');
    const countBadge = document.getElementById('phone-devices-count-badge');

    function getToken() {
        let t = window.JARVIS_TOKEN || '';
        if (!t) {
            const hash = window.location.hash || '';
            const m = hash.match(/[#&]t=([a-f0-9]+)/i);
            if (m) t = m[1];
        }
        if (!t) {
            const params = new URLSearchParams(window.location.search);
            t = params.get('t') || '';
        }
        return t || window.Oblivion?.token || (window.oblivionState && window.oblivionState.token) || '';
    }

    function getAuthHeaders() {
        const token = getToken();
        const headers = {
            'Content-Type': 'application/json'
        };
        if (token) {
            headers['x-oblivion-token'] = token;
            headers['X-Jarvis-Token'] = token;
        }
        return headers;
    }

    function openModal() {
        if (!modal) return;
        modal.classList.add('active');
        loadPairingData();
    }

    function closeModal() {
        if (!modal) return;
        modal.classList.remove('active');
    }

    if (closeBtn) closeBtn.addEventListener('click', closeModal);
    if (dockBtn) {
        dockBtn.addEventListener('click', (e) => {
            e.preventDefault();
            e.stopPropagation();
            openModal();
        });
    }

    // Also support global modal escape key
    window.addEventListener('keydown', function (e) {
        if (e.key === 'Escape' && modal && modal.classList.contains('active')) {
            closeModal();
        }
    });

    if (refreshBtn) {
        refreshBtn.addEventListener('click', loadPairingData);
    }

    async function loadPairingData() {
        await Promise.all([fetchQR(), fetchStatus()]);
    }

    async function fetchQR() {
        if (!qrContainer) return;
        qrContainer.innerHTML = '<span style="color: #666; font-size: 13px;">Generating QR...</span>';
        try {
            const token = getToken();
            const url = token ? `/api/oblivion/phone/qr?t=${encodeURIComponent(token)}` : '/api/oblivion/phone/qr';
            const res = await fetch(url, {
                headers: getAuthHeaders()
            });
            if (!res.ok) {
                qrContainer.innerHTML = '<span style="color: var(--err-color, #f85149); font-size: 12px;">Failed to generate QR</span>';
                return;
            }
            const data = await res.json();
            if (data.svg) {
                qrContainer.innerHTML = data.svg;
                const svgEl = qrContainer.querySelector('svg');
                if (svgEl) {
                    svgEl.style.width = '100%';
                    svgEl.style.height = '100%';
                    svgEl.style.display = 'block';
                }
            }
            if (pairingCodeEl && data.code) {
                pairingCodeEl.textContent = data.code;
            }
            if (pairingUrlEl && data.url) {
                pairingUrlEl.href = data.url;
                pairingUrlEl.textContent = data.url;
            }
        } catch (e) {
            qrContainer.innerHTML = '<span style="color: var(--err-color, #f85149); font-size: 12px;">Connection error</span>';
        }
    }

    async function fetchStatus() {
        if (!devicesList) return;
        try {
            const token = getToken();
            const url = token ? `/api/oblivion/phone/status?t=${encodeURIComponent(token)}` : '/api/oblivion/phone/status';
            const res = await fetch(url, {
                headers: getAuthHeaders()
            });
            if (!res.ok) return;
            const data = await res.json();
            renderDevices(data.devices || []);
            if (countBadge) {
                const count = (data.devices || []).length;
                countBadge.textContent = count === 1 ? '1 device' : `${count} devices`;
            }
        } catch (e) {
            console.warn('Error fetching phone status:', e);
        }
    }

    function renderDevices(devices) {
        devicesList.innerHTML = '';
        if (devices.length === 0) {
            devicesList.innerHTML = '<div style="color: var(--text-muted); font-size: 13px;">No mobile devices paired yet.</div>';
            return;
        }

        devices.forEach(dev => {
            const row = document.createElement('div');
            row.style.cssText = 'display: flex; align-items: center; justify-content: space-between; padding: 10px 14px; background: rgba(255,255,255,0.03); border: 1px solid var(--border-color); border-radius: 8px;';
            const pairedTime = dev.paired_at ? new Date(dev.paired_at).toLocaleDateString() : '';
            row.innerHTML = `
                <div style="display: flex; align-items: center; gap: 10px;">
                    <span style="font-size: 18px;">📱</span>
                    <div>
                        <div style="font-weight: 600; font-size: 13px;">${escapeHtml(dev.name || 'Mobile Phone')}</div>
                        <div style="font-size: 11px; color: var(--text-muted); font-family: var(--font-mono);">${escapeHtml(dev.id)} · Paired ${pairedTime}</div>
                    </div>
                </div>
                <button class="mem-btn unpair-btn" style="color: #f85149; border-color: rgba(248,81,73,0.3); font-size: 12px; padding: 4px 10px;" data-id="${dev.id}">Unpair</button>
            `;

            row.querySelector('.unpair-btn').addEventListener('click', () => unpairDevice(dev.id));
            devicesList.appendChild(row);
        });
    }

    async function unpairDevice(deviceId) {
        if (!confirm('Revoke access for this mobile device?')) return;
        try {
            const token = getToken();
            const url = token ? `/api/oblivion/phone/unpair?t=${encodeURIComponent(token)}` : '/api/oblivion/phone/unpair';
            const res = await fetch(url, {
                method: 'POST',
                headers: getAuthHeaders(),
                body: JSON.stringify({ device_id: deviceId })
            });
            if (res.ok) {
                fetchStatus();
            }
        } catch (e) {
            alert('Failed to unpair device: ' + e.message);
        }
    }

    function escapeHtml(str) {
        const div = document.createElement('div');
        div.textContent = str;
        return div.innerHTML;
    }

    // Expose API globally
    window.JarvisPhone = {
        open: openModal,
        close: closeModal,
        refresh: loadPairingData
    };
})();
