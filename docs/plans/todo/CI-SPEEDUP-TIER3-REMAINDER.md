# CI speedup Tier 3 remainder

## Status

Open. Tier 1/2 improvements and their old measurements are historical
baseline. Re-measure before selecting work; projections in the former roadmap
are not acceptance criteria. The [stable-ABI implementation](../complete/CI-AND-TEST-SUITE-CLOSEOUTS.md)
has landed; its measured benefit and workflow qualification remain separate.

## Work

1. **Re-baseline the runtime schema initiative.** Compare the current schema
   bundle implementation with the intended static-artifact design. Verify
   generator freshness, runtime load/validation behavior, `gen-check`, crate
   feature boundaries, Python/WASM consumers, and the relevant build profile.
   Update the roadmap only after the implementation is settled and validated.
2. **Decouple valuations calibration tests.** Move only the calibration
   integration tests that require the calibration crate into its test tree,
   remove the valuations dev-dependency, and verify both suites still compile
   and pass.
3. **Measure release and CI options.** Benchmark optional Linux fast linking,
   shared Rust compilation caching and `tsgo` typechecking. Compare the
   landed stable-ABI matrix with the former wheel pipeline and verify its
   platform/audit constraints. Adopt any further options only on useful
   matched cold and warm results.
4. **Assess crate boundaries.** Re-evaluate model and binding crate splitting
   from the current dependency graph. Preserve single-path exports,
   crates.io publishability, PyO3 registration, and wasm-bindgen metadata.
5. **Close the `syn` convergence item.** Workspace-owned migrations are
   complete; track upstream `syn 2` dependents and remove obsolete alignment
   pins only when the dependency graph permits it.

## Acceptance

- Before/after measurements include the same host, toolchain, cache state,
  and workload, with commands and results recorded.
- Adopted CI changes pass the full affected workflow and dependency audit.
- Unselected or uneconomic proposals are explicitly closed with evidence.
