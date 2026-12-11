# Calibration audit remainder

## Status

Open. This plan replaces the former long audit plan with a verified queue.
Accepted calibration records and
[FOLLOW_UPS](../../decisions/financial/FOLLOW_UPS.md#calibration-orchestration-solvers-and-replay)
remain authoritative. Re-baseline every item against source and tests before
changing behavior; the former plan's non-reproduction and owner-decision
items are not automatic defects.

## Work

1. **Fix cross-currency basis admission.** Replace the unexplained `1.5`
   factor ceiling in `calibration/src/targets/xccy_basis.rs` with the
   accepted rate/factor bounds and reject unsupported bootstrap interpolation.
   Add regressions for positive finite factors above `1.5` and invalid source
   conventions.
2. **Resolve term-cap first-period treatment.** The current runtime skips the
   first period unconditionally. Implement the quote convention's selected
   inclusion rule and test both spot-start and explicitly included first
   coupons.
3. **Finish exact calibration risk/replay paths.** Reassess nearest-pillar
   rate `TenorsBp`, nominal-tenor hazard replay, scenario and attribution
   callers, and missing-curve admission. Remove unused paths rather than
   preserving approximate behavior.
4. **Complete calibration API and config cleanup.** Recheck the property
   parity backlog and the unread `allow_non_monotonic_final` wire setting.
   Remove the setting only after all persisted fixtures and generated schemas
   are accounted for.
5. **Reconcile remaining Phase 1 and Phase 2 findings.** For each finding,
   record one of: fixed with a regression, not reproducible, blocked on a
   named owner decision, or still open. Do not copy the former plan's
   unverified code locations without checking them.
6. **Qualify each accepted path.** Add dated market fixtures, solver boundary
   cases, final-artifact repricing and replay checks at the boundaries named
   by the owning record. Keep Rust, Python, WASM, schema, and parity changes
   in the same API slice.

## Acceptance

- No unexplained factor cap or unconditional first-period omission remains.
- Exact quote identity and missing-dependency behavior are covered by focused
  tests.
- Every remaining audit finding has a current source reference and disposition.
- Relevant generated files are current; run the scoped calibration checks and
  `mise run slice-gate`.
