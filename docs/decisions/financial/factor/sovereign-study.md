# Credit hierarchy study on euro sovereign spreads

The largest difference between groups appears in the first holdout. Frozen
loadings leave 16.92 bp of monthly residual RMS among the three-member
buckets and 3.34 bp in the seven-member bucket. The groups contain different
countries. The difference cannot identify a causal effect of membership
count. Issuer residual proxies also have material errors.

## Design and data

The [Rust example](../../../../finstack-quant/factor/examples/sovereign_credit.rs)
reads [fixed decimal spreads](../../../../finstack-quant/factor/examples/data/sovereign_spreads.json)
and calls the public calibrator, forecast, level and period APIs. Run from
the repository root with an existing `target` directory.

```sh
mise exec -- cargo run --locked -p finstack-quant-factor --example sovereign_credit > target/sovereign.jsonl
jq -r '. as [$date,$case,$result] | [$date,$case,($result.Err // "admitted")] | @tsv' target/sovereign.jsonl
```

The 2027-01-01 run used the factor worktree based on
`54cce58c9851d1eb25a100d695e210ac7b4084ae`, `calibrated_v1`, locked
dependencies, Rust 1.100.1, dev profile on aarch64-apple-darwin and no
random sampling. The example's SHA-256 was
`94308e1fe7371cec156d440a1adc98026422ea7a7e27f1cf67ab986b1dc39f5c`.
The run after [single-rounding annualization](credit-variance.md)
used binary SHA-256
`3172b8351a237f6891481f49fe177d68d071fc4dd6c4b3eb2dfd36f92b79093e`.
A second execution reproduced JSONL SHA-256
`c4b35bae922affc7da00f6ce9cb1ae217c4ab12edaec02bd103826fb161d8607`.
Of 57 cases, 56 returned 24 changes each. The same monthly forecast
failed admission as before the annualization change. All 1,344
held-out rows were unchanged. Exact arithmetic checked 276 annual
sample variance estimates, 688 residual history volatilities, 12
proxy results and 2,196 normalized coefficient pairs. Of these
estimates 112 sample variances and 184 issuer volatilities changed,
by at most 4.55 × 10⁻¹³ bp² and 2.85 × 10⁻¹⁴ bp respectively.

The preceding run with both covariance conversions corrected used binary SHA-256
`4b2f4199a264114684e17a1c9c1887c31b73d3fbede690b0958a23267cf99767`.
It produced 56 sets of 24 changes. One monthly forecast failed the
[computed PSD check](#conditioning-and-covariance-error). A second
execution reproduced JSONL SHA-256
`08ee079db8eec13cecf8b188ff75b86fe1f3c6a2b8ccaeebd041a3b2a68aa9e3`.
Across the 56 common cases with the original normalization, all
held-out changes were identical. The maximum change among 87 annual
off-diagonal pairs was 2.274 × 10⁻¹³ bp² and among 159 static
correlation pairs was 2.221 × 10⁻¹⁶. Independent squared midpoint
comparisons checked all 2,196 normalized annual and forecast pairs.
The R comparison reproduced the tables below.

An intermediate run correcting only the inverse conversion used binary SHA-256
`faf3a57c03b50099a35ad921375e2cb05dedc5f03d29dcd40ce87c87f0b455c9`.
Of 57 cases, 53 returned 24 changes each. Four failed the strict PSD
check described [below](#conditioning-and-covariance-error). Repeating
the run with that binary reproduced JSONL SHA-256
`1cbd0eaf057a32c01b0d77dc03b16ab850eeb9bc3c09fd54a564b8ae78e856c3`.

Before the [covariance normalization correction](matrix-invariants.md),
binary SHA-256
`5376fcbafe55bd6a31ce3bb4f2ba150d77cd2f82888297946baa3e1b3434ddf2`
admitted all 57 cases and produced JSONL SHA-256
`598dbc8edcfb11479b7288f723ffd1a7d0b80ad3a5f1f1eeba2ce2f2829db02b`.
The 53 common results with the intermediate run differed only in 248 reported static correlation
entries, representing 124 symmetric pairs. Exact rational midpoint
checks confirmed the 675 off-diagonal pairs in the admitted annual
matrices. The largest correlation change was 2.22 × 10⁻¹⁶. The independent R comparison reproduced every common row at
the reported precision. The controls, exposures and observations stayed
fixed throughout.

The earlier run used binary SHA-256
`5766daab9334dae1a3b559a89f0238f4d4b22d168b8514174a19c3540b77c234`
and produced JSONL SHA-256
`f9b9f1114941b50c4ab422e2fba8ed67093d89545858f447f63b7641ba71906a`.
A comparison with the next run found two changes. Covariance matrices now carry
horizons and credit bp coordinates. Unsupplied issuer durations now
remain absent instead of acquiring a one-year value. The estimates,
held-out changes and independent comparisons were unchanged. The
digests identify these executions only. They impose no byte-level
test or cross-platform reproducibility claim.

The ECB publishes these data through [Eurostat, monthly EMU criterion yields](https://ec.europa.eu/eurostat/databrowser/view/irt_lt_mcby_m/default/table).
See the [definitions](https://ec.europa.eu/eurostat/cache/metadata/en/irt_lt_mcby_esms.htm) and
[API extract](https://ec.europa.eu/eurostat/api/dissemination/statistics/1.0/data/irt_lt_mcby_m?lang=EN&sinceTimePeriod=2013-12&untilTimePeriod=2024-12).
The extract identifies its update as `2026-12-11T11:00:00+0100`. Raw response
SHA-256 `3f81086a4a1143c7b2b8f2d3822adebd289fb131c4ff0e3505fc4c387162beb4`.
The frozen study input has SHA-256
`8dce259131c5d240251ec2782230c0fded4450b7553bb1158831ab9c99ae3250`.

All 133 observations per series are monthly means of approximately ten-year
government yields. Label each month by its calendar end. Subtract DE from
each series in decimal arithmetic and divide the percentage-point difference
by 100. For example, December 2013 EA 2.96% and DE 1.80% give 0.0116.
EA less DE supplies the generic spread. The panel covers euro members in
December 2013 with complete observations apart from DE, the comparator.
EE and EL each lack observations. No gap filling or clipping was used.
Cohorts follow the [ECB accession chronology](https://www.ecb.europa.eu/ecb/history-arts-culture/history/emu/html/index.en.html).

| Study groups | Founders (1999) | Later |
| --- | --- | --- |
| North | AT, BE, FI, FR, IE, LU, NL | SK |
| South | ES, IT, PT | CY, MT, SI |

These are study labels. They carry no rating or relative-value judgment.
The EA aggregate includes issuer data, constituents change over time,
and sovereign spreads capture liquidity and benchmark effects. The common
monthly cut does not represent simultaneous tradable quotes. This is a
retrospective complete-panel study on a fixed vintage, subject to selection
and revision effects. No issuer durations are supplied, and some spreads
are negative. The experiment uses equal weights. The separate
[DTS contract](credit-panel.md) owns the positive-weight requirement.

## Method provenance and controls

The primary specification for the bespoke estimator is the accepted
[sequential fit](credit-beta-peel.md), [fold policy](credit-buckets.md)
and [residual cascade](credit-residual-volatility.md) recorded in
`a77240e84f5bb42624ea4fece031613d1f6ab9c7`. The earlier source at
`cbacc51349661edaf4a0bb29b92abd406aa7fe0b`,
`finstack-quant/factor/src/credit/calibration/peel_fit.rs`, documents
leave-one-out estimation, inclusive application and relative degeneracy
screening. Earlier implicit proxy behavior has no authority over the
accepted policy. The calibrated artifact records the actual settings and
input identities. None of these controls was optimized on held-out error.

- At each December 2018, 2020 and 2022 anchor, fit 60 monthly changes from
  61 consecutive observations. Freeze the model and decompose the next 24
  changes through December 2020, 2022 and 2024 respectively. Training
  windows overlap. Holdout windows are disjoint. Equal fixed weights make
  differences of frozen levels comparable to the fitted change process.
- Use [monthly annualization](credit-variance.md), region then cohort and a
  two-member minimum at each level. The minimum admits a peer for a
  leave-one-out fit. SK folds at the second level. Elect dynamic estimation
  with minimum 60 and no overrides. All other loadings require identified
  fits. Constant regressors, unavailable peers and structurally redundant
  levels cannot establish a fitted loading. The relative centered
  sum-of-squares screen is `1e-12` of the response dispersion. Only the
  singleton substitution studies authorize unit proxies.
- Compare the original order, cohort first, elected unit loadings, and
  explicit halfway shrinkage toward one. Use diagonal covariance throughout
  this loading comparison to isolate the peel. Compare eligible peers with
  global substitution by lowering only the second membership threshold to
  one and requiring respectively two peers or eight with global permission.
- For [systematic covariance](credit-covariance.md) compare Sample margins
  under Diagonal, FullSampleRepaired, Ridge with 4 annual bp² added per
  axis, and [scaled-identity Ledoit–Wolf](../core-numerics/covariance-shrinkage.md).
  The ridge corresponds to 2 bp annual independent volatility. Also use
  FullSampleRepaired with normalized zero-mean EWMA at the immediate binary64
  predecessor of one, a numerical stress. The projection controls are 200
  iterations, Frobenius convergence tolerance `1e-10` and maximum Frobenius
  distance 0.25. They are explicit experimental limits, with no claim of
  statistical optimality. Compare all five on the regional and nested
  bases. Record rejected runs separately.

## Independent estimates and held-out performance

Independent calculations used R 4.6.1, outside tests and the example.
Recover integer bp from the source's two-decimal yields. For each training
column use `lm(y ~ x)` with intercept and retain only the slope, first on
generic changes, then on row means over peers excluding that issuer.
Subtract the applied loading times the inclusive row mean computed before
any updates at that level. Apply the frozen coefficients to future changes.
For example, Italy's generic, region and cohort loadings at the three
anchors are respectively (1.9891681, 0.2721223, −0.0352818),
(2.8913463, −0.6450157, −0.6051619) and (3.2544303, −0.5406409, −0.9944789).
No held-out regression was supplied to the engine.

Comparing the original-order `diagonal` results with those independent
estimates, the largest observed absolute differences were 2.44 × 10⁻¹⁵
across 126 loadings including folds, 9.95 × 10⁻¹⁴ bp over 1,008 individual
held-out adder changes, and 1.42 × 10⁻¹³ annual bp over 42 historical
volatilities. These are descriptive differences for this run, distinct
from the much larger forecast errors below. The comparisons use
`model.issuer_betas` in issuer order and `changes[].d_adder` in date and
issuer order. The [controlled regression](../../../../finstack-quant/factor/tests/factor/credit_holdout.rs)
uses a separate small panel with analytical controls.

The first six numerical columns use RMS of monthly adder changes over
all issuer-months in the indicated subset. The last column uses the
mean absolute error of 14 forecast annual volatilities against each
issuer's held-out sample standard deviation times √12. All units are bp.
The first two subsets are drawn from the original order. Each alternative
uses the full set of issuers.

| Holdout | Seven | Threes | All | Reverse | Unit | Halfway | Original vol MAE |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 2019–20 | 3.34 | 16.92 | 11.78 | 9.41 | 8.26 | 9.31 | 11.58 |
| 2021–22 | 4.95 | 15.04 | 10.70 | 10.53 | 8.70 | 9.38 | 14.28 |
| 2023–24 | 2.37 | 7.22 | 5.23 | 5.02 | 4.65 | 4.71 | 9.81 |

Contemporaneous inclusive means mechanically explain some of their members'
variation, especially with elected unit coefficients. Lower adder RMS
alone cannot rank predictive models. The three loading alternatives change
the residual itself. For example, elected units reduce adder RMS in
2023–24 while increasing volatility MAE to 11.51 bp.

### Peer concentration

Activating the singleton leaf absorbs SK's residual. To avoid evaluating a
proxy against that mechanical zero, measure its error against the future
dispersion of the same issuer's residual before that leaf, observable in
the frozen configuration where the singleton folds. This measures the
risk displaced by self-inclusion. It cannot recover latent idiosyncratic
risk. Report annual bp volatility and the largest contributor's fraction
of the global sum of 13 eligible historical volatilities.

| Holdout | SK observed | SK own estimate before leaf | North mean (7) | Global mean (13) | Largest global contributor |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2019–20 | 42.82 | 47.53 | 15.91 | 38.70 | 39.45% |
| 2021–22 | 29.92 | 39.05 | 14.40 | 26.44 | 17.86% |
| 2023–24 | 19.57 | 38.51 | 12.52 | 23.49 | 23.00% |

Every North proxy understates this comparator. Even with equal weights,
one issuer supplies nearly two fifths of the global mean at the first
anchor. The global substitution errors change sign across holdouts.

### Forecasts and serial dependence

The sample estimate uses R `var` of generic changes, and EWMA uses
`weighted.mean` of their squares with powers 59 through 0. For the
[flat horizon](credit-horizons.md) comparison use eight disjoint calendar
quarters of generic changes. Variances are in horizon bp². Lag one is
the Pearson correlation of the first 23 held-out monthly changes with
the last 23.

| Holdout | Sample month | EWMA month | Observed month | Lag one | Sample quarter | Observed quarter |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 2019–20 | 55.8090 | 55.0667 | 59.3841 | 0.192 | 167.4271 | 136.5000 |
| 2021–22 | 54.8573 | 54.1167 | 13.1304 | 0.256 | 164.5720 | 64.5714 |
| 2023–24 | 42.8008 | 42.1500 | 15.3623 | −0.258 | 128.4025 | 35.1429 |

The near-one limit estimates a second moment around zero. The fitted
variance rate overstates realized quarterly dispersion in all three
samples. Conditional scaling does not model serial dependence or changes
in the variance rate. Eight quarters cannot separate those effects.

### Conditioning and covariance error

For each estimator, compare its monthly forecast against R `cov` on
the 24 held-out factor changes in the same order. Report Frobenius error
in bp² and the spectral condition number from `kappa(exact = TRUE)`.
The regional basis comprises generic, North and South. The independent
Ledoit–Wolf calculation uses the centered population divisor, the
Frobenius intensity in CORE-NUMERICS-11 and each window's own mean diagonal.
The estimated intensities are 0.579816, 0.281502 and 0.454048.

| Regional forecast | 2019–20 error / condition | 2021–22 error / condition | 2023–24 error / condition |
| --- | ---: | ---: | ---: |
| Diagonal | 72.51 / 4.92 | 48.96 / 5.82 | 35.80 / 5.43 |
| FullSampleRepaired | 69.77 / 6.25 | 49.29 / 6.01 | 35.90 / 5.52 |
| Ridge | 70.03 / 6.13 | 49.43 / 5.84 | 36.39 / 5.33 |
| LedoitWolf | 62.50 / 1.86 | 43.31 / 3.18 | 31.49 / 2.14 |
| Near-one EWMA | 70.91 / 6.44 | 48.72 / 6.01 | 35.17 / 5.38 |

LedoitWolf has the smallest error here. The nested basis illustrates a
different risk. When every South child is active, the size-weighted mean
of both child factors equals the parent factor times one minus the mean
applied parent loading. The centered factor panel is structurally rank
deficient. Under [zero-pivot admission](matrix-invariants.md), rounding
can distinguish a computed semidefinite matrix from one with a negative
pivot. Independent conditioning exceeded 10¹⁶ in each nested sample fit.

Of the 56 admitted runs, 18 reported a projection with distances between
1.83 × 10⁻¹⁵ and 4.50 × 10⁻¹⁵. On the nested Sample basis the 2018 and
2022 anchors required distances 2.33 × 10⁻¹⁵ and 2.55 × 10⁻¹⁵ respectively.
The resulting monthly condition numbers were about 6.1 × 10¹⁵ and
2.8 × 10¹⁵. Projection delivered admissibility without reliable
invertibility. The Ridge condition numbers were about 690, 200 and 234,
and the LedoitWolf numbers were 5.1, 13.5 and 16.1. LedoitWolf improved
on Sample by 34.93 bp² in 2019–20.

The 2020 nested Sample estimate passed the annual and quarter-year
checks with computed terminal pivot +2.4416 × 10⁻¹⁷. Its monthly
forecast failed at row 5 with −2.5544 × 10⁻¹⁶. Independent elimination
on the rounded monthly covariance gave a final pivot of −1.3893 × 10⁻¹⁴ bp².
The annual inputs can be reconstructed from the corresponding Ridge
diagnostics before adding the diagonal increment.

Independent exact elimination established positive definiteness for
165 of the 168 matrices returned. In the 2020 near-one EWMA case,
each computed terminal pivot was +2.4416 × 10⁻¹⁷. The exact pivots
on the stored annual, quarterly and monthly covariances were
−4.9164 × 10⁻¹⁴, −1.2291 × 10⁻¹⁴ and −4.3124 × 10⁻¹⁵ bp².
Each has one negative eigenvalue. The [computed criterion](../core-numerics/matrix-factorization.md)
provides no exact PSD certificate. In particular, these observations
cannot establish safe inversion or nonnegative variance for every hedge.
Peer and global forecasts passed both checks.

#### Earlier executions

In the intermediate run four nested cases at the December 2020 anchor failed. Exact integer
elimination on the binary64 entries of the previously accepted matrices
independently established the sign of the final Schur pivot. The pivot
values below are in bp². They are distinct from the dimensionless
computed pivots used by the production check.

| Case | First rejection | Computed correlation pivot | Covariance pivot |
| --- | --- | ---: | ---: |
| Sample | Annual covariance, row 5 | −2.0223 × 10⁻¹⁶ | −1.2906 × 10⁻¹³ |
| Near-one EWMA | Annual covariance, row 5 | −2.0223 × 10⁻¹⁶ | −1.4200 × 10⁻¹³ |
| Peer | Monthly forecast, row 6 | −1.5968 × 10⁻¹⁶ | −1.1793 × 10⁻¹⁴ |
| Global | Monthly forecast, row 6 | −1.5968 × 10⁻¹⁶ | −1.1793 × 10⁻¹⁴ |

The Sample correlation passed directly before rescaling. The peer and
global cases passed annual and quarterly computed checks before monthly
scaling. Their annual and quarterly stored covariances already had a
negative exact pivot, despite passing in correlation units. The exact
test and the accepted computed test can differ near singularity.
Independent exact elimination confirmed positive definiteness for all
159 matrices in the 53 completed runs. The accepted [covariance contract](credit-covariance.md) requires the
result to pass at its requested scale. No fit was retried. The original
run recorded 18 projections, a 2020 nested Sample condition number near
1.3 × 10¹⁶ and 2021–22 Sample error of 132.79 bp², against 136.98 bp²
for LedoitWolf. That Sample figure is historical. The separate regional
forecasts and diagonal substitution experiments in the tables all ran
successfully under the corrected normalization.

## Historical allocation evidence

[Acerbi and Tasche, equation 3.3](https://arxiv.org/abs/cond-mat/0104295)
supports integration over a quantile interval including partial mass at
an atom. [FACTOR-008](position-historical-risk.md) sets the P&L sign,
gain floor and ES-proportional VaR allocation locally. For the
[tied regression](../../../../finstack-quant/factor/src/risk/position/tests.rs)
at 99% and 250 scenarios the tail mass is 2.5. One observation of
(−100, 0) and three quarters each of (−50, 0) and (0, −50) give raw ES
−70, allocations −55 and −15, boundary VaR −50 and VaR allocations
−275/7 and −75/7. In contrast a full third observation would overweight
the boundary. Changing only the worst loss to −200 in this illustration
would leave VaR fixed while moving ES to −110. Eligibility with 2.5
observations provides little protection against single-event sensitivity.
These controls do not estimate a population tail from the sovereign panel.
