# Five additions to the panel features: implementation plan

**Status:** Complete — slices 1–5 are delivered in
[PR #257](https://github.com/jeickmeier/finstack-quant/pull/257), and the owner
approved D1 to D6 as recommended on 27 December 2026. Slices 2–5 were committed
and checked together rather than one at a time. The
[decision records](../../decisions/financial/features/README.md) hold the
delivered rules; the text below is the original plan.

**27 December 2026 · Original plan · Baseline `master` at `9bb46a3a`**

Add five calculations that a review of
[`finstack-quant/features`](../../../finstack-quant/features/README.md) found
missing, in Rust, Python and WASM:

```python
# 1. one signal from several columns
signal = combine_columns(
    panel[["value", "momentum", "leverage"]],
    {"weights": [0.4, 0.4, -0.2], "min_count": 2},
)

# 2. remove duration and sector together, weighted by issue size
residual = neutralize(
    spread, month, panel[["duration"]], groups=panel["sector"], weights=panel["amount"]
)

# 3. a bad print cannot hide inside its own window
score = transform_timeseries(spread, issuer, month, "rolling_robust_zscore", {"window": 6})

# 4. several betas through time, for every fund in the table
fit = rolling_regression(returns, factors, fund, day, {"window": 126})
fit.plot("beta_size", entity=fund, time=day)

# 5. a correlation that lets old days fade
corr = transform_timeseries_pairwise(returns, market, fund, day, "ewma_corr", {"span": 63})
```

| | Today | After |
| --- | --- | --- |
| Average of signals that have gaps | By hand in pandas | `combine_columns` |
| Sector-neutral residual | Dummy columns made by hand; one date that lacks a sector fails the whole call | `groups=` |
| The bad print in the sample notebook (Fir, August 2024) | Rolling z-score 2.04, the highest a six-month window can give | 36.81 |
| Rolling betas on several factors | One series without gaps: `econ.rolling_linear`. A panel: only the residual | Betas, intercept, R² and residual for every name |
| Exponentially weighted correlation | None | `ewma_corr` |

## Overlap with the rest of the library

Each addition was checked against the public functions of `core`, `factor` and
`econ`, and the other crates were searched by function name. The closest
functions were then run. Two overlaps changed the plan: `combine_columns` no
longer offers a plain sum, and slice 4 now exists only for panels (D6).

| Addition | Closest existing function | What this adds |
| --- | --- | --- |
| Combine columns | Core's `CompiledExpr` adds weighted columns in Rust, and one line of pandas does it in Python. `econ.combine_forecasts` works out its own weights from past errors | A mean with the caller's weights that can skip gaps |
| Sector effects and weights | `econ.fixed_effects` gives the same residuals for one date, without weights. It rejects gaps and drops a sector that has one name | All dates in one call, with gaps and weights |
| Rolling robust z-score | None. Core has the median and MAD, which this uses | The score through time |
| Rolling betas | `econ.rolling_linear` gives the same betas for one series, with standard errors. One missing value fails the whole call | Many names, gaps and late starts in one call, plus R² and the residual |
| EWMA correlation | `econ.dcc` fits a model and returns forecasts. The EWMA in core and in the factor crate follows one series at a time | The correlation of two series at every date |

Three more look close and do another job. `decompose_levels` in the factor crate
splits spreads by sector with a calibrated credit model, and takes no exposures
such as duration. `analytics.rolling_greeks` takes one benchmark, and
`multi_factor_greeks` fits the whole sample at once.

The least squares, medians and sums come from core, so no slice adds a second
copy of a method. The one new method is the EWMA correlation.

## Decisions needed

| # | Question | Pick |
| --- | --- | --- |
| D1 | Are the four new names right, and may `rolling_regression` replace `rolling_regression_residual`? [ADR 0003](../../decisions/standards/0003-canonical-public-names.md) protects public names, so a removal needs agreement. | Yes to both. The new `residual` column is the old result, bit for bit, and no notebook uses the old function. The costs: about 30% more time with three factors, and a beta too large to represent now fails the call |
| D2 | Must the factors passed to `rolling_regression` have names? | Yes: a DataFrame or a dict of columns. The result is then an ordinary `PanelTransformResult` with `intercept`, `beta_<name>`, `r_squared` and `residual`, so its tables, JSON and `.plot` already work |
| D3 | When does `ewma_corr` give its first value? The second pair always reads +1 or −1, whatever the data. | After `min_periods` pairs, which defaults to the span, as rolling operations default to the window. The alternative is the second pair, where `ewma_vol` and `ewma_zscore` start |
| D4 | What does `neutralize` do when it gets both weights and `"output": "zscore"`? | Reject the call. A weighted fit makes the weighted mean of the residuals zero, not their plain mean, so standardizing would shift them off neutral |
| D5 | What is the rolling robust score when more than half the window holds one value, such as the daily changes of a rarely marked bond? | Missing, as `robust_zscore` already does across issuers ([record 014](../../decisions/financial/features/14-cross-sectional-standardization.md)) |
| D6 | `econ.rolling_linear` already gives rolling betas for one series without gaps. Is slice 4 still wanted, for panels? | Yes. `features` already runs this fit on a panel and returns only the residual, so the slice adds outputs, not a second method. The alternative is to drop it and call `econ.rolling_linear` once per name, which works only where no value is missing |

Approving these also approves the record changes named in each slice: a new
record 023 and amendments to 006, 013, 019, 020 and 021.

## Design

### How it is built

| Part | Where | What |
| --- | --- | --- |
| Combine columns | `features/src/multi.rs` | New function. The weights are divided by the sum of their sizes, then core's `scaled_dot` adds up |
| Sector effects and weights | `neutralize` in the same file | One 0/1 column for each sector present on the date, less one, beside the intercept. Core's `PreparedDesign` already takes weights |
| Rolling robust z-score | `features/src/timeseries.rs` | One more rolling operation, on the median and MAD kernel that `hampel_filter` and `robust_zscore` share |
| Rolling betas | `features/src/multi.rs` | The loop of `rolling_regression_residual`, keeping the whole fit: `PreparedDesign::solve` for the betas and R², `project_residuals` for the residual |
| EWMA correlation | `core/src/math/stats/online.rs`, then `PairwiseOp` | A new state: two of core's `EwmaMoments` and the correlation between them. The only new numerical code in this plan |

Items 3 and 5 are new values of existing operation lists. They add no function
to either binding, and item 3 works inside `transform_panel` at once.

### Missing values and failures

| | Gives a missing value when | Fails the call when |
| --- | --- | --- |
| `combine_columns` | fewer than `min_count` of the weighted columns are present (default: all) | every weight is zero, or `min_count` exceeds the number of weighted columns |
| `neutralize` with `groups` or `weights` | the row lacks a value, an exposure or a positive weight | a weight is negative, `fit_intercept` is false with `groups`, or a date has too few names or an exposure that is constant inside every sector (the error names the date) |
| `rolling_robust_zscore` | the current value is missing, there are fewer than max(`min_periods`, 2) values, or D5 applies. A constant window gives 0 | the score cannot be represented |
| `rolling_regression` | there are too few complete rows, or the factors are collinear in the window. `residual` also needs a complete current row, and `r_squared` a response that varies | a beta cannot be represented |
| `ewma_corr` | the pair is incomplete (the state is kept), there are fewer than `min_periods` pairs, or one side has not moved yet | `span` is below 1 |

The mean divides by the sizes of the weights that are present: with weights
0.4, 0.4 and −0.2 and the second column missing, the divisor is 0.6. With
nothing missing these sizes add up to 1, so the mean is the plain weighted sum.
A column with weight zero is ignored, gaps included.

A name alone in its sector gets a residual of zero, up to rounding, as `demean`
with `groups` gives it today.

### Evidence

A throwaway Rust program over the public crates, on this baseline. The Python
and WASM bindings were not changed or run.

| Question | Result |
| --- | --- |
| Do the additions agree with the other crates where they overlap? | Yes. Betas equal `econ.rolling_linear` to 2e-14 over 379 windows of the sample notebook's fund. Residuals equal `econ.fixed_effects`, called once per date, to 2e-13 on 7,176 rows. A weighted sum equals `CompiledExpr` to 2e-16 on 378,000 rows |
| Where do those functions stop? | `econ.rolling_linear` fails the whole call on one missing return, or when a factor is flat for one window. `econ.fixed_effects` rejects a missing value and dropped the 24 rows that were alone in their sector. Called once for all dates, it fits one duration slope for all of them, which moves residuals of up to 18 by as much as 7.6 |
| Does `rolling_regression` agree with today's functions in `features`? | Yes. On 12,000 rows the residual equals `rolling_regression_residual` bit for bit. With one factor, the beta equals `rolling_beta` to 8e-16 |
| Are the betas right? | They match numpy least squares to 6e-12 over 2,400 windows, with two factors 0.99 correlated |
| What do the rolling fits cost? | 378,000 rows (300 names, five years of days), three factors: 23 s at a 252-day window and 8 s at 63. The residual alone takes 17 s and 6 s today |
| Does `ewma_corr` match pandas? | Yes, to 2e-15 on 28,696 values at spans 10 and 60 with 5% of rows missing. The recursion takes 0.02 s for 378,000 rows |
| Can that correlation leave ±1? | Only by rounding. Limiting the state at each step never corrected more than 2 machine epsilons in 5 million steps |
| How noisy are its first readings? | Two unrelated series, span 60: the average size of the reading is 1.00 at pair 2, 0.36 at pair 10 and 0.14 at pair 60, against 0.10 in the long run |
| Why sectors less one, beside an intercept? | Raising an exposure's level from 0 to 1e12 moves the residuals by 8e-15. With one column per sector and no intercept it moves them by 7e-4 |
| Is the weighted sector fit right? | It matches numpy weighted least squares to 4e-12, on residuals of about 9. 375,000 rows with 11 sectors take 0.27 s, against 0.11 s without |
| When is the robust score missing on a stale bond? | On daily changes, in 4% of 60-day windows if the mark moves on 60% of days, 43% at half the days and 93% at 40% |
| What does the robust score cost? | 2.0 s for 378,000 rows at a 252-day window, against 1.7 s for `rolling_zscore` |
| How should `combine_columns` add up? | With `scaled_dot`: four columns of 378,000 rows take 0.05 s. The exact weighted mean takes 1.9 s and differs by at most 4e-16 |

Rolling fits, sector fits and robust scores were timed on a tenth of the panel
and multiplied by ten. The chart figures in slices 4 and 5 come from numpy and
pandas on the notebook's own data, with two funds added for slice 4.

## Slices

| Slice | Adds | Records |
| --- | --- | --- |
| 1 · Combine columns | `combine_columns` | New 023 |
| 2 · Sector effects and weights | `groups` and `weights` on `neutralize` | 020 |
| 3 · Rolling robust z-score | `rolling_robust_zscore` | 006, 013 |
| 4 · Rolling betas | `rolling_regression` | 021 |
| 5 · EWMA correlation | `ewma_corr` | 013, 019 |
| 6 · Final gate | | |

Slices 2 to 5 do not depend on each other, so their order can change. The tree
works after every slice.

### Every slice includes

1. The Rust code, both bindings, the stubs and `parity_contract.toml`. A new
   operation also goes into the shared list in `features_wasm_parity.json`.
2. Fixed reference values made with pandas or numpy outside the suites,
   described in
   [`features/tests/data/README.md`](../../../finstack-quant/features/tests/data/README.md)
   and read by the Rust, Python and WASM tests. No test computes an expected
   value ([ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md)):
   the other checks compare two production outputs that must agree. One Python
   test per function calls it by keyword.
3. A fixed-size benchmark in `features_hot_paths`, and a size sweep in
   `features_scaling` for slices 1, 2, 4 and 5.
4. The decision record with its row in the
   [inventory](../../decisions/financial/features/README.md), the crate README,
   the calculation index in `ARCHITECTURE.md` and `changelog/unreleased.md`.
   `coverage.json` is a dated audit snapshot and stays as it is.
5. Its notebook cell, so each slice shows the new result to a reader.

### Slice 1 · Combine columns

1. Add `combine_columns(columns, params)`: the weighted mean of the columns
   present on each row. It takes `weights` (1 each by default, in column order;
   negative flips a column's sign), `min_count`, and the same DataFrame, Arrow
   or list inputs as `neutralize`.
2. Write record 023: the sign rule, the missing-value rule, why there is no
   plain sum, and that the function stays outside `transform_panel`, which
   record 003 limits to one-column operations.
3. Test two values of 1.7e308, whose mean is 1.7e308 although their sum cannot
   be represented.
4. In `03_analytics/feature_transforms.ipynb`, average the duration-neutral
   score with the reverse of last month's change, then turn the result into
   long-short weights.

**Stop here for the owner's review** of the function, its API page, record 023
and the notebook cell.

### Slice 2 · Sector effects and weights

1. Add `groups` and `weights` to `neutralize`: keyword-only in Python, trailing
   and optional in WASM. Follow `groups` on `transform_cross_sectional`. These
   are regression weights: how much each row counts in the fit, not positions.
2. Amend record 020: sector effects, weights and D4. The documentation sends a
   reader who wants one slope for all dates, with standard errors, to
   `econ.fixed_effects`.
3. Reference: numpy weighted least squares on a panel with three sectors, two
   exposures, missing cells, a sector with one name and a date that lacks a
   sector.
4. Compare production outputs: one sector for everyone equals the call without
   `groups`; equal weights equal no weights; sectors without exposures equal
   `demean` with `groups`; and, in a Python test, one date equals
   `econ.fixed_effects`.
5. In the same notebook, extend the duration-neutral cell to duration and
   sector. The setup cell gains an issue-size column.

### Slice 3 · Rolling robust z-score

1. Add `rolling_robust_zscore` with `window` and `min_periods`.
2. Amend record 006 with the score and D5.
3. Document the ceiling of the two existing scores in the stubs, the README and
   records 006 and 013. A window that includes the current row cannot give a
   `rolling_zscore` above (n − 1)/√n: 2.04 for 6 rows, and never 3 below 11
   rows. `ewma_zscore` cannot pass √((1 − α)/α): 1.58 at span 6.
4. Add the new operation to `panel_admission.json`.
5. In the same notebook, put the score beside `rolling_zscore` for Fir: 36.81
   against 2.04 in August.

### Slice 4 · Rolling betas

1. Replace `rolling_regression_residual` with `rolling_regression`, and take
   `window`, `min_periods` and `fit_intercept` as today. Without an intercept
   the result has no `intercept` column and R² is measured about zero.
2. Take named factors: a pandas, polars or Arrow table or a dict of columns in
   Python, `PanelTransformColumn[]` in WASM. Reject blank and repeated names
   with the rule `transform_panel` uses.
3. Delete the old function everywhere (24 files name it). Each of its tests
   moves to the `residual` column with the same expected values.
4. Amend record 021: the four outputs, and betas and R² at a row whose own data
   are missing, as `rolling_beta` gives today.
5. Reference: numpy betas and R² with correlated factors, missing cells and a
   constant response. Compare one factor with `rolling_beta` and, in a Python
   test, one series without gaps with `econ.rolling_linear`.
6. Make the documentation of `rolling_regression` and `econ.rolling_linear`
   point at each other: a panel or gaps here, one series with standard errors
   there. `rolling_beta` stays as the quick form for one factor: 3.2 s against
   14.5 s for 378,000 rows at a 252-day window.
7. `03_analytics/risk_and_factor_analytics.ipynb` already shows
   `econ.rolling_linear` for its one fund. Add two funds and chart three rolling
   size betas over 126 days: the fund that keeps its tilt, one that drops it
   halfway, and one that starts in the second year. The second falls from 0.52
   to 0.02 in the 126 days after the change, and its full-sample beta, 0.31, was
   never its exposure. Draw the new funds last, so the numbers already in the
   notebook stay the same.

### Slice 5 · EWMA correlation

1. Add the state to core: two `EwmaMoments` and the correlation between them.
   It keeps the correlation itself, not a covariance, so units cannot overflow
   it: at scales of 1e200 or 1e-200 a covariance returns NaN and this form does
   not.

   ```text
   for each side:  c = √(1 − α) · σ_old / σ_new
                   s = √(α(1 − α)) · (value − mean_old) / σ_new
   ρ_new = c_x · c_y · ρ_old + s_x · s_y,  limited to [−1, 1]
   ```

2. Add `PairwiseOp::EwmaCorr` with `span` and `min_periods`, which defaults to
   the span rounded up.
3. Amend record 013 with the pair clock and D3, and record 019 with the limit
   at ±1. Core's plain `correlation` never clamps, because near ±1 it recomputes
   the value exactly from the data. A running state no longer has the data.
4. Reference: pandas `ewm(span, adjust=False).corr` on the complete pairs, with
   missing cells and a side that starts constant.
5. Document that α = 2/(span + 1), so a decay of 0.94 is span 32.3, that means
   are removed, unlike the RiskMetrics formula, and that `econ.dcc` is the
   function for a forecast.
6. In `risk_and_factor_analytics.ipynb`, chart the fund's correlation with its
   benchmark around the planted loss of 27 February 2024. The 63-day rolling
   line jumps twice: 0.89 to 0.76 when the day enters the window, and 0.72 to
   0.86 when it leaves. The EWMA line falls once and recovers gradually.

### Slice 6 · Final gate

1. Read both notebooks from start to end and correct the text around the new
   cells.
2. Run `mise run all --full` and the docs-site build, and check both published
   pages.

## Validation for every slice

1. `mise run gen-write`.
2. `mise run rust-lint-crate -- finstack-quant-features` and
   `mise run rust-test-crate -- finstack-quant-features`. Slice 5 runs both for
   `finstack-quant-core` too.
3. `mise run python-build`, `mise run python-test-file -- <changed test files>`
   and `mise run wasm-test`.
4. The changed notebook, through `run_all_notebooks.py`.
5. `mise run slice-gate`, then commit. Doctests stay in the final gate.

## Risks

| Risk | Handling |
| --- | --- |
| Rolling fits are slow on large panels | The method is the one used today. Updating a fit row by row would be faster but would change every result's rounding, so it is a separate decision |
| Sector effects need more names per date: five names in five sectors plus one exposure cannot be fitted | The call fails with the date, its rows and its terms, as record 020 requires. The documentation says to drop thin dates first |
| Users read `ewma_corr` too early | D3, and the documentation gives the noise figures above |
| Other work edits `parity_contract.toml` and the same notebooks | Merge `master` before each slice and regenerate generated files instead of merging them |

## Out of scope

- Forward fill, and `groups` or several input columns inside `transform_panel`.
- Sums, ratios and products of columns: `CompiledExpr` in Rust or plain pandas
  already does them.
- EWMA covariance and beta, and `min_periods` on the other EWMA operations.
- Standard errors for rolling betas: `econ.rolling_linear` gives them for one
  series.
- Weighted, robust or ridge rolling fits.
