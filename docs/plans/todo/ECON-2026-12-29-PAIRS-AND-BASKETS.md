# Pairs, baskets and mean reversion · Extensions

29 December 2026 · **Proposed** · [Methodology and existing coverage](../../../finstack-quant/econ/PAIRS_AND_BASKETS.md) ·
[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
[Econ crate split](ECON-CRATE-SPLIT-2026-12-31.md)

In [Wave 4](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md), deliver 1
before 2 after PC-G5.1 and PC-G5.5. Review 3 independently under its
stopping policy. Use the selected Econ owner and review optional items
4–6 in Wave 5. Signals produce targets and diagnostics. Execution and
realized fills belong to the [backtest](BACKTESTING-ENGINE-2026-12-31.md).

These six items are proposals. Review each open financial choice before
implementation. The first three address portfolio construction and decision
rules. The remaining three extend the copula models independently.

**Scope ends at targets and diagnostics.** A future backtesting crate owns
execution timing, fills, trading costs, borrow, financing, cash accounting
and realized performance. None of these items requires that crate.

## Priority · Portfolio construction and decision rules

- [ ] **Size individual spreads.** Translate the direction from
  [`band_positions`](../../../finstack-quant/econ/src/baskets/formation.rs)
  and a frozen hedge into signed target units per leg. Decide whether the
  budget specifies gross capital or forecast risk. Define the conversion
  from prices, log prices or basis points into a common currency, including
  contract multipliers and any required sensitivities.
  **Acceptance.** Cover flat, long and short targets, equivalent hedge
  rescalings, missing conversions and zero estimated risk.

- [ ] **Allocate risk across baskets.** Reuse the
  [portfolio allocation engine](../../../finstack-quant/portfolio/src/allocation/engine.rs)
  for basket risk budgets. Use the sizing conventions above to aggregate
  signed exposures for securities shared by several baskets. Decide how
  to prioritize risk budgets when portfolio limits bind.
  **Acceptance.** Report target and achieved risk contributions, net
  exposures by security and any unmet limits. Check offsetting and
  reinforcing shared legs, zero budgets and infeasible requests.

- [ ] **Generalize optimal stopping.** Extend the
  [symmetric Ornstein–Uhlenbeck cycle](../../../finstack-quant/econ/src/baskets/passage.rs)
  to a policy with explicit entry, continuation and exit decisions. Choose
  the objective, horizon, monitoring interval and terminal condition first.
  Candidate extensions include asymmetric boundaries and a stop-loss.
  **Acceptance.** Publish the policy and numerical convergence diagnostics.
  Check boundary decisions and the terminal state against an independent
  reference. Compare to the existing cycle only under matching assumptions.

## Optional · Copula models

The [mixed C-vine](../../../finstack-quant/econ/src/baskets/vine/mixed.rs)
already supports prescribed families and training-only AIC selection per
edge. The caller supplies the root order and a common fixed Student-t
degrees-of-freedom parameter. Parameters stay fixed during scoring.

- [ ] **Select vine structure automatically.** Start with the target fixed
  in the last column and search over peer orders. Specify the scoring
  criterion, search budget, tie rule and treatment of failed candidates.
  **Acceptance.** Return the selected order, score and search coverage.
  On a small panel, check the result against independently ranked orders.
  Distinguish exhaustive search from a heuristic.

- [ ] **Estimate Student-t degrees of freedom.** Decide between a shared
  parameter and edge-specific estimates. Define the fitting bounds and
  account for estimated parameters in the selection criterion.
  **Acceptance.** Compare fitted correlation, degrees of freedom,
  likelihood and conditional probabilities to independent controls.
  Flag boundary solutions and weak identification.

- [ ] **Allow time-varying dependence.** Specify a rolling refit schedule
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
