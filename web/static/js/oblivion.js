// Oblivion panel for the Jarvis desktop.
//
// Opens from the dock's chat icon, the "Oblivion" item in the menu bar, or Ctrl+J
// (Cmd+J on a Mac). The Jarvis server starts the Oblivion agent the first time the
// panel opens (web/oblivion_bridge.py) and passes its live events through
// /api/oblivion/events. Everything here only talks to the Jarvis server.

(function () {
    "use strict";

    const COMMANDS = ["help", "undo", "models", "todo", "compact", "model ", "approval ", "clear", "session", "skills", "mcp", "screen", "image "];
    const CHIPS = [
        ["Explain this project", "How the code is organised and where to start", "Explain how this project is organised"],
        ["Review my changes", "Bugs and risks in what I have not committed yet", "/code-review the uncommitted changes"],
        ["Research a topic", "A cited report from several sources", "/deep-research "],
        ["Make a slide deck", "A PowerPoint file from a short brief", "/pptx "],
        ["Look at my screen", "Capture a screenshot and ask about it", "/screen "],
    ];

    const $ = (id) => document.getElementById(id);
    let panel, log, input, sendBtn;
    let imageTray, imageFileInput, attachBtn, screenBtn;
    let stagedImages = [];
    let splitModal, splitChat, splitInput, splitForm, splitApprovals, splitTools, splitTaskName, splitTasksBar, splitTasksList, splitModelPill, splitStatusPill;
    let splitBot = null, splitBotText = "";
    let es = null, phase = "idle";              // idle | starting | connected | failed
    let lastSeq = 0, everOpened = false;
    let state = null, modelLabel = "", busy = false, busySince = 0, unread = 0;
    let bot = null, botText = "", tools = [], helpers = null;
    const lanes = new Map(), approvals = new Map();

    function getToken() {
        const urlToken = new URLSearchParams(window.location.search).get('t');
        if (urlToken) return urlToken;
        const meta = document.querySelector('meta[name="jarvis-token"]')?.content;
        if (meta && meta !== "{{ jarvis_token }}") return meta;
        return window.JARVIS_TOKEN || "";
    }

    // ---------- helpers ----------
    function esc(s) { return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]); }
    function el(tag, cls, html) { const e = document.createElement(tag); if (cls) e.className = cls; if (html !== undefined) e.innerHTML = html; return e; }
    function nearBottom() { return log.scrollHeight - log.scrollTop - log.clientHeight < 120; }
    function add(node) { const stick = nearBottom(); log.querySelector(".ob-empty, .ob-setup, .ob-wait")?.remove(); log.appendChild(node); if (stick) log.scrollTop = log.scrollHeight; return node; }
    function keepBottom(fn) { const stick = nearBottom(); fn(); if (stick) log.scrollTop = log.scrollHeight; }
    function fmtK(n) { return n >= 1000 ? (n / 1000).toFixed(n >= 10000 ? 0 : 1) + "K" : String(n); }
    function shortModel(l) { return (l || "").split("/").slice(-1)[0]; }

    // Small, safe Markdown: everything is escaped first.
    function inline(s) {
        return s
            .replace(/`([^`]+)`/g, "<code>$1</code>")
            .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
            .replace(/(^|[\s(])\*([^*\s][^*]*)\*/g, "$1<em>$2</em>")
            .replace(/\[([^\]]+)\]\(file:\/\/+([^\s)]+)\)/g, '<a href="#" class="citation-chip" data-path="$2" title="Click to open file in system viewer">$1</a>')
            .replace(/\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g, '<a href="$2" target="_blank" rel="noopener noreferrer">$1</a>');
    }
    function md(src) {
        const lines = esc(src).split("\n"); let out = "", i = 0;
        while (i < lines.length) {
            const l = lines[i]; let m;
            if (/^```/.test(l)) { const b = []; i++; while (i < lines.length && !/^```/.test(lines[i])) b.push(lines[i++]); i++; out += "<pre><code>" + b.join("\n") + "</code></pre>"; continue; }
            if ((m = l.match(/^(#{1,3})\s+(.*)/))) { out += `<h${m[1].length}>${inline(m[2])}</h${m[1].length}>`; i++; continue; }
            if (/^\s*\|.*\|\s*$/.test(l) && i + 1 < lines.length && /^\s*\|[\s:|-]+\|\s*$/.test(lines[i + 1])) {
                const row = (r) => r.trim().replace(/^\||\|$/g, "").split("|").map((c) => inline(c.trim()));
                out += "<table><tr>" + row(l).map((c) => `<th>${c}</th>`).join("") + "</tr>"; i += 2;
                while (i < lines.length && /^\s*\|.*\|\s*$/.test(lines[i])) out += "<tr>" + row(lines[i++]).map((c) => `<td>${c}</td>`).join("") + "</tr>";
                out += "</table>"; continue;
            }
            if (/^\s*([-*+]|\d+[.)])\s+/.test(l)) {
                const ord = /^\s*\d/.test(l); out += ord ? "<ol>" : "<ul>";
                while (i < lines.length && /^\s*([-*+]|\d+[.)])\s+/.test(lines[i])) out += "<li>" + inline(lines[i++].replace(/^\s*([-*+]|\d+[.)])\s+/, "")) + "</li>";
                out += ord ? "</ol>" : "</ul>"; continue;
            }
            if (!l.trim()) { i++; continue; }
            const p = []; while (i < lines.length && lines[i].trim() && !/^(```|#{1,3}\s|\s*([-*+]|\d+[.)])\s)/.test(lines[i])) p.push(lines[i++]);
            out += "<p>" + inline(p.join("<br>")) + "</p>";
        }
        return out;
    }

    // ---------- open / close ----------
    function isOpen() { return panel.classList.contains("open"); }
    function open() {
        panel.classList.add("open"); panel.setAttribute("aria-hidden", "false");
        $("ob-menubar")?.classList.add("on");
        unread = 0; badge();
        setTimeout(() => input.focus(), 250);
        ensureStarted();
    }
    function close() {
        panel.classList.remove("open"); panel.setAttribute("aria-hidden", "true");
        $("ob-menubar")?.classList.remove("on"); $("ob-more").hidden = true;
    }
    function toggle() { isOpen() ? close() : open(); }
    function badge() { const b = $("ob-dock-badge"); if (!b) return; b.hidden = unread === 0; b.textContent = unread > 9 ? "9+" : String(unread); }

    // ---------- connection ----------
    function setPhase(p) {
        phase = p;
        const dot = $("ob-menubar-dot");
        if (dot) dot.className = "dot " + (p === "failed" ? "err" : busy ? "busy" : p === "connected" ? "ready" : "");
        subtitle();
    }
    function subtitle() {
        const s = $("ob-sub");
        if (phase === "starting") s.textContent = "Starting…";
        else if (phase === "failed") s.textContent = "Not running";
        else if (busy) s.textContent = `Working · ${Math.floor((Date.now() - busySince) / 1000)}s`;
        else if (phase === "connected") s.textContent = "Ready" + (modelLabel ? " · " + shortModel(modelLabel) : "");
        else s.textContent = "Not started";
    }
    setInterval(() => busy && subtitle(), 1000);

    async function ensureStarted() {
        if (phase === "starting" || phase === "connected") return;
        setPhase("starting");
        if (!log.children.length || log.querySelector(".ob-setup")) {
            log.innerHTML = '<div class="ob-wait"><div class="ob-spinner"></div><div class="ob-center">Starting Oblivion…</div></div>';
        }
        try {
            const r = await fetch("/api/oblivion/start", {
                method: "POST",
                headers: { "content-type": "application/json", "x-jarvis-token": getToken() },
                body: "{}"
            });
            const st = await r.json();
            if (st.running) connect();
            else showSetup(st.error || "Oblivion did not start.");
        } catch (e) {
            showSetup("The Jarvis server did not answer. Is python web/app.py still running?");
        }
    }

    function showSetup(msg) {
        setPhase("failed");
        if (es) { es.close(); es = null; }
        log.querySelector(".ob-wait")?.remove();
        log.querySelector(".ob-setup")?.remove();
        const box = el("div", "ob-setup", `<h4>Oblivion isn't running</h4><p>${esc(msg)}</p><button>Try again</button>`);
        box.querySelector("button").onclick = () => { box.remove(); phase = "idle"; ensureStarted(); };
        log.appendChild(box); log.scrollTop = log.scrollHeight;
    }

    function connect() {
        if (es) es.close();
        const tok = getToken();
        es = new EventSource("/api/oblivion/events" + (tok ? "?t=" + encodeURIComponent(tok) : ""));
        es.onopen = () => {
            setPhase("connected");
            if (everOpened) reset();   // a reconnect replays everything; start clean
            everOpened = true;
        };
        es.onmessage = (m) => {
            let e; try { e = JSON.parse(m.data); } catch { return; }
            if (!e.seq || e.seq <= lastSeq) return;
            lastSeq = e.seq; handle(e);
        };
        es.onerror = async () => {
            es.close(); es = null;
            await new Promise((r) => setTimeout(r, 1500));
            try {
                const st = await (await fetch("/api/oblivion/status", {
                    headers: { "x-jarvis-token": getToken() }
                })).json();
                if (st.running) connect(); else showSetup(st.error || "Oblivion stopped.");
            } catch { showSetup("Lost contact with the Jarvis server."); }
        };
    }

    function reset() {
        log.innerHTML = ""; bot = null; botText = ""; tools = []; helpers = null; lanes.clear();
        approvals.forEach((c) => c.remove()); approvals.clear(); lastSeq = 0;
    }

    async function post(path, body) {
        try {
            const r = await fetch("/api/oblivion/" + path, {
                method: "POST",
                headers: { "content-type": "application/json", "x-jarvis-token": getToken() },
                body: JSON.stringify(body || {})
            });
            if (r.status === 503) showSetup("Oblivion stopped. Press Try again to restart it.");
            return r.ok;
        } catch { return false; }
    }
    function clearStagedImages() {
        stagedImages = [];
        renderStagedImages();
    }

    function renderStagedImages() {
        if (!imageTray) return;
        imageTray.innerHTML = "";
        if (!stagedImages.length) {
            imageTray.hidden = true;
            autosize();
            return;
        }
        imageTray.hidden = false;
        stagedImages.forEach((img, idx) => {
            const chip = el("div", "ob-image-chip");
            const src = img.data_base64.startsWith("data:") ? img.data_base64 : `data:${img.mime_type};base64,${img.data_base64}`;
            chip.innerHTML = `<img src="${src}" alt="${esc(img.name || 'image')}" /><button type="button" class="ob-chip-remove" title="Remove image">✕</button>`;
            chip.querySelector(".ob-chip-remove").onclick = (ev) => {
                ev.stopPropagation();
                stagedImages.splice(idx, 1);
                renderStagedImages();
            };
            imageTray.appendChild(chip);
        });
        autosize();
    }

    function stageImageFile(file) {
        if (!file || !file.type.startsWith("image/")) return;
        const reader = new FileReader();
        reader.onload = () => {
            const res = reader.result;
            if (typeof res === "string") {
                const comma = res.indexOf(",");
                const b64 = comma !== -1 ? res.slice(comma + 1) : res;
                stagedImages.push({
                    mime_type: file.type || "image/png",
                    data_base64: b64,
                    name: file.name || "pasted_image.png"
                });
                renderStagedImages();
            }
        };
        reader.readAsDataURL(file);
    }

    function stageImage(mimeType, dataBase64, name) {
        let b64 = dataBase64 || "";
        const comma = b64.indexOf(",");
        if (comma !== -1) b64 = b64.slice(comma + 1);
        stagedImages.push({
            mime_type: mimeType || "image/png",
            data_base64: b64,
            name: name || "screenshot.png"
        });
        renderStagedImages();
    }

    async function lookAtScreen() {
        // Try browser getDisplayMedia first
        try {
            if (navigator.mediaDevices && typeof navigator.mediaDevices.getDisplayMedia === "function") {
                const stream = await navigator.mediaDevices.getDisplayMedia({ video: { displaySurface: "monitor" } });
                const video = document.createElement("video");
                video.srcObject = stream;
                await video.play();
                const canvas = document.createElement("canvas");
                canvas.width = video.videoWidth || 1920;
                canvas.height = video.videoHeight || 1080;
                const ctx = canvas.getContext("2d");
                ctx.drawImage(video, 0, 0, canvas.width, canvas.height);
                stream.getTracks().forEach((t) => t.stop());
                const dataUrl = canvas.toDataURL("image/png");
                stageImage("image/png", dataUrl, "screen.png");
                if (!input.value.trim() || input.value.trim().startsWith("/screen")) {
                    input.value = "Look at my screen and describe what you see.";
                }
                autosize();
                input.focus();
                return;
            }
        } catch (err) {
            console.warn("getDisplayMedia not available or cancelled:", err);
            if (err.name === "NotAllowedError" || err.name === "AbortError") {
                return;
            }
        }

        // Fallback to backend capture endpoint
        try {
            const resp = await fetch("/api/oblivion/screen/capture", {
                method: "POST",
                headers: { "content-type": "application/json", "x-jarvis-token": getToken() },
                body: "{}"
            });
            if (resp.ok) {
                const data = await resp.json();
                if (data.ok && data.image) {
                    stageImage(data.image.mime_type, data.image.data_base64, data.image.name || "screen.png");
                    if (!input.value.trim() || input.value.trim().startsWith("/screen")) {
                        input.value = "Look at my screen and describe what you see.";
                    }
                    autosize();
                    input.focus();
                    return;
                }
            }
        } catch (err) {
            console.error("Screen capture failed:", err);
        }
        note("Could not capture screen. Use the attach button 📎 or paste an image.", "warn");
    }

    function send(text, isVoice = false) {
        text = (text ?? input.value).trim();
        if (text === "/screen" || text.startsWith("/screen ")) {
            const customPrompt = text.slice(7).trim();
            lookAtScreen().then(() => {
                if (customPrompt) input.value = customPrompt;
                autosize();
            });
            return;
        }
        if (!text && stagedImages.length === 0) return;
        if (!text && stagedImages.length > 0) {
            text = "Describe this image.";
        }
        if (phase !== "connected") { ensureStarted(); return; }
        const payload = { text, voice: Boolean(isVoice) };
        if (stagedImages.length > 0) {
            payload.images = stagedImages.slice();
            clearStagedImages();
        }
        post("send", payload);
        input.value = "";
        autosize();
        hideSuggest();
    }

    // ---------- transcript ----------
    function empty() {
        if (log.querySelector(".ob-user, .ob-bot, .ob-info")) return;
        log.innerHTML = "";
        const box = el("div", "ob-empty", `<div class="ob-orb"></div><h3>How can I help?</h3><p>I can read and edit files in <b>${esc((state?.root || "").split(/[\\/]/).pop() || "this folder")}</b>, run commands, search the web and use skills.</p><div class="ob-chips"></div>`);
        const chips = box.querySelector(".ob-chips");
        for (const [t, sub, fill] of CHIPS) {
            const b = el("button", "", `${esc(t)}<small>${esc(sub)}</small>`);
            b.onclick = () => { input.value = fill; autosize(); input.focus(); if (!fill.endsWith(" ")) send(); else showSuggest(); };
            chips.appendChild(b);
        }
        log.appendChild(box);
    }
    function endBot() { if (bot) { bot.classList.remove("typing"); bot = null; botText = ""; } }
    function endSplitBot() { splitBot = null; splitBotText = ""; }
    function addSplitNote(msg, cls = "") {
        if (!splitTools) return;
        splitTools.querySelector(".split-empty-msg")?.remove();
        const n = el("div", "ob-note " + cls, `<span>${esc(msg)}</span>`);
        splitTools.appendChild(n);
        splitTools.scrollTop = splitTools.scrollHeight;
    }
    function onText(t) {
        if (!bot) { bot = add(el("div", "ob-bot typing")); botText = ""; }
        botText += t; keepBottom(() => { bot.innerHTML = md(botText); });
    }
    function counts(detail) { let a = 0, d = 0; for (const l of detail.split("\n")) { if (l.startsWith("+ ")) a++; else if (l.startsWith("- ")) d++; } return { a, d }; }
    function toolStart(e) {
        endBot();
        const { a, d } = counts(e.detail || "");
        const card = el("details", "ob-tool run");
        card.innerHTML = `<summary><span class="ic"></span><span class="nm">${esc(e.name)}</span><span class="sm">${esc(e.summary)}</span>${(a || d) ? `<span class="ct"><span class="a">+${a}</span> <span class="d">−${d}</span></span>` : ""}<span class="chev">▶</span></summary><div class="bd"></div>`;
        const bd = card.querySelector(".bd");
        if (e.detail) {
            if (e.name === "shell") bd.appendChild(el("pre", "", esc(e.detail)));
            else {
                bd.appendChild(el("div", "lb", e.name === "write_file" ? "New file" : "Change"));
                const df = el("div", "df");
                for (const l of e.detail.split("\n")) df.appendChild(el("div", l.startsWith("+ ") ? "a" : l.startsWith("- ") ? "d" : "", esc(l)));
                bd.appendChild(df);
            }
        }
        if ((e.name === "edit_file" || e.name === "write_file") && a + d <= 16) card.open = true;
        tools.push(card); add(card);
    }
    function finishTool(card, ok, mark) {
        card.classList.remove("run"); card.classList.add(ok ? "ok" : "err");
        card.querySelector(".ic").textContent = mark; tools = tools.filter((c) => c !== card);
    }
    function toolEnd(e) {
        const card = tools.find((c) => c.querySelector(".nm").textContent === e.name) || tools[0];
        if (!card) return;
        finishTool(card, !e.is_error, e.is_error ? "!" : "✓");
        if (e.output && e.name !== "todo") {
            const bd = card.querySelector(".bd");
            bd.appendChild(el("div", "lb", e.is_error ? "Error" : "Result"));
            bd.appendChild(el("pre", "", esc(e.output)));
        }
        if (e.is_error) card.open = true;
    }
    function note(text, cls = "", icon = "·") { endBot(); add(el("div", "ob-note " + cls, `<span>${icon}</span><span>${esc(text)}</span>`)); }

    function sub(e) {
        if (!helpers) helpers = add(el("div", "ob-helpers", '<div class="hd">Helpers working in parallel</div>'));
        let lane = lanes.get(e.index);
        if (!lane) {
            const row = el("div", "ob-lane", `<span class="n">${e.index + 1}</span><span class="t">${esc(e.label)}</span><span class="s">starting…</span>`);
            keepBottom(() => helpers.appendChild(row));
            lane = { row }; lanes.set(e.index, lane);
        }
        const ev = e.event; let s = null;
        if (ev.type === "tool_start") { s = `${ev.name} ${ev.summary}`; lane.row.classList.remove("done"); }
        else if (ev.type === "tool_end" && ev.is_error) s = "✗ " + (ev.preview || "").split("\n")[0];
        else if (ev.type === "waiting") s = `waiting ${ev.secs}s for the rate limit`;
        else if (ev.type === "text_end") { s = "finished"; lane.row.classList.add("done"); }
        if (s) lane.row.querySelector(".s").textContent = s;
    }

    function approval(e) {
        const card = el("div", "ob-sheet");
        card.dataset.approvalId = String(e.id);
        card.dataset.tool = e.tool || "";
        card.dataset.summary = e.summary || "";
        card.dataset.lowRisk = e.low_risk ? "true" : "false";

        const badge = e.low_risk
            ? `<div class="approval-risk-badge low-risk"><span class="risk-icon">🎙️</span> Voice approvable ("yes" / "no")</div>`
            : `<div class="approval-risk-badge high-risk"><span class="risk-icon">🔒</span> Manual click required (high-risk action)</div>`;

        card.innerHTML = `<div class="q">Allow ${esc(e.summary)}?</div><div class="w">Oblivion wants to use ${esc(e.tool)}</div>
            ${badge}
            <div class="acts"><button class="deny" data-a="no">Deny<kbd>N</kbd></button><button data-a="always">Always<kbd>A</kbd></button><button class="allow" data-a="yes">Allow<kbd>Y</kbd></button></div>`;
        card.querySelectorAll("button").forEach((b) => b.onclick = () => post("approve", { id: e.id, answer: b.dataset.a, source: "manual" }));
        approvals.set(e.id, card); $("ob-sheets").appendChild(card);
        if (!isOpen()) { open(); }
        setTimeout(() => card.querySelector(".allow").focus(), 300);

        if (window.JarvisVoice && typeof window.JarvisVoice.isSpeechEnabled === "function" && window.JarvisVoice.isSpeechEnabled()) {
            if (e.low_risk) {
                window.JarvisVoice.speakSentence("Approval requested for " + e.summary + ". Say yes to approve or no to decline.");
            } else {
                window.JarvisVoice.speakSentence("Approval requested for " + e.summary + ". This is a high-risk action; please confirm with a click in the panel.");
            }
        }
    }

    function renderTodos(items) {
        const box = $("ob-tasks");
        if (!items || !items.length) { box.hidden = true; return; }
        box.hidden = false;
        const done = items.filter((t) => t.status === "completed").length;
        $("ob-tasks-count").textContent = `${done}/${items.length}`;
        $("ob-tasks-bar").style.width = Math.round((done / items.length) * 100) + "%";
        const cur = items.find((t) => t.status === "in_progress");
        box.querySelector("summary span").textContent = cur ? cur.text : "Tasks";
        $("ob-tasks-list").innerHTML = items.map((t) => `<li class="${t.status}"><span class="m">${t.status === "completed" ? "✓" : t.status === "in_progress" ? "▸" : "○"}</span><span>${esc(t.text)}</span></li>`).join("");
    }

    function renderState(s) {
        state = s;
        document.querySelectorAll("#ob-seg button").forEach((b) => b.classList.toggle("on", b.dataset.mode === s.approval));
        renderTodos(s.todos);
        if (!log.children.length || log.querySelector(".ob-wait")) empty();
        renderMore();
    }

    function renderMore() {
        const m = $("ob-more"); if (!state) return;
        const models = state.models.map((x) => {
            const use = x.cooldown_secs ? `cooling ${x.cooldown_secs}s` : x.used_today != null ? `${x.used_today}${x.per_day ? "/" + x.per_day : ""}` : "";
            return `<div class="ob-model ${x.cooldown_secs ? "cool" : ""} ${x.label === modelLabel ? "cur" : ""}"><span class="l" title="${esc(x.label)}">${esc(shortModel(x.label))}</span><span class="u">${esc(use)}</span></div>`;
        }).join("");
        m.innerHTML = `
            <button data-cmd="/undo">Undo last changes <small>/undo</small></button>
            <button data-cmd="/compact">Free up memory <small>/compact</small></button>
            <button data-cmd="/skills">List skills <small>/skills</small></button>
            <button data-cmd="/computer">Computer Use status <small>/computer</small></button>
            <button data-cmd="/stop">Emergency Stop <small>/stop</small></button>
            <button data-cmd="/clear">New conversation <small>/clear</small></button>
            <hr><div class="sec">Models today</div>${models || '<div class="ob-model">none</div>'}
            <hr><div class="sec">Working in</div><div class="ob-where">${esc(state.root)}</div>`;
        m.querySelectorAll("[data-cmd]").forEach((b) => b.onclick = () => { m.hidden = true; send(b.dataset.cmd); });
    }

    function setBusy(b) {
        busy = b; busySince = b ? Date.now() : 0;
        panel.classList.toggle("busy", b); $("ob-stop").hidden = !b;
        setPhase(phase);
    }

    function handle(e) {
        switch (e.type) {
            case "user": {
                if (window.JarvisVoice && typeof window.JarvisVoice.bargeIn === 'function') {
                    window.JarvisVoice.bargeIn();
                }
                endBot(); helpers = null;
                let userHtml = "";
                if (e.images && e.images.length) {
                    userHtml += `<div class="ob-user-images">` + e.images.map(img => {
                        const src = img.data_base64.startsWith("data:") ? img.data_base64 : `data:${img.mime_type};base64,${img.data_base64}`;
                        return `<img src="${src}" class="ob-msg-thumb" alt="${esc(img.name || 'image')}" />`;
                    }).join("") + `</div>`;
                }
                userHtml += `<div>${esc(e.text)}</div>`;
                add(el("div", "ob-user", userHtml));
                endSplitBot();
                if (splitChat) {
                    let splitHtml = `<div class="msg-author">User</div>`;
                    if (e.images && e.images.length) {
                        splitHtml += `<div class="ob-user-images">` + e.images.map(img => {
                            const src = img.data_base64.startsWith("data:") ? img.data_base64 : `data:${img.mime_type};base64,${img.data_base64}`;
                            return `<img src="${src}" class="ob-msg-thumb" alt="${esc(img.name || 'image')}" />`;
                        }).join("") + `</div>`;
                    }
                    splitHtml += `<div class="msg-text">${esc(e.text)}</div>`;
                    const u = el("div", "msg-bubble user-msg", splitHtml);
                    splitChat.appendChild(u);
                    splitChat.scrollTop = splitChat.scrollHeight;
                }
                break;
            }
            case "text": {
                onText(e.text);
                if (window.JarvisVoice && typeof window.JarvisVoice.onTextChunk === 'function') {
                    window.JarvisVoice.onTextChunk(e.text);
                }
                if (splitChat) {
                    if (!splitBot) {
                        splitBot = el("div", "msg-bubble jarvis-msg", `<div class="msg-author">Oblivion AI</div><div class="msg-text"></div>`);
                        splitChat.appendChild(splitBot);
                        splitBotText = "";
                    }
                    splitBotText += e.text;
                    splitBot.querySelector(".msg-text").innerHTML = md(splitBotText);
                    splitChat.scrollTop = splitChat.scrollHeight;
                }
                break;
            }
            case "text_end": endBot(); endSplitBot(); break;
            case "tool_start": {
                toolStart(e);
                if (splitTools) {
                    splitTools.querySelector(".split-empty-msg")?.remove();
                    const { a, d } = counts(e.detail || "");
                    const card = el("details", "ob-tool run");
                    card.dataset.toolName = e.name;
                    card.innerHTML = `<summary><span class="ic"></span><span class="nm">${esc(e.name)}</span><span class="sm">${esc(e.summary)}</span>${(a || d) ? `<span class="ct"><span class="a">+${a}</span> <span class="d">−${d}</span></span>` : ""}<span class="chev">▶</span></summary><div class="bd"></div>`;
                    const bd = card.querySelector(".bd");
                    if (e.detail) {
                        if (e.name === "shell") bd.appendChild(el("pre", "", esc(e.detail)));
                        else {
                            bd.appendChild(el("div", "lb", e.name === "write_file" ? "New file" : "Change"));
                            const df = el("div", "df");
                            for (const l of e.detail.split("\n")) df.appendChild(el("div", l.startsWith("+ ") ? "a" : l.startsWith("- ") ? "d" : "", esc(l)));
                            bd.appendChild(df);
                        }
                    }
                    if ((e.name === "edit_file" || e.name === "write_file") && a + d <= 16) card.open = true;
                    splitTools.appendChild(card);
                    splitTools.scrollTop = splitTools.scrollHeight;
                }
                break;
            }
            case "tool_end": {
                toolEnd(e);
                if (splitTools) {
                    const cards = splitTools.querySelectorAll(".ob-tool.run");
                    const card = Array.from(cards).find((c) => c.dataset.toolName === e.name) || cards[0];
                    if (card) {
                        card.classList.remove("run");
                        card.classList.add(!e.is_error ? "ok" : "err");
                        card.querySelector(".ic").textContent = !e.is_error ? "✓" : "!";
                        if (e.output && e.name !== "todo") {
                            const bd = card.querySelector(".bd");
                            bd.appendChild(el("div", "lb", e.is_error ? "Error" : "Result"));
                            bd.appendChild(el("pre", "", esc(e.output)));
                        }
                        if (e.is_error) card.open = true;
                    }
                }
                break;
            }
            case "declined": {
                const c = tools.find((t) => t.querySelector(".nm").textContent === e.name);
                if (c) { finishTool(c, false, "✕"); c.querySelector(".sm").textContent += " — denied"; }
                if (splitTools) {
                    const sc = Array.from(splitTools.querySelectorAll(".ob-tool.run")).find((t) => t.dataset.toolName === e.name);
                    if (sc) {
                        sc.classList.remove("run"); sc.classList.add("err");
                        sc.querySelector(".ic").textContent = "✕";
                        sc.querySelector(".sm").textContent += " — denied";
                    }
                }
                break;
            }
            case "blocked": {
                note(`${e.name} was blocked by the rule ${e.rule}`, "err", "⛔");
                addSplitNote(`⛔ ${e.name} was blocked by rule ${e.rule}`, "err");
                break;
            }
            case "fallback": {
                note(`${shortModel(e.from)} is unavailable (${e.reason}); trying the next model`, "", "↷");
                addSplitNote(`↷ ${shortModel(e.from)} unavailable (${e.reason}); trying next model`, "");
                break;
            }
            case "model": {
                modelLabel = e.label; subtitle(); renderMore();
                if (splitModelPill) splitModelPill.textContent = shortModel(e.label);
                break;
            }
            case "notice": {
                note(e.text, "warn", "!");
                addSplitNote(`! ${e.text}`, "warn");
                break;
            }
            case "waiting": {
                note(`Every model is at its per-minute limit; waiting ${e.secs}s`, "", "⏳");
                addSplitNote(`⏳ Waiting ${e.secs}s for rate limit`, "");
                break;
            }
            case "sub": sub(e); break;
            case "turn_end": {
                if (window.JarvisVoice && typeof window.JarvisVoice.onTurnEnd === 'function') {
                    window.JarvisVoice.onTurnEnd();
                }
                endBot();
                endSplitBot();
                tools.forEach((c) => finishTool(c, false, "–"));
                if (splitTools) {
                    splitTools.querySelectorAll(".ob-tool.run").forEach((c) => {
                        c.classList.remove("run");
                        c.querySelector(".ic").textContent = "–";
                    });
                }
                const t = e.outcome === "cancelled" ? "Stopped. Changes so far are kept; “Undo last changes” reverts them."
                    : e.outcome === "error" ? (e.error || "Something went wrong")
                    : `${e.steps} step${e.steps === 1 ? "" : "s"} · ${e.tool_calls} action${e.tool_calls === 1 ? "" : "s"}` + (e.prompt_tokens + e.completion_tokens ? ` · ${fmtK(e.prompt_tokens + e.completion_tokens)} tokens` : "");
                const endDiv = el("div", "ob-end" + (e.outcome === "error" ? " err" : ""), esc(t));
                if (e.trace_id) {
                    const replayBtn = el("button", "replay-trace-inline-btn", "⏮ Replay Trace");
                    replayBtn.type = "button";
                    replayBtn.title = "Replay this run step by step in Trace Viewer";
                    replayBtn.onclick = () => {
                        if (window.openTraceViewer) {
                            window.openTraceViewer(e.trace_id);
                        }
                    };
                    endDiv.appendChild(replayBtn);
                }
                if ((e.outcome === "error" || e.outcome === "cancelled") && e.trace_id) {
                    const saveBtn = el("button", "save-eval-inline-btn", "⚡ Save Failed Run as Eval");
                    saveBtn.type = "button";
                    saveBtn.onclick = () => {
                        if (window.saveRunAsEval) {
                            window.saveRunAsEval(e.trace_id, saveBtn);
                        }
                    };
                    endDiv.appendChild(saveBtn);
                }
                add(endDiv);
                if (splitChat) {
                    let btnHtml = "";
                    if (e.trace_id) {
                        btnHtml += `<button class="replay-trace-inline-btn" type="button" title="Replay this run step by step in Trace Viewer" onclick="if(window.openTraceViewer) window.openTraceViewer('${esc(e.trace_id)}')">⏮ Replay Trace</button>`;
                    }
                    if ((e.outcome === "error" || e.outcome === "cancelled") && e.trace_id) {
                        btnHtml += `<button class="save-eval-inline-btn" type="button" onclick="if(window.saveRunAsEval) window.saveRunAsEval('${esc(e.trace_id)}', this)">⚡ Save as Eval Case</button>`;
                    }
                    const endBubble = el("div", "msg-bubble jarvis-msg", `<div class="msg-author">Oblivion Core</div><div class="msg-text" style="color: ${e.outcome === "error" ? "#f87171" : "rgba(255,255,255,0.7)"}">${esc(t)}${btnHtml}</div>`);
                    splitChat.appendChild(endBubble);
                    splitChat.scrollTop = splitChat.scrollHeight;
                }
                if (splitStatusPill) splitStatusPill.textContent = "Ready";
                if (!isOpen()) { unread++; badge(); }
                break;
            }
            case "approval": {
                approval(e);
                if (splitApprovals) {
                    const card = el("div", "ob-sheet");
                    card.dataset.approvalId = String(e.id);
                    card.dataset.tool = e.tool || "";
                    card.dataset.summary = e.summary || "";
                    card.dataset.lowRisk = e.low_risk ? "true" : "false";

                    const badge = e.low_risk
                        ? `<div class="approval-risk-badge low-risk"><span class="risk-icon">🎙️</span> Voice approvable ("yes" / "no")</div>`
                        : `<div class="approval-risk-badge high-risk"><span class="risk-icon">🔒</span> Manual click required (high-risk action)</div>`;

                    card.innerHTML = `<div class="q">Allow ${esc(e.summary)}?</div><div class="w">Oblivion wants to use ${esc(e.tool)}</div>
                        ${badge}
                        <div class="acts"><button class="deny" data-a="no">Deny<kbd>N</kbd></button><button data-a="always">Always<kbd>A</kbd></button><button class="allow" data-a="yes">Allow<kbd>Y</kbd></button></div>`;
                    card.querySelectorAll("button").forEach((b) => b.onclick = () => post("approve", { id: e.id, answer: b.dataset.a, source: "manual" }));
                    splitApprovals.appendChild(card);
                    splitApprovals.scrollIntoView({ behavior: "smooth" });
                }
                break;
            }
            case "approval_done": {
                approvals.get(e.id)?.remove(); approvals.delete(e.id); if (isOpen()) input.focus();
                if (splitApprovals) {
                    const card = splitApprovals.querySelector(`[data-approval-id="${e.id}"]`);
                    if (card) card.remove();
                }
                break;
            }
            case "info": {
                endBot(); add(el("div", "ob-info", esc(e.text)));
                if (splitChat) {
                    const infoBubble = el("div", "msg-bubble jarvis-msg", `<div class="msg-author">Oblivion Info</div><div class="msg-text"><pre>${esc(e.text)}</pre></div>`);
                    splitChat.appendChild(infoBubble);
                    splitChat.scrollTop = splitChat.scrollHeight;
                }
                break;
            }
            case "todos": {
                renderTodos(e.items);
                if (splitTasksList && e.items) {
                    const done = e.items.filter((t) => t.status === "completed").length;
                    const cur = e.items.find((t) => t.status === "in_progress");
                    if (splitTaskName) splitTaskName.textContent = cur ? cur.text : (e.items.length && done === e.items.length ? "All tasks completed" : "Active Tasks");
                    if (splitTasksBar) splitTasksBar.style.width = e.items.length ? Math.round((done / e.items.length) * 100) + "%" : "0%";
                    splitTasksList.innerHTML = e.items.map((t) => `<li class="${t.status}"><span class="m">${t.status === "completed" ? "✓" : t.status === "in_progress" ? "▸" : "○"}</span><span>${esc(t.text)}</span></li>`).join("");
                }
                break;
            }
            case "busy": {
                setBusy(e.busy);
                if (splitStatusPill) splitStatusPill.textContent = e.busy ? "Working…" : "Ready";
                break;
            }
            case "state": {
                renderState(e);
                if (splitModelPill && modelLabel) splitModelPill.textContent = shortModel(modelLabel);
                break;
            }
            case "quit": showSetup("Oblivion was closed with /exit. Press Try again to start it again."); break;
        }
    }

    // ---------- composer ----------
    function autosize() { input.style.height = "auto"; input.style.height = Math.min(input.scrollHeight, 160) + "px"; sendBtn.disabled = !input.value.trim() && stagedImages.length === 0; }
    let sugg = [], suggOn = 0;
    function showSuggest() {
        const v = input.value;
        if (!v.startsWith("/") || (v.includes(" ") && !COMMANDS.some((c) => c.endsWith(" ") && v.startsWith("/" + c)))) return hideSuggest();
        const q = v.slice(1).toLowerCase();
        sugg = [...new Set([...COMMANDS.map((c) => c.trim()), ...(state?.skills || [])])].filter((c) => c.startsWith(q)).slice(0, 10);
        if (!sugg.length || (sugg.length === 1 && sugg[0] === q)) return hideSuggest();
        suggOn = Math.min(suggOn, sugg.length - 1);
        const box = $("ob-suggest"); box.hidden = false;
        box.innerHTML = sugg.map((c, i) => `<div class="${i === suggOn ? "on" : ""}" data-i="${i}">/${esc(c)}</div>`).join("");
        box.querySelectorAll("div").forEach((d) => d.onmousedown = (ev) => { ev.preventDefault(); pick(+d.dataset.i); });
    }
    function hideSuggest() { $("ob-suggest").hidden = true; sugg = []; suggOn = 0; }
    function pick(i) { input.value = "/" + sugg[i] + " "; hideSuggest(); autosize(); input.focus(); }

    function init() {
        panel = $("ob-panel"); log = $("ob-log"); input = $("ob-input"); sendBtn = $("ob-send");
        imageTray = $("ob-image-preview-tray");
        imageFileInput = $("ob-image-file-input");
        attachBtn = $("ob-attach-btn");
        screenBtn = $("ob-screen-btn");
        splitModal = $("splitModal");
        splitChat = $("split-chat-messages");
        splitInput = $("split-user-input");
        splitForm = $("split-chat-form");
        splitApprovals = $("split-approvals");
        splitTools = $("split-tools-stream");
        splitTaskName = $("split-task-name");
        splitTasksBar = $("split-tasks-bar");
        splitTasksList = $("split-tasks-list");
        splitModelPill = $("split-model-pill");
        splitStatusPill = $("split-status-pill");

        if (attachBtn && imageFileInput) {
            attachBtn.onclick = () => imageFileInput.click();
            imageFileInput.onchange = () => {
                if (imageFileInput.files) {
                    for (const f of imageFileInput.files) stageImageFile(f);
                }
                imageFileInput.value = "";
            };
        }

        if (screenBtn) {
            screenBtn.onclick = () => lookAtScreen();
        }

        if (panel) {
            // Clipboard paste (Ctrl+V) for images
            panel.addEventListener("paste", (ev) => {
                if (!ev.clipboardData || !ev.clipboardData.items) return;
                for (const item of ev.clipboardData.items) {
                    if (item.type.startsWith("image/")) {
                        const file = item.getAsFile();
                        if (file) {
                            stageImageFile(file);
                            ev.preventDefault();
                        }
                    }
                }
            });

            // Drag and drop images into panel
            panel.addEventListener("dragover", (ev) => {
                if (ev.dataTransfer && ev.dataTransfer.types && Array.from(ev.dataTransfer.types).includes("Files")) {
                    ev.preventDefault();
                    panel.classList.add("drag-over");
                }
            });
            panel.addEventListener("dragleave", (ev) => {
                if (!panel.contains(ev.relatedTarget)) {
                    panel.classList.remove("drag-over");
                }
            });
            panel.addEventListener("drop", (ev) => {
                panel.classList.remove("drag-over");
                if (!ev.dataTransfer || !ev.dataTransfer.files) return;
                let handled = false;
                for (const file of ev.dataTransfer.files) {
                    if (file.type.startsWith("image/")) {
                        stageImageFile(file);
                        handled = true;
                    }
                }
                if (handled) ev.preventDefault();
            });
        }

        if (splitForm && splitInput) {
            splitForm.addEventListener("submit", (ev) => {
                ev.preventDefault();
                const text = splitInput.value.trim();
                if (!text) return;
                splitInput.value = "";
                ensureStarted();
                send(text);
            });
        }

        if (!panel) return;

        $("open-chat-dock-btn")?.addEventListener("click", toggle);
        $("ob-menubar")?.addEventListener("click", toggle);
        $("ob-close").onclick = close;
        $("ob-stop").onclick = () => {
            post("cancel");
            if (window.JarvisComputer && typeof window.JarvisComputer.triggerStop === 'function') {
                window.JarvisComputer.triggerStop();
            }
        };
        $("ob-more-btn").onclick = (ev) => { ev.stopPropagation(); renderMore(); $("ob-more").hidden = !$("ob-more").hidden; };
        document.addEventListener("click", (ev) => { if (!$("ob-more").contains(ev.target)) $("ob-more").hidden = true; });
        document.querySelectorAll("#ob-seg button").forEach((b) => b.onclick = () => send("/approval " + b.dataset.mode));
        sendBtn.onclick = () => send();

        input.addEventListener("input", () => { autosize(); showSuggest(); });
        input.addEventListener("keydown", (ev) => {
            if (sugg.length && !$("ob-suggest").hidden) {
                if (ev.key === "ArrowDown") { suggOn = (suggOn + 1) % sugg.length; showSuggest(); ev.preventDefault(); return; }
                if (ev.key === "ArrowUp") { suggOn = (suggOn - 1 + sugg.length) % sugg.length; showSuggest(); ev.preventDefault(); return; }
                if (ev.key === "Tab") { pick(suggOn); ev.preventDefault(); return; }
            }
            if (ev.key === "Enter" && !ev.shiftKey && !ev.isComposing) { ev.preventDefault(); send(); }
        });

        document.addEventListener("keydown", (ev) => {
            if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "j") { ev.preventDefault(); toggle(); return; }
            if (!isOpen()) return;
            if (ev.key === "Escape") {
                if (!$("ob-suggest").hidden) hideSuggest();
                else if (!$("ob-more").hidden) $("ob-more").hidden = true;
                else if (busy) post("cancel");
                else if (!input.value) close();
                return;
            }
            if (approvals.size && document.activeElement !== input) {
                const id = [...approvals.keys()][0], k = ev.key.toLowerCase();
                const answer = k === "y" ? "yes" : k === "a" ? "always" : k === "n" ? "no" : null;
                if (answer) { ev.preventDefault(); post("approve", { id, answer }); }
            }
        });
        log.addEventListener("click", (ev) => {
            const chip = ev.target.closest(".citation-chip, [data-open-file]");
            if (chip) {
                ev.preventDefault();
                ev.stopPropagation();
                const p = chip.dataset.path || chip.dataset.openFile;
                const pg = chip.dataset.page ? parseInt(chip.dataset.page, 10) : null;
                openDesktopFile(p, pg);
            }
        });
        autosize();
    }

    async function openDesktopFile(filePath, page) {
        if (!filePath) return;
        let cleanPath = filePath;
        if (/^\/[a-zA-Z]:/.test(cleanPath)) {
            cleanPath = cleanPath.slice(1);
        }
        try {
            const token = window.Oblivion?.token || new URLSearchParams(window.location.search).get('t') || '';
            const headers = {
                "Content-Type": "application/json",
                ...(token ? { "x-oblivion-token": token } : {})
            };
            const res = await fetch("/api/oblivion/files/open", {
                method: "POST",
                headers,
                body: JSON.stringify({ path: cleanPath, page: page || null })
            });
            if (res.ok) {
                const data = await res.json();
                note(`Opened file in desktop viewer: ${data.path || cleanPath}`, "ok", "✓");
            } else {
                const err = await res.json().catch(() => ({ error: res.statusText }));
                note(`Could not open file: ${err.error || res.statusText}`, "err", "✗");
            }
        } catch (err) {
            note(`Error opening file: ${err.message}`, "err", "✗");
        }
    }

    window.Oblivion = { ensureStarted, send, post, isOpen, toggle, open, close, openFile: openDesktopFile };
    window.OblivionPanel = window.Oblivion;
    window.JarvisApprovals = {
        getActive() {
            if (!approvals.size) return null;
            const id = [...approvals.keys()][0];
            const card = approvals.get(id);
            return {
                id,
                tool: card?.dataset?.tool || "",
                summary: card?.dataset?.summary || "",
                low_risk: card?.dataset?.lowRisk === "true",
            };
        },
        answer(id, answer, source = "manual") {
            return post("approve", { id, answer, source });
        },
        cancel() {
            return post("cancel");
        }
    };
    window.JarvisOblivionSend = function (text, isVoice = false) {
        send(text, isVoice);
    };
    window.JarvisV3 = {
        async negotiateCapabilities() {
            const res = await fetch("/api/v1/capabilities");
            if (!res.ok) throw new Error(`capabilities failed: ${res.status}`);
            return res.json();
        },
        renderSourceBadge(kind) {
            const el = document.createElement("span");
            if (kind === "evidence") {
                el.className = "ob-evidence-badge";
                el.dataset.source = "tool-evidence";
                el.textContent = "Verified Evidence";
            } else {
                el.className = "ob-model-text-badge";
                el.dataset.source = "model-text";
                el.textContent = "Model Response";
            }
            return el;
        }
    };
    document.addEventListener("DOMContentLoaded", init);
})();
