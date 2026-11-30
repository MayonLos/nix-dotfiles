//! `docker df --json` payload.
//!
//! Field names and shapes are the machine-readable contract in
//! `crates/mcp/README.md`. Safety and size accounting are reused from
//! [`cleanup::entries`] and [`vm::Inventory::totals`] instead of being
//! recomputed, so the TUI, the text `df` and the JSON view cannot disagree.
//!
//! A stopped Docker daemon is data (`available: false`, `error` set), not a
//! process failure: `df` is a read-only report and keeps reporting VM data.
//! `size`/`reclaim`/`refs` are `null` when the daemon did not report them, and
//! `blocked` is a short reason why an item is not safely reclaimable.

use crate::{
    api::Disk,
    cleanup::{self, Entry, Kind},
    vm,
};
use serde_json::{json, Value};

fn find<'a>(entries: &'a [Entry], kind: Kind, id: &str) -> Option<&'a Entry> {
    entries
        .iter()
        .find(|entry| entry.kind == kind && entry.id == id)
}
fn text<'a>(value: &'a Value, field: &str) -> &'a str {
    value.get(field).and_then(Value::as_str).unwrap_or("")
}
/// Container name without Docker's leading `/`; used for display only, the ID
/// stays the stable identity.
fn container_name(container: &Value) -> &str {
    container
        .get("Names")
        .and_then(Value::as_array)
        .and_then(|names| names.first())
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim_start_matches('/')
}
/// Sum of the reclaim estimate of every entry the cleanup rules consider safe.
/// The value mirrors the per-category "可回收" figures of the TUI df summary;
/// volumes are included because they are individually selectable, but callers
/// must still pass an explicit volume name to `clean`.
fn reclaimable(entries: &[Entry]) -> u64 {
    entries
        .iter()
        .filter(|entry| entry.selectable())
        .filter_map(|entry| entry.reclaim)
        .fold(0u64, u64::saturating_add)
}

pub fn report(disk: Result<Disk, String>, vm: &vm::Inventory) -> Value {
    let (available, error, disk) = match disk {
        Ok(disk) => (true, Value::Null, Some(disk)),
        Err(error) => (false, Value::String(error), None),
    };
    let entries = disk.as_ref().map(cleanup::entries).unwrap_or_default();
    let containers = disk.as_ref().map_or_else(Vec::new, |disk| {
        disk.containers
            .iter()
            .map(|container| {
                let id = text(container, "Id");
                let entry = find(&entries, Kind::Container, id);
                json!({
                    "id": id,
                    "name": container_name(container),
                    "state": text(container, "State"),
                    "size": entry.and_then(|entry| entry.size),
                    "reclaim": entry.and_then(|entry| entry.reclaim),
                    "blocked": entry.and_then(|entry| entry.blocked.clone()),
                })
            })
            .collect()
    });
    let images = disk.as_ref().map_or_else(Vec::new, |disk| {
        disk.images
            .iter()
            .map(|image| {
                let entry = find(&entries, Kind::Image, &image.id);
                json!({
                    "id": image.id,
                    "tags": image.tags,
                    "size": entry.and_then(|entry| entry.size),
                    "reclaim": entry.and_then(|entry| entry.reclaim),
                    "blocked": entry.and_then(|entry| entry.blocked.clone()),
                })
            })
            .collect()
    });
    let volumes = disk.as_ref().map_or_else(Vec::new, |disk| {
        disk.volumes
            .iter()
            .map(|volume| {
                let entry = find(&entries, Kind::Volume, &volume.name);
                json!({
                    "name": volume.name,
                    // -1 is the Engine "unknown" sentinel and must stay null,
                    // not be reported as a real reference count.
                    "refs": volume
                        .usage
                        .as_ref()
                        .and_then(|usage| u64::try_from(usage.refs).ok()),
                    "size": entry.and_then(|entry| entry.size),
                    "reclaim": entry.and_then(|entry| entry.reclaim),
                    "blocked": entry.and_then(|entry| entry.blocked.clone()),
                })
            })
            .collect()
    });
    let build_cache = disk.as_ref().map_or_else(Vec::new, |disk| {
        disk.build_cache
            .iter()
            .map(|cache| {
                let entry = find(&entries, Kind::Cache, &cache.id);
                json!({
                    "id": cache.id,
                    "description": cache.description,
                    "size": entry.and_then(|entry| entry.size),
                    "reclaim": entry.and_then(|entry| entry.reclaim),
                    "blocked": entry.and_then(|entry| entry.blocked.clone()),
                })
            })
            .collect()
    });
    let space = json!({
        "layers_size": disk.as_ref().map_or(0, |disk| disk.layers_size),
        "reclaimable": reclaimable(&entries),
    });
    let totals = vm.totals();
    let connections = vm
        .connections
        .iter()
        .map(|connection| {
            json!({
                "uri": connection.uri,
                "status": connection.status,
                "complete": connection.complete,
            })
        })
        .collect::<Vec<_>>();
    let rows = vm
        .rows
        .iter()
        .map(|row| {
            json!({
                "uri": row.uri,
                "owner": row.owner,
                "kind": row.kind,
                "path": row.path.as_ref().map(|path| path.display().to_string()),
                "actual": row.actual,
                "virtual": row.virtual_size,
                "note": row.note,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "docker": {
            "available": available,
            "error": error,
            "containers": containers,
            "images": images,
            "volumes": volumes,
            "build_cache": build_cache,
            "space": space,
        },
        "vm": {
            "connections": connections,
            "rows": rows,
            "space": {"actual": totals.actual, "virtual": totals.virtual_size},
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const FIXTURE: &str = r#"{
        "Images": [
            {"Id":"sha256:used","Containers":1,"Size":1000,"SharedSize":600,
             "RepoTags":["fixture/live:1"]},
            {"Id":"sha256:free","Containers":0,"Size":500,"SharedSize":100,
             "RepoTags":[]},
            {"Id":"sha256:unknown-shared","Containers":0,"Size":400,
             "SharedSize":-1,"RepoTags":["fixture/unknown:1"]}
        ],
        "Containers": [
            {"Id":"container-running","Names":["/fixture-running"],
             "State":"running","SizeRw":300},
            {"Id":"container-stopped","Names":["/fixture-stopped"],
             "State":"exited","SizeRw":200},
            {"Id":"container-unknown","Names":["/fixture-unknown"],
             "State":"exited"}
        ],
        "Volumes": [
            {"Name":"free-volume","UsageData":{"Size":700,"RefCount":0}},
            {"Name":"used-volume","UsageData":{"Size":800,"RefCount":2}},
            {"Name":"unknown-volume","UsageData":{"Size":-1,"RefCount":-1}}
        ],
        "BuildCache": [
            {"ID":"cache-free","Description":"free cache","Size":400,
             "InUse":false,"Shared":false},
            {"ID":"cache-shared","Description":"shared cache","Size":500,
             "InUse":false,"Shared":true},
            {"ID":"cache-bad id","Description":"unfilterable","Size":600,
             "InUse":false,"Shared":false}
        ],
        "LayersSize": 9000
    }"#;

    fn disk() -> Disk {
        serde_json::from_str(FIXTURE).expect("fixture must parse")
    }
    fn item<'a>(report: &'a Value, group: &str, field: &str, value: &str) -> &'a Value {
        report["docker"][group]
            .as_array()
            .expect("array")
            .iter()
            .find(|item| item[field] == value)
            .unwrap_or_else(|| panic!("missing {group} item {field}={value}"))
    }
    fn container_report() -> Value {
        report(Ok(disk()), &vm::Inventory::default())
    }

    #[test]
    fn unavailable_daemon_is_data_and_keeps_vm_section() {
        let payload = report(Err("Docker 启动中…".into()), &vm::Inventory::default());
        assert_eq!(payload["docker"]["available"], false);
        assert_eq!(payload["docker"]["error"], "Docker 启动中…");
        for group in ["containers", "images", "volumes", "build_cache"] {
            assert_eq!(payload["docker"][group], json!([]), "{group}");
        }
        assert_eq!(
            payload["docker"]["space"],
            json!({"layers_size": 0, "reclaimable": 0})
        );
        assert!(payload["vm"]["connections"].as_array().unwrap().is_empty());
        assert_eq!(payload["vm"]["space"], json!({"actual": 0, "virtual": 0}));
    }

    #[test]
    fn containers_expose_state_size_and_blocking() {
        let payload = container_report();
        assert_eq!(payload["docker"]["available"], true);
        assert!(payload["docker"]["error"].is_null());
        let running = item(&payload, "containers", "id", "container-running");
        assert_eq!(running["name"], "fixture-running");
        assert_eq!(running["state"], "running");
        assert_eq!(running["size"], 300);
        assert_eq!(running["reclaim"], 300);
        assert!(running["blocked"].is_string());
        let stopped = item(&payload, "containers", "id", "container-stopped");
        assert_eq!(stopped["size"], 200);
        assert!(stopped["blocked"].is_null());
        // Missing SizeRw stays null instead of being reported as zero bytes.
        let unknown = item(&payload, "containers", "id", "container-unknown");
        assert!(unknown["size"].is_null());
        assert!(unknown["reclaim"].is_null());
        assert!(unknown["blocked"].is_null());
    }

    #[test]
    fn images_volumes_and_cache_reuse_cleanup_accounting() {
        let payload = container_report();
        let used = item(&payload, "images", "id", "sha256:used");
        assert_eq!(used["tags"], json!(["fixture/live:1"]));
        assert_eq!(used["size"], 1000);
        // Size minus SharedSize: shared layers are not private reclaim.
        assert_eq!(used["reclaim"], 400);
        assert!(used["blocked"].is_string());
        let free = item(&payload, "images", "id", "sha256:free");
        assert_eq!(free["tags"], json!([]));
        assert_eq!(free["reclaim"], 400);
        assert!(free["blocked"].is_null());
        let unknown = item(&payload, "images", "id", "sha256:unknown-shared");
        assert!(unknown["reclaim"].is_null());
        assert!(unknown["blocked"].is_null());

        let volume = item(&payload, "volumes", "name", "free-volume");
        assert_eq!(volume["size"], 700);
        assert_eq!(volume["refs"], 0);
        assert_eq!(volume["reclaim"], 700);
        assert!(volume["blocked"].is_null());
        let used_volume = item(&payload, "volumes", "name", "used-volume");
        assert_eq!(used_volume["refs"], 2);
        assert!(used_volume["blocked"].is_string());
        let unknown_volume = item(&payload, "volumes", "name", "unknown-volume");
        assert!(unknown_volume["refs"].is_null());
        assert!(unknown_volume["size"].is_null());
        assert!(unknown_volume["blocked"].is_string());

        let cache = item(&payload, "build_cache", "id", "cache-free");
        assert_eq!(cache["size"], 400);
        assert_eq!(cache["reclaim"], 400);
        assert!(cache["blocked"].is_null());
        let shared = item(&payload, "build_cache", "id", "cache-shared");
        assert_eq!(shared["reclaim"], 0);
        assert!(shared["blocked"].is_string());
        // IDs the anchored prune filter cannot express stay locked.
        let unfilterable = item(&payload, "build_cache", "id", "cache-bad id");
        assert!(unfilterable["blocked"].is_string());
    }

    #[test]
    fn space_totals_match_the_selectable_accounting() {
        let payload = container_report();
        assert_eq!(payload["docker"]["space"]["layers_size"], 9000);
        // 400 free image + 200 stopped container + 700 unused volume + 400 free
        // cache; blocked or unknown-sized entries do not count.
        assert_eq!(payload["docker"]["space"]["reclaimable"], 1700);
    }

    #[test]
    fn vm_rows_and_totals_are_serialized() {
        let mut inventory = vm::Inventory::default();
        inventory.connections.push(vm::Connection {
            uri: "qemu:///session".into(),
            status: "ok".into(),
            complete: true,
        });
        inventory.rows.push(vm::Row::fixture(
            "qemu:///session",
            "fixture-guest",
            "磁盘",
            Some(PathBuf::from("/pool/fixture disk.qcow2")),
            Some(1024),
            Some(4096),
        ));
        inventory.rows.push(vm::Row::fixture(
            "qemu:///session",
            "fixture-guest",
            "快照内存",
            Some(PathBuf::from("/pool/fixture-memory")),
            Some(512),
            None,
        ));
        let payload = report(Err("down".into()), &inventory);
        assert_eq!(payload["vm"]["connections"][0]["uri"], "qemu:///session");
        assert_eq!(payload["vm"]["connections"][0]["complete"], true);
        let row = &payload["vm"]["rows"][0];
        assert_eq!(row["owner"], "fixture-guest");
        assert_eq!(row["kind"], "磁盘");
        assert_eq!(row["path"], "/pool/fixture disk.qcow2");
        assert_eq!(row["actual"], 1024);
        assert_eq!(row["virtual"], 4096);
        assert_eq!(row["note"], "");
        // Snapshot memory has no virtual capacity; it still has allocated bytes.
        assert_eq!(payload["vm"]["space"]["actual"], 1536);
        assert_eq!(payload["vm"]["space"]["virtual"], 4096);
    }
}
