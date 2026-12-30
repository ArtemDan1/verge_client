use verge_core::hotkey::Hotkey;

#[test]
fn modifiers_are_stored_in_fixed_order() {
    let key = Hotkey::parse("alt+ctrl+V").unwrap();
    assert_eq!(key.to_string(), "ctrl+alt+V");
    assert_eq!(Hotkey::parse("ctrl+shift+meta+7").unwrap().to_string(), "ctrl+shift+meta+7");
}

#[test]
fn garbage_is_not_parsed() {
    for raw in ["", "V", "ctrl+Escape", "hyper+V", "ctrl+f9", "ctrl+F13", "ctrl+VV"] {
        assert_eq!(Hotkey::parse(raw), None, "{raw}");
    }
}

#[test]
fn without_ctrl_alt_or_meta_only_function_keys_are_allowed() {
    assert_eq!(Hotkey::parse("shift+V"), None);
    assert_eq!(Hotkey::parse("shift+F"), None);
    assert!(Hotkey::parse("shift+F9").is_some());
}

#[test]
fn accelerator_names_cmd_as_super() {
    assert_eq!(Hotkey::parse("ctrl+meta+Space").unwrap().accelerator(), "ctrl+super+Space");
}
