# Calibration audit remainder

## Status

Open. This plan replaces the former long audit plan with a verified queue.
Accepted calibration records and
[FOLLOW_UPS](../../decisions/financial/FOLLOW_UPS.md#calibration-orchestration-solvers-and-replay)
remain authoritative. Re-baseline every item against source and tests before
changing behavior; the former plan's non-reproduction and owner-decision
items are not automatic defects.

The former plan is no longer in the tree. Read its finding IDs (B1 to B8,
M9 to M21), decisions D1 to D6 and slices 1.x and 2.x with
`git show 042b499cf4^:docs/plans/CALIBRATION-AUDIT-REMEDIATION-PLAN.md`.
Its code locations are from 2026-11-19. Some files have moved since, for
example `solver/global.rs` and `build/helpers.rs`.

**Checked 2026-12-27** against `master` at `9bb46a3a3c`, after the
2026-12-23 calibration refactors.

## Work

1. **Fix cross-currency basis admission** (former 2.4, B4). Still open: the
   knot check in `calibration/src/targets/xccy_basis.rs` rejects a
   discount factor above `1.5`. Replace that cap with the accepted
   annual-rate bounds, mapped to factor bounds (targets 07.5). Reject
   non-local interpolation under bootstrap (07.4), and reject a calibrated
   currency that is not the convention base (07.1). Add regressions for
   positive finite factors above `1.5` and invalid source conventions.
2. **Resolve term-cap first-period treatment.** Still open. The spot-start
   caplet is dropped unconditionally in three places:
   `step_runtime.rs` (`.skip(1)`), `hull_white/pricing.rs` and
   `hull_white/cap_schedule/schedule.rs`. Implement the inclusion rule that
   framework record 18 selects for the quote convention, in one place.
   Test both spot-start and explicitly included first coupons.
3. **Close out calibration risk and replay paths** (former 2.8, B2, M20).
   Mostly landed. Rate `TenorsBp` now requires one exact executed binding
   (`recalibration/rates/discount.rs`), not the nearest pillar. Hazard
   replay resolves a nominal tenor through the CDS maturity rule
   (`hazard_tenor_pillar_time`) and requires an exact pillar. Since
   `b888595396`, every quote shock goes through
   `CachedRecalibrationProvider`. What remains: confirm that the
   attribution and scenario callers admit a missing curve with a typed
   error, add a focused test for it, then close the item.
4. **Complete calibration property parity** (former 1.11, D6). Still open:
   `finstack_quant.calibration.` is not in the checked property prefixes of
   `finstack-quant-py/tests/parity/test_parity_ledger.py`. Add the prefix,
   run the test to get the current list, and mark each property `literal`
   only if it views plain data. A computed property needs a WASM function.
   Keep `backlog_ceiling` at 0. `5d9f5bde64` removed some inputs and WASM
   readers, so recount rather than reuse the former estimate. The unread
   wire setting (former 1.12) is
   [already removed](../complete/API-AND-CREDIT-CONTEXT-CLOSEOUTS.md).
5. **Reconcile remaining Phase 1 and Phase 2 findings.** For each finding,
   record one of: fixed with a regression, not reproducible, blocked on a
   named owner decision, or still open. A source check on 2026-12-27 found
   four still present, without testing them:
   - the SABR fit tolerance is still divided by the smallest quote
     (`targets/vol.rs`, `targets/swaption/target.rs`; former 1.2);
   - the `+ 0.5` `tau` repair is still in `targets/parametric.rs`
     (former 2.10);
   - the inflation quote label still accepts either `params.index` or
     `curve_id` (`targets/inflation.rs`; former 2.9);
   - `validation/config.rs` still defaults `max_rate` to `0.50`; confirm
     whether this is the cap that former 2.5 removes.
   Re-locate the rest before judging them. Do not copy the former plan's
   code locations without checking them.
6. **Qualify each accepted path.** Add dated market fixtures, solver boundary
   cases, final-artifact repricing and replay checks at the boundaries named
   by the owning record. The register's calibration "Reconciliation"
   entries list these per record. Do them in the same slice as the fix that
   touches the record, not as a separate pass. Keep Rust, Python, WASM,
   schema, and parity changes in the same API slice.

## Acceptance

- No unexplained factor cap or unconditional first-period omission remains.
- Exact quote identity and missing-dependency behavior are covered by focused
  tests.
- Every remaining audit finding has a current source reference and disposition.
- Relevant generated files are current; run the scoped calibration checks and
  `mise run slice-gate`.
