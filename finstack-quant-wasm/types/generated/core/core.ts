// Generated from the finstack-quant-core JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  BusinessDayConvention,
  CalibrationOutcome,
  CapFloorHullWhiteKey,
  CapFloorHullWhiteModel,
  CapFloorHullWhiteVolatility,
  CreditCompositionState,
  CreditIndexState,
  CreditMemberState,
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
  GridMode,
  HazardCalibrationInput,
  HazardCalibrationOrigin,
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
  PriceCurveKind,
  ProjectedFixing,
  RateCalibrationCurveRole,
  RateCalibrationExecution,
  RateCalibrationMethod,
  RateCalibrationOisCompounding,
  RateCalibrationOrigin,
  RateCalibrationPillar,
  RateCalibrationQuote,
  RateCalibrationRecipe,
  RateQuoteBinding,
  RatingLevel,
  RatingScaleEntry,
  RoundingMode,
  SabrParameterData,
  ScalarTimeSeries,
  SchemaVersion,
  ScorecardScale,
  Seniority,
  SeriesAuthority,
  SeriesExtrapolation,
  SeriesInterpolation,
  ShortRatePeriod,
  ShortRateQuotes,
  StochasticVolModel,
  StochasticVolParameters,
  StubKind,
  StudentTFit,
  SwaptionHullWhiteModel,
  TableColumn,
  TableColumnData,
  TableColumnRole,
  TableEnvelope,
  Tenor,
  TenorUnit,
  TermBasisQuotes,
  TrancheCorrelationBinding,
  VolConstruction,
  VolCube,
  VolInterpolationMode,
  VolQuoteType,
  VolSurface,
  VolSurfaceAxis,
  VolatilityClock,
} from '../_common.js';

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
}
/**
 * Full rounding policy used at IO boundaries and normalization steps.
 */
export interface RoundingPolicy {
  ingest_scale: CurrencyScalePolicy;
  /**
   * Required whenever the ingest map has any entries.
   */
  mode?: _common.RoundingMode | null;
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
  grid: _common.GridMode;
  payment_lag_days?: number;
  start: _common.DateWire;
  stub: _common.StubKind;
}
export interface SliceConstruction {
  cube: _common.VolCube;
  interpolation_mode: _common.VolInterpolationMode;
}
/**
 * Tenor-by-strike volatility quotes at a fixed option expiry, preserving quote convention and displacement.
 */
export interface VolCubeExpirySlice {
  construction?: SliceConstruction | null;
  displacements?: number[] | null;
  expiry: number;
  expiry_clock?: _common.VolatilityClock | null;
  id: string;
  quote_type: _common.VolQuoteType;
  strikes: number[];
  tenors: number[];
  vols_row_major: number[];
}
