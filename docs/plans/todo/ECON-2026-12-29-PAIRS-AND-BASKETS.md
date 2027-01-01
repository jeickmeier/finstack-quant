# Pairs, baskets and mean reversion · Extensions

29 December 2026 · **Proposed** · [Methodology and existing coverage](../../../finstack-quant/econ/PAIRS_AND_BASKETS.md) ·
[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
[Econ crate plan](ECON-CRATE-SPLIT-2026-12-31.md)

The [master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) puts `PAIR-1`
in Wave 3, `PAIR-2` and `PAIR-3` in Wave 4, and `PAIR-4` to `PAIR-6` in Wave 5.
`PAIR-2` needs `PAIR-1`, `PC-G5.1` and `PC-G5.5`. `PAIR-3` has its own
stopping-policy decision, and `PAIR-4` to `PAIR-6` are independent. All of them
extend the existing `econ` crate.

Before implementation, review each open financial choice, write the API
signatures and name an R or Python reference for the
[econ validation record](ECON-2026-12-31-VALIDATION.md).

**Scope ends at targets and diagnostics.** The proposed
[backtesting crate](BACKTESTING-ENGINE-2026-12-31.md) owns
execution timing, fills, trading costs, borrow, financing, cash accounting
and realized performance. None of these items requires that crate.

## Priority · Portfolio construction and decision rules

- [ ] **`PAIR-1` · Size individual spreads.** Translate the direction from
  [`band_positions`](../../../finstack-quant/econ/src/baskets/formation.rs)
  and a frozen hedge into signed target units per leg. Decide whether the
  budget specifies gross capital or forecast risk. Define the conversion
  from prices, log prices or basis points into a common currency, including
  contract multipliers and any required sensitivities.
  **Acceptance.** Cover flat, long and short targets, equivalent hedge
  rescalings, missing conversions and zero estimated risk.

- [ ] **`PAIR-2` · Allocate risk across baskets.** Reuse the
  [portfolio allocation engine](../../../finstack-quant/portfolio/src/allocation/engine.rs)
  for basket risk budgets. Use the sizing conventions above to aggregate
  signed exposures for securities shared by several baskets. Decide how
  to prioritize risk budgets when portfolio limits bind.
  **Acceptance.** Report target and achieved risk contributions, net
  exposures by security and any unmet limits. Check offsetting and
  reinforcing shared legs, zero budgets and infeasible requests.

- [ ] **`PAIR-3` · Generalize optimal stopping.** Extend the
  [symmetric Ornstein–Uhlenbeck cycle](../../../finstack-quant/econ/src/baskets/passage.rs)
  to a policy with explicit entry, continuation and exit decisions. Choose
  the objective, horizon, monitoring interval and terminal condition first.
  Candidate extensions include asymmetric boundaries and a stop-loss.
  **Acceptance.** Publish the policy and numerical convergence diagnostics.
  Check boundary decisions and the terminal state against an independent
  reference. Compare to the existing cycle only under matching assumptions.

## Copula models

The [mixed C-vine](../../../finstack-quant/econ/src/baskets/vine/mixed.rs)
already supports prescribed families and training-only AIC selection per
edge. The caller supplies the root order and a common fixed Student-t
degrees-of-freedom parameter. Parameters stay fixed during scoring.

- [ ] **`PAIR-4` · Select vine structure automatically.** Start with the target fixed
  in the last column and search over peer orders. Specify the scoring
  criterion, search budget, tie rule and treatment of failed candidates.
  **Acceptance.** Return the selected order, score and search coverage.
  On a small panel, check the result against independently ranked orders.
  Distinguish exhaustive search from a heuristic.

- [ ] **`PAIR-5` · Estimate Student-t degrees of freedom.** Decide between a shared
  parameter and edge-specific estimates. Define the fitting bounds and
  account for estimated parameters in the selection criterion.
  **Acceptance.** Compare fitted correlation, degrees of freedom,
  likelihood and conditional probabilities to independent controls.
  Flag boundary solutions and weak identification.

- [ ] **`PAIR-6` · Allow time-varying dependence.** Specify a rolling refit schedule
  or a recursive update rule. Define which margins, families and parameters
  may change, the warm-up window and how failed updates are handled.
  **Acceptance.** Record the information cutoff and model used for each
  score. Check that later observations cannot change earlier results and
  that a frozen schedule reproduces the static model.

## Completion criteria for each item

Document the approved assumptions, units, input timing and failure modes.
Use fixed independent controls under [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code).
Verify the Rust implementation and matching Python and WASM contracts on
the same examples. For fitted models, reserve unseen rows for evaluation.
