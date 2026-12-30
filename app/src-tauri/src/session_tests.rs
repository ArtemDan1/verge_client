use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use verge_core::config::geo_update::GeoUpdateResult;
use std::time::{Duration, Instant};
use verge_core::ping::PingResult;
use verge_core::log::{LogEntry, LogOrigin};
use verge_core::message::Msg;
use verge_core::models::*;
use verge_core::subscription::{parse_share_link, parse_subscription, SubscriptionError};
use verge_core::sysproxy::SystemProxy;
use verge_core::tun::{State, Tun};
use verge_core::update::UpdateInfo;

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
    for failure in [parse_subscription("<html></html>").map(|_| ()).unwrap_err(), SubscriptionError(Msg::new("tooManyRedirects"))] {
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
    let data_dir = data_dir(&legacy, dir.path(), false).unwrap();

    let session = Session::open(
        Paths { data_dir: data_dir.clone(), engines_dir: dir.path().into() },
        Arc::new(FakeProxy::default()),
        Arc::new(|_| {}),
    )
    .unwrap();

    let state = load_state(&data_dir.join("state.json")).unwrap();
    // Копия берётся как есть, оригинал остаётся нетронутым.
    assert_eq!(state.settings.tunnel_mode, TunnelMode::Tun);
    assert_eq!(state.settings.local_port, 3000);
    assert_eq!(state.routing_profiles.len(), 3);
    assert_eq!(state.active_routing_profile_id.as_deref(), Some("preset-all-proxy"));
    assert_eq!(load_state(&legacy).unwrap(), old);
    drop(session);

    // Повторный запуск не перетирает накопленное в next/.
    old.settings.local_port = 4000;
    save_state(&legacy, &old).unwrap();
    super::data_dir(&legacy, dir.path(), false).unwrap();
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

#[test]
fn snapshot_is_readable_while_connecting() {
    let stand = stand();
    // Стартовая пауза движка держит замок сессии.
    let app = Arc::new(App::new(stand.session));
    let worker = {
        let app = app.clone();
        std::thread::spawn(move || app.session.lock().unwrap().connect())
    };
    let started = std::time::Instant::now();
    while app.view.read().unwrap().status != Status::Connecting {
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "снимок не обновился");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.session.try_lock().is_err(), "замок должен быть занят подключением");
    worker.join().unwrap();
    assert_eq!(app.view.read().unwrap().status, Status::Connected);
}

#[test]
fn every_change_is_published() {
    let mut stand = stand();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    stand.session.notify = Arc::new(move |notice| {
        if let Notice::State(state) = notice {
            sink.lock().unwrap().push(state.profiles.len());
        }
    });
    let view = stand.session.view();
    stand.session.delete_profile("p").unwrap();
    assert_eq!(seen.lock().unwrap().last(), Some(&0));
    assert!(view.read().unwrap().profiles.is_empty());
}

#[test]
fn stale_traffic_is_dropped() {
    let mut stand = stand();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    stand.session.notify = Arc::new(move |notice| {
        sink.lock().unwrap().push(match notice {
            Notice::Core(_, Event::Traffic { up, .. }) => format!("traffic {up}"),
            Notice::Core(_, Event::Totals { up, .. }) => format!("totals {up}"),
            Notice::Core(_, Event::Connections(list)) => format!("connections {}", list.len()),
            Notice::Log(entry) => entry.message,
            _ => return,
        });
    });
    stand.session.connect();
    let old = stand.session.generation();
    stand.session.disconnect();
    seen.lock().unwrap().clear();

    let (notify, live, logs) = (stand.session.notify.clone(), stand.session.live.clone(), stand.session.logs());
    forward(&notify, &live, &logs, old, Event::Traffic { up: 1, down: 1 });
    forward(&notify, &live, &logs, old, Event::Totals { up: 2, down: 2 });
    forward(&notify, &live, &logs, old, Event::Connections(Vec::new()));
    // Хвост лога прошлого подключения нужен.
    forward(&notify, &live, &logs, old, Event::Log(LogOrigin::Singbox, "прощальная строка".into()));

    assert_eq!(*seen.lock().unwrap(), ["прощальная строка"]);
}

#[test]
fn legacy_import_is_atomic() {
    let dir = tempfile::tempdir().unwrap();
    let legacy = dir.path().join("state.json");
    let mut old = PersistedState::default();
    old.settings.tunnel_mode = TunnelMode::Tun;
    save_state(&legacy, &old).unwrap();
    let data_dir = dir.path().join("next");
    // Запись срывается: временный файл не создать.
    std::fs::create_dir_all(data_dir.join("state.json.tmp")).unwrap();

    assert!(super::data_dir(&legacy, dir.path(), false).is_err());
    // Полуфабрикат не остаётся — следующий запуск повторит копирование.
    assert!(!data_dir.join("state.json").exists());
}

#[test]
fn log_buffer_keeps_last_500_entries() {
    let logs = Logs::default();
    for i in 0..510 {
        logs.push(LogEntry::parse(&format!("line {i}"), LogOrigin::Singbox));
    }
    let all = logs.all();
    assert_eq!(all.len(), 500);
    assert_eq!((all[0].message.as_str(), all[499].message.as_str()), ("line 10", "line 509"));
    // Номера растут: по ним окно отличает уже показанное.
    assert!(all.windows(2).all(|w| w[0].id < w[1].id));
    logs.clear();
    assert!(logs.all().is_empty());
}

#[test]
fn engine_output_of_failed_connect_reaches_log() {
    let mut stand = stand();
    std::fs::write(stand._dir.path().join("sing-box"), "#!/bin/sh\necho 'FATAL boom'; exit 1\n").unwrap();
    stand.session.connect();
    let logs = stand.session.logs().all();
    assert_eq!(logs.len(), 1);
    assert_eq!((logs[0].origin, logs[0].message.as_str()), (LogOrigin::Singbox, "boom"));
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

#[test]
fn port_change_while_connected_moves_proxy() {
    let mut stand = stand();
    stand.session.connect();
    let old = stand.saved().settings.local_port;
    let new = free_port();
    let mut settings = stand.saved().settings;
    settings.local_port = new;
    stand.session.update_settings(settings).unwrap();
    assert_eq!(stand.proxy_calls(), [format!("enable {old}"), "disable".into(), format!("enable {new}")]);
    assert_eq!(stand.session.snapshot().status, Status::Connected);
}

#[test]
fn settings_without_port_change_keep_connection() {
    let mut stand = stand();
    stand.session.connect();
    let mut settings = stand.saved().settings;
    settings.theme_mode = AppThemeMode::Dark;
    stand.session.update_settings(settings).unwrap();
    assert_eq!(stand.proxy_calls().len(), 1);
    assert_eq!(stand.saved().settings.theme_mode, AppThemeMode::Dark);
}

#[test]
fn network_settings_apply_after_reconnect() {
    let mut stand = stand();
    stand.session.connect();
    let mut network = stand.saved().network_settings;
    network.ipv6_enabled = true;
    stand.session.update_network_settings(network).unwrap();
    // Сами не переподключаем: пользователь может быть посреди важного соединения.
    assert_eq!(stand.proxy_calls().len(), 1);
    assert!(stand.saved().network_settings.ipv6_enabled);
    stand.session.reconnect();
    assert_eq!(stand.proxy_calls().len(), 2);
    assert_eq!(stand.session.snapshot().status, Status::Connected);
}

#[test]
fn reconnect_while_disconnected_does_nothing() {
    let mut stand = stand();
    stand.session.reconnect();
    assert!(stand.proxy_calls().is_empty());
}

#[test]
fn settings_values_are_kept_in_range() {
    let mut stand = stand();
    let good = stand.saved().settings;
    let mut bad = good.clone();
    bad.local_port = 0;
    bad.gstatic_ping_interval_seconds = 0;
    bad.gstatic_ping_url = "не-адрес".into();
    stand.session.update_settings(bad).unwrap();
    assert_eq!(stand.saved().settings, good);

    let mut high = good.clone();
    high.gstatic_ping_interval_seconds = 10_000;
    high.gstatic_ping_url = " https://example.com/204 ".into();
    stand.session.update_settings(high).unwrap();
    assert_eq!(stand.saved().settings.gstatic_ping_interval_seconds, 3600);
    assert_eq!(stand.saved().settings.gstatic_ping_url, "https://example.com/204");
}

fn routing(stand: &Stand, id: &str) -> Option<RoutingProfile> {
    stand.saved().routing_profiles.into_iter().find(|p| p.id == id)
}

#[test]
fn built_in_routing_is_read_only() {
    let mut stand = stand();
    let before = stand.saved().routing_profiles;
    let mut preset = before[0].clone();
    preset.name = "взломан".into();
    preset.is_built_in = false;
    stand.session.update_routing(preset).unwrap();
    stand.session.remove_routing("preset-bypass-ru").unwrap();
    assert_eq!(stand.saved().routing_profiles, before);
}

#[test]
fn routing_can_be_cloned_and_added() {
    let mut stand = stand();
    let copy = stand.session.clone_routing("preset-bypass-ru", "Копия".into()).unwrap();
    let copy = routing(&stand, &copy).unwrap();
    let source = routing(&stand, "preset-bypass-ru").unwrap();
    assert_eq!((copy.name.as_str(), copy.is_built_in), ("Копия", false));
    assert_eq!((copy.direct_rules, copy.block_rules), (source.direct_rules, source.block_rules));

    let new = stand.session.add_routing("Новый".into()).unwrap();
    let new = routing(&stand, &new).unwrap();
    assert_eq!((new.name.as_str(), new.final_action, new.is_built_in), ("Новый", RoutingFinal::Proxy, false));
    // Создание не делает набор активным.
    assert_eq!(stand.saved().active_routing_profile_id.as_deref(), Some("preset-all-proxy"));
}

#[test]
fn editing_active_routing_reconnects_and_removing_it_selects_default() {
    let mut stand = stand();
    let id = stand.session.add_routing("Свой".into()).unwrap();
    stand.session.select_routing(&id).unwrap();
    stand.session.connect();

    let mut edited = routing(&stand, &id).unwrap();
    edited.final_action = RoutingFinal::Direct;
    stand.session.update_routing(edited).unwrap();
    assert_eq!(stand.proxy_calls().len(), 2);

    stand.session.remove_routing(&id).unwrap();
    assert_eq!(stand.proxy_calls().len(), 3);
    assert_eq!(stand.saved().active_routing_profile_id.as_deref(), Some("preset-all-proxy"));
    assert_eq!(stand.session.snapshot().status, Status::Connected);
}

#[test]
fn geo_date_is_written_only_after_a_successful_download() {
    let mut stand = stand();
    assert!(stand.session.start_geo_update().is_some());
    // Второй запуск, пока идёт первый, не нужен.
    assert!(stand.session.start_geo_update().is_none());
    stand.session.finish_geo_update(GeoUpdateResult { updated: 0, failed: vec!["geoip-ru".into()] }).unwrap();
    assert_eq!(stand.saved().geo_updated_at, None);

    stand.session.start_geo_update().unwrap();
    stand.session.finish_geo_update(GeoUpdateResult { updated: 1, failed: vec![] }).unwrap();
    assert!(stand.saved().geo_updated_at.is_some());
}

#[test]
fn stale_sets_are_updated_after_connect() {
    let mut stand = stand();
    let due = Arc::new(Mutex::new(0));
    let sink = due.clone();
    stand.session.notify = Arc::new(move |notice| {
        if matches!(notice, Notice::GeoStale) {
            *sink.lock().unwrap() += 1;
        }
    });
    stand.session.connect();
    assert_eq!(*due.lock().unwrap(), 1);
    stand.session.start_geo_update().unwrap();
    stand.session.finish_geo_update(GeoUpdateResult { updated: 16, failed: vec![] }).unwrap();
    stand.session.reconnect();
    assert_eq!(*due.lock().unwrap(), 1);
}

fn loaded(name: &str) -> LoadResult {
    let meta = SubscriptionMeta { title: Some(name.into()), update_interval_hours: Some(2), ..Default::default() };
    let node = parse_share_link("vless://u@c.example:443").unwrap();
    LoadResult { nodes: vec![node], info: None, meta: Some(meta) }
}

#[test]
fn manual_name_survives_refresh() {
    let mut stand = stand();
    stand.session.rename_profile("p", "  Своё  ").unwrap();
    stand.session.rename_profile("p", "   ").unwrap();
    stand.session.apply_refresh("p", Ok(loaded("От провайдера"))).unwrap();
    assert_eq!(stand.saved().profiles[0].name, "Своё");
}

#[test]
fn deleted_profile_is_not_resurrected_by_late_refresh() {
    let mut stand = stand();
    stand.session.start_refresh("p").unwrap();
    stand.session.delete_profile("p").unwrap();
    assert!(stand.session.apply_refresh("p", Ok(loaded("x"))).is_err());
    assert!(stand.saved().profiles.is_empty());
}

#[test]
fn due_refreshes_follow_interval_and_skip_in_flight() {
    let mut stand = stand();
    let now = OffsetDateTime::now_utc();
    let later = now + time::Duration::hours(3);
    // Без интервала профиль не обновляется вовсе.
    assert!(stand.session.due_refreshes(now).is_empty());

    stand.session.set_refresh_interval("p", Some(60)).unwrap();
    // Ни разу не обновлявшийся — просрочен.
    assert_eq!(stand.session.due_refreshes(now), ["p"]);
    assert!(stand.session.due_refreshes(now).is_empty(), "уже в полёте");

    // Неудача снимает отметку: попробуем на следующем тике.
    let failure = Err(SubscriptionError(Msg::new("tooManyRedirects")));
    assert!(stand.session.apply_refresh("p", failure).is_err());
    assert_eq!(stand.session.due_refreshes(now), ["p"]);

    stand.session.apply_refresh("p", Ok(loaded("x"))).unwrap();
    assert!(stand.session.due_refreshes(now).is_empty());
    assert_eq!(stand.session.due_refreshes(later), ["p"]);
}

#[test]
fn engine_choice_of_active_node_reconnects() {
    let mut stand = stand();
    stand.session.connect();
    stand.session.set_engine("p", 1, EngineChoice::Singbox).unwrap();
    assert_eq!(stand.proxy_calls().len(), 1, "нода не активна");
    stand.session.set_engine("p", 0, EngineChoice::Singbox).unwrap();
    assert_eq!(stand.proxy_calls().len(), 2);
    assert_eq!(stand.saved().profiles[0].engine_overrides.len(), 2);
    stand.session.set_engine("p", 0, EngineChoice::Auto).unwrap();
    assert_eq!(stand.saved().profiles[0].engine_overrides.len(), 1);
}

#[test]
fn node_edit_is_saved_and_bad_json_changes_nothing() {
    let mut stand = stand();
    assert!(stand.session.update_node("p", 0, "x", "{").is_err());
    assert_eq!(stand.saved().profiles[0].nodes[0].host, "a.example");
    stand.session.update_node("p", 0, "Правка", r#"{"type":"vless","server":"z.example","server_port":8443}"#).unwrap();
    let node = &stand.saved().profiles[0].nodes[0];
    assert_eq!((node.name.as_str(), node.host.as_str(), node.port), ("Правка", "z.example", 8443));
    assert!(stand.session.node_json("p", 0).unwrap().contains("z.example"));
}

/// Flutter-версия писала `geoUpdatedAt` без пояса.
#[test]
fn geo_date_without_zone_counts_as_fresh() {
    let mut stand = stand();
    let now = OffsetDateTime::now_utc().format(&Rfc3339).unwrap();
    stand.session.state_mut().geo_updated_at = Some(now.trim_end_matches('Z').to_string());
    let due = Arc::new(Mutex::new(0));
    let sink = due.clone();
    stand.session.notify = Arc::new(move |notice| {
        if matches!(notice, Notice::GeoStale) {
            *sink.lock().unwrap() += 1;
        }
    });
    stand.session.connect();
    assert_eq!(*due.lock().unwrap(), 0);
}

#[test]
fn same_address_is_pinged_once_until_answered() {
    let mut stand = stand();
    // Та же нода во второй подписке.
    stand.session.apply_import("копия".into(), "https://x".into(), loaded("x")).unwrap();
    stand.session.apply_import("ещё".into(), "https://y".into(), loaded("y")).unwrap();
    let queue = stand.session.start_pings(None, None);
    let keys: HashSet<String> = queue.iter().map(ping_key).collect();
    assert_eq!(queue.len(), keys.len());
    assert!(stand.session.start_pings(None, None).is_empty(), "уже меряется");

    let key = ping_key(&queue[0]);
    stand.session.finish_ping(key.clone(), PingResult::Ok(42));
    let view = serde_json::to_value(stand.session.snapshot()).unwrap();
    assert_eq!(view["pings"][&key]["ms"], 42);
    assert_eq!(view["pings"][&key]["loading"], false);
    assert_eq!(stand.session.start_pings(None, None).len(), 1);
}

#[test]
fn one_node_can_be_pinged() {
    let mut stand = stand();
    let queue = stand.session.start_pings(Some("p"), Some(1));
    assert_eq!(queue.iter().map(ping_key).collect::<Vec<_>>(), ["b.example:443"]);
}

#[test]
fn stale_hero_answer_does_not_overwrite_newer() {
    let mut stand = stand();
    assert!(stand.session.start_hero_ping().is_none(), "без подключения мерить нечего");
    stand.session.connect();
    let first = stand.session.start_hero_ping().unwrap();
    let second = stand.session.start_hero_ping().unwrap();
    stand.session.finish_hero_ping(second.generation, Some(20));
    stand.session.finish_hero_ping(first.generation, None);
    let view = serde_json::to_value(stand.session.snapshot()).unwrap();
    assert_eq!(view["gstaticFailed"], false);

    stand.session.disconnect();
    stand.session.finish_hero_ping(second.generation, None);
    let view = serde_json::to_value(stand.session.snapshot()).unwrap();
    assert_eq!(view["gstaticFailed"], false);
}

#[test]
fn hero_ping_is_due_after_connect_then_by_interval() {
    let mut stand = stand();
    let now = Instant::now;
    assert!(!stand.session.hero_ping_due(now()));
    stand.session.connect();
    assert!(stand.session.hero_ping_due(now()));
    assert!(!stand.session.hero_ping_due(now()));
    assert!(stand.session.hero_ping_due(now() + Duration::from_secs(3600)));
    stand.session.disconnect();
    assert!(!stand.session.hero_ping_due(now() + Duration::from_secs(7200)));
}

#[test]
fn naive_first_hero_ping_waits_ten_seconds() {
    let mut stand = stand();
    stand.session.state_mut().profiles[0].nodes[0].protocol = NodeProtocol::Naive;
    stand.session.connect();
    assert_eq!(stand.session.snapshot().status, Status::Connected);
    let now = Instant::now();
    assert!(!stand.session.hero_ping_due(now + Duration::from_secs(8)));
    assert!(stand.session.hero_ping_due(now + Duration::from_secs(11)));
}

#[test]
fn toggle_connects_and_disconnects() {
    let mut stand = stand();
    stand.session.toggle();
    assert_eq!(stand.session.snapshot().status, Status::Connected);
    stand.session.toggle();
    assert_eq!(stand.session.snapshot().status, Status::Disconnected);
}

fn newer() -> UpdateInfo {
    UpdateInfo { version: "v9999.1.1".into(), release_url: "https://gh/rel".into(), asset_url: "https://gh/a".into() }
}

fn view(stand: &Stand) -> serde_json::Value {
    serde_json::to_value(stand.session.snapshot()).unwrap()
}

#[test]
fn silent_update_check_waits_for_the_period() {
    let mut stand = stand();
    let now = OffsetDateTime::now_utc();
    let hours = |h| time::Duration::hours(h);
    let checked_at = |stand: &mut Stand, at: OffsetDateTime| {
        stand.session.state_mut().settings.last_update_check_at = Some(at.format(&Rfc3339).unwrap());
    };
    checked_at(&mut stand, now - hours(10));
    assert!(!stand.session.start_silent_check(now));
    checked_at(&mut stand, now - hours(13));
    assert!(stand.session.start_silent_check(now));
}

#[test]
fn failed_silent_check_writes_no_date_and_pauses() {
    let mut stand = stand();
    let now = OffsetDateTime::now_utc();
    assert!(stand.session.start_silent_check(now));
    stand.session.finish_silent_check(Err(Msg::new("updateCheckFailed").arg("error", "net")));
    assert_eq!(stand.saved().settings.last_update_check_at, None);
    // Минутный тик не долбит GitHub.
    assert!(!stand.session.start_silent_check(now + time::Duration::minutes(1)));
    assert!(stand.session.start_silent_check(now + time::Duration::minutes(31)));

    stand.session.finish_silent_check(Ok(Some(newer())));
    assert!(stand.saved().settings.last_update_check_at.is_some());
    assert_eq!(view(&stand)["updateOffered"], true);
}

#[test]
fn skipped_and_postponed_updates_are_not_newer() {
    let mut stand = stand();
    stand.session.finish_silent_check(Ok(Some(newer())));
    stand.session.dismiss_update();
    assert_eq!(view(&stand)["updateOffered"], false);
    // Явная проверка показывает правду и после «Позже».
    stand.session.start_check();
    assert_eq!(view(&stand)["updateChecking"], true);
    stand.session.finish_check(Ok(Some(newer()))).unwrap();
    assert_eq!(view(&stand)["updateOffered"], true);

    stand.session.skip_update().unwrap();
    assert_eq!(view(&stand)["updateOffered"], false);
    assert_eq!(stand.saved().settings.skipped_version.as_deref(), Some("v9999.1.1"));

    assert!(stand.session.finish_check(Err(Msg::new("updateCheckFailed"))).is_err());
    assert_eq!(view(&stand)["update"], serde_json::Value::Null);
    assert_eq!(view(&stand)["updateChecking"], false);
}

#[derive(Default)]
struct FakeTun {
    calls: Mutex<Vec<&'static str>>,
    missing: bool,
}

impl Tun for FakeTun {
    fn available(&self) -> bool {
        !self.missing
    }
    fn interface(&self) -> Option<u32> {
        Some(7)
    }
    fn start(&self, _service: &str, _config: &str) -> Result<(), Msg> {
        self.calls.lock().unwrap().push("start");
        Ok(())
    }
    fn stop(&self) {
        self.calls.lock().unwrap().push("stop");
    }
    fn poll(&self) -> (Vec<String>, State) {
        (Vec::new(), State::Running)
    }
}

/// Сессия с поддельным туннелем, подключённая в TUN.
fn tun_stand() -> (Stand, Arc<FakeTun>) {
    let mut stand = stand();
    let tun = Arc::new(FakeTun::default());
    stand.session.tun = tun.clone();
    stand.session.set_tunnel_mode(TunnelMode::Tun).unwrap();
    stand.session.connect();
    assert_eq!(stand.session.snapshot().status, Status::Connected);
    (stand, tun)
}

#[test]
fn tun_mode_refused_without_daemon() {
    let mut stand = stand();
    stand.session.tun = Arc::new(FakeTun { missing: true, ..Default::default() });
    assert_eq!(stand.session.set_tunnel_mode(TunnelMode::Tun), Err(Msg::new("helperNotInstalled")));
    assert_eq!(stand.saved().settings.tunnel_mode, TunnelMode::SystemProxy);
}

#[test]
fn node_switch_in_tun_does_not_restart_tunnel() {
    let (mut stand, tun) = tun_stand();
    stand.session.select_node("p", 1).unwrap();
    assert_eq!(stand.session.snapshot().status, Status::Connected);
    assert_eq!(*tun.calls.lock().unwrap(), ["start"]);
}

#[test]
fn routing_change_in_tun_reconnects() {
    let (mut stand, tun) = tun_stand();
    stand.session.select_routing("preset-bypass-ru").unwrap();
    assert_eq!(*tun.calls.lock().unwrap(), ["start", "stop", "start"]);
}

#[test]
fn switching_mode_while_connected_reconnects() {
    let (mut stand, tun) = tun_stand();
    stand.session.set_tunnel_mode(TunnelMode::SystemProxy).unwrap();
    assert_eq!(stand.session.snapshot().status, Status::Connected);
    assert_eq!(*tun.calls.lock().unwrap(), ["start", "stop"]);
    assert_eq!(stand.proxy_calls().last().unwrap(), &format!("enable {}", stand.saved().settings.local_port));
}

#[test]
fn geo_update_and_probes_go_around_the_tunnel() {
    let (mut stand, _tun) = tun_stand();
    assert_eq!(stand.session.start_geo_update().unwrap().1, None);
    assert_eq!(stand.session.bypass(), Some(7));
    assert_eq!(stand.session.start_hero_ping().unwrap().bypass, Some(7));
    stand.session.disconnect();
    assert_eq!(stand.session.bypass(), None);
}

/// `state.json` Flutter-версии в своём каталоге.
fn flutter_data(state: &PersistedState) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let legacy = dir.path().join("flutter/state.json");
    std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
    save_state(&legacy, state).unwrap();
    (dir, legacy)
}

#[test]
fn release_uses_legacy_file_in_place() {
    let (dir, legacy) = flutter_data(&PersistedState::default());
    let data_dir = data_dir(&legacy, &dir.path().join("app"), true).unwrap();
    assert_eq!(data_dir, legacy.parent().unwrap());
    assert!(!dir.path().join("app/next").exists());
}

#[test]
fn debug_works_on_a_copy() {
    let (dir, legacy) = flutter_data(&PersistedState::default());
    let data_dir = data_dir(&legacy, &dir.path().join("app"), false).unwrap();
    assert_eq!(data_dir, dir.path().join("app/next"));
    assert!(data_dir.join("state.json").exists());
    assert!(!legacy.with_file_name("state.json.flutter-backup").exists());
}

#[test]
fn backup_is_written_once() {
    let mut state = PersistedState::default();
    state.settings.local_port = 3000;
    let (dir, legacy) = flutter_data(&state);
    let original = std::fs::read(&legacy).unwrap();
    let backup = legacy.with_file_name("state.json.flutter-backup");

    data_dir(&legacy, dir.path(), true).unwrap();
    state.settings.local_port = 4000;
    save_state(&legacy, &state).unwrap();
    data_dir(&legacy, dir.path(), true).unwrap();

    assert_eq!(std::fs::read(backup).unwrap(), original);
}

#[test]
fn tun_mode_and_auto_select_survive() {
    let mut state = PersistedState::default();
    state.settings.tunnel_mode = TunnelMode::Tun;
    state.auto_select.enabled = !state.auto_select.enabled;
    let (dir, legacy) = flutter_data(&state);
    let data_dir = data_dir(&legacy, dir.path(), true).unwrap();
    let session = Session::open(
        Paths { data_dir: data_dir.clone(), engines_dir: dir.path().into() },
        Arc::new(FakeProxy::default()),
        Arc::new(|_| {}),
    )
    .unwrap();
    session.save().unwrap();
    let saved = load_state(&legacy).unwrap();
    assert_eq!(saved.settings.tunnel_mode, TunnelMode::Tun);
    assert_eq!(saved.auto_select, state.auto_select);
}

#[test]
fn failed_update_download_keeps_connection() {
    let mut stand = stand();
    stand.session.connect();
    stand.session.start_check();
    stand.session.finish_check(Ok(Some(newer()))).unwrap();
    assert_eq!(stand.session.start_update_download().as_deref(), Some("https://gh/a"));
    // Второй клик по «Обновить» ничего не запускает.
    assert_eq!(stand.session.start_update_download(), None);
    stand.session.set_update_progress(40);
    assert_eq!(stand.session.snapshot().update_progress, Some(40));

    let error = Msg::new("updateDownloadFailed").arg("error", "сеть");
    assert_eq!(stand.session.finish_update_download(Err(error.clone())), Err(error));
    assert_eq!(stand.session.snapshot().status, Status::Connected);
    assert_eq!(stand.session.snapshot().update_progress, None);
}

#[test]
fn downloaded_update_disconnects_before_installer() {
    let mut stand = stand();
    stand.session.connect();
    stand.session.start_check();
    stand.session.finish_check(Ok(Some(newer()))).unwrap();
    stand.session.start_update_download();
    let path = stand.session.finish_update_download(Ok(PathBuf::from("/tmp/x.pkg"))).unwrap();
    assert_eq!(path, PathBuf::from("/tmp/x.pkg"));
    assert_eq!(stand.session.snapshot().status, Status::Disconnected);
    assert_eq!(stand.proxy_calls().last().unwrap(), "disable");
}
