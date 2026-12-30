fn main() {
    // Версия одна на обе реализации и задаётся scripts/set_version.sh.
    println!("cargo:rerun-if-changed=../../pubspec.yaml");
    let pubspec = std::fs::read_to_string("../../pubspec.yaml").expect("нет pubspec.yaml");
    let version = pubspec.lines().find_map(|l| l.strip_prefix("version: ")).expect("нет версии в pubspec.yaml");
    println!("cargo:rustc-env=VERGE_VERSION={}", version.trim());
    tauri_build::build()
}
