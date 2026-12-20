# scripts

Repository maintenance and verification tooling. Almost everything here is a
gate: a checker that fails a `mise` task, a pre-commit hook, or a CI job when
the workspace drifts from a contract that the Rust compiler cannot enforce on
its own — documentation completeness, generated-artifact freshness, wire-format
stability, benchmark regressions, publish ordering.

These are Python because they inspect *all three* language surfaces (Rust,
PyO3, wasm-bindgen/TypeScript) and their generated artifacts, which no single
toolchain sees at once.

This file is the map of every gate in the repository: the convention it
enforces, the task that runs it, and its tier.

| Tier | Runs in | Locally |
| --- | --- | --- |
| PR | `.github/workflows/checks.yml` on every pull request | `mise run all` |
| Nightly | `.github/workflows/full-checks.yml` | `mise run all --full` |
| Release | `.github/workflows/release.yml` | `mise run all --release` |
| Local | by hand, when the area changes | the task named in the row |

`mise run all` runs one stage per `checks.yml` job (`pre-commit-run`,
`gen-check`, `rust-test`, `python-test`, `wasm-test`, `all-audit`) and `python-examples`, the second step of the Test Python job;
`scripts/tests/test_gate_parity.py` keeps the two equal. `python-examples`
executes every example notebook on a copy under `target/python-examples`, so
the files the notebooks export do not change the checkout. It uses the
extension `python-test` built.
`python-lint` also compiles and runs the standard-library tests in
`finstack-quant-py/build/pydoc.rs` as a temporary standalone Rust harness.
The TypeScript contract check runs the eight benchmark harness tests in
`finstack-quant-wasm/tests/scripts/ccm_benchmarks.test.mjs`.
Generated files are refreshed by one command, `mise run gen-write`.
The lint stage checks formatting without editing files. Run `mise run all-fmt`
to apply Rust, Python, WASM, text and Markdown formatting fixes.

Resume a failed PR gate with `mise run all --from <task>` when earlier test
results and build outputs still apply. For example, `mise run all --from wasm-test`
reuses the Rust and Python results from the earlier stages and continues
through the remaining checks.

`mise run slice-gate` (`ci/slice_gate.py`) is the per-slice subset of that gate. It
maps the changed paths to the stages of `all` they can affect, runs those as the
same tasks, cheapest first, and stops at the first failure. A path no rule
recognises selects every stage. Use it before committing a slice. For a batch
that stays uncommitted, run scoped checks during implementation and `mise run all`
once at the end.

## Directory layout

| Directory | Contents |
| --- | --- |
| `checks/` | Static code-health, documentation, Rust/Python/WASM contract, and fixture-origin checkers plus `rust_source.py` |
| `codegen/` | JSON Schema, embedded Rust defaults, Python/TypeScript wire-type generators, artifact manifest, and digest checks |
| `benchmarks/` | Portfolio-materialization benchmark runner (`materialization_bench.sh`) and regression gates |
| `golden/` | QuantLib pricing/attribution generators (`quantlib/`), Bloomberg screen tools (`bloomberg/`), cited academic/SciPy references (`academic/`), and `fixtures.toml` |
| `release/` | Cargo publish checks, release upstream checks, Python wheel smoke test, and version stamping |
| `ci/` | `slice_gate.py`, `ci_report.py`, `clean_workspace.py`, `install_notebook_path.py`, and `measure_credit_coverage.py` |
| `serde_audit/` | Rust `Serialize`/`Deserialize`/`JsonSchema` contract audit package |
| `tests/` | Pytest coverage for the scripts and checkers |

## Running them

`scripts/` is an importable package (`scripts/__init__.py`), so the multi-module
tools run as modules from the repository root:

```bash
uv run python -m scripts.serde_audit --check
uv run python -m scripts.golden.quantlib.generate --family pricing --product all
```

Single-file scripts run by path:

```bash
uv run --no-sync python scripts/checks/check_loc.py --full
uv run --no-sync python scripts/codegen/generation_digest.py --verbose
```

Prefer the `mise` task that owns a script (listed below) — the tasks pass the
exact arguments CI uses. Checkers that touch no compiled extension are invoked
with `uv run --no-sync` so a plain `uv run` does not trigger a ~20 minute PyO3
rebuild; keep that flag when adding static checkers to a task.

## Documentation contract checkers

`AGENTS.md` requires every public callable with caller-supplied inputs to
document each input. These enforce that on each host surface.

| Script | Enforces | Task (tier) |
| --- | --- | --- |
| `checks/check_public_api_input_docs.py` | Rust `# Arguments` coverage for every publicly reachable function, associated function, trait method, and constructor. Reads the single-pass nightly rustdoc JSON built into `target/rustdoc-json/doc` by `mise run rust-doc` (`--skip-build --doc-dir target/rustdoc-json/doc`), sharing the build with `checks/check_single_path.py`. | `mise run rust-doc` |
| `checks/check_python_api_input_docs.py` | Substantive summaries plus argument/return/raises/example sections on public classes and callables in `.pyi` stubs and pure-Python modules. NumPy- and Google-style sections both parse. | `mise run python-lint` |
| `checks/check_pyo3_no_inline_docs.py` | Requires PyO3 documentation to come from stubs and rejects inline prose on bindings, generated methods, and module docstrings. | `mise run python-lint` |
| `checks/check_python_input_forms.py` | One input form per value, and every dict says what it holds. JSON text stays at the named loaders and `to_json`. Input: a Python `str` argument is a value, never a JSON document, so a `.pyi` parameter annotated with `str` in the same union as a class the package defines fails, after expanding module-level type aliases. Output: a public function, method, property or attribute named `*_json` (other than `to_json` / `from_json`) fails. Dict shape: a public parameter annotated only as a dict of unnamed shape (`dict[str, Any]`, `dict[str, object]`, `Mapping[str, Any]`, with or without `None`) fails; it takes the generated wire type of the Rust type it is read into (`finstack_quant/_wire`, see `codegen/generate_python_wire_types.py`). Hand-written shapes: a `TypedDict` declared in a stub fails, because a dict a parameter takes has a generated type. The classes for which a string is a label (`Currency`, `DayCount`, `Tenor`, ...), the two parameters whose subject is the text, the `*_json` names that stay (validators and members with no equal typed form), the dict parameters that stay unnamed (`UNTYPED_DICTS`) and the hand-written `TypedDict`s that stay (`HAND_WRITTEN_TYPED_DICTS`, mostly the shapes of returned dicts) are listed in the script with their reason; a listed entry that matches nothing also fails. Names and annotations only, and `dict \| str` is not judged: `finstack-quant-py/tests/test_json_text_inputs.py` proves the runtime behaviour. | `mise run python-lint` |
| `checks/check_deprecated_annotations.py` | Legacy annotation-format checks: every `#[deprecated]` carries `since = "X.Y.Z"`, a replacement or retention rationale, and a planned removal release. Bare annotations fail. These checks do not implement ADR 0004's development replacement policy; [reconciliation is pending](../docs/decisions/FOLLOW_UPS.md#reconciliation-items). | `mise run rust-doc` |
| `checks/run_python_stub_doctests.py` | Extracts `>>>` examples from `.pyi` and module docstrings and executes them against the compiled `finstack_quant` package, since stubs are not importable. | `mise run python-test --doctest` (via `finstack-quant-py/tests/test_stub_doctests.py`) |

## Generated artifacts and wire contracts

Rust serde types are the source of truth; JSON Schemas and TypeScript
declarations are deterministic publication artifacts. These prove the artifacts
match the types and that regeneration is idempotent. `mise run gen-write`
regenerates every one of them; `mise run gen-check` fails when one is stale.

| Script | Purpose | Task (tier) |
| --- | --- | --- |
| `serde_audit/` | Package: audits public Rust contract types for effective `Serialize`/`Deserialize`/`JsonSchema` coverage. A conservative module-aware Rust lexer (`lexer.py`, `resolution.py`, `scanner.py`) resolves modules, re-exports, aliases and `cfg_attr` derives; `models.py` holds the shared data types; `registries.py` holds the maintained contract set and reviewed exceptions; `report.py` is the CLI (entered through `__main__.py`) (`--check` fails on missing capabilities or stale exceptions, `--report` lists everything). | `gen-check` (PR) |
| `codegen/check_schema_residue.py` | Rejects obsolete or hand-maintained JSON/serde machinery: hand-written schema files, asymmetric optional wire adapters, non-canonical serde enum naming. | pre-commit `schema-residue` (PR) |
| `codegen/check_schema_generation.py` | Runs the built `gen_*` binaries directly (no `cargo run`). By default it checks that the registries own exactly the generated files on disk (missing artifacts, orphaned schemas or instrument fixtures), validates the `$ref` graph across registries, and regenerates the tree twice into temporary directories, comparing the two and the checked-in files byte-for-byte. `--write` regenerates every registry in place. `--bin-dir` overrides the default `target/debug`. | `gen-check` (PR); `--write` in `gen-write` |
| `codegen/generate_embedded_defaults.py` | Renders typed Rust constant tables (`generated_defaults.rs` in `margin`, `models` and `statements-analytics`) from the embedded JSON registry assets, so `Default` impls and infallible constructors never parse JSON at runtime. The JSON stays the source of truth. | `gen-check` (`--check`, PR); write in `gen-write` |
| `codegen/check_generated_instrument_fixtures.py` | Validates canonical generated instrument fixtures against `finstack-quant/valuations/tests/instruments/coverage_manifest.toml`. | `gen-check` (PR) |
| `codegen/sync_generated_ts_index.py` | Writes (or with `--check`, verifies) the barrels for the schema-generated TypeScript types in `finstack-quant-wasm/types/generated/`: one `<crate>/index.ts` per crate and a root `index.ts` that re-exports each crate as a namespace. The per-crate modules themselves come from `finstack-quant-wasm/scripts/generate-contract-types.mjs`. | `gen-check` (PR); write in `gen-write` |
| `finstack-quant-wasm/scripts/generate-wire-type-fields.mjs` | Writes or verifies the directly readable property names of the published TypeScript wire declarations. The TypeScript compiler resolves imports, aliases and intersections and keeps only fields shared by every member of a union. Python parity tests read the committed JSON without invoking Node. | `gen-check` (PR) and `gen-write` |
| `codegen/generate_python_wire_types.py` | Writes (or with `--check`, verifies byte for byte) the Python wire types: one private stub module per crate under `finstack-quant-py/finstack_quant/_wire/`, holding a `TypedDict` or alias for every definition in the crate's JSON schemas. A definition several crates share (same assertions everywhere, referring only to shared names) is emitted once in `_wire/_common.pyi` and re-exported by each crate module; a crate module is written only when a stub or test under `finstack-quant-py` (or another written module) imports from it. It is the Python twin of `finstack-quant-wasm/scripts/generate-contract-types.mjs` and uses the same bundling rules (index-driven, same skipped artifacts, a name defined twice with different assertions is an error, Rust examples removed from descriptions). `datamodel-code-generator` (pinned in the `codegen` dependency group) does the schema-to-type mapping; the script names tagged-union variants by their tag before it and, after it, widens a definition to the host class the bindings also accept (`Money \| MoneyDict`, `datetime.date \| str`) for the names in `finstack-quant-py/wire_host_types.toml`. Two more steps keep the types as wide as the runtime: a fixed-length array is `tuple[A, B] \| list[A \| B]` (a JSON array reaches Python as a list), and aliases are written `X: TypeAlias = ...` because the type checker does not match a dict literal through a `type` alias inside a union such as `Tenor \| None`. Names in a module's `__all__` are Rust type names. | `gen-check` (PR); write in `gen-write` |
| `codegen/prove_python_wire_host_types.py` | Derives `finstack-quant-py/wire_host_types.toml`, the list of schema definitions whose wire type may also be given as a host object. A definition qualifies only by proof: a real instance of the public class of the same name (from `example()`, an enum-like member, a no-argument factory, the `RECIPES` table, the class's own documented examples, or a schema example through `from_json`) is encoded by the bindings' own JSON hook and validated against the definition in every crate that defines it. Needs the built extension. Without `--write` it exits 1 when the table is out of date. | `python-test` (`tests/test_wire_host_types.py`) |
| `codegen/generation_digest.py` | Computes a stable SHA-256 over the generated artifacts named in the manifest. `--check-manifest` verifies that the file list still matches what is on disk; `gen-check` takes the digest before and after the verification pass and fails if it moved, so a "check" that quietly rewrote the workspace is caught. | `gen-check` (PR); `--write-manifest` in `gen-write` |

`codegen/generated-artifacts.txt` is the manifest of tracked generated files.
`gen-write` rewrites it last (`generation_digest.py --write-manifest`), so a
new generated file is picked up without a separate step. The per-crate JSON
schema registries in `finstack-quant/*/schemas/` are not in it — their
reproducibility is proved by `codegen/check_schema_generation.py` instead.

These tests also pin generated files; `gen-write` refreshes each one:

| Test | Pins | Task (tier) |
| --- | --- | --- |
| `finstack-quant/valuations/tests/valuations/registry_snapshot.rs` | `tests/data/registry_snapshot.json`: the models and metrics every instrument type registers | `rust-test` (PR) |
| `finstack-quant-wasm/scripts/gen-facade-snapshots.mjs` | `finstack-quant-wasm/facade-surface.json` and `finstack-quant-wasm/tests/facade/schema_parity.golden.json`: published facade runtime surface and schema parity snapshot; `finstack-quant-wasm/tests/facade/surface.test.mjs` checks them read-only | `wasm-test` (PR) |

## WASM checkers

| Script | Enforces | Task (tier) |
| --- | --- | --- |
| `checks/check_wasm_boundary.py` | WASM bindings serialize only through `crate::utils::to_js_value` and build errors only through `to_js_err` (no raw `serde_wasm_bindgen::to_value`, no string errors). | `wasm-lint` (PR, through pre-commit) |
| `finstack-quant-wasm/scripts/check-exports-boundary.mjs` | The facade (`exports/**`) only re-exports: no arithmetic, and every function carries a comment saying what wasm-bindgen cannot express. | `wasm-lint` (PR, through pre-commit) |
| `finstack-quant-wasm/scripts/check-typescript-docs.mjs` | JSDoc completeness of the published declarations (`pkg/finstack_quant_wasm.d.ts`, from the Rustdoc of `src/api/**`, and the generated `index.d.ts`): summaries, every camelCase `@param`, `@returns`, examples on classes and namespaces. | `wasm-doc` (nightly) |
| `finstack-quant-wasm/scripts/gen-facade-dts.mjs --check` | The committed `index.d.ts` equals the facade declarations generated from `exports/**` over the built package declarations. | `wasm-test` (PR) |
| `finstack-quant-wasm/tests/facade/surface.test.mjs` | The runtime facade equals `facade-surface.json`, and `index.d.ts` declares exactly that surface. | `wasm-test` (PR) |
| `finstack-quant-wasm/tests/facade/typed_declarations.test.mjs` | No `any` in the published declarations: every `JsValue` parameter and return carries an `unchecked_*_type` attribute. | `wasm-test` (PR) |
| `finstack-quant-wasm/tests/facade/return_shapes.test.mjs` | Declared return shapes: Json/Text suffixes, structured results, `Float64Array` vectors; mirror of `finstack-quant-py/tests/parity/test_return_shapes.py`. | `wasm-test` (PR) |
| `finstack-quant-wasm/tests/facade/benchmark_names.test.mjs` | `benchmarks/bench.mjs` calls only names the package exports. | `wasm-test` (PR) |
| `finstack-quant-wasm` `npm run test:dts` | Consumer programs compile against the declarations under ES2020, ESNext disposable and NodeNext, and with `skipLibCheck: false`. | `wasm-test` (PR) |
| `finstack-quant-wasm/scripts/consumer-check.mjs` | The packed npm tarball installs into a fresh project and its facade and codec import and agree on the engine's own schema and example. | `wasm-consumer-check` (local; `npm consumer check` job of `build-artifacts.yml`) |
| `finstack-quant-wasm/scripts/check-typescript-examples.mjs` | Every documented TypeScript/JavaScript sample type-checks. | `wasm-doc` (nightly) |
| `docs-site/gen/check_{coverage,curriculum,links}.py` | Lesson coverage, curriculum dependencies and evidence, and links in the static export. | `docs-site-build` (local) |

The WASM-side Rust tests `tests/wasm/boundary_signatures.rs` (exports take `JsValue`
arguments) and `tests/wasm/return_shapes.rs` (no serializer bypass, no JSON parsing
in the facade) run under `rust-test` (PR).

## Benchmarks and regression gates

These implement the portfolio-materialization acceptance record described in
[`../benchmarks/MATERIALIZATION_BENCHMARKS.md`](../benchmarks/MATERIALIZATION_BENCHMARKS.md).
The checked-in baselines live in `../benchmarks/materialization/`. They run by
hand (local tier); `all-doc` runs `scripts/benchmarks/materialization_bench.sh doc-check`
in the nightly tier.

| Script | Purpose | Driven by |
| --- | --- | --- |
| `benchmarks/check_criterion_regressions.py` | Fails when Criterion median estimates regress beyond `--threshold` (0.10), comparing the exact expected materialization paths. | `scripts/benchmarks/materialization_bench.sh rust-compare` |
| `benchmarks/prepare_materialization_criterion_run.py` | Writes fresh run provenance (tree revision, combined fixture digest) before a comparison run, so a stale or wrong-revision measurement is rejected rather than compared. | `scripts/benchmarks/materialization_bench.sh rust-compare` / `python-compare` |
| `benchmarks/materialization_baseline_replace_flag.py` | Validates the `FQ_REPLACE_MATERIALIZATION_BASELINE` opt-in and emits the replace flag. Baselines are immutable without it. | `scripts/benchmarks/materialization_bench.sh rust-baseline` / `python-baseline` |
| `benchmarks/manage_materialization_rust_baseline.py` | `guard` / `establish` / `seal` / `verify` subcommands for the Rust baseline JSON. | `scripts/benchmarks/materialization_bench.sh rust-baseline` / `record` |
| `benchmarks/check_python_materialization_regressions.py` | The Python-side twin: `guard`, `prepare`, `establish`, `seal`, `compare`, `verify`. Rejects wrong revisions, fixture digests, case sets, and stale measurements before applying the median gate. | `scripts/benchmarks/materialization_bench.sh python-baseline` / `python-compare` |
| `benchmarks/collect_materialization_results.py` | Combines raw Rust/Python/WASM samples into the tracked `materialization-benchmark-results.json` record: percentiles, independent bootstrap intervals, phase counters, environment, and the exact commands used. | `scripts/benchmarks/materialization_bench.sh record` |
| `benchmarks/sync_materialization_benchmark_digest.py` | Writes (`--write`) or verifies (`--check`) the record SHA-256 quoted inside the Markdown document. | `scripts/benchmarks/materialization_bench.sh doc-check` / `record` |
| `benchmarks/baseline_identity.py` | Shared module: identity checks (revision, fixture digest, case set) for the compact baseline documents, imported by the Rust and Python baseline tools and the docs checker. | imported |
| `benchmarks/check_materialization_benchmark_docs.py` | Verifies the Markdown toolchain lines, baseline artifact paths, identities, and hashes against the machine artifact — without running any measurement. | `scripts/benchmarks/materialization_bench.sh doc-check` |

## Golden fixtures

`golden/quantlib/` generates native QuantLib reference fixtures. Two families
share the package and are deliberately not merged — different schemas, different
scenarios:

- **pricing** — `finstack_quant.golden/1` fixtures under
  `finstack-quant/valuations/tests/golden/data/pricing/quantlib/`.
- **attribution** — T0/T1 plus expected-attribution JSON under
  `finstack-quant/valuations/tests/data/quantlib_parity/`.

Product builders are split by asset class: `basis.py`, `bond_analytics.py`, `bonds.py`,
`carry.py`, `cds_option.py`, `cms.py`, `cms_spread.py`, `commodity.py`,
`commodity_swaption.py`, `convertible.py`, `credit.py`, `credit_index.py`, `deposits.py`,
`early_exercise.py`, `future_options.py`, `fx.py`, `fx_exotics.py`, `fx_touch.py`,
`heston_monte_carlo.py`, `inflation.py`, `linear.py`, `loans.py`, `monte_carlo.py`, `ndf.py`,
`options.py`, `pde.py`, `rate_options.py`, `rates.py`, `short_rate.py`,
`short_rate_monte_carlo.py`, `stochastic_vol.py`, `tranche.py`, `variance.py` and
`attribution.py`, with shared determinism helpers in `common.py` (fixed valuation/capture
dates, QuantLib >= 1.41 floor). QuantLib's Python package lacks synthetic CDOs and variance
swaps, so `tranche.py` and `variance.py` take their references from the C++ programs in
`cpp/`, which `cpp_reference.py` compiles on demand (`quantlib-config` on `PATH`,
e.g. `brew install quantlib`). `generate.py` is the
CLI; `--check` reports generator drift instead of writing.

```bash
uv run python -m scripts.golden.quantlib.generate --family pricing --product all           # rewrite pricing fixtures
uv run python -m scripts.golden.quantlib.generate --family pricing --product all --check   # drift check only
uv run python -m scripts.golden.quantlib.generate --family attribution --product all
uv run python -m scripts.golden.quantlib.generate --family attribution --product all --check
```

QuantLib (`quantlib>=1.41`, Python `goldens` dependency group — run
`mise run python-sync` first) is needed only to *generate* fixtures. The
generated JSON is checked in, so the Rust and Python golden suites consume it
without a QuantLib install.

### Bloomberg market-capture tools

`golden/bloomberg/` holds scripts that replay or transcribe Bloomberg screen
captures (they are not hand-coded pricing references):

- `golden/bloomberg/cdx_market.py` — after `mise run python-build`, run
  `uv run --no-sync python scripts/golden/bloomberg/cdx_market.py --csv target/cdx.csv`
  to compare the IG 46 trade, twelve IG 47 observations and seven HY 47 trades
  against their active fixture tolerances. Temporary premium limits are 0.15% of
  the Bloomberg premium for IG and 0.25% for HY, with a USD 6 absolute floor.
  The forward spread limit is temporarily 0.35 bp for IG 46 and stays at 0.07 bp
  for IG 47. The temporary IR DV01 limits for these USD 100 million tickets are
  USD 35 per bp for IG and USD 100 per bp for HY.
  The [CDX reconciliation](../finstack-quant/valuations/tests/golden/data/pricing/bloomberg/cds_option/RECONCILIATION.md)
  also reports the results under the original limits.
  The CSV includes model-minus-screen errors, the dated
  price on the same curves and the original dated IG 46 control. The script
  returns status 1 for any external miss, including discrepancies tracked by
  the golden suite. It never rewrites the source observations.
  The replay reads the price and registered metrics directly from `price_instrument`.
  `scripts/tests/test_cdx_market.py` compares every reported value and each
  dated price with a direct valuation using an anonymous instrument ID and
  no screen metadata. It replaces the comparison values to check that the
  replay uses only their keys. The Rust and Python golden runners also verify
  that changing the reference values leaves their results unchanged.
- `golden/bloomberg/ibm_asw_projection.py` — rebuilds the IBM EUR 2034 callable
  bond projection curve from the captured SWYC discount factors.

### Single-purpose QuantLib and cited academic references

Each of these verifies or rebuilds checked-in fixtures from QuantLib pricing
engines, SciPy quadrature, or a simple closed-form formula with an explicit
academic citation (never importing `finstack_quant`). They run by hand when a
fixture's inputs change; no gate calls them.

| Script | Fixture / Scope | Basis |
| --- | --- | --- |
| `golden/quantlib/lr_quantlib_reference.py` | `finstack-quant/models/tests/fixtures/production_lr_quantlib.json` | QuantLib `BinomialVanillaEngine` (`lr`) |
| `golden/quantlib/implied_vol_reference.py` | `finstack-quant/models/tests/fixtures/quantlib_implied_vol.json` | QuantLib `blackFormula` & `bachelierBlackFormula` |
| `golden/quantlib/bermudan_hw1f_greeks.py` | Bermudan HW1F FD benchmarks (`production_audit.rs`, `metric_reuse.rs`) | QuantLib `FdHullWhiteSwaptionEngine` |
| `golden/academic/cms_floorlet_reference.py` | ATM CMS-10Y floorlet (`usd_10y_cms_floorlet_atm_hagan_ref.json`) | Cited Hagan (2003) static replication + QuantLib `NumericHaganPricer` cross-check |
| `golden/academic/realized_variance_reference.py` | `finstack-quant/core/tests/golden/data/realized_variance.json` | Cited Parkinson (1980), Garman-Klass (1980), Rogers-Satchell (1991), Yang-Zhang (2000) |
| `golden/academic/sabr_smile_reference.py` | `finstack-quant/models/tests/data/market_data/sabr/*.json` | Cited Hagan et al. (2002) & Obloj (2008) SABR closed form |
| `golden/academic/tranche_loss_reference.py` | `finstack-quant/valuations/credit/tests/fixtures/production_tranche_loss_reference.json` | SciPy `binom` + QUADPACK `quad` (Vasicek 1987; Hull & White 2004) |

### Tranche numerical references

`golden/academic/valuation_tranche_reference.py` produces independent references
from a reviewed Rust diagnostic export using SciPy QUADPACK and directed-rounding
Decimal enclosures. Its module docstring gives the pinned NumPy/SciPy invocation
and the numerical scope. Full generation is expensive; it is separate from
`gen-write` and ordinary tests.

`golden/academic/tranche_reference_storage.py` writes compact regression pins and
keeps the complete baseline report in `<output-stem>.report.json` beside them. The
[provenance manifest](../benchmarks/valuation-evidence.json) pins the retained
numerical payload and the original full fixture in Git history.
`tests/test_tranche_reference_storage.py` checks payload integrity, coverage and
lossless storage; the [valuation record](../benchmarks/VALUATION_PERFORMANCE.md#running-current-checks)
gives the scoped Rust command that checks current prices against those pins.

## Release and packaging

| Script | Purpose | Task (tier) |
| --- | --- | --- |
| `release/cargo_publish_checks.py` | Derives the crate publish order from internal dependencies, validates internal dependency versions, and dry-runs the first crate. | `rust-publish-checks` (release) |
| `release/smoke_python_wheel.py` | Imports the installed `finstack_quant` wheel, walks every public subpackage, and exercises `Currency`/`Money`, `models.bs_price`, and `EuropeanPricer.price_gbm`. Runs against the built wheel on every release platform except linux-arm64. | `.github/workflows/build-artifacts.yml`; `finstack-quant-py/tests/test_smoke_python_wheel.py` (PR) |
| `release/stamp_version.py` | Writes a SemVer version into the workspace `Cargo.toml`, every intra-workspace path dependency requirement, and the WASM `package.json` and lockfile. CI stamps nightly (`X.Y.Z-dev.N`), candidate, and release versions before building; maintainers use it to bump `master`. | `mise run stamp-version`, `.github/workflows/build-artifacts.yml`, `.github/workflows/release.yml` |
| `release/check_release_upstream.py` | `check`: fails when a release-branch commit has no counterpart on `master` (same patch, `cherry-pick -x` trailer, or squash-merged `(#N)`). `missing`: lists the `master` commits a release candidate leaves out. | `release-check-upstream`; `.github/workflows/pr.yml` (pull requests into `release/**`), `.github/workflows/release.yml` |

## Notebook examples

| Script | Purpose | Driven by |
| --- | --- | --- |
| `ci/install_notebook_path.py` | Writes `finstack_notebooks.pth` into the active environment so `import _shared` works from any notebook working directory. | `mise run python-sync`, `mise run python-build` |

## Code health and hygiene

| Script | Enforces | Task (tier) |
| --- | --- | --- |
| `checks/check_percentage_units.py` | Public numeric fields named pct, percent or percentage must document their percent or per-100 scale. Decimal shares use fraction or share. | pre-commit `rust-percentage-units` (PR) |
| `checks/check_loc.py` | The Rust source-file size rule: no hand-written Rust file under `src/` over 2000 lines, counted without tests (`#[cfg(test)]` items, `tests.rs`, `tests/`) and generated code; files over 1000 are summarised, `--full` lists them. | pre-commit `rust-loc` (PR) |
| `checks/check_deterministic_math.py` | Protect the registered financial arithmetic paths against platform-specific math calls outside Core's deterministic implementation. | `rust-lint` |
| `checks/check_lint_suppressions.py` | No `#[allow]`/`#[expect]` of `too_many_arguments`, `expect_used`, `unwrap_used`, `dead_code`, `unused_imports` or `missing_docs` in production Rust, and no `*_tests.rs` under `src/`. Shares `checks/rust_source.py` with `checks/check_loc.py`. | pre-commit `rust-lint-suppressions` (PR) |
| `checks/check_mod_rs_purity.py` | Domain `mod.rs` files under `finstack-quant/` stay pure imports/exports/module declarations (no logic, definitions, or inline test blocks) and no mixed `foo.rs` + `foo/` module roots exist. Shares `checks/rust_source.py` with `checks/check_loc.py`. | pre-commit `rust-mod-purity` (PR) |
| `checks/check_recalibration_boundary.py` | Calibration's fit path names no recalibration provider: under `finstack-quant/calibration/src`, only `recalibration/provider.rs` and its re-export in `recalibration/mod.rs` may name `RecalibrationProvider`, the `recalibration_provider` option or `pricing_options()`. A fit that held one could request quote-bump risk, which re-enters calibration; Cargo cannot see that loop because it is inverted through the trait. Shares `checks/rust_source.py` with `checks/check_loc.py`. | pre-commit `rust-recalibration-boundary` (PR) |
| `checks/check_docs_boundary.py` | The engine never reads the docs site: no tracked text file under `finstack-quant/`, `finstack-quant-py/` or `finstack-quant-wasm/` names `docs-site`, in code, comments or prose. Input an engine test and the docs site both need lives in the engine tree. | pre-commit `docs-boundary` (PR) |
| `checks/check_fixture_origins.py` | Every test, bench, fixture, and golden data file in any ledgered directory (scanned recursively) has a recorded origin in `scripts/golden/fixtures.toml`: `inputs`, `vendor`, `earlier`, `regression_pin`, `external_generator.<name>` (Python scripts AST-checked to never import `finstack_quant`), or `cited_formula.<name>` (under `scripts/golden/academic/`, AST-checked for bibliographic citation, no engine imports, no RNG replays). `[unverified]` and retired `[generator]` are banned. | pre-commit `fixture-origins` (PR) |
| `checks/check_text_format.py` | Tracked text formatting without editing files: no trailing whitespace, and exactly one final line ending (empty files pass). | pre-commit `check-text-format` (PR) |
| `checks/check_single_path.py` | The one-public-path rule over rustdoc JSON (nightly toolchain): fails on duplicate public paths, renames, and re-exports or globs outside the umbrella crates' mounts; `--compare <base>` also fails when a public item became unnameable. | `rust-doc` (nightly) |
| `checks/audit_hardcoded_assumptions.py` | Flags source lines carrying market-convention, rating-agency, regulatory, accounting, or product assumptions that belong in a data registry. Reviewed matches live in `checks/hardcoded_assumptions_allowlist.json`. `--format {text,markdown,json}`, `--include-allowed`, `--fail-on-candidates`. | `python3 scripts/checks/audit_hardcoded_assumptions.py` (local) |
| `ci/ci_report.py` | Formats Rust (`nextest` JUnit + LCOV), Python (`pytest` JUnit + Cobertura), WASM (`wasm-test` log), and SonarQube (`.scannerwork/report-task.txt` + SonarQube Cloud API) results into GitHub Actions `$GITHUB_STEP_SUMMARY` Markdown tables and workflow annotations. | `.github/workflows/checks.yml`, `.github/workflows/full-checks.yml` |
| `ci/clean_workspace.py` | Removes build artifacts, virtualenvs, and caches. `--incremental` drops only Cargo incremental caches; `--wasm` drops only wasm-pack output and wasm32 target artifacts. | `mise run all-clean` |

## Tests

[`tests/`](tests/) holds pytest coverage for the checkers themselves — the gates
are load-bearing, so they are tested like production code. Fixtures under
`tests/fixtures/serde_audit/` are a synthetic Rust crate (`module_graph/`)
exercising module visibility, glob re-export bridges, duplicate public paths,
`cfg`-gated impls, and hidden items, plus `parser_cases.rs` for the lexer.

They run with the Python suite: `pyproject.toml` lists `scripts/tests` in
pytest's `testpaths`, so `mise run python-test` (PR) runs them.

```bash
uv run --no-sync pytest scripts/tests -q                         # just the checker tests
uv run pytest scripts/golden/quantlib/test_generate.py -q        # needs QuantLib
```

`golden/quantlib/test_generate.py` sits beside the generator rather than under
`tests/` because it needs QuantLib, which only the `goldens` dependency group
installs; the PR suite does not.
