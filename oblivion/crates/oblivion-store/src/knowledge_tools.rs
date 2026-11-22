//! Tool provider for searching local knowledge collections: `knowledge_search`.

use std::sync::Arc;

use oblivion_providers::ToolSpec;
use oblivion_tools::{Risk, ToolFuture, ToolProvider};
use serde_json::{json, Value};

use crate::Store;

/// Provides the `knowledge_search` tool for searching indexed local documents.
pub struct KnowledgeTools {
    store: Arc<Store>,
}

impl KnowledgeTools {
    pub fn new(store: Arc<Store>) -> Self {
        Self { store }
    }

    fn exec_search(&self, args: &Value) -> Result<String, String> {
        let query = args
            .get("query")
            .and_then(Value::as_str)
            .ok_or_else(|| "missing required parameter 'query'".to_string())?;

        let collection = args.get("collection").and_then(Value::as_str);

        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .unwrap_or(5)
            .clamp(1, 20) as usize;

        let results = self
            .store
            .search_documents_hybrid(collection, query, limit)
            .map_err(|e| format!("knowledge search failed: {e}"))?;

        if results.is_empty() {
            return Ok(format!(
                "No document excerpts found matching query: '{query}'"
            ));
        }

        let mut lines = Vec::new();
        lines.push(format!(
            "Found {} result(s) in local documents:",
            results.len()
        ));
        for (i, r) in results.iter().enumerate() {
            lines.push(format!("\n[{}] {}", i + 1, r.citation));
            lines.push(format!("File: {}", r.file_path));
            lines.push(format!("Collection: {}", r.collection_name));
            lines.push("Excerpt:".to_string());
            lines.push(r.content.clone());
        }

        Ok(lines.join("\n"))
    }
}

impl ToolProvider for KnowledgeTools {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![ToolSpec {
            name: "knowledge_search".into(),
            description: "Search local indexed document collections (PDF, Word, PowerPoint, Markdown, code, text) using hybrid keyword and semantic vector search. Returns relevant excerpts with exact file path and page/slide citations.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Natural language query or keywords to search across indexed documents."
                    },
                    "collection": {
                        "type": "string",
                        "description": "Optional name or ID of a specific collection to restrict search to."
                    },
                    "limit": {
                        "type": "integer",
                        "description": "Maximum number of citation excerpts to return (1 to 20, default 5)."
                    }
                },
                "required": ["query"]
            }),
        }]
    }

    fn handles(&self, name: &str) -> bool {
        name == "knowledge_search"
    }

    fn is_untrusted(&self, _name: &str, _args: &Value) -> bool {
        true
    }

    fn risk(&self, _name: &str, _args: &Value) -> Risk {
        Risk::Safe
    }

    fn subject(&self, _name: &str, args: &Value) -> String {
        args.get("query")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }

    fn execute<'a>(&'a self, name: &'a str, args: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            match name {
                "knowledge_search" => self.exec_search(args),
                other => Err(format!("unknown knowledge tool '{other}'")),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_knowledge_search_tool_provider() {
        let store = Arc::new(Store::in_memory().unwrap());
        let dir = tempdir().unwrap();
        let folder = dir.path();

        let paper = folder.join("attention.md");
        std::fs::write(
            &paper,
            "# Attention Is All You Need\n\nThe Transformer model uses multi-head self-attention.\n",
        )
        .unwrap();

        let col = store
            .create_collection("AI Papers", &folder.to_string_lossy())
            .unwrap();
        store.index_collection(&col.id).unwrap();

        let tools = KnowledgeTools::new(store);
        let specs = tools.specs();
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].name, "knowledge_search");

        assert_eq!(
            tools.risk("knowledge_search", &json!({"query": "transformer"})),
            Risk::Safe
        );

        let out = tools
            .execute("knowledge_search", &json!({"query": "transformer"}))
            .await
            .unwrap();
        assert!(out.contains("Found 1 result(s) in local documents"));
        assert!(out.contains("attention.md"));
        assert!(out.contains("multi-head self-attention"));
    }
}
