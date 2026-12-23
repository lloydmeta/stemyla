# Publishing on GitHub Pages

How the page gets to the `gh-pages` branch, what a build folder is, and what to set up one time.  A person runs `xtask publish`, or the open repo's CI does on a push to `main`; an agent never does (GIT-1).

The page is static, so a `gh-pages` branch serves it.  One command builds it for the site's path, commits the build to `gh-pages` and pushes that branch:

```bash
cargo run -p xtask --release -- publish        # for https://<user>.github.io/stemyla/ or <custom domain>/stemyla/
```

It refuses to run with uncommitted changes to tracked files, so every published version names the commit it was built from.  It commits through a temporary git index, so your checkout is never switched or touched.  Options:

* `--public-url /other-path/`: build for a different path.
* `--no-push`: commit locally only.  It prints the command to push only for a clean tree.  The checks below of the URLs, of HEAD and of the local `gh-pages` must also pass for a push.  With `--remote .`, it says that the build is local only.
* `--remote <name>`, `--branch <name>`: where to publish.  `publish` reads the remote before it builds; to publish locally with no network, pass `--remote . --no-push`.
* `--allow-dirty`: build uncommitted changes, with a build id that says so.  It works only with `--no-push`, for a local look: a publish that pushes refuses it.
* `--skip-if-behind <branch>`: publish only the tip of that branch, or a commit of it no older than the newest published build of that branch.

`publish` pushes to the open repo only builds of public commits, on top of the open repo's own `gh-pages`.  These checks stop a mistake, such as a publish from a checkout of a fork.  Before the build, a publish that pushes refuses:

* a push URL or a fetch URL of the remote that is not `lloydmeta/stemyla` on GitHub.  It reads the configured URLs (`pushurl` and `url`), before git's `insteadOf` rewrites;
* `--allow-dirty`, and uncommitted changes to tracked files;
* a HEAD that no branch holds at a push URL of the remote.  A commit of any pushed branch passes, so a preview of a pushed branch still publishes;
* a local `gh-pages` when the remote has none, since it can hold a build of `--no-push`.  Delete the local branch, then publish again.

After the build, `publish` compares HEAD and the lines of `git status --porcelain --untracked-files=no` with their values before the build.  A change of HEAD, or a change in those lines, stops it before any commit or push.  A change that is undone before the build ends passes this check, also for a push.  An edit that leaves those lines the same passes it too.

The check of changes reads git's view of tracked files.  An untracked or ignored file can still change a build.  So can a file marked skip-worktree or assume-unchanged, and config or environment outside the repo.

`--no-push` has no push, so it takes any remote.  It skips these checks, but not the check of uncommitted changes, which `--allow-dirty` turns off.

Its steps are in the module docs of `xtask/src/publish.rs`.

Each build goes in its own folder, `v/<id>/`, named after its commit, and is never changed.  The About menu shows the id, linked to its commit on GitHub.  The link gives a 404 when GitHub does not hold that commit, such as for a build of `--no-push` of a commit on no branch.  A build that `publish` did not make shows "unpublished build".  Only the root `index.html` and `og.png` change.  The page is a copy of the newest build's page, whose `<base href>` points into that build's folder.  So a browser that keeps old JavaScript in its cache never pairs it with a newer build's wasm.  The branch keeps the newest 3 builds.  `publish` needs the full history of `gh-pages`, so never squash or rewrite that branch (GIT-3).

In the open repo, lloydmeta/stemyla, CI publishes the pushed commit on a push to `main`, after every other CI job passes, the Safari tests included.  It passes `--skip-if-behind main`, so a re-run of an old run cannot roll the site back.  A fork's CI skips the jobs `macos` and `publish`.

The first time, choose the `gh-pages` branch under the repository's Settings → Pages.  A project site on an account whose user site has a custom domain (`beachape.com` here) appears under that domain at `/stemyla/`.  The site is about 18 MB with 3 builds of about 6 MB each; the model is not part of it.

The head of `app/index.html` names `https://beachape.com/stemyla/` in its canonical link and its `og:url` and `og:image` tags.  These tags give link previews and tell search engines which URL to show.  To publish elsewhere, change the three URLs.  `og:image` points at the root `og.png`, the share image of the newest build.  A site that shows a link may keep an old image for days, until it reads the page again.

The CDN in front of `beachape.com` (Cloudflare) lets browsers keep `.js` files for a month.  That is safe for the `v/` folders, but the root `index.html` must stay short-lived: a "Cache Everything" rule, or a long cache lifetime on HTML, would keep browsers on an old build, and once that build is pruned its files return 404.
