# Keep finstack-quant-econ as one crate

**Status:** Revised 1 January 2027. No split is planned. One optional pilot
stays open and needs a measured gain and owner approval. Facts were checked
against `master` at `32c3b4bc90`.

[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
[Core crate plan](CORE-CRATE-SPLIT-2026-12-31.md) ·
[Architecture](../../../ARCHITECTURE.md) ·
[Econ validation plan](ECON-2026-12-31-VALIDATION.md)

## Decision

**Crate splits are minimal unless justified.** The first version of this plan
proposed a shared core, seven family crates and an umbrella. It is withdrawn.

`econ` is the largest crate in the workspace at about 176k non-test lines, and
editing any of it recompiles all of it. That cost is real. The proposed
families do not fix it, because they depend on each other in circles.

Validation, AI, UI and research work uses `finstack-quant-econ` as it is.
Nothing waits for this plan.

## Why the seven families do not work

Each pair below would need to import the other. Rust does not allow that.

| Families | One direction | The other direction |
| --- | --- | --- |
| Empirical and time series | [`panel_var/`](../../../finstack-quant/econ/src/panel_var/) and [`preparation/`](../../../finstack-quant/econ/src/preparation/) use `series` | `series` and `projections` use `regression` |
| Forecast and time series | [`forecast/ardl.rs`](../../../finstack-quant/econ/src/forecast/ardl.rs) and `factors` use `series` | [`projection.rs`](../../../finstack-quant/econ/src/projection.rs) uses the forecast bootstrap and [`distributed/bounds.rs`](../../../finstack-quant/econ/src/distributed/bounds.rs) uses `structural_change` |
| Latent and time series | `linear_states`, `bayesian_var` and `factor_models` use `series` | [`seasonal_arima/filter.rs`](../../../finstack-quant/econ/src/seasonal_arima/filter.rs) uses `linear_states` |
| Empirical and latent | [`preparation/repairs.rs`](../../../finstack-quant/econ/src/preparation/repairs.rs) uses `static_factors` | [`factor_var/factor.rs`](../../../finstack-quant/econ/src/factor_var/factor.rs) uses `quantile` |

Markets and time series, and latent and markets, also meet through longer
paths. The shared helpers listed in the first version do not remove these
links. Merging families until the circles disappear would leave most of the
code in one crate again.

## The one candidate: input-output tables

[`macro_econ`](../../../finstack-quant/econ/src/macro_econ/) is the only large
part that stands alone. It has 8,776 lines, about 5% of the crate, and it is
what needs the spreadsheet and ZIP readers.

- **Inbound:** one call.
  [`structural/generations/continuous.rs`](../../../finstack-quant/econ/src/structural/generations/continuous.rs)
  uses its sparse solver, so `econ` would depend on the new crate.
- **Outbound:** a few guards from
  [`checks.rs`](../../../finstack-quant/econ/src/checks.rs). Move the general
  ones into core's validation module. Do not create a third crate to hold them.
  If that is not clean, stop.
- **Public paths:** `econ` exports single items at its root, not whole modules.
  Re-exporting another crate's items breaks the
  [single-path rule](../../../scripts/checks/check_single_path.py#L46), so the
  pilot needs an approved change to that rule.

At 5% of the crate, a good result says nothing about splitting the other 95%.

### When to run it

Run the pilot only if all three are true:

1. [Validation slice 2](ECON-2026-12-31-VALIDATION.md#slice-2--delete-what-is-not-econometrics)
   is finished, so the crate is already smaller.
2. Someone needs it, such as a caller who wants input-output tables without the
   rest of Econ, or an owner who finds Econ edits too slow.
3. The owner has agreed the threshold in advance.

Use the [core measurement rule](CORE-CRATE-SPLIT-2026-12-31.md#measurement-and-stop-rule)
with these workloads: an edit in `macro_econ`, an edit in `regression`, and a
clean build. Proposed threshold: the median time after a `regression` edit falls
by at least 25% and at least 5 s. If it falls short, drop the trial branch,
record the numbers here and close the pilot.

## Any later proposal

A proposal for another econ crate needs all of these before work starts:

- an import graph generated from the source, with no circles;
- a named user or a measured cost that the split removes;
- a numeric threshold agreed before measuring;
- the list of public paths, schemas and bindings that change.

## Open decisions

| ID | Decision | Recommendation |
| --- | --- | --- |
| D1 | Run the input-output pilot | Not now. Revisit after validation slice 2 if someone needs it. |
| D2 | Threshold for the pilot | 25% and 5 s after a `regression` edit |
