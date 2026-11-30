//! Fixture-based probe tests.
//!
//! Each test builds a temporary `/proc` + `/sys` tree and a fake command runner,
//! so it never reads the real host, never runs `mayon-tools`, `iw` or `ping`, and
//! never sends a packet.

use std::time::Duration;

use crate::{
    cli::Paths,
    model::{Family, InterfaceKind},
    probe,
    runner::CommandOutput,
    test_support::{network_fixture, FakeRunner, NetworkFixture, TempDir},
};

fn fixture_snapshot(fixture: &NetworkFixture, runner: &FakeRunner) -> crate::model::Snapshot {
    fixture.install_iw(runner);
    probe::collect(&fixture.paths, runner)
}

fn interface<'a>(snapshot: &'a crate::model::Snapshot, name: &str) -> &'a crate::model::Interface {
    snapshot
        .interfaces
        .iter()
        .find(|interface| interface.name == name)
        .unwrap_or_else(|| panic!("missing interface {name}"))
}

#[test]
fn fixture_snapshot_reads_links_addresses_routes_dns_and_wifi() {
    let fixture = network_fixture();
    let runner = FakeRunner::default();
    let snapshot = fixture_snapshot(&fixture, &runner);

    assert_eq!(snapshot.hostname.as_deref(), Some("fixture-host"));
    assert!(snapshot.captured_at > 0);
    assert!(
        snapshot.warnings.is_empty(),
        "unexpected warnings: {:?}",
        snapshot.warnings
    );

    // Loopback, Wi-Fi and Ethernet, in the display order of the shared model.
    let kinds: Vec<InterfaceKind> = snapshot
        .interfaces
        .iter()
        .map(|interface| interface.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            InterfaceKind::Loopback,
            InterfaceKind::Wifi,
            InterfaceKind::Ethernet
        ]
    );

    let lo = interface(&snapshot, "lo");
    assert!(
        lo.up,
        "loopback IFF_UP flag must win over operstate=unknown"
    );
    assert_eq!(lo.state, "unknown");
    assert_eq!(lo.mac.as_deref(), Some("00:00:00:00:00:00"));
    assert_eq!(lo.addresses, ["127.0.0.1/8", "::1/128"]);
    assert!(lo.wifi.is_none());

    let wifi = interface(&snapshot, "wlan0");
    assert!(wifi.up);
    assert_eq!(wifi.addresses, ["192.168.1.42/24", "fe80::42/64"]);
    let wifi_state = wifi.wifi.as_ref().expect("Wi-Fi state is attached");
    assert_eq!(wifi_state.ssid.as_deref(), Some("FixtureNet"));
    // /proc/net/wireless wins over the iw fallback (which says -50).
    assert_eq!(wifi_state.signal_dbm, Some(-51));
    assert_eq!(wifi_state.link_quality, Some(59));
    assert!(wifi_state.error.is_none());

    let ethernet = interface(&snapshot, "enp0s31f6");
    assert!(!ethernet.up);
    assert!(ethernet.addresses.is_empty());
    assert!(ethernet.wifi.is_none());

    assert_eq!(snapshot.routes.len(), 1);
    let route = &snapshot.routes[0];
    assert_eq!(route.family, Family::Ipv4);
    assert_eq!(route.gateway.as_deref(), Some("192.168.1.1"));
    assert_eq!(route.interface, "wlan0");

    assert!(snapshot.dns.error.is_none());
    assert_eq!(snapshot.dns.nameservers, ["192.168.1.1", "1.1.1.1"]);
    assert_eq!(snapshot.dns.search, ["lan"]);
    assert_eq!(snapshot.dns.options, ["edns0", "trust-ad"]);

    // Startup collection must not run any network probe.
    assert!(
        runner.calls().iter().all(|call| call.program != "ping"),
        "collection must not ping"
    );
}

#[test]
fn missing_resolv_conf_is_reported_without_losing_the_rest() {
    let fixture = network_fixture();
    let mut paths = fixture.paths.clone();
    paths.resolv_conf = fixture.dir.child("does-not-exist.conf");
    let runner = FakeRunner::default();
    fixture.install_iw(&runner);
    let snapshot = probe::collect(&paths, &runner);
    assert!(snapshot.dns.error.is_some());
    let error = snapshot.dns.error.as_deref().unwrap_or_default();
    assert!(error.contains("读取"), "unexpected DNS error: {error}");
    assert!(snapshot.dns.nameservers.is_empty());
    assert_eq!(snapshot.interfaces.len(), 3, "links still load");
}

#[test]
fn missing_proc_and_sys_trees_degrade_to_warnings() {
    let temp = TempDir::new("missing-trees");
    let paths = Paths {
        proc_root: temp.dir("proc"),
        sys_root: temp.dir("sys"),
        resolv_conf: temp.child("resolv.conf"),
    };
    let snapshot = probe::collect(&paths, &FakeRunner::default());
    assert!(snapshot.interfaces.is_empty());
    assert!(snapshot.routes.is_empty());
    assert!(snapshot.dns.error.is_some());
    let joined = snapshot.warnings.join("\n");
    assert!(joined.contains("net/route"), "warnings: {joined}");
    assert!(joined.contains("fib_trie"), "warnings: {joined}");
    assert!(joined.contains("class/net"), "warnings: {joined}");
    assert!(
        snapshot
            .warnings
            .iter()
            .any(|warning| warning.contains("读取")),
        "warnings must be Chinese explanations: {joined}"
    );
}

#[test]
fn a_missing_iw_keeps_the_proc_wifi_signal_and_explains_the_ssid() {
    let fixture = network_fixture();
    let runner = FakeRunner::default();
    let snapshot = probe::collect(&fixture.paths, &runner);
    let wifi = interface(&snapshot, "wlan0")
        .wifi
        .as_ref()
        .expect("Wi-Fi state is attached");
    assert_eq!(wifi.signal_dbm, Some(-51));
    assert!(wifi.ssid.is_none());
    let error = wifi.error.as_deref().unwrap_or_default();
    assert!(error.contains("未找到命令 iw"), "unexpected error: {error}");
}

#[test]
fn ports_fixture_file_is_parsed_and_sorted() {
    let fixture = network_fixture();
    let path = fixture.write_ports_json();
    let report = probe::read_ports(Some(&path), &FakeRunner::default());
    assert!(report.available);
    assert_eq!(report.total, 2);
    assert_eq!(report.source, path.display().to_string());
    assert!(report.error.is_none());
    let ports: Vec<u16> = report
        .listeners
        .iter()
        .map(|listener| listener.port)
        .collect();
    assert_eq!(ports, [22, 631]);
    assert_eq!(report.listeners[0].pid, Some(456));
    assert_eq!(report.listeners[0].process, "sshd");
    assert_eq!(report.listeners[0].docker.as_deref(), Some("web"));
    assert_eq!(report.listeners[1].docker, None);
}

#[test]
fn ports_command_output_is_parsed_from_mayon_tools() {
    let fixture = network_fixture();
    let runner = FakeRunner::default();
    fixture.install_ports_command(&runner);
    let report = probe::read_ports(None, &runner);
    assert!(report.available);
    assert_eq!(report.total, 2);
    assert_eq!(report.source, "mayon-tools ports --json");
    let calls = runner.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].program, "mayon-tools");
    assert_eq!(calls[0].args, ["ports", "--json"]);
    assert_eq!(calls[0].timeout, Duration::from_secs(3));
}

#[test]
fn a_missing_mayon_tools_is_a_chinese_degradation_not_a_crash() {
    let report = probe::read_ports(None, &FakeRunner::default());
    assert!(!report.available);
    assert_eq!(report.total, 0);
    assert!(report.listeners.is_empty());
    let error = report.error.as_deref().unwrap_or_default();
    assert!(error.contains("未找到命令 mayon-tools"), "got: {error}");
}

#[test]
fn ports_failures_non_zero_exit_and_bad_json_are_reported() {
    let runner = FakeRunner::default();
    runner.respond(
        "mayon-tools",
        Ok(CommandOutput {
            code: Some(2),
            stdout: String::new(),
            stderr: "boom\n".to_owned(),
        }),
    );
    let report = probe::read_ports(None, &runner);
    assert!(!report.available);
    let error = report.error.as_deref().unwrap_or_default();
    assert!(error.contains("退出码 2"), "got: {error}");
    assert!(error.contains("boom"), "got: {error}");

    let runner = FakeRunner::default();
    runner.respond("mayon-tools", Ok(CommandOutput::success("{")));
    let report = probe::read_ports(None, &runner);
    assert!(!report.available);
    let error = report.error.as_deref().unwrap_or_default();
    assert!(error.contains("无法解析"), "got: {error}");
}

#[test]
fn a_missing_ports_fixture_file_is_reported() {
    let temp = TempDir::new("no-ports");
    let path = temp.child("ports.json");
    let report = probe::read_ports(Some(&path), &FakeRunner::default());
    assert!(!report.available);
    let error = report.error.as_deref().unwrap_or_default();
    assert!(error.contains("读取监听端口 JSON 失败"), "got: {error}");
}
