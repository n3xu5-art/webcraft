//! `[limits]` in the app's settings file (design §38): `webcraft-cli` keeps to the person's limits, and a settings file it can't
//! understand keeps today's.

mod common;

use std::process::Command;

use common::fresh_folder;

const CONTACT: &str = include_str!("../../../docs/examples/wc13b1/contact.webcraft");

fn check(site: &std::path::Path, config: &std::path::Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_webcraft-cli"))
        .arg("check")
        .arg(site)
        .env("WEBCRAFT_CONFIG_DIR", config)
        .output()
        .expect("runs the webcraft-cli binary")
}

#[test]
fn the_cli_keeps_to_the_limits_in_the_settings_file() {
    let folder = fresh_folder("app-limits");
    let site = folder.join("site.webcraft");
    std::fs::write(&site, CONTACT).expect("writes the site");
    let config = folder.join("config");
    std::fs::create_dir_all(&config).expect("folder");
    // A site file larger than the person allows is refused.
    std::fs::write(config.join("config.toml"), "[limits.files]\nsite_bytes = 100\n").expect("writes");
    let out = check(&site, &config);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("too big"), "{}", String::from_utf8_lossy(&out.stderr));
    // 0 is no limit.
    std::fs::write(config.join("config.toml"), "[limits.files]\nsite_bytes = 0\n").expect("writes");
    let opened = check(&site, &config);
    assert!(!String::from_utf8_lossy(&opened.stderr).contains("too big"), "{}", String::from_utf8_lossy(&opened.stderr));
    // A section it can't understand keeps today's limits, so the site opens.
    std::fs::write(config.join("config.toml"), "[limits.files]\nsite_bytes = \"small\"\n").expect("writes");
    let kept = check(&site, &config);
    assert!(!String::from_utf8_lossy(&kept.stderr).contains("too big"), "{}", String::from_utf8_lossy(&kept.stderr));
    std::fs::remove_dir_all(&folder).expect("removes the folder");
}
