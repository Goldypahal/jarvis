//! Incremental document indexing and knowledge search (Month 7: SRS FR-54).
//!
//! Supports PDF, Word (.docx), PowerPoint (.pptx), Markdown, Code, and Text files.
//! Preserves page/slide numbers and section citations for every chunk.
//! Incremental indexer skips unchanged files and purges deleted ones.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{anyhow, Context, Result};
use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::embedding::Embedder;

/// A named collection of documents stored on local filesystem.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentCollection {
    pub id: String,
    pub name: String,
    pub folder_path: String,
    pub created_at: String,
    pub last_indexed_at: Option<String>,
    pub file_count: i64,
    pub chunk_count: i64,
    pub status: String,
}

/// Metadata of an indexed document file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexedDocument {
    pub id: String,
    pub collection_id: String,
    pub file_path: String,
    pub file_name: String,
    pub file_type: String,
    pub file_size: i64,
    pub mtime: i64,
    pub hash: String,
    pub indexed_at: String,
    pub page_count: i64,
    pub chunk_count: i64,
}

/// A searchable chunk of text extracted from a document.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentChunk {
    pub id: String,
    pub document_id: String,
    pub collection_id: String,
    pub file_path: String,
    pub file_name: String,
    pub chunk_index: i64,
    pub page_number: Option<i64>,
    pub section: Option<String>,
    pub content: String,
    pub token_count: i64,
    pub created_at: String,
}

/// Search hit returned by document search (with page citation).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentSearchResult {
    pub chunk_id: String,
    pub document_id: String,
    pub collection_id: String,
    pub collection_name: String,
    pub file_path: String,
    pub file_name: String,
    pub page_number: Option<i64>,
    pub section: Option<String>,
    pub content: String,
    pub snippet: String,
    pub score: f64,
    pub citation: String,
}

/// Construct human-readable file and page citation.
pub fn format_citation(file_name: &str, page_number: Option<i64>, section: Option<&str>) -> String {
    if let Some(p) = page_number {
        if let Some(sec) = section {
            if sec.starts_with("Slide ") || sec.starts_with("Page ") {
                format!("{} ({})", file_name, sec)
            } else {
                format!("{} (p. {}, {})", file_name, p, sec)
            }
        } else {
            format!("{} (p. {})", file_name, p)
        }
    } else if let Some(sec) = section {
        format!("{} [{}]", file_name, sec)
    } else {
        file_name.to_string()
    }
}

/// Statistics from an incremental indexing pass.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IndexStats {
    pub collection_id: String,
    pub files_scanned: usize,
    pub files_indexed: usize,
    pub files_skipped: usize,
    pub files_deleted: usize,
    pub chunks_created: usize,
    pub errors: Vec<String>,
}

/// Intermediate page structure extracted from a document.
#[derive(Debug, Clone)]
pub struct ParsedPage {
    pub page_number: Option<i64>,
    pub section: Option<String>,
    pub text: String,
}

/// Raw chunk produced before database insertion.
#[derive(Debug, Clone)]
pub struct RawChunk {
    pub page_number: Option<i64>,
    pub section: Option<String>,
    pub content: String,
    pub token_count: i64,
}

/// Estimate token count using ~4 chars per token heuristic.
pub fn estimate_token_count(text: &str) -> i64 {
    (text.chars().count() / 4).max(1) as i64
}

/// Calculate SHA-256 hash of a file for change detection.
pub fn compute_file_hash(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 16384];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    let digest = hasher.finalize();
    Ok(format!("{:x}", digest))
}

/// Determine file format classification from path.
pub fn classify_file_type(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    match ext.as_str() {
        "pdf" => Some("pdf"),
        "docx" | "doc" => Some("docx"),
        "pptx" | "ppt" => Some("pptx"),
        "md" | "markdown" => Some("markdown"),
        "rs" | "py" | "js" | "ts" | "jsx" | "tsx" | "html" | "css" | "json" | "toml" | "yaml"
        | "yml" | "c" | "cpp" | "h" | "hpp" | "go" | "java" | "sh" | "bat" | "ps1" | "sql" => {
            Some("code")
        }
        "txt" | "rst" | "csv" | "log" => Some("text"),
        _ => None,
    }
}

/// Parse a PDF document extracting text per page with 1-based page numbers.
pub fn parse_pdf(path: &Path) -> Result<Vec<ParsedPage>> {
    let doc = lopdf::Document::load(path)
        .with_context(|| format!("failed to load PDF: {}", path.display()))?;
    let pages = doc.get_pages();
    let mut sorted_page_nums: Vec<u32> = pages.keys().copied().collect();
    sorted_page_nums.sort();

    let mut parsed_pages = Vec::new();
    for page_num in sorted_page_nums {
        match doc.extract_text(&[page_num]) {
            Ok(text) => {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    parsed_pages.push(ParsedPage {
                        page_number: Some(page_num as i64),
                        section: Some(format!("Page {}", page_num)),
                        text: trimmed.to_string(),
                    });
                }
            }
            Err(e) => {
                // If text extraction for this specific page fails, continue with others
                eprintln!("Warning: failed extracting text from PDF page {page_num}: {e}");
            }
        }
    }

    if parsed_pages.is_empty() {
        // Fallback: try reading any text streams if lopdf text extraction returned empty
        parsed_pages.push(ParsedPage {
            page_number: Some(1),
            section: Some("Document".to_string()),
            text: format!(
                "PDF document: {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ),
        });
    }

    Ok(parsed_pages)
}

/// Helper to strip XML tags and extract inner text.
fn extract_xml_text(xml: &str, text_tag: &str) -> String {
    let mut result = String::new();
    let open_tag_prefix = format!("<{}", text_tag);
    let close_tag = format!("</{}>", text_tag);

    let mut cursor = xml;
    while let Some(start_idx) = cursor.find(&open_tag_prefix) {
        let rest = &cursor[start_idx..];
        if let Some(tag_end) = rest.find('>') {
            let body_start = tag_end + 1;
            let after_tag = &rest[body_start..];
            if let Some(close_idx) = after_tag.find(&close_tag) {
                let text_content = &after_tag[..close_idx];
                // Unescape basic XML entities
                let unescaped = text_content
                    .replace("&amp;", "&")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"")
                    .replace("&apos;", "'");
                result.push_str(&unescaped);
                cursor = &after_tag[close_idx + close_tag.len()..];
                continue;
            }
        }
        cursor = &cursor[start_idx + 1..];
    }
    result
}

/// Parse a Word document (.docx) extracting paragraphs and page breaks.
pub fn parse_docx(path: &Path) -> Result<Vec<ParsedPage>> {
    let file = File::open(path)?;
    let mut archive = zip::ZipArchive::new(file)
        .with_context(|| format!("invalid docx zip: {}", path.display()))?;

    let mut doc_xml = String::new();
    {
        let mut entry = archive
            .by_name("word/document.xml")
            .with_context(|| "missing word/document.xml in docx archive")?;
        entry.read_to_string(&mut doc_xml)?;
    }

    // Split by paragraphs <w:p>
    let mut pages = Vec::new();
    let mut current_page_text = Vec::new();
    let mut page_number: i64 = 1;

    for paragraph_xml in doc_xml.split("<w:p") {
        if paragraph_xml.is_empty() {
            continue;
        }
        // Check for page break
        if (paragraph_xml.contains("w:type=\"page\"")
            || paragraph_xml.contains("<w:lastRenderedPageBreak"))
            && !current_page_text.is_empty()
        {
            pages.push(ParsedPage {
                page_number: Some(page_number),
                section: Some(format!("Page {}", page_number)),
                text: current_page_text.join("\n"),
            });
            current_page_text.clear();
            page_number += 1;
        }

        let p_text = extract_xml_text(paragraph_xml, "w:t");
        let trimmed = p_text.trim();
        if !trimmed.is_empty() {
            current_page_text.push(trimmed.to_string());
        }
    }

    if !current_page_text.is_empty() || pages.is_empty() {
        pages.push(ParsedPage {
            page_number: Some(page_number),
            section: Some(format!("Page {}", page_number)),
            text: if current_page_text.is_empty() {
                "(empty document)".to_string()
            } else {
                current_page_text.join("\n")
            },
        });
    }

    Ok(pages)
}

/// Parse a PowerPoint presentation (.pptx) extracting slides with slide numbers.
pub fn parse_pptx(path: &Path) -> Result<Vec<ParsedPage>> {
    let file = File::open(path)?;
    let mut archive = zip::ZipArchive::new(file)
        .with_context(|| format!("invalid pptx zip: {}", path.display()))?;

    let mut slide_entries: Vec<(u32, String)> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            if let Ok(name_cow) = entry.name() {
                let name = name_cow.to_string();
                if name.starts_with("ppt/slides/slide") && name.ends_with(".xml") {
                    let inner = &name["ppt/slides/slide".len()..name.len() - ".xml".len()];
                    if let Ok(num) = inner.parse::<u32>() {
                        slide_entries.push((num, name));
                    }
                }
            }
        }
    }

    slide_entries.sort_by_key(|(num, _)| *num);
    let mut pages = Vec::new();

    for (slide_num, name) in slide_entries {
        let mut slide_xml = String::new();
        if let Ok(mut entry) = archive.by_name(&name) {
            let _ = entry.read_to_string(&mut slide_xml);
        }

        let slide_text = extract_xml_text(&slide_xml, "a:t");
        let trimmed = slide_text.trim();
        if !trimmed.is_empty() {
            pages.push(ParsedPage {
                page_number: Some(slide_num as i64),
                section: Some(format!("Slide {}", slide_num)),
                text: trimmed.to_string(),
            });
        }
    }

    if pages.is_empty() {
        pages.push(ParsedPage {
            page_number: Some(1),
            section: Some("Slide 1".to_string()),
            text: "(empty presentation)".to_string(),
        });
    }

    Ok(pages)
}

/// Parse Markdown text into sections based on headings (#, ##, ###).
pub fn parse_markdown(path: &Path) -> Result<Vec<ParsedPage>> {
    let content = std::fs::read_to_string(path)?;
    let mut pages = Vec::new();
    let mut current_section = "Introduction".to_string();
    let mut current_lines = Vec::new();
    let mut section_index: i64 = 1;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("# ")
            || trimmed.starts_with("## ")
            || trimmed.starts_with("### ")
            || trimmed.starts_with("#### ")
        {
            if !current_lines.is_empty() {
                pages.push(ParsedPage {
                    page_number: Some(section_index),
                    section: Some(current_section.clone()),
                    text: current_lines.join("\n"),
                });
                current_lines.clear();
                section_index += 1;
            }
            current_section = trimmed.trim_start_matches('#').trim().to_string();
        } else {
            current_lines.push(line);
        }
    }

    if !current_lines.is_empty() || pages.is_empty() {
        pages.push(ParsedPage {
            page_number: Some(section_index),
            section: Some(current_section),
            text: if current_lines.is_empty() {
                "(empty document)".to_string()
            } else {
                current_lines.join("\n")
            },
        });
    }

    Ok(pages)
}

/// Parse code files into windowed line blocks with line number citations.
pub fn parse_code(path: &Path) -> Result<Vec<ParsedPage>> {
    let content = std::fs::read_to_string(path)?;
    let lines: Vec<&str> = content.lines().collect();
    let mut pages = Vec::new();

    if lines.is_empty() {
        pages.push(ParsedPage {
            page_number: Some(1),
            section: Some("L1-L1".to_string()),
            text: "".to_string(),
        });
        return Ok(pages);
    }

    let chunk_size = 60;
    let step = 50; // 10 lines overlap
    let total_lines = lines.len();
    let mut start = 0;
    let mut block_idx = 1;

    while start < total_lines {
        let end = (start + chunk_size).min(total_lines);
        let block_text = lines[start..end].join("\n");
        let start_line = start + 1;
        let end_line = end;

        pages.push(ParsedPage {
            page_number: Some(block_idx),
            section: Some(format!("L{start_line}-L{end_line}")),
            text: block_text,
        });

        if end == total_lines {
            break;
        }
        start += step;
        block_idx += 1;
    }

    Ok(pages)
}

/// Parse plain text files by paragraphs.
pub fn parse_text(path: &Path) -> Result<Vec<ParsedPage>> {
    let content = std::fs::read_to_string(path)?;
    let mut pages = Vec::new();
    let mut current_paras = Vec::new();
    let mut page_idx = 1;

    for para in content.split("\n\n") {
        let trimmed = para.trim();
        if !trimmed.is_empty() {
            current_paras.push(trimmed);
            if current_paras.len() >= 4 {
                pages.push(ParsedPage {
                    page_number: Some(page_idx),
                    section: Some(format!("Section {}", page_idx)),
                    text: current_paras.join("\n\n"),
                });
                current_paras.clear();
                page_idx += 1;
            }
        }
    }

    if !current_paras.is_empty() || pages.is_empty() {
        pages.push(ParsedPage {
            page_number: Some(page_idx),
            section: Some(format!("Section {}", page_idx)),
            text: current_paras.join("\n\n"),
        });
    }

    Ok(pages)
}

/// Parse any supported document by path.
pub fn parse_document(path: &Path) -> Result<(&'static str, Vec<ParsedPage>)> {
    let file_type = classify_file_type(path)
        .ok_or_else(|| anyhow!("unsupported file type: {}", path.display()))?;

    let pages = match file_type {
        "pdf" => parse_pdf(path)?,
        "docx" => parse_docx(path)?,
        "pptx" => parse_pptx(path)?,
        "markdown" => parse_markdown(path)?,
        "code" => parse_code(path)?,
        "text" => parse_text(path)?,
        _ => return Err(anyhow!("unsupported file type: {}", file_type)),
    };

    Ok((file_type, pages))
}

/// Chunk parsed pages into searchable raw chunks (~1500 chars max).
pub fn chunk_pages(pages: &[ParsedPage]) -> Vec<RawChunk> {
    let mut chunks = Vec::new();
    let max_chars = 1500;
    let overlap_chars = 200;

    for page in pages {
        let text = page.text.trim();
        if text.is_empty() {
            continue;
        }

        if text.len() <= max_chars {
            chunks.push(RawChunk {
                page_number: page.page_number,
                section: page.section.clone(),
                content: text.to_string(),
                token_count: estimate_token_count(text),
            });
            continue;
        }

        // Sliding window over long text
        let mut start = 0;
        while start < text.len() {
            let mut end = (start + max_chars).min(text.len());
            // Avoid slicing in middle of a UTF-8 character or word
            if end < text.len() {
                if let Some(pos) = text[start..end].rfind(' ') {
                    if pos > 200 {
                        end = start + pos;
                    }
                }
            }

            let slice = text[start..end].trim();
            if !slice.is_empty() {
                chunks.push(RawChunk {
                    page_number: page.page_number,
                    section: page.section.clone(),
                    content: slice.to_string(),
                    token_count: estimate_token_count(slice),
                });
            }

            if end >= text.len() {
                break;
            }
            start = end.saturating_sub(overlap_chars);
        }
    }

    chunks
}

/// Walk directory ignoring hidden and build directories (.git, node_modules, target, etc.).
pub fn discover_collection_files(folder: &Path) -> Vec<PathBuf> {
    let mut result = Vec::new();
    for entry in WalkDir::new(folder)
        .follow_links(true)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            if name.starts_with('.') {
                return false;
            }
            let lower = name.to_lowercase();
            !(lower == "target"
                || lower == "node_modules"
                || lower == "venv"
                || lower == ".gemini"
                || lower == "__pycache__")
        })
        .filter_map(|e| e.ok())
    {
        let p = entry.path();
        if p.is_file() && classify_file_type(p).is_some() {
            result.push(p.to_path_buf());
        }
    }
    result.sort();
    result
}

/// Execute an incremental indexing pass on a collection in SQLite.
pub fn run_incremental_index(
    conn: &mut Connection,
    collection_id: &str,
    folder_path: &Path,
    cancel_signal: Option<&AtomicBool>,
    embedder: Option<&dyn Embedder>,
) -> Result<IndexStats> {
    let mut stats = IndexStats {
        collection_id: collection_id.to_string(),
        ..Default::default()
    };

    if !folder_path.exists() || !folder_path.is_dir() {
        return Err(anyhow!(
            "collection folder does not exist: {}",
            folder_path.display()
        ));
    }

    let files = discover_collection_files(folder_path);
    stats.files_scanned = files.len();

    // Query existing indexed documents
    struct ExistingDoc {
        id: String,
        mtime: i64,
        file_size: i64,
        hash: String,
    }

    let mut existing_docs: std::collections::HashMap<String, ExistingDoc> =
        std::collections::HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id, file_path, mtime, file_size, hash FROM indexed_documents WHERE collection_id = ?",
        )?;
        let rows = stmt.query_map([collection_id], |r| {
            Ok((
                r.get::<_, String>(1)?,
                ExistingDoc {
                    id: r.get(0)?,
                    mtime: r.get(2)?,
                    file_size: r.get(3)?,
                    hash: r.get(4)?,
                },
            ))
        })?;
        for r in rows {
            let (path, doc) = r?;
            existing_docs.insert(path, doc);
        }
    }

    let mut seen_paths: std::collections::HashSet<String> = std::collections::HashSet::new();
    let now = Utc::now().to_rfc3339();

    for file_path in &files {
        if let Some(cancel) = cancel_signal {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
        }

        let canonical_str = file_path.to_string_lossy().to_string();
        seen_paths.insert(canonical_str.clone());

        let metadata = match std::fs::metadata(file_path) {
            Ok(m) => m,
            Err(e) => {
                stats.errors.push(format!("{}: {}", canonical_str, e));
                continue;
            }
        };

        let file_size = metadata.len() as i64;
        let mtime = metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        // Incremental check: if mtime and file_size match existing, skip parsing!
        if let Some(existing) = existing_docs.get(&canonical_str) {
            if existing.mtime == mtime && existing.file_size == file_size {
                stats.files_skipped += 1;
                continue;
            }
        }

        // File is new or changed: compute hash
        let hash = match compute_file_hash(file_path) {
            Ok(h) => h,
            Err(e) => {
                stats.errors.push(format!("{}: {}", canonical_str, e));
                continue;
            }
        };

        if let Some(existing) = existing_docs.get(&canonical_str) {
            if existing.hash == hash {
                // Content identical despite mtime change; update mtime and skip
                let _ = conn.execute(
                    "UPDATE indexed_documents SET mtime = ?, file_size = ? WHERE id = ?",
                    params![mtime, file_size, existing.id],
                );
                stats.files_skipped += 1;
                continue;
            }
        }

        // Parse and chunk
        let (file_type, pages) = match parse_document(file_path) {
            Ok(res) => res,
            Err(e) => {
                stats.errors.push(format!("{}: {}", canonical_str, e));
                continue;
            }
        };

        let chunks = chunk_pages(&pages);
        let page_count = pages.len() as i64;
        let chunk_count = chunks.len() as i64;
        let doc_id = format!("doc-{}", &hash[..16]);
        let file_name = file_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| canonical_str.clone());

        let tx = conn.transaction()?;

        // Delete existing chunks if updating
        tx.execute(
            "DELETE FROM document_chunks WHERE collection_id = ? AND file_path = ?",
            params![collection_id, canonical_str],
        )?;

        // Insert or replace indexed document
        tx.execute(
            "INSERT INTO indexed_documents (id, collection_id, file_path, file_name, file_type, file_size, mtime, hash, indexed_at, page_count, chunk_count)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(collection_id, file_path) DO UPDATE SET
                id = excluded.id,
                file_name = excluded.file_name,
                file_type = excluded.file_type,
                file_size = excluded.file_size,
                mtime = excluded.mtime,
                hash = excluded.hash,
                indexed_at = excluded.indexed_at,
                page_count = excluded.page_count,
                chunk_count = excluded.chunk_count;",
            params![
                doc_id,
                collection_id,
                canonical_str,
                file_name,
                file_type,
                file_size,
                mtime,
                hash,
                now,
                page_count,
                chunk_count,
            ],
        )?;

        // Insert chunks
        for (idx, c) in chunks.iter().enumerate() {
            let chunk_id = format!("{}-c{}", doc_id, idx);
            tx.execute(
                "INSERT INTO document_chunks (id, document_id, collection_id, file_path, file_name, chunk_index, page_number, section, content, token_count, created_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    chunk_id,
                    doc_id,
                    collection_id,
                    canonical_str,
                    file_name,
                    idx as i64,
                    c.page_number,
                    c.section,
                    c.content,
                    c.token_count,
                    now,
                ],
            )?;

            // If embedder provided, compute and store vector embedding
            if let Some(emb) = embedder {
                // Sync or blocking call for test/local runner
                let model_name = emb.model_name();
                let emb_res: Result<Vec<f32>> = tokio::task::block_in_place(|| {
                    tokio::runtime::Handle::current().block_on(emb.embed(&c.content))
                });
                if let Ok(vec) = emb_res {
                    let mut blob = Vec::with_capacity(vec.len() * 4);
                    for f in &vec {
                        blob.extend_from_slice(&f.to_le_bytes());
                    }
                    let _ = tx.execute(
                        "INSERT INTO document_chunk_embeddings (chunk_id, model, dimensions, embedding, created)
                         VALUES (?, ?, ?, ?, ?)
                         ON CONFLICT(chunk_id) DO UPDATE SET embedding = excluded.embedding;",
                        params![chunk_id, model_name, vec.len() as i64, blob, now],
                    );
                }
            }
        }

        tx.commit()?;

        stats.files_indexed += 1;
        stats.chunks_created += chunks.len();
    }

    // Delete removed files from DB
    for (old_path, old_doc) in existing_docs {
        if !seen_paths.contains(&old_path) {
            let _ = conn.execute(
                "DELETE FROM indexed_documents WHERE id = ?",
                params![old_doc.id],
            );
            stats.files_deleted += 1;
        }
    }

    // Update collection summary
    let file_count: i64 = conn.query_row(
        "SELECT count(*) FROM indexed_documents WHERE collection_id = ?",
        [collection_id],
        |r| r.get(0),
    )?;
    let chunk_count: i64 = conn.query_row(
        "SELECT count(*) FROM document_chunks WHERE collection_id = ?",
        [collection_id],
        |r| r.get(0),
    )?;

    conn.execute(
        "UPDATE document_collections SET file_count = ?, chunk_count = ?, last_indexed_at = ?, status = 'idle' WHERE id = ?",
        params![file_count, chunk_count, now, collection_id],
    )?;

    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migrations::migrate;
    use tempfile::tempdir;

    #[test]
    fn test_classify_file_types() {
        assert_eq!(classify_file_type(Path::new("paper.pdf")), Some("pdf"));
        assert_eq!(classify_file_type(Path::new("notes.docx")), Some("docx"));
        assert_eq!(classify_file_type(Path::new("deck.pptx")), Some("pptx"));
        assert_eq!(classify_file_type(Path::new("readme.md")), Some("markdown"));
        assert_eq!(classify_file_type(Path::new("main.rs")), Some("code"));
        assert_eq!(classify_file_type(Path::new("data.csv")), Some("text"));
        assert_eq!(classify_file_type(Path::new("binary.exe")), None);
    }

    #[test]
    fn test_parse_markdown_headings_and_sections() {
        let dir = tempdir().unwrap();
        let md_file = dir.path().join("spec.md");
        std::fs::write(
            &md_file,
            "# System Architecture\n\nThe system runs in background.\n\n## Security Model\n\nAll actions are gated.\n",
        )
        .unwrap();

        let (ft, pages) = parse_document(&md_file).unwrap();
        assert_eq!(ft, "markdown");
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].section.as_deref(), Some("System Architecture"));
        assert!(pages[0].text.contains("runs in background"));
        assert_eq!(pages[1].section.as_deref(), Some("Security Model"));
        assert!(pages[1].text.contains("All actions are gated"));
    }

    #[test]
    fn test_parse_code_line_ranges() {
        let dir = tempdir().unwrap();
        let code_file = dir.path().join("lib.rs");
        let content: String = (1..=100)
            .map(|i| format!("fn function_{}() {{ println!(\"{}\"); }}\n", i, i))
            .collect();
        std::fs::write(&code_file, content).unwrap();

        let (ft, pages) = parse_document(&code_file).unwrap();
        assert_eq!(ft, "code");
        assert!(pages.len() >= 2);
        assert_eq!(pages[0].section.as_deref(), Some("L1-L60"));
        assert_eq!(pages[1].section.as_deref(), Some("L51-L100"));
    }

    #[test]
    fn test_parse_docx_mock_archive() {
        let dir = tempdir().unwrap();
        let docx_path = dir.path().join("test.docx");

        // Create a minimal docx zip structure
        let file = File::create(&docx_path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        zip.start_file("word/document.xml", options).unwrap();
        use std::io::Write;
        zip.write_all(b"<w:document><w:body><w:p><w:r><w:t>First paragraph about artificial intelligence.</w:t></w:r></w:p><w:p><w:r><w:br w:type=\"page\"/><w:t>Second page on machine learning.</w:t></w:r></w:p></w:body></w:document>").unwrap();
        zip.finish().unwrap();

        let (ft, pages) = parse_document(&docx_path).unwrap();
        assert_eq!(ft, "docx");
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].page_number, Some(1));
        assert!(pages[0].text.contains("artificial intelligence"));
        assert_eq!(pages[1].page_number, Some(2));
        assert!(pages[1].text.contains("machine learning"));
    }

    #[test]
    fn test_parse_pptx_mock_archive() {
        let dir = tempdir().unwrap();
        let pptx_path = dir.path().join("presentation.pptx");

        let file = File::create(&pptx_path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        zip.start_file("ppt/slides/slide1.xml", options).unwrap();
        use std::io::Write;
        zip.write_all(b"<p:sld><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Title Slide: Autonomous Agents</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>").unwrap();

        zip.start_file("ppt/slides/slide2.xml", options).unwrap();
        zip.write_all(b"<p:sld><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Slide 2: Evaluation Metrics</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>").unwrap();
        zip.finish().unwrap();

        let (ft, pages) = parse_document(&pptx_path).unwrap();
        assert_eq!(ft, "pptx");
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].page_number, Some(1));
        assert_eq!(pages[0].section.as_deref(), Some("Slide 1"));
        assert!(pages[0].text.contains("Autonomous Agents"));
        assert_eq!(pages[1].page_number, Some(2));
        assert_eq!(pages[1].section.as_deref(), Some("Slide 2"));
        assert!(pages[1].text.contains("Evaluation Metrics"));
    }

    #[test]
    fn test_parse_pdf_document() {
        use lopdf::{dictionary, Document, Object, Stream};
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! {
                "F1" => font_id,
            },
        });
        let content = b"BT /F1 12 Tf 72 712 Td (Neural Networks and Deep Learning) Tj ET";
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.to_vec()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        let pages = dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        };
        doc.objects.insert(pages_id, Object::Dictionary(pages));
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);

        let dir = tempdir().unwrap();
        let pdf_path = dir.path().join("neural_networks.pdf");
        doc.save(&pdf_path).unwrap();

        let (ft, pages) = parse_document(&pdf_path).unwrap();
        assert_eq!(ft, "pdf");
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].page_number, Some(1));
        assert!(pages[0].text.contains("Neural Networks"));
    }

    #[test]
    fn test_incremental_indexing_workflow() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();

        let dir = tempdir().unwrap();
        let folder = dir.path();

        // Create collection
        conn.execute(
            "INSERT INTO document_collections (id, name, folder_path, created_at)
             VALUES ('col-test', 'Research Papers', ?, 'now')",
            params![folder.to_string_lossy().to_string()],
        )
        .unwrap();

        // Create file 1 (markdown)
        let f1 = folder.join("paper1.md");
        std::fs::write(
            &f1,
            "# Quantum Computing\n\nQuantum bits and superposition.\n",
        )
        .unwrap();

        // Create file 2 (code)
        let f2 = folder.join("sim.py");
        std::fs::write(&f2, "def simulate():\n    return 'quantum state'\n").unwrap();

        // Pass 1: Initial index
        let stats1 = run_incremental_index(&mut conn, "col-test", folder, None, None).unwrap();
        assert_eq!(stats1.files_scanned, 2);
        assert_eq!(stats1.files_indexed, 2);
        assert_eq!(stats1.files_skipped, 0);
        assert_eq!(stats1.files_deleted, 0);

        // Verify FTS5 indexed chunks
        let fts_count: i64 = conn
            .query_row(
                "SELECT count(*) FROM document_chunks_fts WHERE document_chunks_fts MATCH 'superposition'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(fts_count, 1);

        // Pass 2: Re-index with no changes -> All skipped!
        let stats2 = run_incremental_index(&mut conn, "col-test", folder, None, None).unwrap();
        assert_eq!(stats2.files_scanned, 2);
        assert_eq!(stats2.files_indexed, 0);
        assert_eq!(stats2.files_skipped, 2);
        assert_eq!(stats2.files_deleted, 0);

        // Pass 3: Modify one file -> Only that file is re-indexed
        // Wait 1 second or manually update mtime to ensure mtime changes
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(
            &f1,
            "# Quantum Computing v2\n\nEntanglement and error correction algorithms.\n",
        )
        .unwrap();

        let stats3 = run_incremental_index(&mut conn, "col-test", folder, None, None).unwrap();
        assert_eq!(stats3.files_scanned, 2);
        assert_eq!(stats3.files_indexed, 1);
        assert_eq!(stats3.files_skipped, 1);
        assert_eq!(stats3.files_deleted, 0);

        // Verify old keyword is gone from FTS5 and new keyword is present
        let old_match: i64 = conn
            .query_row(
                "SELECT count(*) FROM document_chunks_fts WHERE document_chunks_fts MATCH 'superposition'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(old_match, 0);

        let new_match: i64 = conn
            .query_row(
                "SELECT count(*) FROM document_chunks_fts WHERE document_chunks_fts MATCH 'entanglement'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(new_match, 1);

        // Pass 4: Delete a file -> Deleted from index
        std::fs::remove_file(&f2).unwrap();
        let stats4 = run_incremental_index(&mut conn, "col-test", folder, None, None).unwrap();
        assert_eq!(stats4.files_scanned, 1);
        assert_eq!(stats4.files_indexed, 0);
        assert_eq!(stats4.files_skipped, 1);
        assert_eq!(stats4.files_deleted, 1);

        let remaining_docs: i64 = conn
            .query_row(
                "SELECT count(*) FROM indexed_documents WHERE collection_id = 'col-test'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(remaining_docs, 1);
    }
}
