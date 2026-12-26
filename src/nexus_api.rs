//! Saf Rust Nexus Mods GraphQL API istemcisi (ureq + rustls, Python yok).

use crate::models::{NexusModSummary, NexusRequirement, RemoteFileInfo};
use crate::scanner::parse_nexus_mod_id;
use crate::version::compare_versions;
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::time::Duration;

const GRAPHQL_ENDPOINT: &str = "https://api.nexusmods.com/v2/graphql";
const STARDEW_GAME_ID: &str = "1303";
const STARDEW_DOMAIN: &str = "stardewvalley";

const SEARCH_QUERY: &str = r#"
query SearchStardewMods($filter: ModsFilter, $sort: [ModsSort!], $count: Int, $offset: Int) {
  mods(filter: $filter, sort: $sort, count: $count, offset: $offset) {
    totalCount
    nodes {
      modId
      name
      version
      summary
      author
      endorsements
      downloads
      adultContent
    }
  }
}
"#;

const FILES_QUERY: &str = r#"
query GetModFiles($modId: ID!, $gameId: ID!) {
  modFiles(modId: $modId, gameId: $gameId) {
    fileId
    name
    version
    category
    date
    sizeInBytes
  }
}
"#;

const REQS_QUERY: &str = r#"
query GetModRequirements($filter: ModsFilter) {
  mods(filter: $filter, count: 1) {
    nodes {
      modId
      name
      modRequirements {
        nexusRequirements {
          nodes {
            modId
            modName
            notes
            gameId
          }
        }
      }
    }
  }
}
"#;

pub fn format_count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1} Mn", n as f64 / 1_000_000.0).replace('.', ",")
    } else if n >= 1_000 {
        format!("{:.1} B", n as f64 / 1_000.0).replace('.', ",")
    } else {
        n.to_string()
    }
}

fn post_graphql(query: &str, variables: Value) -> Result<Value, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .build();
    let resp = agent
        .post(GRAPHQL_ENDPOINT)
        .set("Content-Type", "application/json")
        .set("Accept", "application/json")
        .set("User-Agent", "StardewModUpdater/2.0 (Rust)")
        .send_json(json!({ "query": query, "variables": variables }))
        .map_err(|e| format!("Nexus API bağlantı hatası: {e}"))?;

    let data: Value = resp
        .into_json()
        .map_err(|e| format!("Nexus API yanıt hatası: {e}"))?;

    if let Some(errs) = data.get("errors").and_then(Value::as_array) {
        if let Some(first) = errs.first() {
            let msg = first
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("API error");
            return Err(format!("Nexus API: {msg}"));
        }
    }
    Ok(data)
}

fn node_to_summary(node: &Value) -> NexusModSummary {
    let summary = node
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or("")
        .replace(['\r', '\n'], " ")
        .trim()
        .to_string();
    let mod_id = node.get("modId").and_then(Value::as_u64).unwrap_or(0);
    NexusModSummary {
        mod_id,
        name: node
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(&format!("Mod #{mod_id}"))
            .trim()
            .to_string(),
        version: node
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string(),
        summary,
        author: node
            .get("author")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string(),
        endorsements: node.get("endorsements").and_then(Value::as_u64).unwrap_or(0),
        downloads: node.get("downloads").and_then(Value::as_u64).unwrap_or(0),
        adult_content: node
            .get("adultContent")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

pub fn get_mod_by_id(mod_id: u64) -> Result<Option<NexusModSummary>, String> {
    if mod_id == 0 {
        return Ok(None);
    }
    let vars = json!({
        "filter": {
            "gameId": [{ "value": STARDEW_GAME_ID, "op": "EQUALS" }],
            "modId": [{ "value": mod_id.to_string(), "op": "EQUALS" }]
        },
        "sort": [],
        "count": 1,
        "offset": 0
    });
    let data = post_graphql(SEARCH_QUERY, vars)?;
    let node = data
        .pointer("/data/mods/nodes")
        .and_then(Value::as_array)
        .and_then(|a| a.first());
    Ok(node.map(node_to_summary))
}

pub fn search_mods(
    query: &str,
    sort: &str,
    count: u32,
    offset: u32,
    hide_adult: bool,
) -> Result<(Vec<NexusModSummary>, u64), String> {
    let cleaned = query.trim();
    if let Some(direct_id) = parse_nexus_mod_id(cleaned) {
        return match get_mod_by_id(direct_id)? {
            Some(item) if !(hide_adult && item.adult_content) => Ok((vec![item], 1)),
            _ => Ok((Vec::new(), 0)),
        };
    }

    let sort_key = match sort {
        "downloads" | "updatedAt" | "createdAt" => sort,
        _ => "endorsements",
    };

    let mut filter = serde_json::Map::new();
    filter.insert(
        "gameDomainName".into(),
        json!([{ "value": STARDEW_DOMAIN, "op": "EQUALS" }]),
    );
    if !cleaned.is_empty() {
        filter.insert(
            "name".into(),
            json!([{ "value": cleaned, "op": "WILDCARD" }]),
        );
    }
    if hide_adult {
        filter.insert(
            "adultContent".into(),
            json!([{ "value": false, "op": "EQUALS" }]),
        );
    }

    let vars = json!({
        "filter": Value::Object(filter),
        "sort": [{ sort_key: { "direction": "DESC" } }],
        "count": count.clamp(1, 50),
        "offset": offset
    });

    let data = post_graphql(SEARCH_QUERY, vars)?;
    let total = data
        .pointer("/data/mods/totalCount")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let nodes = data
        .pointer("/data/mods/nodes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    Ok((nodes.iter().map(node_to_summary).collect(), total))
}

pub fn get_main_files(mod_id: u64) -> Result<Vec<RemoteFileInfo>, String> {
    let vars = json!({
        "modId": mod_id.to_string(),
        "gameId": STARDEW_GAME_ID
    });
    let data = post_graphql(FILES_QUERY, vars)?;
    let arr = data
        .pointer("/data/modFiles")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut main_files = Vec::new();
    for item in arr {
        let cat = item
            .get("category")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_uppercase();
        if cat != "MAIN" {
            continue;
        }
        let file_id = item.get("fileId").and_then(Value::as_u64);
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Main File")
            .trim()
            .to_string();
        let version = item
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let date = item.get("date").and_then(Value::as_i64).unwrap_or(0);
        let size_bytes = item
            .get("sizeInBytes")
            .and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
            })
            .unwrap_or(0);
        main_files.push(RemoteFileInfo {
            file_id,
            name,
            version,
            size_bytes,
            date,
        });
    }
    Ok(main_files)
}

pub fn pick_best_main_file(files: &[RemoteFileInfo], local_name: &str) -> Option<RemoteFileInfo> {
    if files.is_empty() {
        return None;
    }
    let target = local_name.trim().to_lowercase();
    let score = |f: &RemoteFileInfo| -> i32 {
        if target.is_empty() {
            return 0;
        }
        let fname = f.name.to_lowercase();
        if fname == target {
            3
        } else if fname.contains(&target) || target.contains(&fname) {
            2
        } else {
            0
        }
    };

    let mut best = &files[0];
    for cand in &files[1..] {
        match compare_versions(&cand.version, &best.version) {
            Ordering::Greater => best = cand,
            Ordering::Equal => {
                if score(cand) > score(best)
                    || (score(cand) == score(best) && cand.date > best.date)
                {
                    best = cand;
                }
            }
            Ordering::Less => {}
        }
    }
    Some(best.clone())
}

pub fn get_mod_requirements(mod_id: u64) -> Result<Vec<NexusRequirement>, String> {
    let vars = json!({
        "filter": {
            "gameId": [{ "value": STARDEW_GAME_ID, "op": "EQUALS" }],
            "modId": [{ "value": mod_id.to_string(), "op": "EQUALS" }]
        }
    });
    let data = post_graphql(REQS_QUERY, vars)?;
    let req_nodes = data
        .pointer("/data/mods/nodes/0/modRequirements/nexusRequirements/nodes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for r in req_nodes {
        let rid = r
            .get("modId")
            .and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
            })
            .unwrap_or(0);
        if rid == 0 || rid == mod_id || !seen.insert(rid) {
            continue;
        }
        let game_id = r
            .get("gameId")
            .and_then(|v| {
                v.as_u64()
                    .map(|n| n.to_string())
                    .or_else(|| v.as_str().map(|s| s.to_string()))
            })
            .unwrap_or_else(|| STARDEW_GAME_ID.to_string());
        if game_id != STARDEW_GAME_ID {
            continue;
        }
        out.push(NexusRequirement {
            mod_id: rid,
            mod_name: r
                .get("modName")
                .and_then(Value::as_str)
                .unwrap_or(&format!("Mod #{rid}"))
                .trim()
                .to_string(),
            notes: r
                .get("notes")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string(),
        });
    }
    Ok(out)
}
