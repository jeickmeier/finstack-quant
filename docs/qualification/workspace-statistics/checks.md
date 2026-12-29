# Verification record

## Native owners and consumers

The scoped checks used `mise run rust-test-crate -- <package>` and `mise run rust-lint-crate -- <package>`. Totals below are default-profile nextest executions. Skips are those reported by nextest, including ignored tests. Slow and nightly suites were not selected. A dash is an unverified or absent invocation.

| Package | Passed | Skipped | Scoped lint |
| --- | ---: | ---: | --- |
| `finstack-quant-analytics` | 332 | 0 | pass |
| `finstack-quant-attribution` | 365 | 0 | pass |
| `finstack-quant-core` | 2542 | 1 | pass |
| `finstack-quant-curve_fit` | 232 | 0 | pass |
| `finstack-quant-econ` | 626 | 5 | pass |
| `finstack-quant-factor` | 403 | 0 | pass |
| `finstack-quant-features` | 85 | 0 | pass |
| `finstack-quant-calibration` | 618 | 1 | pass |
| `finstack-quant-margin` | 496 | 0 | pass |
| `finstack-quant-statements-analytics` | 585 | 0 | pass |
| `finstack-quant-statements` | 1163 | 0 | pass |
| `finstack-quant-valuations` | 1424 | 39 | pass |
| `finstack-quant` | 15 | 12 | pass |
| `finstack-quant-models` | 2239 | 17 | pass |
| `finstack-quant-portfolio` | 793 | 1 | pass |
| `finstack-quant-scenarios` | 366 | 0 | pass |
| `finstack-quant-valuations-core` | 337 | 0 | pass |
| `finstack-quant-valuations-equity` | 675 | 9 | pass |
| `finstack-quant-valuations-fx` | 497 | 0 | pass |
| **Total** | **13,793** | **85** | |

## Installed Python

Rebuilt with `mise run python-build` (development profile). Each selection used `mise run python-test-file -- finstack-quant-py/tests/<selection>`. The parity directory includes the ledger tests.

| Selection | Passed |
| --- | ---: |
| `test_analytics_decisions.py` | 8 |
| `test_analytics_result_contracts.py` | 29 |
| `test_analytics_wasm_parity.py` | 3 |
| `test_credit_factor_model_bindings.py` | 78 |
| `test_econ_masks.py` | 8 |
| `test_features_audit_regressions.py` | 10 |
| `test_features_reference_panels.py` | 57 |
| `test_features_signal_numerics.py` | 31 |
| `test_features_transforms.py` | 27 |
| `test_features_wasm_parity.py` | 5 |
| `test_panel_contract.py` | 114 |
| `parity` | 1311 |
| `test_portfolio_allocation.py` | 35 |
| `test_portfolio_dataframes.py` | 37 |
| `test_portfolio_host_parity.py` | 9 |
| `test_portfolio_performance.py` | 8 |
| `test_production_barrier_ndf.py` | 9 |
| `test_risk_numerics.py` | 2 |
| `test_risk_transport.py` | 47 |
| `test_rolling_qualification.py` | 79 |
| `test_runtime_docs.py` | 145 |
| `test_typed_commodity_and_variance.py` | 20 |
| `test_typed_portfolio_results.py` | 20 |
| `test_variance_observations.py` | 28 |
| `test_analytics_audit.py` | 41 |
| **Total** | **2,161** |

## Gate boundaries

- The owner suites ran during implementation. Core, Features, Analytics and both host builds were selected again after the exact-quotient change. After the power-of-two optimization the scoped Features run, pre-commit checks, both hosts, the 424 WASM examples and the downstream gate ran again. Other scoped results from earlier builds establish regression coverage only. The downstream workspace run is the independent check of the final batch.
- No generator, binding signature, schema wire type or public facade changed. The declaration and parity checks use existing public operations. The Python and WASM test suites consume the same additional signal literals.
- `mise run all` first stopped at the Cargo advisory lock under a read-only home directory. After copying the advisory database to a writable temporary home, `cargo deny check` passed with warnings. The repeated gate stopped in `all-audit`. DNS lookup of `api.osv.dev` failed on all four attempts. The empty OSV report provides no vulnerability coverage.
- `mise run python-examples` attempted all 146 notebooks. The sandbox denied Jupyter's ZeroMQ IPC endpoint at kernel startup. Separate `uv run --no-sync ipython --matplotlib=inline` executions of the copied `03_analytics/feature_transforms.ipynb` and `03_analytics/risk_and_factor_analytics.ipynb` completed without errors or warnings on the rebuilt extension. This checks the examples only. It cannot substitute for the kernel, interpreter, extension and stderr checks in the official runner.
- No commit was made. The uncommitted batch uses the full gate directly. Nightly, publishing and vendor reconciliation are outside the passed evidence.

## Results after the interrupted audit

| Check | Observed result |
| --- | --- |
| `mise run pre-commit-run` | Passed on retry after formatting the WASM benchmark README. Includes workspace Rust lint, Python lint and type checking, WASM lint and hooks. |
| `mise run rust-doc` | Passed with existing documentation warnings. |
| `mise run wasm-test` | 5 unit and 242 integration tests in wasm32 Rust passed. 2,257 Node tests passed, zero skipped. Public declarations current and type checks passed. |
| `mise run wasm-test --doctest`, `mise run wasm-doc` | 424 examples passed. Documentation and declaration checks passed against the same fresh web artifact. |
| Optimized web facade | 304 tests passed across Analytics audit, rolling qualification, signal numerics, panel contract, credit model handles, portfolio and parity, and variance observations. Built using `scripts/build-web.mjs` in the isolated candidate. The initial isolated Portfolio import lacked Zod. Reusing the installed package dependencies resolved it. |
| `mise run all --from wasm-test` | Build passed. Generated artifacts idempotent including 769 schemas. Rust workspace passed 19,307 with 204 skipped under the default configuration. No independent rerun of the 204 exclusions. |
| Python stage of resumed gate | 9,247 passed and 10 failed. All ten failures were in `test_run_all_notebooks.py` and logged ZeroMQ IPC permission errors. The following notebook stage did not run in this invocation. See separate runner results above. |
| Python release wheel | Built with `uv run --no-sync maturin build --offline --release` and installed in an isolated directory. Confirmed the imported path. Signal numerics and Analytics audit passed 72 tests. All 28 selected timed benchmarks passed, with 93 deselected. An earlier queued build used stale Cargo dependency metadata. Only the fresh final build is reported. |
| Benchmark controls | 28 Python benchmark preflights passed with timing disabled. Both host allocation probes verified all 120,000 IDs, weights, exact capital and replayed source. |

The scoped suite counts overlap the workspace runs. Do not add them. The dependency audit and notebook failures keep the combined result **open**.
