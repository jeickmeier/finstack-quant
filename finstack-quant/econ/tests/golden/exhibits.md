# Labelled model exhibits

D176–D178 and E122, reference revision
[`6df1a431`](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9/src/plotting),
MacroEconometricModels 2.1.0. The inventory distinguishes the upstream
dispatch surface from the coordinates that Quant prepares directly. See
[publication examples](publication.md) for host rendering and export.

## Quant input and output

Call `exhibit` with one tagged input. All direct views select stored cells.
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
| `revision` | Previous levels and signed seasonal revisions on the common vintage span. |
| `network` | Prices, sales or profits by sector and cost shares across sector and factor inputs. |
| `policy` | Dated policy path with signed sensitivity bounds when stored. The bounds carry no nominal probability. |
| `arima` | Point forecasts in original units at leads beginning with one. |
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
  to the 100 units of final demand. The 1e−8 absolute tolerance allows
  for iterative market-clearing precision.
* The hand-worked [policy example](counterfactual.md) places date 2
  before date 1 in the input. Ordered by date, its chosen deviations are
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
