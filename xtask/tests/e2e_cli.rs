//! `xtask e2e` as a person runs it, with no browser: a scenario that cannot
//! start its driver fails before any browser starts.  `xtask web-test`
//! fails on an option that it does not know.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A new, empty folder for one test, with a `dist` that has an
/// `index.html`, so `e2e` gets as far as the scenario.
fn test_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xtask-e2e-cli-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let dist = dir.join("dist");
    std::fs::create_dir_all(&dist).unwrap();
    std::fs::write(dist.join("index.html"), "<!doctype html>").unwrap();
    dir
}

/// Runs `xtask e2e <scenario>` in Chrome with a `CHROMEDRIVER` that is not
/// a file, plus `extra`, and removes `dir` after.
fn run_without_a_driver(dir: &Path, scenario: &str, extra: &[&str]) -> Output {
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["e2e", scenario, "--browser", "chrome", "--dist"])
        .arg(dir.join("dist"))
        .arg("--out")
        .arg(dir.join("out"))
        .args(extra)
        .env("CHROMEDRIVER", dir.join("no-such-chromedriver"))
        .env_remove("CHROMEWEBDRIVER")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(dir);
    out
}

/// Asserts that the run failed on the driver.
fn assert_fails_on_the_driver(scenario: &str, out: &Output) {
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{scenario} fails: {stderr}");
    assert!(
        stderr.contains("CHROMEDRIVER is") && stderr.contains("which is not a file"),
        "{scenario} fails on the driver: {stderr}"
    );
}

/// Runs `scenario` with no driver.  A scenario that needs the model gets
/// a file that is not a model, since the driver starts before the model
/// loads.
fn fails_before_a_browser_starts(test: &str, scenario: &str, needs_the_model: bool) {
    let dir = test_dir(test);
    let weights = dir.join("model.safetensors");
    std::fs::write(&weights, b"not a model").unwrap();
    let weights = weights.to_str().unwrap().to_string();
    let extra: &[&str] = if needs_the_model {
        &["--weights", &weights]
    } else {
        &[]
    };
    let out = run_without_a_driver(&dir, scenario, extra);
    assert_fails_on_the_driver(scenario, &out);
}

/// Finding 3-9 of review round 3 of M7: `e2e old-session` with a
/// `CHROMEDRIVER` that is not a file ends with an error, not a pass.  It
/// needs no browser and no internet: the server binds a port on this
/// machine, then the driver fails to start.
#[test]
fn old_session_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("old-session", "old-session", false);
}

/// Asserts that `e2e perf --base-dist <a folder with no index.html> --runs
/// 4` fails, with "has no index.html", before a browser starts.
#[test]
fn a_comparison_with_no_base_page_fails() {
    let dir = test_dir("perf-base-dist");
    let empty = dir.join("no-base-page");
    std::fs::create_dir_all(&empty).unwrap();
    let empty = empty.to_str().unwrap().to_string();
    let out = run_without_a_driver(&dir, "perf", &["--base-dist", &empty, "--runs", "4"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "perf --base-dist fails: {stderr}");
    assert!(
        stderr.contains("no-base-page has no index.html"),
        "{stderr}"
    );
}

/// Asserts that `e2e perf`, given a model file and no driver, reads the
/// committed baselines and fails on the driver, not before it.
#[test]
fn perf_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("perf", "perf", true);
}

/// Finding 2-14 of review round 2 of M6: a `smoke` that does nothing
/// fails this test.
#[test]
fn smoke_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("smoke", "smoke", false);
}

/// Findings 1-80 of M3 and 1-41 of M4: a `separate` that does nothing
/// fails this test.
#[test]
fn separate_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("separate", "separate", true);
}

/// Findings 2-49 of M3, 1-30 of M4 and 1-68 of M5: a `memory_budget` that
/// does nothing fails this test.
#[test]
fn memory_budget_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("memory-budget", "memory-budget", true);
}

/// Findings 1-139 and 2-41 of M3 and 1-53 of M4: a `stored_stems` that
/// does nothing fails this test.
#[test]
fn stored_stems_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("stored-stems", "stored-stems", true);
}

/// Round 1 of M9: a `selftest` that does nothing fails this test.  With no
/// reference files it stops before a browser starts.
#[test]
fn selftest_with_no_reference_files_fails() {
    let dir = test_dir("selftest");
    let weights = dir.join("model.safetensors");
    std::fs::write(&weights, b"not a model").unwrap();
    let empty = dir.join("no-reference-files");
    std::fs::create_dir_all(&empty).unwrap();
    let (weights, empty) = (
        weights.to_str().unwrap().to_string(),
        empty.to_str().unwrap().to_string(),
    );
    let out = run_without_a_driver(
        &dir,
        "selftest",
        &["--weights", &weights, "--selftest-dir", &empty],
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "selftest fails: {stderr}");
    assert!(stderr.contains("no reference files"), "{stderr}");
}

/// Review round 1 of M9: a `weights` that does nothing fails this test.
#[test]
fn weights_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("weights", "weights", true);
}

/// Review round 1 of the catch-up plan: an `audio_resume` that does
/// nothing fails this test.
#[test]
fn audio_resume_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("audio-resume", "audio-resume", false);
}

#[test]
fn capture_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("capture", "capture", false);
}

/// M2 of listen-along: a `capture-separate` that does nothing fails this
/// test.  So does one that runs the body of `capture` (finding 1-13 of
/// review round 1): only `run_separate` says its page query.
#[test]
fn capture_separate_with_no_driver_fails_before_a_browser_starts() {
    let dir = test_dir("capture-separate");
    let weights = dir.join("model.safetensors");
    std::fs::write(&weights, b"not a model").unwrap();
    let weights = weights.to_str().unwrap().to_string();
    let out = run_without_a_driver(&dir, "capture-separate", &["--weights", &weights]);
    assert_fails_on_the_driver("capture-separate", &out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(
            "capture-separate: the page query is chunk=16384&overlap=2&mm=s64&attn=split"
        ),
        "the body of capture-separate runs: {stderr}"
    );
}

/// M3 of listen-along: a `capture-play` that does nothing fails this test.
/// So does one that runs the body of `capture-separate`: only `run_play`
/// says its page query.
#[test]
fn capture_play_with_no_driver_fails_before_a_browser_starts() {
    let dir = test_dir("capture-play");
    let weights = dir.join("model.safetensors");
    std::fs::write(&weights, b"not a model").unwrap();
    let weights = weights.to_str().unwrap().to_string();
    let out = run_without_a_driver(&dir, "capture-play", &["--weights", &weights]);
    assert_fails_on_the_driver("capture-play", &out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("capture-play: the page query is checkreads=1"),
        "the body of capture-play runs: {stderr}"
    );
}

/// M5 of play-while-stemming-files: a `separate-play` that does nothing
/// fails this test.  So does one that runs the body of `separate`: only
/// `separate_play::run` says its page query.
#[test]
fn separate_play_with_no_driver_fails_before_a_browser_starts() {
    let dir = test_dir("separate-play");
    let weights = dir.join("model.safetensors");
    std::fs::write(&weights, b"not a model").unwrap();
    let weights = weights.to_str().unwrap().to_string();
    let out = run_without_a_driver(&dir, "separate-play", &["--weights", &weights]);
    assert_fails_on_the_driver("separate-play", &out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("separate-play: the page query is checkreads=1"),
        "the body of separate-play runs: {stderr}"
    );
}

/// Finding 2-9 of review round 2 of M5 of play-while-stemming-files: a
/// `worker-check` that does nothing fails this test.  So does one that
/// runs the body of another scenario: only `worker_check` says its
/// reference folder.
#[test]
fn worker_check_with_no_driver_fails_before_a_browser_starts() {
    let dir = test_dir("worker-check");
    let weights = dir.join("model.safetensors");
    std::fs::write(&weights, b"not a model").unwrap();
    let weights = weights.to_str().unwrap().to_string();
    let reference = dir.join("reference");
    let line = format!(
        "worker-check: the reference folder is {:?}",
        Some(&reference)
    );
    let reference = reference.to_str().unwrap().to_string();
    let out = run_without_a_driver(
        &dir,
        "worker-check",
        &["--weights", &weights, "--reference", &reference],
    );
    assert_fails_on_the_driver("worker-check", &out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(&line),
        "the body of worker-check runs: {stderr}"
    );
}

/// M4 of listen-along: a `capture-input` that does nothing fails this
/// test.  So does one that runs the body of `capture`: only `run_input`
/// says that the input route runs.
#[test]
fn capture_input_with_no_driver_fails_before_a_browser_starts() {
    let dir = test_dir("capture-input");
    let out = run_without_a_driver(&dir, "capture-input", &[]);
    assert_fails_on_the_driver("capture-input", &out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("capture-input: the input route, with Chrome's fake input device"),
        "the body of capture-input runs: {stderr}"
    );
}

/// Review round 1 of the catch-up plan: a `bench` that does nothing fails
/// this test.
#[test]
fn bench_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("bench", "bench", false);
}

/// Review round 1 of the catch-up plan: a `run` of `e2e playback` that
/// does nothing fails this test.
#[test]
fn playback_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("playback", "playback", false);
}

/// Finding 1-17 of review round 1 of M8: a `run` of `e2e save` that does
/// nothing fails this test.
#[test]
fn save_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("save", "save", false);
}

/// Finding 1-99 of review round 1 of M8: a `flac` of `e2e flac` that does
/// nothing fails this test.
#[test]
fn flac_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("flac", "flac", false);
}

/// A `run` of `e2e touch` that does nothing fails this test (TD-125).
#[test]
fn touch_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("touch", "touch", false);
}

/// `e2e touch` in Safari fails at once, with its reason: only Chrome
/// emulates a phone.  No driver starts.
#[test]
fn touch_in_safari_is_refused() {
    let dir = test_dir("touch-safari");
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["e2e", "touch", "--browser", "safari", "--dist"])
        .arg(dir.join("dist"))
        .arg("--out")
        .arg(dir.join("out"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "e2e touch passed in Safari: {stderr}"
    );
    assert!(
        stderr.contains("e2e touch needs Chrome"),
        "e2e touch in Safari fails for another reason: {stderr}"
    );
}

/// Finding 4-21 of review round 4 of M3: a `storage` that does nothing
/// fails this test.
#[test]
fn storage_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("storage", "storage", false);
}

/// Finding 4-22 of review round 4 of M3: a `run` of `e2e decode` that does
/// nothing fails this test.
#[test]
fn decode_with_no_driver_fails_before_a_browser_starts() {
    fails_before_a_browser_starts("decode", "decode", false);
}

/// `xtask web-test` with an option it does not know fails before it builds
/// or runs anything (the mutants of review round speed 2 of M8: a `run`
/// that returns `Ok(())` would pass).  Asserts:
/// * the process exits with code 1, the code of `web_test::main`;
/// * stderr names the option.
#[test]
fn web_test_refuses_an_unknown_option() {
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["web-test", "--bogus"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "web-test fails: {stderr}");
    assert!(
        stderr.contains("unknown option --bogus"),
        "web-test names the option: {stderr}"
    );
}
