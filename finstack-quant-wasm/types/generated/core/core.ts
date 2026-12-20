// Generated from the finstack-quant-core JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  BusinessDayConvention,
  CapFloorHullWhiteKey,
  CapFloorHullWhiteModel,
  CapFloorHullWhiteVolatility,
  CreditIndexState,
  Currency,
  CurrencyPair,
  CurveAdjustmentSegment,
  CurveState,
  DateWire,
  DayCount,
  DayCountContextState,
  DecimalWire,
  DiscountCurveTransform,
  DividendEvent,
  DividendSchedule,
  ExtrapolationPolicy,
  FiscalConfig,
  ForwardCurveTransform,
  FxConfig,
  FxConversionPolicy,
  FxDeltaVolSurface,
  FxMatrixState,
  HazardCalibrationInput,
  HazardCalibrationRecipe,
  HazardConditionSource,
  HierarchyNode,
  HierarchyNodeEntry,
  Id,
  InflationExpectedRelease,
  InflationIndex,
  InflationObservation,
  InflationSeries,
  InterpStyle,
  MarketContextState,
  MarketDataHierarchy,
  MarketDataTarget,
  MarketScalar,
  Money,
  NelsonSiegelModel,
  NonFiniteF64Wire,
  NonFiniteSentinel,
  OvernightProjection,
  Period,
  PeriodCalendar,
  PeriodId,
  PeriodPlan,
  PiecewiseConstantCurve,
  PiecewiseLinearAdjustment,
  PositiveF64Wire,
  PriceCurveKind,
  RateCalibrationCurveRole,
  RateCalibrationExecution,
  RateCalibrationMethod,
  RateCalibrationOisCompounding,
  RateCalibrationPillar,
  RateCalibrationQuote,
  RateCalibrationRecipe,
  RateQuoteBinding,
  RoundingMode,
  SabrParameterData,
  ScalarTimeSeries,
  SchemaVersion,
  Seniority,
  SeriesAuthority,
  SeriesExtrapolation,
  SeriesInterpolation,
  ShortRatePeriod,
  ShortRateQuotes,
  StubKind,
  StudentTFit,
  TableColumn,
  TableColumnData,
  TableColumnRole,
  TableEnvelope,
  Tenor,
  TenorUnit,
  TermBasisQuotes,
  ToleranceConfig,
  TrancheCorrelationBinding,
  VolCube,
  VolInterpolationMode,
  VolQuoteType,
  VolSurface,
  VolSurfaceAxis,
  VolatilityClock,
} from '../_common.js';

/**
 * Regular-grid selection for schedule generation (record
 * CORE-CONVENTIONS-008 #2, #5, #6).
 *
 * Exactly one grid is chosen; there is no default. Every regular roll is
 * computed from the original anchor (`start` for no-stub and back-stub
 * policies, `end` for front-stub policies) and then snapped to the grid:
 *
 * - **`Natural`**: the date the tenor arithmetic produces (month-end
 *   clamping only for month/year tenors).
 * - **`EndOfMonth`**: the last calendar day of each target month. Requires a
 *   month/year frequency and a calendar month-end regular anchor.
 * - **`QuarterlyImm`**: the third Wednesday of Mar/Jun/Sep/Dec. Requires a
 *   whole number of quarters and an IMM-date regular anchor; the anchor's
 *   month sets the phase of 6M, 9M, 1Y and longer frequencies.
 *
 * Only the declared stub side of a schedule may be off the grid; with
 * [`StubKind::None`] both endpoints must be on it. These are unadjusted grid
 * dates, not exchange expiries or settlement dates.
 */
export type GridMode = "natural" | "end_of_month" | "quarterly_imm";

/**
 * Versioned, namespaced extension map carried alongside the core config.
 *
 * Keys must match the `{crate}.{domain}.v{N}` pattern (one or more
 * dot-separated `snake_case` segments followed by a `v{N}` version segment,
 * e.g. `calibration.config.v1` or
 * `valuations.structured_credit.ytm.v1`). Deserialization rejects keys that
 * do not match, so obvious typos fail loudly instead of being silently
 * carried along.
 */
export interface ConfigExtensions {
  [k: string]: unknown;
}
/**
 * Policy mapping that determines decimal places for each currency at ingest/output.
 *
 * The policy stores currency-specific overrides only.
 */
export interface CurrencyScalePolicy {
  /**
   * Explicit currency overrides, each within Decimal's supported 0..=28 scale.
   */
  overrides: {
    [k: string]: number;
  };
}
/**
 * Rounding policy, numerical tolerance and versioned extension sections supplied to a calculation.
 */
export interface FinstackConfig {
  /**
   * Optional module-specific configuration sections (versioned, namespaced keys).
   *
   * Keys follow `{crate}.{domain}.v{N}`, e.g., `calibration.config.v1`.
   * Values are validated by the owning crate's strict serde schema.
   */
  extensions?: ConfigExtensions;
  /**
   * Detailed rounding policy (ingest/output scales by currency).
   */
  rounding: RoundingPolicy;
  /**
   * Numerical tolerance settings for floating-point comparisons.
   */
  tolerances?: _common.ToleranceConfig;
}
/**
 * Full rounding policy used at IO boundaries and normalization steps.
 */
export interface RoundingPolicy {
  /**
   * Decimal places applied when normalizing inbound values by currency.
   * A currency without an override is not ingest-rounded.
   */
  ingest_scale: CurrencyScalePolicy;
  /**
   * Explicitly selected rounding mode; `None` (absent on the wire) means no
   * mode was selected. A configured ingest scale without a mode is an
   * incomplete policy and errors at use instead of inferring Bankers.
   */
  mode?: _common.RoundingMode | null;
  /**
   * Decimal places used at output/serialization for each currency.
   */
  output_scale: CurrencyScalePolicy;
}
/**
 * Ordinary least-squares coefficients, residuals and fit diagnostics.
 */
export interface OlsResult {
  /**
   * Coefficient of determination adjusted for residual degrees of freedom.
   */
  adj_r_squared: number;
  /**
   * Fitted slope per input feature, in column order.
   */
  coefficients: number[];
  /**
   * Fitted constant term when the regression includes one.
   */
  intercept?: number | null;
  /**
   * Number of slope coefficients, excluding the intercept.
   */
  n_features: number;
  /**
   * Number of observations used in the fit.
   */
  n_obs: number;
  /**
   * Coefficient of determination, centered when a constant is fitted.
   */
  r_squared: number;
  /**
   * Residual standard error in response units.
   */
  residual_std_error: number;
  /**
   * Observed minus fitted response in input row order.
   */
  residuals: number[];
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
 * Generated accrual, payment and fixing dates with any construction warnings.
 */
export interface Schedule {
  /**
   * Unadjusted accrual grid (period start plus each period end).
   */
  dates: _common.DateWire[];
  /**
   * Fixing date for each accrual period, or empty when no fixing lag is
   * configured.
   */
  fixing_dates: _common.DateWire[];
  /**
   * Payment date for each accrual period (one per period end).
   */
  payment_dates: _common.DateWire[];
}
/**
 * Persisted inputs of a date schedule: range, frequency, stub, adjustment and lags.
 */
export interface ScheduleSpec {
  business_day_convention: _common.BusinessDayConvention;
  calendar_id?: string | null;
  end: _common.DateWire;
  fixing_lag_business_days?: number | null;
  frequency: _common.Tenor;
  grid: GridMode;
  payment_lag_days?: number;
  start: _common.DateWire;
  stub: _common.StubKind;
}
/**
 * Tenor-by-strike volatility quotes at a fixed option expiry, preserving quote convention and displacement.
 */
export interface VolCubeExpirySlice {
  displacements?: number[] | null;
  expiry: number;
  expiry_clock?: _common.VolatilityClock | null;
  id: string;
  quote_type: _common.VolQuoteType;
  strikes: number[];
  tenors: number[];
  vols_row_major: number[];
}
