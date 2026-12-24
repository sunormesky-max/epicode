use super::registry::{Tool, FAMILIES, TOOLS};
use super::*;

impl McpHandler {
    /// The flat registry: every callable tool as `tools/list` shows it under
    /// `EPICODE_MCP_CATALOG=full`. Public counts (e.g. `/api/stats/public`)
    /// must derive from the catalog, never a literal.
    pub fn tool_catalog() -> serde_json::Value {
        serde_json::json!({
            "resultType": "complete",
            "ttlMs": 300000,
            "cacheScope": "private",
            "tools": TOOLS.iter().map(Tool::listing).collect::<Vec<_>>(),
        })
    }

    /// What `tools/list` advertises under a profile: the compact family
    /// catalog by default, the flat registry under `EPICODE_MCP_CATALOG=full`.
    pub fn advertised_catalog(profile: CatalogProfile) -> serde_json::Value {
        match profile {
            CatalogProfile::Full => Self::tool_catalog(),
            CatalogProfile::Compact => Self::compact_catalog(),
        }
    }

    /// Derive the compact catalog from the table: one tool per [`Family`],
    /// `operation` selects the tool and every other argument is passed to it
    /// verbatim. Nothing is hand-written here, so a tool can never drift from
    /// its family entry.
    pub fn compact_catalog() -> serde_json::Value {
        use std::collections::BTreeMap;
        let output_schema = Self::smrp_output_schema();
        let mut tools = Vec::with_capacity(FAMILIES.len());
        for family in FAMILIES {
            let mut op_lines = Vec::new();
            let mut enum_values = Vec::new();
            // param name → groups of (ops sharing one schema, schema)
            let mut params: BTreeMap<String, Vec<(Vec<String>, serde_json::Value)>> =
                BTreeMap::new();
            let mut read_only = true;
            let mut idempotent = true;
            let mut destructive = false;
            let mut open_world = false;
            for tool in family.tools() {
                let schema = tool.input_schema();
                let required: Vec<&str> = schema["required"]
                    .as_array()
                    .map(|r| r.iter().filter_map(|v| v.as_str()).collect())
                    .unwrap_or_default();
                let mut names: Vec<String> = Vec::new();
                for (name, param) in schema["properties"].as_object().into_iter().flatten() {
                    let slot = params.entry(name.clone()).or_default();
                    match slot.iter_mut().find(|(_, s)| s == param) {
                        Some(entry) => entry.0.push(tool.op.to_string()),
                        None => slot.push((vec![tool.op.to_string()], param.clone())),
                    }
                    names.push(if required.contains(&name.as_str()) {
                        format!("{name}*")
                    } else {
                        name.clone()
                    });
                }
                op_lines.push(format!(
                    "- `{}` → {}: {} Params: {}",
                    tool.op,
                    tool.name,
                    catalog_summary(tool),
                    if names.is_empty() {
                        "none".to_string()
                    } else {
                        names.join(", ")
                    }
                ));
                enum_values.push(tool.op);
                let (ro, de, id, ow) = tool.class.hints();
                read_only &= ro;
                idempotent &= id;
                destructive |= de;
                open_world |= ow;
            }
            let mut properties = serde_json::Map::new();
            for (name, groups) in params {
                let description = groups
                    .iter()
                    .map(|(ops, schema)| {
                        let d = schema["description"].as_str().unwrap_or("");
                        if groups.len() == 1 {
                            d.to_string()
                        } else {
                            format!("[{}] {d}", ops.join(", "))
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" | ");
                let mut schema = groups[0].1.clone();
                schema["description"] = serde_json::Value::String(description);
                properties.insert(name, schema);
            }
            properties.insert(
                "operation".into(),
                serde_json::json!({
                    "type": "string",
                    "enum": enum_values,
                    "description": format!(
                        "One operation per call (`*` marks required params):\n{}",
                        op_lines.join("\n")
                    )
                }),
            );
            tools.push(serde_json::json!({
                "name": family.name,
                "description": format!(
                    "{}. Call it with `operation` plus that operation's params. The flat tool names it maps to \
                     (e.g. {}) stay callable for existing clients but are no longer listed.",
                    family.summary,
                    family.tools().next().map(|t| t.name).unwrap_or("")
                ),
                "inputSchema": {
                    "type": "object",
                    "properties": properties,
                    "required": ["operation"]
                },
                "outputSchema": output_schema,
                "annotations": {
                    "readOnlyHint": read_only,
                    "destructiveHint": destructive,
                    "idempotentHint": idempotent,
                    "openWorldHint": open_world
                }
            }));
        }
        serde_json::json!({
            "resultType": "complete",
            "ttlMs": 300000,
            "cacheScope": "private",
            "tools": tools
        })
    }

    /// A call to a family tool resolves to one of its tools with `operation`
    /// stripped. `Ok(None)` = not a family name (a flat tool or unknown).
    pub fn resolve_family_call(
        name: &str,
        args: &serde_json::Value,
    ) -> Result<Option<(&'static str, serde_json::Value)>, String> {
        let Some(family) = FAMILIES.iter().find(|f| f.name == name) else {
            return Ok(None);
        };
        let ops = || family.ops().join(", ");
        let mut rest = args.as_object().cloned().unwrap_or_default();
        let Some(op) = rest
            .remove("operation")
            .and_then(|v| v.as_str().map(String::from))
        else {
            return Err(format!("`operation` is required (one of: {})", ops()));
        };
        match family.tools().find(|t| t.op == op) {
            Some(tool) => Ok(Some((tool.name, serde_json::Value::Object(rest)))),
            None => Err(format!(
                "unknown operation `{op}` for `{name}` (one of: {})",
                ops()
            )),
        }
    }
}

/// The one-liner shown for a tool in the family operation list.
/// `memory_search` keeps its recent-memories hint, which is its second
/// sentence, by joining that sentence with a semicolon. The tool's own
/// description stays two sentences. Other tools stay on the first sentence.
fn catalog_summary(tool: &Tool) -> String {
    if tool.name == "memory_search" {
        let joined = tool.description.replacen(". For ", "; for ", 1);
        return first_sentence_or_two(&joined);
    }
    first_sentence(tool.description)
}

/// Like `first_sentence`, but the discovery line may be long enough to keep
/// the recent-memories hint. The shared 160-character cap would cut it.
fn first_sentence_or_two(text: &str) -> String {
    let cut = text
        .find(". ")
        .or_else(|| text.find('\n'))
        .unwrap_or(text.len());
    text[..cut].trim().trim_end_matches('.').to_string()
}

/// First sentence of a tool description, capped — the one-liner in an op list.
fn first_sentence(text: &str) -> String {
    let cut = text
        .find(". ")
        .or_else(|| text.find('\n'))
        .unwrap_or(text.len());
    let mut s = text[..cut].trim().trim_end_matches('.').to_string();
    if s.chars().count() > 160 {
        s = s.chars().take(157).collect::<String>() + "…";
    }
    s
}

/// How the catalog is listed. Compact is the v2.15 default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogProfile {
    Compact,
    Full,
}

impl CatalogProfile {
    pub fn from_env() -> Self {
        match std::env::var("EPICODE_MCP_CATALOG").as_deref() {
            Ok("full") => CatalogProfile::Full,
            _ => CatalogProfile::Compact,
        }
    }
}
