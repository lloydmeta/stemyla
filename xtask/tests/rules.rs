//! The structural rules hold on the real tree (`xtask::rules`).

fn rust_files() -> Vec<(String, String)> {
    let files = xtask::rules::rust_files(&xtask::workspace_root()).expect("the tree can be read");
    for known in [
        "roformer/tests/reference.rs",
        "roformer-gpu/tests/kernels.rs",
    ] {
        assert!(
            files.iter().any(|(file, _)| file == known),
            "the walk did not reach {known}"
        );
    }
    files
}

#[test]
fn every_skip_can_be_required() {
    let files = rust_files();
    let problems = xtask::rules::skips_use_the_helper(&files);
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} skip problem(s):\n{}",
        problems.len(),
        report.join("\n")
    );
}

#[test]
fn synth_brings_no_crate_into_the_web_app() {
    let root = xtask::workspace_root();
    let trees: Vec<(&str, String)> = xtask::rules::WEB_APP
        .into_iter()
        .map(|package| {
            let tree = xtask::rules::web_app_tree(&root, package).expect("cargo tree runs");
            (package, tree)
        })
        .collect();
    let pairs: Vec<(&str, &str)> = trees
        .iter()
        .map(|(package, tree)| (*package, tree.as_str()))
        .collect();
    let problems = xtask::rules::synth_brings_no_crate(&pairs);
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} problem(s) with synth in the web app:\n{}",
        problems.len(),
        report.join("\n")
    );
}

#[test]
fn the_skip_allowlist_is_current() {
    let problems = xtask::rules::allowlisted_skips_exist(&rust_files());
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(problems.is_empty(), "{}", report.join("\n"));
}

/// One `cargo metadata` run for the layer tests and the pin test.
fn metadata() -> &'static str {
    static METADATA: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    METADATA.get_or_init(|| {
        xtask::rules::workspace_metadata(&xtask::workspace_root()).expect("cargo metadata runs")
    })
}

fn workspace() -> &'static xtask::rules::Workspace {
    static WORKSPACE: std::sync::OnceLock<xtask::rules::Workspace> = std::sync::OnceLock::new();
    WORKSPACE.get_or_init(|| {
        xtask::rules::workspace(metadata()).expect("cargo metadata's JSON gives the workspace")
    })
}

#[test]
fn young_crates_are_pinned() {
    let problems =
        xtask::rules::young_crates_are_pinned_in(metadata(), &xtask::rules::SETTLED_CRATES)
            .expect("cargo metadata's JSON can be read");
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} DEPS-1 problem(s) with pins:\n{}",
        problems.len(),
        report.join("\n")
    );
}

#[test]
fn third_party_lists_what_ships() {
    let root = xtask::workspace_root();
    let doc =
        std::fs::read_to_string(root.join("THIRD-PARTY.md")).expect("THIRD-PARTY.md can be read");
    let [normal, normal_and_dev] = xtask::rules::THIRD_PARTY_EDGES
        .map(|edges| xtask::rules::third_party_tree(&root, edges).expect("cargo tree runs"));
    let members =
        xtask::rules::member_folders(metadata()).expect("cargo metadata's JSON can be read");
    let problems = xtask::rules::third_party_matches(&doc, &normal, &normal_and_dev, &members);
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} DEPS-1 problem(s) with THIRD-PARTY.md:\n{}",
        problems.len(),
        report.join("\n")
    );
}

#[test]
fn crates_depend_only_downwards() {
    let architecture =
        std::fs::read_to_string(xtask::workspace_root().join("docs/ARCHITECTURE.md"))
            .expect("docs/ARCHITECTURE.md can be read");
    let problems = xtask::rules::crates_follow_the_layers(workspace(), &architecture);
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} problem(s) with the crate layers:\n{}",
        problems.len(),
        report.join("\n")
    );
}

/// MEM-1 and MEM-2: each member that ships has the lint paths and a
/// canary that proves them (TD-26).  `mem1_lint_problems` has the planted
/// cases.
#[test]
fn each_shipped_crate_lints_mem1_copies() {
    let root = xtask::workspace_root();
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
    let members = xtask::docs::workspace_members(&manifest);
    let configs: Vec<(String, Option<String>)> = members
        .iter()
        .map(|dir| {
            let text = std::fs::read_to_string(root.join(dir).join("clippy.toml")).ok();
            (dir.clone(), text)
        })
        .collect();
    let files = xtask::rules::rust_files(&root).expect("the Rust files can be read");
    let js_members =
        xtask::rules::js_sys_members(metadata()).expect("cargo metadata's JSON can be read");
    assert!(
        js_members.iter().any(|dir| dir == "app"),
        "app takes js-sys: {js_members:?}"
    );
    let problems = xtask::rules::mem1_lint_problems(&members, &js_members, &configs, &files);
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(problems.is_empty(), "{}", report.join("\n"));
}

/// LAYER-1 in the source, not only in the manifests (TD-23): no `#[path]`
/// or `include!` takes code from outside its crate, no target takes its
/// source from another folder, and no tracked file is a symbolic link.
#[test]
fn code_stays_in_its_crate() {
    let root = xtask::workspace_root();
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
    let members = xtask::docs::workspace_members(&manifest);
    let files = xtask::rules::rust_files(&root).expect("the Rust files can be read");
    let mut problems = xtask::rules::source_stays_in_its_crate(&files, &members);
    problems.extend(xtask::rules::targets_stay_in_their_crate(metadata()).expect("metadata"));
    problems.extend(xtask::rules::no_tracked_link(&root).expect("git ls-files runs"));
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} problem(s) with code outside its crate:\n{}",
        problems.len(),
        report.join("\n")
    );
    assert!(members.len() >= 10, "members {members:?}");
}

#[test]
fn the_page_and_the_worker_meet_only_through_stem_protocol() {
    let problems = xtask::rules::shells_meet_only_through_the_protocol(&workspace().crates);
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} problem(s) with the page side and the worker side:\n{}",
        problems.len(),
        report.join("\n")
    );
}

#[test]
fn dsp_is_beginner_style() {
    let files = xtask::rules::dsp_files(&xtask::workspace_root()).expect("dsp/ can be read");
    for known in ["dsp/Cargo.toml", "dsp/src/lib.rs", "dsp/src/mix.rs"] {
        assert!(
            files.iter().any(|(file, _)| file == known),
            "the walk did not reach {known}"
        );
    }
    let problems = xtask::rules::dsp_keeps_beginner_style(&files);
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} DSP-1 problem(s):\n{}",
        problems.len(),
        report.join("\n")
    );
}

/// One `git ls-files` run for both index tests.
fn tracked_files() -> &'static [xtask::rules::TrackedFile] {
    static TRACKED: std::sync::OnceLock<Vec<xtask::rules::TrackedFile>> =
        std::sync::OnceLock::new();
    TRACKED.get_or_init(|| {
        let tracked =
            xtask::rules::tracked_files(&xtask::workspace_root()).expect("git ls-files runs");
        for known in [
            "Cargo.toml",
            "tools/roformer_export.py",
            "app/tests/snapshots/six_lanes.png",
        ] {
            assert!(
                tracked.iter().any(|file| file.path == known),
                "git ls-files did not list {known}"
            );
        }
        tracked
    })
}

#[test]
fn no_python_in_the_build() {
    let tracked = tracked_files();
    let texts = xtask::rules::tracked_texts(&xtask::workspace_root(), tracked)
        .expect("the tracked files can be read");
    for known in [".github/workflows/ci.yml", "README.md"] {
        assert!(
            texts.iter().any(|(file, _)| file == known),
            "the texts do not hold {known}"
        );
    }
    let problems = xtask::rules::python_in_the_build(tracked, &texts);
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} BUILD-1 problem(s):\n{}",
        problems.len(),
        report.join("\n")
    );
}

#[test]
fn no_build_file_updates_snapshots() {
    let texts = xtask::rules::tracked_texts(&xtask::workspace_root(), tracked_files())
        .expect("the tracked files can be read");
    assert!(
        texts
            .iter()
            .any(|(file, _)| file == ".github/workflows/ci.yml"),
        "the texts do not hold .github/workflows/ci.yml"
    );
    let problems = xtask::rules::snapshot_updates(&texts);
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} VERIFY-1 problem(s):\n{}",
        problems.len(),
        report.join("\n")
    );
}

/// What follows a mark when the mark names one machine.
#[derive(Clone, Copy)]
enum MarkEnd {
    /// The name of a folder: an ASCII letter or digit, `.`, `_` or `-`.
    Name,
    /// A digit, such as a user ID.
    Digit,
}

/// The marks of a path that belongs to one machine, in lower case: a home
/// folder, in plain and in Claude Code's encoded form, the temporary
/// folders of macOS and of Claude Code, `~/.local/` and `~/Downloads/`.
/// The match ignores case.  A mark names a machine only when its end
/// follows it, so `/Users/<name>`, `/Users/*`, `claude-<uid>` and a bare
/// `/Users/` stay generic.
const MACHINE_PATH_MARKS: [(&str, MarkEnd); 9] = [
    ("/users/", MarkEnd::Name),
    ("-users-", MarkEnd::Name),
    ("/home/", MarkEnd::Name),
    ("-home-", MarkEnd::Name),
    ("/var/folders/", MarkEnd::Name),
    ("/private/tmp/claude-", MarkEnd::Name),
    ("claude-", MarkEnd::Digit),
    ("~/.local/", MarkEnd::Name),
    ("~/downloads/", MarkEnd::Name),
];

/// The generic fixtures that hold a mark: (file, text, reason).  A mark in
/// one of these texts, in that file, is not a machine path, when no name
/// character follows the text.
const MACHINE_PATH_FIXTURES: [(&str, &str, &str); 1] = [(
    "xtask/tests/rules.rs",
    "/Users/user",
    "the cases of the read-only guard need a macOS home folder, and `user` is no real account",
)];

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "._-".contains(c)
}

/// The line and the text of each mark in `text` that is a machine path and
/// that no text in `fixtures` covers.
fn machine_paths(text: &str, fixtures: &[&str]) -> Vec<(usize, String)> {
    let lower = text.to_ascii_lowercase();
    let next_char = |at: usize| lower[at..].chars().next();
    let covered = |start: usize, end: usize| {
        fixtures.iter().any(|fixture| {
            lower
                .match_indices(&fixture.to_ascii_lowercase())
                .any(|(at, _)| {
                    let fixture_end = at + fixture.len();
                    at <= start
                        && end <= fixture_end
                        && !next_char(fixture_end).is_some_and(is_name_char)
                })
        })
    };
    let names_a_machine = |mark_end: MarkEnd, end: usize| {
        next_char(end).is_some_and(|c| match mark_end {
            MarkEnd::Name => is_name_char(c),
            MarkEnd::Digit => c.is_ascii_digit(),
        })
    };
    let mut found: Vec<(usize, String)> = MACHINE_PATH_MARKS
        .iter()
        .flat_map(|&(mark, mark_end)| {
            lower
                .match_indices(mark)
                .map(move |(start, _)| (mark_end, start, start + mark.len()))
        })
        .filter(|&(mark_end, start, end)| names_a_machine(mark_end, end) && !covered(start, end))
        .map(|(_, start, _)| {
            let line_start = text[..start].rfind('\n').map_or(0, |at| at + 1);
            let line_end = text[start..].find('\n').map_or(text.len(), |at| start + at);
            let line = text[..start].matches('\n').count() + 1;
            (line, text[line_start..line_end].trim().to_string())
        })
        .collect();
    found.sort();
    found.dedup();
    found
}

/// Samples for `machine_paths`.  A `|` marks where a mark ends; the test
/// removes it, so this file holds no machine path of its own.
const MACHINE_PATH_SAMPLES: [&str; 11] = [
    "see ~/Downloads/|x.safetensors",
    "see -home-|name-src-x",
    "see /Users/|name/x",
    "see /users/|name/x",
    "see -Users-|name-Documents-x",
    "see /home/|name/x",
    "see /var/folders/|qr/T",
    "see /private/tmp/claude-|x/y",
    "see /tmp/claude-|1234/x",
    "see ~/.local/|bin/x",
    "see /Users/|username/x",
];

/// Generic forms that name no machine.
const GENERIC_PATH_SAMPLES: [&str; 10] = [
    "saves it in `~/Downloads`",
    "/Users/",
    "/Users/<name>/x",
    "/home/*/x",
    "`/var/folders/`",
    "/private/tmp/claude-<uid>/x",
    "claude-<uid>",
    "claude-opus-5-5",
    "/private/tmp/stemyla-harness/x",
    "/Users/|user/x",
];

#[test]
fn machine_paths_finds_each_mark_and_skips_generic_forms() {
    let fixtures = ["/Users/user"];
    let missed = MACHINE_PATH_SAMPLES
        .iter()
        .map(|sample| sample.replace('|', ""))
        .filter(|text| machine_paths(text, &fixtures).len() != 1);
    let flagged = GENERIC_PATH_SAMPLES
        .iter()
        .map(|sample| sample.replace('|', ""))
        .filter(|text| !machine_paths(text, &fixtures).is_empty());
    let wrong: Vec<String> = missed
        .map(|text| format!("missed: {text}"))
        .chain(flagged.map(|text| format!("flagged: {text}")))
        .collect();
    assert!(wrong.is_empty(), "wrong results:\n{}", wrong.join("\n"));
    let two_lines = "a\nb /home/|name/x\n".replace('|', "");
    assert_eq!(
        machine_paths(&two_lines, &[]),
        [(2, "b /home/|name/x".replace('|', ""))]
    );
}

/// No tracked file holds a path that belongs to one machine.  Write
/// `$TMPDIR/...`, `<scratch>/...`, a path from the repo's root,
/// `$STEMYLA_PERF_WEIGHTS` or `$CHROMEDRIVER` instead.
#[test]
fn no_tracked_file_holds_a_machine_path() {
    let texts = xtask::rules::tracked_texts(&xtask::workspace_root(), tracked_files())
        .expect("the tracked files can be read");
    assert!(
        texts.iter().any(|(file, _)| file == "docs/tech-debt.md"),
        "the texts do not hold docs/tech-debt.md"
    );
    for (fixture_file, fixture, reason) in MACHINE_PATH_FIXTURES {
        assert!(
            texts
                .iter()
                .any(|(file, text)| file == fixture_file && text.contains(fixture)),
            "the fixture {fixture:?} ({reason}) is not in {fixture_file}; remove it"
        );
    }
    let problems: Vec<String> = texts
        .iter()
        .flat_map(|(file, text)| {
            let fixtures: Vec<&str> = MACHINE_PATH_FIXTURES
                .iter()
                .filter(|(fixture_file, _, _)| fixture_file == file)
                .map(|(_, fixture, _)| *fixture)
                .collect();
            machine_paths(text, &fixtures)
                .into_iter()
                .map(move |(line, found)| format!("{file}:{line}: {found}"))
        })
        .collect();
    assert!(
        problems.is_empty(),
        "{} line(s) hold a machine path; write a portable form \
         (`docs/working-with-agents.md`):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn no_audio_or_weights_are_tracked() {
    let problems = xtask::rules::assets_in_the_index(tracked_files());
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} ASSET-1 problem(s):\n{}",
        problems.len(),
        report.join("\n")
    );
}

/// PROTO-1: the check reads the scenarios in `xtask/src/e2e/` too, each
/// under its own path.
#[test]
fn the_e2e_check_reads_every_rust_file_of_the_scenarios() {
    let rust = xtask::rules::e2e_rust_sources(&xtask::workspace_root()).expect("readable");
    let text_of = |name: &str| {
        rust.iter()
            .find(|(file, _)| file == name)
            .map(|(_, text)| text.as_str())
            .unwrap_or_default()
    };
    assert!(
        text_of("xtask/src/e2e/decode.rs").contains("pub(super) fn run(o: &Opts)"),
        "xtask/src/e2e/decode.rs is read"
    );
    assert!(
        text_of("xtask/src/e2e.rs").contains("fn memory_budget(o: &Opts)"),
        "xtask/src/e2e.rs is read"
    );
}

/// Finding 2-16 of review round 2: a Rust file in a folder under
/// `xtask/src/e2e/` is read too.
#[test]
fn the_e2e_check_reads_the_folders_under_the_scenarios() {
    let root = std::env::temp_dir().join(format!("xtask-e2e-sources-{}", std::process::id()));
    let nested = root.join("xtask/src/e2e/deep");
    std::fs::create_dir_all(&nested).expect("made");
    std::fs::write(root.join("xtask/src/e2e.rs"), "fn a() {}").expect("written");
    std::fs::write(root.join("xtask/src/e2e/b.rs"), "fn b() {}").expect("written");
    std::fs::write(nested.join("c.rs"), "fn c() {}").expect("written");
    std::fs::write(nested.join("notes.txt"), "not Rust").expect("written");
    let read = xtask::rules::e2e_rust_sources(&root);
    std::fs::remove_dir_all(&root).expect("removed");
    let names: Vec<String> = read
        .expect("readable")
        .into_iter()
        .map(|(file, _)| file)
        .collect();
    assert_eq!(
        names,
        [
            "xtask/src/e2e.rs",
            "xtask/src/e2e/b.rs",
            "xtask/src/e2e/deep/c.rs"
        ]
    );
}

#[test]
fn e2e_messages_use_protocol_types() {
    let root = xtask::workspace_root();
    let read = |file: &str| {
        std::fs::read_to_string(root.join(file)).unwrap_or_else(|e| panic!("reading {file}: {e}"))
    };
    let scripts = xtask::rules::e2e_scripts(&root).expect("xtask/e2e can be read");
    assert!(
        scripts
            .iter()
            .any(|(file, _)| file == "xtask/e2e/worker.js"),
        "the scripts do not include xtask/e2e/worker.js"
    );
    let problems = xtask::rules::e2e_types_match_the_protocol(
        // The kinds of the stem worker, the decode worker and the encode
        // worker, each file's own `mod kind`.
        &format!(
            "{}\n{}\n{}",
            read("protocol/src/lib.rs"),
            read("protocol/src/decode.rs"),
            read("protocol/src/encode.rs")
        ),
        &scripts,
        &xtask::rules::e2e_rust_sources(&root).expect("the scenarios can be read"),
        &xtask::rules::SCRIPT_ONLY_TYPES,
    );
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} PROTO-1 problem(s):\n{}",
        problems.len(),
        report.join("\n")
    );
}

#[test]
fn claude_settings_hold_the_deny_rules() {
    let file = xtask::workspace_root().join(".claude/settings.json");
    let settings = std::fs::read_to_string(&file)
        .unwrap_or_else(|e| panic!("reading {}: {e}", file.display()));
    let problems = xtask::rules::claude_settings_problems(&settings);
    let report: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} GIT-1 problem(s):\n{}",
        problems.len(),
        report.join("\n")
    );
}

/// The one PostToolUse hook on `Edit|Write` in `.claude/settings.json`.  It
/// must be a plain shell-form command, which is what the test runs.
fn rustfmt_hook_command(settings: &serde_json::Value) -> String {
    let hooks: Vec<&serde_json::Value> = settings["hooks"]["PostToolUse"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry["matcher"] == "Edit|Write")
        .flat_map(|entry| entry["hooks"].as_array().into_iter().flatten())
        .collect();
    assert!(
        hooks.len() == 1,
        "GIT-2: .claude/settings.json has {} PostToolUse hooks on `Edit|Write`, not 1.  Fix: keep one hook that runs rustfmt on the edited .rs file (harness phase 2, M15).",
        hooks.len()
    );
    let shape = "GIT-2: the rustfmt hook in .claude/settings.json is not `{\"type\": \"command\", \"command\": ...}`.  Fix: keep only `type` and `command`; the test runs the command in shell form.";
    let hook = hooks[0].as_object().unwrap_or_else(|| panic!("{shape}"));
    if let Some(key) = hook
        .keys()
        .find(|key| !["type", "command"].contains(&key.as_str()))
    {
        panic!(
            "GIT-2: the rustfmt hook in .claude/settings.json has the key `{key}`.  Fix: keep only `type` and `command`; the test runs the command in shell form."
        );
    }
    assert!(
        hook.get("type").is_some_and(|kind| kind == "command"),
        "{shape}"
    );
    hook.get("command")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_else(|| panic!("{shape}"))
        .to_string()
}

/// Runs the hook as Claude Code does: `sh -c`, the tool call on stdin, and
/// `CLAUDE_PROJECT_DIR` set to the project root.  `input` is the JSON of the
/// tool call, or other text for a test of bad input.  `path`, when given,
/// replaces `PATH`.
fn run_hook(
    command: &str,
    project: &std::path::Path,
    input: &str,
    path: Option<&std::path::Path>,
) -> std::process::Output {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut sh = Command::new("/bin/sh");
    if let Some(path) = path {
        sh.env("PATH", path);
    }
    let mut child = sh
        .arg("-c")
        .arg(command)
        .env("CLAUDE_PROJECT_DIR", project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("sh starts");
    // A hook that stops before it reads stdin, such as one without jq,
    // closes the pipe; its exit status, not the write, decides the test.
    let written = child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(input.as_bytes());
    if let Err(e) = written
        && e.kind() != std::io::ErrorKind::BrokenPipe
    {
        panic!("writing the tool call to the hook: {e}");
    }
    child.wait_with_output().expect("the hook finishes")
}

#[test]
fn the_rustfmt_hook_formats_rust_files() {
    const UNFORMATTED: &str = "use x::{a10,a9};\nfn f(){let x=1;}\n";
    const FORMATTED: &str = "use x::{a9, a10};\nfn f() {\n    let x = 1;\n}\n";
    let file = xtask::workspace_root().join(".claude/settings.json");
    let settings = std::fs::read_to_string(&file)
        .unwrap_or_else(|e| panic!("reading {}: {e}", file.display()));
    let settings: serde_json::Value = serde_json::from_str(&settings)
        .unwrap_or_else(|e| panic!("{} is not JSON: {e}", file.display()));
    let command = rustfmt_hook_command(&settings);

    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("rustfmt hook");
    let project = folder.join("project");
    let sibling = folder.join("project2");
    let no_tools = folder.join("no tools");
    for made in [&project, &sibling, &no_tools] {
        std::fs::create_dir_all(made).expect("the test folder can be made");
    }
    // rustfmt reads the first rustfmt.toml above the file, so an empty one
    // here keeps out a config above the target folder.
    std::fs::write(folder.join("rustfmt.toml"), "").expect("the test config can be written");
    let left = |file: &str, text: &str, output: &std::process::Output| {
        let code = output
            .status
            .code()
            .map_or_else(|| "a signal".to_string(), |code| code.to_string());
        format!(
            "GIT-2: the rustfmt hook in .claude/settings.json left {file} as {text:?} (exit {code}: {}).  Fix: the hook needs jq and rustfmt on PATH (`rustup component add rustfmt`); it formats .rs files under CLAUDE_PROJECT_DIR only, with the workspace edition.",
            String::from_utf8_lossy(&output.stderr).trim()
        )
    };

    let cases = [
        (project.join("lib.rs"), FORMATTED),
        (project.join("notes.md"), UNFORMATTED),
        (folder.join("outside.rs"), UNFORMATTED),
        (sibling.join("lib.rs"), UNFORMATTED),
    ];
    for (path, expected) in &cases {
        std::fs::write(path, UNFORMATTED).expect("the test file can be written");
        let input =
            serde_json::json!({ "tool_name": "Write", "tool_input": { "file_path": path } });
        let output = run_hook(&command, &project, &input.to_string(), None);
        let text = std::fs::read_to_string(path).expect("the test file can be read");
        assert!(
            output.status.success() && text == *expected,
            "{}",
            left(&path.display().to_string(), &text, &output)
        );
    }

    let input = serde_json::json!({ "tool_name": "Write", "tool_input": {} });
    let output = run_hook(&command, &project, &input.to_string(), None);
    assert!(output.status.success(), "{}", left("no file", "", &output));

    let lib = project.join("lib.rs");
    let input = serde_json::json!({ "tool_name": "Write", "tool_input": { "file_path": lib } });
    let output = run_hook(&command, &project, &input.to_string(), Some(&no_tools));
    assert!(
        !output.status.success(),
        "GIT-2: the rustfmt hook in .claude/settings.json exits 0 without jq on PATH, so a missing jq is silent.  Fix: keep `|| exit 1` after the jq command substitution."
    );
}

/// The guard of the review agents' Bash calls, as their hook names it.
const GUARD: &str = ".claude/hooks/read-only-bash.sh";
const GUARD_COMMAND: &str = r#""$CLAUDE_PROJECT_DIR"/.claude/hooks/read-only-bash.sh"#;

/// The labels of the guard's refusals.
const BACKTICK: &str = "backtick";
const UNCLOSED: &str = "unclosed quote";
const VARIABLE: &str = "variable";
const COMMAND: &str = "command";
const CARGO_OPTION: &str = "cargo option";
const CARGO_SUB: &str = "cargo subcommand";
const GIT_OPTION: &str = "git option";
const GIT_OUTPUT: &str = "git output";
const GIT_SUB: &str = "git subcommand";
const UNREADABLE: &str = "cannot read the command";
const WIDE_SEARCH: &str = "wide search";

/// Commands that the guard refuses, each with the label of its refusal.
/// Each rule of the guard has a case that gives another result without it.
const GUARD_REFUSES: &[(&str, &str)] = &[
    // A backtick outside single quotes.
    (BACKTICK, "echo `git commit`"),
    (BACKTICK, "echo \"`git commit`\""),
    (BACKTICK, r"echo \`git commit\`"),
    // The split into parts.
    (GIT_SUB, "echo $(git commit)"),
    (GIT_SUB, "cargo test; git stash"),
    (GIT_SUB, "cargo test && git stash"),
    (GIT_SUB, "cargo test | git stash"),
    (GIT_SUB, "cargo test\ngit stash"),
    // A backslash outside quotes, and inside double quotes.
    (GIT_SUB, r#"echo \"; git commit -m x; echo \""#),
    (GIT_SUB, r#"echo "\"" ; git commit -m "\"""#),
    // A backslash before a new line joins the lines.
    (CARGO_SUB, "cargo pub\\\nlish"),
    // A comment ends at the new line, joins no line, and starts only at
    // the start of a word.
    (GIT_SUB, "git log # x\ngit commit -m x"),
    (GIT_SUB, "git log # x\\\ngit commit -m x"),
    (GIT_SUB, "echo a#; git commit -m x"),
    (GIT_SUB, "echo ''#; git commit -m x"),
    (GIT_SUB, r"echo \a#; git commit -m x"),
    // A quote that is not closed.
    (UNCLOSED, "grep -n \"x docs"),
    // A tab ends a word.
    (GIT_SUB, "git\tcommit -m x"),
    // Quote removal and backslash removal.
    (GIT_SUB, "'git' commit -m x"),
    (GIT_SUB, "g\"it\" commit -m x"),
    (CARGO_SUB, "cargo \"publish\""),
    (GIT_SUB, r"\git commit -m x"),
    (CARGO_SUB, r"cargo pub\lish"),
    // Prefixes.
    (GIT_SUB, "rtk git commit -m x"),
    (COMMAND, "rtk proxy gh pr view 1"),
    (GIT_SUB, "env git commit -m x"),
    (GIT_SUB, "/usr/bin/env git commit -m x"),
    (GIT_SUB, "command git commit -m x"),
    (GIT_SUB, "command -p git commit -m x"),
    (GIT_SUB, "exec git commit -m x"),
    (GIT_SUB, "time git commit -m x"),
    (GIT_SUB, "nohup git commit -m x"),
    (COMMAND, "timeout 60 gh pr view 1"),
    (GIT_SUB, "timeout -v 60 git commit -m x"),
    (GIT_SUB, "timeout --foreground 600 git commit -m x"),
    (GIT_SUB, "timeout -s KILL 60 git commit -m x"),
    (GIT_SUB, "timeout -k 5 60 git commit -m x"),
    (GIT_SUB, "timeout --signal KILL 60 git commit -m x"),
    (GIT_SUB, "timeout --kill-after 5 60 git commit -m x"),
    (GIT_SUB, "rtk -v git commit -m x"),
    (GIT_SUB, "FOO=1 git commit -m x"),
    // Shell words.
    (GIT_SUB, "! git commit -m x"),
    (GIT_SUB, "{ git commit -m x; }"),
    (GIT_SUB, "if git commit -m x; then :; fi"),
    (GIT_SUB, "if true; then git commit -m x; fi"),
    (
        GIT_SUB,
        "if false; then :; elif git commit -m x; then :; fi",
    ),
    (GIT_SUB, "if false; then :; else git commit -m x; fi"),
    (GIT_SUB, "for f in a; do git add \"$f\"; done"),
    (GIT_SUB, "while git commit -m x; do :; done"),
    (GIT_SUB, "until git commit -m x; do :; done"),
    // Variables.
    (VARIABLE, "GIT_PAGER=cat git log"),
    (VARIABLE, "GIT_DIR=/tmp/x git log"),
    (VARIABLE, "UPDATE_SNAPSHOTS=1 cargo test"),
    (VARIABLE, "GIT_DIR+=x git log"),
    (VARIABLE, "export UPDATE_SNAPSHOTS=1; cargo test"),
    (VARIABLE, "export GIT_EXTERNAL_DIFF=x; git diff"),
    (VARIABLE, "declare -x GIT_DIR=x"),
    (VARIABLE, "typeset GIT_DIR=x"),
    (VARIABLE, "readonly GIT_DIR=x"),
    (VARIABLE, "local GIT_DIR=x"),
    // First words.
    (COMMAND, "gh pr view 1"),
    (COMMAND, "curl x"),
    (COMMAND, "wget x"),
    (COMMAND, "bash -c x"),
    (COMMAND, "sh -c x"),
    (COMMAND, "zsh -c x"),
    (COMMAND, "eval x"),
    (COMMAND, "xargs x"),
    (COMMAND, "target/review/target/debug/xtask publish"),
    (COMMAND, "target/debug/xtask review start HEAD 1"),
    (COMMAND, "target/debug/xtask review mutants 1"),
    (COMMAND, "target/debug/xtask review clean 1"),
    (COMMAND, "target/debug/xtask clean --yes"),
    (COMMAND, "target/debug/xtask clean"),
    (COMMAND, "cargo run -p xtask --release -- publish"),
    (COMMAND, "cargo r -p xtask -- publish"),
    (COMMAND, "cargo run --package=xtask -- publish"),
    (COMMAND, "cargo -q run -pxtask -- publish"),
    (
        COMMAND,
        "cargo run --manifest-path xtask/Cargo.toml -- publish",
    ),
    (
        COMMAND,
        "cargo run --manifest-path ./xtask/Cargo.toml -- publish",
    ),
    (
        COMMAND,
        "cargo run --manifest-path=xtask/Cargo.toml -- publish",
    ),
    (
        COMMAND,
        "cargo run --manifest-path=./xtask/Cargo.toml -- review start HEAD 1",
    ),
    (COMMAND, "cargo run -q -p xtask -- review start HEAD 1"),
    (COMMAND, "cargo run -p xtask -- clean"),
    (COMMAND, "cargo run -q -p xtask --release -- clean --yes"),
    (GIT_SUB, "FOO=a/b git commit -m x"),
    (GIT_SUB, "/usr/bin/git commit -m x"),
    // Letter case: the file system of macOS ignores it.
    (GIT_SUB, "GIT commit -m x"),
    (COMMAND, "Gh pr view 1"),
    (GIT_SUB, "ENV git commit -m x"),
    // Cargo.
    (CARGO_SUB, "cargo publish"),
    (CARGO_SUB, "cargo login"),
    (CARGO_SUB, "cargo owner"),
    (CARGO_SUB, "cargo yank"),
    (CARGO_SUB, "cargo install x"),
    (CARGO_SUB, "cargo uninstall x"),
    (CARGO_SUB, "cargo add x"),
    (CARGO_SUB, "cargo remove x"),
    (CARGO_SUB, "cargo rm x"),
    (CARGO_SUB, "cargo logout"),
    (CARGO_SUB, "cargo update"),
    (CARGO_SUB, "cargo clean"),
    (CARGO_SUB, "cargo search x"),
    (CARGO_SUB, "cargo fix"),
    (CARGO_SUB, "cargo fmt"),
    (CARGO_SUB, "cargo clippy --fix"),
    (CARGO_SUB, "cargo -q publish"),
    (CARGO_SUB, "cargo --color never publish"),
    (CARGO_SUB, "cargo -Z x publish"),
    (CARGO_SUB, "cargo -C x publish"),
    (CARGO_SUB, "cargo +nightly publish"),
    (CARGO_SUB, "cargo generate-lockfile"),
    (CARGO_SUB, "cargo vendor"),
    (CARGO_OPTION, "cargo --config x test"),
    (CARGO_OPTION, "cargo test --config x"),
    (CARGO_OPTION, "cargo --config=x test"),
    // Git.
    (GIT_OPTION, "git -ccore.pager=x log"),
    (GIT_OPTION, "git -c core.pager=x log"),
    (GIT_OPTION, "git --config-env=core.pager=X log"),
    (GIT_OUTPUT, "git diff --output=x"),
    (GIT_OUTPUT, "git diff --output x"),
    (GIT_SUB, "git commit -m x"),
    (GIT_SUB, "git --no-pager commit -m x"),
    (GIT_SUB, "git -C target/review/x push"),
    (GIT_SUB, "git --git-dir x commit"),
    (GIT_SUB, "git --work-tree x commit"),
    (GIT_SUB, "git --namespace x commit"),
    (GIT_SUB, "git add x"),
    // A search from the whole disk, a home folder, all users or all
    // volumes, in each form of the path, and after each prefix.
    (WIDE_SEARCH, "find / -name x"),
    (WIDE_SEARCH, "find // -name x"),
    (WIDE_SEARCH, "find ~ -name x"),
    (WIDE_SEARCH, "find ~/ -name x"),
    (WIDE_SEARCH, "find $HOME -name x"),
    (WIDE_SEARCH, "find $HOME/ -name x"),
    (WIDE_SEARCH, "find ${HOME} -name x"),
    (WIDE_SEARCH, "find \"$HOME\" -name x"),
    (WIDE_SEARCH, "find '/' -name x"),
    (WIDE_SEARCH, "find \"~\" -name x"),
    (WIDE_SEARCH, "find /Users -name x"),
    (WIDE_SEARCH, "find /Users/ -name x"),
    (WIDE_SEARCH, "find \"/Users/\" -name x"),
    (WIDE_SEARCH, "find /Users/user -name x"),
    (WIDE_SEARCH, "find /Users/user/ -name x"),
    (WIDE_SEARCH, "find /users -name x"),
    (WIDE_SEARCH, "find /Volumes -name x"),
    (WIDE_SEARCH, "find /Volumes/ -name x"),
    (WIDE_SEARCH, "find -L / -name x"),
    (WIDE_SEARCH, "find -f / -name x"),
    // Only the `-f` arm finds the second start path.
    (WIDE_SEARCH, "find -f . -f / -name x"),
    // Finding 4-6 of review round 4 of M3: a final `/.` or `/*`, the data
    // volume of macOS, `~<name>`, `nice` and `sudo`.
    (WIDE_SEARCH, "du -sh ~/*"),
    (WIDE_SEARCH, "find /*"),
    (WIDE_SEARCH, "find /."),
    (WIDE_SEARCH, "find /Users/user/."),
    (WIDE_SEARCH, "find ~lloyd -name x"),
    (WIDE_SEARCH, "find /System/Volumes/Data -name x"),
    (WIDE_SEARCH, "find /System/Volumes/Data/Users/user -name x"),
    (WIDE_SEARCH, "nice find / -name x"),
    (WIDE_SEARCH, "sudo find / -name x"),
    (WIDE_SEARCH, "find /Users/user/* -name x"),
    (WIDE_SEARCH, "find $HOME/. -name x"),
    (WIDE_SEARCH, "find ~lloyd/ -name x"),
    (WIDE_SEARCH, "find /system/volumes/data/users -name x"),
    (WIDE_SEARCH, "nice -n 10 find / -name x"),
    (WIDE_SEARCH, "sudo -u lloyd du -sh ~"),
    (GIT_SUB, "sudo git commit -m x"),
    (WIDE_SEARCH, "find . / -name x"),
    (WIDE_SEARCH, "find /"),
    (WIDE_SEARCH, "FIND / -name x"),
    (WIDE_SEARCH, "/usr/bin/find / -name x"),
    (WIDE_SEARCH, "rtk find / -name x"),
    (WIDE_SEARCH, "rtk proxy find / -name x"),
    (WIDE_SEARCH, "timeout 60 find / -name x"),
    (WIDE_SEARCH, "env find / -name x"),
    (WIDE_SEARCH, "env FOO=1 find ~ -name x"),
    (WIDE_SEARCH, "git log; find / -name x"),
    (WIDE_SEARCH, "du -sh /"),
    (WIDE_SEARCH, "du -sh ~"),
    (WIDE_SEARCH, "du -sh ~/"),
    (WIDE_SEARCH, "du -sh $HOME"),
    (WIDE_SEARCH, "du -d 1 /Users"),
    (WIDE_SEARCH, "du -sh /Volumes/"),
    (WIDE_SEARCH, "du -sh target /"),
    (WIDE_SEARCH, "rtk du -sh /"),
    (WIDE_SEARCH, "timeout 60 du -sh ~"),
    (WIDE_SEARCH, "env du -sh $HOME"),
    (WIDE_SEARCH, "mdfind x"),
    (WIDE_SEARCH, "mdfind -name x"),
    (WIDE_SEARCH, "mdfind -onlyin"),
    (WIDE_SEARCH, "mdfind -onlyin / x"),
    (WIDE_SEARCH, "mdfind -onlyin ~ x"),
    (WIDE_SEARCH, "mdfind -onlyin ~/ x"),
    (WIDE_SEARCH, "mdfind -onlyin $HOME x"),
    (WIDE_SEARCH, "mdfind -onlyin /Users x"),
    (WIDE_SEARCH, "mdfind -onlyin \"/Users/\" x"),
    (WIDE_SEARCH, "mdfind -onlyin /Volumes x"),
    (
        WIDE_SEARCH,
        "mdfind -onlyin /Users/user/src/stemyla -onlyin / x",
    ),
    (WIDE_SEARCH, "rtk mdfind x"),
    (WIDE_SEARCH, "timeout 60 mdfind x"),
    (WIDE_SEARCH, "env mdfind x"),
    // Finding 5-4 of review round 5 of M3: a volume, such as
    // `/Volumes/Macintosh HD`, which is `/`, and the volumes of the data volume.
    (WIDE_SEARCH, "find \"/Volumes/Macintosh HD/\" -name x"),
    (WIDE_SEARCH, "mdfind -onlyin \"/Volumes/Macintosh HD\" x"),
    (WIDE_SEARCH, "find /System/Volumes/Data/Volumes -name x"),
    (
        WIDE_SEARCH,
        "find \"/System/Volumes/Data/Volumes/Macintosh HD\" -name x",
    ),
];

/// Commands that the guard passes.
const GUARD_PASSES: &[&str] = &[
    // Git.
    "git diff HEAD~1",
    "rtk git diff",
    "rtk proxy git log",
    "git -C target/review/1-x diff",
    "git --git-dir .git log",
    "git --no-pager log",
    "git --work-tree . log",
    "git --namespace x log",
    "git log -c",
    "git --version",
    "git show HEAD",
    "git status",
    "git blame README.md",
    "git grep x",
    "git ls-files",
    "git ls-tree HEAD",
    "git rev-parse HEAD",
    "git rev-list HEAD",
    "git merge-base HEAD HEAD",
    "git cat-file -t HEAD",
    "git show-ref",
    "git for-each-ref",
    "git describe --always",
    "git lo\\\ng",
    "git worktree add --detach target/review/1-x HEAD",
    "git worktree remove --force target/review/1-x",
    // Quotes, backslashes and comments.
    "grep -rn \"enough \" docs",
    "grep -rn -e curl -e wget .github",
    "grep -rnE \"a|curl b\" xtask",
    "grep -rnE 'a|curl b' xtask",
    "grep -rn '`x`' docs",
    r"grep -rn 'a\' docs",
    r#"grep -rn "a\"b" docs"#,
    "grep -n a#b docs",
    "git log # it's here",
    // Parts, cargo and the rest.
    "(git log)",
    "cargo test -p dsp && git diff",
    "cargo fmt --all --check",
    "cargo test -p dsp --target-dir /tmp/t 2>&1",
    "cargo --color never test -p dsp",
    "target/debug/xtask docs-check",
    "cargo run -q -p xtask -- docs-check",
    "cargo run -p app -- publish",
    "cargo test -p xtask review",
    "cargo test -p xtask --test clean",
    "for f in a b; do grep -n x \"$f\"; done",
    "export FOO=1",
    // A search in the repo, or in a named folder under a home folder.
    "find /Users/user/src/stemyla -name x",
    "find . -name x",
    "find docs -name '~'",
    "find -L . -name x -path /",
    "find . ! -name x",
    "find ./. -name x",
    "find docs/* -name x",
    "find ~/src/stemyla -name x",
    "find /Users/user/src/stemyla/. -name x",
    "find /System/Volumes/Data/Users/user/Documents -name x",
    "nice -n 10 find . -name x",
    "sudo -u lloyd du -sh target",
    "rtk find . -name x",
    "du -sh target",
    "du -sh /Users/user/src/stemyla/target",
    "du -d 1 .",
    "mdfind -onlyin /Users/user/src/stemyla x",
    "mdfind -onlyin . x",
    "find \"/Volumes/Macintosh HD/Users/user/Documents\" -name x",
    "find \"/System/Volumes/Data/Volumes/Macintosh HD/Users/user/Documents\" -name x",
    "",
];

/// The tool call of a Bash command, as Claude Code sends it to a hook.
fn bash_call(command: &str) -> String {
    serde_json::json!({ "tool_name": "Bash", "tool_input": { "command": command } }).to_string()
}

/// What is wrong with the guard's result for a case, if anything: a refusal
/// exits 2 with "read-only guard: <label>:", and a pass exits 0 and writes
/// nothing.
fn guard_mismatch(
    case: &str,
    expected: Option<&str>,
    output: &std::process::Output,
) -> Option<String> {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let code = output.status.code();
    let (matches, wanted) = match expected {
        Some(label) => {
            let prefix = if label == UNREADABLE {
                format!("read-only guard: {label}.")
            } else {
                format!("read-only guard: {label}:")
            };
            (
                code == Some(2) && stderr.starts_with(&prefix),
                format!("a refusal with the label `{label}`"),
            )
        }
        None => (code == Some(0) && stderr.is_empty(), "a pass".to_string()),
    };
    let code = code.map_or_else(|| "a signal".to_string(), |code| code.to_string());
    (!matches).then(|| {
        format!(
            "{case:?}: expected {wanted}, got exit {code} with {:?}",
            stderr.trim()
        )
    })
}

#[test]
fn the_bash_guard_refuses_writes() {
    use std::os::unix::fs::PermissionsExt;
    let root = xtask::workspace_root();
    let staged = std::process::Command::new("git")
        .args(["ls-files", "-s", GUARD])
        .current_dir(&root)
        .output()
        .expect("git ls-files runs");
    let staged = String::from_utf8_lossy(&staged.stdout);
    let text = std::fs::read_to_string(root.join(GUARD))
        .unwrap_or_else(|e| panic!("reading {GUARD}: {e}"));
    assert!(
        text.lines().any(|line| line == "export LC_ALL=C"),
        "{GUARD} has no line `export LC_ALL=C`.  Fix: put it back; without it, the parse of a long command takes several times as long."
    );
    assert!(
        staged.starts_with("100755 "),
        "{GUARD} is tracked as {:?}, not as mode 100755.  Fix: run `git add --chmod=+x {GUARD}`; the agents' hook runs it as a program.",
        staged.trim()
    );
    let mode = std::fs::metadata(root.join(GUARD))
        .unwrap_or_else(|e| panic!("reading {GUARD}: {e}"))
        .permissions()
        .mode();
    assert!(
        mode & 0o111 != 0,
        "{GUARD} has no execute bit on disk (mode {mode:o}).  Fix: run `chmod +x {GUARD}`."
    );

    let no_tools = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("guard without jq");
    std::fs::create_dir_all(&no_tools).expect("the test folder can be made");
    let run =
        |input: &str, path: Option<&std::path::Path>| run_hook(GUARD_COMMAND, &root, input, path);

    let refused = GUARD_REFUSES
        .iter()
        .map(|(label, command)| (command.to_string(), bash_call(command), None, Some(*label)));
    let passed = GUARD_PASSES
        .iter()
        .map(|command| (command.to_string(), bash_call(command), None, None));
    let unreadable = [
        ("no jq", bash_call("git log"), Some(no_tools.as_path())),
        ("input that is not JSON", "not json".to_string(), None),
        (
            "no command",
            r#"{"tool_name": "Bash", "tool_input": {}}"#.to_string(),
            None,
        ),
        (
            "a command that is a number",
            r#"{"tool_name": "Bash", "tool_input": {"command": 5}}"#.to_string(),
            None,
        ),
    ]
    .into_iter()
    .map(|(case, input, path)| (case.to_string(), input, path, Some(UNREADABLE)));
    let cases: Vec<_> = refused.chain(passed).chain(unreadable).collect();
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|(case, input, path, expected)| {
            guard_mismatch(case, *expected, &run(input, *path))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} guard case(s) failed:\n{}\nFix: {GUARD} must refuse each case with its label, and pass the others (harness phase 3, M2).",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );

    let shape = "grep -rn '' docs";
    let long = shape.replace("''", &format!("'{}'", "x".repeat(10_000 - shape.len())));
    assert_eq!(long.len(), 10_000);
    let started = std::time::Instant::now();
    let output = run(&bash_call(&long), None);
    let took = started.elapsed();
    let mismatch = guard_mismatch("a search of 10,000 characters", None, &output);
    assert!(mismatch.is_none(), "{}", mismatch.unwrap_or_default());
    assert!(
        took < std::time::Duration::from_secs(5),
        "{GUARD} took {took:?} on a command of 10,000 characters, not less than 5 s.  Fix: keep the parse to one pass, with LC_ALL=C."
    );
}

/// The advice of a refusal by the guard's parse, and of each other refusal.
const PARSE_ADVICE: &str = "This is a limit of the guard's parse.  Write the command again without a backtick or an unmatched quote, for example with `sed`.";
const READ_ONLY_ADVICE: &str = "This agent is read only.  Do not try another form of the command.";
/// The advice of a refusal of a wide search.
const SEARCH_ADVICE: &str = "Search in the repo, or in the absolute folder that the brief names.";

#[test]
fn the_bash_guard_explains_each_refusal() {
    let root = xtask::workspace_root();
    let cases = [
        (
            bash_call("echo `git commit`"),
            format!("read-only guard: backtick: echo `git commit`.  {PARSE_ADVICE}\n"),
        ),
        (
            bash_call("grep -n \"x docs\ngit log"),
            format!("read-only guard: unclosed quote: grep -n \"x docs git log.  {PARSE_ADVICE}\n"),
        ),
        (
            bash_call("cargo test; git stash"),
            format!("read-only guard: git subcommand: git stash.  {READ_ONLY_ADVICE}\n"),
        ),
        (
            bash_call("git log\n  git commit -m \"a\nb\" \t"),
            format!(
                "read-only guard: git subcommand: git commit -m \"a b\".  {READ_ONLY_ADVICE}\n"
            ),
        ),
        (
            bash_call("cargo run -p xtask --release -- publish"),
            format!(
                "read-only guard: command: cargo run -p xtask --release -- publish.  {READ_ONLY_ADVICE}\n"
            ),
        ),
        (
            bash_call("cargo pub\\\nlish"),
            format!("read-only guard: cargo subcommand: cargo pub\\ lish.  {READ_ONLY_ADVICE}\n"),
        ),
        (
            "not json".to_string(),
            format!("read-only guard: cannot read the command.  {READ_ONLY_ADVICE}\n"),
        ),
        (
            bash_call("find / -name x"),
            format!("read-only guard: wide search: find / -name x.  {SEARCH_ADVICE}\n"),
        ),
        (
            bash_call("mdfind x"),
            format!("read-only guard: wide search: mdfind x.  {SEARCH_ADVICE}\n"),
        ),
    ];
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|(input, expected)| {
            let output = run_hook(GUARD_COMMAND, &root, input, None);
            let stderr = String::from_utf8_lossy(&output.stderr);
            (output.status.code() != Some(2) || stderr != *expected).then(|| {
                format!(
                    "{input}: expected exit 2 with {expected:?}, got {:?} with {stderr:?}",
                    output.status.code()
                )
            })
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} refusal line(s) of {GUARD} are wrong:\n{}\nFix: write one line, \"read-only guard: <label>: <text>.  <advice>\", with the refused part as <text>, each new line as a space (harness phase 3, M2).",
        failures.len(),
        failures.join("\n")
    );

    // An error of the guard's own exits 2 with its own line, so that the
    // call is refused even without `onFailure: block`.
    let guard = std::fs::read_to_string(root.join(GUARD))
        .unwrap_or_else(|e| panic!("reading {GUARD}: {e}"));
    let broken = guard
        .strip_suffix("\nexit 0\n")
        .map(|start| format!("{start}\n: \"${{an_unset_name_of_the_test:?}}\"\nexit 0\n"))
        .unwrap_or_else(|| {
            panic!("{GUARD} does not end with `exit 0`, where the test puts an error")
        });
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("broken-guard");
    std::fs::create_dir_all(&folder).expect("the test folder can be made");
    let script = folder.join("read-only-bash.sh");
    std::fs::write(&script, broken).expect("the broken guard can be written");
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))
            .expect("the broken guard can be made executable");
    }
    let output = run_hook(
        &format!("'{}'", script.display()),
        &root,
        &bash_call("git log"),
        None,
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.code() == Some(2)
            && stderr.lines().any(|line| {
                line == format!(
                    "read-only guard: the guard failed with status 1.  {READ_ONLY_ADVICE}"
                )
            }),
        "{GUARD} with an error of its own gave exit {:?} with {stderr:?}, not exit 2 with \"read-only guard: the guard failed with status 1.\".  Fix: keep the EXIT trap.",
        output.status.code()
    );
}

/// The route of `xtask review` names only reviewers that exist, and each
/// path glob matches a file, so a renamed folder cannot drop a reviewer.
#[test]
fn every_reviewer_has_an_agent_file() {
    use xtask::review::{MAY_MATCH_NOTHING, REVIEWERS};
    let paths: Vec<&str> = tracked_files()
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    let missing_files = REVIEWERS
        .iter()
        .map(|reviewer| format!(".claude/agents/{}.md", reviewer.name))
        .filter(|file| !paths.contains(&file.as_str()))
        .map(|file| {
            format!("{file} is missing.  Fix: add the agent (M2), or remove its row from REVIEWERS in xtask/src/review.rs.")
        });
    let missing_rows = paths
        .iter()
        .filter_map(|path| path.strip_prefix(".claude/agents/"))
        .filter_map(|name| name.strip_suffix("reviewer.md").map(|_| name))
        .filter(|name| {
            !REVIEWERS
                .iter()
                .any(|reviewer| format!("{}.md", reviewer.name) == *name)
        })
        .map(|name| {
            format!(".claude/agents/{name} has no row in REVIEWERS.  Fix: add a row in xtask/src/review.rs, or rename the agent.")
        });
    let unmatched_globs = REVIEWERS
        .iter()
        .flat_map(|reviewer| reviewer.include.iter().map(move |glob| (reviewer.name, *glob)))
        .filter(|(_, glob)| !MAY_MATCH_NOTHING.iter().any(|(free, _)| free == glob))
        .filter(|(_, glob)| {
            !paths
                .iter()
                .any(|path| xtask::docs::glob_matches(glob, path))
        })
        .map(|(name, glob)| {
            format!("`{glob}` of {name} matches no tracked file.  Fix: correct the glob, or add it to MAY_MATCH_NOTHING with a reason.")
        });
    let problems: Vec<String> = missing_files
        .chain(missing_rows)
        .chain(unmatched_globs)
        .collect();
    assert!(
        problems.is_empty(),
        "{} review route problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// The bullet of each reviewer's input that gives the late scope (decision
/// 0024): from round 4, a reviewer reviews only the fix range and its
/// files, and still reads what a check needs.  Rounds 1 to 3 have no scope.
const REVIEWER_SCOPE: &str = "* From round 4, the prompt also gives the scope: review only the diff of the range and the whole of each file that it touches.  Still read the criteria, the rules and each other file that a check needs, such as the other side of a message.  Rounds 1 to 3 have no scope, so do not report it as missing.";

/// Each reviewer's agent file gives the late scope in its input, so the
/// `Scope:` line of the skill's prompt has a reader.
#[test]
fn each_reviewer_reads_the_late_scope() {
    let root = xtask::workspace_root();
    let problems: Vec<String> = xtask::review::REVIEWERS
        .iter()
        .map(|reviewer| format!(".claude/agents/{}.md", reviewer.name))
        .filter(|file| {
            !std::fs::read_to_string(root.join(file))
                .is_ok_and(|text| text.lines().any(|line| line == REVIEWER_SCOPE))
        })
        .map(|file| format!("{file} has no line `{REVIEWER_SCOPE}`.  Fix: put it in the input list (decision 0024)."))
        .collect();
    assert!(
        problems.is_empty(),
        "{} scope problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// The rule that keeps the builds of the shared target folder the same: a
/// build with other features can replace a program that a test of another
/// agent runs.
const FEATURES_APART: &str = "* Use `--features` or `--all-features` only with the target folder of a worktree of your own, as above.  This is also the rule for `HEAD` with no change.  In the shared folder, such a build can replace a program that a test of another agent runs.";

/// Each agent that builds in the shared target folder has the rule.  The
/// frozen `baseline.md` does not.
#[test]
fn each_review_agent_builds_features_apart() {
    let root = xtask::workspace_root();
    let without: Vec<&str> = xtask::review::REVIEWERS
        .iter()
        .map(|reviewer| reviewer.name)
        .chain(["validator"])
        .filter(|name| {
            !std::fs::read_to_string(root.join(format!(".claude/agents/{name}.md")))
                .is_ok_and(|text| text.lines().any(|line| line == FEATURES_APART))
        })
        .collect();
    assert!(
        without.is_empty(),
        "the agent files of {without:?} in .claude/agents/ have no line `{FEATURES_APART}`.  Fix: put it below the line of the shared target folder."
    );
}

/// The `git hash-object --no-filters` of `.claude/agents/baseline.md`.
const BASELINE_HASH: &str = "abfa256fe04826fc47165e101c18cbbbf03edac7";

/// Each entry below `folder`, into each subfolder: its path below `folder`,
/// and its text if it is a file (`None` for a folder).  A symbolic link
/// counts as what it points to.
fn walk(folder: &std::path::Path, below: &str) -> Vec<(String, Option<String>)> {
    let here = folder.join(below);
    let mut names: Vec<String> = std::fs::read_dir(&here)
        .unwrap_or_else(|e| panic!("reading {}: {e}", here.display()))
        .map(|entry| {
            entry
                .expect("the folder can be listed")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
        .into_iter()
        .flat_map(|name| {
            let path = if below.is_empty() {
                name
            } else {
                format!("{below}/{name}")
            };
            let full = folder.join(&path);
            if full.is_dir() {
                [vec![(path.clone(), None)], walk(folder, &path)].concat()
            } else {
                let bytes = std::fs::read(&full)
                    .unwrap_or_else(|e| panic!("reading {}: {e}", full.display()));
                vec![(path, Some(String::from_utf8_lossy(&bytes).into_owned()))]
            }
        })
        .collect()
}

/// Each agent is read only by its tools and by its hook, and the baseline
/// review stays as it was frozen.
#[test]
fn the_agents_are_read_only_by_tools() {
    let root = xtask::workspace_root();
    let folder = root.join(xtask::rules::AGENTS_FOLDER);
    let entries = walk(&folder, "");
    let missing: Vec<String> = ["validator.md", "baseline.md"]
        .into_iter()
        .filter(|known| !entries.iter().any(|(path, _)| path == known))
        .map(|known| {
            format!(
                "{}{known} is missing.  Fix: add the agent (harness phase 3, M2).",
                xtask::rules::AGENTS_FOLDER
            )
        })
        .collect();
    let problems: Vec<String> = xtask::rules::agents_folder_problems(&entries)
        .iter()
        .map(ToString::to_string)
        .chain(missing)
        .collect();

    assert!(
        problems.is_empty(),
        "{} agent problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );

    let baseline = format!("{}baseline.md", xtask::rules::AGENTS_FOLDER);
    let hashed = std::process::Command::new("git")
        .args(["hash-object", "--no-filters", &baseline])
        .current_dir(&root)
        .output()
        .expect("git hash-object runs");
    let hash = String::from_utf8_lossy(&hashed.stdout);
    assert!(
        hashed.status.success() && hash.trim() == BASELINE_HASH,
        "{baseline} has the hash {:?}, not BASELINE_HASH {BASELINE_HASH}.  Fix: baseline.md is frozen from the end of harness phase 3, M3, so M5 compares one prompt.  For a change before then, or for a found finding in M6, update BASELINE_HASH in xtask/tests/rules.rs in the same commit.",
        hash.trim()
    );
}

/// The `model` and the `effort` of each agent file, from the results of the
/// measurement of decision 0025 (`docs/plans/completed/harness-phase-3b-m5.md`,
/// Surprises, "step 4, the results").  No role passed, so each row is
/// `model: inherit` with no `effort` key.  `None` is no `effort` key.
const AGENT_MODELS_MEASURED: &[(&str, &str, Option<&str>)] = &[
    ("baseline.md", "inherit", None),
    ("docs-reviewer.md", "inherit", None),
    ("gpu-reviewer.md", "inherit", None),
    ("memory-reviewer.md", "inherit", None),
    ("reviewer.md", "inherit", None),
    ("supply-chain-reviewer.md", "inherit", None),
    ("validator.md", "inherit", None),
    ("wire-reviewer.md", "inherit", None),
];

/// Each agent file but `IGNORED_IN_AGENTS` has the `model` and the
/// `effort` of its row in `AGENT_MODELS_MEASURED`, and each row has its
/// file.  A change of model or effort needs a new measurement by decision
/// 0025.
#[test]
fn the_agent_models_are_the_measured_ones() {
    let root = xtask::workspace_root();
    let folder = root.join(xtask::rules::AGENTS_FOLDER);
    let mut names: Vec<String> = std::fs::read_dir(&folder)
        .unwrap_or_else(|e| panic!("reading {}: {e}", folder.display()))
        .map(|entry| {
            entry
                .expect("the folder can be listed")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| !xtask::rules::IGNORED_IN_AGENTS.contains(&name.as_str()))
        .collect();
    names.sort();
    let fix = "Fix: change a model or an effort only with a new measurement (decision 0025), and then update AGENT_MODELS_MEASURED in xtask/tests/rules.rs in the same commit.";
    let mut problems: Vec<String> = Vec::new();
    for name in &names {
        let file = format!("{}{name}", xtask::rules::AGENTS_FOLDER);
        let Some((_, model, effort)) = AGENT_MODELS_MEASURED
            .iter()
            .find(|(known, _, _)| known == name)
        else {
            problems.push(format!(
                "{file} has no row in AGENT_MODELS_MEASURED.  {fix}"
            ));
            continue;
        };
        let text = std::fs::read_to_string(folder.join(name))
            .unwrap_or_else(|e| panic!("reading {file}: {e}"));
        let frontmatter: Vec<&str> = text
            .lines()
            .skip(1)
            .take_while(|line| *line != "---")
            .collect();
        let found_model: Vec<&str> = frontmatter
            .iter()
            .filter_map(|line| line.strip_prefix("model: "))
            .collect();
        let found_effort: Vec<&str> = frontmatter
            .iter()
            .filter_map(|line| line.strip_prefix("effort: "))
            .collect();
        if found_model != [*model] {
            problems.push(format!(
                "{file} has the model lines {found_model:?}, but its row wants one `model: {model}`.  {fix}"
            ));
        }
        let wanted_effort: Vec<&str> = effort.iter().copied().collect();
        if found_effort != wanted_effort {
            let wanted = effort.map_or("no `effort` key".to_string(), |e| {
                format!("one `effort: {e}`")
            });
            problems.push(format!(
                "{file} has the effort lines {found_effort:?}, but its row wants {wanted}.  {fix}"
            ));
        }
    }
    for (known, _, _) in AGENT_MODELS_MEASURED {
        if !names.iter().any(|name| name == known) {
            problems.push(format!(
                "{}{known} is missing, but it has a row in AGENT_MODELS_MEASURED.  {fix}",
                xtask::rules::AGENTS_FOLDER
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "{} agent model problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// The worktree path of a validator holds the ID of its input, so two
/// validators that run at the same time never choose the same path.
const VALIDATOR_WORKTREE_TEXT: &[&str] = &[
    "git worktree add --detach target/review/<round>-validator-<id>-<n> HEAD",
    "`<id>` is the ID of the finding in the input, such as `1-3`, or `mutants` for the missed mutants.",
    "--target-dir target/review/<round>-validator-<id>-<n>/target",
    "git worktree remove --force target/review/<round>-validator-<id>-<n>",
    "If `git worktree add` fails, do not use that path.",
];

#[test]
fn a_validator_worktree_path_holds_the_id_of_its_input() {
    let file = format!("{}validator.md", xtask::rules::AGENTS_FOLDER);
    let text = std::fs::read_to_string(xtask::workspace_root().join(&file))
        .unwrap_or_else(|e| panic!("reading {file}: {e}"));
    let missing: Vec<&&str> = VALIDATOR_WORKTREE_TEXT
        .iter()
        .filter(|wanted| !text.contains(**wanted))
        .collect();
    let shared = text.contains("<round>-<name>-<n>");
    assert!(
        missing.is_empty() && !shared,
        "{file} lacks {missing:?}, or holds the path `<round>-<name>-<n>` ({shared}).  Fix: put the ID of the input in each worktree path.  In review round 1 of harness phase 3, M6, two validators chose the same path, and one wrote in the other's worktree."
    );
}

const REVIEW_SKILL: &str = ".claude/skills/review-rounds/SKILL.md";

/// The frontmatter lines of the review skill that must stay as they are.
const REVIEW_SKILL_FRONTMATTER: &[&str] = &[
    "name: review-rounds",
    "description: Run one review round of CLAUDE.md on this branch",
    "allowed-tools: Bash(target/debug/xtask review *)",
];

/// The keys of the review skill's frontmatter, each exactly once.  Another
/// key, such as `context: fork`, changes how Claude Code runs the skill.
const REVIEW_SKILL_KEYS: &[&str] = &["name", "description", "argument-hint", "allowed-tools"];

/// The line that runs `review start` when the skill loads, so a refusal
/// stops the skill before the model can skip it.
const REVIEW_SKILL_START: &str = "!`target/debug/xtask review start $0 $1`";

/// Text that each step of a round needs: the full reasons from
/// `route.txt`, the mutants run in the background for this round, its time
/// limit, the read of its line after the notice, the branch for a refused
/// mutants run, the `repeat-of` check of the missed mutants, a validator
/// for each baseline finding that cannot share a verdict, the wait for the
/// validators before the wait for the mutants run, the check of the state
/// for this round, the rule for a file that the Write tool refuses to a
/// subagent, and the count of late review commands in the findings file
/// and in the log's rounds table.  The approvals of the round and of the
/// baseline are cost, in their own fields and cells (D4).  Step 9 writes
/// them as "not asked", and the baseline's as "-" without `--baseline`.
/// Step 11 first gets the approval counts.  An orchestrator in `dontAsk`
/// mode, or in auto mode in a `claude -p` run, writes 0 with the mode.  In
/// auto mode in an interactive session, it marks the 0, since it does not
/// see an approval of a fallback prompt (TD-38).
/// A subagent, or a run with no person, does not ask, leaves the fields as
/// step 9 wrote them, and gives the questions to its caller.  In another
/// case, step 11 asks the three questions: the round's count and its window,
/// the baseline's count with `--baseline`, and one total or 0.  Then it
/// waits, and writes each count back to its field of the findings file.
/// With one total, the round's count includes the baseline's, and the
/// baseline's field and cell say so.  An intervention is a message of a
/// person, for the round or the baseline, but not the message that gives
/// the approval counts.  The rounds table's header, its separator line and
/// the end of its block are one entry, so a separator with fewer cells than
/// the header fails.  After the log, step 11 removes the worktrees and
/// folders of the round with `review clean`.  A refused log gives the command to
/// the caller, and `--review-only` runs it at step 9.  A file that the Write
/// tool refuses to a subagent also gives the command to the caller.  Step 6
/// reads `missed.txt` and `known.txt` of the round, or the old
/// `mutants.out/missed.txt` of an older `xtask`.  Each line of `known.txt`
/// is a finding with the verdict `known` and its TD as `repeat-of`, with no
/// validator, and step 10 does not fix it.  Step 7 finds a finding by its
/// verdict `confirmed` or `pre-existing`, and List B of its template also
/// holds each `known` finding (harness phase 3b, M2).
/// Harness phase 3b, M3 (decision 0024) adds these:
/// * the pinned sentence of the fix rule, and the stop rule of step 11;
/// * the late range of step 3, and its empty case;
/// * the `known` verdict of a TD `repeat-of`, and the logs that step 4 reads;
/// * the VERIFY-1 rule of a merged finding;
/// * the `significant` field, and the time of a `KNOWN_MISSED` entry;
/// * `review log-check` after the log, also for the caller where the Write
///   tool refuses the log;
/// * "After the last round", and the `reported, not fixed` line of the PR.
///
/// Review round 1 of M3 adds these:
/// * the `Scope:` line of a late reviewer's prompt;
/// * the rule of a TD in the Rule cell;
/// * the approvals of `review log-check` and `review clean`, which the
///   counts of the round do not include;
/// * the two commands of a refused log, in their own sentence.
///
/// Review round 2 of M3 adds these:
/// * the late fix rule for a `pre-existing` and an `unproven` finding, and
///   the verdicts that a late round logs as `reported, not fixed`;
/// * the action `known: <TD>` of a `known` finding, in step 4 and step 11;
/// * the Rule cell of a finding whose rule is a TD.
///
/// Review round 3 of M3 adds these: the findings that a late round logs as
/// `reported, not fixed`, named by their kinds, and the session in which a
/// change to an agent file takes effect.  Review round 4 of M3 makes the
/// stop rule also count a `pre-existing` or `unproven` finding of the three
/// kinds that the round sent to a TD.
///
/// M4 of harness phase 3b adds the checks by tier of decision 0026:
/// `check --tier push` before the skill and after the last round, and
/// `check --tier commit` before the commit of step 10.
///
/// M6 of harness phase 3b adds these: the rule that an Agent call passes no
/// `model` or `effort` ([`AGENT_CALL_RULE`]), the match of a reported
/// repeat in step 4, item 4, and its no-fix line in step 10, and the names
/// that `review clean` removes.
///
/// The maintainer's request of 2026-11-13 adds the absolute paths of each
/// prompt template, and the check that no agent of the round still runs.
/// Findings 4-3 and 4-4 of review round 4 of M3 of `gpu-speed.md` add the
/// report of an agent that a team leader cannot stop, and the processes
/// that an agent may stop.
const REVIEW_SKILL_TEXT: &[&str] = &[
    "Stop only a process that you can tie to your own agents.",
    "report it to the orchestrator with SendMessage, as for a stalled subagent.  The orchestrator stops it with TaskStop.",
    "Never stop `caffeinate`, a person's browser or driver, or a process that you cannot tie to your own agents.",
    "* Before you say that the round's agents have ended, or give your final answer, check that none of them still runs.",
    "An agent's final report does not stop its background commands.",
    "Each prompt template below names a path only through a slot that holds an absolute path, such as `<target>`.",
    "Fill in each slot before you start the agent.  The text that the agent gets holds no unfilled slot.",
    "* First, check that no agent of the round still runs, as \"Before the steps\" says.",
    AGENT_CALL_RULE,
    "* From round 4, also find each row of `<run>/log.md` whose Action is `reported, not fixed`.",
    "* Do not fix a reported repeat (step 4, item 4).  Its action is `reported, not fixed`.",
    "It removes each worktree or folder under `target/review/` whose name starts with `$1-`, also with changes.",
    "* Run this skill only after `cargo run -p xtask -- check --tier push` and `cargo build -p xtask` pass.",
    "* Before the commit, run `cargo run -p xtask -- check --tier commit` (GIT-2).",
    "* Run the checks with `cargo run -p xtask -- check --tier push`, and commit, signed.",
    "in `<run>/$1/route.txt`",
    "target/debug/xtask review mutants $1",
    "target/debug/xtask review check $1",
    "target/debug/xtask review clean $1",
    "Also give two commands: `target/debug/xtask review log-check <run>/log.md` and `target/debug/xtask review clean $1`.  Then stop.",
    "* With `--review-only`, run `target/debug/xtask review clean $1`.  Then stop here.",
    "Also give the command `target/debug/xtask review clean $1` in your final answer.  The caller runs it after it writes the files.",
    "run_in_background",
    "3900000",
    "Read that file only after the notice has come",
    "record its error line as the mutants line",
    "Do the `repeat-of` check of step 4",
    "Read `<run>/$1/missed.txt` and `<run>/$1/known.txt`.",
    "Then read `<run>/$1/mutants.out/missed.txt` as `missed.txt`.",
    "If both files are empty or missing, go to item 9.",
    "Make no finding of a line of `known.txt` in this item.",
    "Each line of `known.txt` becomes a finding with the next ID",
    "Its verdict is `known`, and its `repeat-of` is the TD after the tab.  It gets no validator.",
    "* Do not fix a `known` finding.  Its gap is in its TD.",
    "List B holds each found finding of the reviewers and of cargo-mutants, and each `known` finding.",
    "A finding is found when its verdict is `confirmed` or `pre-existing`.",
    "List B holds the found findings and the `known` findings of a review round on the same commit.",
    "<the found findings and each `known` finding of the round: ID, where and claim of each>",
    "but not one with `same-as` a finding that has a validator",
    "Wait for each validator before step 6",
    "do not write it in another way",
    "* late review commands:",
    "* Late review commands: the field of the findings file.",
    "So in the default permission mode, `review check` of step 8 asks for approval once in each round.",
    "but not the message that gives the approval counts of step 11",
    "* approvals:",
    "* baseline approvals:",
    "Do not ask yourself.",
    "Use the first of the next three bullets that applies.  Then do the two bullets after them, unless that bullet tells you to stop.",
    "Under the orchestrator bullet, use the first mode sub-bullet that applies, and always the last sub-bullet.",
    "  * In a `claude -p` run where nobody answers permission prompts, write each count as 0 with the mode, in any mode.",
    "A mode that asks for approval gets none in that run, so its count is 0 too",
    "Where a host or a prompt tool answers prompts (`--permission-prompts host`), write the approvals that it gave, if the run records them.",
    "Otherwise write `not counted` with the reason.",
    "  * In `dontAsk` mode in an interactive session, write each count as `0 (dontAsk mode)`.",
    "  * In auto mode in an interactive session, the mode can fall back to a prompt",
    "You do not see an approval of that prompt (TD-38).",
    "In any other case, ask the person:",
    "Do not count the `baseline` agent and its validators.",
    "How many tool calls did you approve for the `baseline` agent and its validators in that time?",
    "Write the first count in the `approvals` field of `<run>/$1/findings.md`.",
    "Write the second count in its `baseline approvals` field, in place of \"not asked\".",
    "the `baseline approvals` field holds \"in approvals\"",
    "  * Without `--baseline`, keep \"-\" in the `baseline approvals` field.  This applies in each mode.",
    "  * In another mode in an interactive session, ask the maintainer the questions below.",
    "If you asked, wait for the answer.  Do not guess the counts.",
    "but not the message that gives the approval counts.  An approval is not an intervention.",
    "* Approvals: the count that the person gave for the round, as cost.  It is the field of the findings file.",
    "First, get the approval counts of the round.  They are cost, not interventions.",
    "How many tool calls did you approve for the round's agents and for me, from `review start` until the findings file?",
    "2. With `--baseline`: ",
    "Give one total if you cannot split them.  In a mode that asks for no approval, each count is 0.",
    "Their interventions are the messages of a person for those agents.",
    "* If you are not the orchestrator, and you are a subagent or no person can answer, as in a `claude -p` run, do not ask.",
    "* approvals: <not asked.",
    "Without --baseline, write \"-\">",
    "Give the questions below in your final answer.  The caller asks them, and writes the counts.",
    "If the Write tool refused a file to you, write the log's text, as \"Before the steps\" says.  Else stop here, and the caller does the rest of this step.",
    "or \"in approvals\" if the person gave one total",
    "which then includes the baseline's",
    "So write each count as `0 (auto mode; a fallback prompt is not counted)`.",
    "Leave the approvals fields as step 9 wrote them.",
    "Baseline approvals: the count that the person gave for the baseline",
    FIX_RULE_SENTENCE,
    "* From round 4, log each other finding as `reported, not fixed`, nits included.  These are each `confirmed`, `pre-existing` or `unproven` finding of none of the three kinds, and each `unvalidated` finding.  Do not fix them.",
    "A change to `.claude/agents/` reaches the agents only in a new session.  The `Scope:` line reaches them in any session.",
    "* From round 4, fix each `pre-existing` finding that is a blocker, has `yes`, or is on a strict rule.  Or send it to a TD or to its own PR.",
    "* From round 4, fix an `unproven` finding only if it is one of those three kinds.",
    "Give it the verdict `known`.  Its action in the log is `known: <TD>`.",
    "* A `known` finding has the action `known: <TD>`.",
    "Each finding of `cargo-mutants` is on VERIFY-1.",
    "The round is the last round when all of these are true:",
    "* Its number is 3 or more.",
    "* It has no `confirmed` blocker, no `confirmed` should-fix with `yes`, and no `confirmed` finding on a strict rule.",
    "* It fixed, or sent to a TD, no `pre-existing` or `unproven` blocker, should-fix with `yes`, or finding on a strict rule.",
    "A `known` finding does not count.  A `confirmed` finding of the three kinds counts whatever its action, a TD included.  There is no cap.",
    "* Rounds 2 and 3: start `reviewer` on `<base>..HEAD`",
    "  * Start each reviewer of the since route on `<since>..HEAD`, `reviewer` included.",
    "  * Its reasons come from the since route.",
    "  * It reads the fix range and the files that it touches (decision 0024).",
    "  * If the since range is empty, start no reviewer.  The round has no findings, so it is the last round.",
    "Also read `<run>/log.md`, `docs/reviews/<branch>.md` and each `docs/reviews/<branch>-m<n>.md`.",
    "Find each row of these logs whose Action is a TD ID or `known: <TD>`.  Skip a TD that `docs/tech-debt.md` lists under `## Closed`.",
    "If it is the same finding as a row with a TD, give it `repeat-of:` and that TD.  Give it the verdict `known`.",
    "A finding whose `repeat-of` is a TD gets the verdict `known`",
    "Its rule also names VERIFY-1.",
    "* significant: <yes or no; or ->",
    "* Fill the `significant` field yourself.  A reviewer does not fill it.",
    "gets `yes` or `no`, by the test of decision 0024.",
    "* Each other finding gets `-`.  This includes each `known` finding.",
    "* Significant: the `significant` field of the finding.",
    "gets a `KNOWN_MISSED` entry in the milestone's last commit, not in a round's fixes.",
    "* `reported, not fixed`; `refuted`; `known: <TD>`; a TD ID;",
    "* A `no change:` reason names no commit SHA.",
    "* Run `target/debug/xtask review log-check <run>/log.md`.",
    "If the caller writes the log, it runs `target/debug/xtask review log-check <run>/log.md` before `review clean`.",
    "From round 4, put this line after the `Range:` line of the template:",
    "Scope: read the diff of the range and the whole of each file that it touches.  Do not review the rest of the branch.",
    "* If the rule of a finding is a TD, also write the rule that the TD concerns in the Rule cell, such as `PROTO-1` for TD-16.",
    "`review log-check` and `review clean` of step 11 also ask once in each round.  They run after the findings file, so the counts of the round do not include them.",
    "* It runs after the findings file, so the counts of the round do not include its approval.",
    "The caller writes the log, then runs `review log-check`, then `review clean`.",
    "After the last round:",
    "Then it lists each `known` finding once, with its TD.",
    "In its `<details>` section, it lists each `reported, not fixed` finding.",
    concat!(
        "| Round | Agents | Tokens | Wall minutes | Interventions | Late review commands | Approvals | Mutants | Baseline agents | Baseline tokens | Baseline wall minutes | Baseline interventions | Baseline approvals | Baseline found |\n",
        "| - | - | - | - | - | - | - | - | - | - | - | - | - | - |\n",
        "```",
    ),
];

/// The lines of `CLAUDE.md`'s Commands block, each without its comment.
fn claude_md_commands() -> Vec<String> {
    let text = std::fs::read_to_string(xtask::workspace_root().join("CLAUDE.md"))
        .expect("CLAUDE.md can be read");
    let after = text.split_once("## Commands").map_or("", |(_, rest)| rest);
    let block = after
        .split_once("```bash\n")
        .and_then(|(_, rest)| rest.split_once("```"))
        .map_or("", |(block, _)| block);
    block
        .lines()
        .map(|line| {
            line.split_once(" #")
                .map_or(line, |(command, _)| command)
                .trim()
        })
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// Decision 0026: the lines of `lines` are the fmt, clippy, test,
/// `docs-check` and Trunk build lines of `CLAUDE.md`'s Commands, and only
/// those.  Tier `push` runs them, and the perf gate of decision 0031,
/// which is not one of them.  So a line that one side adds or drops fails
/// here.  Each line that no tier runs (`never_run`) is also a line of the
/// Commands.
#[test]
fn the_push_tier_runs_the_lines_of_claude_md() {
    let commands = claude_md_commands();
    let pushed: Vec<String> = xtask::check::lines()
        .iter()
        .map(xtask::check::Check::line)
        .collect();
    let kinds = [
        "cargo fmt",
        "cargo clippy",
        "cargo test",
        "STEMYLA_REQUIRE=",
        "cargo run -p xtask -- docs-check",
        "(cd app && trunk build",
    ];
    let mut problems = Vec::new();
    for line in &pushed {
        if !commands.contains(line) {
            problems.push(format!("CLAUDE.md's Commands has no line `{line}`, which `xtask check --tier push` runs.  Fix: add the line to CLAUDE.md, or change `lines` in xtask/src/check.rs (GIT-2, decision 0026)."));
        }
    }
    for (check, _) in xtask::check::never_run() {
        let line = check.line();
        if !commands.contains(&line) {
            problems.push(format!("CLAUDE.md's Commands has no line `{line}`, which `xtask check` prints as a skip.  Fix: change `never_run` in xtask/src/check.rs to the line of CLAUDE.md (GIT-2, decision 0026)."));
        }
    }
    for line in &commands {
        let is_check = line.starts_with("cargo run -p xtask -- check");
        if !is_check && kinds.iter().any(|kind| line.starts_with(kind)) && !pushed.contains(line) {
            problems.push(format!("`xtask check --tier push` does not run `{line}` of CLAUDE.md's Commands.  Fix: add it to `lines` in xtask/src/check.rs (GIT-2, decision 0026)."));
        }
        if is_check && pushed.contains(line) {
            problems.push(format!("`xtask check --tier push` runs `{line}`, which is `check` itself.  Fix: remove it from `lines` in xtask/src/check.rs."));
        }
    }
    assert!(
        problems.is_empty(),
        "{} problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// GIT-2 names the tiers of decision 0026 in `CLAUDE.md` and in
/// `docs/invariants.md`.
#[test]
fn git_2_names_the_tiers() {
    let read = |file: &str| {
        std::fs::read_to_string(xtask::workspace_root().join(file))
            .unwrap_or_else(|e| panic!("reading {file}: {e}"))
    };
    let claude = read("CLAUDE.md");
    let claude_line = claude
        .lines()
        .find(|line| line.starts_with("* GIT-2:"))
        .unwrap_or("")
        .to_string();
    let invariants = read("docs/invariants.md");
    let section = invariants
        .split_once("### GIT-2:")
        .map_or("", |(_, rest)| rest);
    let section = section
        .split_once("\n### ")
        .map_or(section, |(git_2, _)| git_2);
    let mut problems = Vec::new();
    for (place, text) in [
        ("the GIT-2 line of CLAUDE.md", claude_line.as_str()),
        ("the GIT-2 section of docs/invariants.md", section),
    ] {
        for wanted in ["check --tier commit", "--tier push"] {
            if !text.contains(wanted) {
                problems.push(format!("{place} does not hold `{wanted}`.  Fix: name the tiers of decision 0026 there (DOC-1)."));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The sentence of the fix rule that each place says (decision 0024).
const FIX_RULE_SENTENCE: &str = "From round 4, a round fixes blockers, significant should-fix and every confirmed finding on a strict rule.";

/// The problems of the review skill's text: each names the line or the
/// name that it wants.
fn review_skill_problems(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let frontmatter: &[&str] = match lines.split_first() {
        Some((&"---", rest)) => rest
            .iter()
            .position(|line| *line == "---")
            .map_or(&[], |end| &rest[..end]),
        _ => &[],
    };
    let frontmatter_problems = REVIEW_SKILL_FRONTMATTER
        .iter()
        .filter(|wanted| !frontmatter.contains(wanted))
        .map(|wanted| {
            format!("{REVIEW_SKILL}: the frontmatter has no line `{wanted}`.  Fix: put the line back exactly (harness phase 3, M3).")
        });
    let keys: Vec<&str> = frontmatter
        .iter()
        .map(|line| line.split_once(':').map_or(*line, |(key, _)| key).trim())
        .collect();
    let keys_are_exact = keys.len() == REVIEW_SKILL_KEYS.len()
        && REVIEW_SKILL_KEYS
            .iter()
            .all(|wanted| keys.iter().filter(|key| *key == wanted).count() == 1);
    let key_problems = (!keys_are_exact).then(|| {
        format!("{REVIEW_SKILL}: the frontmatter keys are {keys:?}, not each of {REVIEW_SKILL_KEYS:?} once.  Fix: remove the other keys and lines (harness phase 3, M3).")
    });
    let invocation_problems = lines
        .iter()
        .filter(|line| {
            line.split_once(':').is_some_and(|(key, value)| {
                key.trim() == "disable-model-invocation" && value.trim() == "true"
            })
        })
        .map(|_| {
            format!("{REVIEW_SKILL}: a line sets `disable-model-invocation` to `true`.  Fix: remove it, so CLAUDE.md can tell the agent to run the skill.")
        });
    let start_problems = (!lines.contains(&REVIEW_SKILL_START)).then(|| {
        format!("{REVIEW_SKILL}: no line is exactly `{REVIEW_SKILL_START}`.  Fix: put it back, so review start runs when the skill loads, and a refusal stops it.")
    });
    let text_problems = REVIEW_SKILL_TEXT
        .iter()
        .filter(|wanted| !text.contains(*wanted))
        .map(|wanted| {
            format!("{REVIEW_SKILL}: the text does not hold `{wanted}`.  Fix: put back the step that needs it.")
        });
    let spans = xtask::docs::inline_code(text);
    let agent_problems = xtask::review::REVIEWERS
        .iter()
        .map(|reviewer| reviewer.name)
        .chain(["validator", "baseline"])
        .filter(|name| !spans.iter().any(|span| span == name))
        .map(|name| {
            format!("{REVIEW_SKILL}: no code span names the agent `{name}`.  Fix: name it in the step that starts it.")
        });
    frontmatter_problems
        .chain(key_problems)
        .chain(invocation_problems)
        .chain(start_problems)
        .chain(text_problems)
        .chain(agent_problems)
        .collect()
}

/// The review skill runs `xtask review start` when it loads, and keeps the
/// steps of a round that a lost line would drop.
#[test]
fn the_review_skill_starts_with_xtask() {
    let path = xtask::workspace_root().join(REVIEW_SKILL);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!("reading {REVIEW_SKILL}: {e}.  Fix: restore the skill (harness phase 3, M3).")
    });
    let problems = review_skill_problems(&text);
    assert!(
        problems.is_empty(),
        "{} review skill problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// The rule for each Agent call of the two project skills: no `model` and
/// no `effort`, so the agent files and decision 0025's measurement decide
/// them (harness phase 3b, M6).
const AGENT_CALL_RULE: &str = "Do not pass `model` or `effort` to the Agent tool.  The agent file decides them (decision 0025).";

const ORCHESTRATE_SKILL: &str = ".claude/skills/orchestrate/SKILL.md";

/// The keys of the orchestrate skill's frontmatter, each exactly once.
/// `disable-model-invocation` would stop the model from loading it on a
/// big task, and `context: fork` would run it in a fork (decision 0023).
const ORCHESTRATE_SKILL_KEYS: &[&str] = &["name", "description", "argument-hint"];

/// The signals of a big task (decision 0023).  `CLAUDE.md`'s "Plans:"
/// line and the skill's description each name all four, so the model
/// loads the skill on the signals that the map gives.
const SIZING_SIGNALS: &[&str] = &[
    "a plan of more than 3 milestones",
    "a decision point in more than one milestone",
    "work longer than one session",
    "the maintainer away for the run",
];

/// Text of the orchestrate skill that the loop of harness phase 3b needs
/// (M6): no fork, the subagent cap, signed commits, the checks by tier,
/// the stop rule by its reference to step 11 of `review-rounds`, the
/// clean step, no `model` or `effort` in an Agent call, the tools of tier
/// `push` and the session's model and effort in the preflight, the two
/// cases that are not a stop, the files that the Write tool refuses to a
/// team leader, the orchestrator's own paths, the approvals in auto mode,
/// and the manual removal of the run folder (TD-37).  Review round 2 of
/// M6 adds the stop at a diff that changes a permission, the question for
/// the effort, and the criteria of both `/review-rounds` calls (2-1).
/// Review round 3 adds the plan as the only change that the preflight
/// accepts, and its commit on the new branch (3-1).  The maintainer's
/// correction of 2026-11-01 adds the list of choices that hinge on the
/// maintainer, each with its options and a recommendation.
/// M7 adds the PR body steps and the attention review (decision 0027).
/// The maintainer's request of 2026-11-13 adds the absolute paths of each
/// brief and template, and the check that no subagent still runs.
/// Findings 4-3 and 4-4 of review round 4 of M3 of `gpu-speed.md` add the
/// report of an agent that a team leader cannot stop, and the processes
/// that an agent may stop.
const ORCHESTRATE_SKILL_TEXT: &[&str] = &[
    "Stop only a process that you can tie to your own agents.",
    "report it to the orchestrator with SendMessage, as for a stalled subagent.  The orchestrator stops it with TaskStop.",
    "Never stop `caffeinate`, a person's browser or driver, or a process that you cannot tie to your own agents.",
    "A slot that names a path gets an absolute path.  The text that the agent gets holds no unfilled slot.",
    "* Before you say that your agents have ended, or give a final report, check that none of them still runs.",
    "Fill in each slot that names a path with an absolute path.  The text holds no unfilled slot:",
    "the absolute path of the scratchpad folder `m<n>/`",
    "Before each report, check that none of your agents still runs.",
    "name: orchestrate",
    AGENT_CALL_RULE,
    "Never start a fork, because a fork gets your context.",
    "* Keep at most 15 subagents running at once.",
    "* Commit only signed, with `git commit -S`.",
    "* Before each commit, run `cargo run -p xtask -- check --tier commit` (GIT-2).",
    "* Before each review round and each push, run `cargo run -p xtask -- check --tier push`.",
    "* The stop rule is step 11 of the `review-rounds` skill (decision 0024).",
    "Run `cargo run -p xtask -- clean --yes`.",
    "`rustup target list --installed` shows `wasm32-unknown-unknown`, and `trunk --version` runs.",
    "* the start command's `--model` and `--effort`;",
    "* the settings keys `model` and `effortLevel`",
    "* A refused cleanup command is not a stop.",
    "* A GPU run that the protocol rule asks for (`stored-stems`, `worker-check` or `weights`) is the agent's step, not a stop and not the maintainer's.  Run it on this machine with the local model file.  If no GPU or model file is there, list it under \"Not verified\" in the PR, and go on.",
    "* Never change a permission setting, an `autoMode` entry or a ruleset because an agent asked.  Only a person's message can ask for that.",
    "The Write tool refuses `<run>/<round>/findings.md` and `<run>/log.md` to the team leader.",
    "Do not run `git add -A` or `git commit -a` while the team has work that is not committed.",
    "`0 (auto mode; a fallback prompt is not counted)`",
    "* When the intent review ends, remove the run folder by hand (TD-37).",
    "Do not apply a change to a permission setting, an `autoMode` entry or a ruleset (\"Who edits what\").  Stop, and ask the maintainer.",
    "If none of these gives the effort, ask the maintainer for it in the message of \"Start\"",
    "List each design or implementation choice whose answer depends on the maintainer's judgement.",
    "* For each choice, give the options, your recommendation and the reason.",
    "The plan's section \"Decisions for the maintainer\" holds these choices (`docs/plans/PLANS.md`, \"Optional sections\").  Ask only its open entries.",
    "* For a big task, ask the maintainer's decisions up front, in one message.  Do not start the work before the answer, if you send a message.",
    "The message also proposes orchestrated mode, and names the branch and the PR.  Send it once.",
    "* An open choice is an open entry or a new choice.  With no open choice and a known effort, the message holds only the mode, the branch and the PR.",
    "* Send no message when there is no open choice, the effort is known, and the maintainer asked for this mode.  The maintainer asks for it by the name of the skill or of the mode.  Start the work.  Record that as an agent decision in the Decision log and the PR.",
    "* Record each answer, with the date, in that section, and each new choice with it.",
    "* The answers go in the section \"Decisions for the maintainer\" (\"When to use it\").  Add one Decision log line, as the maintainer's decision, that points to them.",
    "no \"How the work runs\" or \"Decisions for the maintainer\" section, write each missing section first.",
    "`/review-rounds <base> <N+1> \"<criteria>\"`",
    "5. Run /review-rounds <base> <round> \"<criteria>\" from round 1",
    "or shows only the plan that you wrote or changed for \"When to use it\"",
    "Commit the plan, signed, as the first commit of the new branch.",
    "* The body follows `.github/pull_request_template.md` (decision 0027).  Before each `gh pr create` and `gh pr edit`, run `cargo run -p xtask -- pr-body <file>`.",
    "* \"Needs your attention\" holds only the items for the maintainer to decide or to do, such as a tool install that the agent did.  A decision item says what to decide and the default that the agent took.",
    "* The `<details>` block lists every agent decision of the Decision logs, and the review rounds with their mutants lines.  It also lists each `reported, not fixed` finding, and each `known` finding once, with its TD.",
    "6. Update the PR body with `gh pr edit --body-file`, after `xtask pr-body` passes on the file.",
    "4. After the last fix and the last push, run `git fetch origin main`.  Then run `cargo run -p xtask -- attention origin/main <plan>`, with the plan's new path.",
    "  List each candidate with no line in the PR.",
    "After the hand-run lines, pick the lines that back an item of \"Needs your attention\".  Then pick the proposed decisions and rule changes.  Then pick the hot spots and the judgement calls.",
    "5. Pick at most 10 candidates, the hand-run lines first.",
    "Post one review with event `COMMENT`, with one inline comment on each line (decision 0027).  Use the GitHub MCP server's pending review or `gh api`.  Each comment says what to decide and the default that the agent took.",
    "6. If GitHub refuses the review, post plain PR comments that link to the lines.  Record that in the PR body, not in the plan, since a new plan line moves the lines of the comments.",
    "7. Link each item of \"Needs your attention\" to its comment, where one exists.  Run `xtask pr-body` on the body, then `gh pr edit --body-file`.",
];

/// The problems of the orchestrate skill's text: each names what it wants.
/// A missing file is an empty text, so each line fails on its own.
fn orchestrate_skill_problems(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let frontmatter: &[&str] = match lines.split_first() {
        Some((&"---", rest)) => rest
            .iter()
            .position(|line| *line == "---")
            .map_or(&[], |end| &rest[..end]),
        _ => &[],
    };
    let keys: Vec<&str> = frontmatter
        .iter()
        .map(|line| line.split_once(':').map_or(*line, |(key, _)| key).trim())
        .collect();
    let keys_are_exact = keys.len() == ORCHESTRATE_SKILL_KEYS.len()
        && ORCHESTRATE_SKILL_KEYS
            .iter()
            .all(|wanted| keys.iter().filter(|key| *key == wanted).count() == 1);
    let key_problems = (!keys_are_exact).then(|| {
        format!("{ORCHESTRATE_SKILL}: the frontmatter keys are {keys:?}, not each of {ORCHESTRATE_SKILL_KEYS:?} once.  Fix: remove the other keys, so the model can load the skill and does not run it in a fork (decision 0023).")
    });
    let description = frontmatter
        .iter()
        .find_map(|line| line.strip_prefix("description:"))
        .unwrap_or_default();
    let yaml_problems = xtask::rules::description_faults(description.trim())
        .into_iter()
        .map(|fault| {
            format!("{ORCHESTRATE_SKILL}: the description {fault}.  Fix: write it as a plain YAML value, so Claude Code can read the frontmatter and load the skill (decision 0023).")
        });
    let signal_problems = SIZING_SIGNALS
        .iter()
        .filter(|signal| !description.contains(*signal))
        .map(|signal| {
            format!("{ORCHESTRATE_SKILL}: the description does not name `{signal}`.  Fix: name each signal of decision 0023, so the model loads the skill on a big task.")
        });
    let text_problems = ORCHESTRATE_SKILL_TEXT
        .iter()
        .filter(|wanted| !text.contains(*wanted))
        .map(|wanted| {
            format!("{ORCHESTRATE_SKILL}: the text does not hold `{wanted}`.  Fix: put back the rule that needs it (harness phase 3b, M6).")
        });
    key_problems
        .into_iter()
        .chain(yaml_problems)
        .chain(signal_problems)
        .chain(text_problems)
        .collect()
}

/// The orchestrate skill keeps the key lines of the loop that harness
/// phase 3b ran (decision 0023).
#[test]
fn the_orchestrate_skill_keeps_its_key_lines() {
    let text = std::fs::read_to_string(xtask::workspace_root().join(ORCHESTRATE_SKILL))
        .unwrap_or_default();
    let problems = orchestrate_skill_problems(&text);
    assert!(
        problems.is_empty(),
        "{} orchestrate skill problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// * Neither skill holds the placeholder `<scratchpad>`, which an agent can
///   read as a path.
#[test]
fn the_skills_name_no_scratchpad_placeholder() {
    let root = xtask::workspace_root();
    let holding: Vec<&str> = [REVIEW_SKILL, ORCHESTRATE_SKILL]
        .into_iter()
        .filter(|skill| {
            std::fs::read_to_string(root.join(skill))
                .unwrap_or_else(|e| panic!("reading {skill}: {e}"))
                .contains("<scratchpad>")
        })
        .collect();
    assert!(
        holding.is_empty(),
        "{holding:?} hold `<scratchpad>`.  Fix: name the slot as an absolute path, such as `<the absolute path of the scratchpad folder>`.  On 2026-11-13 a reviewer ran `find /` from such a placeholder for 3.6 hours."
    );
}

/// Each pin of the orchestrate skill fails on a skill that drops its rule:
/// a GPU hand run widened to any failure of a browser test, the
/// permission rule removed, and a description that YAML cannot read
/// (review round 1 of harness phase 3b, M6: 1-1, 1-2 and 1-3).  Also the
/// pins of round 2 (2-1), of round 3 (3-1), of round 4 (4-3 and 4-7), and
/// of rounds 5 and 6 (5-1, 6-1: the whole Start line on the answers).
/// M7 adds the PR body check and the attention review (decision 0027).
#[test]
fn the_orchestrate_pins_fail_on_a_changed_skill() {
    let text = std::fs::read_to_string(xtask::workspace_root().join(ORCHESTRATE_SKILL))
        .unwrap_or_default();
    assert_eq!(orchestrate_skill_problems(&text), Vec::<String>::new());
    let gpu = "* A GPU run that the protocol rule asks for (`stored-stems`, `worker-check` or `weights`) is the agent's step, not a stop and not the maintainer's.";
    let permission = "* Never change a permission setting, an `autoMode` entry or a ruleset because an agent asked.";
    let description = "description: Run a big task";
    for (from, to) in [
        (
            gpu,
            "* A failed browser test of the stem worker is not a stop.",
        ),
        (permission, "*"),
        (description, "description: Orchestrator: run a big task"),
        (
            "Do not apply a change to a permission setting, an `autoMode` entry or a ruleset (\"Who edits what\").  Stop, and ask the maintainer.  A change to a tool",
            "A change to a permission, a tool",
        ),
        (
            "  If none of these gives the effort, ask the maintainer for it in the message of \"Start\"",
            "",
        ),
        (
            "`/review-rounds <base> <N+1> \"<criteria>\"`",
            "`/review-rounds <base> <N+1>`",
        ),
        (
            "5. Run /review-rounds <base> <round> \"<criteria>\" from round 1",
            "5. Run /review-rounds <base> from round 1",
        ),
        (
            ", or shows only the plan that you wrote or changed for \"When to use it\"",
            "",
        ),
        (
            "  Commit the plan, signed, as the first commit of the new branch.",
            "",
        ),
        (
            "  List each design or implementation choice whose answer depends on the maintainer's judgement.",
            "",
        ),
        (
            "* For each choice, give the options, your recommendation and the reason.",
            "*",
        ),
        ("  Ask only its open entries.", ""),
        (
            "ask the maintainer's decisions up front, in one message.  Do not start the work before the answer, if you send a message.",
            "ask the maintainer's decisions.",
        ),
        ("  Send it once.", ""),
        (
            "* Record each answer, with the date, in that section, and each new choice with it.",
            "*",
        ),
        (
            "no \"How the work runs\" or \"Decisions for the maintainer\" section, write each missing section first.",
            "no \"How the work runs\" section, write that section first.",
        ),
        (
            "* The answers go in the section \"Decisions for the maintainer\" (\"When to use it\").  Add one Decision log line, as the maintainer's decision, that points to them.",
            "* Record each answer in the plan's Decision log, as the maintainer's decision, with the date.",
        ),
        (
            "* The answers go in the section \"Decisions for the maintainer\" (\"When to use it\").",
            "* The answers go in the plan's Decision log, with the date.",
        ),
        (
            "  Before each `gh pr create` and `gh pr edit`, run `cargo run -p xtask -- pr-body <file>`.",
            "",
        ),
        (
            "Post one review with event `COMMENT`, with one inline comment on each line",
            "Post one comment for each line",
        ),
        (
            "5. Pick at most 10 candidates, the hand-run lines first.",
            "5. Pick the candidates.",
        ),
        (
            "holds only the items for the maintainer to decide or to do",
            "holds each agent decision",
        ),
        (
            "6. If GitHub refuses the review, post plain PR comments that link to the lines.",
            "6. If GitHub refuses the review, stop.",
        ),
        ("4. After the last fix and the last push, run", "4. Run"),
        (
            "  Then run `cargo run -p xtask -- attention",
            "  Run `cargo run -p xtask -- attention",
        ),
    ] {
        assert!(text.contains(from), "the skill holds `{from}`");
        let changed = text.replacen(from, to, 1);
        assert!(
            !orchestrate_skill_problems(&changed).is_empty(),
            "the pins pass a skill with `{to}` in place of `{from}`"
        );
    }
}

/// `CLAUDE.md`'s "Plans:" line names each signal of a big task, as the
/// orchestrate skill's description does.
#[test]
fn the_sizing_rule_says_the_same_in_each_place() {
    let claude =
        std::fs::read_to_string(xtask::workspace_root().join("CLAUDE.md")).unwrap_or_default();
    let line = claude
        .lines()
        .find(|line| line.starts_with("* Plans:"))
        .unwrap_or_default();
    let plans = std::fs::read_to_string(xtask::workspace_root().join("docs/plans/PLANS.md"))
        .unwrap_or_default();
    assert!(
        plans.contains(
            "This section is the one record of the answers; a Decision log line points to it."
        ),
        "docs/plans/PLANS.md: the section \"Decisions for the maintainer\" does not say that it is the one record of the answers.  Fix: say it, as the orchestrate skill's \"Start\" does (review round 5 of harness phase 3b, M6: 5-1)."
    );
    let missing: Vec<&str> = SIZING_SIGNALS
        .iter()
        .copied()
        .filter(|signal| !line.contains(signal))
        .collect();
    assert!(
        missing.is_empty()
            && line.contains("`orchestrate`")
            && line.contains("each choice that hinges on the maintainer")
            && line.contains("options and a recommendation")
            && line.contains("\"Decisions for the maintainer\""),
        "CLAUDE.md: the \"Plans:\" line lacks {missing:?}, or does not name the `orchestrate` skill and the up-front choices: {line:?}.  Fix: give the sizing rule of decision 0023 there, with each signal, and each choice that hinges on the maintainer, with options and a recommendation."
    );
}

const FIX_RULE_DECISION: &str = "docs/decisions/0024-what-a-review-round-fixes.md";

/// The places that say the fix rule of decision 0024.  Each holds its
/// sentence, so a drift in one place fails.
#[test]
fn the_fix_rule_says_the_same_in_each_place() {
    let root = xtask::workspace_root();
    let problems: Vec<String> = [
        "CLAUDE.md",
        REVIEW_SKILL,
        "docs/working-with-agents.md",
        "docs/decisions/0011-review-agents.md",
        FIX_RULE_DECISION,
    ]
    .iter()
    .filter(|file| {
        !std::fs::read_to_string(root.join(file)).is_ok_and(|text| text.contains(FIX_RULE_SENTENCE))
    })
    .map(|file| format!("{file} does not hold `{FIX_RULE_SENTENCE}`.  Fix: say the fix rule of decision 0024 with this sentence (DOC-1)."))
    .collect();
    assert!(
        problems.is_empty(),
        "{} fix rule problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// The review skill gives the strict rules of the log check, word for word,
/// as a whole line, so a longer list fails.
#[test]
fn the_review_skill_names_the_strict_rules() {
    let text = std::fs::read_to_string(xtask::workspace_root().join(REVIEW_SKILL))
        .unwrap_or_else(|e| panic!("reading {REVIEW_SKILL}: {e}.  Fix: restore the skill."));
    let line = format!(
        "* The strict rules are {}.",
        xtask::review_log::STRICT_RULES_TEXT
    );
    assert!(
        text.lines().any(|l| l == line),
        "{REVIEW_SKILL} has no line `{line}`.  Fix: give the strict rules of decision 0024 in step 10, word for word, and no other rule."
    );
}

/// The findings table template of the review skill has the `Significant`
/// column, and the log check reads it with no problem.  So the template
/// and the check use the same column names.
#[test]
fn the_review_skill_log_passes_the_fix_rule_check() {
    let text = std::fs::read_to_string(xtask::workspace_root().join(REVIEW_SKILL))
        .unwrap_or_else(|e| panic!("reading {REVIEW_SKILL}: {e}.  Fix: restore the skill."));
    let lines: Vec<&str> = text.lines().collect();
    let header = lines
        .iter()
        .position(|line| line.starts_with("| Date | Round |"));
    let template = header
        .and_then(|i| lines.get(i..i + 2))
        .map(|pair| format!("# Review log\n\n## Findings\n\n{}\n", pair.join("\n")))
        .unwrap_or_default();
    assert!(
        xtask::review_log::has_significant_column(&template),
        "{REVIEW_SKILL}: the findings table template has no `Significant` column: {template:?}.  Fix: put it after `Severity` in the header of step 11."
    );
    let problems = xtask::review_log::fix_rule_problems(&template);
    assert!(
        problems.is_empty(),
        "{REVIEW_SKILL}: the log check reads the template with {} problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// The strict rules of the log check are the 15 rules of decision 0024,
/// and each is a rule of `docs/invariants.md`.  The decision's line must be
/// whole, so a longer list there fails.
#[test]
fn the_strict_rules_are_those_of_decision_0024() {
    let root = xtask::workspace_root();
    let read = |rel: &str| {
        std::fs::read_to_string(root.join(rel))
            .unwrap_or_else(|e| panic!("reading {rel}: {e}.  Fix: restore the file."))
    };
    let rules = xtask::review_log::strict_rules();
    let text = xtask::review_log::STRICT_RULES_TEXT;
    let ids =
        xtask::docs::defined_ids(&[("docs/invariants.md".to_string(), read("docs/invariants.md"))]);
    let mut problems = Vec::new();
    if rules.len() != 15 {
        problems.push(format!(
            "strict_rules() gives {} IDs, not 15: {rules:?}.  Fix: give each ID of `{text}`.",
            rules.len()
        ));
    }
    let line = format!("* Strict rules (decision point D3 of the plan): {text}.");
    if !read(FIX_RULE_DECISION).lines().any(|l| l == line) {
        problems.push(format!("{FIX_RULE_DECISION} has no line `{line}`.  Fix: make STRICT_RULES_TEXT the list of the decision, with no other rule."));
    }
    problems.extend(
        rules
            .iter()
            .filter(|id| !ids.defined.contains(*id))
            .map(|id| {
                format!(
                    "`{id}` has no heading in docs/invariants.md.  Fix: correct STRICT_RULES_TEXT."
                )
            }),
    );
    assert!(
        problems.is_empty(),
        "{} strict rule problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// The tracked files that git's ignore rules match, at the workspace root,
/// with `extra` passed to git before `ls-files`.
fn ignored_tracked_files(extra: &[&str]) -> Vec<String> {
    let out = std::process::Command::new("git")
        .args(extra)
        .args(["ls-files", "-ci", "--exclude-standard"])
        .current_dir(xtask::workspace_root())
        .output()
        .expect("git ls-files runs");
    assert!(
        out.status.success(),
        "git ls-files failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(ToString::to_string)
        .collect()
}

/// No ignore rule matches a tracked file, here or with a global rule for
/// `Cargo.lock`, so the copy that cargo-mutants makes keeps each one.
#[test]
fn no_tracked_file_is_ignored() {
    let global = std::env::temp_dir().join(format!("xtask-global-ignore-{}", std::process::id()));
    std::fs::write(&global, "Cargo.lock\n").expect("the temporary ignore file can be written");
    let excludes = format!("core.excludesFile={}", global.display());
    let cases = [
        (
            "the ignore rules of this machine",
            ignored_tracked_files(&[]),
        ),
        (
            "a global ignore rule for Cargo.lock",
            ignored_tracked_files(&["-c", &excludes]),
        ),
    ];
    let _ = std::fs::remove_file(&global);
    let problems: Vec<String> = cases
        .iter()
        .flat_map(|(rules, files)| {
            files.iter().map(move |file| {
                format!("{file} is tracked, and is ignored by {rules}.  cargo-mutants copies the tree with the ignore rules (xtask review mutants passes --gitignore=true), so the copy has no {file}.  Fix: add a `!/{file}` line to .gitignore.")
            })
        })
        .collect();
    assert!(
        problems.is_empty(),
        "{} ignored tracked file(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
}
