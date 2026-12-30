# GitHub Actions

CI workflows and issue templates for finstack-quant.

The checks come in two tiers:

- **Fast tier**, `checks.yml`: lint, generated-artifact drift, the
  uninstrumented fast tests on all three surfaces, and the supply-chain audit.
  It is the pull request gate and must finish in under 15 minutes on a warm
  `master` cache.
- **Full tier**, `full-checks.yml`: Rust and Python coverage and the SonarQube
  scan, documentation and every doc example, and the slow Rust and Python
  suites.

The other workflows call them:

- `pr.yml` runs the fast tier on every pull request into `master` or a
  `release/X.Y` branch; its `PR gate` check must pass before the pull request
  can merge.
- `nightly.yml` runs both tiers every night, with the fast Rust and Python
  suites run once (under coverage, in the full tier), and, when `master` moved, builds
  the release artifacts and publishes them as the rolling `nightly`
  pre-release.
- `release.yml` runs when a `vX.Y.Z` or `vX.Y.Z-rc.N` tag is pushed. It runs
  both tiers plus the release-only gates (version metadata, upstream check,
  publish checks, semver), then builds and publishes the release or release
  candidate.

`build-artifacts.yml` builds the wheels, sdist, and WASM packages for both
`nightly.yml` and `release.yml`. `backport.yml` cherry-picks labeled pull
requests from `master` onto release branches. Branching, pull request, and
release practice is in [`../../CONTRIBUTING.md`](../../CONTRIBUTING.md).

CI does not reimplement the build. Almost every job provisions the pinned
toolchain with `jdx/mise-action` and then runs a canonical `mise` task, so
those jobs run exactly the commands you can run locally, with the same nextest
profiles (`.config/nextest.toml`). The ignored slow suite (`mise run rust-test --slow`)
runs under nextest's `slow` profile, which kills a test at 15 minutes instead
of 60 s. Toolchain versions live in
[`../../mise.toml`](../../mise.toml); canonical commands live in
[`../../mise-tasks.toml`](../../mise-tasks.toml). Editing a task body does not
change the mise tool-cache key.

## Workflows

| File | Triggers | What it runs |
| --- | --- | --- |
| [`econ-r.yml`](econ-r.yml) | Manual | Run [Econ R package checks](../../finstack-quant/econ/tests/reference/2026-12-29-stage8-10.md) for stages 8–10, [Stage 11 national checks](../../finstack-quant/econ/tests/reference/national.md), [Stage 12 structural checks](../../finstack-quant/econ/tests/reference/structural_r.md) and [Stage 13 shared checks](../../finstack-quant/econ/tests/reference/shared_r.md) in separate jobs with `mise run econ-r-test --install`. |
| [`econ-julia.yml`](econ-julia.yml) | Manual | Run the [pinned Econ comparisons](../../finstack-quant/econ/tests/golden/julia/README.md) for any stage from 8 through 13 or the full suite with `mise run econ-julia-test`. |
| `checks.yml` | manual; called by `pr.yml`, `nightly.yml` and `release.yml` | The fast tier: supply-chain audit, lint, generated-artifact drift, and the uninstrumented fast tests on all three surfaces. |
| `full-checks.yml` | manual on any branch; called by `nightly.yml` and `release.yml` | The full tier: Rust and Python coverage, SonarQube (`master` only), docs and doctests, and the slow Rust and Python suites. |
| `pr.yml` | pull request into `master` or `release/**` | The fast tier, the upstream check for release branches, then the `PR gate` check the rulesets require. |
| `nightly.yml` | daily 06:00 UTC; manual | Both tiers, then, if `master` moved, `build-artifacts.yml` at `X.Y.Z-dev.YYYYMMDDHHMM`, and the rolling `nightly` pre-release. |
| `release.yml` | push of a `vX.Y.Z` or `vX.Y.Z-rc.N` tag | Version metadata check, both tiers, the upstream check, publish checks, and semver. If all pass, `build-artifacts.yml`, then the GitHub Release (a pre-release for `-rc.N`), and `pages.yml` for numbered `vX.Y.Z` releases. |
| `build-artifacts.yml` | called by `nightly.yml` and `release.yml` | Wheels, sdist and WASM packages, stamped with the caller's version. |
| `backport.yml` | pull request into `master` merged or labeled | A cherry-pick pull request into each `release/X.Y` named by a `backport release/X.Y` label. |
| `pages.yml` | push to `master`; manual; called by `release.yml` | Builds the full static documentation site (`mise run docs-site-build`) and deploys it to GitHub Pages. |

### checks.yml

The fast tier, and `mise run all` split across runners: each job below runs
one stage of `mise run all`, and `scripts/tests/test_gate_parity.py` fails if
the two disagree. What each stage enforces is in
[`../../scripts/README.md`](../../scripts/README.md). On `master`, `prime-cache`
runs first as the only writer of the shared mise tool cache. Pull requests,
release tags, and branch dispatches skip that job and restore directly, with
`cache_save: false`. On a miss, each reader installs on its own runner. After a
toolchain or cache change lands, dispatching **Checks** on `master` can seed
both the mise and `test-rust` caches without publishing. The check jobs run
in parallel, and each fails the run on its own:

- **Supply-chain Security** (`all-audit`) gates nothing else.
- **Lint** (`pre-commit-run`) runs the check-stage hooks, including formatting checks.
- **Generated artifacts** (`gen-check`) builds the `gen_*`,
  and `gen_registry_snapshot` binaries (`--bins`) and
  restores Test Rust's Rust cache read-only.
- **Test Rust** (`rust-test`) runs under nextest's default profile. **Test Rust**,
  **Test Python** (`python-test`) and **Test WASM** (`wasm-test`) write Job
  Summaries with `scripts/ci/ci_report.py`. **Test Rust** also uploads the
  `rust-test-build-timings` HTML artifact, which shows which Cargo targets built
  and where the build spent its time. Generate it locally with
  `mise run rust-test --timings`.
- **Test Python** then runs `python-examples`: every example notebook, executed
  on a copy against the extension the tests built.

The tier's budget is under 15 minutes wall clock on a warm `master` cache. The
default nextest profile (`.config/nextest.toml`) reports a test as slow at 20 s
and kills it at 60 s, with no per-test exceptions. The Rust job has a 45-minute
limit that includes cold provisioning and builds.
Tests that need more than 60 s belong in the slow suite: mark them
`#[ignore = "slow: <reason>"]`, and `mise run rust-test --slow` runs it, as
does the full tier. The task sends CCM exporter output to a temporary directory
by default and removes it when the run finishes; caller-supplied export paths
are preserved.

Each job that saves a Rust build cache owns a distinct `Swatinem/rust-cache`
key (`lint`, `test-rust`, `test-python`, `test-wasm`), saved only on `master`,
i.e. by the nightly run (`gen-check` restores `test-rust` read-only).

The `fast-tests-in-full-tier` input (`workflow_call` only, default `false`)
skips **Test Rust** and **Test Python**. Only `nightly.yml` sets it, on both
tiers at once: the full tier's coverage jobs run the same fast suites, so
running them here too would build and test everything twice. The full tier
then also runs the example notebooks and saves the `test-rust` and
`test-python` caches (see `full-checks.yml` below). Pull requests and releases
leave it unset and run both jobs.

Three details worth knowing before editing:

- The cargo-heavy jobs add 10 GB of swap (`pierotofy/set-swap-space`); the
  workspace has OOM'd linking without it.
- Every `Swatinem/rust-cache` step follows `rustup toolchain uninstall
  stable`. rust-cache keys on the version of every installed toolchain, and the
  runner image's preinstalled `stable` changes between images. The shared
  mise config installs only pinned stable; docs tasks install nightly after the
  cache step. Keep the pinned compiler and `CARGO_*` flags identical among
  Test Rust, Generated artifacts, and Test ignored Rust suite.
- Neither `checks.yml` nor `full-checks.yml` has a workflow-level
  `concurrency`. As a called workflow it would share the caller's group and
  cancel or deadlock the caller's run.

### full-checks.yml

The full tier. `nightly.yml` and `release.yml` call it with `secrets: inherit`,
which passes `SONAR_TOKEN` to the SonarQube job. To run it on a branch before
merging, dispatch it there:

```bash
gh workflow run full-checks.yml --ref <branch>
```

Jobs restore the shared mise cache directly; `checks.yml`'s `prime-cache` is
the single writer. Every job except coverage and SonarQube is one step of
`mise run all --full`:

- **Rust coverage** (`rust-test --coverage`) and **Python coverage**
  (`python-test --coverage`) are CI-only; they upload `coverage/rust/lcov.info`
  and `coverage/python/coverage.xml`. Rust coverage instruments the standard
  `dev` build with `cargo llvm-cov nextest`. Nextest runs the same non-ignored
  tests as the fast tier, with a 10-minute per-test cap instead of 60 seconds.
  The coverage job has a 120-minute limit for the build, tests, and LCOV export.
- **SonarQube** (`SonarSource/sonarqube-scan-action`) runs on `master` only,
  after both coverage jobs, so it is skipped in a release run and on a
  dispatched branch. It only scans: it imports the two coverage artifacts, runs
  no tests and no clippy (`sonar.rust.clippy.enabled=false`), and writes the
  Quality Gate to the Job Summary.
- **Documentation** (`all-doc`, then `rust-test`, `python-test` and
  `wasm-test` with `--doctest`) uses `rust-doc-json` to install nightly if needed
  and build the JSON shared by `check_public_api_input_docs.py` and
  `check_single_path.py`; `wasm-test --doctest` reuses the WASM web package
  built by `all-doc` (`FQ_SKIP_BUILD=1`).
- **Test ignored Rust suite** (`rust-test --slow`) runs under the `slow`
  nextest profile's 15-minute per-test cap; **Test slow Python suite**
  (`python-test --slow`) runs the golden pricing comparisons and Monte Carlo.

Rust coverage and Documentation own the `coverage-rust` and `docs` rust-cache
keys, saved only on `master`. The other jobs restore a fast-tier key:
Python coverage and the slow Python suite restore `test-python`, and the
ignored Rust suite restores `test-rust`, so their `CARGO_*` environment must
match the fast-tier job's.

With `fast-tests-in-full-tier` (set by `nightly.yml` together with the same
input on `checks.yml`, which skips **Test Rust** and **Test Python**), this
tier takes over what those two jobs do besides running the fast tests:

- **Python coverage** also runs `python-examples` and, on `master`, saves the
  `test-python` rust-cache key and the uv cache.
- **Test ignored Rust suite** saves the `test-rust` rust-cache key on
  `master`. It builds the same test binaries as **Test Rust**; Rust coverage
  cannot save that key, because its build is instrumented.

Both jobs save their Rust cache even when a test fails (`cache-on-failure`), so
a red nightly does not leave the next day's pull requests building cold.

Without the input those jobs only restore, and the notebooks do not run here.

### pr.yml

`pr.yml` calls `checks.yml`, the fast tier. The fast tier is uninstrumented on
every caller and the nightly run on `master` saves its caches (the
`test-rust` and `test-python` keys from the full tier's uninstrumented ignored
Rust suite and Python coverage jobs, which build what **Test Rust** and
**Test Python** build), so every pull
request job builds exactly what that run built and restores its cache. Pull
request runs never save a cache of their own. Coverage builds into
`target/llvm-cov-target` with `-C instrument-coverage` and has its own
`coverage-rust` key in the full tier, so it never competes with the fast-tier
caches. The full tier does not run on pull requests; dispatch it on the branch
when a change needs it (see `full-checks.yml` above).

A new push to a pull request cancels that pull request's run in progress;
`pr.yml` owns the `concurrency` group because `checks.yml` cannot.

Pull requests into `release/**` also run **Upstream check**
(`scripts/release/check_release_upstream.py check`): every commit the pull request adds
must have a counterpart on `master` — the same patch, a
`(cherry picked from commit <sha>)` trailer naming a `master` commit, or a
`(#N)` reference to a pull request squash-merged on `master`. A change made only
on a release branch fails. Locally: `mise run release-check-upstream`.

The `PR gate` job is the only status check the rulesets require, so jobs in
`checks.yml` can be added or renamed without editing the rulesets. It runs
unless the run was cancelled and fails unless the called checks passed and the
upstream check passed or was skipped (pull requests into `master`). A required
check that is skipped counts as passing, so do not give it a condition that a
failed check can skip.

The `master` ruleset also requires a pull request with linear history (squash
merges only) and blocks force-pushes and deletion. A `release/*` ruleset
mirrors it. Neither requires an approving review while the project has one
maintainer; `CONTRIBUTING.md` lists the steps for adding reviewers.

### nightly.yml

Runs at 06:00 UTC and on manual dispatch, on `master` only:

1. **Checks** and **Full checks**: `checks.yml` and `full-checks.yml` in
   parallel, every night, including when `master` did not move (the
   supply-chain audit can fail on new advisories alone). Both are called with
   `fast-tests-in-full-tier: true`: **Test Rust** and **Test Python** are
   skipped, and the fast suites run once, as **Rust coverage** and
   **Python coverage**. On `master` they therefore run instrumented and under
   nextest's `coverage` profile (10-minute per-test cap); the 60 s cap is
   enforced on pull requests. This run saves the Rust caches that pull
   requests and tags restore.
2. **Plan nightly build**, once both tiers pass: compares `master` with the
   commit the `nightly` tag points at. A scheduled run skips the build when
   they match; a manual dispatch always builds. The version is the `Cargo.toml` workspace version
   plus `-dev.` and the commit time in UTC as `YYYYMMDDHHMM`, e.g.
   `0.12.0-dev.202610210600` (Python `0.12.0.dev202610210600`). `master`
   carries the next unreleased version, so a nightly orders below that
   version's release candidates and release.
3. **Build**: `build-artifacts.yml` at that version.
4. **Publish nightly**: deletes the `nightly` release and tag, then recreates
   them at the built commit: a pre-release, never marked latest, whose notes
   list the commits since the previous nightly. It is recreated rather than
   edited because asset names carry the version.

A failed check or build leaves the previous nightly in place. If publishing
fails after the delete, the next run rebuilds it, since `master` no longer
matches a `nightly` tag. Download the latest with
`gh release download nightly`.

### build-artifacts.yml

Called with a `version` input by `nightly.yml` and `release.yml`. Each job
first runs `scripts/release/stamp_version.py <version>` in its own checkout: it writes
the version into the workspace `Cargo.toml`, every intra-workspace path
dependency requirement, and `finstack-quant-wasm/package.json` and its
lockfile. Nothing is committed; when the version already matches, nothing
changes. maturin turns `-rc.N` into `rcN` and `-dev.N` into
`.devN` for the wheels. `mise run stamp-version -- <version>` does the same
locally; it is also how `master` is bumped after a release branch is cut.

- **Wheels**: `PyO3/maturin-action@v1` builds one `cp312-abi3` wheel (pyo3
  `abi3-py312`) per platform: linux-x64, linux-arm64, macos-arm64 (GitHub
  `macos-15`), and windows-x64. Each serves every CPython >= 3.12. Only
  linux-x64 uses workspace fat LTO; the others use thin LTO with 16 codegen
  units to keep the final `finstack-quant-py` build within the job timeout.
  Every wheel except linux-arm64 (build-only until a native arm64 runner is
  selected) is installed and smoke-tested with
  `scripts/release/smoke_python_wheel.py` on CPython 3.12 and 3.14.
- **Source dist**: `maturin sdist`.
- **WASM / npm**: `mise run wasm-pkg` (the size-optimized web package and the
  Node package), then the npm tarball plus one archive per target.
- **npm consumer check**: after WASM / npm, `mise run wasm-consumer-check`
  installs the npm tarball into a fresh project, with it as the only source
  of the package, and imports the facade and the codec from it. A failure
  fails the workflow, so a caller does not publish that tarball.

The `dist-*` workflow artifacts are kept 7 days; the GitHub Release is the
durable copy.

### backport.yml

Adding the label `backport release/X.Y` to a pull request into `master` before
it merges makes `korthout/backport-action` open a pull request into
`release/X.Y` when the merge reaches `master`. If the label is added after the
merge, run the **Backport** workflow manually from the Actions tab and provide
the merged pull request number. The workflow resolves merged PRs through the
GitHub API and checks out only `master`; it does not run pull-request code.

The backport pull request cherry-picks the squash commit with
`git cherry-pick -x` and has squash auto-merge enabled, so it merges itself
when `PR gate` passes. On a conflict it opens a draft pull request with the
conflict committed and comments the resolution steps on the original pull
request.

The token comes from a GitHub App, because pull requests opened with the
default `GITHUB_TOKEN` do not trigger workflows and `PR gate` would never run.
The App needs Contents, Pull requests and Workflows read/write on this
repository; its client ID is the `BACKPORT_APP_CLIENT_ID` Actions variable and
its private key the `BACKPORT_APP_PRIVATE_KEY` secret. The workflow runs on
pushes to `master` or manual dispatch, avoiding the public-repository
`pull_request_target` restriction.

### release.yml

Two tag kinds: `vX.Y.Z` publishes a release; `vX.Y.Z-rc.N` publishes a release
candidate for QA/UAT, usually from a `release/X.Y` branch.

Gates. Everything except `version` starts after `version` passes, in parallel:

| Job | Command | Notes |
| --- | --- | --- |
| Version metadata | inline check | The `Cargo.toml` workspace version and the `finstack-quant-wasm/package.json` version are on the tag's `X.Y` line; the tag itself sets the built version. For `vX.Y.Z` only: `changelog/X.Y.Z.md` exists with an `## Itemized changes` section. |
| Checks | `uses: ./.github/workflows/checks.yml` | The fast tier. |
| Full checks | `uses: ./.github/workflows/full-checks.yml` | The full tier: coverage, docs and doctests, and the slow Rust and Python suites (SonarQube skipped off `master`). |
| Upstream check | `scripts/release/check_release_upstream.py check origin/master <tag commit>` | The tagged commit carries nothing `master` lacks. A tag on `master` passes trivially. |
| Rust Publish Checks | `mise run rust-publish-checks` | Publish order and first-crate dry run. |
| Semver Checks | `cargo semver-checks check-release` | `finstack-quant-core`, `finstack-quant-valuations`, `finstack-quant-portfolio`, with the tag's `X.Y.Z` stamped in, against the previous `vX.Y.Z` tag reachable from the release commit (release candidates excluded). |

Both tiers restore the caches the nightly run saved on `master`. Rust Publish
Checks and Semver Checks build cold: nothing on `master` saves a Rust cache for
them, and a cache saved on a tag is visible only to that tag.

**Build**, after every gate passes: `build-artifacts.yml` at the tag's version,
so a candidate's wheels are `X.Y.ZrcN` and its npm package `X.Y.Z-rc.N`.

**Publish** runs after every artifact builds. For `vX.Y.Z` it creates the
GitHub Release marked latest, with the release notes file as its body. For
`vX.Y.Z-rc.N` it creates a pre-release, never marked latest, whose body lists
the `master` commits the candidate leaves out
(`scripts/release/check_release_upstream.py missing`), followed by GitHub's generated
list of pull requests since the previous tag. Artifacts are attached to the
GitHub Release only; nothing is pushed to crates.io, PyPI, or npm.

**Publish Docs Site** runs after `publish` for numbered `vX.Y.Z` releases only
(skipped for `-rc.N` pre-releases): it calls `pages.yml` to rebuild and
republish the full documentation site to GitHub Pages.

A failed gate leaves the tag without a release. Fix forward, then delete and
re-push the tag, or tag the next patch version or candidate.

### pages.yml

Builds and deploys `docs-site/` to GitHub Pages
(`https://jeickmeier.github.io/finstack-quant/`) on every push to `master`,
on manual dispatch, and when called by `release.yml` after a numbered `vX.Y.Z`
release publishes. It uses `actions/configure-pages` to supply
`NEXT_PUBLIC_BASE_PATH`, owns the `docs-pages` `Swatinem/rust-cache` key (saved
on `master`, read-only on release tags), and runs `mise run docs-site-build`
after restoring that cache. That task builds the release Python extension,
runs the notebooks, installs nightly for rustdoc JSON, renders the API docs
and references, and checks links in the static export. The job uploads
`docs-site/out` and deploys with `actions/deploy-pages`. Concurrency on the
`pages` group lives on the `deploy` job (not workflow-level) so `release.yml`
can call it cleanly. The `github-pages` environment allows both `master`
(branch) and `v*.*.*` (tag) deployments.

## Issue templates

[`../ISSUE_TEMPLATE/`](../ISSUE_TEMPLATE/) holds the stock GitHub
`bug_report.md` and `feature_request.md`. They are not tailored to this
project; the bug template still asks for browser and smartphone details.

## Changing CI

Add the command to `mise-tasks.toml` first and make it pass locally, then call the
task from a workflow. Jobs that invoke raw `cargo`/`npm` instead of a `mise`
task cannot be reproduced locally at all.

Local equivalents:

- `mise run all` is the fast tier: `pre-commit-run`, `gen-check`, the fast
  tests on all three surfaces, and `all-audit`. It never regenerates; run `mise run gen-write` first
  when a generator or wire type changed, so a stale generated file fails here
  as it would in the Generated artifacts job.
- `mise run all --full` adds the full tier without coverage: `all-doc`;
  `rust-test`, `python-test` and `wasm-test` with `--doctest`; and
  `rust-test --slow` and `python-test --slow`.
- `mise run all --release` is `--full` plus the release gates:
  `rust-publish-checks` and `cargo semver-checks check-release` against the
  previous release tag.
- Benchmarks are not run in CI. Use `mise run rust-bench` or
  `mise run rust-bench-crate`, and `scripts/benchmarks/materialization_bench.sh` for the
  materialization record.
