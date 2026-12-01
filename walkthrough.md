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
| Full workspace gate | `mise run all --full` exited successfully. The source manifest matched before and after the gate and matched the source used for the release wheel and notebook runs. |
| Optimized Python wheel | The release build produced a macOS arm64 wheel for CPython 3.14. All 374 packaged Python sources, stubs, and typing marker files matched the worktree. A separate environment verified the installed native binary, lazy root and reporting imports, native DTSM module identity, Black–Scholes pricing, typed attribution, pickle, Arrow, and boolean rejection. It reused the workspace’s installed numerical dependencies. |
| Regeneration | `mise run gen-write` completed, 568 Python wire mappings passed runtime proofs, and all 534 schemas reproduced byte for byte in the full gate. |
| Native Rust | All 16,732 standard tests and 200 slow tests passed. Nextest marked one standard test and two slow tests as leaky. |
| Python | The standard suite passed 24,862 tests, with 256 CPython slot documentation cases skipped. The slow suite passed all 364 tests and reported 10 configured warnings for unresolved Bloomberg comparisons. |
| WASM and UI | 231 Rust-to-WASM tests, 1,221 Node facade tests, and four TypeScript declaration checks passed. The UI passed all 1,541 tests across 130 files, plus native fixture, TypeScript, and registry checks. |
| Documentation | Rust public input documentation passed across 27 packages. All 883 Rust doctests, 378 Python doctest cases, and 391 WASM examples passed. Rustdoc reported 12 explicitly ignored examples. |
| Notebooks and lessons | All 101 notebooks passed in 43.77 seconds. All 33 lessons passed publication-order execution of 305 blocks, including the canonical assertion checks. |
| Dependency audits | Cargo Deny and OSV-Scanner passed under the repository’s existing Chrono advisory exception. |

The wheel is `target/review-wheel/finstack_quant_py-0.11.0-cp314-cp314-macosx_11_0_arm64.whl`. Its SHA-256 is `38da9a233db590de70e7a126d5454bc05246b1a70032e4aded7024b0ccf77200`.
