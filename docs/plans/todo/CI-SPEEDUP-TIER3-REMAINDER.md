# CI speedup Tier 3 remainder

## Status

Open. Tier 1/2 improvements and their old measurements are historical
baseline. Re-measure before selecting work; projections in the former roadmap
are not acceptance criteria.

Checked 2026-12-27 against the tree:

- The stable ABI has landed (`9390982eff`): pyo3 `abi3-py312`, and
  `build-artifacts.yml` builds one `cp312-abi3` wheel per platform and
  smoke-tests it on the oldest and newest supported CPython. See the
  [closeouts](../complete/CI-AND-TEST-SUITE-CLOSEOUTS.md).
- Linux already links with `rust-lld`, the Rust 1.90+ default
  (`checks.yml` says not to force `ld.bfd`). Several wasm jobs carry
  `rust-lld` SIGBUS workarounds.
- `sccache` is used only in the release wheel build, and not on Windows or
  linux-arm64 (fat LTO OOM). The check jobs use `Swatinem/rust-cache` with
  incremental compilation off.
- `docs-site` pins TypeScript `7.1.2`, the native compiler, for
  `tsc --noEmit`. `finstack-quant-wasm` is still on TypeScript `^6`.

## Work

1. **Re-baseline the runtime schema initiative.** Runtime schemas are still
   generated from `JsonSchema` derives: each `SchemaArtifact` in
   `finstack-quant/core/src/schema/registry.rs` holds a monomorphized
   `schema_for!(T)` generator, and every model crate takes `schemars` as a
   normal dependency. The checked-in `schemas/**` JSON is produced by
   `gen-write` and checked by `gen-check`. It is not loaded at runtime.
   Decide whether loading the checked-in artifacts at runtime, and moving
   `schemars` behind a generator-only feature, saves enough compile time to
   justify the change. Measure that before designing it, and include
   Python/WASM schema consumers and the `bundled` profile in the check.
2. **Decouple valuations calibration tests.** `finstack-quant/valuations`
   still has a `finstack-quant-calibration` dev-dependency, which 18 test
   files use. They are pricing tests, not calibration tests: goldens
   (`golden/{pricing_common,theta_horizons,vendor_swaption,walk}.rs`), CDS,
   CDS index, CDS option and tranche metrics, `core/hvar.rs`,
   `valuations/{canonical_contracts,phase2_strictness}.rs`, and the shared
   `support/credit.rs` and `instruments/common/mod.rs`. They use the
   calibration engine, `CalibrationEnvelope`, quote types and
   `CachedRecalibrationProvider` to build market data.
   `finstack-quant-calibration` already dev-depends on
   `finstack-quant-valuations`, so these tests can move into its test tree.
   First measure whether removing the edge shortens the valuations test
   build enough to justify splitting the golden and credit suites across
   two crates.
3. **Measure the remaining release and CI options.** The Linux linker is
   decided (`rust-lld`; mold is not worth pursuing unless measured). Still
   open:
   - cross-job `sccache` for the check jobs, compared with the current
     `rust-cache`;
   - moving `finstack-quant-wasm` typechecking to TypeScript 7;
   - the measured release-time benefit of the abi3 matrix against the former
     per-version pipeline. `3cc6936aa5` still extends the Windows 3.13/3.14
     wheel timeouts, so confirm which jobs remain and drop any that only the
     per-version matrix needed.

   Adopt an option only on useful matched cold and warm results.
4. **Assess crate boundaries.** Valuations was already split for compile time
   (`finstack-quant-valuations-{core,rates,credit,equity,fx,fixed-income,
   exotics,structured-credit}`, from `95c6cb1032` and `95e0165372`).
   Re-evaluate model and binding crate splitting from the current dependency
   graph. Preserve single-path exports, crates.io publishability, PyO3
   registration and wasm-bindgen metadata.
5. **Close the `syn` convergence item.** No workspace crate selects `syn`
   directly. The lock still holds three majors:
   - `syn 1.0.109`, via `clarabel 0.11.1` → `derive_builder 0.11` →
     `darling 0.14`, used by `curve_fit` and `econ`;
   - `syn 2`, via pyo3 0.29, wasm-bindgen, strum, tracing and icu derives;
   - `syn 3`, via serde, schemars, thiserror and async-trait.

   `deny.toml` skips only `syn 2.0`, so `syn 1` makes `cargo deny check bans`
   warn about duplicates. Either add `syn 1` to the documented `skip` list
   with its `clarabel` reason, or track a `clarabel` release that drops
   `derive_builder 0.11`. Remove each skip entry when upstream allows.

## Acceptance

- Before/after measurements include the same host, toolchain, cache state,
  and workload, with commands and results recorded.
- Adopted CI changes pass the full affected workflow and dependency audit.
- Unselected or uneconomic proposals are explicitly closed with evidence.
