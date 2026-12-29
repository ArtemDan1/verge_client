use serde_json::Value;
use verge_core::models::PersistedState;
use verge_core::storage::{load_state, save_state};

const FLUTTER_STATE: &str = include_str!("../fixtures/state.json");

#[test]
fn flutter_state_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    std::fs::write(&path, FLUTTER_STATE).unwrap();

    let state = load_state(&path).unwrap();
    save_state(&path, &state).unwrap();

    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let original: Value = serde_json::from_str(FLUTTER_STATE).unwrap();
    assert_eq!(saved, original);
}

#[test]
fn missing_file_gives_default() {
    let dir = tempfile::tempdir().unwrap();
    let state = load_state(&dir.path().join("state.json")).unwrap();
    assert_eq!(state, PersistedState::default());
    assert_eq!(state.settings.local_port, 2080);
}

#[test]
fn old_state_without_new_keys_loads() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    std::fs::write(
        &path,
        r#"{"profiles":[{"id":"p","name":"n","url":"u","selectedNodeIndex":0,
            "nodes":[{"name":"a","protocol":"naive","host":"h","port":443,"params":{}}]}]}"#,
    )
    .unwrap();

    let state = load_state(&path).unwrap();

    // Имя из старого state считается ручным, чтобы подписка его не перетёрла.
    assert!(state.profiles[0].name_is_custom);
    assert_eq!(state.profiles[0].nodes.len(), 1);
    assert_eq!(state.network_settings.tun_mtu, 4064);
}

#[test]
fn broken_file_is_preserved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    std::fs::write(&path, "{не json").unwrap();

    let state = load_state(&path).unwrap();

    assert_eq!(state, PersistedState::default());
    let backup = dir.path().join("state.json.broken");
    assert_eq!(std::fs::read_to_string(backup).unwrap(), "{не json");
}
