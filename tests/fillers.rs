use glide::project::{Package, write_json};
use std::{fs, process::Command};

#[test]
fn dry_run_leaves_the_project_and_captions_intact_without_a_key() {
    let dir = tempfile::tempdir().unwrap();
    let pkg = Package::new(dir.path().join("Demo.glide"));
    glide::synth::write_package(&pkg.root, 1., 640, 400).unwrap();
    glide::synth::add_tone(&pkg.root, 880.).unwrap();
    let run = |args: &[&str], expected: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_glide"))
            // Block fallback to the developer's real Keychain item.
            .env("MISTRAL_API_KEY", "")
            .arg("fillers")
            .arg(&pkg.root)
            .args(args)
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success() && error.contains(expected),
            "{error}"
        );
    };
    run(&[], "--dry-run");
    run(&["--dry-run"], "no voice-over or microphone");

    let mut meta = pkg.load_recording().unwrap().meta;
    meta.mic = meta.system_audio.take();
    write_json(&pkg.rec("meta.json"), &meta).unwrap();
    let snapshot = || {
        [
            pkg.project_file(),
            pkg.rec("meta.json"),
            pkg.rec("transcript.json"),
        ]
        .map(|file| fs::read(file).unwrap())
    };
    let before = snapshot();
    run(&["--dry-run"], "MISTRAL_API_KEY");
    run(&["--dry-run", "--select"], "MISTRAL_API_KEY");
    run(&["--dry-run", "--align"], "MISTRAL_API_KEY");
    let failed = Command::new(env!("CARGO_BIN_EXE_glide"))
        .env("MISTRAL_API_KEY", "")
        .arg("clean")
        .arg(&pkg.root)
        .output()
        .unwrap();
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("MISTRAL_API_KEY"));
    assert_eq!(before, snapshot());
}
