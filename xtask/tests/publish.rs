//! `xtask publish`: the gh-pages commit and push, against a throwaway
//! repository and a bare "remote" (no Trunk build involved).

use std::path::{Path, PathBuf};
use std::process::Command;

use xtask::brand;
use xtask::publish::{
    CopiedBuild, KEPT_BUILDS, OPEN_REPO, Options, Prepared, TRUNK_LOCK, build_id, check_build,
    check_build_id, check_id, check_kept_builds, commit_dir, deploy, finish_build, is_public_at,
    kept_ids, main_with, names_open_repo, no_push_note, parse_versions, preloads_app, prepare_site,
    publish, refuse_dirty, remote_head, remove_trunk_lock, run_trunk, skip_reason,
    snippet_preloads, trunk_command,
};

/// A committer identity, and no user or system git config (which may sign
/// commits with gpg or set filters), for every git command the tests run.
const GIT_ENV: [(&str, &str); 6] = [
    ("GIT_AUTHOR_NAME", "t"),
    ("GIT_AUTHOR_EMAIL", "t@example.com"),
    ("GIT_COMMITTER_NAME", "t"),
    ("GIT_COMMITTER_EMAIL", "t@example.com"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .envs(GIT_ENV)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// [`GIT_ENV`] for the git commands `xtask::publish` runs (every test sets
/// the same values, so running them in parallel is harmless).
fn identity() {
    for (k, v) in GIT_ENV {
        // SAFETY: tests only read these through child processes.
        unsafe { std::env::set_var(k, v) };
    }
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("xtask-publish-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A repository with one commit on `main`, an uncommitted change and a
/// staged one, so the test can check that publishing leaves them alone.
fn repo(root: &Path) -> PathBuf {
    let r = root.join("repo");
    std::fs::create_dir_all(&r).unwrap();
    git(&r, &["init", "-q", "-b", "main"]);
    std::fs::write(r.join("README.md"), "source\n").unwrap();
    std::fs::write(r.join("staged.txt"), "a\n").unwrap();
    git(&r, &["add", "."]);
    git(&r, &["commit", "-q", "-m", "source"]);
    std::fs::write(r.join("staged.txt"), "b\n").unwrap();
    git(&r, &["add", "staged.txt"]);
    std::fs::write(r.join("README.md"), "edited\n").unwrap();
    // A global-style ignore rule that would drop built files without --force.
    std::fs::write(r.join(".git/info/exclude"), "*.wasm\n").unwrap();
    r
}

fn site(dir: &Path, version: &str) {
    std::fs::create_dir_all(dir.join("snippets/x")).unwrap();
    std::fs::write(
        dir.join("index.html"),
        format!("<script src=\"/stemyla/app.js\"></script>{version}"),
    )
    .unwrap();
    for f in [
        "app.js",
        "app_bg.wasm",
        "stem-worker.js",
        "stem-worker_bg.wasm",
        "stem-worker_loader.js",
    ] {
        std::fs::write(dir.join(f), version).unwrap();
    }
    std::fs::write(dir.join("snippets/x/inline0.js"), version).unwrap();
    std::fs::write(dir.join(".nojekyll"), "").unwrap();
}

/// A fresh site directory as `xtask publish` hands it to `deploy`: only
/// one Trunk build, in `v/<id>/`, built for `/stemyla/v/<id>/`.
fn versioned_site(root: &Path, id: &str, version: &str) -> PathBuf {
    versioned_site_for(root, "/stemyla/", id, version)
}

/// The same, built for `<public_url>v/<id>/`.
fn versioned_site_for(root: &Path, public_url: &str, id: &str, version: &str) -> PathBuf {
    let site = root.join(format!("site-{id}-{version}"));
    let _ = std::fs::remove_dir_all(&site);
    write_build(&site.join("v").join(id), public_url, id, version);
    site
}

/// One Trunk build in `build`, built for `<public_url>v/<id>/`.
fn write_build(build: &Path, public_url: &str, id: &str, version: &str) {
    std::fs::create_dir_all(build.join("snippets/x")).unwrap();
    std::fs::write(
        build.join("index.html"),
        format!(
            "<base href=\"{public_url}v/{id}/\" /><link rel=\"modulepreload\" href=\"{public_url}v/{id}/app.js\" crossorigin=\"anonymous\"><link rel=\"preload\" href=\"{public_url}v/{id}/app_bg.wasm\" crossorigin=\"anonymous\" as=\"fetch\" type=\"application/wasm\"><script src=\"{public_url}v/{id}/app.js\"></script>{version}"
        ),
    )
    .unwrap();
    for f in [
        "app.js",
        "app_bg.wasm",
        "stem-worker.js",
        "stem-worker_bg.wasm",
        "stem-worker_loader.js",
        "decode-worker.js",
        "decode-worker_bg.wasm",
        "decode-worker_loader.js",
        "write-worker.js",
        "write-worker_bg.wasm",
        "write-worker_loader.js",
        "encode-worker.js",
        "encode-worker_bg.wasm",
        "encode-worker_loader.js",
    ] {
        std::fs::write(build.join(f), format!("{id} {version}")).unwrap();
    }
    // Equal across builds of one version, as one source draws them.
    for f in brand::FILES {
        std::fs::write(build.join(f), format!("{f} {version}")).unwrap();
    }
    std::fs::write(build.join("snippets/x/inline0.js"), version).unwrap();
}

fn ls(r: &Path, rev: &str, path: &str) -> Vec<String> {
    let mut names: Vec<String> = git(r, &["ls-tree", "--name-only", rev, path])
        .lines()
        .map(str::to_string)
        .collect();
    names.sort();
    names
}

/// Options for a local publish against an empty remote, so `deploy` fetches
/// nothing and pushes nothing.
fn no_push(root: &Path) -> Options {
    let empty = root.join("empty.git");
    if !empty.exists() {
        std::fs::create_dir_all(&empty).unwrap();
        git(&empty, &["init", "-q", "--bare"]);
    }
    Options::parse(&[
        "--no-push".into(),
        "--remote".into(),
        empty.to_str().unwrap().into(),
    ])
    .unwrap()
}

#[test]
fn commits_the_site_without_touching_the_checkout() {
    let root = scratch("commit");
    let r = repo(&root);
    let dist = root.join("dist");
    site(&dist, "v1");
    let before = (
        git(&r, &["status", "--porcelain"]),
        git(&r, &["rev-parse", "HEAD"]),
        git(&r, &["symbolic-ref", "HEAD"]),
    );

    identity();
    let c1 = commit_dir(&r, &dist, "gh-pages", "Publish 1")
        .unwrap()
        .expect("first commit");
    let files = git(&r, &["ls-tree", "-r", "--name-only", "gh-pages"]);
    let mut files: Vec<&str> = files.lines().collect();
    files.sort();
    assert_eq!(
        files,
        [
            ".nojekyll",
            "app.js",
            "app_bg.wasm",
            "index.html",
            "snippets/x/inline0.js",
            "stem-worker.js",
            "stem-worker_bg.wasm",
            "stem-worker_loader.js"
        ]
    );
    assert_eq!(git(&r, &["show", "gh-pages:app_bg.wasm"]), "v1");
    assert_eq!(
        git(&r, &["rev-list", "--count", "gh-pages"]),
        "1",
        "no parent on the first publish"
    );
    let after = (
        git(&r, &["status", "--porcelain"]),
        git(&r, &["rev-parse", "HEAD"]),
        git(&r, &["symbolic-ref", "HEAD"]),
    );
    assert_eq!(before, after, "working tree, index or HEAD changed");

    // Same content: nothing new.
    assert_eq!(
        commit_dir(&r, &dist, "gh-pages", "Publish 1 again").unwrap(),
        None
    );
    // New content, a file removed: a child commit with exactly the new files.
    std::fs::remove_file(dist.join("snippets/x/inline0.js")).unwrap();
    site(&dist, "v2");
    std::fs::remove_file(dist.join("snippets/x/inline0.js")).unwrap();
    let c2 = commit_dir(&r, &dist, "gh-pages", "Publish 2")
        .unwrap()
        .expect("second commit");
    assert_eq!(git(&r, &["rev-parse", &format!("{c2}^")]), c1);
    assert!(!git(&r, &["ls-tree", "-r", "--name-only", "gh-pages"]).contains("inline0.js"));
    assert_eq!(
        git(&r, &["log", "-1", "--format=%s", "gh-pages"]),
        "Publish 2"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn deploys_to_a_remote_and_builds_on_its_branch() {
    let root = scratch("deploy");
    identity();
    let remote = root.join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare"]);
    let r = repo(&root);
    git(&r, &["remote", "add", "origin", remote.to_str().unwrap()]);
    let o = Options::parse(&[]).unwrap();
    let s1 = versioned_site(&root, "aaaaaaaaaaa1", "v1");
    let c1 = deploy(&r, &s1, &o, "aaaaaaaaaaa1", "Publish 1")
        .unwrap()
        .unwrap();
    assert_eq!(git(&remote, &["rev-parse", "gh-pages"]), c1);

    // A second clone without a local gh-pages publishes on top of the
    // remote's, not over it, and keeps the remote's build.
    let other = root.join("other");
    git(
        &root,
        &[
            "clone",
            "-q",
            remote.to_str().unwrap(),
            other.to_str().unwrap(),
        ],
    );
    git(&other, &["checkout", "-q", "-b", "main"]);
    let s2 = versioned_site(&root, "aaaaaaaaaaa2", "v2");
    let c2 = deploy(&other, &s2, &o, "aaaaaaaaaaa2", "Publish 2")
        .unwrap()
        .unwrap();
    assert_eq!(git(&remote, &["rev-parse", "gh-pages"]), c2);
    assert_eq!(git(&remote, &["rev-parse", &format!("{c2}^")]), c1);
    assert_eq!(
        git(&remote, &["show", "gh-pages:v/VERSIONS"]),
        "aaaaaaaaaaa2\naaaaaaaaaaa1"
    );

    // --no-push commits locally only.
    let s3 = versioned_site(&root, "aaaaaaaaaaa3", "v3");
    let o3 = Options::parse(&["--no-push".into()]).unwrap();
    let c3 = deploy(&r, &s3, &o3, "aaaaaaaaaaa3", "Publish 3")
        .unwrap()
        .unwrap();
    assert_eq!(git(&remote, &["rev-parse", "gh-pages"]), c2);
    assert_eq!(
        git(&r, &["rev-parse", &format!("{c3}^")]),
        c2,
        "fetched the other clone's publish first"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Four publishes on top of the old flat layout: each leaves the newest
/// three builds, newest first, with the root page from the newest.
#[test]
fn keeps_the_newest_three_builds() {
    let root = scratch("keep");
    identity();
    let r = repo(&root);
    let flat = root.join("flat");
    site(&flat, "flat");
    let mut parent = commit_dir(&r, &flat, "gh-pages", "Publish flat")
        .unwrap()
        .unwrap();
    let checkout = |r: &Path| {
        (
            git(r, &["status", "--porcelain"]),
            git(r, &["rev-parse", "HEAD"]),
            git(r, &["symbolic-ref", "HEAD"]),
        )
    };
    let before = checkout(&r);
    let ids = [
        "0123456789ab",
        "bbbbbbbbbbbb",
        "cccccccccccc",
        "dddddddddddd",
    ];
    for (n, id) in ids.iter().enumerate() {
        let site = versioned_site(&root, id, "v1");
        let fresh_page = std::fs::read(site.join("v").join(id).join("index.html")).unwrap();
        let c = deploy(&r, &site, &no_push(&root), id, &format!("Publish {id}"))
            .unwrap()
            .unwrap();
        assert_eq!(git(&r, &["rev-parse", &format!("{c}^")]), parent);

        let newest_first: Vec<&str> = ids[..=n].iter().rev().take(KEPT_BUILDS).copied().collect();
        assert_eq!(
            git(&r, &["show", "gh-pages:v/VERSIONS"]),
            newest_first.join("\n")
        );
        let mut folders: Vec<String> = newest_first.iter().map(|k| format!("v/{k}")).collect();
        folders.push("v/VERSIONS".into());
        folders.sort();
        assert_eq!(ls(&r, "gh-pages", "v/"), folders);
        assert_eq!(
            ls(&r, "gh-pages", "v/0123456789ab/").len(),
            if n < KEPT_BUILDS { 20 } else { 0 },
            "the oldest build is dropped only once three newer ones exist"
        );
        assert_eq!(
            ls(&r, "gh-pages", "."),
            [".nojekyll", "index.html", "og.png", "v"]
        );
        assert_eq!(
            git(&r, &["show", "gh-pages:og.png"]),
            git(&r, &["show", &format!("gh-pages:v/{id}/og.png")]),
            "the root share image is the newest build's"
        );
        assert_eq!(
            git(&r, &["show", "gh-pages:index.html"]).as_bytes(),
            fresh_page.as_slice(),
            "the root page is the newest build's"
        );
        assert_eq!(
            git(&r, &["show", &format!("gh-pages:v/{id}/index.html")]).as_bytes(),
            fresh_page.as_slice()
        );
        if n > 0 {
            assert_eq!(
                git(
                    &r,
                    &["diff", "--name-only", &parent, &c, "--", ".", ":(exclude)v"]
                ),
                "index.html",
                "only the root page changes outside v/"
            );
            let previous = ids[n - 1];
            assert_eq!(
                git(&r, &["rev-parse", &format!("{c}:v/{previous}")]),
                git(&r, &["rev-parse", &format!("{parent}:v/{previous}")]),
                "a kept build is unchanged"
            );
        }
        parent = c;
    }
    assert_eq!(
        checkout(&r),
        before,
        "publishing changed the working tree, index or HEAD"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// An id published again after it was pruned gets its first copy back,
/// not the new bytes: browsers may still hold the old files.
#[test]
fn a_pruned_build_is_restored_not_rebuilt() {
    let root = scratch("pruned");
    identity();
    let r = repo(&root);
    let ids = [
        "aaaaaaaaaaa1",
        "aaaaaaaaaaa2",
        "aaaaaaaaaaa3",
        "aaaaaaaaaaa4",
    ];
    let first_page = std::fs::read_to_string(
        versioned_site(&root, ids[0], "v1")
            .join("v")
            .join(ids[0])
            .join("index.html"),
    )
    .unwrap();
    let mut first_tree = String::new();
    for id in ids {
        deploy(
            &r,
            &versioned_site(&root, id, "v1"),
            &no_push(&root),
            id,
            id,
        )
        .unwrap()
        .unwrap();
        if id == ids[0] {
            first_tree = git(&r, &["rev-parse", &format!("gh-pages:v/{id}")]);
        }
    }
    assert!(
        ls(&r, "gh-pages", "v/")
            .iter()
            .all(|f| f != "v/aaaaaaaaaaa1"),
        "pruned"
    );
    deploy(
        &r,
        &versioned_site(&root, ids[0], "rebuilt"),
        &no_push(&root),
        ids[0],
        "again",
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        git(&r, &["rev-parse", &format!("gh-pages:v/{}", ids[0])]),
        first_tree
    );
    assert_eq!(git(&r, &["show", "gh-pages:index.html"]), first_page);
    assert_eq!(
        git(&r, &["show", "gh-pages:v/VERSIONS"]),
        "aaaaaaaaaaa1\naaaaaaaaaaa4\naaaaaaaaaaa3"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// A reused copy is checked against the URL being published, since it
/// may have been built for another.
#[test]
fn a_reused_build_must_suit_the_public_url() {
    let root = scratch("url");
    identity();
    let r = repo(&root);
    let id = "aaaaaaaaaaaa";
    deploy(
        &r,
        &versioned_site(&root, id, "v1"),
        &no_push(&root),
        id,
        "p",
    )
    .unwrap()
    .unwrap();
    let before = git(&r, &["rev-parse", "gh-pages"]);
    let other = Options {
        public_url: "/other/".into(),
        ..no_push(&root)
    };
    let fresh = versioned_site_for(&root, "/other/", id, "v2");
    let err = deploy(&r, &fresh, &other, id, "p").unwrap_err();
    assert!(
        format!("{err:#}").contains("<base href=\"/other/v/"),
        "{err:#}"
    );
    assert_eq!(git(&r, &["rev-parse", "gh-pages"]), before);
    let _ = std::fs::remove_dir_all(&root);
}

/// A git filter that rewrites files on checkout would change a kept build
/// as it is copied; `deploy` must refuse to commit that.
#[test]
fn deploy_refuses_to_change_a_kept_build() {
    let root = scratch("filter");
    identity();
    let r = repo(&root);
    let (a, b) = ("aaaaaaaaaaaa", "bbbbbbbbbbbb");
    deploy(&r, &versioned_site(&root, a, "v1"), &no_push(&root), a, "a")
        .unwrap()
        .unwrap();
    let before = git(&r, &["rev-parse", "gh-pages"]);
    std::fs::write(r.join(".git/info/attributes"), "*.js filter=tamper\n").unwrap();
    git(&r, &["config", "filter.tamper.smudge", "tr a z"]);
    let err = deploy(&r, &versioned_site(&root, b, "v1"), &no_push(&root), b, "b").unwrap_err();
    assert!(
        err.to_string()
            .contains("would change the published build v/aaaaaaaaaaaa/"),
        "{err}"
    );
    assert_eq!(
        git(&r, &["rev-parse", "gh-pages"]),
        before,
        "nothing committed"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// `remote_head` reads the branch's exact ref on the remote, not another
/// ref whose name ends the same way.
#[test]
fn reads_a_remote_branch_exactly() {
    let root = scratch("head");
    identity();
    let remote = root.join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare"]);
    let r = repo(&root);
    git(&r, &["remote", "add", "origin", remote.to_str().unwrap()]);
    let head = git(&r, &["rev-parse", "HEAD"]);
    // Sorts before refs/heads/main and ends in it.
    git(
        &r,
        &["push", "-q", "origin", "main:refs/heads/a/refs/heads/main"],
    );
    assert_eq!(remote_head(&r, "origin", "main").unwrap(), None);
    git(&r, &["push", "-q", "origin", "main"]);
    assert_eq!(remote_head(&r, "origin", "main").unwrap(), Some(head));
    assert!(remote_head(&r, "nowhere", "main").is_err());

    let o = Options::parse(&["--skip-if-behind".into(), "main".into()]).unwrap();
    assert_eq!(o.skip_if_behind.as_deref(), Some("main"));
    assert_eq!(Options::parse(&[]).unwrap().skip_if_behind, None);
    let _ = std::fs::remove_dir_all(&root);
}

/// `--skip-if-behind main` as CI uses it: the tip is always published; an
/// older commit of main only if the site has nothing newer; a commit that
/// left main never.
#[test]
fn ci_publishes_only_what_moves_the_site_forward() {
    let root = scratch("skip");
    identity();
    let remote = root.join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare"]);
    let r = repo(&root);
    git(&r, &["remote", "add", "origin", remote.to_str().unwrap()]);
    let o = Options::parse(&["--skip-if-behind".into(), "main".into()]).unwrap();
    let commit = |m: &str| {
        git(&r, &["commit", "-q", "--allow-empty", "-m", m]);
        git(&r, &["rev-parse", "HEAD"])
    };
    let publish = |c: &str| {
        let id = &c[..12];
        deploy(&r, &versioned_site(&root, id, "v1"), &o, id, "p").unwrap();
    };
    let skip = |c: &str| skip_reason(&r, &o, "main", c).unwrap();

    let c0 = git(&r, &["rev-parse", "HEAD"]);
    git(&r, &["push", "-q", "origin", "main"]);
    assert_eq!(skip(&c0), None, "the tip, before anything is published");
    publish(&c0);

    let c1 = commit("c1");
    let c2 = commit("c2");
    git(&r, &["push", "-q", "origin", "main"]);
    assert_eq!(skip(&c2), None, "the tip");
    assert_eq!(
        skip(&c1),
        None,
        "newer than the site, though c2 (red, or [skip ci]) moved main on"
    );
    publish(&c1);
    let old = skip(&c0).expect("an old re-run would roll the site back");
    assert!(old.contains("a newer commit of main"), "{old}");
    assert_eq!(
        skip(&c1),
        None,
        "already published: republishing is a no-op"
    );

    let side = git(
        &r,
        &[
            "commit-tree",
            &format!("{c0}^{{tree}}"),
            "-p",
            &c0,
            "-m",
            "side",
        ],
    );
    let off = skip(&side).expect("not on main");
    assert!(off.contains("not on main"), "{off}");

    // A deliberate rollback: main force-pushed back to c0.
    git(
        &r,
        &[
            "push",
            "-q",
            "-f",
            "origin",
            &format!("{c0}:refs/heads/main"),
        ],
    );
    assert_eq!(skip(&c0), None, "the tip again");
    git(
        &r,
        &[
            "push",
            "-q",
            "-f",
            "origin",
            &format!("{c2}:refs/heads/main"),
        ],
    );

    // Builds that are not of main do not count: a preview published by hand
    // from a commit off main, and an id this clone cannot resolve.
    let preview = git(
        &r,
        &[
            "commit-tree",
            &format!("{c1}^{{tree}}"),
            "-p",
            &c1,
            "-m",
            "preview",
        ],
    );
    publish(&preview);
    publish("ffffffffffff");
    assert_eq!(
        git(&r, &["show", "gh-pages:v/VERSIONS"]),
        format!("ffffffffffff\n{}\n{}", &preview[..12], &c1[..12])
    );
    assert_eq!(skip(&c1), None, "c1 is the newest build of main");
    let old = skip(&c0).expect("c1 is published, so c0 is older");
    assert!(old.contains(&c1), "{old}");

    // A shallow clone cannot see earlier publishes.
    let shallow = root.join("shallow");
    git(
        &root,
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            "--branch",
            "main",
            &format!("file://{}", remote.display()),
            shallow.to_str().unwrap(),
        ],
    );
    let err = skip_reason(&shallow, &o, "main", &c0).unwrap_err();
    assert!(err.to_string().contains("shallow"), "{err}");
    git(&shallow, &["fetch", "-q", "origin", "gh-pages:gh-pages"]);
    let id = &c2[..12];
    let err = prepare_site(&shallow, &versioned_site(&root, id, "v1"), "gh-pages", id).unwrap_err();
    assert!(err.to_string().contains("shallow"), "{err}");
    let _ = std::fs::remove_dir_all(&root);
}

/// A build id the branch already has keeps its published files, whatever
/// the new build holds, and becomes the root page again.
#[test]
fn a_published_build_is_never_rewritten() {
    let root = scratch("once");
    identity();
    let r = repo(&root);
    let (a, b) = ("aaaaaaaaaaaa", "bbbbbbbbbbbb");
    let a1 = versioned_site(&root, a, "first");
    let a_page = std::fs::read_to_string(a1.join("v").join(a).join("index.html")).unwrap();
    deploy(&r, &a1, &no_push(&root), a, "Publish a")
        .unwrap()
        .unwrap();
    let a_tree = git(&r, &["rev-parse", &format!("gh-pages:v/{a}")]);

    // The same id again, straight away: nothing changes.
    let a2 = versioned_site(&root, a, "second");
    assert_eq!(
        deploy(&r, &a2, &no_push(&root), a, "Publish a again").unwrap(),
        None
    );

    // After another build, the same id once more: its old files return.
    deploy(
        &r,
        &versioned_site(&root, b, "first"),
        &no_push(&root),
        b,
        "Publish b",
    )
    .unwrap()
    .unwrap();
    let a3 = versioned_site(&root, a, "third");
    deploy(&r, &a3, &no_push(&root), a, "Publish a once more")
        .unwrap()
        .unwrap();
    assert_eq!(git(&r, &["rev-parse", &format!("gh-pages:v/{a}")]), a_tree);
    assert_eq!(git(&r, &["show", "gh-pages:index.html"]), a_page);
    assert_eq!(
        git(&r, &["show", "gh-pages:v/VERSIONS"]),
        format!("{a}\n{b}")
    );
    assert_eq!(
        std::fs::read_to_string(a3.join("v").join(a).join("app.js")).unwrap(),
        format!("{a} first"),
        "the site on disk matches what was committed"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn refuses_a_branch_it_cannot_trust() {
    let root = scratch("refuse");
    identity();
    let r = repo(&root);
    let id = "aaaaaaaaaaaa";

    // A VERSIONS line that would be a path outside v/.
    let bad = root.join("bad");
    std::fs::create_dir_all(bad.join("v")).unwrap();
    std::fs::write(bad.join("v/VERSIONS"), "bbbbbbbbbbbb\n..\n").unwrap();
    commit_dir(&r, &bad, "bad-line", "bad").unwrap().unwrap();
    let err = prepare_site(&r, &versioned_site(&root, id, "v1"), "bad-line", id).unwrap_err();
    assert!(format!("{err:#}").contains("bad line"), "{err:#}");

    // A VERSIONS line without its folder.
    std::fs::write(bad.join("v/VERSIONS"), "bbbbbbbbbbbb\n").unwrap();
    commit_dir(&r, &bad, "no-folder", "no folder")
        .unwrap()
        .unwrap();
    let err = prepare_site(&r, &versioned_site(&root, id, "v1"), "no-folder", id).unwrap_err();
    assert!(
        err.to_string().contains("no folder v/bbbbbbbbbbbb/"),
        "{err}"
    );

    // A site with more than the one fresh build.
    let site = versioned_site(&root, id, "v1");
    std::fs::write(site.join("stray.txt"), "x").unwrap();
    assert!(prepare_site(&r, &site, "new-branch", id).is_err());
    let _ = std::fs::remove_dir_all(&root);
}

/// The final check catches a kept build whose files would change.
#[test]
fn notices_a_changed_kept_build() {
    let root = scratch("changed");
    identity();
    let r = repo(&root);
    let id = "aaaaaaaaaaaa";
    let c = deploy(
        &r,
        &versioned_site(&root, id, "v1"),
        &no_push(&root),
        id,
        "p",
    )
    .unwrap()
    .unwrap();
    let tampered = versioned_site(&root, id, "v1");
    std::fs::write(tampered.join("v").join(id).join("app.js"), "changed").unwrap();
    commit_dir(&r, &tampered, "tampered", "t").unwrap().unwrap();
    let tree = git(&r, &["rev-parse", "tampered^{tree}"]);
    let prepared = Prepared {
        parent: Some(c.clone()),
        kept: vec![id.into()],
        copied: vec![CopiedBuild {
            id: id.into(),
            from: c.clone(),
        }],
        reused: true,
    };
    let err = check_kept_builds(&r, &tree, &prepared).unwrap_err();
    assert!(err.to_string().contains("v/aaaaaaaaaaaa/"), "{err}");
    let same = git(&r, &["rev-parse", &format!("{c}^{{tree}}")]);
    check_kept_builds(&r, &same, &prepared).unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn build_ids_and_the_kept_list() {
    let head = "0123456789abcdef0123456789abcdef01234567";
    assert_eq!(build_id(head, None).unwrap(), "0123456789ab");
    assert_eq!(
        build_id(head, Some(1_792_195_200)).unwrap(),
        "0123456789ab-dirty-1792195200"
    );
    assert!(build_id("abc", None).is_err());
    for bad in ["", "/", "..", "a/b", "ABC123", "abc.def", "abc\n"] {
        assert!(check_id(bad).is_err(), "{bad:?}");
    }

    assert_eq!(parse_versions("").unwrap(), Vec::<String>::new());
    assert_eq!(parse_versions("b\na\n").unwrap(), ["b", "a"]);
    assert!(parse_versions("b\n../x\n").is_err());
    assert!(parse_versions("b\n\na\n").is_err(), "a blank line");

    let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(kept_ids("n", &[]), ["n"]);
    assert_eq!(kept_ids("n", &ids(&["c", "b", "a"])), ["n", "c", "b"]);
    assert_eq!(kept_ids("n", &ids(&["c", "c", "b"])), ["n", "c", "b"]);
    assert_eq!(kept_ids("b", &ids(&["c", "b", "a"])), ["b", "c", "a"]);
    assert_eq!(kept_ids("c", &ids(&["c", "b", "a"])), ["c", "b", "a"]);
}

#[test]
fn checks_the_build() {
    let root = scratch("check");
    let id = "aaaaaaaaaaaa";
    let build = versioned_site(&root, id, "v1").join("v").join(id);
    let url = format!("/stemyla/v/{id}/");
    check_build(&build, &url).unwrap();
    assert!(check_build(&build, "/stemyla/").is_err(), "the site's URL");
    assert!(
        check_build(&build, "/stemyla/v/bbbbbbbbbbbb/").is_err(),
        "another build's URL"
    );

    let page = build.join("index.html");
    let html = std::fs::read_to_string(&page).unwrap();
    std::fs::write(&page, html.replace(&format!("<base href=\"{url}\" />"), "")).unwrap();
    let err = check_build(&build, &url).unwrap_err();
    assert!(err.to_string().contains("<base href"), "{err}");
    std::fs::write(
        &page,
        html.replace(&format!("{url}app.js"), "/stemyla/app.js"),
    )
    .unwrap();
    let err = check_build(&build, &url).unwrap_err();
    assert!(err.to_string().contains("app.js"), "{err}");
    let no_wasm = html.replace(
        &format!("<link rel=\"preload\" href=\"{url}app_bg.wasm\""),
        "<link",
    );
    std::fs::write(&page, &no_wasm).unwrap();
    let err = check_build(&build, &url).unwrap_err();
    assert!(err.to_string().contains("app_bg.wasm"), "{err}");
    let snippet = format!(
        "<link rel=\"modulepreload\" href=\"{url}snippets/app-0cd1cead3f0174fd/inline0.js\" crossorigin=\"anonymous\">"
    );
    std::fs::write(&page, format!("{html}{snippet}")).unwrap();
    let err = check_build(&build, &url).unwrap_err();
    assert!(err.to_string().contains("inline0.js"), "{err}");
    std::fs::write(&page, &html).unwrap();

    std::fs::remove_file(build.join("stem-worker_bg.wasm")).unwrap();
    assert!(
        check_build(&build, &url)
            .unwrap_err()
            .to_string()
            .contains("stem-worker_bg.wasm")
    );
    std::fs::write(build.join("stem-worker_bg.wasm"), "x").unwrap();
    std::fs::remove_file(build.join("decode-worker_bg.wasm")).unwrap();
    assert!(
        check_build(&build, &url)
            .unwrap_err()
            .to_string()
            .contains("decode-worker_bg.wasm")
    );
    std::fs::write(build.join("decode-worker_bg.wasm"), "x").unwrap();
    std::fs::remove_file(build.join("write-worker_loader.js")).unwrap();
    let missing = check_build(&build, &url).err().map(|e| e.to_string());
    assert!(
        missing
            .as_deref()
            .is_some_and(|e| e.contains("write-worker_loader.js")),
        "the write worker's loader is needed: {missing:?}"
    );
    std::fs::write(build.join("write-worker_loader.js"), "x").unwrap();
    for f in [
        "encode-worker.js",
        "encode-worker_bg.wasm",
        "encode-worker_loader.js",
    ] {
        std::fs::remove_file(build.join(f)).unwrap();
        let missing = check_build(&build, &url).err().map(|e| e.to_string());
        assert!(
            missing.as_deref().is_some_and(|e| e.contains(f)),
            "{f} is needed: {missing:?}"
        );
        std::fs::write(build.join(f), "x").unwrap();
    }
    for f in brand::FILES {
        std::fs::remove_file(build.join(f)).unwrap();
        let missing = check_build(&build, &url).err().map(|e| e.to_string());
        assert!(
            missing.as_deref().is_some_and(|e| e.contains(f)),
            "{f} is needed: {missing:?}"
        );
        std::fs::write(build.join(f), "x").unwrap();
    }
    check_build(&build, &url).unwrap();
    let _ = std::fs::remove_dir_all(&root);

    let o = Options::parse(&[
        "--public-url".into(),
        "pages".into(),
        "--remote".into(),
        "up".into(),
    ])
    .unwrap();
    assert_eq!(
        (o.public_url.as_str(), o.remote.as_str(), o.push),
        ("/pages/", "up", true)
    );
    assert!(Options::parse(&["--bogus".into()]).is_err());
}

/// Review round 2 of M2 (2-4): a parse error stops the publish before its
/// work.  The work here is a fake, so no test reaches a real publish
/// (GIT-1).
#[test]
fn a_bad_option_stops_the_publish_before_its_work() {
    let refused = main_with(&["--bogus".into()], |_| panic!("the publish ran"));
    assert!(
        refused
            .as_ref()
            .is_err_and(|err| err.to_string().starts_with("unknown option --bogus")),
        "{refused:?}"
    );
}

#[test]
fn the_work_gets_the_parsed_options_and_its_result_goes_back() {
    let mut seen = None;
    let failed = main_with(
        &["--no-push".into(), "--remote".into(), "acme".into()],
        |o| {
            seen = Some((o.push, o.remote));
            anyhow::bail!("lloyd stopped it")
        },
    );
    assert_eq!(seen, Some((false, "acme".to_string())));
    assert_eq!(
        failed.map_err(|err| err.to_string()),
        Err("lloyd stopped it".to_string())
    );
    assert!(
        main_with(&[], |o| {
            assert_eq!(o.public_url, "/stemyla/");
            Ok(())
        })
        .is_ok()
    );
}

/// Trunk 0.22 keeps its lock file in the dist folder, which is the site
/// tree.  The build check refuses it, and the publish removes it first.
#[test]
fn trunk_s_lock_file_never_reaches_the_site() {
    let root = scratch("trunk-lock");
    let id = "aaaaaaaaaaaa";
    let build = versioned_site(&root, id, "v1").join("v").join(id);
    let url = format!("/stemyla/v/{id}/");
    let lock = build.join(TRUNK_LOCK);
    std::fs::write(&lock, "").unwrap();

    let refused = check_build(&build, &url);
    assert!(
        refused
            .as_ref()
            .is_err_and(|err| err.to_string().contains(".trunk-lock")),
        "{refused:?}"
    );

    let removed = remove_trunk_lock(&build);
    assert!(removed.is_ok(), "{removed:?}");
    assert!(!lock.exists(), "the lock file stays in the site tree");
    let checked = check_build(&build, &url);
    assert!(checked.is_ok(), "{checked:?}");

    let again = remove_trunk_lock(&build);
    assert!(again.is_ok(), "a build with no lock file: {again:?}");

    std::fs::create_dir(&lock).unwrap();
    let stuck = remove_trunk_lock(&build);
    assert!(
        stuck
            .as_ref()
            .is_err_and(|err| err.to_string().contains("removing")),
        "a lock that cannot be removed: {stuck:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Review round 3 of M2 (3-3): `publish` gives its build to
/// `finish_build`, which removes the lock file before the checks.
#[test]
fn a_finished_build_has_no_lock_file() {
    let root = scratch("finish-build");
    let id = "aaaaaaaaaaaa";
    let build = versioned_site(&root, id, "v1").join("v").join(id);
    let url = format!("/stemyla/v/{id}/");
    let lock = build.join(TRUNK_LOCK);
    std::fs::write(&lock, "").unwrap();

    let finished = finish_build(&build, &url, id);
    assert!(finished.is_ok(), "{finished:?}");
    assert!(!lock.exists(), "the lock file stays in the site tree");

    let other_id = finish_build(&build, &url, "bbbbbbbbbbbb");
    assert!(
        other_id
            .as_ref()
            .is_err_and(|err| err.to_string().contains("does not name its build")),
        "a build of another id: {other_id:?}"
    );

    std::fs::create_dir(&lock).unwrap();
    let stuck = finish_build(&build, &url, id);
    assert!(
        stuck
            .as_ref()
            .is_err_and(|err| err.to_string().contains("removing")),
        "a lock that cannot be removed: {stuck:?}"
    );
    std::fs::remove_dir(&lock).unwrap();

    std::fs::remove_file(build.join("app.js")).unwrap();
    let missing = finish_build(&build, &url, id);
    assert!(
        missing
            .as_ref()
            .is_err_and(|err| err.to_string().contains("missing")),
        "a build with no app.js: {missing:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Review round 3 of M2 (3-3): a site matches a commit, unless the person
/// gives `--allow-dirty`.
#[test]
fn uncommitted_changes_stop_a_publish_unless_allowed() {
    let dirty = " M lloyd.txt";
    let refused = refuse_dirty(dirty, /* allow_dirty= */ false);
    assert!(
        refused.as_ref().is_err_and(|err| {
            let text = err.to_string();
            text.starts_with("uncommitted changes;")
                && text.contains("(or pass --allow-dirty with --no-push to build them locally)")
                && text.ends_with(dirty)
        }),
        "{refused:?}"
    );
    let allowed = refuse_dirty(dirty, /* allow_dirty= */ true);
    assert!(allowed.is_ok(), "{allowed:?}");
    let clean = refuse_dirty("", /* allow_dirty= */ false);
    assert!(clean.is_ok(), "{clean:?}");
}

/// A repository with one commit on `main` and no change, with a local bare
/// remote that holds `main`.  Its one remote, `origin`, has the open repo's
/// URL, and git sends that URL to the bare remote.
fn clean_repo_and_remote(root: &Path) -> (PathBuf, PathBuf) {
    identity();
    let remote = root.join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare"]);
    let r = root.join("repo");
    std::fs::create_dir_all(&r).unwrap();
    git(&r, &["init", "-q", "-b", "main"]);
    std::fs::write(r.join("README.md"), "lloyd\n").unwrap();
    git(&r, &["add", "."]);
    git(&r, &["commit", "-q", "-m", "source"]);
    git(&r, &["push", "-q", remote.to_str().unwrap(), "main"]);
    remote_as(&r, "origin", OPEN_REPO_URL, &remote);
    (r, remote)
}

/// The URL of the open repo, the one repo that a publish pushes to.
const OPEN_REPO_URL: &str = "https://github.com/lloydmeta/stemyla.git";

/// Adds the remote `name` with `url` to `r`.  Git sends each use of `url`
/// to the local bare `remote` (`url.<base>.insteadOf`), so no test uses
/// the network.
fn remote_as(r: &Path, name: &str, url: &str, remote: &Path) {
    git(r, &["remote", "add", name, url]);
    let rewrite = format!("url.{}.insteadOf", remote.to_str().unwrap());
    git(r, &["config", "--add", &rewrite, url]);
}

/// Options that push to `origin`, which goes to the local bare remote of
/// [`clean_repo_and_remote`].
fn to_origin() -> Options {
    Options {
        public_url: "/stemyla/".into(),
        remote: "origin".into(),
        branch: "gh-pages".into(),
        push: true,
        allow_dirty: false,
        skip_if_behind: None,
    }
}

/// A fake Trunk: it writes a build, with Trunk's lock file, into the
/// folder of `--dist`, for the id of `STEMYLA_BUILD_ID`.
fn fake_trunk(trunk: Command) -> anyhow::Result<()> {
    let args: Vec<_> = trunk.get_args().map(|a| a.to_owned()).collect();
    let at = args.iter().position(|a| a == "--dist").unwrap();
    let dist = PathBuf::from(&args[at + 1]);
    let id = trunk
        .get_envs()
        .find(|(k, _)| *k == "STEMYLA_BUILD_ID")
        .and_then(|(_, v)| v)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    write_build(&dist, "/stemyla/", &id, "beachape");
    std::fs::write(dist.join(TRUNK_LOCK), "").unwrap();
    Ok(())
}

/// A Trunk that a test must not reach.
fn no_trunk(_: Command) -> anyhow::Result<()> {
    panic!("trunk ran")
}

/// Review round 3 of M2 (3-3): the whole publish, with a fake Trunk, to a
/// local bare remote.  The lock file and an old site tree never reach the
/// branch.  Case 1 of the publish guard (the plan
/// `publish-guard-content.md` names cases 1 to 13): the clean tip of the
/// remote's `main` publishes.
#[test]
fn publish_builds_finishes_commits_and_pushes() {
    let root = scratch("publish-all");
    let (r, remote) = clean_repo_and_remote(&root);
    let old = r.join("target/pages/old.txt");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::write(&old, "acme").unwrap();
    let id = git(&r, &["rev-parse", "HEAD"])[..12].to_string();

    let published = publish(to_origin(), &r, fake_trunk);
    assert!(published.is_ok(), "{published:?}");
    assert_eq!(git(&remote, &["show", "gh-pages:v/VERSIONS"]), id);
    let files = ls(&remote, "gh-pages", &format!("v/{id}/"));
    assert!(
        files.contains(&format!("v/{id}/app.js")),
        "the build is on the branch: {files:?}"
    );
    assert!(
        !files.contains(&format!("v/{id}/{TRUNK_LOCK}")),
        "the lock file reached the branch: {files:?}"
    );
    assert_eq!(ls(&remote, "gh-pages", "old.txt"), Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&root);
}

/// Case 5: an uncommitted change is not public, so a publish that pushes
/// refuses it, also with `--allow-dirty`.  `--allow-dirty` with a clean
/// tree is refused too.  `--no-push` still builds the change, with no push
/// hint.
#[test]
fn publish_refuses_uncommitted_changes_before_the_build() {
    let root = scratch("publish-dirty");
    let (r, remote) = clean_repo_and_remote(&root);
    let allowed = || Options {
        allow_dirty: true,
        ..to_origin()
    };

    let clean = refused_before_the_build(allowed(), &r, &[&remote]);
    assert!(clean.contains("--allow-dirty"), "a clean tree: {clean}");

    std::fs::write(r.join("README.md"), "beachape\n").unwrap();
    let dirty = refused_before_the_build(to_origin(), &r, &[&remote]);
    assert!(dirty.starts_with("uncommitted changes;"), "{dirty}");
    let dirty_allowed = refused_before_the_build(allowed(), &r, &[&remote]);
    assert!(dirty_allowed.contains("--allow-dirty"), "{dirty_allowed}");

    let local = Options {
        push: false,
        ..allowed()
    };
    let note = note_of(publish(local, &r, fake_trunk));
    let versions = git(&r, &["show", "gh-pages:v/VERSIONS"]);
    assert!(versions.contains("-dirty-"), "{versions}");
    assert_eq!(git(&remote, &["branch", "--list", "gh-pages"]), "");
    assert!(
        is_no_push_hint(&note) && note.contains("uncommitted changes"),
        "{note}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// The note of a publish with `--no-push` that passed.
fn note_of(published: anyhow::Result<Option<String>>) -> String {
    assert!(
        matches!(published, Ok(Some(_))),
        "no note of a passed --no-push publish: {published:?}"
    );
    published.ok().flatten().unwrap_or_default()
}

/// Whether `note` says that the build must not go to the open repo, and
/// gives no command to push it.
fn is_no_push_hint(note: &str) -> bool {
    !note.contains("push later") && note.contains("must not go to the open repo")
}

/// Options of `--no-push` to `origin`.
fn local_to_origin() -> Options {
    Options {
        push: false,
        ..to_origin()
    }
}

/// The refs of the bare repo `bare`, each with its commit.
fn refs(bare: &Path) -> String {
    git(bare, &["for-each-ref", "--format=%(objectname) %(refname)"])
}

/// Runs a publish with `o` in `r` that the guard must refuse before the
/// build, and gives its error.  It checks that no build ran and that no
/// repo of `bare` changed.
fn refused_before_the_build(o: Options, r: &Path, bare: &[&Path]) -> String {
    let before: Vec<String> = bare.iter().map(|b| refs(b)).collect();
    let built = std::cell::Cell::new(false);
    let result = publish(o, r, |trunk| {
        built.set(true);
        fake_trunk(trunk)
    });
    let after: Vec<String> = bare.iter().map(|b| refs(b)).collect();
    assert!(result.is_err(), "the publish passed: {result:?}");
    assert!(!built.get(), "the build ran before the refusal");
    assert_eq!(after, before, "a bare repo changed");
    format!("{:#}", result.unwrap_err())
}

/// Makes a commit on top of HEAD in `r` that no branch holds, and checks
/// it out.  Gives the commit.
fn detach_on_a_new_commit(r: &Path) -> String {
    let side = git(
        r,
        &[
            "commit-tree",
            "HEAD^{tree}",
            "-p",
            "HEAD",
            "-m",
            "lloyd's side commit",
        ],
    );
    git(r, &["checkout", "-q", "--detach", &side]);
    side
}

/// The refusal of rule 4 for `head` at the push URL `url`.
fn not_public(head: &str, url: &str) -> String {
    format!("HEAD {head} is on no branch of {url}")
}

/// Case 2: an older commit of `main` is public, so it publishes, on top
/// of the remote's gh-pages.
#[test]
fn publish_takes_an_older_commit_of_main() {
    let root = scratch("publish-older");
    let (r, remote) = clean_repo_and_remote(&root);
    let older = git(&r, &["rev-parse", "HEAD"]);
    git(&r, &["commit", "-q", "--allow-empty", "-m", "newer"]);
    git(&r, &["push", "-q", remote.to_str().unwrap(), "main"]);
    let newer = git(&r, &["rev-parse", "HEAD"]);
    let tip = publish(to_origin(), &r, fake_trunk);
    assert!(tip.is_ok(), "{tip:?}");
    git(&r, &["checkout", "-q", "--detach", &older]);

    let published = publish(to_origin(), &r, fake_trunk);
    assert!(published.is_ok(), "{published:?}");
    assert_eq!(
        git(&remote, &["show", "gh-pages:v/VERSIONS"]),
        format!("{}\n{}", &older[..12], &newer[..12])
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Case 3: the tip of another branch of the open repo publishes, so a
/// preview of a pushed branch stays.
#[test]
fn publish_takes_the_tip_of_another_branch() {
    let root = scratch("publish-preview");
    let (r, remote) = clean_repo_and_remote(&root);
    git(&r, &["checkout", "-q", "-b", "acme-preview"]);
    git(&r, &["commit", "-q", "--allow-empty", "-m", "preview"]);
    git(
        &r,
        &["push", "-q", remote.to_str().unwrap(), "acme-preview"],
    );
    let head = git(&r, &["rev-parse", "HEAD"]);

    let published = publish(to_origin(), &r, fake_trunk);
    assert!(published.is_ok(), "{published:?}");
    assert_eq!(git(&remote, &["show", "gh-pages:v/VERSIONS"]), head[..12]);
    let _ = std::fs::remove_dir_all(&root);
}

/// A commit is public at a URL only when a branch there holds it.  A URL
/// that git cannot read fails the check.
#[test]
fn a_commit_is_public_only_where_a_branch_holds_it() {
    let root = scratch("public-at");
    let (r, remote) = clean_repo_and_remote(&root);
    let empty = root.join("empty.git");
    std::fs::create_dir_all(&empty).unwrap();
    git(&empty, &["init", "-q", "--bare"]);
    let first = git(&r, &["rev-parse", "HEAD"]);
    git(&r, &["commit", "-q", "--allow-empty", "-m", "newer"]);
    git(&r, &["push", "-q", remote.to_str().unwrap(), "main"]);
    let side = detach_on_a_new_commit(&r);
    let at = |url: &str, commit: &str| is_public_at(&r, url, commit).map_err(|err| err.to_string());

    assert_eq!(at(OPEN_REPO_URL, &first), Ok(true), "an ancestor of a tip");
    assert_eq!(at(OPEN_REPO_URL, &side), Ok(false), "on no branch");
    assert_eq!(at(empty.to_str().unwrap(), &first), Ok(false), "no branch");
    let nowhere = root.join("nowhere.git");
    let failed = at(nowhere.to_str().unwrap(), &first);
    assert!(
        failed
            .as_ref()
            .is_err_and(|err| err.starts_with("could not list the branches of")),
        "{failed:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Case 4: a commit on no branch of the open repo is not public.
#[test]
fn publish_refuses_a_commit_on_no_branch() {
    let root = scratch("publish-side");
    let (r, remote) = clean_repo_and_remote(&root);
    let side = detach_on_a_new_commit(&r);

    let refused = refused_before_the_build(to_origin(), &r, &[&remote]);
    assert!(
        refused.contains(&not_public(&side, OPEN_REPO_URL)),
        "{refused}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Case 6: the parent of the new commit and the kept builds come from the
/// fetch URL, so a fetch URL of another repo is refused, though the push
/// URL is the open repo's.
#[test]
fn publish_refuses_a_fetch_url_of_another_repo() {
    let root = scratch("publish-fetch-url");
    let (r, remote) = clean_repo_and_remote(&root);
    let acme = root.join("acme.git");
    std::fs::create_dir_all(&acme).unwrap();
    git(&acme, &["init", "-q", "--bare"]);
    git(&r, &["push", "-q", acme.to_str().unwrap(), "main"]);
    let acme_url = "https://github.com/acme/stemyla.git";
    remote_as(&r, "mixed", acme_url, &acme);
    git(&r, &["remote", "set-url", "--push", "mixed", OPEN_REPO_URL]);
    let mixed = Options {
        remote: "mixed".into(),
        ..to_origin()
    };

    let refused = refused_before_the_build(mixed, &r, &[&remote, &acme]);
    assert!(
        refused.starts_with(&format!(
            "xtask publish pushes only to the open repo {OPEN_REPO}; the remote mixed fetches from {acme_url}"
        )),
        "{refused}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Case 7: a push goes to each push URL, so HEAD must be public at each.
/// Here both URLs name the open repo, and git sends them to two bare
/// repos.  HEAD is the tip of `main` in one, and newer than `main` in the
/// other.
#[test]
fn publish_refuses_a_commit_that_one_push_url_lacks() {
    let root = scratch("publish-two-urls");
    let (r, remote) = clean_repo_and_remote(&root);
    let mirror = root.join("mirror.git");
    std::fs::create_dir_all(&mirror).unwrap();
    git(&mirror, &["init", "-q", "--bare"]);
    git(&r, &["push", "-q", mirror.to_str().unwrap(), "main"]);
    git(&r, &["commit", "-q", "--allow-empty", "-m", "newer"]);
    git(&r, &["push", "-q", remote.to_str().unwrap(), "main"]);
    let head = git(&r, &["rev-parse", "HEAD"]);
    let ssh_url = "git@github.com:lloydmeta/stemyla.git";
    git(&r, &["remote", "add", "both", OPEN_REPO_URL]);
    git(
        &r,
        &["config", "--add", "remote.both.pushurl", OPEN_REPO_URL],
    );
    git(&r, &["config", "--add", "remote.both.pushurl", ssh_url]);
    let rewrite = format!("url.{}.insteadOf", mirror.to_str().unwrap());
    git(&r, &["config", "--add", &rewrite, ssh_url]);
    let both = Options {
        remote: "both".into(),
        ..to_origin()
    };

    let refused = refused_before_the_build(both, &r, &[&remote, &mirror]);
    assert!(refused.contains(&not_public(&head, ssh_url)), "{refused}");
    let _ = std::fs::remove_dir_all(&root);
}

/// Case 8: a local `gh-pages` that the remote lacks can hold a build of
/// `--no-push`, so a publish that pushes refuses to build on it.
#[test]
fn publish_refuses_a_local_branch_that_the_remote_lacks() {
    let root = scratch("publish-local-branch");
    let (r, remote) = clean_repo_and_remote(&root);
    let built = publish(local_to_origin(), &r, fake_trunk);
    assert!(built.is_ok(), "{built:?}");

    let refused = refused_before_the_build(to_origin(), &r, &[&remote]);
    assert!(
        refused.contains("the remote origin has no gh-pages, but this clone has a local gh-pages")
            && refused.contains("git branch -D gh-pages"),
        "{refused}"
    );

    // When the remote has gh-pages, a local commit of --no-push on top of
    // it stops the fetch of the published branch, which is not forced.
    git(&r, &["branch", "-D", "gh-pages"]);
    let published = publish(to_origin(), &r, fake_trunk);
    assert!(published.is_ok(), "{published:?}");
    git(&r, &["commit", "-q", "--allow-empty", "-m", "newer"]);
    git(&r, &["push", "-q", remote.to_str().unwrap(), "main"]);
    let local_on_top = publish(local_to_origin(), &r, fake_trunk);
    assert!(local_on_top.is_ok(), "{local_on_top:?}");
    let diverged = refused_before_the_build(to_origin(), &r, &[&remote]);
    assert!(
        diverged.contains("could not update the local gh-pages from origin"),
        "{diverged}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Case 9: the check asks the remote, not a local branch of the same name.
#[test]
fn publish_refuses_a_local_commit_of_main() {
    let root = scratch("publish-local-main");
    let (r, remote) = clean_repo_and_remote(&root);
    git(&r, &["commit", "-q", "--allow-empty", "-m", "not pushed"]);
    let head = git(&r, &["rev-parse", "HEAD"]);

    let refused = refused_before_the_build(to_origin(), &r, &[&remote]);
    assert!(
        refused.contains(&not_public(&head, OPEN_REPO_URL)),
        "{refused}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Case 10: `--no-push` builds a commit on no branch, and gives no hint to
/// push it.
#[test]
fn a_local_publish_of_a_private_commit_gives_no_push_hint() {
    let root = scratch("publish-local-side");
    let (r, remote) = clean_repo_and_remote(&root);
    let side = detach_on_a_new_commit(&r);

    let note = note_of(publish(local_to_origin(), &r, fake_trunk));
    assert_eq!(git(&r, &["show", "gh-pages:v/VERSIONS"]), side[..12]);
    assert_eq!(git(&remote, &["branch", "--list", "gh-pages"]), "");
    assert!(
        is_no_push_hint(&note) && note.contains(&not_public(&side, OPEN_REPO_URL)),
        "{note}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Review round 1 (1-4, 1-5): with no gh-pages on the remote, a second
/// `--no-push` builds on the local gh-pages of the first, as rule 5 does not
/// run.  That local branch holds a build of a commit on no branch.  So the
/// note of the second build gives no push hint, though its HEAD is public.
#[test]
fn a_local_publish_on_a_local_only_branch_gives_no_push_hint() {
    let root = scratch("publish-local-stack");
    let (r, remote) = clean_repo_and_remote(&root);
    let tip = git(&r, &["rev-parse", "HEAD"]);
    let side = detach_on_a_new_commit(&r);
    let first = note_of(publish(local_to_origin(), &r, fake_trunk));
    assert!(is_no_push_hint(&first), "{first}");
    git(&r, &["checkout", "-q", "main"]);

    let second = note_of(publish(local_to_origin(), &r, fake_trunk));
    assert_eq!(
        git(&r, &["show", "gh-pages:v/VERSIONS"]),
        format!("{}\n{}", &tip[..12], &side[..12])
    );
    assert_eq!(git(&remote, &["branch", "--list", "gh-pages"]), "");
    assert!(
        is_no_push_hint(&second) && second.contains("the remote origin has no gh-pages"),
        "{second}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Review round 1 (1-2): a push URL that git cannot read does not stop a
/// `--no-push` build.  When the URL names the open repo, the note says that
/// it could not be checked.  A push URL `no_push` makes the build local
/// only.
#[test]
fn a_local_publish_with_a_push_url_that_git_cannot_read_still_builds() {
    let root = scratch("publish-local-no-push-url");
    let (r, remote) = clean_repo_and_remote(&root);
    let ssh_url = "git@github.com:lloydmeta/stemyla.git";
    git(&r, &["remote", "set-url", "--push", "origin", ssh_url]);
    let nowhere = format!("url.{}.insteadOf", root.join("nowhere.git").display());
    git(&r, &["config", "--add", &nowhere, ssh_url]);
    let head = git(&r, &["rev-parse", "HEAD"]);

    let note = note_of(publish(local_to_origin(), &r, fake_trunk));
    assert_eq!(git(&r, &["show", "gh-pages:v/VERSIONS"]), head[..12]);
    assert_eq!(git(&remote, &["branch", "--list", "gh-pages"]), "");
    assert!(
        is_no_push_hint(&note) && note.contains("could not check the push URLs of origin"),
        "{note}"
    );

    git(&r, &["branch", "-D", "gh-pages"]);
    git(&r, &["remote", "set-url", "--push", "origin", "no_push"]);
    let note = note_of(publish(local_to_origin(), &r, fake_trunk));
    assert!(
        !note.contains("push later") && note.contains("local only"),
        "{note}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Review round 2 (2-1): a `--no-push` through a remote that fetches from
/// another repo builds on that repo's gh-pages.  So its note gives no push
/// hint, though the push URL is the open repo's.
#[test]
fn a_local_publish_that_fetches_from_another_repo_gives_no_push_hint() {
    let root = scratch("publish-local-fetch-url");
    let (r, remote) = clean_repo_and_remote(&root);
    let acme = root.join("acme.git");
    std::fs::create_dir_all(&acme).unwrap();
    git(&acme, &["init", "-q", "--bare"]);
    let acme_url = "https://github.com/acme/stemyla.git";
    remote_as(&r, "acme", acme_url, &acme);
    let side = detach_on_a_new_commit(&r);
    let acme_only = Options {
        remote: "acme".into(),
        ..local_to_origin()
    };
    let built = publish(acme_only, &r, fake_trunk);
    assert!(built.is_ok(), "{built:?}");
    git(&r, &["push", "-q", "acme", "gh-pages"]);
    git(&r, &["branch", "-D", "gh-pages"]);
    git(&r, &["checkout", "-q", "main"]);
    git(&r, &["remote", "add", "mixed", acme_url]);
    git(&r, &["remote", "set-url", "--push", "mixed", OPEN_REPO_URL]);
    let mixed = Options {
        remote: "mixed".into(),
        ..local_to_origin()
    };

    let note = note_of(publish(mixed, &r, fake_trunk));
    assert!(
        git(&r, &["show", "gh-pages:v/VERSIONS"]).contains(&side[..12]),
        "the build is on top of the gh-pages of acme"
    );
    assert_eq!(git(&remote, &["branch", "--list", "gh-pages"]), "");
    assert!(
        is_no_push_hint(&note)
            && note.contains(&format!("the remote mixed fetches from {acme_url}")),
        "{note}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Review round 2 (2-1): when git cannot read the URLs of the remote, the
/// note gives no push hint.
#[test]
fn a_note_with_urls_that_git_cannot_read_gives_no_push_hint() {
    let root = scratch("note-no-urls");
    let missing = root.join("lloyd-has-no-repo-here");
    let head = "0123456789abcdef0123456789abcdef01234567";
    let note = no_push_note(
        &missing,
        &local_to_origin(),
        head,
        /* clean= */ true,
        /* on_local_only_branch= */ false,
    );
    assert!(
        is_no_push_hint(&note) && note.contains("could not read the URLs of origin"),
        "{note}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Review round 3 (3-2): a push URL of the open repo and a push URL `.`
/// together are not "local only", since a push sends the build to the open
/// repo too.
#[test]
fn a_local_publish_with_one_foreign_push_url_gives_no_push_hint() {
    let root = scratch("publish-local-two-push-urls");
    let (r, _) = clean_repo_and_remote(&root);
    git(
        &r,
        &["config", "--add", "remote.origin.pushurl", OPEN_REPO_URL],
    );
    git(&r, &["config", "--add", "remote.origin.pushurl", "."]);
    detach_on_a_new_commit(&r);

    let note = note_of(publish(local_to_origin(), &r, fake_trunk));
    assert!(
        is_no_push_hint(&note) && note.contains("the remote origin pushes to ."),
        "{note}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Review round 3 (3-3): `--allow-dirty` on a clean tree makes the same
/// build, so the note gives the push hint.
#[test]
fn a_local_publish_of_a_clean_tree_with_allow_dirty_gives_the_push_hint() {
    let root = scratch("publish-local-clean-allow-dirty");
    let (r, _) = clean_repo_and_remote(&root);
    let allowed = Options {
        allow_dirty: true,
        ..local_to_origin()
    };

    let note = publish(allowed, &r, fake_trunk).map_err(|err| err.to_string());
    assert_eq!(
        note,
        Ok(Some(
            "push later with: git push origin gh-pages".to_string()
        ))
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Review round 3 (3-1): an edit of a tracked file, or a commit, while the
/// build runs stops the publish before its commit and its push.
#[test]
fn a_change_during_the_build_stops_the_publish() {
    let root = scratch("publish-change-during-build");
    let (r, remote) = clean_repo_and_remote(&root);
    let edit = |trunk: Command| {
        fake_trunk(trunk)?;
        std::fs::write(r.join("README.md"), "beachape\n")?;
        Ok(())
    };
    let commit = |trunk: Command| {
        fake_trunk(trunk)?;
        git(&r, &["commit", "-q", "--allow-empty", "-m", "acme"]);
        Ok(())
    };
    let before = refs(&remote);
    let changed = "HEAD or a tracked file changed during the build";

    let edited = publish(to_origin(), &r, edit).map_err(|err| err.to_string());
    assert!(
        edited.as_ref().is_err_and(|err| err.starts_with(changed)),
        "an edit: {edited:?}"
    );
    git(&r, &["checkout", "-q", "--", "README.md"]);
    let committed = publish(to_origin(), &r, commit).map_err(|err| err.to_string());
    assert!(
        committed
            .as_ref()
            .is_err_and(|err| err.starts_with(changed)),
        "a commit: {committed:?}"
    );
    assert_eq!(refs(&remote), before, "the bare repo changed");
    assert_eq!(git(&r, &["branch", "--list", "gh-pages"]), "");

    git(&r, &["reset", "-q", "--hard", "HEAD~1"]);
    let local = publish(local_to_origin(), &r, edit).map_err(|err| err.to_string());
    assert!(
        local.as_ref().is_err_and(|err| err.starts_with(changed)),
        "an edit with --no-push: {local:?}"
    );
    assert_eq!(git(&r, &["branch", "--list", "gh-pages"]), "");
    let _ = std::fs::remove_dir_all(&root);
}

/// Review rounds 4 and 5 (4-1, 5-2): a further edit of a file that has
/// changes already, while the build runs, never gives the push hint.  A
/// stricter check after the build can stop the publish with an error.
#[test]
fn a_further_edit_of_a_changed_file_never_gives_the_push_hint() {
    let root = scratch("publish-further-edit");
    let (r, remote) = clean_repo_and_remote(&root);
    std::fs::write(r.join("README.md"), "beachape\n").unwrap();
    let edit_again = |trunk: Command| {
        fake_trunk(trunk)?;
        std::fs::write(r.join("README.md"), "acme\n")?;
        Ok(())
    };
    let allowed = Options {
        allow_dirty: true,
        ..local_to_origin()
    };

    let published = publish(allowed, &r, edit_again);
    assert!(
        published.as_ref().map_or(true, |note| note
            .as_deref()
            .is_some_and(|note| is_no_push_hint(note) && note.contains("uncommitted changes"))),
        "{published:?}"
    );
    assert_eq!(git(&remote, &["branch", "--list", "gh-pages"]), "");
    let _ = std::fs::remove_dir_all(&root);
}

/// Review round 1 (1-10): the offline publish with `--remote .` gives no
/// command to push, since its build is local only.
#[test]
fn an_offline_publish_gives_no_push_hint() {
    let root = scratch("publish-offline-note");
    let (r, _) = clean_repo_and_remote(&root);
    let offline = Options {
        remote: ".".into(),
        ..local_to_origin()
    };

    let note = note_of(publish(offline, &r, fake_trunk));
    assert!(
        !note.contains("push later") && note.contains("local only"),
        "{note}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Review round 1 (1-3): a clone that does not have the newest `main` still
/// publishes an older commit of it, since the check fetches the branch tips.
/// A fetch by URL moves no remote-tracking ref, also with no `--refmap=`.
/// So the assert on the refs is a guard only.
#[test]
fn a_stale_clone_publishes_an_older_commit_of_main() {
    let root = scratch("publish-stale");
    let (r, remote) = clean_repo_and_remote(&root);
    let older = git(&r, &["rev-parse", "HEAD"]);
    let other = root.join("other");
    git(
        &root,
        &[
            "clone",
            "-q",
            "--branch",
            "main",
            remote.to_str().unwrap(),
            other.to_str().unwrap(),
        ],
    );
    git(&other, &["commit", "-q", "--allow-empty", "-m", "newer"]);
    git(&other, &["push", "-q", "origin", "main"]);
    let newer = git(&other, &["rev-parse", "HEAD"]);
    git(&r, &["update-ref", "refs/remotes/origin/main", &older]);

    let local_refs = |r: &Path| git(r, &["for-each-ref", "--format=%(objectname) %(refname)"]);
    let before = local_refs(&r);
    let public = is_public_at(&r, OPEN_REPO_URL, &older).map_err(|err| err.to_string());
    assert_eq!(public, Ok(true));
    assert_eq!(
        local_refs(&r),
        before,
        "a branch or a remote-tracking ref moved"
    );
    assert_ne!(older, newer);

    let published = publish(to_origin(), &r, fake_trunk);
    assert!(published.is_ok(), "{published:?}");
    assert_eq!(git(&remote, &["show", "gh-pages:v/VERSIONS"]), older[..12]);
    let _ = std::fs::remove_dir_all(&root);
}

/// Case 11: `--no-push` of a clean commit of `main` gives the push hint.
#[test]
fn a_local_publish_of_a_public_commit_gives_the_push_hint() {
    let root = scratch("publish-local-main-tip");
    let (r, remote) = clean_repo_and_remote(&root);

    let note = publish(local_to_origin(), &r, fake_trunk).map_err(|err| err.to_string());
    assert_eq!(
        note,
        Ok(Some(
            "push later with: git push origin gh-pages".to_string()
        ))
    );
    assert_eq!(git(&remote, &["branch", "--list", "gh-pages"]), "");
    let _ = std::fs::remove_dir_all(&root);
}

/// Cases 13 and 12: with `--skip-if-behind main`, a HEAD on no branch of
/// the remote is skipped with `Ok`, before the check that HEAD is public.
/// Then the tip of `main` publishes.
#[test]
fn publish_skips_a_commit_that_is_not_on_the_source_branch() {
    let root = scratch("publish-behind");
    let (r, remote) = clean_repo_and_remote(&root);
    git(&r, &["commit", "-q", "--allow-empty", "-m", "not pushed"]);
    let behind = Options {
        skip_if_behind: Some("main".into()),
        ..to_origin()
    };

    let skipped = publish(behind, &r, no_trunk);
    assert!(skipped.is_ok(), "{skipped:?}");
    assert_eq!(
        git(&remote, &["branch", "--list", "gh-pages"]),
        "",
        "nothing is published"
    );

    git(&r, &["push", "-q", remote.to_str().unwrap(), "main"]);
    let tip = Options {
        skip_if_behind: Some("main".into()),
        ..to_origin()
    };
    let published = publish(tip, &r, fake_trunk);
    assert!(published.is_ok(), "{published:?}");
    let id = git(&r, &["rev-parse", "HEAD"])[..12].to_string();
    assert_eq!(git(&remote, &["show", "gh-pages:v/VERSIONS"]), id);
    let _ = std::fs::remove_dir_all(&root);
}

/// The guard of the open repo: a forked repo's publish never pushes.
#[test]
fn only_a_url_of_the_open_repo_is_the_open_repo() {
    let open = [
        "https://github.com/lloydmeta/stemyla",
        "https://github.com/lloydmeta/stemyla.git",
        "https://github.com/lloydmeta/stemyla/",
        "https://GitHub.com/LloydMeta/Stemyla.git",
        "git@github.com:lloydmeta/stemyla.git",
        "git@github.com:lloydmeta/stemyla",
        "ssh://git@github.com/lloydmeta/stemyla.git",
    ];
    for url in open {
        assert!(names_open_repo(url), "{url}");
    }
    let other = [
        "https://github.com/acme/stemyla.git",
        "https://github.com/lloydmeta/stemyla-acme.git",
        "https://github.com/lloydmeta/acme-stemyla.git",
        "https://github.com/lloydmeta/stemyla/acme",
        "https://github.com/lloydmeta/stemyla.git.git",
        "https://github.com.acme.example/lloydmeta/stemyla.git",
        "https://acme.example/lloydmeta/stemyla.git",
        "http://github.com/lloydmeta/stemyla.git",
        "git@acme.example:lloydmeta/stemyla.git",
        "/tmp/lloydmeta/stemyla.git",
        "origin",
        ".",
        "",
    ];
    for url in other {
        assert!(!names_open_repo(url), "{url}");
    }
}

/// A publish refuses each push that can go to another repo, before the
/// build, and a refused publish leaves the remote as it was.  `--no-push`
/// still runs with any remote.
#[test]
fn publish_pushes_only_to_the_open_repo() {
    let root = scratch("publish-open-repo");
    let (r, remote) = clean_repo_and_remote(&root);
    remote_as(&r, "acme", "https://github.com/acme/stemyla.git", &remote);
    git(&r, &["remote", "add", "beachape", OPEN_REPO_URL]);
    git(
        &r,
        &[
            "remote",
            "set-url",
            "--push",
            "beachape",
            "git@github.com:acme/stemyla.git",
        ],
    );
    git(&r, &["remote", "add", "both", OPEN_REPO_URL]);
    git(
        &r,
        &[
            "remote",
            "set-url",
            "--add",
            "--push",
            "both",
            OPEN_REPO_URL,
        ],
    );
    git(
        &r,
        &[
            "remote",
            "set-url",
            "--add",
            "--push",
            "both",
            "https://github.com/acme/stemyla.git",
        ],
    );
    let foreign_first = "https://github.com/acme/stemyla-first.git";
    git(&r, &["remote", "add", "first", foreign_first]);
    git(
        &r,
        &[
            "remote",
            "set-url",
            "--add",
            "--push",
            "first",
            foreign_first,
        ],
    );
    git(
        &r,
        &[
            "remote",
            "set-url",
            "--add",
            "--push",
            "first",
            OPEN_REPO_URL,
        ],
    );
    git(&r, &["remote", "add", "urls", foreign_first]);
    git(&r, &["config", "--add", "remote.urls.url", OPEN_REPO_URL]);
    git(&r, &["remote", "add", "urls-last", OPEN_REPO_URL]);
    git(
        &r,
        &["config", "--add", "remote.urls-last.url", foreign_first],
    );
    let to = |remote: &str| Options {
        remote: remote.into(),
        ..to_origin()
    };
    let refusals = [
        ("acme", "https://github.com/acme/stemyla.git"),
        ("beachape", "git@github.com:acme/stemyla.git"),
        ("both", "https://github.com/acme/stemyla.git"),
        ("first", foreign_first),
        ("urls", foreign_first),
        ("urls-last", foreign_first),
        (remote.to_str().unwrap(), remote.to_str().unwrap()),
    ];
    for (name, url) in refusals {
        let refused = publish(to(name), &r, no_trunk);
        let wanted = format!(
            "xtask publish pushes only to the open repo lloydmeta/stemyla; the remote {name} pushes to {url}"
        );
        assert!(
            refused
                .as_ref()
                .is_err_and(|err| err.to_string().starts_with(&wanted)),
            "{name}: {refused:?}"
        );
    }
    assert_eq!(git(&remote, &["branch", "--list", "gh-pages"]), "");

    let local = Options {
        push: false,
        ..to("acme")
    };
    let built = publish(local, &r, fake_trunk);
    assert!(built.is_ok(), "{built:?}");
    assert_eq!(git(&remote, &["branch", "--list", "gh-pages"]), "");
    assert!(!git(&r, &["show", "gh-pages:v/VERSIONS"]).is_empty());

    // The open remote has no gh-pages, so a push does not build on the
    // local one of --no-push.
    git(&r, &["branch", "-D", "gh-pages"]);
    let published = publish(to_origin(), &r, fake_trunk);
    assert!(published.is_ok(), "{published:?}");
    assert_eq!(
        git(&remote, &["show", "gh-pages:v/VERSIONS"]),
        git(&r, &["show", "gh-pages:v/VERSIONS"])
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_failed_build_publishes_nothing() {
    let root = scratch("publish-failed");
    let (r, remote) = clean_repo_and_remote(&root);
    let failed = publish(to_origin(), &r, |_| anyhow::bail!("lloyd's trunk failed"));
    assert!(
        failed
            .as_ref()
            .is_err_and(|err| err.to_string() == "lloyd's trunk failed"),
        "{failed:?}"
    );
    assert_eq!(git(&remote, &["branch", "--list", "gh-pages"]), "");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_trunk_command_builds_the_app_into_the_build_folder() {
    let repo = Path::new("/lloyd/stemyla");
    let dist = Path::new("/lloyd/stemyla/target/pages/v/aaaaaaaaaaaa");
    let trunk = trunk_command(repo, "/stemyla/v/aaaaaaaaaaaa/", dist, "aaaaaaaaaaaa");
    assert_eq!(trunk.get_program(), "trunk");
    let args: Vec<_> = trunk.get_args().collect();
    assert_eq!(
        args,
        [
            "build",
            "--release",
            "--public-url",
            "/stemyla/v/aaaaaaaaaaaa/",
            "--dist",
            dist.to_str().unwrap()
        ]
    );
    assert_eq!(trunk.get_current_dir(), Some(repo.join("app").as_path()));
    let envs: Vec<_> = trunk.get_envs().collect();
    assert_eq!(
        envs,
        [(
            std::ffi::OsStr::new("STEMYLA_BUILD_ID"),
            Some(std::ffi::OsStr::new("aaaaaaaaaaaa"))
        )]
    );
}

#[test]
fn a_trunk_run_fails_when_its_command_fails() {
    assert!(run_trunk(Command::new("true")).is_ok());
    let failed = run_trunk(Command::new("false"));
    assert!(
        failed
            .as_ref()
            .is_err_and(|err| err.to_string().starts_with("trunk build failed")),
        "{failed:?}"
    );
    let missing = run_trunk(Command::new("/lloyd/no-such-trunk"));
    assert!(
        missing
            .as_ref()
            .is_err_and(|err| err.to_string().starts_with("could not run trunk")),
        "{missing:?}"
    );
}

/// An unreachable remote fails with a hint, and `--remote .` publishes
/// locally without a network, building on the previous local publish.
#[test]
fn publishes_offline_with_the_repository_as_remote() {
    let root = scratch("offline");
    identity();
    let r = repo(&root);
    let away = Options::parse(&[
        "--no-push".into(),
        "--remote".into(),
        root.join("nowhere.git").to_str().unwrap().into(),
    ])
    .unwrap();
    let id = "aaaaaaaaaaa1";
    let err = deploy(&r, &versioned_site(&root, id, "v1"), &away, id, "p").unwrap_err();
    assert!(format!("{err:#}").contains("pass --remote ."), "{err:#}");

    let local = Options::parse(&[
        "--no-push".into(),
        "--remote".into(),
        ".".into(),
        "--branch".into(),
        "gh-pages-local".into(),
    ])
    .unwrap();
    for id in ["aaaaaaaaaaa1", "aaaaaaaaaaa2"] {
        deploy(&r, &versioned_site(&root, id, "v1"), &local, id, id)
            .unwrap()
            .unwrap();
    }
    assert_eq!(
        git(&r, &["show", "gh-pages-local:v/VERSIONS"]),
        "aaaaaaaaaaa2\naaaaaaaaaaa1"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn checks_the_build_names_its_id() {
    let root = scratch("check-id");
    let id = "aaaaaaaaaaaa";
    let build = versioned_site(&root, id, "v1").join("v").join(id);
    check_build_id(&build, id).unwrap();
    let err = check_build_id(&build, "bbbbbbbbbbbb").unwrap_err();
    assert!(err.to_string().contains("app_bg.wasm"), "{err}");
    let dirty = "aaaaaaaaaaaa-dirty-1792195200";
    assert!(
        check_build_id(&build, dirty).is_err(),
        "a dirty id is not its commit's"
    );
    assert!(check_build_id(&build, "").is_err(), "an empty id");
    std::fs::write(build.join("app_bg.wasm"), format!("x{dirty}x")).unwrap();
    assert!(
        check_build_id(&build, id).is_err(),
        "a dirty build is not its commit's clean build"
    );
    check_build_id(&build, dirty).unwrap();
    std::fs::write(build.join("app_bg.wasm"), format!("x{dirty}x{id}")).unwrap();
    check_build_id(&build, id).unwrap();

    std::fs::write(build.join("app_bg.wasm"), "v1").unwrap();
    assert!(
        check_build_id(&build, id).is_err(),
        "only the app's wasm counts, though the worker's names the id"
    );
    std::fs::remove_file(build.join("app_bg.wasm")).unwrap();
    assert!(check_build_id(&build, id).is_err(), "no wasm");
    let _ = std::fs::remove_dir_all(&root);
}

/// The name of the job that `line` starts, if it starts one: a line under
/// `jobs:` with an indent of two spaces, a name (maybe in quotes) and a
/// colon, and maybe a comment.
fn job_name(line: &str) -> Option<&str> {
    if !line.starts_with("  ") || line.starts_with("   ") {
        return None;
    }
    let code = line.split_once('#').map_or(line, |(code, _)| code);
    let name = code
        .trim()
        .strip_suffix(':')?
        .trim_matches(|c| c == '"' || c == '\'');
    let is_name = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    is_name.then_some(name)
}

/// The jobs of a workflow, each with its name and the lines after it, up
/// to the next job.
fn ci_jobs(ci: &str) -> Vec<(&str, Vec<&str>)> {
    let Some((_, jobs)) = ci.split_once("\njobs:\n") else {
        return Vec::new();
    };
    let mut found: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in jobs.lines() {
        match (job_name(line), found.last_mut()) {
            (Some(name), _) => found.push((name, Vec::new())),
            (None, Some((_, lines))) => lines.push(line),
            (None, None) => {}
        }
    }
    found
}

/// The jobs that run only in the open repo: a fork skips them.
const OPEN_REPO_JOBS: [&str; 2] = ["macos", "publish"];

/// Each job of [`OPEN_REPO_JOBS`] whose job-level `if:` does not start
/// with the guard of the open repo, as one clause.  The rest of the line
/// can add clauses with `&&` only: `guard && a || b` runs when `b` holds.
/// The `if:` is one line, because YAML folds a more-indented next line
/// into its value.
fn open_repo_guard_problems(ci: &str) -> Vec<String> {
    let guard = format!("    if: github.repository == '{OPEN_REPO}'");
    let jobs = ci_jobs(ci);
    OPEN_REPO_JOBS
        .iter()
        .filter(|wanted| {
            let lines = jobs
                .iter()
                .find(|(name, _)| name == *wanted)
                .map(|(_, lines)| lines.as_slice())
                .unwrap_or_default();
            !lines.iter().enumerate().any(|(at, line)| {
                let one_line = lines
                    .get(at + 1)
                    .is_none_or(|next| !next.starts_with("     "));
                one_line
                    && line.strip_prefix(guard.as_str()).is_some_and(|rest| {
                        rest.is_empty() || (rest.starts_with(" && ") && !rest.contains("||"))
                    })
            })
        })
        .map(|job| format!("{job} has no guard of the open repo"))
        .collect()
}

/// A fork skips the jobs `macos` and `publish`; the open repo runs them.
#[test]
fn only_the_open_repo_runs_macos_and_publish() {
    let ci = include_str!("../../.github/workflows/ci.yml");
    assert_eq!(open_repo_guard_problems(ci), Vec::<String>::new());

    let sample = "on: push\njobs:\n\
                  \x20 fmt:\n    runs-on: x\n\
                  \x20 macos:\n    if: github.repository == 'lloydmeta/stemyla'\n    runs-on: y\n\
                  \x20 publish:\n    needs: [fmt, macos]\n    if: github.repository == 'lloydmeta/stemyla' && github.event_name == 'push'\n";
    assert_eq!(open_repo_guard_problems(sample), Vec::<String>::new());
    let unguarded = [
        (
            "    if: github.repository == 'lloydmeta/stemyla'\n    runs-on: y",
            "    runs-on: y",
            "macos",
        ),
        (
            "github.repository == 'lloydmeta/stemyla' && github.event_name",
            "github.event_name",
            "publish",
        ),
        (
            "github.repository == 'lloydmeta/stemyla' && github.event_name",
            "github.repository == 'acme/stemyla' && github.event_name",
            "publish",
        ),
        (
            "github.repository == 'lloydmeta/stemyla' && github.event_name",
            "github.repository == 'lloydmeta/stemyla' || github.event_name",
            "publish",
        ),
        (
            "github.event_name == 'push'\n",
            "github.event_name == 'push' || true\n",
            "publish",
        ),
        (
            "github.event_name == 'push'\n",
            "github.event_name == 'push'\n      || true\n",
            "publish",
        ),
        (
            "github.repository == 'lloydmeta/stemyla'\n    runs-on: y",
            "github.repository == 'lloydmeta/stemyla-acme'\n    runs-on: y",
            "macos",
        ),
        (
            "    if: github.repository == 'lloydmeta/stemyla'\n    runs-on: y",
            "    runs-on: y\n    steps:\n      - if: github.repository == 'lloydmeta/stemyla'\n        run: z",
            "macos",
        ),
    ];
    for (from, to, job) in unguarded {
        assert_eq!(
            open_repo_guard_problems(&sample.replace(from, to)),
            [format!("{job} has no guard of the open repo")],
            "{to}"
        );
    }
}

/// Each way that `publish` can run without a pass of each other job: a
/// job that its one-line `needs` does not name, or a status function in
/// it, which can run it after a failure.  Also a `continue-on-error` or the
/// `continue_on_error` input of an action in a job that it needs, which can
/// make a failure a pass.  Each rule reads text, not YAML, so it refuses
/// each such word wherever it is in the job, in a step of the job too.
fn publish_gate_problems(ci: &str) -> Vec<String> {
    let jobs = ci_jobs(ci);
    let Some((_, publish)) = jobs.iter().find(|(name, _)| *name == "publish") else {
        return vec!["no publish job".to_string()];
    };
    let needed: Vec<&str> = publish
        .iter()
        .find_map(|line| line.strip_prefix("    needs: ["))
        .and_then(|needs| needs.strip_suffix(']'))
        .map(|needs| needs.split(',').map(str::trim).collect())
        .unwrap_or_default();
    let missing = jobs
        .iter()
        .filter(|(name, _)| *name != "publish" && !needed.contains(name))
        .map(|(name, _)| format!("publish does not need {name}"));
    let after_failure = publish
        .iter()
        .filter(|line| {
            ["always()", "success()", "failure()", "cancelled()"]
                .iter()
                .any(|status| line.contains(status))
        })
        .map(|line| format!("publish has a status function: {}", line.trim()));
    let failure_is_pass = jobs
        .iter()
        .filter(|(name, _)| needed.contains(name))
        .filter(|(_, lines)| {
            lines.iter().any(|line| {
                line.contains("continue-on-error") || line.contains("continue_on_error")
            })
        })
        .map(|(name, _)| format!("{name} has continue-on-error"));
    missing
        .chain(after_failure)
        .chain(failure_is_pass)
        .collect()
}

/// The site is published only from a commit that passed every check of CI,
/// the Safari tests of the `macos` job too (VERIFY-1).
#[test]
fn publish_waits_for_every_other_ci_job() {
    let ci = include_str!("../../.github/workflows/ci.yml");
    assert_eq!(publish_gate_problems(ci), Vec::<String>::new());

    let sample = "on: push\njobs:\n\
                  \x20 fmt:\n    runs-on: x\n\
                  \x20 # a comment line:\n\
                  \x20 macos: # Safari\n    steps:\n      - run: y\n      - if: failure()\n        run: z\n\
                  \x20 publish:\n    needs: [fmt, macos]\n    if: github.event_name == 'push'\n";
    assert_eq!(
        publish_gate_problems(sample),
        Vec::<String>::new(),
        "a step's own if: failure() is no problem"
    );
    assert_eq!(
        publish_gate_problems(&sample.replace("[fmt, macos]", "[fmt]")),
        ["publish does not need macos"]
    );
    for status in [
        "always() && ",
        "!cancelled() && ",
        "failure() || ",
        "success() || needs.macos.result == 'failure' || ",
        ">-\n      always() && ",
    ] {
        let runs_anyway = sample.replace("if: github", &format!("if: {status}github"));
        let problems = publish_gate_problems(&runs_anyway);
        assert_eq!(problems.len(), 1, "{status}: {problems:?}");
        assert!(
            problems[0].starts_with("publish has a status function: "),
            "{problems:?}"
        );
    }
    let if_after_steps = sample.replace(
        "    if: github",
        "    steps:\n      - run: p\n    if: always() && github",
    );
    assert_eq!(
        publish_gate_problems(&if_after_steps),
        ["publish has a status function: if: always() && github.event_name == 'push'"],
        "a job-level if: after the steps"
    );
    let job_ignores = sample.replace(
        "  macos: # Safari\n",
        "  macos: # Safari\n    continue-on-error: true\n",
    );
    assert_eq!(
        publish_gate_problems(&job_ignores),
        ["macos has continue-on-error"]
    );
    let step_ignores = sample.replace(
        "      - run: y\n",
        "      - run: y\n        continue-on-error: true\n",
    );
    assert_eq!(
        publish_gate_problems(&step_ignores),
        ["macos has continue-on-error"]
    );
    let first_key_ignores = sample.replace(
        "      - run: y\n",
        "      - continue-on-error: true\n        run: y\n",
    );
    assert_eq!(
        publish_gate_problems(&first_key_ignores),
        ["macos has continue-on-error"]
    );
    let action_ignores = sample.replace(
        "      - run: y\n",
        "      - uses: nick-fields/retry@v4\n        with:\n          continue_on_error: true\n",
    );
    assert_eq!(
        publish_gate_problems(&action_ignores),
        ["macos has continue-on-error"]
    );
    let quoted = sample.replace(
        "  publish:",
        "  \"deploy-preview\":\n    runs-on: x\n  publish:",
    );
    assert_eq!(
        publish_gate_problems(&quoted),
        ["publish does not need deploy-preview"]
    );
    let needs_after_publish = sample.replace(
        "    needs: [fmt, macos]\n",
        "    runs-on: x\n  later:\n    needs: [fmt, macos]\n",
    );
    assert_eq!(
        publish_gate_problems(&needs_after_publish),
        [
            "publish does not need fmt",
            "publish does not need macos",
            "publish does not need later",
        ],
        "the needs of a later job are not those of publish"
    );
    assert_eq!(
        publish_gate_problems(&sample.replace("  publish:", "  deploy:")),
        ["no publish job"]
    );
}

/// The share image's URL names no build, so each publish puts the newest
/// build's copy at the root, where `og:image` points.
#[test]
fn the_root_share_image_is_the_newest_build_s() {
    let root = scratch("share-image");
    identity();
    let r = repo(&root);
    for (id, version) in [("aaaaaaaaaaaa", "v1"), ("bbbbbbbbbbbb", "v2")] {
        let site = versioned_site(&root, id, version);
        deploy(&r, &site, &no_push(&root), id, &format!("Publish {id}"))
            .unwrap()
            .unwrap();
        assert_eq!(
            git(&r, &["show", &format!("gh-pages:{}", brand::OG_PNG)]),
            format!("{} {version}", brand::OG_PNG)
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn finds_each_preloaded_snippet() {
    let head = concat!(
        r#"<link rel="modulepreload" href="/v/a/app.js" crossorigin="anonymous">"#,
        r#"<link rel="preload" href="/v/a/app_bg.wasm" crossorigin="anonymous" as="fetch" type="application/wasm">"#,
        r#"<link rel="modulepreload" href="/v/a/snippets/stem-worker-2138b2cf792743e3/inline1.js" crossorigin="anonymous">"#,
        r#"<link rel="icon" href="/v/a/snippets/icon.svg">"#,
        r#"<link rel="modulepreload" href="/v/a/snippets/app-0cd1cead3f0174fd/inline9.js" crossorigin="anonymous">"#,
    );
    assert_eq!(
        snippet_preloads(head),
        [
            "/v/a/snippets/stem-worker-2138b2cf792743e3/inline1.js",
            "/v/a/snippets/app-0cd1cead3f0174fd/inline9.js"
        ]
    );
    assert_eq!(
        snippet_preloads(
            &head[..head
                .find("<link rel=\"modulepreload\" href=\"/v/a/snippets")
                .unwrap()]
        ),
        Vec::<&str>::new()
    );
}

#[test]
fn finds_the_preloads_of_the_app() {
    let js = r#"<link rel="modulepreload" href="/v/a/app.js" crossorigin="anonymous">"#;
    let wasm = r#"<link rel="preload" href="/v/a/app_bg.wasm" crossorigin="anonymous" as="fetch" type="application/wasm">"#;
    assert!(preloads_app(&format!("{js}{wasm}"), "/v/a/"));
    assert!(!preloads_app(js, "/v/a/"), "no wasm preload");
    assert!(!preloads_app(wasm, "/v/a/"), "no module preload");
    assert!(!preloads_app(&format!("{js}{wasm}"), "/"), "another base");
}
