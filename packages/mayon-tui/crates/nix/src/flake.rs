//! Parse the repository `flake.lock` into top-level flake inputs.
//!
//! Only the lock file is read — evaluating the flake, the store or the network
//! is never involved. The walk starts at the root node and reports each top-level
//! input with its locked revision, source type, owner/repository and lock time.
//! Transitive nodes are counted but not listed; they are reachable through the
//! root inputs' own lock entries.

use serde::Serialize;
use serde_json::{Map, Value};
use std::{fs, path::Path};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FlakeInput {
    pub name: String,
    /// Key of the node this input resolves to in `nodes` (differs from `name`
    /// when several inputs share one locked node).
    pub node: String,
    pub input_type: Option<String>,
    pub owner: Option<String>,
    pub repo: Option<String>,
    pub rev: Option<String>,
    /// First seven characters of `rev`, for the compact table column.
    pub rev7: Option<String>,
    /// `locked.lastModified` as Unix seconds.
    pub locked_at: Option<i64>,
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FlakeReport {
    /// `flake.lock` path read by this run; `None` when no lock was found.
    pub lock_path: Option<String>,
    pub found: bool,
    pub version: Option<u64>,
    /// Number of nodes in the lock (top-level inputs plus transitive refs).
    pub nodes: usize,
    pub inputs: Vec<FlakeInput>,
}

impl FlakeReport {
    pub fn missing() -> Self {
        Self {
            lock_path: None,
            found: false,
            version: None,
            nodes: 0,
            inputs: Vec::new(),
        }
    }
}

/// Read and parse a lock file. Errors are warnings: a missing or unreadable
/// `flake.lock` must not stop the rest of the report.
pub fn read(path: Option<&Path>) -> (FlakeReport, Vec<String>) {
    let mut warnings = Vec::new();
    let Some(path) = path else {
        return (FlakeReport::missing(), warnings);
    };
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            warnings.push(format!("无法读取 flake.lock {}: {error}", path.display()));
            return (
                FlakeReport {
                    lock_path: Some(path.display().to_string()),
                    ..FlakeReport::missing()
                },
                warnings,
            );
        }
    };
    match parse(&text) {
        Ok((version, nodes, inputs)) => (
            FlakeReport {
                lock_path: Some(path.display().to_string()),
                found: true,
                version,
                nodes,
                inputs,
            },
            warnings,
        ),
        Err(error) => {
            warnings.push(format!("无法解析 flake.lock {}: {error}", path.display()));
            (
                FlakeReport {
                    lock_path: Some(path.display().to_string()),
                    ..FlakeReport::missing()
                },
                warnings,
            )
        }
    }
}

type ParsedLock = (Option<u64>, usize, Vec<FlakeInput>);

/// Parse lock text into `(version, node_count, top_level_inputs)`.
pub fn parse(text: &str) -> Result<ParsedLock, String> {
    let document: Value =
        serde_json::from_str(text).map_err(|error| format!("JSON 无效: {error}"))?;
    let nodes = document
        .get("nodes")
        .and_then(Value::as_object)
        .ok_or_else(|| "缺少 nodes 对象".to_owned())?;
    let version = document.get("version").and_then(Value::as_u64);
    let root_name = document
        .get("root")
        .and_then(Value::as_str)
        .unwrap_or("root");
    let root_node = nodes
        .get(root_name)
        .ok_or_else(|| format!("缺少 root 节点 {root_name}"))?;
    let root_inputs = root_node
        .get("inputs")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut inputs = Vec::with_capacity(root_inputs.len());
    for (name, reference) in root_inputs {
        let node = node_reference(&reference).unwrap_or_else(|| name.clone());
        let locked = nodes.get(&node).and_then(|node| node.get("locked"));
        inputs.push(input_from_node(name, node, locked));
    }
    Ok((version, nodes.len(), inputs))
}

/// A root input is usually a node name string; follows entries are arrays and
/// path inputs are follow objects. Both resolve to no locked metadata here.
fn node_reference(reference: &Value) -> Option<String> {
    reference.as_str().map(str::to_owned)
}

#[allow(clippy::map_unwrap_or)]
fn input_from_node(name: String, node: String, locked: Option<&Value>) -> FlakeInput {
    let Some(locked) = locked.and_then(Value::as_object) else {
        return FlakeInput {
            name,
            node,
            input_type: None,
            owner: None,
            repo: None,
            rev: None,
            rev7: None,
            locked_at: None,
            url: None,
        };
    };
    let text = |key: &str| locked.get(key).and_then(Value::as_str).map(str::to_owned);
    let rev = text("rev");
    let rev7 = rev.as_deref().map(|rev| rev.chars().take(7).collect());
    let input_type = text("type");
    let url = text("url").or_else(|| match input_type.as_deref() {
        Some("github") => Some(format!(
            "github:{}/{}",
            text("owner").unwrap_or_default(),
            text("repo").unwrap_or_default()
        )),
        Some("gitlab") => Some(format!(
            "gitlab:{}/{}",
            text("owner").unwrap_or_default(),
            text("repo").unwrap_or_default()
        )),
        _ => None,
    });
    let locked_at = locked
        .get("lastModified")
        .and_then(Value::as_i64)
        .or_else(|| {
            locked
                .get("lastModified")
                .and_then(Value::as_u64)
                .and_then(|value| i64::try_from(value).ok())
        });
    FlakeInput {
        name,
        node,
        input_type,
        owner: text("owner"),
        repo: text("repo"),
        rev,
        rev7,
        locked_at,
        url,
    }
}

/// Full locked object as pretty JSON, for the detail overlay.
pub fn input_detail(input: &FlakeInput) -> String {
    let mut lines = vec![
        format!("input   {}", input.name),
        format!("node    {}", input.node),
        format!("type    {}", input.input_type.as_deref().unwrap_or("—")),
        format!("owner   {}", input.owner.as_deref().unwrap_or("—")),
        format!("repo    {}", input.repo.as_deref().unwrap_or("—")),
        format!("rev     {}", input.rev.as_deref().unwrap_or("—")),
        format!(
            "locked  {}",
            crate::report::timestamp_label(input.locked_at)
        ),
    ];
    if let Some(url) = &input.url {
        lines.push(format!("url     {url}"));
    }
    lines.join("\n")
}

/// Deterministic fixture helper: a minimal lock with the given inputs.
pub fn fixture_lock(inputs: &[(&str, &str, u64)]) -> String {
    let mut nodes = Map::new();
    let mut root_inputs = Map::new();
    for (name, rev, last_modified) in inputs {
        let node_name = name.to_string();
        root_inputs.insert(name.to_string(), Value::String(node_name.clone()));
        nodes.insert(
            node_name,
            serde_json::json!({
                "locked": {
                    "lastModified": last_modified,
                    "narHash": "sha256-fixture",
                    "owner": "mayon",
                    "repo": name,
                    "rev": rev,
                    "type": "github"
                },
                "original": {
                    "owner": "mayon",
                    "repo": name,
                    "type": "github"
                }
            }),
        );
    }
    nodes.insert(
        "root".to_owned(),
        serde_json::json!({ "inputs": Value::Object(root_inputs) }),
    );
    serde_json::json!({
        "nodes": Value::Object(nodes),
        "root": "root",
        "version": 7
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    const LOCK: &str = r#"{
      "nodes": {
        "root": {
          "inputs": {
            "nixpkgs": "nixpkgs_3",
            "home-manager": "home-manager"
          }
        },
        "nixpkgs_3": {
          "locked": {
            "lastModified": 1795370043,
            "owner": "NixOS",
            "repo": "nixpkgs",
            "rev": "0dc498b9f5f4c0760000000000000000000000",
            "type": "github"
          }
        },
        "home-manager": {
          "locked": {
            "lastModified": 1795325060,
            "owner": "nix-community",
            "repo": "home-manager",
            "rev": "6480d7d",
            "type": "github"
          }
        },
        "followed": {
          "inputs": { "nixpkgs": ["nixpkgs_3"] }
        }
      },
      "root": "root",
      "version": 7
    }"#;

    #[test]
    fn lock_walks_root_inputs_and_extracts_locked_metadata() {
        let (version, nodes, inputs) = parse(LOCK).unwrap();
        assert_eq!(version, Some(7));
        assert_eq!(nodes, 4);
        assert_eq!(inputs.len(), 2);
        let nixpkgs = inputs.iter().find(|input| input.name == "nixpkgs").unwrap();
        assert_eq!(nixpkgs.node, "nixpkgs_3");
        assert_eq!(nixpkgs.input_type.as_deref(), Some("github"));
        assert_eq!(nixpkgs.owner.as_deref(), Some("NixOS"));
        assert_eq!(nixpkgs.rev7.as_deref(), Some("0dc498b"));
        assert_eq!(nixpkgs.locked_at, Some(1795370043));
        assert_eq!(nixpkgs.url.as_deref(), Some("github:NixOS/nixpkgs"));
        let home_manager = inputs
            .iter()
            .find(|input| input.name == "home-manager")
            .unwrap();
        assert_eq!(home_manager.rev7.as_deref(), Some("6480d7d"));

        let detail = input_detail(nixpkgs);
        assert!(detail.contains("input   nixpkgs"));
        assert!(detail.contains("rev     0dc498b9f5f4c0760000000000000000000000"));
    }

    #[test]
    fn broken_lock_text_is_an_error_and_missing_file_is_a_warning() {
        assert!(parse("not json").is_err());
        assert!(parse("{\"nodes\": {}}").is_err());
        let fixture = TempDir::new("flake-broken");
        let lock = fixture.file("flake.lock", "not json");
        let (report, warnings) = read(Some(&lock));
        assert!(!report.found);
        assert_eq!(report.lock_path.as_deref(), Some(lock.to_str().unwrap()));
        assert_eq!(warnings.len(), 1);
        let (report, warnings) = read(Some(&fixture.child("absent")));
        assert!(!report.found);
        assert_eq!(warnings.len(), 1);
        let (report, warnings) = read(None);
        assert!(!report.found);
        assert!(warnings.is_empty());
    }

    #[test]
    fn fixture_lock_round_trips_through_the_parser() {
        let text = fixture_lock(&[("nixpkgs", "0123456789abcdef", 1795370043)]);
        let (version, nodes, inputs) = parse(&text).unwrap();
        assert_eq!(version, Some(7));
        assert_eq!(nodes, 2);
        assert_eq!(inputs.len(), 1);
        assert_eq!(inputs[0].name, "nixpkgs");
        assert_eq!(inputs[0].rev7.as_deref(), Some("0123456"));
    }

    #[test]
    fn path_inputs_without_locked_data_are_kept() {
        let text = r#"{
          "nodes": {
            "root": { "inputs": { "local": "local" } },
            "local": { "locked": { "type": "path", "path": "/tmp/local", "narHash": "sha256-x" } }
          },
          "root": "root",
          "version": 7
        }"#;
        let (_, _, inputs) = parse(text).unwrap();
        assert_eq!(inputs.len(), 1);
        assert_eq!(inputs[0].input_type.as_deref(), Some("path"));
        assert!(inputs[0].rev.is_none());
        assert!(inputs[0].locked_at.is_none());
    }
}
