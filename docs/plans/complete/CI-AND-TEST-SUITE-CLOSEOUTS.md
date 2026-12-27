# CI and test-suite closeouts

**Status:** Complete for the specific changes below. Performance,
coverage and release policy that still need evidence are tracked in the
[test-suite remainder](../todo/TEST-SUITE-REMAINDER.md). The
[Tier 3 CI closeout](CI-SPEEDUP-TIER3-REMAINDER.md) records the final CI
dispositions and measurement limits.

| Original work | Delivered outcome | Evidence |
| --- | --- | --- |
| CI Tier 3 · stable ABI | `9390982eff` delivers one `cp312-abi3` wheel per platform, built with the oldest supported CPython and also tested on the newest. Do not assume before/after time savings. | [Wheel workflow](../../../.github/workflows/build-artifacts.yml), [Python manifest](../../../finstack-quant-py/Cargo.toml) |
| Test suite 02 · runner wiring | The normal gate executes the standalone Rust pydoc tests in `python-lint` and the Node CCM benchmark harness in `gen-check-contracts-ts`. Neither runs actual benchmarks or links the Python extension for the Rust harness. | [Mise tasks](../../../mise.toml), [gate parity tests](../../../scripts/tests/test_gate_parity.py) |
| Test suite 03 · obsolete lesson generator | `2ca6e8aa3e` replaced the separate lessons with notebook pages. The original 33-lesson repair is superseded, not a passing 33-lesson run. | [Docs-site guide](../../../docs-site/README.md) |
| Test suite 04–05 · golden discovery and execution | `78b7eb9926` replaced the extra fixture walk and per-product pricing drivers with one parametrized runner and an independent multiplicity check on collected paths. The fast SABR driver and pricing companion tests remain. | [Collection hook](../../../finstack-quant-py/tests/conftest.py), [pricing driver](../../../finstack-quant-py/tests/golden/test_pricing.py), [inventory and negative controls](../../../finstack-quant-py/tests/golden/test_walk.py) |
| Test suite 06 · Python keyword calls | The signature inventory is separate from positive native calls on valid receivers. The behavioral suite requires exercised keywords and rejects a named misspelling. | [Keyword suite](../../../finstack-quant-py/tests/parity/test_keyword_calls.py) |
| Test suite 07–08 · selected binding assertions | Typed result and restoration checks are separated; the changed loan setters verify the rebuilt value and the barrier enum checks two distinct values. The topology test validates every row and imports each distinct path once. | [Result shapes](../../../finstack-quant-py/tests/parity/test_return_shapes.py), [loan setters](../../../finstack-quant-wasm/tests/facade/layer4c_bindings.test.mjs), [hashability](../../../finstack-quant-py/tests/test_binding_audit_fixes.py), [topology](../../../finstack-quant-py/tests/parity/test_contract_topology.py) |
| Test suite 09, 12–13 · validation paths | Core exercises replay of a real schema compilation error. Schema collision cases use the worker and parent merge. The generated fixture test exercises the production inventory checker on valid, missing, extra and malformed inputs. | [Validator tests](../../../finstack-quant/core/src/schema/validator.rs), [schema residue tests](../../../scripts/tests/test_check_schema_residue.py), [fixture checker tests](../../../scripts/tests/test_check_generated_instrument_fixtures.py) |
| Test suite 14 · convertible calculation reuse | The standard and at-the-money Greeks tests share one computed result per scenario. Separate bump, moneyness and zero-coupon tests remain. | [Standard Greeks](../../../finstack-quant/valuations/fixed-income/tests/convertible/test_greeks.rs), [at-the-money checks](../../../finstack-quant/valuations/fixed-income/tests/convertible/quantlib_parity.rs) |
| Test suite 21 · tooling and examples | The duplicate Core selector and repeated rooted `includes_private` settings were removed; the generated-file check remains. The four named stub files no longer have the specified doctest skips; the helper's seven ignored examples are runnable blocks. | [Slice-gate tests](../../../scripts/tests/test_slice_gate.py), [input documentation tests](../../../scripts/tests/test_check_public_api_input_docs.py), [test-support examples](../../../finstack-quant/valuations/test-support/src/test_helpers.rs) |
| Test suite 22 · manual diagnostics | Validator timing now has a Criterion target. The IG 46 conventions matrix is a separate executable example; IG 46 correctness tests stay in the native suite. | [Validator benchmark](../../../finstack-quant/valuations/benches/validator_cache.rs), [IG 46 example](../../../finstack-quant/valuations/examples/cdx_ig_46_convention_matrix.rs), [IG 46 tests](../../../finstack-quant/valuations/tests/instruments/cds_option/test_cdx_ig_46_quadrature.rs) |
| Test suite 23 · reuse inside one gate | Successful fast pytest and WASM declaration stages supply separate flags to the documentation stage. Standalone checks remain; the materialization digest and baseline checks always run. | [Gate parity tests](../../../scripts/tests/test_gate_parity.py), [materialization orchestration tests](../../../scripts/tests/test_materialization_baseline_orchestration.py) |

The test-suite implementation does not establish every original replacement
or a matched time saving. The
[vendor replay](../../vendor-reconciliation/README.md#qualification-results)
records one later strict golden inventory, not the matched comparison
across selectors and revisions.
