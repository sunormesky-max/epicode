use super::registry::{ToolClass, TOOLS};
use super::{CatalogProfile, McpHandler, FAMILIES};
use std::collections::BTreeSet;

fn repo_file(rel: &str) -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn names(catalog: &serde_json::Value) -> Vec<String> {
    catalog["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .map(|t| t["name"].as_str().expect("tool name").to_string())
        .collect()
}

/// The table is the whole registry: `tools/list` is the table in order, every
/// row sits in exactly one listed family, a family name never shadows a flat
/// tool, and each row carries the permission and annotation class the gates
/// read. Dispatch reads the same rows, so nothing can be listed but missing.
#[test]
fn the_table_is_the_whole_registry() {
    let listed = names(&McpHandler::tool_catalog());
    let table: Vec<&str> = TOOLS.iter().map(|t| t.name).collect();
    assert_eq!(listed, table, "tools/list must be the table, in order");
    let unique: BTreeSet<&str> = table.iter().copied().collect();
    assert_eq!(
        unique.len(),
        table.len(),
        "duplicate tool names in the table"
    );

    let family_names: BTreeSet<&str> = FAMILIES.iter().map(|f| f.name).collect();
    assert_eq!(family_names.len(), FAMILIES.len(), "duplicate family names");
    let mut covered: BTreeSet<&str> = BTreeSet::new();
    for family in FAMILIES {
        let mut ops = BTreeSet::new();
        let mut rows = 0;
        for t in family.tools() {
            assert!(
                !family_names.contains(t.name),
                "family {} collides with the flat tool {}",
                family.name,
                t.name
            );
            assert!(covered.insert(t.name), "{} sits in two families", t.name);
            assert!(
                ops.insert(t.op),
                "family {}: duplicate op {}",
                family.name,
                t.op
            );
            rows += 1;
        }
        assert!(rows > 0, "family {} has no tools", family.name);
    }
    let orphans: Vec<_> = table.iter().filter(|n| !covered.contains(**n)).collect();
    assert!(
        orphans.is_empty(),
        "tools without a listed family: {orphans:?}"
    );

    for t in TOOLS {
        let is_read_only = t.class == ToolClass::ReadOnly;
        assert_eq!(
            t.annotations()["readOnlyHint"].as_bool(),
            Some(is_read_only),
            "{}: readOnlyHint must follow its class",
            t.name
        );
        let is_destructive = t.class == ToolClass::Destructive;
        assert_eq!(
            t.annotations()["destructiveHint"].as_bool(),
            Some(is_destructive),
            "{}: destructiveHint must follow its class",
            t.name
        );
        assert_eq!(
            McpHandler::tool_permission(t.name),
            Some(t.permission),
            "{}: the role gate must read the row's permission",
            t.name
        );
        // the selector key must stay free: no flat tool may take an `operation`
        assert!(
            t.input_schema()["properties"].get("operation").is_none(),
            "{} takes an `operation` param, which the family selector reserves",
            t.name
        );
    }
}

#[test]
fn schemas_are_well_formed() {
    for profile in [CatalogProfile::Full, CatalogProfile::Compact] {
        for t in McpHandler::advertised_catalog(profile)["tools"]
            .as_array()
            .unwrap()
        {
            let n = t["name"].as_str().unwrap();
            let schema = &t["inputSchema"];
            assert_eq!(schema["type"], "object", "{n}: inputSchema.type");
            let props = schema["properties"].as_object();
            for r in schema["required"].as_array().into_iter().flatten() {
                let r = r.as_str().unwrap();
                assert!(
                    props.is_some_and(|p| p.contains_key(r)),
                    "{n}: required `{r}` not in properties"
                );
            }
        }
    }
}

#[test]
fn family_calls_resolve_to_the_flat_tools() {
    let (legacy, rest) = McpHandler::resolve_family_call(
        "memory",
        &serde_json::json!({ "operation": "search", "query": "x", "limit": 3 }),
    )
    .unwrap()
    .expect("memory is a family");
    assert_eq!(legacy, "memory_search");
    assert_eq!(rest, serde_json::json!({ "query": "x", "limit": 3 }));
    assert!(
        McpHandler::resolve_family_call("memory_search", &serde_json::json!({}))
            .unwrap()
            .is_none()
    );
    // only `operation` is stripped: a tool's own params pass through verbatim
    let (legacy, rest) = McpHandler::resolve_family_call(
        "space",
        &serde_json::json!({ "operation": "relations", "id": 1, "inline_content": true }),
    )
    .unwrap()
    .unwrap();
    assert_eq!(legacy, "knowledge_relations");
    assert_eq!(rest, serde_json::json!({ "id": 1, "inline_content": true }));
    let err = McpHandler::resolve_family_call("memory", &serde_json::json!({ "query": "x" }))
        .unwrap_err();
    assert!(err.contains("`operation` is required"), "{err}");
    let err =
        McpHandler::resolve_family_call("memory", &serde_json::json!({ "operation": "nope" }))
            .unwrap_err();
    assert!(err.contains("unknown operation `nope`"), "{err}");
}

#[test]
fn advertised_catalog_matches_registry() {
    // what clients see: the compact family catalog
    let public = names(&McpHandler::advertised_catalog(CatalogProfile::Compact));
    assert_eq!(McpHandler::public_tool_count(), public.len());
    assert!(
        public.len() < names(&McpHandler::tool_catalog()).len(),
        "the default listing must be the compact one"
    );

    let disc: serde_json::Value =
        serde_json::from_str(&repo_file(".well-known/mcp/discovery.json")).expect("discovery.json");
    let advertised: Vec<String> = names(&disc);
    assert_eq!(
        advertised, public,
        ".well-known/mcp/discovery.json drifted from tools/list"
    );
    // Full-object equality: descriptions, input schemas (params/defaults/enums)
    // and annotations must match too — names alone let schemas drift.
    let live = McpHandler::advertised_catalog(CatalogProfile::Compact);
    for (d, l) in disc["tools"]
        .as_array()
        .unwrap()
        .iter()
        .zip(live["tools"].as_array().unwrap())
    {
        for key in ["description", "inputSchema", "annotations"] {
            assert_eq!(
                d[key], l[key],
                "discovery.json {key} of {} drifted from tools/list — run \
                 `cargo test --lib regenerate_discovery_manifest -- --ignored`",
                l["name"]
            );
        }
    }

    // Marketing / docs copy: any "<N> MCP tools" / "<N> 个 MCP 工具" claim must not
    // exceed the real public count, and an exact claim must equal it.
    let count = public.len();
    for rel in [
        "README.md",
        "README.zh.md",
        "frontend/index.html",
        "frontend/public/llms.txt",
        "frontend/src/i18n/translations.ts",
        "frontend/src/lib/page-meta.ts",
        "mcp-bridge/README.md",
    ] {
        let text = repo_file(rel);
        for (i, _) in text.match_indices("MCP") {
            let before = text[..i].trim_end().trim_end_matches('个').trim_end();
            let digits: String = before
                .trim_end_matches('+')
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit())
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let after = &text[i + 3..];
            let about_tools =
                after.trim_start().starts_with("tool") || after.trim_start().starts_with("工具");
            if digits.is_empty() || !about_tools {
                continue;
            }
            let n: usize = digits.parse().unwrap();
            if before.ends_with('+') {
                assert!(n <= count, "{rel}: claims {n}+ MCP tools, actual {count}");
            } else {
                assert_eq!(n, count, "{rel}: claims {n} MCP tools, actual {count}");
            }
        }
    }
}

/// Regenerate `.well-known/mcp/discovery.json` from the live registry:
/// `cargo test --lib regenerate_discovery_manifest -- --ignored`
#[test]
#[ignore]
fn regenerate_discovery_manifest() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.well-known/mcp/discovery.json");
    let mut disc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    disc["tools"] = McpHandler::advertised_catalog(CatalogProfile::Compact)["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            serde_json::json!({
                "name": t["name"],
                "description": t["description"],
                "inputSchema": t["inputSchema"],
                "annotations": t["annotations"],
            })
        })
        .collect();
    std::fs::write(&path, serde_json::to_string_pretty(&disc).unwrap() + "\n").unwrap();
}

#[test]
fn advertised_resources_are_readable() {
    let h = McpHandler::new(std::sync::Arc::new(super::tests::isolated_engine()));
    let call = |method: &str, params: serde_json::Value| {
        h.handle(super::McpRequest {
            jsonrpc: "2.0".into(),
            id: Some(serde_json::json!(1)),
            method: method.into(),
            params: Some(params),
        })
    };
    let init = call("initialize", serde_json::json!({}));
    let caps = &init.result.expect("initialize")["capabilities"];
    for cap in caps.as_object().unwrap().keys() {
        let probe = match cap.as_str() {
            "tools" => "tools/list",
            "resources" => "resources/list",
            "prompts" => "prompts/list",
            other => panic!("capability {other} has no probe; add one"),
        };
        let r = call(probe, serde_json::json!({}));
        assert!(
            r.error.is_none(),
            "capability {cap} advertised but {probe} fails"
        );
    }
    let list = call("resources/list", serde_json::json!({}));
    let listed: Vec<String> = list.result.unwrap()["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["uri"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(listed, McpHandler::RESOURCE_URIS);
    for uri in &listed {
        let r = call("resources/read", serde_json::json!({ "uri": uri }));
        assert!(r.error.is_none(), "{uri}: {:?}", r.error.map(|e| e.message));
        let c = &r.result.unwrap()["contents"][0];
        assert_eq!(c["uri"], uri.as_str());
        let parsed: serde_json::Value = serde_json::from_str(c["text"].as_str().unwrap()).unwrap();
        assert_eq!(parsed["protocol"]["ok"], true, "{uri}: {parsed}");
    }
    let missing = call(
        "resources/read",
        serde_json::json!({ "uri": "epicode://nope" }),
    );
    assert_eq!(missing.error.unwrap().code, -32002);
    let disc: serde_json::Value =
        serde_json::from_str(&repo_file(".well-known/mcp/discovery.json")).unwrap();
    let disc_uris: Vec<&str> = disc["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["uri"].as_str().unwrap())
        .collect();
    assert_eq!(disc_uris, McpHandler::RESOURCE_URIS);
}
