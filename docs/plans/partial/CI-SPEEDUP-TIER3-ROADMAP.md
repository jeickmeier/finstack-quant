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

## Tier 3 disposition

The [Tier 3 closeout](../complete/CI-SPEEDUP-TIER3-REMAINDER.md) records
the audit fix, local TypeScript measurements, and the decision not to
pursue the remaining performance experiments in this plan.

## Verification

Roadmap and dependency-manifest inspection only. No timing benchmark, build,
or CI workflow run was performed for this status update.
