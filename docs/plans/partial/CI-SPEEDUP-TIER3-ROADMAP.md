# CI speedup roadmap: status

**Status:** Partial. Earlier Tier 1 and Tier 2 pipeline work is recorded as
delivered in the original roadmap. Its timing estimates are historical
measurements, not current baselines.

## Landed

- Shared `$defs` generation was implemented, and the workspace-owned `syn`
  consumers were migrated. Upstream `syn 1` (via `clarabel`) and `syn 2`
  users remain ecosystem-gated.
- The abi3 wheel matrix landed (`9390982eff`): one `cp312-abi3` wheel per
  platform. Linux links with `rust-lld`, the Rust 1.90+ default.
- The roadmap's earlier static-checker, code-generation, Rust build, WASM,
  Python, docs-site, and gate-orchestration improvements are treated as the
  delivered baseline, not reopened here.

## Remaining work

- Decouple runtime schema access from `JsonSchema` derives. Re-baseline this
  initiative against the current schema-bundle implementation before deciding
  what remains; do not count in-progress code as delivered.
- Move calibration-only integration tests out of the valuations dev-dependency.
- Measure cross-job `sccache` for the check jobs, TypeScript 7 for WASM
  typechecking (docs-site already uses it), and the abi3 release-time benefit.
- Revisit crate splitting only with current compile profiles and dependency
  graphs; retain publishability and binding registration as acceptance gates.
- Re-measure every proposed saving on current CI hardware before prioritizing
  work. The old estimates and crate-size figures need a fresh baseline.

See [CI speedup remainder](../todo/CI-SPEEDUP-TIER3-REMAINDER.md).

## Verification

Roadmap and dependency-manifest inspection only. No timing benchmark, build,
or CI workflow run was performed for this status update.
