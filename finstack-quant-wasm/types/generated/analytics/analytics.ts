// Generated from the finstack-quant-analytics JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  ClosedUnitIntervalF64Wire,
  DateWire,
  DayCount,
  FiscalConfig,
  NonFiniteF64Wire,
  NonFiniteSentinel,
  NonNegativeF64Wire,
  PeriodKind,
} from '../_common.js';

/**
 * A finite numeric representation or the undefined-result sentinel `"nan"`.
 *
 * Use `f64` for an unrestricted JSON number, or a validated numeric wire type
 * such as [`super::ClosedUnitIntervalF64Wire`] to retain its range constraints.
 * Unlike [`NonFiniteF64Wire`], its JSON contract excludes infinity sentinel strings.
 */
export type FiniteOrNanWireFordouble = number | NanSentinel;
/**
 * The undefined-result token accepted by [`FiniteOrNanWire`].
 */
export type NanSentinel = "nan";
/**
 * A finite numeric representation or the undefined-result sentinel `"nan"`.
 *
 * Use `f64` for an unrestricted JSON number, or a validated numeric wire type
 * such as [`super::ClosedUnitIntervalF64Wire`] to retain its range constraints.
 * Unlike [`NonFiniteF64Wire`], its JSON contract excludes infinity sentinel strings.
 */
export type FiniteOrNanWireForNonNegativeF64Wire = _common.NonNegativeF64Wire | NanSentinel;
/**
 * Day-count convention for CAGR annualization over explicit calendar dates.
 */
export type CagrDayCount =
  | "act365_25"
  | {
      day_count: _common.DayCount;
    };
/**
 * The metric a rolling [`DatedSeries`] carries.
 *
 * Serialized as its lowercase name (`"volatility"`, `"sortino"`,
 * `"sharpe"`, `"return"`), which hosts also use as the value-column label.
 */
export type RollingMetric = "volatility" | "sortino" | "sharpe" | "return";
/**
 * A finite numeric representation or the undefined-result sentinel `"nan"`.
 *
 * Use `f64` for an unrestricted JSON number, or a validated numeric wire type
 * such as [`super::ClosedUnitIntervalF64Wire`] to retain its range constraints.
 * Unlike [`NonFiniteF64Wire`], its JSON contract excludes infinity sentinel strings.
 */
export type FiniteOrNanWireForClosedUnitIntervalF64Wire = _common.ClosedUnitIntervalF64Wire | NanSentinel;
/**
 * Whether a panel's series are prices or simple returns.
 */
export type PanelSeriesKind = "prices" | "returns";
/**
 * How the dependent return series is interpreted in a multi-factor regression.
 */
export type ReturnKind =
  | "excess"
  | {
      total: {
        /**
         * Finite annual-effective decimal cash rate above `-1`, including
         * explicit zero (for example, `0.02` for 2% effective per year).
         */
        risk_free_rate: number;
        [k: string]: unknown;
      };
    };

/**
 * OLS beta result with standard error and 95% confidence interval.
 */
export interface BetaResult {
  /**
   * Estimated beta coefficient, or [`f64::NAN`] when fewer than two pairs or a constant benchmark makes it unidentified.
   */
  beta: FiniteOrNanWireFordouble;
  /**
   * Lower bound of the 95% confidence interval, or [`f64::NAN`] when
   * undefined.
   */
  ci_lower: FiniteOrNanWireFordouble;
  /**
   * Upper bound of the 95% confidence interval, or [`f64::NAN`] when
   * undefined.
   */
  ci_upper: FiniteOrNanWireFordouble;
  /**
   * Two-sided confidence level of `ci_lower`/`ci_upper` as a decimal
   * probability (`0.95` = 95%). The interval is
   * `beta ± t_{n_obs − 2, (1 + confidence_level) / 2} × std_err`.
   */
  confidence_level: number;
  /**
   * Number of paired observations the regression used: the exact equal-length position-paired sample. Reported even when the
   * estimates are [`f64::NAN`]. Required in the serialized result.
   */
  n_obs: number;
  /**
   * Standard error of the beta estimate, or [`f64::NAN`] when undefined.
   */
  std_err: FiniteOrNanWireForNonNegativeF64Wire;
}
/**
 * Common-sample Pearson correlation with ticker and sample provenance.
 */
export interface CorrelationResult {
  /**
   * Last included return-ending date.
   */
  end_date: _common.DateWire;
  /**
   * Symmetric positive-semidefinite Pearson matrix, with exact unit diagonal.
   */
  matrix: number[][];
  /**
   * Number of shared return observations used for every entry.
   */
  n_obs: number;
  /**
   * First included return-ending date, excluding the initial wealth date.
   */
  start_date: _common.DateWire;
  /**
   * Ordered unique ticker labels for both matrix axes.
   */
  tickers: string[];
}
/**
 * A dated time-series column: scalar values aligned with window-end dates.
 */
export interface DatedSeries {
  /**
   * Window-end dates aligned 1:1 with `values`.
   */
  dates: _common.DateWire[];
  /**
   * Metric carried by `values`; hosts use its name as the value-column label.
   */
  value_column: RollingMetric;
  /**
   * Computed metric values, one per completed rolling window. Undefined
   * estimates (singleton sample risk or a zero-over-zero ratio) are `NaN`;
   * genuine zero-risk ratios can be signed infinity. JSON preserves each
   * nonfinite value with the corresponding string sentinel.
   */
  values: _common.NonFiniteF64Wire[];
}
/**
 * Drawdown episode with start, valley, optional recovery, and max drawdown.
 */
export interface DrawdownEpisode {
  /**
   * Calendar days from peak to recovery, or last observation when open.
   */
  duration_days: number;
  /**
   * First observed recovery to zero drawdown; absent for an open episode.
   */
  end?: _common.DateWire | null;
  /**
   * Signed decimal peak-to-valley loss in the closed interval `[-1, 0)`.
   */
  max_drawdown: number;
  /**
   * Actual valuation date of the peak immediately preceding the decline.
   */
  start: _common.DateWire;
  /**
   * First actual observation attaining the deepest loss in the episode.
   */
  valley: _common.DateWire;
}
/**
 * Greeks (alpha, beta, R-squared, adjusted R-squared) from a single-factor regression.
 */
export interface GreeksResult {
  /**
   * Adjusted R-squared of the regression, or [`f64::NAN`] when undefined.
   */
  adjusted_r_squared: FiniteOrNanWireFordouble;
  /**
   * Annualized Jensen alpha, or [`f64::NAN`] when the regression slope is
   * undefined.
   */
  alpha: FiniteOrNanWireFordouble;
  /**
   * Beta (slope) of portfolio vs benchmark, or [`f64::NAN`] when undefined.
   */
  beta: FiniteOrNanWireFordouble;
  /**
   * Number of paired observations the regression used: the exact equal-length position-paired sample. Reported even when the
   * estimates are [`f64::NAN`]. Required in the serialized result.
   */
  n_obs: number;
  /**
   * R-squared of the regression, or [`f64::NAN`] when undefined.
   */
  r_squared: FiniteOrNanWireForClosedUnitIntervalF64Wire;
}
/**
 * Lookback returns for each period horizon.
 */
export interface LookbackReturns {
  /**
   * Explicit fiscal partition used for fiscal-year-to-date selection.
   */
  fiscal_config: _common.FiscalConfig;
  /**
   * Fiscal-year-to-date compounded return per ticker.
   */
  fytd: _common.NonFiniteF64Wire[];
  /**
   * Observation count and actual holding boundaries for each fiscal-year-to-date value.
   */
  fytd_samples: LookbackSample[];
  /**
   * Month-to-date compounded return per ticker.
   */
  mtd: _common.NonFiniteF64Wire[];
  /**
   * Observation count and actual holding boundaries for each month-to-date value.
   */
  mtd_samples: LookbackSample[];
  /**
   * Quarter-to-date compounded return per ticker.
   */
  qtd: _common.NonFiniteF64Wire[];
  /**
   * Observation count and actual holding boundaries for each quarter-to-date value.
   */
  qtd_samples: LookbackSample[];
  /**
   * Date on which every lookback window ended: the requested date, else the
   * last active date of the panel.
   */
  ref_date: _common.DateWire;
  /**
   * Ticker names aligned with every per-ticker vector below.
   */
  ticker_names: string[];
  /**
   * Year-to-date compounded return per ticker.
   */
  ytd: _common.NonFiniteF64Wire[];
  /**
   * Observation count and actual holding boundaries for each year-to-date value.
   */
  ytd_samples: LookbackSample[];
}
/**
 * Compact actual holding coverage for one selected lookback sample.
 */
export interface LookbackSample {
  /**
   * Actual final selected return endpoint; absent when empty.
   */
  holding_end?: _common.DateWire | null;
  /**
   * Actual valuation immediately before the first selected return; absent when empty.
   */
  holding_start?: _common.DateWire | null;
  /**
   * Number of original return intervals selected, rather than calendar buckets.
   */
  n_obs: number;
}
/**
 * Result of a multi-factor regression.
 */
export interface MultiFactorResult {
  /**
   * Adjusted R-squared; NaN when R-squared or residual degrees of freedom are undefined.
   *
   * ```text
   * adj_R² = 1 − (1 − R²) × (n − 1) / (n − k − 1)
   * ```
   */
  adjusted_r_squared: FiniteOrNanWireFordouble;
  /**
   * Annualized OLS intercept of the (possibly rf-adjusted) dependent series.
   */
  alpha: number;
  /**
   * Regression coefficients, one per factor.
   *
   * @minItems 1
   */
  betas: [number, ...number[]];
  /**
   * Number of observations the regression used: the common length of the
   * dependent series and every factor series. Residual degrees of freedom
   * are `n_obs − betas.len() − 1`. Required in the serialized result.
   */
  n_obs: number;
  /**
   * Fraction of variance explained; NaN for a constant dependent series.
   */
  r_squared: FiniteOrNanWireForClosedUnitIntervalF64Wire;
  /**
   * Annualized residual-df-adjusted volatility; NaN for a saturated fit.
   */
  residual_vol: FiniteOrNanWireForNonNegativeF64Wire;
}
/**
 * Central performance analytics engine.
 */
export interface Performance {
  benchmark_idx?: number | null;
  end_idx: number;
  frequency?: _common.PeriodKind | null;
  price_dates: _common.DateWire[];
  /**
   * Observed levels per ticker for a price panel, from the opening of its
   * span; omitted for a return panel. They must derive `returns` exactly.
   */
  prices?: number[][] | null;
  return_spans: TickerSpan[];
  returns: number[][];
  start_idx: number;
  ticker_names: string[];
}
export interface TickerSpan {
  end: number;
  start: number;
}
/**
 * Dated price or return panel, one series per ticker, that a Performance is built from.
 */
export interface PerformancePanel {
  benchmark_ticker?: string | null;
  dates: _common.DateWire[];
  frequency?: _common.PeriodKind | null;
  kind: PanelSeriesKind;
  series: (number | null)[][];
  ticker_names: string[];
}
/**
 * Period-level aggregate statistics.
 */
export interface PeriodStats {
  /**
   * Conditional negative-return mean, retaining its negative sign; undefined when absent.
   */
  avg_loss: _common.NonFiniteF64Wire;
  /**
   * Arithmetic mean over all occupied bucket returns; undefined when empty.
   */
  avg_return: _common.NonFiniteF64Wire;
  /**
   * Conditional positive-return mean; undefined when no positive bucket exists.
   */
  avg_win: _common.NonFiniteF64Wire;
  /**
   * Largest bucket return, or undefined for no buckets.
   */
  best: _common.NonFiniteF64Wire;
  /**
   * Longest strictly negative run among successive occupied buckets; observed zero interrupts it.
   */
  consecutive_losses: number;
  /**
   * Longest strictly positive run among successive occupied buckets; missing buckets do not interrupt it.
   */
  consecutive_wins: number;
  /**
   * Cardinal Profitability Construct adaptation `profit_factor * win_rate * payoff_ratio`; requires both groups.
   */
  cpc_index: _common.NonFiniteF64Wire;
  /**
   * Signed loss-normalized binary risk fraction `p - q/payoff`, with decisive-bucket probabilities; requires both groups.
   */
  kelly_risk_fraction: _common.NonFiniteF64Wire;
  /**
   * Number of strictly negative bucket returns.
   */
  losses: number;
  /**
   * Number of occupied aggregation buckets, including neutral returns.
   */
  n_obs: number;
  /**
   * Conditional mean gain divided by mean loss magnitude; undefined unless both groups exist.
   */
  payoff_ratio: _common.NonFiniteF64Wire;
  /**
   * Sum of gains divided by loss magnitudes; positive infinity for gains without losses.
   */
  profit_factor: _common.NonFiniteF64Wire;
  /**
   * Positive bucket count divided by all occupied buckets; undefined when empty.
   */
  win_rate: _common.NonFiniteF64Wire;
  /**
   * Number of strictly positive bucket returns.
   */
  wins: number;
  /**
   * Smallest bucket return, or undefined for no buckets.
   */
  worst: _common.NonFiniteF64Wire;
}
/**
 * One calendar bucket of a periodic-return series.
 */
export interface PeriodicReturn {
  /**
   * Last actual observed return endpoint in this bucket.
   */
  date: _common.DateWire;
  /**
   * Finite compounded decimal simple return, at least `-1`.
   */
  value: number;
}
/**
 * Rolling greeks output.
 */
export interface RollingGreeks {
  /**
   * Annual arithmetic Jensen alpha; undefined windows serialize as `"nan"`.
   */
  alphas: FiniteOrNanWireFordouble[];
  /**
   * Dimensionless OLS beta; unavailability matches alpha at every date.
   */
  betas: FiniteOrNanWireFordouble[];
  /**
   * Strictly increasing return-ending dates, one per completed window.
   */
  dates: _common.DateWire[];
}
