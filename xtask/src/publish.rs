//! `xtask publish`: build the web app for GitHub Pages and commit it to the
//! `gh-pages` branch, then push that branch.
//!
//! ```text
//! cargo run -p xtask --release -- publish [--public-url /stemyla/] [--remote origin]
//!                                         [--branch gh-pages] [--no-push] [--allow-dirty]
//!                                         [--skip-if-behind main]
//! ```
//!
//! Every build lives in its own folder, `v/<id>/`, which is written once
//! and never changed.  The CDN in front of the site may let browsers keep
//! `.js` files for a month but `.wasm` files for ten minutes, so a file
//! name reused across builds can pair one build's wasm-bindgen glue with
//! another's wasm.  Only the root `index.html` and `og.png` change in
//! place.  The page is the newest build's, and its `<base href>` points into
//! that build's folder.  The share image needs a URL that stays the same
//! across builds, since a site that shows a link may keep it for days.
//!
//! ```text
//! .nojekyll
//! index.html          the newest build's page
//! og.png              the newest build's share image, where og:image points
//! v/VERSIONS          the kept build ids, newest first
//! v/<id>/index.html   that build's page
//! v/<id>/app.js, app_bg.wasm, stem-worker*.{js,wasm}, decode-worker*.{js,wasm}, write-worker*.{js,wasm},
//! encode-worker*.{js,wasm}, snippets/…
//! v/<id>/icon.svg, favicon.ico, apple-touch-icon.png, og.png   from `xtask brand`
//! ```
//!
//! Steps:
//! 1. Checks the content before the build.  A publish that pushes must put
//!    on the open repo, lloydmeta/stemyla, only builds of public commits.
//!    Each build must go on top of the open repo's own branch.  The checks
//!    stop a mistake, such as a publish from a checkout of a fork, within
//!    the limits below.  In this order:
//!    * each fetch URL and each push URL of the remote names the open repo
//!      ([`refuse_foreign_push`]);
//!    * `--allow-dirty` is refused;
//!    * uncommitted changes are refused, so every published site maps to a
//!      commit;
//!    * with `--skip-if-behind <branch>` (used by CI), HEAD is skipped
//!      unless it is that branch's tip on the remote, or a commit of the
//!      branch newer than the published build.  So a re-run of an old CI
//!      run cannot roll the site back (see [`skip_reason`]);
//!    * HEAD is on a branch at each push URL ([`refuse_private_head`]);
//!    * the remote has the publish branch, or this clone has no local
//!      branch of that name.  A local branch can hold a build of
//!      `--no-push`.
//!
//!    `--no-push` runs only two of these checks: uncommitted changes,
//!    which `--allow-dirty` turns off, and `--skip-if-behind`.  The limits:
//!    the checks read the configured URLs, before git's `insteadOf`
//!    rewrites.  The check of changes reads git's view of tracked files.
//!    An untracked or ignored file can still change a build.  So can a
//!    file marked skip-worktree or assume-unchanged, and config or
//!    environment outside the repo.  The build id is the commit's
//!    12-character hash.  A dirty tree adds `-dirty-<unix seconds>`.
//! 2. `trunk build --release --public-url <url>v/<id>/` into
//!    `target/pages/v/<id>`, with `STEMYLA_BUILD_ID=<id>` so the About menu
//!    shows the id and links to its commit.  It removes Trunk's lock file
//!    ([`TRUNK_LOCK`]) from the build, and checks the result: the page,
//!    the wasm modules and loaders of the app and its three workers, no
//!    lock file, the base and asset paths under the build's URL, the preloads of `app.js` and
//!    `app_bg.wasm` and of no wasm-bindgen snippet (decision 0037), and
//!    the id in the app's wasm.  Then it compares HEAD and the lines of
//!    `git status --porcelain --untracked-files=no` with their values
//!    before the build.  A change of HEAD, or a change in those lines,
//!    stops the publish before any commit or push.  A change that is undone
//!    before the build ends passes this check, also for a push.  An edit
//!    that leaves those lines the same passes it too.
//! 3. Fetches the branch from the remote if it exists there.  Then adds the
//!    newest [`KEPT_BUILDS`] builds: the new one, and the older ones from
//!    the branch, byte for byte.  A build id the branch has ever published
//!    keeps its published copy, even if it was pruned since (so the clone
//!    must not be shallow, and the branch's history must never be
//!    rewritten).  Older builds are dropped.  Writes the root
//!    `index.html` and `og.png`, `v/VERSIONS` and `.nojekyll`, and checks the new id's
//!    build again (it may be the published copy).
//! 4. Commits the result as the branch's whole content, with the previous
//!    publish as parent.  This uses git's plumbing (temporary indexes,
//!    `read-tree`, `checkout-index`, `write-tree`, `commit-tree`,
//!    `update-ref`), so the working tree, the index and the checked-out
//!    branch are never touched and no hooks run.  Nothing is committed when
//!    the result is identical to what is already published.
//! 5. `git push <remote> <branch>` unless `--no-push`.  After `--no-push`,
//!    [`publish`] gives a note ([`no_push_note`]).  The note holds the
//!    command to push only for a clean tree.  The checks of the URLs, of
//!    HEAD and of the local branch must also pass for a push.
//!
//! Only Cargo, Trunk and git are involved: no non-Rust build steps.

use crate::brand;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// How many builds `v/` keeps, the new one included.  The root page may be
/// cached for 600 s, so a browser can ask for the previous build's files
/// for ten minutes after a publish; three leaves room for two publishes
/// close together.
pub const KEPT_BUILDS: usize = 3;

pub struct Options {
    pub public_url: String,
    pub remote: String,
    pub branch: String,
    pub push: bool,
    pub allow_dirty: bool,
    /// Publish HEAD only if it is this branch's tip on the remote, or on it
    /// and newer than the published build (see [`skip_reason`]).
    pub skip_if_behind: Option<String>,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Self> {
        let mut o = Options {
            public_url: "/stemyla/".into(),
            remote: "origin".into(),
            branch: "gh-pages".into(),
            push: true,
            allow_dirty: false,
            skip_if_behind: None,
        };
        let mut it = args.iter();
        while let Some(a) = it.next() {
            let mut value = |name: &str| {
                it.next()
                    .cloned()
                    .with_context(|| format!("{name} needs a value"))
            };
            match a.as_str() {
                "--public-url" => o.public_url = value("--public-url")?,
                "--remote" => o.remote = value("--remote")?,
                "--branch" => o.branch = value("--branch")?,
                "--no-push" => o.push = false,
                "--allow-dirty" => o.allow_dirty = true,
                "--skip-if-behind" => o.skip_if_behind = Some(value("--skip-if-behind")?),
                other => bail!(
                    "unknown option {other}; usage: xtask publish [--public-url /stemyla/] [--remote origin] [--branch gh-pages] [--no-push] [--allow-dirty] [--skip-if-behind main]"
                ),
            }
        }
        if !o.public_url.starts_with('/') {
            o.public_url.insert(0, '/');
        }
        if !o.public_url.ends_with('/') {
            o.public_url.push('/');
        }
        Ok(o)
    }
}

/// Runs a command in `dir` and returns its trimmed stdout, or fails with
/// its stderr.
fn run(dir: &Path, program: &str, args: &[&str], envs: &[(&str, &Path)]) -> Result<String> {
    let mut c = Command::new(program);
    c.args(args).current_dir(dir);
    for (k, v) in envs {
        c.env(k, v);
    }
    let out = c
        .output()
        .with_context(|| format!("could not run {program} (is it installed?)"))?;
    if !out.status.success() {
        bail!(
            "{program} {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn git(repo: &Path, args: &[&str]) -> Result<String> {
    run(repo, "git", args, &[])
}

/// `xtask publish`: [`main_with`] with the real publish of the current
/// folder's repo, and the real Trunk.  No test calls it, since a test of it
/// could push to the remote (GIT-1).  So cargo-mutants makes no mutant of
/// it.
#[cfg_attr(mutants, mutants::skip)]
pub fn main(args: &[String]) -> Result<()> {
    main_with(args, |o| {
        if let Some(note) = publish(o, Path::new("."), run_trunk)? {
            println!("{note}");
        }
        Ok(())
    })
}

/// Parses `args`, and gives the options to `work`.  It gives the parse
/// error back, and then does not call `work`.
pub fn main_with(args: &[String], work: impl FnOnce(Options) -> Result<()>) -> Result<()> {
    work(Options::parse(args)?)
}

/// Builds the web app of the git repo that holds the folder `start`,
/// commits it to the branch, and pushes it.  `build` runs the Trunk
/// command of [`trunk_command`].  The tests give a temporary repo, a local
/// bare remote and a fake `build`.  After `--no-push`, it gives the note
/// for the person ([`no_push_note`]); else it gives `None`.
pub fn publish(
    o: Options,
    start: &Path,
    build: impl FnOnce(Command) -> Result<()>,
) -> Result<Option<String>> {
    let repo = PathBuf::from(git(start, &["rev-parse", "--show-toplevel"])?);
    refuse_foreign_push(&repo, &o)?;
    if o.push && o.allow_dirty {
        bail!(
            "xtask publish pushes only builds of public commits; --allow-dirty builds uncommitted changes, which are not public.  Pass --no-push with it to build them locally"
        );
    }
    let dirty = git(&repo, &["status", "--porcelain", "--untracked-files=no"])?;
    refuse_dirty(&dirty, o.allow_dirty)?;
    let head = git(&repo, &["rev-parse", "HEAD"])?;
    // Before the build, so an unreachable remote fails in seconds, not
    // minutes; `deploy` fetches again, in case another clone published since.
    let remote_has_branch = fetch_published(&repo, &o)?;
    if let Some(source) = &o.skip_if_behind
        && let Some(why) = skip_reason(&repo, &o, source, &head)?
    {
        println!("not publishing {head}: {why}");
        return Ok(None);
    }
    refuse_private_head(&repo, &o, &head)?;
    let on_local_only_branch = !remote_has_branch && branch_commit(&repo, &o.branch).is_some();
    if o.push && on_local_only_branch {
        bail!(
            "the remote {0} has no {1}, but this clone has a local {1}, which can hold builds that were never pushed (--no-push).  Delete it with `git branch -D {1}`, then publish again",
            o.remote,
            o.branch
        );
    }
    let note = match o.push {
        true => None,
        false => Some(no_push_note(
            &repo,
            &o,
            &head,
            dirty.is_empty(),
            on_local_only_branch,
        )),
    };
    let dirty_at = if dirty.is_empty() {
        None
    } else {
        Some(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
    };
    let id = build_id(&head, dirty_at)?;
    let build_url = format!("{}v/{id}/", o.public_url);

    let site = repo.join("target/pages");
    if site.exists() {
        std::fs::remove_dir_all(&site).with_context(|| format!("removing {}", site.display()))?;
    }
    let build_dir = site.join("v").join(&id);
    println!("building the web app for {build_url} …");
    build(trunk_command(&repo, &build_url, &build_dir, &id))?;
    finish_build(&build_dir, &build_url, &id)?;
    let head_now = git(&repo, &["rev-parse", "HEAD"])?;
    let dirty_now = git(&repo, &["status", "--porcelain", "--untracked-files=no"])?;
    if head_now != head || dirty_now != dirty {
        bail!(
            "HEAD or a tracked file changed during the build, so the build may not match the checks.  Publish again"
        );
    }

    let message = format!("Publish {id} at {}", o.public_url);
    deploy(&repo, &site, &o, &id, &message)?;
    Ok(note)
}

/// The one GitHub repo that `xtask publish` pushes to.
pub const OPEN_REPO: &str = "lloydmeta/stemyla";

/// Whether the git URL `url` names [`OPEN_REPO`] on GitHub.  It takes the
/// HTTPS, SSH and scp-like forms, with or without `.git`, and ignores case,
/// as GitHub does.
pub fn names_open_repo(url: &str) -> bool {
    let path = [
        "https://github.com/",
        "ssh://git@github.com/",
        "git@github.com:",
    ]
    .iter()
    .find_map(|prefix| {
        url.get(..prefix.len())
            .filter(|start| start.eq_ignore_ascii_case(prefix))
            .map(|_| &url[prefix.len()..])
    });
    path.map(|path| path.strip_suffix('/').unwrap_or(path))
        .map(|path| path.strip_suffix(".git").unwrap_or(path))
        .is_some_and(|path| path.eq_ignore_ascii_case(OPEN_REPO))
}

/// The values of the git config `key` in `repo`, or none when it is not
/// set.
fn config_values(repo: &Path, key: &str) -> Result<Vec<String>> {
    let out = Command::new("git")
        .args(["config", "--get-all", key])
        .current_dir(repo)
        .output()
        .context("could not run git (is it installed?)")?;
    match out.status.code() {
        Some(0) => Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::to_string)
            .collect()),
        Some(1) => Ok(Vec::new()),
        _ => bail!(
            "git config --get-all {key} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ),
    }
}

/// The URLs that `git push <remote>` pushes to in `repo`: the remote's
/// `pushurl` values, else its `url` values, else `remote` itself, as a URL
/// or a path.  They are the URLs before git's `insteadOf` rewrites.
pub fn push_urls(repo: &Path, remote: &str) -> Result<Vec<String>> {
    let push = config_values(repo, &format!("remote.{remote}.pushurl"))?;
    if !push.is_empty() {
        return Ok(push);
    }
    fetch_urls(repo, remote)
}

/// The URLs that `git fetch <remote>` reads in `repo`: the remote's `url`
/// values, else `remote` itself, as a URL or a path.  They are the URLs
/// before git's `insteadOf` rewrites.
pub fn fetch_urls(repo: &Path, remote: &str) -> Result<Vec<String>> {
    let fetch = config_values(repo, &format!("remote.{remote}.url"))?;
    if !fetch.is_empty() {
        return Ok(fetch);
    }
    Ok(vec![remote.to_string()])
}

/// Refuses a publish that pushes, when a push URL or a fetch URL of the
/// remote is not the open repo's ([`names_open_repo`]).  A fork's checkout
/// must not push its own `gh-pages` branch.  The fetch URL gives the parent
/// of the new commit and the kept builds, so it must not bring the builds
/// of another repo.  `--no-push` has no push, so it passes.  It reads the
/// configured URLs, so it stops a mistake, not a person who rewrites them
/// on purpose.
pub fn refuse_foreign_push(repo: &Path, o: &Options) -> Result<()> {
    if !o.push {
        return Ok(());
    }
    if let Some(foreign) = foreign_url(repo, &o.remote)? {
        bail!(
            "xtask publish pushes only to the open repo {OPEN_REPO}; the remote {} {foreign}.  A fork does not publish.  Pass --no-push to build and commit with no push",
            o.remote
        );
    }
    Ok(())
}

/// A URL of a remote that does not name the open repo, with its role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForeignUrl {
    /// A push URL ([`push_urls`]).
    Push(String),
    /// A fetch URL ([`fetch_urls`]).
    Fetch(String),
}

impl std::fmt::Display for ForeignUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ForeignUrl::Push(url) => write!(f, "pushes to {url}"),
            ForeignUrl::Fetch(url) => write!(f, "fetches from {url}"),
        }
    }
}

/// The first URL of `remote` in `repo` that does not name the open repo
/// (the first check of step 1 of the module doc), or `None`.  The push URLs come first, then
/// the fetch URLs.
pub fn foreign_url(repo: &Path, remote: &str) -> Result<Option<ForeignUrl>> {
    let foreign = |urls: Vec<String>| urls.into_iter().find(|url| !names_open_repo(url));
    if let Some(url) = foreign(push_urls(repo, remote)?) {
        return Ok(Some(ForeignUrl::Push(url)));
    }
    Ok(foreign(fetch_urls(repo, remote)?).map(ForeignUrl::Fetch))
}

/// Whether `commit` is public at `url`: the tip of a branch of the repo at
/// `url`, or an ancestor of one.  It lists the branches, and fetches their
/// objects into `FETCH_HEAD` only, so no branch and no remote-tracking ref
/// changes.  It fails when a git command fails.
pub fn is_public_at(repo: &Path, url: &str, commit: &str) -> Result<bool> {
    let listed = git(repo, &["ls-remote", "--heads", url])
        .with_context(|| format!("could not list the branches of {url}"))?;
    // "<object> TAB <ref>" per line.
    let tips: Vec<(&str, &str)> = listed.lines().filter_map(|l| l.split_once('\t')).collect();
    if tips.iter().any(|(tip, _)| *tip == commit) {
        return Ok(true);
    }
    if tips.is_empty() {
        return Ok(false);
    }
    let mut fetch = vec!["fetch", "--quiet", "--no-tags", "--refmap=", url];
    fetch.extend(tips.iter().map(|(_, branch)| *branch));
    git(repo, &fetch).with_context(|| format!("could not fetch the branches of {url}"))?;
    for (tip, _) in &tips {
        if is_ancestor(repo, commit, tip)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The first push URL of `o.remote` at which `head` is not public
/// ([`is_public_at`]), or `None` when it is public at each.
fn private_at(repo: &Path, o: &Options, head: &str) -> Result<Option<String>> {
    for url in push_urls(repo, &o.remote)? {
        if !is_public_at(repo, &url, head)? {
            return Ok(Some(url));
        }
    }
    Ok(None)
}

/// Refuses a publish that pushes, when HEAD is not public at each push URL
/// of the remote.  So the open repo holds the source of each build that it
/// publishes.  `--no-push` has no push, so it passes.
pub fn refuse_private_head(repo: &Path, o: &Options, head: &str) -> Result<()> {
    if !o.push {
        return Ok(());
    }
    if let Some(url) = private_at(repo, o, head)? {
        bail!(
            "xtask publish pushes only builds of public commits; HEAD {head} is on no branch of {url}.  Push it to a branch of the open repo first, or pass --no-push to build it locally"
        );
    }
    Ok(())
}

/// The note that a publish with `--no-push` gives after its commit.  It
/// gives the command to push the branch only when these checks pass:
/// * each fetch URL and each push URL of the remote names the open repo
///   ([`foreign_url`]);
/// * the tree of the build is `clean`;
/// * the build is not on top of a local branch that the remote lacks
///   (`on_local_only_branch`);
/// * `head` is public at each push URL.
///
/// When no push URL names the open repo, such as with `--remote .`, the
/// build is local only.  Else the note says that the build must not go to
/// the open repo.  A fetch URL of another repo gives that note, since the
/// parent of the build can come from that repo.  A failed git command
/// gives that note too, so it never stops the build.  The note uses the
/// clean tree, not `--allow-dirty`: a build of a clean tree is the same
/// with or without that option.
pub fn no_push_note(
    repo: &Path,
    o: &Options,
    head: &str,
    clean: bool,
    on_local_only_branch: bool,
) -> String {
    let foreign = foreign_url(repo, &o.remote);
    let pushes_to_open_repo = push_urls(repo, &o.remote)
        .map(|urls| urls.iter().any(|url| names_open_repo(url)))
        .unwrap_or(true);
    if let Ok(Some(ForeignUrl::Push(url))) = &foreign
        && !pushes_to_open_repo
    {
        return format!(
            "{0} holds a build that is local only: the remote {1} pushes to {url}, which is not the open repo {OPEN_REPO}",
            o.branch, o.remote
        );
    }
    let why = if let Ok(Some(url)) = &foreign {
        Some(format!("the remote {} {url}", o.remote))
    } else if let Err(err) = &foreign {
        Some(format!(
            "xtask publish could not read the URLs of {} ({err:#})",
            o.remote
        ))
    } else if !clean {
        Some("the build holds uncommitted changes".to_string())
    } else if on_local_only_branch {
        Some(format!(
            "the remote {} has no {1}, so the build is on top of the local {1}, which can hold builds that were never pushed",
            o.remote, o.branch
        ))
    } else {
        match private_at(repo, o, head) {
            Ok(None) => None,
            Ok(Some(url)) => Some(format!("HEAD {head} is on no branch of {url}")),
            Err(err) => Some(format!(
                "xtask publish could not check the push URLs of {} ({err:#})",
                o.remote
            )),
        }
    };
    match why {
        None => format!("push later with: git push {} {}", o.remote, o.branch),
        Some(why) => format!(
            "{0} now holds a build that must not go to the open repo: {why}.  Delete it with `git branch -D {0}` before a publish that pushes",
            o.branch
        ),
    }
}

/// The Trunk command that builds the app of `repo` for the build URL
/// `build_url` into `dist`, with `STEMYLA_BUILD_ID` set to `id`.
pub fn trunk_command(repo: &Path, build_url: &str, dist: &Path, id: &str) -> Command {
    let mut trunk = Command::new("trunk");
    trunk
        .args(["build", "--release", "--public-url", build_url, "--dist"])
        .arg(dist)
        .current_dir(repo.join("app"))
        .env("STEMYLA_BUILD_ID", id);
    trunk
}

/// Runs the Trunk command `trunk`, and fails when it fails.  Trunk's own
/// output is shown: the build takes a few minutes.
pub fn run_trunk(mut trunk: Command) -> Result<()> {
    let status = trunk
        .status()
        .context("could not run trunk (install it with `cargo run -p xtask -- setup trunk`)")?;
    if !status.success() {
        bail!(
            "trunk build failed (the wasm target is added with `rustup target add wasm32-unknown-unknown`)"
        );
    }
    Ok(())
}

/// The commit `refs/heads/<branch>` points at on `remote`, or `None` if
/// the remote has no such branch.  Fails if the remote cannot be asked.
pub fn remote_head(repo: &Path, remote: &str, branch: &str) -> Result<Option<String>> {
    let full_ref = format!("refs/heads/{branch}");
    let listed = git(repo, &["ls-remote", remote, &full_ref])?;
    // "<object> TAB <ref>" per line; the pattern also matches longer refs
    // that end in it, such as refs/heads/old/<branch>.
    Ok(listed
        .lines()
        .find_map(|l| l.split_once('\t').filter(|(_, r)| *r == full_ref))
        .map(|(tip, _)| tip.to_string()))
}

/// Updates the local publish branch from the remote, if the remote has it,
/// so a branch published from another clone is built on, not over.  Gives
/// whether the remote has it.  The fetch is not forced, so it fails when
/// the local branch holds a commit that the remote lacks.
fn fetch_published(repo: &Path, o: &Options) -> Result<bool> {
    let published = remote_head(repo, &o.remote, &o.branch).with_context(|| {
        format!(
            "could not reach {} (for an offline local publish, pass --remote . with --no-push)",
            o.remote
        )
    })?;
    if published.is_none() {
        return Ok(false);
    }
    let refspec = format!("refs/heads/{0}:refs/heads/{0}", o.branch);
    git(repo, &["fetch", &o.remote, &refspec]).with_context(|| {
        format!("could not update the local {} from {} (has it diverged? compare with `git log {} {}/{}`)", o.branch, o.remote, o.branch, o.remote, o.branch)
    })?;
    Ok(true)
}

/// Why `head` should not be published from CI, or `None` if it should.
/// A re-run of an old CI run builds its original commit, so `head` is not
/// always `source`'s newest.  It is published when it is `source`'s tip on
/// the remote (even after a force-push back to it), or when it is on
/// `source` and no published build is a newer commit of `source`.  Builds
/// of commits that are not on `source` or that this clone does not have
/// are not counted.  Such a build can be a preview of another branch of the
/// open repo, published by hand.  So an old re-run cannot
/// roll the site back, and a commit is still published when the next one
/// never is (its run failed, or it skipped CI).  Needs the full history of
/// both branches.
pub fn skip_reason(repo: &Path, o: &Options, source: &str, head: &str) -> Result<Option<String>> {
    require_full_history(repo)?;
    // One snapshot of the tip, which may be newer than this clone.  An empty
    // --refmap leaves remote-tracking branches alone: only FETCH_HEAD moves.
    git(
        repo,
        &[
            "fetch",
            "--quiet",
            "--refmap=",
            &o.remote,
            &format!("refs/heads/{source}"),
        ],
    )
    .with_context(|| format!("could not fetch {source} from {}", o.remote))?;
    let tip = git(repo, &["rev-parse", "FETCH_HEAD^{commit}"])?;
    if tip == head {
        return Ok(None);
    }
    if !is_ancestor(repo, head, &tip)? {
        return Ok(Some(format!("it is not on {source} (now at {tip})")));
    }
    fetch_published(repo, o)?;
    let versions = match branch_commit(repo, &o.branch) {
        Some(p) if object_type(repo, &p, "v/VERSIONS")?.as_deref() == Some("blob") => {
            parse_versions(&git(repo, &["show", &format!("{p}:v/VERSIONS")])?)?
        }
        _ => Vec::new(),
    };
    let mut newest_on_source = None;
    for id in &versions {
        if let Some(c) = published_commit(repo, id)
            && is_ancestor(repo, &c, &tip)?
        {
            newest_on_source = Some(c);
            break;
        }
    }
    match newest_on_source {
        Some(p) if p != head && is_ancestor(repo, head, &p)? => Ok(Some(format!(
            "the site already has {p}, a newer commit of {source}"
        ))),
        _ => Ok(None),
    }
}

/// The commit a build id was built from, if this clone has it.
fn published_commit(repo: &Path, id: &str) -> Option<String> {
    let short = id.get(..12)?;
    git(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{short}^{{commit}}"),
        ],
    )
    .ok()
}

/// Whether `a` is `b` or one of its ancestors.
fn is_ancestor(repo: &Path, a: &str, b: &str) -> Result<bool> {
    let status = Command::new("git")
        .args(["merge-base", "--is-ancestor", a, b])
        .current_dir(repo)
        .status()
        .context("could not run git")?;
    match status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => bail!("git merge-base --is-ancestor {a} {b} failed"),
    }
}

/// Fails in a shallow clone: write-once and the CI skip both look through
/// history that a shallow clone does not have.
fn require_full_history(repo: &Path) -> Result<()> {
    if git(repo, &["rev-parse", "--is-shallow-repository"])? == "true" {
        bail!(
            "this clone is shallow, so earlier publishes cannot be found in its history; fetch it in full (`git fetch --unshallow`, or `fetch-depth: 0` in actions/checkout)"
        );
    }
    Ok(())
}

/// Refuses the uncommitted changes `dirty`, as `git status --porcelain`
/// gives them, unless `allow_dirty` is set.  So each published site
/// matches a commit.
pub fn refuse_dirty(dirty: &str, allow_dirty: bool) -> Result<()> {
    if !dirty.is_empty() && !allow_dirty {
        bail!(
            "uncommitted changes; commit them first so the site matches a commit (or pass --allow-dirty with --no-push to build them locally):\n{dirty}"
        );
    }
    Ok(())
}

/// Checks that `id` can name a folder under `v/`: non-empty, and only
/// lower-case letters, digits and `-`, so it can never be `..` or hold a
/// `/`.
pub fn check_id(id: &str) -> Result<()> {
    let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    if id.is_empty() || !id.bytes().all(allowed) {
        bail!("{id:?} is not a build id (lower-case letters, digits and -)");
    }
    Ok(())
}

/// The id of a build of the commit `head` (a full hash): its first 12
/// characters, so that every clone, shallow or not, names a commit the same
/// way.  A build with uncommitted changes adds `-dirty-<unix seconds>`, so
/// two of them never share a folder.
pub fn build_id(head: &str, dirty_at: Option<u64>) -> Result<String> {
    let Some(short) = head.get(..12) else {
        bail!("{head:?} is not a commit hash");
    };
    let id = match dirty_at {
        None => short.to_string(),
        Some(secs) => format!("{short}-dirty-{secs}"),
    };
    check_id(&id)?;
    Ok(id)
}

/// The build ids in a `v/VERSIONS` file, newest first.  A line that is not
/// a build id is an error, never a path.
pub fn parse_versions(text: &str) -> Result<Vec<String>> {
    text.lines()
        .map(|line| {
            check_id(line).context("v/VERSIONS has a bad line")?;
            Ok(line.to_string())
        })
        .collect()
}

/// The builds to keep after publishing `new`: `new` first, then the
/// published ones in order, each once, at most [`KEPT_BUILDS`] in all.
pub fn kept_ids(new: &str, published: &[String]) -> Vec<String> {
    let mut kept = vec![new.to_string()];
    for id in published {
        if kept.len() == KEPT_BUILDS {
            break;
        }
        if !kept.contains(id) {
            kept.push(id.clone());
        }
    }
    kept
}

/// A build copied from the branch's history into the site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopiedBuild {
    pub id: String,
    /// A commit of the branch that holds `v/<id>/` as it was published.
    pub from: String,
}

/// What [`prepare_site`] found on the branch and did to the site.
#[derive(Debug)]
pub struct Prepared {
    /// The branch's commit the site builds on, if the branch exists.  The
    /// publish commit must have exactly this parent.
    pub parent: Option<String>,
    /// The builds now in `v/`, newest first, as written to `v/VERSIONS`.
    pub kept: Vec<String>,
    /// The builds copied from the branch, which must stay byte for byte.
    pub copied: Vec<CopiedBuild>,
    /// Whether the new id was published before (even if since pruned), so
    /// its published copy replaced the fresh build.
    pub reused: bool,
}

/// Turns `site`, which holds only the fresh build in `v/<id>/`, into the
/// branch's next tree: adds the kept older builds from the branch's current
/// commit, the root `index.html` and `og.png` (copies of the newest
/// build's), `v/VERSIONS` and `.nojekyll`.
///
/// A published `v/<id>/` is never changed, because browsers may hold its
/// files for a month: if the branch's history has ever had `v/<id>/`, for
/// example when the open repo's CI publishes the same commit again, that
/// copy replaces the fresh build, even if it was pruned since.
pub fn prepare_site(repo: &Path, site: &Path, branch: &str, id: &str) -> Result<Prepared> {
    check_id(id)?;
    if dir_names(site)? != ["v"] || dir_names(&site.join("v"))? != [id] {
        bail!(
            "{} should hold only the new build, in v/{id}/",
            site.display()
        );
    }
    let parent = branch_commit(repo, branch);
    let Some(p) = &parent else {
        return finish_site(site, id, None, vec![id.to_string()], Vec::new(), false);
    };
    require_full_history(repo)?;
    let published = match object_type(repo, p, "v/VERSIONS")?.as_deref() {
        None => Vec::new(),
        Some("blob") => parse_versions(&git(repo, &["show", &format!("{p}:v/VERSIONS")])?)?,
        Some(other) => bail!("{branch}:v/VERSIONS is a {other}, not a file"),
    };
    let earlier = published_in_history(repo, p, id)?;
    let kept = kept_ids(id, &published);
    let mut copied = Vec::new();
    for k in &kept {
        if k == id {
            if let Some(from) = &earlier {
                copied.push(CopiedBuild {
                    id: k.clone(),
                    from: from.clone(),
                });
            }
        } else if object_type(repo, p, &format!("v/{k}"))?.as_deref() == Some("tree") {
            copied.push(CopiedBuild {
                id: k.clone(),
                from: p.clone(),
            });
        } else {
            bail!("{branch} lists build {k} in v/VERSIONS but has no folder v/{k}/");
        }
    }
    let reused = earlier.is_some();
    if reused {
        let fresh = site.join("v").join(id);
        std::fs::remove_dir_all(&fresh).with_context(|| format!("removing {}", fresh.display()))?;
    }
    check_out_builds(repo, site, &copied)?;
    finish_site(site, id, parent, kept, copied, reused)
}

/// Writes the root `index.html` and `og.png`, `v/VERSIONS` and `.nojekyll`
/// once `v/` holds every kept build.
fn finish_site(
    site: &Path,
    id: &str,
    parent: Option<String>,
    kept: Vec<String>,
    copied: Vec<CopiedBuild>,
    reused: bool,
) -> Result<Prepared> {
    std::fs::copy(
        site.join("v").join(id).join("index.html"),
        site.join("index.html"),
    )
    .context("copying the newest build's index.html to the root")?;
    std::fs::copy(
        site.join("v").join(id).join(brand::OG_PNG),
        site.join(brand::OG_PNG),
    )
    .context("copying the newest build's share image to the root")?;
    std::fs::write(site.join("v/VERSIONS"), format!("{}\n", kept.join("\n")))?;
    std::fs::write(site.join(".nojekyll"), b"")?;
    Ok(Prepared {
        parent,
        kept,
        copied,
        reused,
    })
}

/// The newest commit in `commit`'s history that holds `v/<id>/`, if any.
/// A folder is only ever added whole and later removed whole, so the
/// commits that touch it alternate between having it and not; the first
/// one that has it is its published state.
fn published_in_history(repo: &Path, commit: &str, id: &str) -> Result<Option<String>> {
    let path = format!("v/{id}");
    let touching = git(repo, &["rev-list", commit, "--", &path])?;
    for c in touching.lines() {
        if object_type(repo, c, &path)?.as_deref() == Some("tree") {
            return Ok(Some(c.to_string()));
        }
    }
    Ok(None)
}

/// Writes each build's `v/<id>/` from its commit into `site`, through a
/// temporary index, so neither the checkout nor its index changes and no
/// hooks run.
fn check_out_builds(repo: &Path, site: &Path, builds: &[CopiedBuild]) -> Result<()> {
    if builds.is_empty() {
        return Ok(());
    }
    with_temp_index(repo, "publish-kept-index", |_, index| {
        let envs: [(&str, &Path); 1] = [("GIT_INDEX_FILE", index)];
        for b in builds {
            run(
                repo,
                "git",
                &[
                    "read-tree",
                    &format!("--prefix=v/{}/", b.id),
                    &format!("{}:v/{}", b.from, b.id),
                ],
                &envs,
            )?;
        }
        let prefix = format!("--prefix={}/", site.display());
        run(repo, "git", &["checkout-index", "-a", "-f", &prefix], &envs)?;
        Ok(())
    })
}

/// Fails unless each build copied from the branch has the same tree in
/// `tree` as where it was copied from: proof that publishing left it as it
/// was published.
pub fn check_kept_builds(repo: &Path, tree: &str, prepared: &Prepared) -> Result<()> {
    for b in &prepared.copied {
        let before = git(repo, &["rev-parse", &format!("{}:v/{}", b.from, b.id)])?;
        let after = git(repo, &["rev-parse", &format!("{tree}:v/{}", b.id)])?;
        if before != after {
            bail!(
                "publishing would change the published build v/{}/ ({before} -> {after})",
                b.id
            );
        }
    }
    Ok(())
}

/// The names in `dir`, sorted.
fn dir_names(dir: &Path) -> Result<Vec<String>> {
    let mut names = std::fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .map(|e| Ok(e?.file_name().to_string_lossy().into_owned()))
        .collect::<Result<Vec<_>>>()?;
    names.sort();
    Ok(names)
}

/// The commit `branch` points at, if the branch exists.
fn branch_commit(repo: &Path, branch: &str) -> Option<String> {
    let full_ref = format!("refs/heads/{branch}");
    git(repo, &["rev-parse", "--verify", "--quiet", &full_ref]).ok()
}

/// The type (`blob`, `tree`) of `path` in `commit`, or `None` if it is not
/// there.  `ls-tree` prints nothing for a missing path and fails for a bad
/// commit, which `git show` would not tell apart.
fn object_type(repo: &Path, commit: &str, path: &str) -> Result<Option<String>> {
    // "<mode> SP <type> SP <object> TAB <path>"
    let line = git(repo, &["ls-tree", "--full-tree", commit, path])?;
    Ok(line.split_whitespace().nth(1).map(str::to_string))
}

/// Runs `f` with the git directory and a temporary index file in it, and
/// removes the index afterwards.
fn with_temp_index<T>(
    repo: &Path,
    name: &str,
    f: impl FnOnce(&Path, &Path) -> Result<T>,
) -> Result<T> {
    let git_dir = PathBuf::from(git(repo, &["rev-parse", "--absolute-git-dir"])?);
    let index = git_dir.join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_file(&index);
    let result = f(&git_dir, &index);
    let _ = std::fs::remove_file(&index);
    result
}

/// Commits `site` (holding the fresh build in `v/<id>/`) to the branch,
/// after fetching it from the remote if it is there and adding the kept
/// builds ([`prepare_site`]), and pushes it unless `o.push` is off.
/// Returns the new commit, or `None` when the branch already held this
/// content.
pub fn deploy(
    repo: &Path,
    site: &Path,
    o: &Options,
    id: &str,
    message: &str,
) -> Result<Option<String>> {
    fetch_published(repo, o)?;
    let prepared = prepare_site(repo, site, &o.branch, id)?;
    let reused_from = prepared
        .copied
        .iter()
        .find(|b| b.id == id)
        .map(|b| b.from.clone());
    if let Some(from) = &reused_from {
        println!(
            "{} published v/{id}/ in {from}; keeping that copy, not this build",
            o.branch
        );
    }
    // Also covers a reused copy, which may have been built for another URL.
    check_build(
        &site.join("v").join(id),
        &format!("{}v/{id}/", o.public_url),
    )
    .with_context(|| match &reused_from {
        Some(from) => format!("checking v/{id}/ as {} published it in {from}", o.branch),
        None => format!("checking v/{id}/"),
    })?;
    println!("builds in v/: {}", prepared.kept.join(", "));
    let tree = write_tree(repo, site)?;
    check_kept_builds(repo, &tree, &prepared)?;
    let commit = commit_tree(repo, &tree, &o.branch, message, prepared.parent.as_deref())?;
    match &commit {
        Some(c) => println!("committed {c} to {}: {message}", o.branch),
        None => println!("{} already holds this build; nothing to commit", o.branch),
    }
    if o.push {
        git(
            repo,
            &[
                "push",
                &o.remote,
                &format!("refs/heads/{0}:refs/heads/{0}", o.branch),
            ],
        )?;
        println!("pushed {} to {}", o.branch, o.remote);
    } else {
        println!("not pushed (--no-push)");
    }
    Ok(commit)
}

/// The lock file that Trunk 0.22 keeps in its dist folder.  `publish`
/// builds into the site tree, so the lock file would go to the site.
pub const TRUNK_LOCK: &str = ".trunk-lock";

/// Removes Trunk's lock file from the build in `dir`, if it is there.
pub fn remove_trunk_lock(dir: &Path) -> Result<()> {
    let lock = dir.join(TRUNK_LOCK);
    match std::fs::remove_file(&lock) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("removing {}", lock.display())),
    }
}

/// Makes the Trunk build in `dir` ready for the site: removes Trunk's lock
/// file, then checks the build for the build URL `url` and the build `id`.
pub fn finish_build(dir: &Path, url: &str, id: &str) -> Result<()> {
    remove_trunk_lock(dir)?;
    check_build(dir, url)?;
    check_build_id(dir, id)
}

/// Checks one Trunk build, in `dir`, before it is published: the files the
/// page needs exist, with the icons and the share image of `xtask brand`,
/// and the page's base and assets are under `url`, the build's own folder
/// on the site.  The page preloads `app.js` and `app_bg.wasm`, and no
/// wasm-bindgen snippet (decision 0037).  The base matters as much as the
/// assets: the app starts the worker from a relative URL, which resolves
/// against it.
pub fn check_build(dir: &Path, url: &str) -> Result<()> {
    let need = [
        "index.html",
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
    ]
    .into_iter()
    .chain(brand::FILES);
    for f in need {
        let p = dir.join(f);
        let len = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        if len == 0 {
            bail!("the build is missing {} (or it is empty)", p.display());
        }
    }
    let lock = dir.join(TRUNK_LOCK);
    if lock.exists() {
        bail!(
            "the build holds Trunk's lock file {}; publish would copy it to the site",
            lock.display()
        );
    }
    let html = std::fs::read_to_string(dir.join("index.html"))?;
    if !html.contains(&format!("<base href=\"{url}\"")) {
        bail!(
            "index.html has no <base href=\"{url}\">; the page would start the worker from the wrong folder"
        );
    }
    if !preloads_app(&html, url) {
        bail!(
            "index.html does not preload {url}app.js and {url}app_bg.wasm; the page would not find its files on the site, or pattern_preload in app/Trunk.toml drops a link (decision 0037)"
        );
    }
    let snippets = snippet_preloads(&html);
    if !snippets.is_empty() {
        bail!(
            "index.html preloads the snippets {snippets:?}; app/Trunk.toml must set pattern_preload (decision 0037)"
        );
    }
    Ok(())
}

/// Whether `html` preloads the app's module and wasm from `base`, with
/// the two links of `pattern_preload` in `app/Trunk.toml` (decision 0037).
pub fn preloads_app(html: &str, base: &str) -> bool {
    html.contains(&format!(r#"<link rel="modulepreload" href="{base}app.js""#))
        && html.contains(&format!(r#"<link rel="preload" href="{base}app_bg.wasm""#))
}

/// The `href` of each `modulepreload` link in `html` that names a
/// wasm-bindgen snippet (a file under `snippets/`).  Trunk 0.22.2 preloads
/// each snippet that the shared wasm-bindgen folder holds when the app's
/// build copies it.  So the list depends on which worker finished first
/// (decision 0037).  `app/Trunk.toml` sets `pattern_preload`, so a build
/// preloads no snippet.
pub fn snippet_preloads(html: &str) -> Vec<&str> {
    html.split("<link")
        .skip(1)
        .filter_map(|rest| rest.split('>').next())
        .filter(|link| link.contains("rel=\"modulepreload\""))
        .filter_map(|link| link.split("href=\"").nth(1)?.split('"').next())
        .filter(|href| href.contains("snippets/"))
        .collect()
}

/// Checks that the app in the Trunk build in `dir` names its build `id`,
/// which the About menu shows: Trunk passes `STEMYLA_BUILD_ID` on to
/// Cargo, and Cargo rebuilds the app when it changes.  A clean id is a
/// prefix of its commit's dirty ids, so a match followed by `-dirty-` is
/// another build's.
pub fn check_build_id(dir: &Path, id: &str) -> Result<()> {
    check_id(id)?;
    let path = dir.join("app_bg.wasm");
    let wasm = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    let names_id_at = |i: usize| {
        wasm[i..].starts_with(id.as_bytes()) && !wasm[i + id.len()..].starts_with(b"-dirty-")
    };
    if !(0..wasm.len()).any(names_id_at) {
        bail!(
            "app_bg.wasm does not name its build {id}; the About menu would show the wrong version"
        );
    }
    Ok(())
}

/// Commits the contents of `dir` as the whole tree of `branch` in `repo`,
/// with the branch's current commit (if any) as parent.  Returns the new
/// commit, or `None` when the tree is unchanged.  Leaves the working tree,
/// the index and HEAD alone.
pub fn commit_dir(repo: &Path, dir: &Path, branch: &str, message: &str) -> Result<Option<String>> {
    let tree = write_tree(repo, dir)?;
    let parent = branch_commit(repo, branch);
    commit_tree(repo, &tree, branch, message, parent.as_deref())
}

/// Writes the contents of `dir` to git's object store as a tree, through
/// a temporary index, and returns the tree.
fn write_tree(repo: &Path, dir: &Path) -> Result<String> {
    with_temp_index(repo, "publish-index", |git_dir, index| {
        // A throwaway index over `dir` as the work tree; `--force` so that
        // ignore rules (global or .git/info/exclude) cannot drop built files.
        let envs: [(&str, &Path); 3] = [
            ("GIT_DIR", git_dir),
            ("GIT_INDEX_FILE", index),
            ("GIT_WORK_TREE", dir),
        ];
        run(dir, "git", &["add", "--all", "--force", "."], &envs)?;
        run(dir, "git", &["write-tree"], &envs)
    })
}

/// Commits `tree` to `branch` with `parent` as the only parent (none for a
/// new branch).  Returns `None`, committing nothing, when `parent` already
/// has this tree.  Fails if the branch is no longer at `parent`.
fn commit_tree(
    repo: &Path,
    tree: &str,
    branch: &str,
    message: &str,
    parent: Option<&str>,
) -> Result<Option<String>> {
    if let Some(p) = parent
        && git(repo, &["rev-parse", &format!("{p}^{{tree}}")])? == tree
    {
        return Ok(None);
    }
    let mut args = vec!["commit-tree", tree, "-m", message];
    if let Some(p) = parent {
        args.extend(["-p", p]);
    }
    let commit = git(repo, &args)?;
    // Only moves the branch if it is still where it was read.
    let full_ref = format!("refs/heads/{branch}");
    let old = parent.unwrap_or_default(); // empty: must not exist yet
    git(repo, &["update-ref", &full_ref, &commit, old])?;
    Ok(Some(commit))
}
