# Models reference data

How each file was derived, what it covers and why its tolerance holds.
[fixtures.toml](../../fixtures.toml) records the origin of each file. The tests
are in [goldens/rust/tests/models/](../../rust/tests/models/); run them with
`mise run goldens --rust --filter models`.

| File | Test | Written by |
|------|------|------------|
| `vol_models_quantlib.json` | `volatility.rs` (the price panel is a slow test) | `gen_vol_golden.py` |
| `quantlib_implied_vol.json` | `volatility.rs` | `generators/quantlib/implied_vol_reference.py` |
| `merton_reference.json` | `merton.rs`; `mc_bond` in `../valuations/merton_mc.rs` | `gen_merton_golden.py` |
| `production_lr_quantlib.json` | `binomial_tree.rs`, and the WASM valuations goldens | `generators/quantlib/lr_quantlib_reference.py` |
| `sabr/*.json` | `sabr.rs`, and the Python SABR goldens | `generators/academic/sabr_smile_reference.py` |
| `models_independent.json`, `models_credit_independent.json` | WASM `models_independent.test.mjs` | `generate_models_independent.py`, `generate_models_credit.py` |
| `credit_factor.json` | `../factor/credit_levels.rs`, and the Python and WASM factor goldens | `generate_credit_factor.py` |
| `credit_levels.json` | `../factor/credit_levels.rs`, and the Python and WASM factor goldens | `generate_credit_levels.py` |
| `model_prices.json` | `model_prices.rs`; the Python and WASM suites read the cap/floor strip and variance-gamma cases | `generate_model_prices.py` |
| `entity_recovery.json` | `entity_recovery.rs` | `generators/academic/entity_recovery_reference.py` |

## Suites

### `credit_factor.json` — independent replay of a calibrated credit artifact

The Rust, Python and WASM suites load the same
[calibrated artifact](../../../finstack-quant/factor/tests/data/canonical/credit_factor_model.json).
The `replay` reference uses only the
[raw decimal spreads](../../../finstack-quant/factor/tests/data/monthly_credit.json)
and the settings below. The older `canonical_quarter` check scales supplied
variances and covers only the forecast transformation.

Run `uv run --no-sync python goldens/data/models/generate_credit_factor.py`
with NumPy 2.5.5. For the 23 month-end changes through March 31, 2024,
the `calibrated_v1` case fits centered generic and leave-one-out rating
slopes by least squares, applying each slope without an intercept. All
six names clear the 12-observation history minimum. Thresholds are one,
shrinkage is off and the six equal five-year durations cancel in DTS
weighting. Rating means use opening spreads for changes and closing spreads
for the anchor. Each rating-region bucket has one member with an elected
unit proxy and a zero residual override. The quarterly covariance is
diagonal with three times the sample variance of monthly changes in bp².

Absolute tolerances allow for binary64 spread differencing and the effect
of centered regression on small spread changes. The loading allowance is
1e-12. Applying these coefficients to levels around 100 bp motivates
1e-10 bp for anchors. The 1e-12 bp² allowance for the quarterly covariance
is shared with the existing scaling check. A separate negative case edits
a single finite, date-aligned history entry to check that the loader
replays the calibration. These controls exercise the published methodology
on this panel and make no claim about forecast accuracy.

### `vol_models_quantlib.json` — 123 cases

Volatility models against QuantLib 1.42.1 and independent high-precision
formula evaluations. Regenerate from the repository root with
`PYTHONPATH=. uv run --with QuantLib==1.42.1 --with mpmath python goldens/data/models/gen_vol_golden.py`.
For only the exact CEV SABR cases, run
`uv run --no-sync python -m goldens.generators.academic.sabr_smile_reference --write-volatility-panel`.
Cases deserialize as a serde-tagged enum keyed on `model`:

| `model` | Cases | Tolerance | Notes |
|---------|-------|-----------|-------|
| `black76` | 45 | 5e-9 rel | Undiscounted, unit annuity; implied-vol round trip at 1e-8 abs |
| `sabr_lognormal` | 24 | 1e-10 rel | Exact CEV distance with Hagan midpoint correction, beta ∈ {0, 0.5, 1}, plus displaced Black |
| `heston` | 18 | 1e-6 rel | Gatheral / little-trap formulation, T ∈ {1, 5, 10} |
| `svi` | 12 | 1e-12 rel | Raw SVI total variance; mpmath 50-digit reference |
| `bachelier` | 8 | 5e-9 rel | Includes negative forwards and strikes; round trip at 1e-8 abs |
| `bsm` | 6 | 5e-9 rel | Spot prices with continuous dividend yield |
| `sabr_normal` | 7 | 1e-10 rel | Exact CEV distance with Hagan midpoint correction; the three beta = 0 cases (one cross-zero) independently use B.70a via mpmath |
| `rough_heston_classical` | 3 | 5e-3 rel | H = 0.499 against classical Heston |

Convention mapping, because a mismatch here looks like a pricing bug:

- Black-76 and Bachelier expected prices are **undiscounted** — QuantLib
  `blackFormula` was called with `discount = 1.0`, matching the unit-annuity
  convention of `black76_price`/`bachelier_price`. The discount factor `exp(-rT)` is
  recorded separately in the fixture for provenance only.
- BSM expected prices are discounted spot-based values, computed via
  `blackFormula` on `F = S·exp((r-q)T)` with `discount = exp(-rT)`.
- SABR wing quotes are checked against the defining exact CEV difference and
  the selected Hagan midpoint correction (MODELS-ANALYTIC-13), not QuantLib's
  wing approximation. The independent generator evaluates the formulas with
  80-digit Decimal arithmetic. At beta zero, Normal uses the original signed
  gap across zero and keeps the 50-digit mpmath evaluation of Hagan (2002),
  eq. B.70a. Each SABR case names its source in `reference`.
- SVI has no QuantLib analytic counterpart; it is adjudicated against mpmath at
  50-digit precision.

The 5e-9 closed-form tolerance is not slack. Adjudicated against 50-digit mpmath,
finstack's `norm_cdf` (`libm::erfc`) matches to near double precision, while
QuantLib's CDF carries up to ~2.5e-9 on far-OTM tail prices — where finstack is
the more accurate side.

Every price case must run. The runner checks each section count and requires
unique identifiers. It applies the stated relative limit to every positive
price, including the two out-of-the-money premiums below 1e-15.

The independent inversion panel in `quantlib_implied_vol.json`
contains 106 unit-annuity quotes. QuantLib 1.43 reproduced both sides of all
45 Black-76 and eight Bachelier scenarios in the 1.42.1 panel exactly. Use
the annual volatility supplied to QuantLib as the reference with 1e-8
absolute tolerance, scaled by the normal-volatility magnitude above one.
Two Black-76 inputs at forward 100, expiry 0.25 and volatility 0.10 need
explicit boundary outcomes because rounding dominates their time value.

- The strike 60 call is 39.99999999999999. Require validation below intrinsic.
- The strike 150 put is 50.00000000000001. Inverting its exact binary64
  premium above 50 by bisection of the equivalent out-of-the-money Black
  call using the complementary error function gives 0.10574609513832378.
  The absolute tolerance stays at 1e-8.

References: QuantLib 1.42.1; Hagan et al. (2002) "Managing Smile Risk";
Albrecher et al. (2007) "The little Heston trap"; Gatheral (2004); El Euch &
Rosenbaum (2019).

### `merton_reference.json` — 79 cases

Merton structural credit and jump-diffusion models against published examples
and QuantLib 1.43, generated by `gen_merton_golden.py`
(`uv run --no-project --with QuantLib==1.43 python gen_merton_golden.py`). The generator never
calls the engine: each expected value is transcribed from its source or computed
by an independent implementation. Cases deserialize as a serde-tagged enum keyed
on `model`, and each names its source in `reference`:

| `model` | Cases | Tolerance | Source |
|---------|-------|-----------|--------|
| `kmv_published` | 5 | 5e-5 abs (asset value 500 abs) | MATLAB `mertonmodel` documentation example, printed values |
| `equity_inversion` | 4 | 1e-6 rel | Hull (2022) Example 24.3 plus payout and 5-year cases; independent Newton solve |
| `black_cox` | 8 | 5e-9 abs | QuantLib `AnalyticBinaryBarrierEngine` |
| `jump_bates_limit` | 9 | 1e-7 rel | QuantLib `BatesEngine`, vol-of-vol 1e-4 |
| `jump_quantlib_table` | 27 | 1e-2 abs | QuantLib `test-suite/jumpdiffusion.cpp` table, transcribed |
| `jump_series` | 8 | 1e-6 abs | Merton (1976) Poisson series, independent implementation |
| `cds_par_spread` | 6 | per case, ~5e-10 to 5e-9 abs | QuantLib `MidPointCdsEngine` on the model's survival function |
| `cds_calibration` | 2 | per case, ~5e-9 abs on volatility | `from_cds_proxy_spread` on a QuantLib par spread; expected volatility is the generating one |
| `hazard_curve` | 3 | 5e-9 abs at pillars, ≤ 1.4e-8 abs between | Closed-form survival at pillars; QuantLib `HazardRateCurve` between them |
| `mc_bond` | 4 | 3 standard errors (0.15 to 0.27 % of par) | Closed-form exogenous-recovery risky bond; 200,000 paths, seed 20261124 |
| `report` | 3 | per check | `merton_report` fields against the references above |

The last five groups are model-level. Their tolerances are not chosen per
case by hand: the generator propagates the 5e-9 default-probability tolerance of
`black_cox` through each formula on the reference values, and the derivation is
in the fixture's `meta.extra.tolerances`. `mc_bond` is priced by
`goldens/rust/tests/valuations/merton_mc.rs`, because the engine lives in the
fixed-income crate; `merton.rs` only counts those cases.

Convention mapping:

- `kmv_published` treats MATLAB's `Liability` as the debt barrier and its
  `Drift` as the physical asset return, so distance to default and default
  probability are the physical-measure ones. Tolerances are half a unit of the
  last printed digit.
- `equity_inversion` reports the risk-neutral `d2`, `N(-d2)` and the endogenous
  debt spread. The Hull case is checked at generation time against an
  independent R replication of the textbook example; the book's own printed
  figures were not available to transcribe. The three payout and multi-year
  cases use the payout convention `finstack-quant-models` documents (`e^{-qT}` on assets),
  so they pin solver accuracy; only the zero-payout cases are externally
  anchored.
- No case has a valuation date: every input is a year fraction. QuantLib's
  evaluation date (2026-01-15, recorded in the fixture) only anchors its flat
  term structures.
- QuantLib has no structural credit model. `black_cox` prices a down-and-in
  cash-or-nothing call plus put paid at expiry and divides by the discount
  factor, which is the risk-neutral hitting probability. A barrier growing at
  `g` is a flat barrier under dividend yield `payout_rate + g`.
- The installed QuantLib Python wheel does not export `JumpDiffusionEngine`.
  `jump_bates_limit` uses the near-degenerate Bates setup of QuantLib's own
  `testAnalyticAndMcVsJumpDiffusion`, and the generator asserts it against the
  Poisson series at QuantLib's 2e-8 relative tolerance.
- `jump_quantlib_table` holds QuantLib's recomputed values, not Haug's printed
  ones, which QuantLib notes are not converged. Haug's total volatility and jump
  share are stored already mapped to `sigma`, `mu_jump` and `sigma_jump`. The
  generator asserts every transcribed row against the series at 1e-2.

- The model-level groups need quarter and month steps, which are not whole days
  on a 365-day year, so they run QuantLib on Actual/360 with 360-day years.
  A null `barrier_growth_rate` is the terminal barrier; a number is the
  first-passage barrier growing at that rate.
- `cds_par_spread` follows `MertonModel::cds_par_spread`: a quarterly premium
  grid in year fractions (no IMM dates, calendar or settlement lag), flat
  continuously compounded discounting at the model rate, protection and
  half-period accrual on default discounted at the period midpoint, and an
  ACT/360 premium on an ACT/365F time axis. QuantLib accrues 0.25 per quarter,
  so its par spread is divided by 365/360. The reference is the ratio of
  QuantLib's default and coupon legs, not `fairSpread()`, which also carries an
  accrual rebate. The survival nodes are N(-d2) for a terminal barrier and the
  QuantLib Black-Cox hitting probability for a first-passage one. The generator
  asserts both legs against a hand-written O'Kane sum at 1e-12 relative.
- `cds_calibration` covers terminal-barrier geometric Brownian models only,
  which is all `from_cds_proxy_spread` builds.
- `hazard_curve` checks survival only. The hazard of each pillar holds on the
  interval ending at it, which is QuantLib's backward-flat `HazardRateCurve`.
- `mc_bond` prices are dirty, in percent of par, with exogenous recovery:
  `recovery × notional` paid at the end of the step in which default is
  recognised (maturity for a terminal barrier), and a coupon paid only on
  survival to its date. This is not Merton's endogenous debt value, where
  recovery is the terminal asset value; `equity_inversion` covers that through
  `debt_spread`. The runs use no antithetic sampling, so the standard error is
  the exact standard deviation of the closed-form outcome distribution over
  `sqrt(num_paths)` and is fixed in the fixture before any run. The first-passage
  cases rely on the engine's Brownian-bridge crossing test being exact for an
  exponential barrier; the one with recovery discounts it at step ends in the
  reference too, as the engine does. A miss is a finding: do not re-seed.
- `report` checks default probability, distance to default, implied spread,
  debt spread, CDS par spread and implied equity for a supplied model, and the
  KMV default point (short-term debt plus half of long-term debt) with the
  calibrated asset value and volatility for an equity source.

Not covered by an external reference: `merton_report` grades (the master scale
has no reference here), implied equity of a first-passage model, CreditGrades
and jump-diffusion dynamics in the model-level groups, and the Monte Carlo
engine's PIK, toggle, endogenous-hazard and dynamic-recovery features.

References: MathWorks `mertonmodel`; Hull (2022); QuantLib 1.43; Black & Cox
(1976); Merton (1974, 1976); Haug (1998); O'Kane (2008); Crosbie & Bohn (2003).

### `model_prices.json` — 16 cases

Prices and laws that the crate tests hold only loosely, or for one period only.
`uv run --no-sync python -m goldens.data.models.generate_model_prices` writes it
in about half a minute with QuantLib and NumPy.

| `model` | Cases | Reference | Tolerance |
|---------|-------|-----------|-----------|
| `hull_white_cap_floor` | 1 | Black formula on bond ratios, 80 quarterly periods, stepped volatility | 1e-12 abs |
| `refinancing_burnout_expected_smm` | 1 | Gauss-Hermite over the prepayment factor at zero refinancing incentive, 60 months | 1e-11 abs |
| `variance_gamma` | 2 | Black-Scholes averaged over the gamma clock, `nu` = 1e-4 | 1e-8 abs |
| `implicit_heat_step` | 2 | Exact decay of the first sine mode, 50 and 200 nodes | 1e-12 abs |
| `lattice_bond` | 1 | Discount factors of the input curve | 1e-5 abs |
| `variance_replication` | 2 | Carr-Madan sum over SVI prices, 64 and 256 strikes | 1e-10 abs |
| `cir_call` | 1 | Noncentral chi-square law | four standard errors |
| `autocallable`, `credit_line_call`, `cheyette_rough_call`, `hull_white_callable` | 4 | NumPy simulation | four standard errors |
| `migration` | 2 | Matrix exponential, 5 and 10 states | five standard errors plus five paths per cell |

`hull_white_callable` pays 100 on the call date, or 100 at 3.25 years with no call.
Its reference uses a quadratic call policy, as the test does. Backward induction with
the optimal policy (128 Gauss-Hermite nodes, linear interpolation on 14,001 centred
rates from -0.21 to 0.21) gives 90.605943, about 0.002 below it.

The bands come from the reference samples or the exact law and were fixed before
the engine ran. The engine's own standard error plays no part, so a wrong error
estimate cannot widen its own band.
