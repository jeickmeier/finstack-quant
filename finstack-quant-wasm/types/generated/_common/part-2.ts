// Generated from the finstack-quant crates' shared JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type { AdderVolSource, Adjustment, AdjustmentBasketCap, AmountOrScalar, AttributeFilter, AttributionFactor, AttributionMeta, BetaSource, BreachInclusionReason, BucketWeighting, CellSource, CellStatus, CovenantOutcome, CovenantValue, CreditCompositionState, CreditFactorModelSchema, CreditModelSource, Currency, CurveState, CurveType, DateWire, DayCount, DayCountContextState, DependencyType, DownturnMethod, DrcSector, DrcSeniority, EvalWarning, FactorType, ForecastFadeShape, ForecastSpec, ForecastTrendMethod, FxConversionPolicy, HazardCalibrationOrigin, HeadroomOverflow, HierarchyDimension, Id, ImpliedWingPolicy, IndeterminateReason, InstrumentJson, InstrumentSchema, Interpolation, IssuerBetaMode, IssuerBetaPolicy, LoadPhase, LocalVolGridKind, MarketDataTarget, MarketMapping, MarketScalar, MatchingConfig, Money, MoveUnit, NodeType, NodeValueType, NonNegativeF64Wire, ObservationCutoff, PanelFrequency, PanelSpace, PeriodCalendar, PeriodId, PeriodKind, PiecewiseConstantCurve, RateCalibrationCurveRole, RateCalibrationMethod, RateCalibrationOisCompounding, RateCalibrationOrigin, RateCalibrationQuote, ResidualContributionSource, RiskMeasure, RollupMethod, SamplingEndpointFlag, ScalarTimeSeries, SchemaVersion, ScoringModel, ScoringZone, SeasonalMode, SeedWire, Severity, SimmCreditSector, SimmRiskClass, StochasticVolParameters, TableColumnData, TableColumnRole, ThresholdSource, UnavailableReason, UnmatchedPolicy, UnmodelledReason, VolConstruction, VolInterpolationMode, VolModel, VolQuoteType, VolSurfaceAxis } from './part-0.js';
import type { BumpSizeConfig, CalibrationOutcome, CapFloorHullWhiteModel, CapitalStructureCashflows, CapitalStructureSpec, CarryDetail, CheckReport, ClaimLien, ClaimObligor, ClaimRecovery, CollateralPool, CreditCalibrationDiagnostics, CreditCarryDecomposition, CreditFactorAttribution, CreditHierarchySpec, DateRange, DividendEvent, FactorCorrelationMatrix, GenericFactorSpec, InflationSeries, IssuerTags, SabrParameterData } from './part-1.js';

/**
 * P&L contribution from a single hierarchy level.
 */
export interface LevelPnl {
  /**
   * Optional per-bucket breakdown keyed by dotted bucket path
   * (e.g. `"IG.EU.FIN"`). Empty when
   * `CreditFactorDetailOptions.include_per_bucket_breakdown == false`.
   */
  by_bucket?: {
    [k: string]: Money;
  };
  /**
   * Human-readable level name (e.g. `"rating"`, `"region"`, `"sector"`,
   * or a custom dimension key).
   */
  level_name: string;
  /**
   * Aggregate P&L for this level across all buckets.
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * Checked credit model with reusable validation and snapshot identity.
 *
 * Calibration and deserialization establish validity. Field access borrows
 * the underlying [`CreditModelData`]. Any mutable borrow, including a nested
 * field edit, invalidates both results before the caller can make changes.
 * Construct supplied models with [`CreditFactorModel::try_from`].
 */
export interface CreditFactorModel {
  /**
   * Factor level values at the calibration anchor date.
   */
  anchor_state: LevelsAtAnchor;
  /**
   * Calibration anchor date (`as_of`).
   */
  as_of: DateWire;
  /**
   * Bucket-mean weighting used at calibration and required at decompose.
   *
   * [`BucketWeighting::Equal`] artifacts must not be DTS-weighted at
   * decompose; [`BucketWeighting::Dts`] artifacts rebuild weights from
   * persisted [`IssuerBetaRow::spread_duration`] × current spread (bp).
   */
  bucket_weighting: BucketWeighting;
  /**
   * History window consumed by calibration.
   */
  calibration_window: DateRange;
  /**
   * Existing factor-model config (factors, covariance, matching).
   */
  config: FactorModelConfig;
  /**
   * Structured calibration diagnostics for programmatic coverage checks.
   */
  diagnostics: CreditCalibrationDiagnostics;
  /**
   * Embedded factor histories (recommended for self-contained artifacts).
   *
   * A calibrated source can replay its panel if this derived copy is omitted.
   */
  factor_histories?: FactorHistories | null;
  /**
   * Reference to the generic PC factor series.
   */
  generic_factor: GenericFactorSpec;
  /**
   * Ordered hierarchy specification (broadest → narrowest).
   */
  hierarchy: CreditHierarchySpec;
  /**
   * Per-issuer beta rows, sorted by `issuer_id` for wire stability.
   */
  issuer_betas: IssuerBetaRow[];
  /**
   * Regular observation frequency used to annualize variance (`252`/`12`/`4`).
   */
  panel_frequency: PanelFrequency;
  /**
   * Beta regression policy used during calibration.
   */
  policy: IssuerBetaPolicy;
  /**
   * Exact namespaced v1 schema marker.
   */
  schema: CreditFactorModelSchema;
  /**
   * Explicit source and calibration replay evidence.
   */
  source: CreditModelSource;
  /**
   * Correlation estimate derived from the authoritative covariance matrix.
   *
   * Both `static_correlation` and `vol_state.factors` reflect the final
   * `config.covariance` (including after ridge or Ledoit-Wolf shrinkage).
   * Zero-variance axes map to `None`. Diagnostic `pre_ridge_correlation`
   * and `standalone_factor_variances` are preserved separately in
   * `diagnostics.covariance`.
   */
  static_correlation: FactorCorrelationMatrix;
  /**
   * Whether calibration peeled a return panel or a raw level panel.
   */
  use_returns_or_levels: PanelSpace;
  /**
   * Factor variances derived from `config.covariance` and issuer residual
   * variances at the anchor date.
   *
   * `vol_state.factors` mirrors the diagonal of `config.covariance`;
   * standalone pre-regularization Sample/EWMA factor variances are recorded
   * in `diagnostics.covariance.standalone_factor_variances`.
   */
  vol_state: VolState;
}
/**
 * Snapshot of all factor levels at the calibration anchor date.
 *
 * Used as the carry term in attribution: `L(t) = L_anchor + ΔL(t)`.
 */
export interface LevelsAtAnchor {
  /**
   * Per-level anchor values in hierarchy spec order.
   */
  by_level: LevelAnchor[];
  /**
   * Value of the generic PC factor at `as_of`.
   */
  pc: number;
}
/**
 * Factor level values for a single hierarchy level at the calibration anchor date.
 */
export interface LevelAnchor {
  /**
   * Dimension identifier for this level.
   */
  dimension: HierarchyDimension;
  /**
   * Zero-based index of this level in [`CreditHierarchySpec::levels`].
   */
  level_index: number;
  /**
   * Factor level values keyed by dotted bucket path (e.g. `"IG.EU.FIN"`).
   *
   * `BTreeMap` for deterministic serialization order.
   */
  values: {
    [k: string]: number;
  };
}
/**
 * Serializable configuration bundle for constructing a factor-model workflow.
 *
 * The `factors` vector defines the canonical factor ordering. The covariance
 * matrix must use the same factor IDs and ordering, and the matching
 * configuration is expected to emit exposures against that same universe.
 */
export interface FactorModelConfig {
  /**
   * Optional finite-difference bump overrides for sensitivity engines;
   * `None` uses [`BumpSizeConfig::default`] (1 bp rates/credit, 1 %
   * equity/commodity/FX, one vol point).
   */
  bump_config?: BumpSizeConfig | null;
  /**
   * Covariance matrix aligned to `factors`.
   */
  covariance: FactorCovarianceMatrix;
  /**
   * Factor definitions spanning the model universe.
   */
  factors: FactorDefinition[];
  /**
   * Declarative dependency-to-factor matching configuration.
   */
  matching: MatchingConfig;
  /**
   * Risk measure used when aggregating factor sensitivities.
   */
  risk_measure?: RiskMeasure;
  /**
   * Policy used when a dependency does not map to a configured factor.
   * `None` selects `Strict`, which fails the run. Select `Warn` explicitly
   * to continue with unmatched dependencies reported to the caller.
   */
  unmatched_policy?: UnmatchedPolicy | null;
}
/**
 * User-supplied factor covariance matrix with row-major storage.
 *
 * The factor ID order is part of the contract: row `i`, column `j`
 * corresponds to `factor_ids[i]` and `factor_ids[j]`.
 *
 * # Units contract
 *
 * Entries are **(co)variances of factor moves expressed in each
 * factor's canonical bump unit** — the same unit the sensitivity engines use
 * for deltas (see [`crate::BumpSizeConfig`] / [`crate::FactorType::bump_units`]):
 * basis points for rates/credit/inflation, percent for equity/commodity/FX,
 * vol points for volatility. With sensitivities `s` in P&L-per-canonical-unit
 * and `Σ` in canonical-unit², `sᵀΣs` gives P&L variance over the matrix horizon.
 * Credit calibration produces annual covariance. A forecast matrix already
 * covers the requested year fraction. The credit matching config carries
 * that fraction in `horizon_years` for the residual risk calculation.
 * Mixing conventions — e.g. a covariance in decimal² (`0.0001²` per bp²)
 * against per-bp sensitivities — mis-scales portfolio variance by `1e8`.
 * The credit calibrator produces matrices in this convention from the spread
 * panel's native units; hand-built matrices must match it.
 */
export interface FactorCovarianceMatrix {
  /**
   * Horizon (co)variances in row-major order, `n * n` entries, each in
   * its factors' canonical bump units squared. The matrix is symmetric, so
   * `data[i * n + j]` equals `data[j * n + i]`.
   */
  data: number[];
  /**
   * Factor identifiers, in the row and column order of `data`.
   */
  factor_ids: Id[];
  /**
   * Matrix dimension. Equals `factor_ids.len()`.
   */
  n: number;
}
/**
 * Complete definition of a risk factor.
 */
export interface FactorDefinition {
  /**
   * Optional free-form description.
   */
  description?: string | null;
  /**
   * Broad factor classification.
   */
  factor_type: FactorType;
  /**
   * Unique factor identifier.
   */
  id: Id;
  /**
   * Mapping from factor move to market-data perturbation.
   */
  market_mapping: MarketMapping;
}
/**
 * A single matching rule from dependency and attribute filters to a factor.
 */
export interface MappingRule {
  /**
   * Instrument metadata filter.
   */
  attribute_filter: AttributeFilter;
  /**
   * Dependency-side filter.
   */
  dependency_filter: DependencyFilter;
  /**
   * Factor assigned when both filters match.
   */
  factor_id: Id;
}
/**
 * Filters on an individual market dependency.
 */
export interface DependencyFilter {
  /**
   * Specific curve role that the dependency must match, when present.
   *
   * This is only evaluated for curve-like dependencies.
   */
  curve_type?: CurveType | null;
  /**
   * Dependency classification that the dependency must match, when present.
   */
  dependency_type?: DependencyType | null;
  /**
   * Exact dependency identifier that must match, when present.
   *
   * FX pairs use the canonical `BASE/QUOTE` form, for example `USD/EUR`.
   */
  id?: string | null;
}
/**
 * Declarative configuration for a dependency-scoped hierarchical matcher.
 */
export interface HierarchicalConfig {
  /**
   * Dependency filter applied before any tree traversal.
   */
  dependency_filter?: DependencyFilter;
  /**
   * Root of the attribute classification tree.
   */
  root: FactorNode;
}
/**
 * A node in a hierarchical factor classification tree.
 */
export interface FactorNode {
  /**
   * Child nodes representing more specific classifications.
   */
  children?: FactorNode[];
  /**
   * Factor assigned at this node when it is a valid classification level.
   */
  factor_id?: Id | null;
  /**
   * Filter that must match for this node to participate in traversal.
   */
  filter: AttributeFilter;
}
/**
 * Declarative configuration for a calibrated credit-hierarchy matcher.
 *
 * The matcher emits PC + per-level credit factors with calibrated betas
 * looked up from `issuer_betas`. `issuer_betas` must be unique by
 * `issuer_id`. `hierarchy` defines the level
 * ordering and dimension keys used to build factor IDs.
 */
export interface CreditHierarchicalConfig {
  /**
   * Dependency filter; defaults to "any credit-curve dependency".
   */
  dependency_filter?: DependencyFilter;
  /**
   * Hierarchy specification (level ordering and dimension keys).
   */
  hierarchy: CreditHierarchySpec;
  /**
   * Finite nonnegative year fraction already applied to the systematic
   * covariance. Portfolio risk applies it once to annual issuer variance.
   */
  horizon_years: NonNegativeF64Wire;
  /**
   * Issuer beta rows, sorted by `issuer_id`.
   */
  issuer_betas?: IssuerBetaRow[];
  /**
   * Explicitly authorized loadings for issuers outside the calibrated universe.
   */
  proxies?: {
    [k: string]: IssuerProxy;
  };
  /**
   * When true, absence of the issuer ID is a missing-tag error.
   * Otherwise a missing identity is unmatched.
   */
  require_issuer_id?: boolean;
}
/**
 * Per-issuer beta row in the calibrated artifact.
 *
 * Rows are stored sorted by `issuer_id` for wire stability: two calibrations
 * on identical inputs serialize to byte-identical JSON regardless of
 * iteration order inside the calibration loop.
 */
export interface IssuerBetaRow {
  /**
   * Value of the issuer's idiosyncratic adder at `as_of` (carry component).
   */
  adder_at_anchor: number;
  /**
   * Annualized idiosyncratic spread volatility in bp per square root year.
   */
  adder_vol_annualized: number;
  /**
   * Provenance of `adder_vol_annualized`.
   */
  adder_vol_source: AdderVolSource;
  /**
   * Factor beta loadings (all `1.0` for `BucketOnly` issuers).
   *
   * For `IssuerBeta` mode, each level loading is the with-intercept OLS
   * slope of the issuer residual on the **leave-one-out** bucket mean.
   * Peel and stored factor histories use the **full-bucket** mean, so
   * the level identity `S_i = β g + Σ β_k L_k + adder` has no drift term.
   */
  betas: IssuerBetas;
  /**
   * PC-regression fit statistics; `None` when `mode == BucketOnly`.
   */
  fit_quality?: FitQuality | null;
  /**
   * Unique issuer identifier (e.g. LEI or internal code).
   */
  issuer_id: Id;
  /**
   * Per-level regression fit statistics, aligned with `betas.levels`.
   *
   * `Some` where a per-level OLS fit ran (`IssuerBeta` mode, level not
   * folded, regressor not degenerate); `None` otherwise. Empty for
   * `BucketOnly` rows.
   */
  level_fit_quality: (FitQuality | null)[];
  /**
   * Applied loading decisions, generic first and then one per hierarchy level.
   */
  loadings: LoadingDecision[];
  /**
   * Resolved regression mode for this issuer.
   */
  mode: IssuerBetaMode;
  /**
   * Option-adjusted spread duration in **years** used for DTS weights.
   *
   * Calibration persists the caller-supplied duration. Decompose rebuilds
   * `DTS = spread_duration × current_spread_bp` when the artifact was
   * calibrated with [`BucketWeighting::Dts`].
   * Equal-weighted artifacts still store the supplied duration (or `1.0`
   * when none was given); it is not used at peel time.
   */
  spread_duration: number;
  /**
   * Taxonomy tags used to assign the issuer to hierarchy buckets.
   */
  tags: IssuerTags;
}
/**
 * Factor beta loadings for a single issuer.
 *
 * `pc` is the loading on the generic (PC) factor.
 * `levels[i]` is the loading on the bucket factor at hierarchy level `i`.
 *
 * Consult the ordered loading decisions for provenance. A fitted zero
 * and a skipped hierarchy level both have zero systematic exposure.
 */
export interface IssuerBetas {
  /**
   * Betas on each hierarchy-level factor, in spec order.
   */
  levels: number[];
  /**
   * Beta on the generic credit PC factor.
   */
  pc: number;
}
/**
 * Regression quality statistics for a single issuer.
 *
 * Only present for `IssuerBeta` mode; `None` for `BucketOnly`.
 */
export interface FitQuality {
  /**
   * Number of aligned observations used in the regression.
   */
  n_obs: number;
  /**
   * In-sample coefficient of determination (R²).
   */
  r_squared: number;
  /**
   * Root mean square of the applied through-origin peel residual
   * `y − β x` in basis points of spread move.
   */
  residual_std: number;
}
/**
 * One loading selection in generic-then-hierarchy order.
 */
export interface LoadingDecision {
  /**
   * Available fit pairs, zero for decisions without a regression sample.
   */
  aligned_count: number;
  /**
   * Final dimensionless factor coefficient.
   */
  applied: number;
  /**
   * Centered OLS slope before shrinkage, present only for a fit.
   */
  raw_slope?: number | null;
  /**
   * Identification failure for an authorized unit proxy.
   */
  reason?: string | null;
  /**
   * Origin of the applied coefficient.
   */
  source: BetaSource;
}
/**
 * Explicit authorization to include a previously uncalibrated issuer.
 */
export interface IssuerProxy {
  /**
   * Finite applied loadings on the declared factor basis.
   */
  betas: IssuerBetas;
  /**
   * Nonblank provenance of the authorization.
   */
  source: string;
  /**
   * Sourced positive spread duration in years, required for DTS snapshots.
   */
  spread_duration?: number | null;
  /**
   * Complete hierarchy assignment for the proxy.
   */
  tags: IssuerTags;
}
/**
 * Embedded time-series of factor **moves in bp**.
 *
 * These are the official series for rebuilding vol/correlation and for
 * historical-simulation factor P&L. Every date is a real observation
 * (no `None → 0.0` holes). Under [`PanelSpace::Returns`]
 * the stored values are already period moves; under
 * [`PanelSpace::Levels`]
 * they are peeled levels and must be first-differenced before vol or P&L.
 *
 * `BTreeMap<FactorId, Vec<f64>>` for deterministic serialization. All value
 * vectors must have the same length as `dates`.
 */
export interface FactorHistories {
  /**
   * Ordered sequence of observation dates (aligned with value vectors).
   */
  dates: DateWire[];
  /**
   * Factor return series keyed by factor ID.
   *
   * Each vector must have `dates.len()` entries.
   */
  values: {
    [k: string]: number[];
  };
}
/**
 * Complete vol state for all factors and all issuers at the calibration date.
 *
 * Records unregularized per-factor variance estimates and drives per-issuer
 * idiosyncratic volatility forecasts. Systematic covariance forecasts scale
 * the calibrated covariance, preserving the selected covariance estimator.
 */
export interface VolState {
  /**
   * EWMA or sample vol model for each systematic factor.
   *
   * Keys are factor IDs from [`crate::FactorModelConfig`].
   * `BTreeMap` for deterministic serialization order.
   */
  factors: {
    [k: string]: VolModel;
  };
  /**
   * Idiosyncratic vol model for each issuer.
   *
   * `BTreeMap` for deterministic serialization order.
   */
  idiosyncratic: {
    [k: string]: VolModel;
  };
}
/**
 * Serializable state for credit index data.
 *
 * Instead of serializing `Arc<Curve>` directly, we store curve IDs that
 * reference curves present in the `MarketContextState`.
 */
export interface CreditIndexState {
  /**
   * ID of the base correlation curve (must exist in context curves)
   */
  base_correlation_curve_id: string;
  /**
   * Explicit anonymous or named exposure inputs.
   */
  composition: CreditCompositionState;
  /**
   * Exact dated numeric or fitted correlation sources for tranches of this index.
   */
  correlation_bindings?: TrancheCorrelationBinding[];
  /**
   * Unique identifier for this credit index
   */
  id: string;
  /**
   * ID of the index hazard curve (must exist in context curves)
   */
  index_credit_curve_id: string;
}
/**
 * Explicit scope of a numeric or fitted correlation curve within one pool.
 * The enclosing index supplies its original exposures, recoveries and hazard roles.
 */
export interface TrancheCorrelationBinding {
  /**
   * Canonical digest of the pricing copula, including its fitted-model parameters.
   */
  copula_fingerprint: string;
  /**
   * Exact market ID of the selected detachment curve.
   */
  curve_id: Id;
  /**
   * Published series version, starting at one.
   */
  index_version: number;
  /**
   * Market close at which this numeric source was selected or calibrated.
   */
  market_origin: DateWire;
  /**
   * Literal contractual maturity before payment-date adjustment.
   */
  maturity: DateWire;
  /**
   * Ordered quote identities for a fitted curve. Empty only for authored numeric inputs.
   */
  quote_ids: string[];
  /**
   * Published index series number.
   */
  series: number;
}
/**
 * Detailed attribution for cross-factor interaction terms.
 */
export interface CrossFactorDetail {
  /**
   * P&L by human-readable factor-pair label.
   */
  by_pair?: {
    [k: string]: Money;
  };
  /**
   * Total cross-factor P&L across all populated pairs.
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * An ordered `base/quote` currency pair parsed from host text.
 *
 * [`FromStr`](std::str::FromStr) accepts the slash form `"EUR/USD"` and the
 * six-letter compact form `"EURUSD"`. Each half parses with [`Currency`]'s
 * case-insensitive, non-trimming parser, so a bad half reports the code it
 * rejected. Orientation is kept: a quote on the pair means
 * `1 base = rate quote`.
 */
export interface CurrencyPair {
  /**
   * Base (from) currency: one unit of it is worth `rate` quote units.
   */
  base: Currency;
  /**
   * Quote (to) currency in which the rate is expressed.
   */
  quote: Currency;
}
export interface CurveAdjustmentSegment {
  /**
   * Function slope on this segment.
   */
  slope: number;
  /**
   * Segment origin in the source curve's time coordinates.
   */
  start: number;
  /**
   * Right-hand function value at the segment origin.
   */
  value: number;
}
/**
 * Parameters of [`ForecastSpec::CurvePct`].
 */
export interface CurvePctParams {
  /**
   * Growth rate per forecast period as decimals, one per period in order.
   */
  curve: number[];
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
}
/**
 * Benchmark conventions and quotes associated with a rate curve.
 */
export interface RateCalibrationRecipe {
  /**
   * Currency of the calibrated curve.
   */
  currency: Currency;
  /**
   * Day count used for the curve's time axis.
   */
  curve_day_count: DayCount;
  /**
   * Original execution evidence. A transcribed benchmark list has no qualified replay.
   */
  execution: RateCalibrationOrigin;
  /**
   * Numerical calibration method.
   */
  method: RateCalibrationMethod;
  /**
   * Optional OIS floating-leg compounding override.
   */
  ois_compounding?: RateCalibrationOisCompounding | null;
  /**
   * Complete typed quote set required for exact replay.
   */
  quotes: RateCalibrationQuote[];
  /**
   * Discount/projection role and linked curve identifier.
   */
  role: RateCalibrationCurveRole;
}
/**
 * Executed evaluator, resolved instruments and original outcome of a rate calibration.
 */
export interface RateCalibrationExecution {
  /**
   * Resolved quote identities and maturities, in input order.
   */
  bindings: RateQuoteBinding[];
  /**
   * Solver controls and residual acceptance thresholds used by the evaluator.
   */
  calibration_config: {
    [k: string]: unknown;
  };
  /**
   * Bound source state, external dependencies and original residual report.
   */
  outcome: CalibrationOutcome;
  /**
   * Discount or projection evaluator parameters, including pricing dependencies.
   */
  step_params: {
    [k: string]: unknown;
  };
}
/**
 * Identity and resolved maturity of a quote in its original evaluator.
 */
export interface RateQuoteBinding {
  /**
   * Contractual maturity resolved using the instrument conventions.
   */
  pillar_date: DateWire;
  /**
   * Curve-clock year fraction at the resolved maturity.
   */
  pillar_time: number;
  /**
   * Original stable market quote identifier.
   */
  quote_id: string;
}
/**
 * Source interpolation and a single accumulated transformation, never a chain
 * of nested curves. The adjustment is stored as its piecewise-linear derivative
 * so evaluating beyond a completed triangular shock does not subtract large
 * quadratic polynomials.
 */
export interface DiscountCurveTransform {
  /**
   * Cumulative derivative of the additive log-factor adjustment.
   */
  adjustment: PiecewiseLinearAdjustment;
  /**
   * Original, untransformed curve base date defining the source coordinate system.
   */
  source_base_date: DateWire;
  /**
   * Original, untransformed interpolation pillars.
   */
  source_points: [number, number][];
}
/**
 * A flat function representation: repeated shocks merge on a breakpoint union
 * rather than forming a recursively nested transformation history.
 */
export interface PiecewiseLinearAdjustment {
  /**
   * Constant value before the first breakpoint.
   */
  initial_value: number;
  /**
   * Sorted, merged linear segments.
   */
  segments: CurveAdjustmentSegment[];
}
/**
 * Short-end quotes supplied alongside a projection curve for market quote risk.
 *
 * These observations describe the inputs to a reconstruction. They do not
 * certify that an earlier calibration ran or matched the stored factors.
 */
export interface ShortRateQuotes {
  /**
   * Cash and basis quotes for term projection from the overnight curve.
   */
  basis?: TermBasisQuotes | null;
  /**
   * Common currency of the quotes and linked curves.
   */
  currency: Currency;
  /**
   * Identifier of the discount curve used with this projection curve.
   */
  discount_curve_id: Id;
  /**
   * ACT/360 quotes in strictly increasing maturity order. Accruals may
   * overlap. These are overnight swap quotes when `basis` is present,
   * otherwise they are direct term-index cash and forward rates.
   */
  periods: ShortRatePeriod[];
}
/**
 * Cash deposit and term-versus-overnight basis swap with two regular quarters.
 * The term schedule uses unadjusted accrual boundaries. Only overnight
 * payments use the supplied business-day lag and calendar.
 */
export interface TermBasisQuotes {
  /**
   * Registered holiday calendar used to advance overnight payment dates.
   */
  calendar_id: Id;
  /**
   * Annual simple deposit rate in decimal units on ACT/360.
   */
  cash_rate: number;
  /**
   * Second accrual end and basis swap maturity, six months after spot.
   */
  end: DateWire;
  /**
   * Deposit maturity and first accrual end, three months after spot.
   */
  first_end: DateWire;
  /**
   * Business days from each overnight accrual end to its payment date.
   */
  overnight_payment_lag: number;
  /**
   * Spot date shared by the deposit and basis swap.
   */
  spot: DateWire;
  /**
   * Annual spread added to the overnight leg, in decimal units on ACT/360
   * (e.g. `0.0001` for one basis point).
   */
  spread: number;
}
/**
 * One market quote over an explicitly dated ACT/360 accrual period.
 */
export interface ShortRatePeriod {
  /**
   * Adjusted accrual end date, exclusive.
   */
  end: DateWire;
  /**
   * Annual simple ACT/360 rate in decimal units, e.g. `0.04` for 4%.
   */
  rate: number;
  /**
   * Adjusted accrual start date, inclusive.
   */
  start: DateWire;
}
/**
 * Source interpolation and a single accumulated transformation, never a chain
 * of nested curves. The adjustment is stored as its piecewise-linear derivative
 * so evaluating beyond a completed triangular shock does not subtract large
 * quadratic polynomials.
 */
export interface ForwardCurveTransform {
  /**
   * Cumulative derivative of the additive log-factor adjustment.
   */
  adjustment: PiecewiseLinearAdjustment;
  /**
   * Original, untransformed curve base date defining the source coordinate system.
   */
  source_base_date: DateWire;
  /**
   * Original, untransformed interpolation pillars.
   */
  source_points: [number, number][];
}
/**
 * Exact valuation-layer inputs required to replay a hazard-curve calibration.
 *
 * The core market-data crate stores these payloads without interpreting them;
 * the calibration crate deserializes them back into its canonical
 * `HazardCurveParams`, typed CDS quotes, and `CalibrationConfig`. Keeping the
 * complete serde payloads avoids replacing date pillars with rounded tenors or
 * silently substituting current defaults for the original solver policy.
 */
export interface HazardCalibrationRecipe {
  /**
   * Exact serialized `CalibrationConfig`, including solver and validation policy.
   */
  calibration_config: {
    [k: string]: unknown;
  };
  /**
   * Original par-spread, conventional quoted-spread or upfront inputs.
   */
  calibration_inputs: HazardCalibrationInput[];
  /**
   * Origin of the stored quotes and any recorded fit evidence.
   */
  execution: HazardCalibrationOrigin;
  /**
   * Exact serialized `HazardCurveParams` used for the original solve.
   */
  hazard_params: {
    [k: string]: unknown;
  };
  /**
   * Par-spread-only inputs used for quote-space spread risk.
   */
  spread_risk_inputs: HazardCalibrationInput[];
}
/**
 * One atomic quote binding retained for hazard calibration replay.
 */
export interface HazardCalibrationInput {
  /**
   * Contractual pillar date resolved from the quote and CDS conventions.
   */
  pillar_date: DateWire;
  /**
   * Frozen year-fraction pillar time used by the original solve.
   */
  pillar_time: number;
  /**
   * Exact serialized typed CDS quote.
   */
  quote: {
    [k: string]: unknown;
  };
}
/**
 * Source coordinate anchor and original piecewise-constant hazard schedule
 * retained across [`HazardCurve::condition`] transformations so dated survival
 * integrates directly on the retained source timeline.
 */
export interface HazardConditionSource {
  /**
   * Original untransformed curve base date.
   */
  base_date: DateWire;
  /**
   * Original `(time_years, hazard_rate)` pillars from `base_date`.
   */
  knot_points: [number, number][];
}
/**
 * One structured finding produced while loading a persisted artifact.
 *
 * Field names and enum representations are a persisted JSON contract. Unknown
 * fields are rejected during deserialization.
 */
export interface Diagnostic {
  /**
   * Version found in the payload, when one was present.
   */
  actual_version?: number | null;
  /**
   * Canonical artifact digest, including its algorithm prefix, when available.
   */
  artifact_hash?: string | null;
  /**
   * Stable machine-readable code, such as `"contract/version-unsupported"`.
   */
  code: string;
  /**
   * Stable persisted contract identifier, when the finding is contract-specific.
   */
  contract?: string | null;
  /**
   * Version expected by the loader, when version context is available.
   */
  expected_version?: number | null;
  /**
   * Instrument identifier associated with the finding, when available.
   */
  instrument_id?: string | null;
  /**
   * Human-readable explanation with source details such as parse line and column.
   */
  message: string;
  /**
   * Loading stage that produced the finding.
   */
  phase: LoadPhase;
  /**
   * JSON Pointer locating the finding in the source document, when known.
   */
  pointer?: string | null;
  /**
   * Portfolio-position identifier associated with the finding, when available.
   */
  position_id?: string | null;
  /**
   * Storage revision identifier associated with the artifact, when available.
   */
  revision_id?: string | null;
  /**
   * Whether the finding is fatal or recoverable.
   */
  severity: Severity;
}
/**
 * Parameters of [`ForecastSpec::Normal`] and [`ForecastSpec::LogNormal`].
 */
export interface DistributionParams {
  /**
   * Correlation with `correlation_with`, in [-1, 1]; Monte Carlo evaluation only.
   */
  correlation?: number | null;
  /**
   * Node whose shocks this one correlates with; Monte Carlo evaluation only.
   */
  correlation_with?: string | null;
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Mean shock per period, as the method applies it.
   */
  mean: number;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Random seed; the same seed reproduces the same path.
   */
  seed: SeedWire;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
  /**
   * Standard deviation of the shock per period; non-negative.
   */
  std_dev: number;
}
/**
 * Validated distributions for one security, share basis and currency.
 */
export interface DividendSchedule {
  currency: Currency;
  events: DividendEvent[];
  id: Id;
  share_basis: string;
  underlying: Id;
}
/**
 * Downturn LGD adjuster.
 */
export interface DownturnLgd {
  method: DownturnMethod;
}
/**
 * A position subject to the Default Risk Charge.
 *
 * Per MAR22.9, gross JTD for a position is:
 *
 * ```text
 * long:  gross = max(LGD * notional + P&L, 0)
 * short: gross = min(LGD * notional + P&L, 0)
 * ```
 *
 * where the `P&L` term captures any mark-to-market adjustment already
 * reflected in the trading-book valuation (e.g. an underwater long bond
 * has a small negative `P&L` that reduces the exposed JTD). `jtd_amount`
 * represents the signed *notional* (positive = long, negative = short);
 * `FrtbSbaEngine` multiplies by [`DrcSeniority`]
 * LGD and then applies the `pnl_adjustment` and the sign-preserving floor.
 */
export interface DrcPosition {
  /**
   * Issuer identifier.
   */
  issuer: string;
  /**
   * Signed JTD *notional* (positive = long, negative = short). Does
   * **not** include the LGD multiplier — `FrtbSbaEngine` applies LGD.
   * It is not the pricing metric `jump_to_default`, a P&L after recovery.
   */
  jtd_amount: number;
  /**
   * Residual contractual maturity in years; scaled into [0.25, 1.0] for JTD.
   * Cash equities use the elected three-month or greater-than-one-year horizon.
   */
  maturity_years: number;
  /**
   * Mark-to-market / P&L adjustment from MAR22.9. Default 0. Add a
   * negative value for a long position with unrealised loss so the
   * gross JTD is correctly floored at zero when the mark-down already
   * exceeds `LGD * notional`.
   */
  pnl_adjustment?: number;
  /**
   * Credit rating bucket (1-based per FRTB specification).
   */
  rating_bucket: number;
  /**
   * Sector for DRC bucket assignment.
   */
  sector: DrcSector;
  /**
   * Seniority for LGD determination.
   */
  seniority: DrcSeniority;
}
/**
 * Exact inputs for replay of a pointwise Dupire extraction.
 */
export interface DupireInputs {
  forwards: number[];
  /**
   * @minItems 4
   * @maxItems 4
   */
  region: [number, number, number, number];
  sigma_strikes?: number | null;
  surface: VolSurface;
  wing_policy: ImpliedWingPolicy;
}
/**
 * Volatility surface defined on an expiry × secondary-coordinate grid.
 *
 * Internally stores annual volatilities in row-major order as a boxed slice.
 */
export interface VolSurface {
  construction?: VolConstruction | null;
  /**
   * Additive displacements in forward/strike units, one per expiry for shifted Black quotes.
   */
  displacements?: number[] | null;
  /**
   * Strictly positive option expiry times in years.
   */
  expiries: number[];
  /**
   * Optional calibration clock mapping calendar dates to source expiry year fractions.
   */
  expiry_clock?: VolatilityClock | null;
  /**
   * Marks a flat surface: its one stored node (expiry 1, secondary
   * coordinate 1) is the volatility at every expiry and every strike or
   * tenor. Written only when true; a surface without it is an observed grid.
   */
  flat?: boolean;
  /**
   * Surface identifier.
   */
  id: string;
  /**
   * Interpolation contract.
   */
  interpolation_mode: VolInterpolationMode;
  /**
   * Quote convention.
   */
  quote_type: VolQuoteType;
  /**
   * Semantic meaning of the secondary axis.
   */
  secondary_axis: VolSurfaceAxis;
  /**
   * Secondary-axis coordinates (absolute strikes or positive underlying tenors).
   */
  secondary_values: number[];
  /**
   * Volatility values in row-major order.
   */
  vols_row_major: number[];
}
/**
 * SABR volatility cube on an expiry x tenor grid.
 *
 * Each grid node stores a [`SabrParameterData`] and a forward rate. The
 * interpolation mode records how a models-layer evaluator should combine
 * nodes; core performs structural validation only.
 */
export interface VolCube {
  /**
   * Option expiries in years, strictly increasing. Indexes the first axis.
   */
  expiries: number[];
  expiry_clock?: VolatilityClock | null;
  /**
   * Row-major: forwards[expiry_idx * n_tenors + tenor_idx]
   */
  forwards: number[];
  /**
   * Identifier the cube is registered and looked up under.
   */
  id: string;
  /**
   * How volatilities are interpolated between the cube's grid points.
   */
  interpolation_mode: VolInterpolationMode;
  /**
   * Row-major: params[expiry_idx * n_tenors + tenor_idx]
   */
  params: SabrParameterData[];
  /**
   * Underlying swap tenors in years, strictly increasing. Indexes the
   * second axis.
   */
  tenors: number[];
}
/**
 * Explicit day-count clock translating calendar expiry dates into year fractions
 * relative to a surface or cube reference date.
 *
 * Market data objects such as [`FxDeltaVolSurface`](crate::market_data::surfaces::FxDeltaVolSurface)
 * attach an optional `VolatilityClock` so downstream pricers can validate that
 * the surface anchor matches `as_of` and bridge between instrument day-counts
 * and surface variance time without silently assuming a day-count convention.
 */
export interface VolatilityClock {
  /**
   * Owned, canonicalized day-count context parameters.
   */
  context?: DayCountContextState;
  /**
   * Day-count convention used to measure expiry times from `reference_date`.
   */
  day_count: DayCount;
  /**
   * Valuation reference date anchored to year fraction `0.0`.
   */
  reference_date: DateWire;
}
/**
 * Delta-quoted FX volatility surface.
 *
 * Stores market-standard FX vol quotes (ATM DNS, 25-delta risk-reversal,
 * 25-delta arithmetic smile butterfly, optional 10-delta wings) together with
 * an explicit currency pair and optional [`VolatilityClock`]. Models-layer
 * functions perform delta conversion and volatility evaluation.
 *
 * The quote profile is fixed: wing deltas are premium-unadjusted forward
 * deltas (`Delta_call = N(d1)`), the ATM strike is the forward delta-neutral
 * straddle, and butterflies are arithmetic smile butterflies
 * (`BF = 0.5 * (sigma_call + sigma_put) - sigma_ATM`). Quotes in another
 * convention must be converted before construction.
 */
export interface FxDeltaVolSurface {
  /**
   * Positive ATM delta-neutral-straddle volatilities per expiry (decimal).
   */
  atm_vols: number[];
  /**
   * Optional 10-delta arithmetic smile butterflies per expiry; must be paired with `rr_10d`.
   */
  bf_10d?: number[] | null;
  /**
   * 25-delta arithmetic smile butterflies per expiry (decimal).
   */
  bf_25d: number[];
  /**
   * Strictly increasing positive expiry times in years.
   */
  expiries: number[];
  /**
   * Optional volatility clock translating calendar expiry dates into numeric expiry times.
   */
  expiry_clock?: VolatilityClock | null;
  /**
   * Unique non-empty surface identifier.
   */
  id: Id;
  /**
   * Currency pair (`base/quote`) whose forward is expressed in quote units per base unit.
   */
  pair: CurrencyPair;
  /**
   * Optional 10-delta risk reversals per expiry; must be paired with `bf_10d`.
   */
  rr_10d?: number[] | null;
  /**
   * 25-delta risk reversals per expiry (`sigma_call - sigma_put`, decimal).
   */
  rr_25d: number[];
}
/**
 * Claim of a creditor outside the group. It needs a lien or an obligor.
 */
export interface EntityClaim {
  /**
   * Allowed amount: principal, accrued interest and fees.
   */
  amount: Money;
  /**
   * Identifier.
   */
  id: string;
  /**
   * Pools pledged to the claim, in the order they pay it.
   */
  liens?: ClaimLien[];
  /**
   * Borrowers and guarantors, in the order they pay it.
   */
  obligors?: ClaimObligor[];
}
/**
 * Cash of one entity. What it has and receives is exactly what it pays, the
 * surplus included.
 */
export interface EntityOutcome {
  /**
   * Administrative cost paid. Below the input when the entity has too little.
   */
  administrative_cost: Money;
  /**
   * Its own assets plus what its pools did not need for liens.
   */
  assets: Money;
  /**
   * Entity identifier.
   */
  id: string;
  /**
   * Paid on intercompany claims.
   */
  paid_intercompany: Money;
  /**
   * Paid from general assets to creditors outside the group.
   */
  paid_to_creditors: Money;
  /**
   * Received from subsidiaries and on intercompany claims.
   */
  received: Money;
  /**
   * Surplus passed to the owner.
   */
  surplus: Money;
}
/**
 * Recoveries of claims on a group of legal entities.
 */
export interface EntityRecovery {
  /**
   * One row per claim, in input order.
   */
  claims: ClaimRecovery[];
  /**
   * Assets of all entities plus pools after haircut.
   */
  distributable_value: Money;
  /**
   * One row per entity, in input order.
   */
  entities: EntityOutcome[];
  /**
   * One row per intercompany claim, in input order.
   */
  intercompany: IntercompanyRecovery[];
  /**
   * Surplus paid to owners outside the group.
   */
  outside_equity: Money;
  /**
   * Paid to all claims.
   */
  total_recovered: Money;
}
/**
 * Payment on one intercompany claim.
 */
export interface IntercompanyRecovery {
  /**
   * Amount owed.
   */
  amount: Money;
  /**
   * Intercompany claim identifier.
   */
  id: string;
  /**
   * Amount paid.
   */
  recovered: Money;
}
/**
 * Contribution of a single factor to portfolio risk.
 *
 * See [`RiskDecomposition`] for the sign convention applied to each field.
 */
export interface FactorContribution {
  /**
   * Absolute contribution of the factor to the chosen risk measure.
   * Sign follows the measure's convention.
   */
  absolute_risk: number;
  /**
   * Identifier of the factor being reported.
   */
  factor_id: Id;
  /**
   * Marginal sensitivity of portfolio risk to the factor, or `None` for
   * transformed measures (`Volatility`, `VaR`, `ExpectedShortfall`) when total
   * portfolio risk is verified zero. For `Variance`, `2 * (Σ b)_j` remains
   * defined (`Some`) even at zero portfolio variance.
   */
  marginal_risk?: number | null;
  /**
   * Contribution expressed as a share of total portfolio risk, or `None`
   * when total portfolio risk is verified zero. Dimensionless, non-negative
   * for standard long-risk portfolios (signs of numerator and denominator cancel).
   */
  relative_risk?: number | null;
}
/**
 * Parameters of [`ForecastSpec::FadeToTarget`].
 */
export interface FadeToTargetParams {
  /**
   * Periods to close half the gap; required for, and legal only with, the exponential shape.
   */
  half_life?: number | null;
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Path to the target; defaults to linear.
   */
  shape: ForecastFadeShape;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
  /**
   * Terminal level, in the line's base units.
   */
  target: number;
}
/**
 * Top-level financial model specification.
 *
 * This is the wire format for a complete financial statement model.
 * It can be serialized to/from JSON for storage and interchange.
 *
 * Period order in [`FinancialModelSpec::periods`] defines the evaluation timeline:
 * engines iterate periods in this sequence when resolving dependencies and rolling
 * windows.
 */
export interface FinancialModelSpec {
  /**
   * Capital structure specification (optional)
   */
  capital_structure?: CapitalStructureSpec | null;
  /**
   * Unique model identifier
   */
  id: string;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Map of node_id → NodeSpec
   */
  nodes: {
    [k: string]: NodeSpec;
  };
  /**
   * Period plan: the ordered periods (quarters, months, etc.) with the
   * calendar context they belong to, retained once (record
   * CORE-CONVENTIONS-014 #4).
   *
   * Evaluation follows this order end-to-end (dependency resolution and time-series
   * helpers assume a single coherent timeline).
   */
  periods: PeriodPlan;
  /**
   * Required schema version. Only version `1` is accepted.
   */
  schema_version: SchemaVersion;
  /**
   * Identity of the source snapshot the explicit observations were taken
   * from, for example `"FY2025-10K-original"`.
   *
   * Required for an evaluation with an observation cutoff. Keep a revised
   * set of observations in a model with a different snapshot identity, so
   * a dated evaluation can replay the information set of its day.
   */
  source_snapshot?: string | null;
}
/**
 * Specification for a single node (metric/line item) in the financial model.
 *
 * A node can be:
 * - **Value**: Explicit values only
 * - **Calculated**: Formula-derived only
 * - **Mixed**: Value OR Forecast OR Formula (precedence: Value > Forecast > Formula)
 */
export interface NodeSpec {
  /**
   * Publication date of each explicit period value.
   *
   * An evaluation with an observation cutoff reads an observation only
   * when this date is on or before the cutoff, and needs a date for every
   * observation in an actual period. An explicit value in a forecast
   * period without a date is a forecast assumption, not a published
   * observation, and is always visible.
   */
  availability_dates?: {
    [k: string]: DateWire;
  };
  /**
   * Forecast specification (for Mixed nodes)
   */
  forecast?: ForecastSpec | null;
  /**
   * Formula text (for Calculated and Mixed nodes)
   */
  formula_text?: string | null;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Human-readable name (optional)
   */
  name?: string | null;
  /**
   * Unique identifier for this node
   */
  node_id: Id;
  /**
   * Node computation type
   */
  node_type: NodeType;
  /**
   * How this line rolls up to a coarser reporting frequency. A rollup uses
   * its own per-line method first, then this; a line with neither fails
   * the rollup. Tags never choose a method.
   */
  rollup?: RollupMethod | null;
  /**
   * Tags for grouping/filtering
   */
  tags?: string[];
  /**
   * Value type (monetary with currency or scalar)
   */
  value_type?: NodeValueType | null;
  /**
   * Explicit values per period (for Value and Mixed nodes)
   */
  values?: {
    [k: string]: AmountOrScalar;
  } | null;
  /**
   * Where clause for conditional evaluation (optional)
   */
  where_text?: string | null;
}
/**
 * Parameters of [`ForecastSpec::GrowthPct`].
 */
export interface GrowthPctParams {
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Growth per period as a decimal: 0.03 = 3%.
   */
  rate: number;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
}
/**
 * Parameters of [`ForecastSpec::Override`].
 */
export interface OverrideParams {
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Exact levels by period id, in the line's base units; other periods carry forward.
   */
  overrides: {
    [k: string]: number;
  };
}
/**
 * Parameters of [`ForecastSpec::TimeSeries`].
 */
export interface TimeSeriesParams {
  /**
   * Level smoothing in (0, 1); required for the exponential method.
   */
  alpha?: number | null;
  /**
   * Trend smoothing in (0, 1); required for the exponential method.
   */
  beta?: number | null;
  /**
   * At least two observations in the line's base units, oldest first,
   * from consecutive reporting slots of the model's frequency; the last
   * one is the slot that ends where the forecast opens.
   */
  historical: number[];
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Trend model; required.
   */
  method: ForecastTrendMethod;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Trend damping in (0, 1]; legal only with the exponential method.
   */
  phi?: number | null;
  /**
   * Averaging window in periods; required for the moving-average method.
   */
  window?: number | null;
}
/**
 * Parameters of [`ForecastSpec::Seasonal`].
 */
export interface SeasonalParams {
  /**
   * Trend growth per period as a decimal: 0.03 = 3%; defaults to none.
   */
  growth?: number | null;
  /**
   * Observations in the line's base units, oldest first; at least two full cycles.
   */
  historical: number[];
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * How the seasonal pattern combines with the trend.
   */
  mode: SeasonalMode;
  /**
   * Periods per seasonal cycle.
   */
  season_length: number;
}
/**
 * Parameters of [`ForecastSpec::MeanReverting`].
 */
export interface MeanRevertingParams {
  /**
   * Correlation with `correlation_with`, in [-1, 1]; Monte Carlo evaluation only.
   */
  correlation?: number | null;
  /**
   * Node whose shocks this one correlates with; Monte Carlo evaluation only.
   */
  correlation_with?: string | null;
  /**
   * Long-run level the process reverts to, in the line's base units.
   */
  long_run_mean: number;
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Fraction of the gap closed each period, a decimal in (0, 1].
   */
  reversion_speed: number;
  /**
   * Random seed; the same seed reproduces the same path.
   */
  seed: SeedWire;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
  /**
   * Standard deviation of the shock per period; non-negative.
   */
  std_dev: number;
}
/**
 * Builder/plan for a contiguous sequence of periods and their actual/forecast split.
 *
 * Periods are returned in ascending order and are intended to form a contiguous
 * run of model periods. Each [`Period`] uses the crate-wide `[start, end)`
 * interval convention, so the `end` of one period naturally aligns with the
 * `start` of the next.
 */
export interface PeriodPlan {
  /**
   * Calendar context of every period in the plan, retained once.
   */
  calendar: PeriodCalendar;
  /**
   * Chronologically ordered reporting periods, with optional gaps.
   */
  periods: Period[];
}
/**
 * Configuration for fiscal year periods.
 *
 * Always holds a start month in `1..=12` and a start day in `1..=31`;
 * deserialization applies the same validation as [`FiscalConfig::new`].
 */
export interface FiscalConfig {
  start_day: number;
  start_month: number;
}
/**
 * A concrete period with start/end dates and actual/forecast flag.
 */
export interface Period {
  /**
   * Exclusive end date.
   */
  end: DateWire;
  /**
   * Identifier of this period.
   */
  id: PeriodId;
  /**
   * True when this period is part of the "actuals" subset.
   */
  is_actual: boolean;
  /**
   * Inclusive start date.
   */
  start: DateWire;
}
/**
 * Replay provenance of one stochastic forecast node in a single run.
 *
 * The generator is the shared PCG64 started at `state` on stream `stream`
 * (`Pcg64Rng::new_with_stream(state, stream)`). Both are derived from the
 * versioned key: the key version, the configured seed, the node and the
 * single-run mode. Unsigned 64-bit values are decimal strings in JSON.
 */
export interface ForecastStream {
  /**
   * The stochastic forecast node.
   */
  node_id: string;
  /**
   * The forecast method's exact configured seed.
   */
  seed: SeedWire;
  /**
   * Effective PCG64 starting state.
   */
  state: SeedWire;
  /**
   * Effective PCG64 stream selector.
   */
  stream: SeedWire;
  /**
   * Version of the mapping from the key to the stream.
   */
  stream_version: number;
}
/**
 * Forward variance curve ξ₀(t) for rough volatility models.
 *
 * Represents `ξ₀(t) = E^Q[V_t | F₀]`, expected instantaneous variance under
 * the consuming model's pricing measure. Values are supplied or calibrated by
 * the caller. The integral sets the model's expected accumulated variance.
 *
 * Differencing ATM implied total variance is an optional proxy, not an exact
 * variance-swap bootstrap. This type interpolates the supplied curve; it does
 * not perform market calibration.
 */
export interface ForwardVarianceCurve {
  /**
   * Interpolation contract used by the constructor.
   */
  interpolation: Interpolation;
  /**
   * Point times or interval ends (strictly increasing year fractions).
   */
  times: number[];
  /**
   * Point samples or constant interval variances (all nonnegative).
   */
  values: number[];
}
/**
 * FRTB sensitivity inputs organized by risk class.
 */
export interface FrtbSensitivities {
  base_currency: Currency;
  commodity_curvature?: [string, number, number, number][];
  commodity_delta?: [string, number, string, string, number][];
  commodity_vega?: [string, number, string, number][];
  csr_nonsec_curvature?: [string, number, number, number][];
  csr_nonsec_delta?: [string, number, string, string, number][];
  csr_nonsec_vega?: [string, number, string, number][];
  csr_sec_ctp_curvature?: [string, number, number, number][];
  csr_sec_ctp_delta?: [string, number, string, string, number][];
  csr_sec_ctp_vega?: [string, number, string, number][];
  csr_sec_nonctp_curvature?: [string, number, number, number][];
  csr_sec_nonctp_delta?: [string, number, string, string, number][];
  csr_sec_nonctp_vega?: [string, number, string, number][];
  drc_positions?: DrcPosition[];
  equity_curvature?: [string, number, number, number][];
  equity_delta?: [string, number, number][];
  equity_repo_delta?: [string, number, number][];
  equity_vega?: [string, number, string, number][];
  fx_curvature?: [Currency, Currency, number, number][];
  fx_delta?: [Currency, Currency, number][];
  fx_vega?: [Currency, Currency, string, number][];
  girr_curvature?: [Currency, number, number][];
  girr_delta?: [Currency, Id, string, number][];
  girr_inflation_delta?: [Currency, number][];
  girr_vega?: [Currency, string, string, number][];
  girr_xccy_basis_delta?: [Currency, number][];
  rrao_exotic_notionals?: RraoPosition[];
}
/**
 * A position subject to the Residual Risk Add-On.
 *
 * RRAO applies to exotic instruments whose risks are not adequately
 * captured by the delta/vega/curvature framework -- instruments with
 * gap risk, correlation risk, or behavioral risk.
 */
export interface RraoPosition {
  /**
   * Instrument identifier.
   */
  instrument_id: string;
  /**
   * Whether the instrument bears exotic underlying risk (1.0% weight)
   * or other residual risk (0.1% weight).
   */
  is_exotic: boolean;
  /**
   * Gross notional amount.
   */
  notional: number;
}
/**
 * A projected base-case breach or stochastic probability alert.
 */
export interface FutureBreach {
  /**
   * Test date of the breach or alert.
   */
  breach_date: DateWire;
  /**
   * Modeled marginal breach probability (`None` if non-positive/indeterminate).
   */
  breach_probability?: number | null;
  /**
   * Standard error associated with `breach_probability`.
   */
  breach_probability_stderr?: number | null;
  /**
   * Effective-threshold-aligned description on `breach_date`.
   */
  covenant_description: string;
  /**
   * Stable covenant instance identifier.
   */
  covenant_id: string;
  /**
   * Relative headroom when representable.
   */
  headroom?: number | null;
  /**
   * Overflow indicator when headroom calculation overflowed.
   */
  headroom_overflow?: HeadroomOverflow | null;
  /**
   * Signed absolute headroom when representable.
   */
  headroom_raw?: CovenantValue | null;
  /**
   * Non-empty reasons this record was included in the breach alert list.
   */
  inclusion_reasons: BreachInclusionReason[];
  /**
   * Indeterminate reason when contractual-breach election triggered the breach.
   */
  indeterminate_reason?: IndeterminateReason | null;
  /**
   * Outcome of the base-case assessment on `breach_date`.
   */
  outcome: CovenantOutcome;
  /**
   * Projected metric value when numerically assessed.
   */
  projected_value?: CovenantValue | null;
  /**
   * Monte Carlo endpoint flag when applicable.
   */
  sampling_endpoint_flag?: SamplingEndpointFlag | null;
  /**
   * Effective threshold on `breach_date`.
   */
  threshold: CovenantValue;
  /**
   * Source of `threshold`.
   */
  threshold_source: ThresholdSource;
}
/**
 * Configuration for [`FxMatrix`](crate::money::fx::FxMatrix) behaviour
 * (record CORE-CONVENTIONS-013 #5, resolution O9).
 *
 * The routing choice is explicit: there is no default pivot and no default
 * configuration. `cache_capacity` may be omitted on the wire and then takes
 * the operational default.
 */
export interface FxConfig {
  /**
   * Maximum number of provider-observed quotes retained in the LRU cache.
   */
  cache_capacity?: number;
  /**
   * Single pivot for `from -> pivot -> to` cross routing, or `None` for
   * direct quotes only. Required on the wire (`null` disables routing).
   *
   * Only this one pivot is tried: no alternative pivot, multi-hop search or
   * market-order inference. A pair whose market convention routes through
   * another currency needs its direct quote seeded explicitly.
   */
  pivot_currency: Currency | null;
}
/**
 * Serializable state of an FxMatrix.
 * Contains the configuration and cached quotes that can be persisted and restored.
 * Serialization fails with an ordinary serializer error if any captured
 * explicit or provider rate is non-finite or non-positive, including rates
 * that overflow after a mutable underlying provider changes under a shock.
 */
export interface FxMatrixState {
  /**
   * Matrix configuration, including pivot and cache capacity.
   */
  config: FxConfig;
  /**
   * Pinned, date/policy-scoped quotes as `(from, to, on, policy, rate)`.
   *
   * Required: a snapshot that omits it would silently re-derive those
   * dates from the provider instead of restoring the pinned fixings.
   */
  pinned_quotes: [Currency, Currency, DateWire, FxConversionPolicy, number][];
  /**
   * Captured date/policy-scoped provider quotes. These override captured
   * pair-global provider quotes for their scope while remaining below
   * explicit matrix quotes in either direction. Required even when empty.
   */
  provider_pinned_quotes: [Currency, Currency, DateWire, FxConversionPolicy, number][];
  /**
   * Captured provider quotes, below explicit global and date/policy-pinned
   * quotes in lookup priority. Market-context restoration uses these to
   * rebuild a quote-only provider; arbitrary live provider behavior is not
   * serialized. Required even when the provider has no snapshot quotes.
   */
  provider_quotes: [Currency, Currency, number][];
  /**
   * Pair-global quotes as source, target, rate tuples.
   */
  quotes: [Currency, Currency, number][];
}
/**
 * Geometric Brownian Motion parameters.
 */
export interface GbmParams {
  /**
   * Dividend/foreign rate (annual)
   */
  q: number;
  /**
   * Risk-free rate (annual)
   */
  r: number;
  /**
   * Volatility (annual)
   */
  sigma: number;
}
/**
 * A single node within [`MarketDataHierarchy`].
 *
 * Nodes can contain tags (key-value pairs for filtering), ordered child entries,
 * and typed [`MarketDataTarget`] associations.
 */
export interface HierarchyNode {
  /**
   * Ordered child entries at this level.
   */
  children?: HierarchyNodeEntry[];
  /**
   * Metadata tags for tag-filter selection.
   */
  tags?: {
    [k: string]: string;
  };
  /**
   * Typed market-data targets stored directly at this node in authored order.
   */
  targets?: MarketDataTarget[];
}
/**
 * Named child or root entry preserving authored sequence order at a hierarchy level.
 */
export interface HierarchyNodeEntry {
  /**
   * Exact node segment name at this hierarchy level.
   */
  name: string;
  /**
   * Node metadata tags, child entries, and typed market-data associations.
   */
  node: HierarchyNode;
}
/**
 * Validated Hull-White one-factor process parameters.
 */
export interface HullWhite1FParams {
  kappa: number;
  theta_curve: number[];
  theta_times: number[];
  volatility: PiecewiseConstantCurve;
  [k: string]: unknown;
}
/**
 * Validated constant-parameter Hull-White one-factor model.
 */
export interface HullWhiteCalibrationParams {
  kappa: number;
  sigma: number;
}
/**
 * Validated Hurst exponent H ∈ (0, 1).
 *
 * The Hurst exponent determines the roughness of fractional Brownian motion:
 *
 * - H < 0.5 — rough (anti-persistent increments)
 * - H = 0.5 — standard Brownian motion
 * - H > 0.5 — more regular paths with persistent increments
 */
export interface HurstExponent {
  h: number;
}
/**
 * One-way IM collateral account after applying the CSA's allocated threshold.
 */
export interface ImCollateralResult {
  /**
   * Existing nonnegative collateral balance in this one-way IM account.
   */
  current_collateral: Money;
  /**
   * Gross model IM after MPOR adjustment, before contractual thresholds.
   */
  gross_initial_margin: Money;
  /**
   * Target collateral balance, max(gross IM minus allocated CSA threshold, 0).
   */
  required_collateral: Money;
  /**
   * True requires separate custody with no reuse to satisfy VM obligations.
   */
  segregated: boolean;
  /**
   * Signed transfer: positive posts additional IM, negative returns excess.
   * Absolute transfers strictly below MTA are zero; equality triggers transfer.
   */
  transfer: Money;
}
/**
 * One expected-release schedule assumption for a monthly CPI/RPI reference period.
 */
export interface InflationExpectedRelease {
  /**
   * Scheduled or expected release date on or after `reference_month`.
   */
  expected_release: DateWire;
  /**
   * Inclusive date on or before the snapshot `knowledge_date` when this release assumption was known.
   */
  known_on: DateWire;
  /**
   * Canonical first calendar day of the reference inflation month (`day() == 1`).
   */
  reference_month: DateWire;
}
/**
 * Immutable monthly CPI/RPI observation snapshot at an explicit knowledge date `K`.
 *
 * Stores strictly ordered, unique first-of-month [`InflationObservation`] records
 * whose `available_on` satisfies `reference_month <= available_on <= knowledge_date`,
 * together with distinct [`InflationExpectedRelease`] assumptions (`known_on <= knowledge_date`).
 * Empty histories are valid (allowing projection-only markets with release metadata).
 *
 * Lookups ([`get_observation`](Self::get_observation) and
 * [`qualified_monthly_observation`](Self::qualified_monthly_observation)) are exact
 * by canonical first-of-month key and perform no lag, interpolation, carry, or
 * seasonal adjustment.
 */
export interface InflationIndex {
  /**
   * Distinct strictly ascending monthly expected-release schedule assumptions.
   */
  expected_releases?: InflationExpectedRelease[];
  /**
   * Unique identifier.
   */
  id: string;
  /**
   * Inclusive end-of-day snapshot knowledge cutoff date `K`.
   */
  knowledge_date: DateWire;
  /**
   * Strictly ascending canonical monthly fixing observations.
   */
  observations: InflationObservation[];
  series: InflationSeries;
}
/**
 * One published monthly CPI/RPI fixing record inside an [`InflationIndex`] snapshot.
 */
export interface InflationObservation {
  /**
   * Inclusive end-of-day availability date for this selected observation version.
   */
  available_on: DateWire;
  /**
   * Canonical first calendar day of the reference inflation month (`day() == 1`).
   */
  reference_month: DateWire;
  /**
   * Published finite, strictly positive index level.
   */
  value: number;
}
/**
 * Versioned envelope for JSON instrument definitions.
 */
export interface InstrumentEnvelope {
  /**
   * The instrument definition
   */
  instrument: InstrumentJson;
  /**
   * Required v1 instrument contract marker.
   */
  schema: InstrumentSchema;
}
/**
 * Loan from one entity of the group to another.
 */
export interface IntercompanyClaim {
  /**
   * Amount owed.
   */
  amount: Money;
  /**
   * Entity that owes it.
   */
  borrower: string;
  /**
   * Identifier.
   */
  id: string;
  /**
   * Entity that is owed the money.
   */
  lender: string;
  /**
   * Rank at the borrower, on the same scale as [`ClaimObligor::rank`].
   */
  rank: number;
}
/**
 * Local volatility surface `σ_loc(T, K)` on a rectangular expiry-by-strike
 * grid. Explicit and pointwise grids interpolate bilinearly. Premium-calibrated
 * rows are constant across each preceding tenor interval and linear in strike.
 * Outside the grid only an explicit flat policy extends the nearest boundary.
 *
 * # Invariants
 *
 * - Expiries and strikes are finite and strictly increasing; expiries are
 *   non-negative and strikes positive.
 * - There is one finite, non-negative local volatility per grid node, stored
 *   row-major with the expiry as the slow axis.
 *
 * Deserialization enforces the same invariants.
 */
export interface LocalVolSurface {
  /**
   * Calibration carry basis indexed by time: inception spot followed by one outright forward per tenor.
   */
  calibration_forwards?: number[] | null;
  /**
   * Original implied quotes, forward association and query choices.
   */
  dupire?: DupireInputs | null;
  /**
   * Expiry axis in years, strictly increasing and non-negative.
   */
  expiries: number[];
  /**
   * Source and time interpolation policy.
   */
  kind: LocalVolGridKind;
  /**
   * Local volatilities as annualized decimals, finite and non-negative,
   * row-major: `local_vols[expiry_index * strikes.len() + strike_index]`.
   */
  local_vols: number[];
  /**
   * Strike axis in price units of the underlying, strictly increasing and
   * positive.
   */
  strikes: number[];
}
/**
 * Complete serializable state of a MarketContext.
 *
 * Provides a stable, versioned snapshot of all market data that can be
 * persisted to JSON and reconstructed deterministically.
 */
export interface MarketContextState {
  /**
   * Complete cap/floor calibrations in deterministic market-role order.
   */
  cap_floor_hw1f_models?: CapFloorHullWhiteModel[];
  /**
   * Credit index aggregates (references curves by ID)
   */
  credit_indices: CreditIndexState[];
  /**
   * All curves (discount, forward, hazard, inflation, base correlation)
   */
  curves: CurveState[];
  /**
   * Dividend schedules
   */
  dividends: DividendSchedule[];
  /**
   * FX matrix state (optional)
   */
  fx?: FxMatrixState | null;
  /**
   * FX delta-quoted volatility surfaces
   */
  fx_delta_vol_surfaces: FxDeltaVolSurface[];
  /**
   * Market data hierarchy snapshot, or `null` when no hierarchy is configured.
   *
   * The key is mandatory but its value is nullable: `deserialize_with` makes
   * serde demand the key, and the struct-level `required` extension keeps it
   * mandatory in the schema without stripping the `null` branch.
   */
  hierarchy: MarketDataHierarchy | null;
  /**
   * Inflation indices
   */
  inflation_indices: InflationIndex[];
  /**
   * Overnight roles by authoritative discount source, including conditioned and directly shocked curves.
   */
  overnight_projections?: {
    [k: string]: OvernightProjection;
  };
  /**
   * Market scalars and prices
   */
  prices: {
    [k: string]: MarketScalar;
  };
  /**
   * Exact benchmark IDs whose scheduled publication was available on the recorded date.
   */
  published_fixings?: {
    [k: string]: DateWire;
  };
  /**
   * Required schema version. Only version `1` is accepted.
   */
  schema_version: SchemaVersion;
  /**
   * Generic time series
   */
  series: ScalarTimeSeries[];
  /**
   * Scoped stochastic-volatility parameter blocks in deterministic key order.
   */
  stochastic_vol_models?: StochasticVolModel[];
  /**
   * Dated single-tranche Student-t fits in authored ID order.
   */
  student_t_fits?: StudentTFit[];
  /**
   * Volatility surfaces
   */
  surfaces: VolSurface[];
  /**
   * Scoped swaption/tree Hull-White parameter blocks in curve-ID order.
   */
  swaption_hw1f_models?: SwaptionHullWhiteModel[];
  /**
   * SABR volatility cubes
   */
  vol_cubes: VolCube[];
}
/**
 * Top-level market-data hierarchy containing ordered root entries.
 *
 * Each root represents a major organizational branch (such as `"Rates"`,
 * `"Credit"`, `"FX"`, `"Equity"`, or `"Volatility"`). Roots and child levels
 * use explicit name/node entry arrays so numeric-looking names retain their
 * authored sequence across Rust, Python, and JavaScript.
 */
export interface MarketDataHierarchy {
  /**
   * Top-level ordered `(name, node)` entries.
   */
  roots: HierarchyNodeEntry[];
}
/**
 * A named overnight projection role supplied by the fitted discount evaluator.
 */
export interface OvernightProjection {
  /**
   * Exact overnight fixing benchmark authorized for discount-backed projection.
   */
  index_id: Id;
  /**
   * Market identifier for the projection role. A distinct ID publishes an exact named view.
   */
  projection_curve_id: Id;
}
/**
 * Complete stochastic-volatility parameter block scoped to an underlying,
 * calibration origin date, and model clock.
 */
export interface StochasticVolModel {
  /**
   * Calibration origin date at which the model parameters apply.
   */
  base_date: DateWire;
  /**
   * Day-count convention defining the model clock.
   */
  day_count: DayCount;
  /**
   * Complete model parameters for this underlying and clock.
   */
  parameters: StochasticVolParameters;
  /**
   * Non-blank underlying identifier (for example, `"SPX"` or `"AAPL"`).
   */
  underlying: string;
}
/**
 * Single-tranche Student-t fit on a dated index and a fixed asset correlation.
 */
export interface StudentTFit {
  /**
   * Original pool principal fraction at which losses begin to affect the tranche.
   */
  attachment: number;
  /**
   * Valuation close at calibration.
   */
  base_date: DateWire;
  /**
   * Fixed asset correlation applied at both active tranche boundaries.
   */
  correlation: number;
  /**
   * Unitless Student-t degrees of freedom inferred from the quote, in `(2, 1e8]`.
   */
  degrees_of_freedom: number;
  /**
   * Original pool principal fraction at which the tranche is exhausted.
   */
  detachment: number;
  /**
   * Discount role used to value premium, protection and settlement.
   */
  discount_curve_id: Id;
  /**
   * Canonical digest of the exact market ID, original exposures and hazard roles.
   */
  exposure_fingerprint: string;
  /**
   * Authored identifier selected by trades using this fitted law.
   */
  id: string;
  /**
   * Market identifier of the index pool.
   */
  index_id: string;
  /**
   * Published version within the index series.
   */
  index_version: number;
  /**
   * Literal contractual maturity of the quoted tranche.
   */
  maturity: DateWire;
  /**
   * Identifier of the original tranche quote.
   */
  quote_id: string;
  /**
   * Published index series.
   */
  series: number;
}
/**
 * Complete fitted constant-parameter Hull–White one-factor model for a
 * discount curve (swaption and bond tree family).
 *
 * Exact zero `kappa` and `sigma` are admitted so callers supporting the
 * deterministic limit can represent it explicitly without fallback defaults.
 */
export interface SwaptionHullWhiteModel {
  /**
   * Calibration origin date at which the model clock starts.
   */
  base_date: DateWire;
  /**
   * Discount curve identifier scoping this fitted parameter block.
   */
  curve_id: Id;
  /**
   * Day-count convention defining the model clock.
   */
  day_count: DayCount;
  /**
   * Mean reversion speed `kappa` in inverse model years, finite and non-negative.
   */
  kappa: number;
  /**
   * Absolute short-rate volatility `sigma` per square-root model year, finite and non-negative.
   */
  sigma: number;
}
/**
 * Monte Carlo sample count metadata disclosed on forecast outputs.
 */
export interface MonteCarloSamplingMeta {
  /**
   * Whether `(Z, -Z)` antithetic pairing was used.
   */
  antithetic: boolean;
  /**
   * Total simulated paths (equals `num_paths`).
   */
  executed_paths: number;
  /**
   * Independent sampling units (`num_paths / 2` when antithetic, else `num_paths`).
   */
  independent_samples: number;
}
/**
 * Financial statement normalization policy and adjustment catalog.
 */
export interface NormalizationConfig {
  /**
   * Adjustments, applied in this order
   */
  adjustments?: Adjustment[];
  /**
   * Optional shared aggregate cap baskets constraining groups of adjustments
   * (for example a combined 25% of EBITDA basket for synergies and
   * restructuring). Each adjustment may belong to at most one basket, and
   * basket headroom is consumed in adjustment declaration order after any
   * per-adjustment cap.
   */
  basket_caps?: AdjustmentBasketCap[];
  /**
   * The new node the adjusted metric is published under (e.g.,
   * "adjusted_ebitda"). It must differ from `target_node` and from every
   * node the result already holds.
   */
  output_node: string;
  /**
   * The reported node the bridge starts from (e.g., "ebitda"). It is never
   * modified.
   */
  target_node: string;
}
/**
 * Complete P&L attribution result for a single instrument.
 *
 * Decomposes total P&L into constituent factors with optional detailed
 * breakdowns by curve, tenor, FX pair, etc.
 */
export interface PnlAttribution {
  /**
   * Carry P&L (theta + accruals).
   */
  carry: Money;
  /**
   * Detailed carry decomposition (theta + roll-down).
   */
  carry_detail?: CarryDetail | null;
  /**
   * Base correlation curves P&L.
   */
  correlations_pnl: Money;
  /**
   * Optional credit-factor-hierarchy decomposition of carry.
   *
   * Populated only when an `AttributionSpec.credit_factor_model` was
   * supplied.
   */
  credit_carry_decomposition?: CreditCarryDecomposition | null;
  /**
   * Credit hazard curves P&L.
   */
  credit_curves_pnl: Money;
  /**
   * Optional credit-factor-hierarchy decomposition of `credit_curves_pnl`.
   *
   * Populated only when an `AttributionSpec.credit_factor_model` was supplied
   * to the attribution call. When present, this is purely additive detail —
   * `credit_curves_pnl` itself is unchanged.
   */
  credit_factor_detail?: CreditFactorAttribution | null;
  /**
   * Detailed cross-factor attribution (by factor-pair label).
   */
  cross_factor_detail?: CrossFactorDetail | null;
  /**
   * Cross-factor interaction P&L (rates×credit, spot×vol, FX×rates, etc.).
   *
   * Stored as the **additive contribution to the attributed sum**: for the
   * parallel method this is the negated mixed second difference
   * `V(a@T₀) + V(b@T₀) − V(all-T₁) − V(ab@T₀)` summed over factor pairs,
   * so that extracting cross terms drives the residual toward zero; for
   * the metrics-based method it is the Taylor cross-gamma term, which is
   * additive by construction. A positive value means factor co-movement
   * added P&L beyond the sum of the isolated factor effects.
   */
  cross_factor_pnl: Money;
  /**
   * FX rate changes P&L — the **pricing-impact** component of FX moves on
   * cross-currency instruments (the FX matrix feeding into the instrument's
   * own pricer). For pure single-currency instruments this is zero.
   */
  fx_pnl: Money;
  /**
   * FX translation P&L — the **reporting-currency** component of FX moves.
   *
   * Populated only when the attribution call passed an explicit
   * `target_currency` that differs from the instrument's native pricing currency
   * (`val_t1.currency()`). In that case the native-currency P&L is
   * translated into `target_currency` using `market_t0`'s FX at T₀ and
   * `market_t1`'s FX at T₁; the difference between those two translated
   * totals lands here.
   *
   * For attribution calls that report in native currency (the default —
   * `target_currency = None`), this is always zero in the `total_pnl` currency.
   *
   * The field is always constructed in the same currency as `total_pnl`.
   */
  fx_translation_pnl: Money;
  /**
   * Inflation curves P&L.
   */
  inflation_curves_pnl: Money;
  /**
   * Pure mark-to-market change: `val_t1 − val_t0` with **no** intra-period
   * cashflow adjustment.
   *
   * Separates the raw user-input price change from
   * the total-return view stamped on `total_pnl`. When the attribution path
   * added period economic cash to `total_pnl` (the standard total-return convention
   * in parallel / waterfall / taylor attribution), this field still reports
   * the raw `val_t1 − val_t0` so a downstream consumer that computed their
   * own total from the underlying valuations can reconcile cleanly.
   *
   * Attribution paths that cannot provide the raw mark-to-market change use
   * `None`.
   */
  mark_to_market_pnl?: Money | null;
  /**
   * Market scalars P&L.
   */
  market_scalars_pnl: Money;
  /**
   * Attribution metadata.
   */
  meta: AttributionMeta;
  /**
   * Model parameters P&L.
   */
  model_params_pnl: Money;
  /**
   * Present value at T₀ on the T₀ market: the opening endpoint of the
   * attribution, in the `total_pnl` currency.
   *
   * `mark_to_market_pnl == pv_t1 − pv_t0`, and `total_pnl` adds the period
   * cash receipts the method documents. After a target-currency
   * translation this is the opening value converted at T₀ FX.
   *
   * Absent when the result was not produced from two endpoint valuations in
   * the `total_pnl` currency: a bare [`Self::new`] result, a payload
   * written before this field existed, or an opening value quoted in a
   * different currency from the closing value.
   */
  pv_t0?: Money | null;
  /**
   * Present value at T₁ on the T₁ market: the closing endpoint of the
   * attribution, in the `total_pnl` currency.
   *
   * After a target-currency translation this is the closing value
   * converted at T₁ FX. Absent under the same conditions as
   * [`Self::pv_t0`].
   */
  pv_t1?: Money | null;
  /**
   * Interest rate curves P&L.
   */
  rates_curves_pnl: Money;
  /**
   * Residual P&L (total - sum of attributed factors).
   */
  residual: Money;
  /**
   * True if residual computation encountered non-finite (NaN/Inf) inputs,
   * if any factor P&L value is non-finite, or if the metrics-based method
   * could not measure the move of a market source the instrument declares.
   * `meta.notes` says which. When `true`, the factors do not explain the
   * total and downstream callers should treat the attribution as invalid.
   */
  result_invalid: boolean;
  /**
   * The working behind each factor of a sensitivity-based attribution, in
   * the order computed: sensitivity, observed market move, first-order
   * P&L and second-order P&L (or the repriced value for factors isolated
   * by a reprice).
   *
   * Populated by the Taylor and metrics-based methods. Each factor bucket
   * equals the sum of `explained_pnl + gamma_pnl` over its rows, with two
   * metrics-based exceptions that have no rows: `carry` is read directly
   * from the T₀ carry metrics (see `carry_detail`), and `cross_factor_pnl`
   * is itemized by pair in `cross_factor_detail`. Empty for
   * the parallel and waterfall methods, for a composite aggregate, and for
   * payloads written before this field existed.
   */
  sensitivity_steps?: SensitivityStep[];
  /**
   * Total P&L *as reported by this attribution*.
   *
   * In the standard total-return convention (the default carry path uses
   * the internal total-return carry helper), this is
   * `(val_t1 − val_t0) + economic_cash_between(T0, T1)`. Cashflows received
   * during the period are added back so that
   * `total_pnl == carry + factor_sum + residual` holds: the `carry` field
   * includes income and principal receipts, and reconciliation against the user's
   * observed val_t1 − val_t0 must subtract the economic cash out of
   * `total_pnl` to recover the pure mark-to-market move.
   *
   * **For a raw mark-to-market view that excludes intra-period cashflows,
   * read [`Self::mark_to_market_pnl`].** That field, when present, is the
   * untouched `val_t1 − val_t0` and never absorbs cash receipts.
   */
  total_pnl: Money;
  /**
   * Implied volatility changes P&L.
   */
  vol_pnl: Money;
  /**
   * Ordered repricing steps of a waterfall attribution: the running
   * present value before and after each factor, in the order applied.
   *
   * The step P&Ls chain from [`Self::pv_t0`] to the fully rolled value and
   * sum to `mark_to_market_pnl − residual`. After a target-currency
   * translation every step value is converted at T₁ FX, so the first
   * `pv_before` equals `pv_t0 + fx_translation_pnl`.
   *
   * Empty for every other method, for a composite aggregate, and for
   * payloads written before this field existed.
   */
  waterfall_steps?: WaterfallStep[];
}
/**
 * The working behind one factor of a sensitivity-based (Taylor or
 * metrics-based) attribution.
 *
 * Rows are stored on [`crate::PnlAttribution::sensitivity_steps`] in the
 * order the method computed them. A row's contribution to its factor bucket
 * is `explained_pnl + gamma_pnl`. Exactly one of four shapes applies:
 *
 * - **Scalar** (`sensitivity` and `market_move` present, `buckets` empty):
 *   `explained_pnl = sensitivity × market_move`.
 * - **Key-rate** (`buckets` non-empty): `explained_pnl = Σ bucket
 *   sensitivity × bucket market_move`.
 * - **Second-order only** (`market_move` present, no `sensitivity`, no
 *   `buckets`): `explained_pnl` is zero and `gamma_pnl` is the second-order
 *   term the metrics-based method computed from the T₀ convexity / gamma
 *   metric of the supplied valuation and this `market_move`.
 * - **Repriced** (`repriced_pv` present): the factor was isolated by a full
 *   reprice instead of a sensitivity. For the Taylor `Theta` row
 *   `repriced_pv` is the value at the T₁ date on the T₀ market and
 *   `explained_pnl = (repriced_pv − pv_t0) + period cash receipts`. For every
 *   other repriced row `repriced_pv` is the T₁ value with that factor
 *   restored to its T₀ state and `explained_pnl = pv_t1 − repriced_pv`.
 *
 * When a sensitivity or move is not finite the working is omitted (the row
 * keeps only `factor`, `explained_pnl` and `gamma_pnl`), a note records it
 * and the attribution is flagged invalid.
 *
 * After a target-currency translation every amount on a row is converted at
 * T₁ FX, so these identities still hold with one substitution: in the
 * `Theta` identity `pv_t0 + fx_translation_pnl` stands in for `pv_t0`
 * (which is converted at T₀ FX).
 *
 * # Factor labels
 *
 * | Method | Labels | Bucket |
 * |---|---|---|
 * | Taylor | `Rates:{curve}`, `Forward:{curve}` | `rates_curves_pnl` |
 * | Taylor | `Credit:{curve}` | `credit_curves_pnl` |
 * | Taylor | `Vol:{surface}`, `Vol:scalars` | `vol_pnl` |
 * | Taylor | `Fx`, `Inflation`, `Correlations`, `MarketScalars`, `ModelParameters` | the bucket of the same name |
 * | Taylor | `Theta` | `carry` |
 * | Metrics-based | `Rates:{curve}`, `Rates`, `RatesConvexity` | `rates_curves_pnl` |
 * | Metrics-based | `Credit:{curve}`, `Credit`, `CreditGamma` | `credit_curves_pnl` |
 * | Metrics-based | `Vol`, `Volga` | `vol_pnl` |
 * | Metrics-based | `Fx`, `FxGamma` | `fx_pnl` |
 * | Metrics-based | `Spot`, `SpotGamma` | `market_scalars_pnl` |
 * | Metrics-based | `Inflation`, `InflationConvexity` | `inflation_curves_pnl` |
 * | Metrics-based | `ModelParameters` | `model_params_pnl` |
 *
 * A label without a curve id (`Rates`, `Credit`) is the aggregate fallback:
 * one parallel sensitivity times the average move across the instrument's
 * curves.
 */
export interface SensitivityStep {
  /**
   * Per-tenor sensitivities and moves for key-rate factors; empty
   * otherwise.
   */
  buckets?: SensitivityBucket[];
  /**
   * First-order (or fully repriced) P&L of this factor, in the attribution
   * currency.
   */
  explained_pnl: Money;
  /**
   * Factor label, including its market-data id where one applies
   * (`"Rates:USD-OIS"`, `"Credit:ACME-HZD"`, `"Vol:SPX"`, `"Fx"`,
   * `"Theta"`).
   */
  factor: string;
  /**
   * Second-order (gamma / convexity / volga) P&L of this factor, in the
   * attribution currency. Absent when no second-order term was computed.
   */
  gamma_pnl?: Money | null;
  /**
   * Observed T₀ → T₁ market move in `move_unit`. For a second-order-only
   * row this is the (averaged) move the convexity term was applied to.
   * Absent for key-rate and repriced rows.
   */
  market_move?: number | null;
  /**
   * Unit of `market_move` and of the sensitivity denominator: basis points
   * for rates, credit and inflation rows, volatility points
   * for volatility rows, percent for the metrics-based `Fx` row and price
   * units for `Spot` rows. Absent for repriced rows.
   */
  move_unit?: MoveUnit | null;
  /**
   * Repriced present value used to isolate this factor, in the attribution
   * currency. Absent for sensitivity rows.
   */
  repriced_pv?: Money | null;
  /**
   * Scalar sensitivity: currency amount per one `move_unit`. Absent for
   * key-rate and repriced rows.
   */
  sensitivity?: Money | null;
  [k: string]: unknown;
}
/**
 * One tenor bucket of a key-rate [`SensitivityStep`].
 *
 * The bucket's first-order P&L is `sensitivity × market_move`; the bucket
 * products of one step sum to that step's `explained_pnl`.
 */
export interface SensitivityBucket {
  /**
   * Observed T₀ → T₁ market move at this tenor, in the step's `move_unit`.
   */
  market_move: number;
  /**
   * Bucket sensitivity: currency amount per one unit of the step's
   * `move_unit` (per basis point for key-rate DV01 / CS01).
   */
  sensitivity: Money;
  /**
   * Bucket tenor in years from the T₀ curve base date.
   */
  tenor_years: number;
  [k: string]: unknown;
}
/**
 * One sequential repricing step of a waterfall attribution.
 *
 * Rows are stored on [`crate::PnlAttribution::waterfall_steps`] in the order
 * the waterfall applied them, so the present values chain:
 * `steps[0].pv_before` is the opening value, each `pv_after` is the next
 * row's `pv_before`, and the last `pv_after` is the value with every listed
 * factor moved to T₁.
 *
 * `step_pnl == pv_after − pv_before` for every row. The factor bucket on
 * [`crate::PnlAttribution`] equals `step_pnl`, except
 * [`AttributionFactor::Carry`]: the `carry` bucket is the carry row's
 * `step_pnl` plus the period cash receipts (`total_pnl −
 * mark_to_market_pnl`).
 *
 * A factor the instrument does not use is not repriced and appears with
 * `pv_after == pv_before`. When a credit-factor model replaces the single
 * credit step with a hierarchy cascade, the cascade is one
 * [`AttributionFactor::CreditCurves`] row spanning all of its sub-steps; the
 * per-level amounts are in `credit_factor_detail`.
 */
export interface WaterfallStep {
  /**
   * Factor moved from its T₀ state to its T₁ state in this step.
   */
  factor: AttributionFactor;
  /**
   * Running present value after this step, in the attribution currency.
   */
  pv_after: Money;
  /**
   * Running present value before this step, in the attribution currency.
   */
  pv_before: Money;
  /**
   * Zero-based position of this step in the applied factor order.
   */
  step_index: number;
  /**
   * P&L of this step, `pv_after − pv_before`, in the attribution currency.
   */
  step_pnl: Money;
  [k: string]: unknown;
}
/**
 * Contribution of a single position to a specific factor bucket.
 */
export interface PositionFactorContribution {
  /**
   * Identifier of the contributing factor.
   */
  factor_id: Id;
  /**
   * Portfolio position identifier.
   */
  position_id: string;
  /**
   * Risk attributed to this position-factor pair.
   */
  risk_contribution: number;
}
/**
 * Annualized residual variance contributed by a single position.
 *
 * `residual_variance` is reported in variance units (not vol) so that
 * per-position residuals add linearly into a portfolio-level total. Callers
 * that want per-position residual *vol* should take the square root of this
 * field after summing the relevant subset.
 */
export interface PositionResidualContribution {
  /**
   * Portfolio position identifier.
   */
  position_id: string;
  /**
   * Annualized variance allocated to this position's idiosyncratic risk.
   * A hedge sharing another position's issuer shock may receive a negative
   * allocation; the total residual variance must remain non-negative.
   */
  residual_variance: number;
  /**
   * Where the residual variance came from.
   */
  source: ResidualContributionSource;
}
/**
 * One band of a scorecard scale: a label, its representative score and the
 * band's lower bound.
 */
export interface RatingLevel {
  /**
   * Inclusive lower bound of the band on the 0–100 scale.
   */
  min_score: number;
  /**
   * Band label, for example `AAA` or `Aaa`; outer whitespace trimmed.
   */
  name: string;
  /**
   * Representative score of the band on the inclusive 0–100 scale.
   */
  score: number;
}
/**
 * One registered scorecard scale with its normalized id and the provenance of its numbers.
 */
export interface RatingScaleEntry {
  /**
   * Scale identifier, outer-trimmed and ASCII-lowercased.
   */
  id: string;
  /**
   * The scale definition.
   */
  scale: ScorecardScale;
  /**
   * Provenance of the scale's numbers (policy, owner, vintage).
   */
  source: string;
}
/**
 * Scorecard rating-scale definition: a named, best-to-worst list of bands
 * that covers the whole `[0, 100]` score domain.
 *
 * Named `ScorecardScale` (rather than just `RatingScale`) to disambiguate
 * from `finstack_quant_models::credit::migration::RatingScale`, which models
 * the ordered state set of a credit-migration / transition matrix.
 */
export interface ScorecardScale {
  /**
   * Human-readable description.
   */
  description?: string | null;
  /**
   * Bands ordered best to worst.
   */
  ratings: RatingLevel[];
  /**
   * Scale name, for example `Internal corporate`; outer whitespace trimmed.
   */
  scale_name: string;
}
/**
 * One legal entity.
 */
export interface RecoveryEntity {
  /**
   * Cost of the proceedings, paid before every claim on the entity.
   */
  administrative_cost?: Money | null;
  /**
   * Realizable value of what the entity itself owns, with its cash. Leave out
   * its collateral pools, its shares in other entities and its intercompany
   * loans: the engine adds them.
   */
  assets: Money;
  /**
   * Identifier.
   */
  id: string;
  /**
   * Entity that holds the shares. Without one the surplus leaves the group.
   */
  owner?: string | null;
}
/**
 * A group of entities with everything they own and owe, in one currency.
 *
 * Amounts are rounded to the currency's minor unit before use. Identifiers are
 * case-sensitive and unique within their list.
 */
export interface RecoveryStructure {
  /**
   * Claims of creditors outside the group.
   */
  claims?: EntityClaim[];
  /**
   * Legal entities of the group.
   *
   * @minItems 1
   */
  entities: [RecoveryEntity, ...RecoveryEntity[]];
  /**
   * Loans between entities of the group.
   */
  intercompany?: IntercompanyClaim[];
  /**
   * Collateral pledged to claims.
   */
  pools?: CollateralPool[];
}
/**
 * One published cell: a node in a period.
 *
 * A `value` cell carries a finite scalar or an exact [`Money`]; every other
 * status carries no value. An `unavailable` cell carries its reason.
 */
export interface ResultCell {
  /**
   * Why an `unavailable` cell has no value. Absent otherwise.
   */
  reason?: UnavailableReason | null;
  /**
   * The value source selected for the cell. Absent for a masked cell, a
   * missing cell, a cell left unavailable before a source was selected,
   * and cells of hand-built results.
   */
  source?: CellSource | null;
  /**
   * Whether the cell has a value.
   */
  status: CellStatus;
  /**
   * The value of a `value` cell: a finite number for a scalar node, or
   * exact tagged money for a monetary node. Absent otherwise.
   */
  value?: AmountOrScalar | null;
}
/**
 * Portfolio-level decomposition of total risk across common factors and residuals.
 */
export interface RiskDecomposition {
  /**
   * Aggregate factor-level contributions to portfolio risk.
   */
  factor_contributions: FactorContribution[];
  /**
   * Risk measure used to aggregate and report the decomposition.
   */
  measure: RiskMeasure;
  /**
   * Per-position, per-factor contributions that roll up into the portfolio view.
   */
  position_factor_contributions: PositionFactorContribution[];
  /**
   * Per-position residual (idiosyncratic) variance contributions.
   *
   * Populated only by credit-aware position decomposers that have access to
   * per-issuer idiosyncratic vol estimates. Empty when the decomposer has no
   * position-level residual allocation.
   */
  position_residual_contributions: PositionResidualContribution[];
  /**
   * Unattributed or idiosyncratic risk left after factor aggregation.
   * Same sign convention as `total_risk`.
   */
  residual_risk: number;
  /**
   * Total portfolio risk under the selected `measure`. Sign follows the
   * measure's convention (see struct-level docs).
   */
  total_risk: number;
  /**
   * Risk the decomposition leaves out, per position, and why.
   *
   * Each entry is exposure the model could not measure: a dependency no
   * factor matched, a factor the matcher named that the model does not
   * declare (both only under `UnmatchedPolicy::Warn`; `Strict` fails), or a
   * credit position whose issuer has no calibrated idiosyncratic vol, whose
   * specific risk is therefore absent from `residual_risk`. Empty when the
   * decomposition covers every position completely.
   */
  unmodelled_risk?: UnmodelledRisk[];
}
/**
 * One position's risk that a decomposition leaves out.
 */
export interface UnmodelledRisk {
  /**
   * Portfolio position identifier.
   */
  position_id: string;
  /**
   * Which part of the position's risk is missing.
   */
  reason: UnmodelledReason;
}
/**
 * How a rolled-up result was produced.
 */
export interface RollupProvenance {
  /**
   * Target frequency of the rollup.
   */
  frequency: PeriodKind;
  /**
   * The method used for every node, in model order: the request's entry
   * where it had one, the node's declaration otherwise.
   */
  methods: {
    [k: string]: RollupMethod;
  };
  /**
   * The source periods combined into each target period, in timeline
   * order.
   */
  source_periods: {
    [k: string]: PeriodId[];
  };
  /**
   * The evaluation run the source result came from. Its diagnostics,
   * check report and capital-structure cashflows stay on that run, keyed
   * by the source periods.
   */
  source_run: RunProvenance;
}
/**
 * What a result was evaluated from.
 *
 * A consumer that is handed a result checks this against the model, period
 * plan and run it expects before trusting the cells.
 */
export interface RunProvenance {
  /**
   * The random stream of every stochastic forecast node in a single run,
   * in model node order: enough to replay its draws.
   */
  forecast_streams?: ForecastStream[];
  /**
   * Canonical snapshot hash of the market held for an explicitly priced run.
   * Absent if the supplied provider cannot furnish a coherent capture.
   */
  market_content_hash?: string | null;
  /**
   * Canonical content hash of the evaluated model
   * ([`FinancialModelSpec::content_hash`](crate::types::FinancialModelSpec::content_hash)).
   */
  model_content_hash: string;
  /**
   * Identifier of the evaluated model.
   */
  model_id: string;
  /**
   * Observations the run was allowed to read.
   */
  observation_cutoff: ObservationCutoff;
  /**
   * Identity of this evaluation run: the canonical content hash of the
   * fields above, including the market snapshot identity when it was supplied.
   */
  run_id: string;
  /**
   * Identity of the source snapshot the model's observations came from.
   */
  source_snapshot?: string | null;
  /**
   * Valuation date the capital structure was priced at, when the run used
   * a market.
   */
  valuation_date?: DateWire | null;
}
/**
 * Local solver budgets and open physical search intervals.
 */
export interface SabrFitControls {
  /**
   * Positive attempted step budget per deterministic start.
   */
  max_iterations: number;
  /**
   * Strictly ordered nonnegative endpoints in inverse square root years.
   *
   * @minItems 2
   * @maxItems 2
   */
  nu_bounds: [number, number];
  /**
   * Positive stopping threshold for the weighted relative residual norm.
   */
  residual_tolerance: number;
  /**
   * Strictly ordered correlation endpoints in [-1,1].
   *
   * @minItems 2
   * @maxItems 2
   */
  rho_bounds: [number, number];
  /**
   * Positive Euclidean step threshold in log-alpha ratio (free fits only) and sinh of the nu and rho logits.
   */
  step_tolerance: number;
}
/**
 * Result from any academic scoring model.
 */
export interface ScoringResult {
  model: ScoringModel;
  model_probability?: number | null;
  score: number;
  zone?: ScoringZone | null;
}
/**
 * Explicit credit factor identity preserving issuer, seniority, payment
 * currency, and optional index series/version for ISDA SIMM.
 */
export interface SimmCreditIdentity {
  /**
   * Payment / denomination currency of the credit risk factor.
   */
  currency: Currency;
  /**
   * Issuer legal entity or credit index family name.
   */
  issuer: string;
  /**
   * Debt seniority tier (for example `"senior_unsecured"`, `"subordinated"`),
   * or index tranche qualifier.
   */
  seniority: string;
  /**
   * Optional index series number (for example `Some(42)` for CDX/iTraxx S42).
   */
  series?: number | null;
  /**
   * Optional index version number (for example `Some(1)` for V1).
   */
  version?: number | null;
}
/**
 * One volatility-weighted vega input before SIMM curvature scaling.
 *
 * The amount is `sigma * dPV/dsigma` in the sensitivity container's base
 * currency, before HVR, vega risk weights or concentration. For equity, FX
 * and commodity, `sigma` is the paragraph 10(b) prescribed volatility proxy;
 * for rates and credit it is the matching quoted ATM volatility. Preserve
 * separate expiries until `SF(t) = 0.5 * min(1, 14/t_days)` has been applied.
 */
export interface SimmCurvatureSensitivity {
  /**
   * Currency code for IR, credit sector for qualifying credit, numeric
   * commodity bucket, `fx` for FX, or `residual` for equity/non-qualifying credit.
   */
  bucket: string;
  /**
   * Option-expiry tenor from [`SIMM_TENORS`]. Two weeks means 14 calendar
   * days; months use 365/12 days and years use 365 days.
   */
  expiry_tenor: string;
  /**
   * IR subcurve name, credit issuer, equity underlier, commodity name,
   * or an FX currency pair such as `EUR/USD`; must be nonempty.
   */
  factor: string;
  /**
   * SIMM risk class selecting the prescribed bucket and correlation rules.
   */
  risk_class: SimmRiskClass;
  /**
   * IR or credit risk-factor tenor. Required for IR and credit; absent for
   * equity, commodity and FX. This is distinct from the option expiry.
   */
  risk_tenor?: string | null;
  /**
   * Signed base-currency `sigma * dPV/dsigma` before SF, HVR, VRW or concentration.
   */
  volatility_weighted_vega: number;
}
/**
 * JSON-friendly representation of `SimmSensitivities`.
 */
export interface SimmSensitivitiesJson {
  /**
   * Base currency for the sensitivities.
   */
  base_currency: Currency;
  /**
   * Commodity delta buckets as `(bucket, amount)`.
   */
  commodity_delta?: [string, number][];
  /**
   * Commodity vega buckets as `(bucket, amount)`.
   */
  commodity_vega?: [string, number][];
  /**
   * Credit non-qualifying delta buckets as `(name, tenor, amount)`.
   */
  credit_non_qualifying_delta?: [string, string, number][];
  /**
   * Credit non-qualifying deltas preserving full issuer/seniority/currency/series/version identity.
   */
  credit_non_qualifying_identified_delta?: [SimmCreditIdentity, string, number][];
  /**
   * Credit non-qualifying vegas preserving full issuer/seniority/currency/series/version identity.
   */
  credit_non_qualifying_identified_vega?: [SimmCreditIdentity, string, number][];
  /**
   * Credit non-qualifying vega buckets as `(name, tenor, amount)`.
   */
  credit_non_qualifying_vega?: [string, string, number][];
  /**
   * Credit qualifying deltas as `(sector, name, tenor, amount)`.
   */
  credit_qualifying_delta?: [SimmCreditSector, string, string, number][];
  /**
   * Credit qualifying deltas preserving full issuer/seniority/currency/series/version identity.
   */
  credit_qualifying_identified_delta?: [SimmCreditSector, SimmCreditIdentity, string, number][];
  /**
   * Credit qualifying vegas preserving full issuer/seniority/currency/series/version identity.
   */
  credit_qualifying_identified_vega?: [SimmCreditSector, SimmCreditIdentity, string, number][];
  /**
   * Credit qualifying vegas as `(sector, name, tenor, amount)`.
   */
  credit_qualifying_vega?: [SimmCreditSector, string, string, number][];
  /**
   * Expiry-resolved volatility-weighted vega inputs before curvature scaling.
   */
  curvature?: SimmCurvatureSensitivity[];
  /**
   * Equity delta buckets as `(underlier, amount)`.
   */
  equity_delta?: [string, number][];
  /**
   * Equity vega buckets as `(underlier, amount)`.
   */
  equity_vega?: [string, number][];
  /**
   * FX delta buckets as `(currency, amount)`.
   */
  fx_delta?: [Currency, number][];
  /**
   * FX vega buckets as `(ccy1, ccy2, amount)`.
   */
  fx_vega?: [Currency, Currency, number][];
  /**
   * Interest-rate delta buckets as `(currency, tenor, amount)`.
   */
  ir_delta?: [Currency, string, number][];
  /**
   * Interest-rate delta buckets keyed by `(currency, subcurve, tenor, amount)`.
   */
  ir_subcurve_delta?: [Currency, string, string, number][];
  /**
   * Interest-rate vega buckets keyed by `(currency, subcurve, tenor, amount)`.
   */
  ir_subcurve_vega?: [Currency, string, string, number][];
  /**
   * Interest-rate vega buckets as `(currency, tenor, amount)`.
   */
  ir_vega?: [Currency, string, number][];
}
/**
 * Execution statistics for a statement-model evaluation.
 *
 * Distinct from [`finstack_quant_core::config::ResultsMeta`], which is the
 * workspace-wide *audit* stamp (numeric mode, rounding context, FX policy).
 * This type records how the evaluation *ran* — timing, graph size, warnings.
 */
export interface StatementEvalStats {
  /**
   * Evaluation time in milliseconds
   */
  eval_time_ms?: number | null;
  /**
   * Number of nodes evaluated
   */
  num_nodes: number;
  /**
   * Number of periods evaluated
   */
  num_periods: number;
  /**
   * Whether parallel evaluation was used
   */
  parallel?: boolean;
  /**
   * Warnings encountered during evaluation (division by zero, NaN propagation, etc.)
   */
  warnings?: EvalWarning[];
}
/**
 * Versioned financial statement evaluation result.
 */
export interface StatementResult {
  /**
   * Map of node_id → (period_id → [`ResultCell`]): the typed result.
   *
   * Every evaluated node has a cell for every period of the plan.
   */
  cells: {
    [k: string]: {
      [k: string]: ResultCell;
    };
  };
  /**
   * Check report from inline validation (None if no checks configured)
   */
  check_report?: CheckReport | null;
  /**
   * Capital structure cashflows (populated when model has a capital_structure)
   */
  cs_cashflows?: CapitalStructureCashflows | null;
  /**
   * Metadata about the evaluation
   */
  meta: StatementEvalStats;
  /**
   * Units of each node: scalar, or monetary in one currency.
   */
  node_value_types?: {
    [k: string]: NodeValueType;
  };
  /**
   * The ordered configuration of every adjusted metric published into
   * this result, by its output node id
   * ([`merge_into_results`](crate::adjustments::merge_into_results)). The
   * source run is this result's own `provenance` or `rollup_provenance`.
   */
  normalizations?: {
    [k: string]: NormalizationConfig;
  };
  /**
   * The period plan `cells` is keyed by: the periods in timeline order,
   * with their dates and actual/forecast split, and their calendar context.
   *
   * [`Evaluator`](crate::evaluator::Evaluator) records the model's plan and
   * [`rollup`](Self::rollup) records its target periods in the model's
   * calendar, where a target is actual only when every source period is.
   * `None` only for hand-built results, such as [`new`](Self::new).
   */
  periods?: PeriodPlan | null;
  /**
   * What was evaluated: the model, its source snapshot, the observation
   * cutoff and the run. `None` only for hand-built results.
   */
  provenance?: RunProvenance | null;
  /**
   * How a rolled-up result was produced: the source run, the method used
   * for each node and the source periods of each target period. `None`
   * for every result that [`rollup`](Self::rollup) did not produce.
   */
  rollup_provenance?: RollupProvenance | null;
  /**
   * Required wire-format schema version. Only numeric `1` is accepted.
   */
  schema_version: SchemaVersion;
}
/**
 * SVI (Stochastic Volatility Inspired) raw parameterization.
 *
 * Represents one slice of the volatility surface at a fixed expiry
 * using five parameters that control the shape of the smile.
 */
export interface SviParams {
  /**
   * Overall variance level.
   */
  a: number;
  /**
   * Slope of the wings.
   */
  b: number;
  /**
   * Translation.
   */
  m: number;
  /**
   * Rotation / asymmetry parameter.
   */
  rho: number;
  /**
   * Smoothing parameter.
   */
  sigma: number;
}
/**
 * A single named column in a [`TableEnvelope`].
 */
export interface TableColumn {
  /**
   * Column values.
   */
  data: TableColumnData;
  /**
   * Optional per-column metadata.
   */
  metadata?: {
    [k: string]: unknown;
  };
  /**
   * Column name.
   */
  name: string;
  /**
   * Optional semantic hint for bindings and consumers.
   */
  role?: TableColumnRole | null;
}
/**
 * Column-oriented table with a shared row count and typed column storage.
 */
export interface TableEnvelope {
  /**
   * Ordered set of columns.
   */
  columns: TableColumn[];
  /**
   * Table-level metadata for downstream bindings and documentation.
   */
  metadata?: {
    [k: string]: unknown;
  };
  /**
   * Number of rows in the table.
   */
  row_count: number;
}
/**
 * A fixed-cap log. Severity and omission are independent of the retained entries.
 */
export interface ValidationReport {
  /**
   * Retained findings in encounter order.
   */
  diagnostics: Diagnostic[];
  /**
   * True if any finding, including omitted detail, was fatal.
   */
  has_errors: boolean;
  /**
   * Maximum number of findings retained in encounter order.
   */
  max_diagnostics: number;
  /**
   * True if any finding was omitted.
   */
  truncated: boolean;
}
