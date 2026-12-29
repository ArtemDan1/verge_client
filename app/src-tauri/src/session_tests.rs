use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use verge_core::models::*;
use verge_core::subscription::{parse_share_link, parse_subscription, SubscriptionError};
use verge_core::sysproxy::SystemProxy;

use super::*;

#[derive(Default)]
struct FakeProxy(Mutex<Vec<String>>);

impl SystemProxy for FakeProxy {
    fn enable(&self, port: u16) -> Result<(), String> {
        self.0.lock().unwrap().push(format!("enable {port}"));
        Ok(())
    }
    fn disable(&self) {
        self.0.lock().unwrap().push("disable".into());
    }
}

/// Тесты по очереди: fork соседнего теста на миг удерживает чужой порт.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

struct Stand {
    _turn: std::sync::MutexGuard<'static, ()>,
    _dir: tempfile::TempDir,
    proxy: Arc<FakeProxy>,
    session: Session,
}

/// Профиль с двумя нодами и sing-box в виде скрипта.
fn stand() -> Stand {
    use std::os::unix::fs::PermissionsExt;
    let turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let engine = dir.path().join("sing-box");
    std::fs::write(&engine, "#!/bin/sh\nexec sleep 30\n").unwrap();
    std::fs::set_permissions(&engine, std::fs::Permissions::from_mode(0o755)).unwrap();

    let node = |host: &str| parse_share_link(&format!("vless://11111111-1111-1111-1111-111111111111@{host}:443")).unwrap();
    let mut state = PersistedState {
        profiles: vec![Profile {
            id: "p".into(),
            name: "Мой".into(),
            url: "https://example.com/sub".into(),
            nodes: vec![node("a.example"), node("b.example")],
            selected_node_index: Some(0),
            ..Default::default()
        }],
        active_profile_id: Some("p".into()),
        ..Default::default()
    };
    state.settings.local_port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    save_state(&dir.path().join("state.json"), &state).unwrap();

    let proxy = Arc::new(FakeProxy::default());
    let session = Session::open(
        Paths { data_dir: dir.path().to_path_buf(), engines_dir: dir.path().to_path_buf() },
        proxy.clone(),
        Arc::new(|_| {}),
    )
    .unwrap();
    Stand { _turn: turn, _dir: dir, proxy, session }
}

impl Stand {
    fn saved(&self) -> PersistedState {
        load_state(&self._dir.path().join("state.json")).unwrap()
    }
    fn proxy_calls(&self) -> Vec<String> {
        self.proxy.0.lock().unwrap().clone()
    }
}

#[test]
fn failed_refresh_keeps_nodes() {
    let mut stand = stand();
    let before = stand.saved().profiles[0].clone();
    for failure in [parse_subscription("<html></html>").map(|_| ()).unwrap_err(), SubscriptionError("HTTP 500".into())] {
        assert!(stand.session.apply_refresh("p", Err(failure)).is_err());
    }
    let empty = LoadResult { nodes: vec![], info: None, meta: None };
    assert!(stand.session.apply_refresh("p", Ok(empty)).is_err());
    assert_eq!(stand.saved().profiles[0], before);
}

#[test]
fn select_node_while_connected_reconnects() {
    let mut stand = stand();
    stand.session.connect();
    assert_eq!(stand.session.snapshot().status, Status::Connected);
    stand.session.select_node("p", 1).unwrap();
    assert_eq!(stand.session.snapshot().status, Status::Connected);
    assert_eq!(stand.saved().profiles[0].selected_node_index, Some(1));
    let calls = stand.proxy_calls();
    let enable = format!("enable {}", stand.saved().settings.local_port);
    // Между нодами прокси не снимается: иначе трафик на секунды идёт напрямую.
    assert_eq!(calls, [enable.clone(), enable]);
}

#[test]
fn delete_active_profile_disconnects() {
    let mut stand = stand();
    stand.session.connect();
    stand.session.delete_profile("p").unwrap();
    assert_eq!(stand.session.snapshot().status, Status::Disconnected);
    assert_eq!(stand.proxy_calls().last().unwrap(), "disable");
    assert!(stand.saved().profiles.is_empty());
    assert_eq!(stand.saved().active_profile_id, None);
}

#[test]
fn first_start_copies_flutter_state_and_seeds_presets() {
    let dir = tempfile::tempdir().unwrap();
    let legacy = dir.path().join("state.json");
    let mut old = PersistedState::default();
    old.settings.tunnel_mode = TunnelMode::Tun;
    old.settings.local_port = 3000;
    save_state(&legacy, &old).unwrap();
    let data_dir = dir.path().join("next");

    import_legacy_state(&data_dir, &legacy).unwrap();
    let session = Session::open(
        Paths { data_dir: data_dir.clone(), engines_dir: dir.path().into() },
        Arc::new(FakeProxy::default()),
        Arc::new(|_| {}),
    )
    .unwrap();

    let state = load_state(&data_dir.join("state.json")).unwrap();
    // TUN здесь ещё нет: копия должна подключаться, оригинал остаётся как был.
    assert_eq!(state.settings.tunnel_mode, TunnelMode::SystemProxy);
    assert_eq!(state.settings.local_port, 3000);
    assert_eq!(state.routing_profiles.len(), 3);
    assert_eq!(state.active_routing_profile_id.as_deref(), Some("preset-all-proxy"));
    assert_eq!(load_state(&legacy).unwrap(), old);
    drop(session);

    // Повторный запуск не перетирает накопленное в next/.
    old.settings.local_port = 4000;
    save_state(&legacy, &old).unwrap();
    import_legacy_state(&data_dir, &legacy).unwrap();
    assert_eq!(load_state(&data_dir.join("state.json")).unwrap().settings.local_port, 3000);
}

#[test]
fn failed_reconnect_removes_proxy() {
    let mut stand = stand();
    stand.session.connect();
    std::fs::write(stand._dir.path().join("sing-box"), "#!/bin/sh\nexit 1\n").unwrap();
    stand.session.select_node("p", 1).unwrap();
    assert_eq!(stand.session.snapshot().status, Status::Error);
    assert_eq!(stand.proxy_calls().last().unwrap(), "disable");
}

#[test]
fn nothing_starts_after_shutdown() {
    let mut stand = stand();
    stand.session.shutdown();
    let before = stand.proxy_calls();
    // Команды, ждавшие замок во время выхода.
    stand.session.connect();
    stand.session.select_node("p", 1).unwrap();
    assert_eq!(stand.proxy_calls(), before);
    assert_eq!(stand.session.snapshot().status, Status::Disconnected);
}
