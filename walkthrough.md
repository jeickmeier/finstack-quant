# Finstack Quant Python infrastructure consolidation

This walkthrough records the consolidation against base revision `05cce322192b7285a2b08e3a4ee7389e0a1fab00` and the checks run on the resulting workspace.

## Binding changes

- The package root and `finstack_quant.reporting` load without loading the native extension. Domain and nested imports resolve to their compiled modules.
- The `.pyi` stubs own PyO3 runtime documentation. Common Rust macros provide the wire, pickle, enum, representation, and table protocols.
- Instrument declarations and their stubs share the `valuations/instruments` layout. A single registry supplies the typed instrument dispatch.
- Rust owns the migrated table projections and domain calculations. Python converts host inputs, maps errors, and exposes the results.
- All seven curve and surface constructors share the `**options` convention. `VolSurface` takes secondary grid values so it supports strike and tenor surfaces. `FxDeltaVolSurface` takes the expiry grid and the ATM, 25-delta risk-reversal, and 25-delta butterfly quotes required by the Rust model.
- Scenario results can hold live custom instruments. Supported results serialize and pickle through the canonical `ApplicationEnvelope`, and the Serde audit records the live type as runtime-only.
- Portfolio optimization uses a typed constructor. Statement DCF uses `evaluate_dcf(model, request, market=None)` with a `CorporateDcfRequest`. Calibration takes typed `CalibrationStep` values and a single `CalibrationEnvelope` constructor.
- The permanent parity checks cover exported `__all__` names, Rust API names, and computed properties across all 15 compiled domains. The zero-trace and pickle tests check the retired paths and the executable value examples.

## Final review fixes

- Credit reports render the states from the native coverage assessment and reject mixed snapshot dates. DCF tornado views preserve a priced endpoint when its opposite endpoint is unavailable. Tail scenario rows preserve position order through standalone serialization, pickle, and Arrow. Both latent-factor model classes support constructor-backed pickle.
- Shared binding macros now own the remaining routine wire, enum, and representation methods. Rust owns the migrated attribution, covenant, feature, scenario, and portfolio table projections, the shared VaR dispatch, and its default. The lint checker inspects nested and multiline suppression attributes. Numeric Python inputs reject Python and NumPy booleans where the contract requires real numbers.
- The credit-factor notebook builds `AttributionInputs` once and calls `attribute_pnl` directly. The broader sweep moved ordinary notebook, lesson, and reporting flows to native constructors and result accessors, and retained serialization where examples exercise storage, replay, or transport. Margin UI services rely on native construction for CSA and SIMM validation.

## Verified measures

| Measure | Base | Current |
| --- | ---: | ---: |
| Python binding and build Rust lines | 117,453 | 88,237 |
| Source lines across the measured Python, Rust, and WASM scopes | 1,257,474 | 1,235,771 |
| Python re-export shims | 24 files, 1,846 lines | 0 |
| Legacy features dataframe module | 1 file, 848 lines | 0 |
| Compiled root domains | 15 | 15 |
| Missing receiver markers in PyO3 signatures | 321 | 0 |
| Parity backlog ceiling, modules and members | 0 and 0 | 0 and 0 |

The measured source scope dropped by 21,703 physical lines. The plan estimated 30,000–38,000. The count covers Rust crate source, the Python binding and build code, authored Python package code and stubs, and the Rust and JavaScript WASM binding surface. It excludes generated host declarations, notebooks, benchmarks, and standalone test directories. Counts include blank lines, comments, and tests inside source files.

## Verification checkpoints

| Checkpoint | Evidence |
| --- | --- |
| Installed wheel | The root and reporting imports stayed extension-light. A cold deep DTSM import resolved to the native module, and a pricing smoke check passed. |
| Optimized Python wheel | A release build passed the same cold import checks and the packaged pricing smoke test in an isolated CPython 3.14 environment. The environment reused the workspace’s NumPy and pandas packages. The build started before the final Rust schema export cleanup, which the native workspace gates verified separately. |
| Reporting | The performance, attribution, and instrument HTML goldens matched byte for byte. |
| Stub documentation and imports | Runtime documentation checks and the strict no-inline-docs checker passed after the migration. |
| Type checking and API documentation | Ty passed. The public stubs and runtime signatures matched for `DiscountCurve`, `Portfolio`, and `CorporateDcfRequest`. All 23 examples inspected for those classes ran successfully. |
| Portfolio migration | 556 native Rust tests, 7,421 Python parity and wire-host checks, 1,221 WASM facade tests, and the TypeScript declaration checks passed. The UI fixture, static, and type checks passed. The single-worker rerun passed all 116 tests in the four files flagged by the concurrent UI run. |
| Statement analytics | All 501 isolated native tests passed against the rebased DCF and credit changes. |
| Regeneration | `mise run gen-write` completed with 568 runtime-proven Python wire mappings. |
| Generation verification | All 534 schemas regenerated byte-for-byte. The generated artifact digest was unchanged. |
| Native Rust | All 16,730 tests passed in the workspace run, with 200 skipped for the separate slow tier. The one-Rayon-thread run and the two corrected fixture reruns passed every case. |
| Python fast suite | 24,821 passed and 256 CPython slot documentation cases were skipped. The suite includes all 15-domain parity, pickling, and zero-trace checks. |
| WASM | 231 Rust tests, 1,221 Node facade tests, and four TypeScript declaration configurations passed. |
| UI | All 1,541 tests across 130 files passed. The native fixture, TypeScript, and registry checks passed. |
| Workspace documentation | The Rust and WASM documentation checks passed. Rust input docs passed across 27 packages. The Rustdoc index found zero duplicate public paths across 3,649 items and the umbrella crate. |
| Executable documentation | 883 Rust doctests, 378 Python doctests, and 391 WASM examples passed. Rustdoc retained 12 explicitly ignored examples. |
| Notebooks | All 101 passed on the full rerun. The four notebooks updated to add final newlines to their generated files passed a separate rerun. All 21 notebook-runner tests passed with local kernel socket access. |
| Dependency audits | Cargo Deny and OSV-Scanner passed using the repository’s configured policy, which has an existing Chrono advisory exception. |
| Rust slow suite | All 200 tests passed. Nextest marked two tests as leaky. |
| Python slow suite | All 364 tests passed. The pricing goldens emitted 10 configured warnings for unresolved Bloomberg comparisons. |
| Full workspace gate | Every stage of `mise run all --full` passed across the resumed runs. The worktree is one uncommitted batch with scoped slice checkpoints. |
