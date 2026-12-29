# Core, Models, Calibration and Statements Analytics: completed changes

**Status:** Complete for the implementation changes below. Broader
qualification is tracked by the owning plans and decision records.

- [Core conventions remainder](CORE-CONVENTIONS-REMAINDER.md), item 1:
  `53b0385d69` removed `Tenor::from_years` from the
  [Rust tenor API](../../../finstack-quant/core/src/dates/tenor.rs); the
  current Python and WASM surfaces do not expose it. This does not certify
  the other [tenor and date rules](../../decisions/financial/core-conventions/007-tenor-date-arithmetic.md)
  or their owner disposition.
- Almgren–Chriss:
  `1066eda63c` removed the `from_profile` constructor from the
  [Almgren–Chriss model](../../../finstack-quant/models/src/liquidity/almgren_chriss.rs).
  No current host exposes it. This does not qualify the remaining constructors.
  The separate dated lattice work is in the
  [completed Models remainder](MODELS-REMEDIATION-REMAINDER.md).
- [Calibration audit closeout](CALIBRATION-AUDIT-REMAINDER.md), item 4:
  `40dfac26bd` removed the unread `allow_non_monotonic_final` option. The
  [Rust config](../../../finstack-quant/calibration/src/config.rs), generated
  calibration schemas and host declarations no longer expose it. This does
  not certify the full calibration surface; see the closeout's scope boundary
  and the accepted calibration follow-ups.
- [Statements analytics remainder](../complete/STATEMENTS-ANALYTICS-REMAINDER.md),
  item 3: the
  [corporate valuation orchestrator](../../../finstack-quant/statements-analytics/src/analysis/valuation/orchestrator.rs)
  uses `evaluate_credit_context`; the old `compute_credit_context` route is
  absent. The [credit-context tests](../../../finstack-quant/statements-analytics/src/analysis/credit/credit_context.rs)
  cover direct evaluation. Independent qualification of every corporate
  host case remains in the remainder.
