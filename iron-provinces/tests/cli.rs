use iron_provinces::state::*;
use std::{
    fs,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
#[test]
fn real_cli_replays_win_and_loss_without_writing_the_save_slot() {
    for (fixture, scene) in [("victory", Scene::Victory), ("defeat", Scene::Defeat)] {
        let dir = std::env::temp_dir().join(format!(
            "iron-battle-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        let snapshot = dir.join("state.json");
        let slot = dir.join("normal.json");
        let result = Command::new(env!("CARGO_BIN_EXE_iron-provinces"))
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args([
                "--seed",
                "123",
                "--debug-render-once",
                "--debug-actions-in",
                &format!("scenarios/{fixture}.json"),
                "--debug-state-out",
                snapshot.to_str().unwrap(),
                "--save",
                slot.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let s: AppState = serde_json::from_slice(&fs::read(snapshot).unwrap()).unwrap();
        assert_eq!(s.game.scene, scene);
        assert!(!slot.exists());
        let frame = String::from_utf8(result.stdout).unwrap();
        assert!(!frame.contains('\u{1b}'));
        assert!(frame.contains(if scene == Scene::Victory {
            "VICTORY"
        } else {
            "DEFEAT"
        }));
        fs::remove_dir_all(dir).unwrap();
    }
}
#[test]
fn skip_intro_flag_starts_the_same_battle() {
    let out = Command::new(env!("CARGO_BIN_EXE_iron-provinces"))
        .args([
            "--debug-render-once",
            "--skip-intro",
            "--width",
            "80",
            "--height",
            "34",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let frame = String::from_utf8(out.stdout).unwrap();
    assert!(!frame.contains("skip intro"));
    assert!(frame.contains("FIRST CONTACT"));
    assert_eq!(frame.lines().count(), 34);
}
