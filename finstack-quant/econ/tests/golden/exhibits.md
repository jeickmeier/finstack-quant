# Labelled model exhibits

D176–D178 and E122, reference revision
[`6df1a431`](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9/src/plotting),
MacroEconometricModels 2.1.0. The inventory distinguishes the upstream
dispatch surface from the coordinates that Quant prepares directly. See
[publication examples](publication.md) for host rendering and export.

## Quant input and output

Call `exhibit` with one of 49 model adapters or the explicit `series` input.
All direct views select stored cells.
They preserve the input scale, including fractional variance shares, and
never choose an estimator or refit a model. Supply source and vintage in
`source`, the horizontal quantity and its unit, and measurement units in
the order of the original variables. A policy instrument unit describes
the shock. The corresponding path needs the outcome unit.

| Tag | Direct views and axes |
| --- | --- |
| `did` | Event contrasts and confidence limits at signed event dates, including the zero reference. |
| `shocks` | Structural and generalized responses from impact, structural, raw and normalized generalized FEVD from lead one, and dated history by contribution, initial conditions, deterministic terms or observations. The response label identifies accumulation. Stored structural intervals follow the selected coordinates. |
| `var`, `dynamics` | Responses from zero, variance shares and point forecasts from one. Structural shocks use their own names. |
| `projection` | Pooled or state-specific local responses, cumulative when fitted, with pointwise or simultaneous limits. Each state has a separate horizon path. |
| `linear` | Coefficients with category labels and confidence limits, residuals, leverage and Cook distances at retained original row indices. |
| `correlogram` | ACF and PACF starting at zero, and signed-lag cross-correlation when available. |
| `spectrum` | Per-bin powers, real and imaginary cross power, coherence, phase in radians and gain at frequencies in cycles per sample. |
| `transfer`, `filter_response` | Real and imaginary components, gain and available phase in radians. A transfer also includes two-sided spectral density. For AR and Burg spectra, pass the fit's `response` as the transfer. Frequencies are cycles per sample. |
| `revision` | Previous levels and signed seasonal revisions on the common vintage span. |
| `network` | Prices, quantities, sales, profits, markups and household shares by sector. Wages, factor payments and endowments use factor labels. Cost shares span sector and factor inputs. Quantities and endowments use benchmark prices and wages. |
| `decomposition` | Sector output change, technology, combined final demand and residual as groups. Additive tables may also contain level, mix and destination details of final demand. Multiplicative changes are ratios. |
| `policy` | Dated policy path with signed sensitivity bounds when stored. The bounds carry no nominal probability. |
| `policy_shifts` | Instrument shifts in each instrument's own unit at the original decision and any subsequent decisions. |
| `transition` | Realized levels in solution order by date starting at zero. |
| `arima` | Point forecasts in original units at leads beginning with one. |
| `ardl`, `ardl_prediction`, `ardl_simulation` | Residuals at retained quarters, conditional means at forecast quarters, or simulated predictive medians with central 80% prediction limits. Failed simulation summaries leave gaps. |
| `ardl_bounds` | Permanent-step multipliers from impact, with one unit per expanded driver. Negative branches keep the sign of the step. |
| `bvar`, `bayesian_var`, `tvp_var` | Predictive medians by variable and lead, with stored P10 and P90 endpoints. The interval kind is prediction. The nominal level is 0.8 even if the predictive mean is unavailable. |
| `draw_diagnostics` | Effective sample sizes and R-hat by named coordinate of a draw summary. Missing cells are gaps. Entirely unavailable diagnostics are omitted. |
| `particle` | Predicted and filtered scalar means and effective sample sizes for state and parameter particles by one-based sampling stage. A stage is a date for chronological filters and a likelihood power step for tempered samplers. |
| `risk_replay` | Signed actual, VaR and available ES by target date. A missing or failed forecast leaves a gap while the realization remains visible. |
| `conditional_var` | Driver means grouped by scenario starting with the first quarter ordinal, including quarters pending at the decision date. All paths must have the same date and driver axes. |
| `quantile` | One coefficient curve per named term against quantile probability. Supply one unit per term. Retain the fit's bootstrap confidence level and limits when available. |
| `iv`, `fixed_effects` | Same diagnostic choices as linear regression, using the stored structural or within-estimator fit. An unavailable diagnostic fails explicitly. |
| `logit`, `count` | Fitted probabilities and expected counts respectively by zero-based training row. |
| `choice`, `censored` | Fitted probabilities per named category, or expected observed outcomes in original units, by zero-based training row. |
| `rolling` | Coefficients with available pointwise HAC confidence limits at the original window end periods. Supply one unit per term. |
| `robust` | Fitted values, raw residuals and weights by zero-based training row. Weights use a separate ratio scale. |
| `hp` | Trend and cycle groups in original units at observed integer dates. |
| `seasonal` | Original, adjusted, trend, seasonal, calendar and irregular components by zero-based observation index. With multiplicative decomposition the last three are factors. Requires an available decomposition. |
| `garch`, `volatility_forecast` | In-sample variance and standardized residuals from row zero or forecast variance and volatility from lead one. Supply squared units separately from one-period return units. |
| `kalman`, `linear_state` | Predicted, filtered and smoothed state means by zero-based input date, or forecast observation means starting at lead one. Supply labels and units for the selected dimension. |
| `regime`, `switching` | One variable per state in model order (`state 1`, `state 2`, …) with `predicted`, `filtered` and `smoothed` groups. Regime uses original row indices including the lag offset. Switching uses modeled period labels. |
| `pca` | Fraction of total transformed variance by retained component starting at one. |
| `static_factor` | Common and residual groups per named series, in original units, by zero-based row. |
| `dynamic_factor` | Filtered and smoothed factor scores in initialization order by original monthly ordinal. The smoothed path uses the entire selected vintage. |
| `sarima` | Point forecasts at leads beginning with one. The result omits the nominal level, so the view cannot attach or relabel its stored limits. |
| `series` | Any other labelled table of estimates or diagnostics. Supply one path per variable, shock and group, optionally with category labels and paired interval endpoints. |

For other result types in the inventory, the caller must identify the
original table and supply explicit `series`. For a matrix, use a series
per row and named categories on the column axis. For a fan with multiple
stored intervals, give each level a distinct group. For distributions,
use the table's existing bin positions and masses. These paths expose
numeric cells. Selection does not calculate a kernel density, quantile,
histogram, or diagnostic. Renderer-specific chart geometry, such as a
heatmap or histogram, belongs to the consumer.

Use exact labels in requested display order. The default retains source
order. Select `variable`, `shock`, `group`, `series` or `overlay` to
partition panels. The consumer chooses the grid and can request shared
axes across each call. A missing y value denotes a gap. Both limits may
also be absent at a supported estimate. Interval limits need to be ordered
but need not contain the point, as for a biased bootstrap distribution.
Sharing y requires one measurement unit. Common category axes require
exact labels and positions. Applications escape the original Unicode text
at each rendering destination.

## Additional direct views

The [model tests](../shared/exhibits_models.rs) and
[diagnostic tests](../shared/exhibits_diagnostics.rs) pass fitted results
directly to the publication API. Schema examples supply inputs only.

* Three events in four independent rows with a common binary logit
  intercept give probability 0.75. A symmetric sample censored at −2 and
  2 has zero expected observed outcome. Allow 1e−9 for the iterative fits.
* The [rolling regression](../hac.rs) has first and last four-row
  slopes 2 and 1.4 at periods 4 and 8 within 1e−13. The
  [asymmetric lag regression](distributed.md) has a negative-branch impact
  of 0.4724171226263267 within 1e−10. The quarterly ARDL with one lag
  uses residual dates 1 through 11. Its first forecast quarter is 12.
* [External risk forecasts](../risk.rs) are zero at dates 25 and 27,
  absent at date 26. The realized values are −1, 1 and −2. A supplied
  two-coordinate chain table has an unavailable constant-coordinate ESS,
  slope ESS of 32 and no scale reductions. The Bayesian VAR and
  time-varying VAR each have two forecast leads and 80% predictive limits.
* The dynamic factor grid spans months 0 to 17. A single calibration
  gives parameter ESS one at all three particle stages. A transition
  starting at zero with shock −2, floor −1 and persistence one half
  gives −1 on impact and −0.25 at date two within 1e−9.
* The one-sector decomposition moves gross output from 100 to 200,
  a change of 100 within 1e−10. All discrete labels, ordinals and
  supplied binary-exact values require exact equality.
* The [first-difference filter](frequency.md) removes the constant
  component, leaving its phase undefined. At Nyquist the gain is two,
  the phase is zero, and input variance two gives two-sided density
  eight. The complex transfer check uses the original 2e−12 tolerance.

* In the [clustered quantile control](2026-12-30-shared.md#quantile-bootstrap-table-reference),
  the 75th-percentile slope is 12 and its lower bootstrap limit is 3.45.
  The 25th-percentile slope's upper limit is 12. Slopes use distinct
  units from the intercept. Limits are unavailable at other levels.
* The two binary groups have one and three successes among four trials
  each. The equal-exposure Poisson example has mean count 2. Symmetric
  unit residuals around the line with intercept 2 and slope 2 put the
  last Huber fitted value at 6. Four within-unit changes of 1, 3, 1 and
  3 imply slope 2 for a common unit change in dose. The IV contrast of
  outcome means is 4 for a treatment contrast of 1.
* Linear input has zero HP cycle. The third quarterly observation of the
  X-11 example is 17. A two-column sample with second column twice the
  first has rank one. Its sole component explains all variance and the
  static factor reconstructs the initial second observation as −2.
* The Bayesian VAR example checks predictive metadata, variable order
  and refusal of alternate coverage. The conditional VAR example checks
  unrestricted and stress labels, including the decision quarter 12
  (released value 0.02) and restricted quarter 13. A fixed AR coefficient
  of one half gives a two-period forecast of 1 from the final level 4.
* With prior mean 10 and equal prior and observation variances, seeing
  12 gives state mean 11. A missing date and a random walk preserve it
  through forecast lead two. The linear state example starts at zero
  with prior variance 1 and observation variance 3. Seeing 4 and then
  a missing value gives final smoothed state 1.
* [Markov likelihood controls](../markov.rs) give state-one posterior
  probability 0.75. The [independent regime reference](../fit.rs)
  gives smoothed and filtered probabilities 0.80536788098555 and
  0.96222512822465 at row five, with the original 2e−6 optimizer tolerance.
  The [GJR reference](../volatility.rs) gives next-period variance
  5.069066681934672e−5 within 1e−10. These examples preserve the original
  statistical tolerances. Other analytic cases use absolute tolerances
  of 1e−10 for factorizations and 1e−9 for iterative fits. Metadata and
  discrete axes use exact comparisons.

## Independent controls

The Rust cases in [shared/exhibits.rs](../shared/exhibits.rs) use the
following predeclared targets.

* The explicit publication table is a hand-authored four-quarter example.
  Output takes −2, −1, missing and 0.25. The extreme lower limit is −3
  for output and the extreme upper limit is 1.25 for prices. Select prices
  first. The note at quarter one applies to output only. Binary-exact
  coordinates and copied strings including angle brackets and ampersands
  require exact equality. Reimported bounds of −2 to 0.25 clip limits and
  must fail validation.
* The two-variable triangular shock model reuses the
  [independent R controls](shocks.md). The first equation responds to the
  second shock with 0, 0.2 and 0.18. Its two-step share is
  0.007936507936507936. At date 11 the level is 1.52 and the initial
  contribution is 0.52. The 1e−11 absolute tolerance follows the source
  calculation. The dyadic first-shock response is exactly 2, 1, 0.5.
* In the two-period adoption panel from
  [the causal tests](../causal/did.rs), treated changes are 6 and 2,
  control changes 3 and 1. The sole non-reference effect is 2. Entity
  influence variance is 2.5. The pointwise 95% normal endpoints are
  −1.0989751615228083 and 5.098975161522808. The 1e−8 absolute bound
  accommodates differences in normal quantile implementations. Reference
  time −1 carries zero estimate and zero limits.
* A four-sample alternating unit signal is the discrete Nyquist basis.
  Its entire unit mean-square lies at 0.5 cycles per sample. The 1e−12
  tolerance covers roundoff in the Fourier transform. A single sector
  with no intermediate sales or shocks has benchmark gross sales equal
  to the 100 units of final demand. Gross production, factor payments
  and endowments are also 100. The markup, household share and wage
  ratio equal one. The 1e−8 absolute tolerance allows
  for iterative market-clearing precision.
* The hand-worked [policy example](counterfactual.md) places date 2
  before date 1 in the input. The optimal shift is −1.5 percentage
  points at decision date zero. Ordered by date, its chosen deviations are
  −0.5 and 0.5. Signed bounds are [−1.25, 0.25] and [−1, 0.875].
  The projection tolerance of 2e−9 is inherited from that example.
* For the centered design (−1, 0, 1) with intercept, the least-squares
  line has intercept 1 and slope 1.5. The analytic residuals
  (0.5, −1, 0.5) are orthogonal to both columns. Allow 1e−12 for the
  floating-point solve. The explicit quarterly revision table starts at
  index 12 and ends at 15. Its signed dyadic entries require exact copies.
* The [centered two-series VAR control](../series/var.rs) gives rate
  forecasts 20.333333333333332 and 19.97222222222222 in the independent
  NumPy calculation. The [scalar structural law](../structural/dynamics.rs)
  gives responses 0.3, 0.24 and 0.192. Allow 1e−11 for floating-point
  projection and propagation. An intercept-only white-noise forecast is
  its sample mean of 2 to within 1e−12.
* Two undemeaned basis vectors with their only ones at positions zero
  and one have an exact unit cross-correlation at lag −1. In the
  [binary shock projection](../structural/counterfactual.rs) the first
  four observations have mean 2 and the final four mean zero. Use the
  original 2e−9 tolerance. There is no requested bootstrap, so no joint
  interval is available.

## Upstream result and view inventory

The table groups the 304 public first-argument types declared by
`plot_result` under the
[plotting API file list](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/api/plotting.md).
To check it offline, inspect the 302 long declarations and two short
system-regression methods in the pinned source. Read the `view` branches,
shared view tuples and MCMC dispatcher, plus the `kind` options for
baseline paths and causal effects. The first identifier is the default.
“Default” alone denotes a single dispatch without a named view selector.
Display styles, statistics, series subsets and interval options are
separate controls. These are upstream identifiers, independent of the
Quant input tags above.

| Source under `src/plotting` | Julia result types | Julia view identifiers |
| --- | --- | --- |
| engine/models_structural | HASteadyState | distribution, lorenz, policy |
| engine/models_structural | StateSpaceModel, QFMSpanningResult, QFMLoadingConstancyTest, QuantileVARModel | default |
| engine/models_structural | QuantileFactorModel | factors, loadings, variance, scree |
| engine/models_structural | QuantileFactorGrid | factors, loadings, ic, rank |
| engine/models_structural | QFMICResult | ic, scree, loss |
| engine/models_structural | QuantileFactorPanelModel | coef, factors, loadings |
| engine/models_structural | QuantileFAVAR, VBQuantileFAVARPosterior | factors, coefficients |
| engine/models_ts | ARCHModel, FIGARCHModel, FIEGARCHModel, SVModel | volatility, diagnostics |
| engine/models_ts | GARCHModel, EGARCHModel, GJRGARCHModel, IGARCHModel, APARCHModel | volatility, diagnostics, news_impact |
| engine/models_ts | CGARCHModel | components, volatility, diagnostics, news_impact |
| engine/models_ts | GARCHMIDASModel | components, weights, diagnostics |
| engine/models_ts | FactorModel, DynamicFactorModel, OccBinIRF, OccBinSolution, FAVARModel, BayesianFAVARPosterior | default |
| engine/models_ts | StructuralDFM | irf, impact, fevd, factors, shocks, loadings |
| engine/models_ts | GeneralizedDynamicFactorModel | eigenvalues, common, variance |
| multivariate/bayes | PriorPosteriorOverlap, PosteriorPredictiveCheck, IdentificationDiagnostics, PosteriorMode | default |
| multivariate/bayes | PriorPredictiveResult | density |
| multivariate/bayesfan | BayesianDSGESimulation, MFVARPosterior, GLPHyperparameters | default |
| multivariate/bayesfan | TVPVARPosterior | volatility, coefficients |
| multivariate/fevd | FEVD, BayesianFEVD, LPFEVD | default |
| multivariate/hd | HistoricalDecomposition | default |
| multivariate/hd | BayesianHistoricalDecomposition | fan, stacked |
| multivariate/irf | ImpulseResponse, BayesianImpulseResponse, LPImpulseResponse, StructuralLP, QuantileImpulseResponse | default |
| multivariate/mcmc | BayesianDSGE, BVARPosterior | trace, density, running, acf |
| multivariate/mcmc | MCMCDiagnostics | default |
| multivariate/nowcast | NowcastResult | overview, heatmap, contributions |
| multivariate/nowcast | NowcastNews | releases, groups, individual |
| multivariate/nowcast | GDFMNowcastResult | default |
| multivariate/pvar | PVARModel | oirf, girf, fevd, stability |
| multivariate/pvar | PVARStability | default |
| multivariate/svar_setid | SignIdentifiedSet | fan, joint, median_target |
| multivariate/svar_setid | BayesianSetIdentifiedSVAR, RobustBayesResult, AriasSVARResult, UhligSVARResult | default |
| multivariate/svar_statid | MarkovSwitchingSVARResult | regimes, B0, transition |
| multivariate/svar_statid | GARCHSVARResult | volatility, shocks |
| multivariate/svar_statid | SmoothTransitionSVARResult, ExternalVolatilitySVARResult, NonGaussianMLResult, NonGaussianDiagnostics, SVARHypothesisTest, GMMMomentSelectionResult, FundamentalnessTestResult, SufficientInformationTestResult | default |
| multivariate/svar_statid | ICASVARResult | mixing, unmixing, shocks |
| multivariate/svar_statid | NonGaussianGMMResult, LewisTVVResult | mixing |
| multivariate/svar_statid | SVSVARResult | B0, volatility |
| multivariate/svar_statid | ProxySVARResult | B0, impact |
| multivariate/svar_statid | MaxShareResult | Q, eigenvalues |
| multivariate/svar_statid | SVARModel, SVECResult | B0 |
| multivariate/svar_statid | SVARMAModel | regime_map, shock_densities, roots |
| multivariate/svar_statid | LMSSVARResult, LanneLuotoGMMResult | qq, density |
| regression/crosssection | CrossSectionData | hist, binscatter, scatter, density, correlations, pairs |
| regression/diagnostics | VARModel, VECMModel | diagnostics |
| regression/did | DIDResult, EventStudyLP, LPDiDResult, BaconDecomposition, HonestDiDResult, NegativeWeightResult, PretrendTestResult | default |
| regression/gmm | AbstractGMMModel | default |
| regression/io | ExtractionResult, PriceModelResult, ImpactResult, NetworkStatsResult, IOMultipliers, LinkageResult, LeontiefModel, BFEquilibrium, ProductionNetwork, BFWedgeDecomp, BFMisallocation, BFLocal, BFElasticities, BFShockCurve, ExportDecomposition, VerticalSpecialization, SDAResult, RASResult, RegionalFootprintResult | default |
| regression/nonparametric | KernelDensity, KernelRegression, LowessFit | default |
| regression/panel | PanelData | lines, binscatter, scatter, quantiles, spaghetti, groups |
| regression/panel_coef | PanelRegModel, PanelIVModel | coef, diagnostics |
| regression/panel_coef | PMGModel, OrderedModel, MultinomialLogitModel, MultinomialMarginalEffects, OddsRatio, TobitModel, TruncRegModel, CointRegModel, SURModel, ThreeSLSModel, PanelLogitModel, PanelProbitModel, PanelCointRegModel, RIIIADiagnostic, RILogitModel | default |
| regression/panel_coef | HeckmanModel | outcome, selection |
| regression/panel_coef | RIDiscreteChoiceSolution | choice_curves, kkt |
| regression/penalized | PenalizedRegModel | paths, cv |
| regression/reg | RegModel | diagnostics |
| regression/reg | LogitModel, ProbitModel | probabilities, classification |
| regression/reg | MarginalEffects, StabilityResult, InfluenceStats, PoissonModel, NegBinModel, QuantileRegModel, RobustRegModel, RDDResult, RegDiagnosticResult, WildClusterBootstrap, AndersonRubinCI | default |
| regression/reg | SelectionResult | paths, final |
| structural/counterfactual | PolicyCounterfactual, SpanningDiagnostic, CounterfactualHistory, ForecastSufficiency, PolicyForecast | default |
| structural/counterfactual | OPPResult | delta, paths |
| structural/counterfactual | OPPSequence | fan, decomposition |
| structural/counterfactual | CounterfactualMoments | sd, correlations |
| structural/counterfactual | PolicyCausalEffects | outcomes, instruments |
| structural/counterfactual | BaselinePath | all, outcomes, instruments |
| structural/ct_olg | CTSteadyState | distribution, policy, lorenz |
| structural/ct_olg | CTTransition, BlanchardOLGSolution, CTTwoAssetTransition, LifeCycleTransition | default |
| structural/ct_olg | CTTwoAssetSolution | consumption, density, deposit, liquid_drift, illiquid_drift |
| structural/ct_olg | LifeCycleSteadyState | profiles, distribution, policy |
| structural/dcegm | DCEGMSolution | policy, threshold |
| structural/dcegm | DCEGMDistribution | aggregates, shares, wealth |
| structural/dcegm | DCEGMEquilibrium | overview, policy, distribution |
| structural/dcegm | DCEGMTransition | default |
| structural/dsge_extra | PerfectForesightPath | levels, deviations |
| structural/dsge_extra | KalmanSmootherResult, DSGEEstimation, DeterminacyMap, ObservableSearchResult, DSGEVARLambdaProfile | default |
| structural/dsge_extra | ABCDSystem | eigenvalues, singular_values |
| structural/dsge_extra | InvertibilityResult | eigenvalues |
| structural/dsge_extra | InnovationsRepresentation | eigenvalues, gain |
| structural/dsge_extra | ShockRecoverabilityResult | leads, contemp |
| structural/dsge_extra | DSGEVARIRFAudit | irf_comparison, wedges |
| structural/dsge_extra | DSGEVARPrior | phi, both, sigma |
| structural/dsge_extra | DSGEVARPosterior | irf, draws, lambda |
| structural/ha_dynamics | HADSGESolution | distribution_dynamics, distribution, inequality |
| structural/ha_dynamics | KrusellSmithSolution, DenHaanAccuracy, SSJImpulseResponse, HAGridDiagnostics, KhanThomasTransition, IntermediaryTransition | default |
| structural/ri | RationalInattentionProblem, RIEstimationResult, CGTestResult | default |
| structural/ri | SimsKalmanSolution | irf_by_capacity, fevd, water_filling, gains |
| structural/ri | DynamicRISolution | attention_path, omega |
| structural/ri | MultiBlockRISolution | irf, capacity_split |
| timeseries/ardl | NARDLMultipliers | multipliers |
| timeseries/ardl | NARDLModel | multipliers, diagnostics |
| timeseries/ardl | ARDLModel | coef |
| timeseries/ardl | ARDLBoundsTest, ARDLLongRun, NARDLSymmetryTest | default |
| timeseries/arima | AbstractARIMAModel | fit, acf, roots, diagnostics |
| timeseries/arima | ARIMAOrderSelection | aic, bic |
| timeseries/fceval | ForecastEvaluation | metrics, theil |
| timeseries/fceval | MincerZarnowitzResult, DMTestResult, ClarkWestResult, ForecastCombination, StateLPModel, SmoothLPModel, PropensityLPModel, LPIVARBand | default |
| timeseries/fceval | LPModel, LPIVModel | irf, diagnostics |
| timeseries/filters | HPFilterResult, HamiltonFilterResult, BeveridgeNelsonFilterResult, BaxterKingFilterResult, BoostedHPFilterResult, BandpassFilterResult, X13FilterResult, SteadyStateKalman | default |
| timeseries/forecast | ARIMAForecast, VolatilityForecast, VARForecast, BVARForecast, ConditionalForecast, VECMForecast, LPForecast, MIDASForecast, ThresholdForecast, STARForecast, NowcastForecast | default |
| timeseries/forecast | FactorForecast | both, factor, observable |
| timeseries/forecast | GrowthAtRiskResult | fan, density, gar |
| timeseries/mgarch | MGARCHModel | correlations, covariance_heatmap |
| timeseries/midas | MIDASModel | weights, fit, diagnostics |
| timeseries/nonlinear | ThresholdModel | regimes, ssr, diagnostics |
| timeseries/nonlinear | STARModel | transition, weights, diagnostics |
| timeseries/nonlinear | MSModel | probabilities, filtered, diagnostics |
| timeseries/spectral | ACFResult, SpectralDensityResult, CrossSpectrumResult, TransferFunctionResult | default |
| timeseries/spectral | FHLZModel | common, innovations, factors, irf |
| timeseries/spectral | CointegratedGDFM | common, irf, idiosyncratic |
| timeseries/spectral | BandPassGDFMResult | comparison, variance_share |
| timeseries/spectral | EurocoinResult | indicator |
| timeseries/spectral | SpectralFEVDResult | stacked, grouped |
| timeseries/spectral | TimeVaryingGDFM | heatmap, connectedness |
| timeseries/teststat | BubbleResult, ADFResult, KPSSResult, PPResult, ERSResult, NgPerronResult, HEGYResult, LLCResult, IPSResult, BreitungPanelResult, FisherPanelResult, HadriResult, MoonPerronResult, PANICResult, PesaranCIPSResult, KaoResult, PedroniResult, WesterlundResult, EngleGrangerResult, PhillipsOuliarisResult, ParkAddedResult, LjungBoxResult, BoxPierceResult, DurbinWatsonResult, BDSResult, VarianceRatioResult, GrangerCausalityResult, VECMGrangerResult, LMTestResult, LRTestResult, EqualityTestResult, HansenInstabilityResult, NormalityTestResult, FactorBreakResult, PanelTestResult, PVARTestResult, VECMRestrictionTest, VARStationarityResult, OnatskiQTestResult, OnatskiEDResult | default |
| timeseries/teststat | AhnHorensteinResult | ratios, eigenvalues |
| timeseries/teststat_breaks | AndrewsResult, ZAResult, ADF2BreakResult, FourierADFResult, FourierKPSSResult, GregoryHansenResult, JohansenResult | default |
| timeseries/teststat_breaks | BaiPerronResult | criteria, breaks |
| timeseries/timeseries | TimeSeriesData | line, binscatter, scatter, hist, density, correlations, growth |
