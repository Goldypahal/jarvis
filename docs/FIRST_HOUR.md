# Your First Hour with Jarvis & Oblivion

Welcome to Jarvis and Oblivion! This guide walks you through your first sixty minutes with the platform. By following these five hands-on walkthroughs, you will experience the core autonomous capabilities of the agent: software engineering, document research, voice and mobile companionship, background automations, and visual computer use.

---

## Getting Started: Launching the Desktop

1. Start the Oblivion web service:
   ```bash
   oblivion --web
   ```
2. Open **`http://127.0.0.1:7878`** in your browser.
3. You will see the executive desktop canvas with the system menubar at the top, desktop collection icons in the center, and the application dock at the bottom.

---

## Task 1: Autonomous Coding & Refactoring (Minutes 0–15)

Oblivion is engineered to act as an autonomous software engineer that writes, tests, and refactors code inside an isolated workspace.

1. **Open the Assistant**: Click the Oblivion icon in the dock or press **Ctrl+J** to open the slide-in assistant panel. Alternatively, click the **Workspace** icon in the dock for the full 30/70 split view (conversation on the left, live diffs and files on the right).
2. **Issue a Coding Prompt**:
   ```
   Inspect tests/test_mathutil.py, find any unhandled edge cases in sum_to(), and add test cases with a fix.
   ```
3. **Observe the Tool Calls**:
   - Oblivion executes `grep` and `read_file` to understand the current implementation.
   - It drafts an edit and presents a **Unified Diff Card** highlighting additions in green and deletions in red.
4. **Interactive Approval**:
   - In **Ask** mode (default), Oblivion pauses and asks for your confirmation before touching the filesystem.
   - Click **Approve** (or press **Y** in terminal).
   - Oblivion applies the edit and immediately runs `pytest` or `cargo test` to verify that the suite passes.

---

## Task 2: Document Indexing & Hybrid Search (Minutes 15–30)

Oblivion transforms your local PDF, Word, PowerPoint, Markdown, and code files into an instantly searchable personal knowledge base.

1. **Open Documents & Collections**: Double-click the **Documents** or **Research Papers** icon on the desktop canvas.
2. **Add a Document Collection**:
   - Click **Add Collection** in the drawer header.
   - Enter a name (e.g. `System Architecture`) and browse to a folder containing documentation or research papers.
   - Oblivion automatically starts an incremental background indexer that parses sections, tables, and page numbers.
3. **Ask a Knowledge Question**:
   - In chat, ask:
     ```
     Based on our indexed architecture papers, what is the consensus quorum requirement for distributed election?
     ```
4. **Inspect Citations**:
   - Oblivion performs Reciprocal Rank Fusion (hybrid BM25 keyword matching + vector embeddings).
   - The response includes inline citation chips: `[Local: consensus_spec.pdf (p. 4)]`.
   - Click any citation chip to open the exact file and page in your default viewer.

---

## Task 3: Voice Interaction & Phone Companion (Minutes 30–42)

Jarvis allows you to interact naturally using voice and seamlessly transition approvals to your mobile device.

1. **Push-to-Talk Voice**:
   - Hold **Ctrl+Space** (or click the microphone icon in the menubar).
   - Speak your instruction clearly: *"Give me a high-level summary of recent activity today."*
   - Release the keys. Oblivion synthesizes the response sentence-by-sentence using local text-to-speech.
   - Press **Escape** or tap Ctrl+Space at any time to instantly interrupt (barge-in).
2. **Pairing Your Phone via QR Code**:
   - Click the **Phone Link** icon in the menubar or dock.
   - A modal appears displaying a dynamic QR code and 6-digit pairing code.
   - Open your phone's camera and scan the QR code to open the companion web app (`http://<local-ip>:7878/phone?code=...`).
3. **1-Tap Mobile Approvals**:
   - Ask Oblivion from your PC: *"Create a git branch and update the version string."*
   - Your phone immediately chimes with an **Approval Request Card** detailing the target file, summary, and risk level.
   - Tap **Approve** on your phone screen. The desktop instantly updates and executes the action.

---

## Task 4: Scheduled Automations & Approvals Queue (Minutes 42–52)

Oblivion can perform recurring background duties while you are away without taking unapproved risks.

1. **Explore Starter Automations**:
   - Open the **Schedules** window from the dock.
   - You will see pre-configured starter automations:
     - **Morning Brief**: Summarizes uncommitted git changes and daily tasks every weekday morning at 8:00 AM.
     - **Repo Watcher**: Scans active repositories for stale branches and failing builds every 4 hours.
     - **Weekly Cleanup**: Archives temporary files and summarizes weekly memory extraction.
2. **Create a Custom Cron Schedule**:
   - Click **New Schedule** and enter:
     - Name: `Nightly Test Run`
     - Schedule: `0 23 * * *` (11:00 PM daily)
     - Prompt: `Run the full test suite and log any failing modules to reports/nightly.txt`
3. **The Unattended Approval Queue**:
   - When a scheduled task attempts a high-risk operation (e.g. deleting a directory), Oblivion automatically enqueues the request in the **Approval Queue**.
   - Notifications and toast badges alert you when you return to your desk, preventing unauthorized changes.

---

## Task 5: Screen Vision & Computer Use (Minutes 52–60)

Oblivion can observe your screen to troubleshoot visual layouts, interpret charts, and interact with desktop applications under strict safety boundaries.

1. **"Look at My Screen"**:
   - Click the **Screen Capture** icon next to the chat input prompt.
   - Oblivion captures a high-resolution snapshot of your desktop.
   - An image preview chip appears above the chat input allowing you to review or remove the snapshot before submission.
2. **Ask Visual Questions**:
   - Prompt: *"Look at this chart and explain what trend is visible between Q2 and Q4."*
   - Oblivion inspects the multimodal image attachment and provides an analysis.
3. **Computer Use & Safety Boundaries**:
   - Computer use (controlling mouse and keyboard) is disabled by default and restricted by an **App Allow List**.
   - Open the Settings window to verify that only authorized applications (e.g. Terminal, Code Editor) can receive inputs.
   - **Emergency Stop**: Press **Escape** or click the glowing red **Stop** button in the menubar at any moment to immediately halt all tool and OS interactions.

---

## Next Steps

Congratulations! You have completed your first hour with Jarvis and Oblivion.
- To understand how Oblivion protects your system and data, read [docs/SAFETY_MODEL.md](SAFETY_MODEL.md).
- To author custom capabilities, read [docs/WRITING_A_SKILL.md](WRITING_A_SKILL.md).
- To connect tools like GitHub or Notion, read [docs/ADDING_A_CONNECTOR.md](ADDING_A_CONNECTOR.md).
