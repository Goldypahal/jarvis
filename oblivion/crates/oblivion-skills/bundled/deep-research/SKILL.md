---
name: deep-research
description: Research a question across your local documents first, then web sources, and write a cited report distinguishing local and web sources. Use when the user asks to research, compare options, investigate a topic, find what our documents say, or wants a cited report.
license: MIT
---
# Deep research

1. Restate the question in one line. If the scope is unclear (time period, region, depth), ask ONE question and stop.
2. Split it into 3–5 sub-questions that together answer it. Put them in the `todo` tool.
3. **Phase 1: Local documents first**
   In ONE response, call the `task` tool once per sub-question (or search yourself if `task` is unavailable) to search local knowledge first:
   - Prompt each sub-agent:
     "Research: <sub-question>. Search indexed local documents first with `knowledge_search` (using 2–3 different query formulations). Also inspect relevant local workspace files with `glob` or `grep` if applicable. Report: key facts found from local documents, cited precisely as `[Local: <file> (p. <page> / <heading>)]`. If local documents provide an authoritative answer, state that clearly. Note what was not answered locally. Under 400 words."
   - If local documents answer the question completely and authoritatively, proceed directly to Step 5 without web requests.
4. **Phase 2: Web second for remaining gaps**
   For sub-questions or specific facts that local documents did not answer, run a second round of `task` calls for web research:
   - Prompt each sub-agent:
     "Research the remaining gap: <sub-question>. Use `web_search` with 2–3 different queries, then `web_fetch` the 2–4 most relevant pages (official sources first). Report: key facts with numbers and dates, each followed by its web source cited as `[Web: <title> (<URL>)]`. Note disagreements between sources. Say what you could not find. Under 400 words."
5. Write the report to a Markdown file (default `research-<topic>.md` in the workspace) with:
   - **Answer** — 3–5 sentences that directly answer the question.
   - **Local Findings** — facts from local indexed documents, each cited as `[Local: <file> (p. <page> / <heading>)]`.
   - **Web Findings** — facts from external web pages, each cited as `[Web: <title> (<URL>)]`.
   - **Disagreements and gaps** — where local documents and web sources differ, or where evidence is thin.
   - **Sources** — partitioned list:
     - **Local Sources**: `[Local: n] <file> (p. <page> / <heading>)`
     - **Web Sources**: `[Web: n] <title> — <URL>`
6. Only cite documents and URLs that a sub-agent or tool actually found or fetched. Never invent sources, page numbers, numbers or quotes. Clearly distinguish local sources from external web sources.

Budget (free models have small daily limits; one research run must not use them all):
- At most two rounds of `task` calls (Round 1: local search; Round 2: web search for remaining gaps).
- If `task` is unavailable, research yourself: use `knowledge_search` first, then at most 8 `web_search`/`web_fetch` calls for gaps.
- If you are told the web budget or steps are running out, write the report immediately with what you have and list the gaps.
7. If the user wants Word or PDF, convert the Markdown with the docx skill.
8. Reply with the answer in 3–5 sentences and the file path.
