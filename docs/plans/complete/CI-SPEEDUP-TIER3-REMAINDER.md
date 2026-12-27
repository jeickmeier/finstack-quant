# CI speedup Tier 3 closeout

**Status:** Closed 2026-12-27. The dependency-audit fix was implemented.
The remaining experiments were retired by owner decision; this is
not a claim that the original matched CI benchmarks were completed.

| Item | Disposition and evidence |
| --- | --- |
| `syn` convergence | [Dependency policy](../../../deny.toml) now documents and skips `syn 1.0` for duplicate-version reporting. `cargo tree -i syn@1.0.109` traces it to Clarabel through `derive_builder` and `darling`. Remove the exception when that upstream path disappears. |
| Runtime schemas | Retain Rust-derived schemas. `cargo tree -e normal -i schemars --depth 1` reports 25 direct workspace consumers. [Python](../../../finstack-quant-py/src/bindings/schema_registry.rs) and [WASM](../../../finstack-quant-wasm/src/api/schema.rs) share the [Rust runtime registry](../../../finstack-quant/src/schema.rs), including validation and the `bundled` profile. No embedded-artifact prototype or matched compile-time result was produced. |
| Valuations calibration tests | Retain the tests and dev-dependency. `cargo tree -p finstack-quant -e normal -i finstack-quant-calibration --depth 1` shows that workspace checks need calibration independently of this edge. A benefit to isolated valuations builds was not measured. |
| Cross-job `sccache` and Linux linking | Keep [the existing check-job cache](../../../.github/workflows/checks.yml) and `rust-lld`. No matched hosted cold/warm `sccache` comparison was run. |
| WASM TypeScript 7 | Keep TypeScript 6. Both compilers passed all three published-declaration configurations locally. The median saving was 0.595 seconds per batch; switching only the CLI would add a second compiler because [WASM declaration generation](../../../finstack-quant-wasm/scripts/gen-facade-dts.mjs) still needs the TypeScript JavaScript API. |
| ABI3 wheel builds | Already delivered by `9390982eff`. The [current matrix](../../../.github/workflows/build-artifacts.yml) has four wheel build jobs instead of twelve. The old Windows CPython 3.13/3.14 build jobs and their timeouts are gone; the Windows ABI3 job remains, with 3.12 and 3.14 smoke tests. This is a job-count reduction, not a measured wall-clock saving. |
| Crate boundaries | Keep the existing valuations split and the current model and binding boundaries. No alternative build profile demonstrated a gain, and no change to publishing, PyO3 registration or wasm-bindgen metadata was made. |

## Verification

- `mise run all-audit` passed; the duplicate `syn` warning is gone.
- `mise run wasm-build` passed on macOS arm64 with Rust/Cargo 1.100.1 and
  generated the declarations used in the comparison. On Node 24.14.0,
  each timed batch ran `node <compiler>/bin/tsc -p <config>` in parallel for
  `libcheck`, `esnext-disposable`, and `nodenext` under
  [the WASM declaration tests](../../../finstack-quant-wasm/tests/typescript).
  TypeScript 6.0.3 took 0.732, 0.660, and 0.711 seconds; TypeScript 7.1.2 took
  0.167, 0.116, and 0.116 seconds. Runs used the same generated inputs, fresh
  compiler processes and the existing filesystem cache. No hosted or
  cold-cache performance result is inferred.
- [Nightly run 52067701237](https://github.com/jeickmeier/finstack-quant/actions/runs/52067701237)
  provides pre-ABI3 job durations only. No matched post-ABI3 hosted build
  was available at closeout. No workflow was changed.
