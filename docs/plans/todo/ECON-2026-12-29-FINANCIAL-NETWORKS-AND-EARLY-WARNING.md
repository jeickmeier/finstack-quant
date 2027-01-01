# Econ 9.10–9.15 · Financial networks, bubbles and early warning

29 December 2026 · **Research · No date** · Extension to
[Stage 9](../partial/ECON-2026-12-13-09-TIME-SERIES.md) ·
[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
[Econ crate plan](ECON-CRATE-SPLIT-2026-12-31.md).
Track these milestones separately from the
[remaining Econ validation](ECON-2026-12-31-VALIDATION.md) and its
[fixed inventory](../complete/ECON-2026-12-13-COVERAGE.csv).

This is research. It has no date in the
[master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md#waiting-list).
A milestone becomes an implementation slice only when it has:

1. a named user and a decision the result would change;
2. passing [Econ evidence](ECON-2026-12-31-VALIDATION.md) for each input
   method, including the relevant bubble, DCC and regime models;
3. Rust, Python and WASM signatures with units and error behaviour;
4. a named R or Python reference, or a published example where none exists.

None of 9.10–9.15 meets items 1, 3 and 4 today. When work starts, freeze the
9.15 event labels, baseline forecasts and holdout first. Then run 9.10 → 9.11,
9.12, 9.13 and 9.14 independently. Reserve the holdout for the final
comparison. New methods go into the existing `econ` crate.

## Objective and delivery order

Determine whether changes in market structure or explosive price behaviour
give useful advance warning beyond volatility, drawdown and correlation.
Publish separate results for current stress, detection of a change, future
event probability and losses conditional on stress. A test p-value or
curvature statistic alone cannot answer all four questions.

Start with a broad equity index and its historical constituents. The first
decision for methodology review is the event definition in 9.15. Review
each subsequent financial choice before implementing it. The horizons and
thresholds below are proposals. Research candidates require evidence of
incremental value before inclusion in a forecast.

| Order | Milestone | First usable result | Depends on |
| --- | --- | --- | --- |
| 1 | 9.15 · Baseline | Dated events, archived baseline forecasts and alarm scores | 8.6, 9.9, 13.1 |
| 2 | 9.10 · Networks | Rolling market and sector structure | 9.1, 10.8 PCA |
| 3 | 9.13 · Bubbles | First observable explosive episode alarm | 9.2, baseline calendar |
| 4 | 9.12 · Spillovers | Directed shock transmission by horizon | 9.4, 9.6 |
| 5 | 9.11 · Geometry | Curvature compared with simpler graph measures | 9.10 |
| 6 | 9.14 · Systemic risk | Current stress and separate vulnerability estimates | 9.1, 10.4–10.5, dated inputs |
| 7 | 9.15 · Comparison | Held-out contribution of each available family | Baseline and qualified indicators |

Use the same decision calendar to score each addition as it becomes
available. Keep the equity study runnable without banking or exposure
data. Reuse the [latent-state work](../partial/ECON-2026-12-13-10-LATENT.md)
and [shared qualification work](../partial/ECON-2026-12-13-13-SHARED.md)
as their inputs become available.

## Information available at each decision

Follow the [dated replay convention](../../decisions/financial/econ/23-forecast-replay.md).
Freeze the universe, observations, releases and parameters visible at the
cutoff. Record session calendar, time zone, currency, corporate actions,
delistings, index membership, price versus total return, and the treatment
of non-trading days. Preserve missing observations and exclusions. A close
used to compute an alert must precede the decision that consumes it.

Archive the observation period, first availability, decision time, horizon,
model fit cutoff and data vintage. Keep estimated onset, confirmation and
expiry distinct. Fit transforms, thresholds and calibrators inside each
training window. Appending future rows, revisions or index members must
leave earlier archived decisions unchanged.

## Implementation milestones

### 9.10 Financial network construction and spectral analysis

Build rolling Pearson and rank correlations on aligned returns. Reuse
[shrinkage](../../../finstack-quant/core/src/math/linalg/shrinkage.rs),
[PCA](../../../finstack-quant/econ/src/series/pca.rs) and, when qualified,
[dynamic conditional correlation](../../../finstack-quant/econ/src/correlation.rs).
Report sample support, mean correlation, leading eigenvalue share and the
absorption ratio for a declared number of components. Distinguish covariance
and correlation PCA. Compare raw returns with market and sector residuals.

Use [correlation distance](https://arxiv.org/abs/cond-mat/9802256)
`sqrt(2(1 − ρ))` for a minimum spanning tree. Compare tree plus threshold
and fixed-density graphs. Retain vertex labels, edges, distance, original
signed correlation and the selection rule. Report tree length, edge
turnover, density, degree dispersion, paths, clustering, centrality,
communities and cross-sector links. Compare planar filtering (PMFG),
[TMFG](https://arxiv.org/abs/1505.02445), sparse partial correlations and
[random matrix noise controls](https://arxiv.org/abs/cond-mat/9810255)
after the baseline works.

**Check.** Use independent fixed matrices and labelled graph examples.
Exercise tied weights, identical and constant series, missing sessions,
singular covariance, more assets than observations and changing membership.
Verify deterministic tie handling under column permutations. Compare
edge turnover on the common universe separately from membership changes.

### 9.11 Network geometry and topology

Reproduce [Sandhu, Georgiou and Tannenbaum](https://pmc.ncbi.nlm.nih.gov/articles/PMC4928924/)
first. Add correlations of at least 0.85 to the tree and use unweighted hop
distances for this replication. Preserve the
[all-pairs calculation](https://arxiv.org/pdf/1505.05182) separately from
averaging over adjacent vertices. Treat 0.85 as a study parameter.

Compute Ollivier–Ricci curvature as `1 − W₁(μᵢ, μⱼ) / d(i,j)`. Specify
neighbour probabilities, mass retained at the vertex, ground distance and
transport solver tolerances. Report edge or pair values, asset and sector
summaries, market distributions and changes. Keep signed correlations
separate from nonnegative transport masses.

Compare [Forman–Ricci curvature](https://arxiv.org/abs/1603.00386) with
degree controls. On a simple unweighted graph without filled faces, basic
edge curvature is `4 − degree(i) − degree(j)`. Its edge mean is determined
by degrees alone. Compare weighted and triangle-augmented variants separately.
Reserve [Menger and Haantjes curvature](https://pmc.ncbi.nlm.nih.gov/articles/PMC8074692/),
[persistent homology](https://arxiv.org/abs/1703.04385) and
[Ricci flow](https://arxiv.org/abs/2510.15942) for research.

**Check.** Compare fixed independent transport costs and curvature values
on paths, stars and cliques. Cover disconnected pairs, isolated nodes,
zero distances and solver failure. Measure runtime and memory before
all-pairs runs. Repeat the forecast comparison at fixed density, across
[thresholds and windows](https://arxiv.org/pdf/2405.07134) and against
degree-preserving rewiring. Report sensitivity to volatility and market
concentration.

### 9.12 Dynamic connectedness, spillovers and tail dependence

Use the row-normalized generalized forecast error variance shares from
[9.6](../partial/ECON-2026-12-13-09-TIME-SERIES.md#96-structural-identification-and-shock-accounting)
for
[Diebold–Yilmaz connectedness](https://www.nber.org/papers/w17490).
Keep the raw shares and identification settings. At each horizon, entry
`(i,j)` gives the contribution from innovation j to response i. Off-diagonal
row sums measure receipts and column sums measure transmission. Report
sent minus received, pairwise net flows and total connectedness as the
off-diagonal sum divided by system size and expressed as a percentage.

Add rolling estimates and compare Granger links. For
[frequency connectedness](https://arxiv.org/abs/1507.01729), distinguish
contributions relative to the full spectrum from shares normalized within
a band. Reconcile finite-horizon conventions before claiming equivalence.
Use 9.8 for quantile systems. Compare downside co-exceedance and
[tail-event networks](https://www.sciencedirect.com/science/article/pii/S0304407616300161).
Evaluate transfer entropy and multilayer graphs as research extensions.

**Check.** Compare asymmetric, independent and reordered systems against
fixed [ConnectednessApproach](https://cran.r-project.org/web/packages/ConnectednessApproach/index.html)
references with matched lag, horizon and normalization. CRAN has archived that
package, so pin the archived version or compare with
[frequencyConnectedness](https://cran.r-project.org/web/packages/frequencyConnectedness/index.html). Verify transmitter
labels, signs, band denominators and unsupported tail samples. Report
unstable fits. Interpret these links as statistical dependence.

### 9.13 Real-time bubble detection and LPPLS

Preserve the historical dating in
[9.2](../partial/ECON-2026-12-13-09-TIME-SERIES.md#92-unit-roots-variance-ratios-explosive-episodes-and-breaks).
Reuse the recursive right-tailed ADF statistics. Distinguish fixed-start
SADF, flexible-start GSADF and the backward supremum at each endpoint.
Add [Phillips–Shi monitoring](https://elischolar.library.yale.edu/cowles-discussion-paper-series/113/)
on eligible prefixes. Declare initial training length, minimum window,
lag rule, monitoring span, confirmation duration, restart and control of
repeated looks. Address simultaneous searches across assets separately.
Add panel GSADF with cross-sectional dependence preserved in resampling.

Compare the [Homm–Breitung explosive-root test](https://doi.org/10.1093/jjfinec/nbr009)
and [Whitehouse–Harvey–Leybourne monitoring](https://www.sciencedirect.com/science/article/pii/S016920702400133X)
at matched false-alarm rates. Evaluate reverse regression for retrospective
collapse dating. Keep loss of statistical significance distinct from an
observed price collapse. Compare price signals with valuation ratios,
cash flows, rents, income, issuance, turnover, breadth and
[credit-financed booms](https://www.nber.org/papers/w21486).
Record unavailable or economically invalid denominators.

**Research.** Fit log-periodic power law singularity (LPPLS) models over
multiple windows using [stable calibration](https://arxiv.org/abs/1108.0099),
[quantile fits](https://pubmed.ncbi.nlm.nih.gov/27806093/) and
[critical-time intervals](https://arxiv.org/abs/1602.08258). Record fit
constraints, rejected windows, convergence and sensitivity. Report the
fraction of qualifying fits as a diagnostic. Assess any probability forecast
separately in 9.15.

**Check.** Use fixed [exuber](https://kvasilopoulos.github.io/exuber/)
and publication controls. `exuber` currently fails one
[existing comparison](ECON-2026-12-31-VALIDATION.md#known-failures-to-settle),
so it cannot be the only reference. Add a second one, such as
[MultipleBubbles](https://cran.r-project.org/web/packages/MultipleBubbles/index.html),
or a published table. Check size under volatility shifts and serial
dependence, power and delay under repeated explosive episodes, and panel
rejection with correlated series. With three required consecutive rejections
from Monday through Wednesday, Wednesday is the earliest confirmation.
Never credit a forecast to Monday. Include incomplete runs and failed fits.

### 9.14 Systemic risk and financial vulnerability

Deliver each output with its own population, clock and data requirements.

- **Market stress.** Combine realized and implied volatility, drawdowns,
  liquidity, breadth, funding and credit spreads. Compare the
  [ECB composite indicator of systemic stress](https://www.ecb.europa.eu/pub/pdf/scpwps/ecbwp1426.pdf)
  and financial turbulence measured by squared Mahalanobis distance using
  a pre-observation mean and covariance. Compare sequential CUSUM,
  [Bayesian online change detection](https://arxiv.org/abs/0710.3742),
  [covariance breaks](https://arxiv.org/abs/1803.00508) and
  [filtered regimes](../../../finstack-quant/econ/src/switching/regime.rs).
  Record confirmation separately from the estimated change, following
  [BreakAlarm](../../../finstack-quant/econ/src/structural_change/breaks.rs).
- **Banking vulnerability.** Compare quarterly
  [credit-to-GDP gaps](https://data.bis.org/topics/CREDIT_GAPS),
  [debt-service ratios](https://www.bis.org/publ/work421.htm), property
  valuations, cross-border credit and joint credit and asset-price growth.
  For a one-sided HP trend take only the last estimate from each available
  vintage of the [historical filter](../../../finstack-quant/econ/src/series/hp.rs).
  Score against a versioned [IMF crisis chronology](https://www.imf.org/en/publications/wp/issues/2026/05/14/systemic-banking-crises-database-1970-2025-576036)
  at its supported date precision.
- **Institutional vulnerability.** Use [ΔCoVaR](https://www.newyorkfed.org/research/staff_reports/sr348.html)
  for system risk conditional on firm distress versus its benchmark state.
  Use marginal expected shortfall (MES) and long-run MES for firm losses
  conditional on market stress. For [SRISK](https://doi.org/10.1093/rfs/hhw060)
  require dated balance sheets, market equity, a stress scenario and a
  capital threshold. Record tail direction, horizon, currency and units.
- **Exposure scenarios.** Require bilateral liabilities and resources for
  Eisenberg–Noe clearing, exposures and capital for
  [DebtRank](https://arxiv.org/abs/1504.01857), and holdings, liquidity
  and price impact for fire sales. Never substitute correlation edges for
  contractual obligations.

**Research.** Compare variance, recovery time and lag-one autocorrelation
as [critical slowing indicators](https://pubmed.ncbi.nlm.nih.gov/26761792/).
Evaluate [Hawkes excitation](https://arxiv.org/abs/1308.6756) only with
timestamped events and intraday seasonality controls.

**Check.** Compare current stress and past-vintage trends with fixed
independent series. Exercise pure volatility shifts, changing correlations,
revised data and singular covariance. Check conditioning direction, capital
units, missing exposures and asymmetric clearing examples. Evaluate
institution rankings during stress separately from aggregate crisis onset.

### 9.15 Early warning forecasts, calibration and validation

**First proposed study.** Forecast the first closing breach of a 10%
drawdown from a broad equity total-return index's running high within
63 trading sessions. Record the preceding peak and the breach separately.
Count one event until recovery to that high. Exclude origins during an
unrecovered breach. Include distance to the threshold in the baseline.
Report warnings before the peak separately from warnings during the decline.

| Additional candidate outcome | Horizons for review |
| --- | --- |
| Bubble emergence and termination, scored separately | 1, 3 and 6 months |
| Structural change and volatility escalation, scored separately | 5, 21 and 63 trading sessions |
| First 10%, 20% or 30% drawdown breach | 1, 3, 6 and 12 months |
| Systemic banking distress | 4, 8 and 12 quarters |
| Institutional capital shortfall | Declared stress scenario and horizon |

1. Define each event, observable confirmation, horizon convention, recovery,
   censoring and publication delay before fitting. Use an independent outcome
   definition for predictive claims. Label forecasts of a detector's own
   future alarm explicitly. Keep immature labels out of training and scoring.
2. Start with historical frequency, a simple threshold and
   [logit](../../../finstack-quant/econ/src/regression/logit.rs) on recent
   returns, drawdown, volatility, breadth and average correlation. Include
   spreads and implied volatility where available. Compare discrete-time
   hazards for onset and quantiles for severity. Score volatility and large
   gains alongside losses given the different findings on
   [industry booms](https://www.nber.org/papers/w23191) and
   [longer US histories](https://www.nber.org/papers/w34903).
3. Use expanding walk-forward fits. Exclude training outcomes that cross a
   validation boundary. Choose alarm thresholds, persistence, reset rules
   and calibration using training data only. Compare each family alone,
   added to the baseline and removed from the combined model on identical
   origins. Report exclusions and compare coverage before matching.
4. Match alarms to events one-to-one within a declared warning window.
   Report event counts, misses, precision, false alarms per year, time under
   warning and lead-time distributions at equal false-alarm budgets. Report
   Brier and log scores, reliability, precision–recall against prevalence,
   ROC area and loss under declared costs of missed events and false alarms.
5. Reserve a later time period and a second market. Report uncertainty using
   time blocks or crisis clusters and sensitivity to excluding each major
   crisis. Count independent episodes. Keep conclusions inconclusive when
   there are too few events to support a comparison.

**Check.** Replay fixed event calendars including repeated alarms, a missed
event, an alert after onset, overlapping horizons, delayed publication,
pending outcomes and a zero-event period. Verify unavailable metrics and
exclusion reasons. A warning issued after onset earns no advance lead time.
Promote a diagnostic to a forecast input only after a held-out improvement
in probability scores and useful lead time at comparable false-alarm cost.

## Acceptance for each milestone

- Keep calculations in Rust. Ship the same labelled results, errors, units
  and timing semantics through Python and the WASM facade. Update schemas,
  stubs, generated declarations, parity entries and a dated example together.
- Follow [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code).
  Prepare fixed independent references outside test execution. Record data
  rights, versions, conventions, tolerances, seeds and simulation error.
  Tests call production paths and compare unmodified outputs or errors.
- Check each method on Rust, Python, Node and a browser. Bound graph sizes,
  transport work, window counts, resampling and memory before allocation.
  Record performance at representative universe sizes and report failures.
- Run scoped checks for the affected crates and hosts. Regenerate changed
  contracts with `mise run gen-write` before the applicable gate. Run
  `mise run slice-gate` before a slice commit and `mise run all` at plan end.
  Record numerical agreement, host coverage and forecasting evidence
  separately. Publish inconclusive and adverse results alongside successes.
