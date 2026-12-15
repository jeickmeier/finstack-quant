# ECON-013 · Discounted finite-state decisions

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`bellman`](../../../../finstack-quant/econ/src/macro_econ/bellman.rs).

**Validation status** — Evidence located in [decision tests](../../../../finstack-quant/econ/tests/macro_econ/bellman.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#dynamic-models).

## Scope and proposed rationale

Maximize expected discounted reward in a stationary [finite decision
problem](../../../REFERENCES.md#econ-bellman) over an infinite horizon.
Supply named states and actions, a reward and feasibility mask for each
state-action pair, and transitions in current-state, action, next-state
order. Every state requires a choice. Feasible rows sum to one within
`1e-12` and must remain contractive after discounting. Infeasible rows
contain only zeros. The discount factor β lies in `[0, 1)`.

## Selection and computation

For each state s, maximize `r(s,a) + β sum(P(s,a,j) v(j))` over feasible
actions a. Exact ties favor the earliest available action in the supplied
order. Two explicit solution methods share this optimality check.

- `ValueIteration` starts at zero and updates all states simultaneously.
  It needs only matrix-vector operations per update but can converge
  slowly for β near one.
- `PolicyIteration` starts with the immediate-reward maximizer. Solve
  `(I − β P_π)v = r_π` and improve the policy greedily. The denser solve
  can reduce the number of iterations.

## Stopping and limitations

Require the largest absolute one-step Bellman residual at the returned
values to be within the supplied positive tolerance in reward units.
Recover rounding errors from both the transition times value and the
discounted product using fused multiply-add. Accumulate those corrections,
the reward and the negative starting value together with compensated
summation. When the remaining margin to the tolerance is within numerical
resolution, re-evaluate every feasible action using the exact rational
values of the binary inputs. Reject a residual above the requested bound.
Policy iteration also requires an unchanged greedy policy. The residual
can be much smaller than the error in lifetime value when β is near one.
Failed evaluation, stagnation above tolerance or an exhausted iteration
budget returns an error. The policy contains zero-based action indices
and the result includes the induced transition matrix.

## Evidence

A two-state inventory example has a geometric stream of sales. A second
example compares both solvers with all four stationary policies and records
an R 4.6.1 evaluation. Tests check actions exactly and values within
`2e-11` absolute error, separately from the solver’s residual threshold.
An exact binary-rational control with reward `1e8` and discount `0.99`
checks the residual of roughly `6.55e-9` at the policy solution. Tests
also cover exact ties and action differences smaller than one value ulp.
