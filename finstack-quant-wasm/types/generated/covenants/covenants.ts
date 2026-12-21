// Generated from the finstack-quant-covenants JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  Covenant,
  CovenantBreach,
  CovenantConsequence,
  CovenantReport,
  CovenantScope,
  CovenantSpec,
  CovenantType,
  CovenantWaiver,
  DateWire,
  FutureBreach,
  Id,
  PositiveF64Wire,
  ResultsMeta,
  RoundingContext,
  RoundingMode,
  SeedWire,
  SpringingCondition,
  Tenor,
  TenorUnit,
  ThresholdSchedule,
  ThresholdTest,
  ToleranceConfig,
} from '../_common.js';

/**
 * Direction of inequality for numeric covenants.
 */
export type BoundKind = "at_most" | "at_least";
/**
 * One standard covenant package and its thresholds.
 */
export type CovenantTemplate =
  | {
      /**
       * Minimum fixed-charge-coverage threshold in turns.
       */
      fixed_charge_coverage: number;
      /**
       * Maximum debt-to-EBITDA threshold in turns.
       */
      initial_leverage: number;
      /**
       * Minimum interest-coverage threshold in turns.
       */
      interest_coverage: number;
      kind: "lbo_standard";
      /**
       * Maximum annual capital expenditure in the reporting currency. The
       * annual test compares it with the `capex` metric supplied at the
       * test date, which must hold the year's capex (fiscal year or
       * trailing twelve months), not one quarter's.
       */
      max_capex: number;
    }
  | {
      kind: "cov_lite";
      /**
       * Maximum total debt-to-EBITDA incurrence threshold in turns.
       */
      max_leverage: number;
      /**
       * Maximum senior-debt-to-EBITDA incurrence threshold in turns.
       */
      max_senior_leverage: number;
    }
  | {
      kind: "real_estate";
      /**
       * Maximum loan-to-value ratio as a decimal fraction.
       */
      max_ltv: number;
      /**
       * Minimum debt yield as a decimal fraction.
       */
      min_debt_yield: number;
      /**
       * Minimum debt-service-coverage ratio in turns.
       */
      min_dscr: number;
    }
  | {
      /**
       * Higher DSCR threshold in turns that blocks distributions.
       */
      distribution_lockup_dscr: number;
      kind: "project_finance";
      /**
       * Maximum net-debt-to-EBITDA threshold in turns.
       */
      max_net_leverage: number;
      /**
       * Minimum default DSCR in turns.
       */
      min_dscr: number;
      /**
       * Minimum debt-service-reserve amount in the reporting currency.
       */
      min_liquidity: number;
    };

/**
 * Covenant engine for evaluation and breach tracking.
 */
export interface CovenantEngine {
  /**
   * Historical breaches
   */
  breach_history?: _common.CovenantBreach[];
  /**
   * Active covenant specifications
   */
  specs: _common.CovenantSpec[];
  /**
   * Active waivers and amendments
   */
  waivers?: _common.CovenantWaiver[];
  /**
   * Covenant testing windows
   */
  windows?: CovenantWindow[];
}
/**
 * Covenant window for scheduled testing.
 */
export interface CovenantWindow {
  /**
   * Covenants active during this window
   */
  covenants: _common.CovenantSpec[];
  /**
   * End date of the window
   */
  end: _common.DateWire;
  /**
   * Start date of the window
   */
  start: _common.DateWire;
}
/**
 * Forecast output with headroom analytics.
 */
export interface CovenantForecast {
  /**
   * Marginal breach probability at each test date; not a first-passage probability.
   */
  breach_probability: number[];
  /**
   * Standard error of the breach probability estimate.
   *
   * Analytic stochastic probabilities have zero estimator error.
   */
  breach_probability_stderr?: number[];
  /**
   * Comparison direction for the covenant threshold test.
   */
  comparator: BoundKind;
  /**
   * Human-readable covenant description.
   */
  covenant_description: string;
  /**
   * Stable covenant instance identifier.
   */
  covenant_id: string;
  /**
   * Date of first projected breach (if any)
   */
  first_breach_date?: _common.DateWire | null;
  /**
   * Headroom (distance from breach) at each test date.
   *
   * `None` means the covenant is inactive for the period or the headroom is
   * not meaningful under the applicable covenant convention.
   */
  headroom: (number | null)[];
  /**
   * Signed cushion in the metric's own units, aligned with the test dates.
   */
  headroom_raw: (number | null)[];
  /**
   * Date with minimum finite headroom.
   */
  min_headroom_date?: _common.DateWire | null;
  /**
   * Minimum finite headroom value across all active test dates.
   */
  min_headroom_value?: number | null;
  /**
   * Projected metric values at each test date.
   *
   * `None` means the covenant is inactive or its earnings denominator makes
   * the ratio indeterminate. Non-finite caller observations are rejected.
   */
  projected_values: (number | null)[];
  /**
   * Future test dates for covenant evaluation
   */
  test_dates: _common.DateWire[];
  /**
   * Covenant thresholds at each test date
   */
  thresholds: number[];
}
/**
 * Covenant forecast configuration.
 */
export interface CovenantForecastConfig {
  /**
   * Enables antithetic variate pairing in Monte Carlo mode.
   *
   * Each simulated unit draws `Z` and reuses `-Z` as a paired path,
   * halving the number of independent RNG draws and reducing estimator
   * variance for payoffs that are monotone in `Z` (Glasserman 2003,
   * *Monte Carlo Methods in Financial Engineering*, §4.1). Only
   * meaningful when `num_paths > 0`; `antithetic == true` with
   * `num_paths == 0` is rejected during validation as an inert flag.
   */
  antithetic?: boolean;
  /**
   * Minimum stochastic breach probability to include in batch breach output.
   */
  breach_probability_threshold?: number;
  /**
   * Selects the stochastic sub-mode: closed-form analytic vs. Monte Carlo.
   *
   * `0` (the default) uses the closed-form analytic lognormal
   * probabilities via [`norm_cdf`]. A value greater than `0` switches to
   * path-consistent Monte Carlo simulation with that many paths; with
   * `antithetic` enabled, paths are simulated in `(Z, -Z)` pairs and this
   * count is rounded up to a whole number of pairs. Ignored when
   * `stochastic` is `false`.
   */
  num_paths?: number;
  /**
   * RNG seed for Monte Carlo mode (`num_paths > 0`).
   *
   * `None` uses the crate-internal `DEFAULT_MC_SEED` (`0`). Ignored in analytic mode
   * (`num_paths == 0`) and when `stochastic` is `false`.
   */
  random_seed?: _common.SeedWire | null;
  /**
   * Reference date for time-scaling lognormal shocks. When set, shocks scale with
   * `sqrt(T)` where T is the year-fraction from this date to the test date.
   * When `None`, the engine uses the end date of the period immediately
   * preceding the first forecast period, so the first simulated point still
   * has a non-zero forecast horizon. A dated-row series
   * (`series::forecast_covenant` / `series::forecast_breaches`) carries no
   * period starts, so it requires this field for stochastic forecasts.
   */
  reference_date?: _common.DateWire | null;
  /**
   * Scope selected by batch forecasts: maintenance by default. Incurrence
   * forecasts are hypothetical capacity checks, not actual breach events.
   */
  scope?: _common.CovenantScope;
  /**
   * Whether to use stochastic (as opposed to deterministic) breach probabilities.
   */
  stochastic?: boolean;
  /**
   * Volatility for stochastic scenarios (annualized).
   */
  volatility?: number | null;
}
/**
 * Covenant reports produced for one test date of a series evaluation.
 */
export interface DatedCovenantReports {
  /**
   * Test date the covenants were evaluated on.
   */
  as_of: _common.DateWire;
  /**
   * Reports keyed by stable covenant instance key, in engine order.
   */
  reports: {
    [k: string]: _common.CovenantReport;
  };
}
/**
 * Covenant metric values observed on one date.
 */
export interface DatedMetrics {
  /**
   * Covenant test date the metric values belong to.
   */
  date: _common.DateWire;
  /**
   * Metric values keyed by covenant metric identifier (for example
   * `debt_to_ebitda`), in the units the covenant tests expect: ratios in
   * turns (`4.5` means 4.5x), amounts in the reporting currency.
   */
  metrics: {
    [k: string]: number;
  };
}
