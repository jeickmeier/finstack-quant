// Generated from the finstack-quant-econ JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  DateWire,
} from '../_common.js';

/**
 * Deterministic terms in the test regression and its matching null law.
 */
export type AdfRegression = "none" | "constant" | "trend";
/**
 * Conversion of monthly levels into the bridge predictor.
 */
export type Aggregation = "sum" | "last" | "average";
/**
 * Evidence counted against the specified null for all members of a family.
 */
export type Alternative = "two_sided" | "greater" | "less";
/**
 * Reference distribution of a joint excluded-instrument test.
 */
export type TestLaw = "f" | "chi_squared";
/**
 * Biproportional scaling rule.
 */
export type BalanceMethod = "ras" | "gras";
/**
 * Iteration used to maximize expected discounted rewards.
 */
export type BellmanMethod = "value_iteration" | "policy_iteration";
/**
 * Rule frozen before the decision being forecast.
 */
export type CombinationMethod = "equal" | "inverse_mse";
/**
 * Weight at lag h, with u equal to h divided by one plus the bandwidth.
 */
export type HacKernel = "bartlett" | "parzen";
/**
 * Sampling covariance of the coefficient vector.
 */
export type Covariance =
  | "classical"
  | "hc0"
  | "hc1"
  | "hc2"
  | "hc3"
  | {
      hac: {
        /**
         * Largest included calendar lag, from zero through the sample size minus one.
         */
        bandwidth: number;
        /**
         * Bartlett for Newey–West, or the cubic Parzen lag window.
         */
        kernel: HacKernel;
      };
    }
  | "cr0"
  | "cr1"
  | "cr0_two_way"
  | "cr1_two_way";
/**
 * Why a historical origin was left out of one direct forecast fit.
 */
export type DirectExclusion =
  "out_of_range" | "missing_label" | "missing_filing" | "invalid_slot" | "published" | "missing_predictor";
/**
 * Determinants switched between the two years in the requested sequence.
 */
export type OutputFactor = "technology" | "final_demand" | "level" | "mix" | "destination";
/**
 * Form of the two-period decomposition.
 */
export type OutputDecomposition = "additive" | "multiplicative";
/**
 * Which links to attenuate when measuring hypothetical extraction losses.
 */
export type ExtractionMode = "complete" | "backward" | "forward" | "partial";
/**
 * Continuous location-scale families estimated by maximum likelihood.
 */
export type DistributionFamily = "normal" | "student_t";
/**
 * Design used to estimate a vector of coefficients.
 */
export type LinearDesign = "with_intercept" | "through_origin" | "absorbed" | "instrumented";
/**
 * Reference law and adjustment applied to the Diebold–Mariano statistic.
 */
export type ForecastAdjustment = "hln" | "asymptotic";
/**
 * Frequency of the fiscal ordinal grid used to calculate forecast horizons.
 */
export type ForecastFrequency = "quarterly" | "monthly";
/**
 * Loss used to compare pairs of predictions on their common sample.
 */
export type ForecastLoss = "absolute" | "squared";
/**
 * Version of each outcome to use for scoring.
 */
export type ReleasePolicy = "first" | "latest";
/**
 * Diagnostic for a prediction set outside the common evaluation sample.
 */
export type ForecastExclusion = "incomplete" | "failed" | "superseded" | "unmatured" | "actual_unavailable";
/**
 * Unit-variance shock density used for fitting and prediction.
 */
export type VolatilityDistribution = "normal" | "student_t";
/**
 * Location of the conditional return distribution.
 */
export type VolatilityMean = "zero" | "constant";
/**
 * Variance recursion driven by the last standardized shock and variance.
 */
export type GarchModel = "garch" | "egarch";
/**
 * Weight on the vector of sample mean moments.
 */
export type GmmWeighting = "identity" | "two_stage" | "two_step";
/**
 * Position relative to the mean backward and forward linkage among active sectors.
 */
export type Linkage = "key" | "backward" | "forward" | "independent" | "inactive";
/**
 * Error control across a prespecified family of hypotheses.
 */
export type PValueAdjustment = "romano_wolf" | "holm" | "bonferroni" | "benjamini_hochberg" | "benjamini_yekutieli";
/**
 * Relationship of the true tail probability to a published table endpoint.
 */
export type KpssBound = "below" | "above";
/**
 * Deterministic component permitted by the stationary null.
 */
export type KpssRegression = "constant" | "trend";
/**
 * Joint interpretation of the ADF unit-root and KPSS stationarity nulls.
 */
export type StationarityEvidence =
  "level_stationary" | "trend_stationary" | "nonstationary" | "conflicting" | "inconclusive";
/**
 * Estimator or frozen forecasts for a replay.
 */
export type RiskModel =
  | "historical"
  | {
      garch: GarchSpec;
    }
  | {
      external: RiskForecast[];
    };
/**
 * Row exclusion or cell-level unavailability in a dated sample.
 */
export type SampleReason =
  | "outside_peers"
  | "after_data_cutoff"
  | "not_released"
  | "superseded"
  | "missing_period"
  | "missing_value"
  | "missing_current";

/**
 * Lagged differences and deterministic terms for a Dickey–Fuller test.
 */
export interface AdfSpec {
  /**
   * Number of lagged first differences. Zero gives ordinary Dickey–Fuller.
   */
  lags: number;
  /**
   * Deterministic terms to include alongside the lagged level.
   */
  regression: AdfRegression;
}
/**
 * Unit-root statistic, asymptotic probability and finite-sample critical values.
 */
export interface AdfTest {
  /**
   * MacKinnon finite-sample 10% critical value. Reject below this value.
   */
  critical_10pct: number;
  /**
   * MacKinnon finite-sample 1% critical value. Reject below this value.
   */
  critical_1pct: number;
  /**
   * MacKinnon finite-sample 5% critical value. Reject below this value.
   */
  critical_5pct: number;
  /**
   * Number of lagged first differences fitted.
   */
  lags: number;
  /**
   * Regression observations after losing one level and the requested lags.
   */
  n_obs: number;
  /**
   * Approximate MacKinnon asymptotic left-tail probability under the unit root.
   */
  p_value: number;
  /**
   * Deterministic terms used in the fit and both distribution approximations.
   */
  regression: AdfRegression;
  /**
   * Lagged-level coefficient divided by its classical OLS standard error.
   */
  statistic: number;
}
/**
 * Anderson-Rubin test result for a specified structural effect.
 */
export interface ArTest {
  /**
   * Reduced-form residual degrees of freedom for a classical F test only.
   */
  denominator_df?: number | null;
  /**
   * Number of excluded instruments, also the F numerator or chi-square degrees of freedom.
   */
  df: number;
  /**
   * Reference law for the reported statistic.
   */
  law: TestLaw;
  /**
   * Retained observations after any singleton pruning.
   */
  n_obs: number;
  /**
   * Hypothesized outcome change per treatment unit. Absent for first-stage relevance.
   */
  null?: number | null;
  /**
   * Upper-tail probability under the stated law, absent when the test is unavailable.
   */
  p_value?: number | null;
  /**
   * F or Wald statistic, absent when its covariance cannot support the restrictions.
   */
  statistic?: number | null;
  /**
   * Reason a valid design has no estimable test statistic or p-value.
   */
  unavailable?: string | null;
}
/**
 * Lag count and fitted degrees of freedom for the ARCH diagnostic.
 */
export interface ArchLmSpec {
  /**
   * Parameters fitted in the model that generated the residuals. Defaults to zero.
   */
  fit_df?: number;
  /**
   * Number of consecutive squared residual lags, at least one.
   */
  lags: number;
}
/**
 * Test for predictable conditional variance using lagged squared residuals.
 */
export interface ArchLmTest {
  /**
   * First-stage parameter count subtracted from the LM multiplier.
   */
  fit_df: number;
  /**
   * Lag count and chi-squared reference degrees of freedom.
   */
  lags: number;
  /**
   * Auxiliary regression rows after removing the lagged prefix.
   */
  n_obs: number;
  /**
   * Upper-tail chi-squared probability under no ARCH effects.
   */
  p_value: number;
  /**
   * Fraction of variation in squared residuals explained by their lags.
   */
  r_squared: number;
  /**
   * Auxiliary R² times the adjusted observation count.
   */
  statistic: number;
}
/**
 * Prior out-of-sample predictions for single-date combination weighting.
 */
export interface ArchivedForecast {
  /**
   * Frozen predictions for these models without later realized outcomes.
   */
  forecasts: ForecastPoint[];
  /**
   * Fiscal decision that originally produced the forecasts.
   */
  schedule: ForecastSchedule;
}
/**
 * One frozen point prediction or an explicit failed attempt.
 */
export interface ForecastPoint {
  /**
   * ID of the issuer and target release already available at issue.
   */
  base_id?: string | null;
  /**
   * Fiscal ordinal of that base. Supply together with `base_id` and `steps`.
   */
  base_period?: number | null;
  /**
   * True if the submitted quantiles crossed, including when the endpoints were
   * suppressed. Defaults to false. Raw inverted levels are also counted.
   */
  crossed?: boolean;
  /**
   * Issue day since 1970-01-01, at or before the common cutoff.
   */
  issued: number;
  /**
   * Inclusive lower endpoint. Supply both bounds or neither. A valid P10/P90 pair supplies coverage when omitted.
   */
  lower?: number | null;
  /**
   * Model name from the evaluation specification, unique within each scheduled comparison.
   */
  model: string;
  /**
   * Optional predictive 10th percentile in target units.
   */
  p10?: number | null;
  /**
   * Optional predictive median in target units.
   */
  p50?: number | null;
  /**
   * Optional predictive 90th percentile in target units.
   */
  p90?: number | null;
  /**
   * Nonblank reason for a failed fit. Must be absent when a forecast was supplied.
   */
  reason?: string | null;
  /**
   * Stable identifier of the comparison this prediction belongs to.
   */
  schedule_id: string;
  /**
   * Fiscal steps from the observable reporting base at issue to the target.
   * A count alone does not establish eligibility for inference.
   */
  steps?: number | null;
  /**
   * Inclusive finite upper interval endpoint, at least as large as the lower endpoint.
   */
  upper?: number | null;
  /**
   * Finite point forecast in the target units. Absent only for a failed attempt.
   */
  value?: number | null;
}
/**
 * One expected comparison across all requested models, including missing attempts.
 */
export interface ForecastSchedule {
  /**
   * Comparable group for equal-issuer aggregation.
   */
  cohort: string;
  /**
   * Inclusive information cutoff in days since 1970-01-01, strictly before the decision.
   */
  cutoff: number;
  /**
   * Decision day since 1970-01-01. Must precede the first release for a proposed forecast.
   */
  decision: number;
  /**
   * Stable, unique identifier shared by the forecasts at this information cutoff.
   */
  id: string;
  /**
   * Entity identifier used to match forecasts with released actuals.
   */
  issuer: string;
  /**
   * Fiscal decision ordinal. Use the original target ordinal for a post-close decision.
   */
  origin: number;
  /**
   * Last day of the origin period, in whole days since 1970-01-01.
   */
  origin_end: number;
  /**
   * Target fiscal ordinal on the calendar specified by frequency.
   */
  period: number;
  /**
   * Last day of the target fiscal period, in whole days since 1970-01-01.
   */
  period_end: number;
  /**
   * Scenario name. Conditional paths are scored separately from baseline forecasts.
   */
  scenario: string;
  /**
   * Recurring update label distinguishing successive estimates of a realization.
   */
  slot: string;
  /**
   * Nonblank series key including reporting basis.
   */
  target: string;
  /**
   * Unit of forecasts, actuals and signed errors for this series.
   */
  unit: string;
}
/**
 * A frozen quarterly equation selected by BIC on one common sample.
 */
export interface ArdlFit {
  /**
   * Slopes in original outcome units per unit of each term.
   */
  coefficients: number[];
  /**
   * Quarters in the training window missing an outcome, driver or required lag.
   */
  excluded: number[];
  /**
   * First stable candidate attaining the lowest BIC.
   */
  order: ArdlOrder;
  /**
   * Full design rank including intercept and season indicators.
   */
  rank: number;
  /**
   * Chronological fiscal ordinals and one-step observed-minus-fitted innovations.
   */
  residuals: [number, number][];
  /**
   * Diagnostics in the requested order on the same retained quarters.
   */
  scores: ArdlScore[];
  /**
   * Requested drivers, seasonality and candidate order grid.
   */
  spec: ArdlSpec;
  /**
   * Companion spectral radius of the selected outcome dynamics.
   */
  spectral_radius: number;
  /**
   * Intercept, outcome lags, drivers by lag then column and optional season indicators.
   */
  terms: string[];
}
/**
 * One autoregressive distributed lag candidate. Every equation has a constant.
 */
export interface ArdlOrder {
  /**
   * Number of previous quarterly outcomes, zero for no autoregression.
   */
  p: number;
  /**
   * Last lag of each driver, zero for contemporaneous inputs only.
   */
  q: number;
}
/**
 * Common-sample fit diagnostics, including unstable candidates.
 */
export interface ArdlScore {
  /**
   * Gaussian BIC, including the estimated innovation variance in the penalty.
   */
  bic: number;
  /**
   * Outcome and driver lag counts.
   */
  order: ArdlOrder;
  /**
   * Largest inverse root modulus of the autoregressive polynomial.
   */
  spectral_radius: number;
  /**
   * Whether the autoregressive terms permit a stationary recursion.
   */
  stable: boolean;
}
/**
 * A common set of drivers and a predeclared grid of lag orders.
 */
export interface ArdlSpec {
  /**
   * Distinct driver names in column order at each lag. Include at least one.
   */
  names: string[];
  /**
   * Unique candidates in tie-breaking order. At least one stable fit is required.
   */
  orders: ArdlOrder[];
  /**
   * Include Q2, Q3 and Q4 indicators. Periods divisible by four are fiscal Q1.
   */
  seasonal?: boolean;
}
/**
 * Conditional estimates, root diagnostics and forecasts in original units.
 */
export interface ArimaFit {
  /**
   * Conditional Gaussian AIC, counting the variance as a fitted parameter.
   */
  aic: number;
  /**
   * Largest inverse root modulus of the stationary AR polynomial, zero for p = 0.
   */
  ar_radius: number;
  /**
   * Conditional Gaussian BIC on the same sample and parameter count as AIC.
   */
  bic: number;
  /**
   * Unrestricted BIC by candidate AR order, including unstable candidates.
   * Empty when selection is disabled. An unidentified candidate fails the search.
   */
  bic_by_order: number[];
  /**
   * Optional constant in differenced units, followed by dimensionless AR
   * and positive-sign MA coefficients, each block in increasing lag order.
   */
  coefficients: number[];
  /**
   * Forecast error variances in squared original units, conditional on fixed
   * coefficients and past innovations. Parameter uncertainty is excluded.
   */
  forecast_variance: number[];
  /**
   * Conditional means for steps one through horizon in original series units.
   */
  forecasts: number[];
  /**
   * One-step residuals from zero-based input row d + requested p onward.
   */
  innovations: number[];
  /**
   * Attempted damped steps of the retained nonlinear fit, zero for linear fits.
   */
  iterations: number;
  /**
   * Largest inverse root modulus of the invertible MA polynomial, zero for q = 0.
   */
  ma_radius: number;
  /**
   * Number of innovations scored, equal to input length minus d and requested p.
   */
  nobs: number;
  /**
   * Selected AR order. Equal to the requested order for a fixed fit.
   */
  p: number;
  /**
   * Requested orders, deterministic term, selection policy and horizon.
   */
  spec: ArimaSpec;
  /**
   * Conditional innovation sum of squares divided by nobs, in squared units.
   */
  variance: number;
}
/**
 * Non-seasonal model for x, the series after d ordinary differences.
 * The equation is `x[t] = c + Σ φ[j] x[t−j] + e[t] + Σ θ[j] e[t−j]`.
 */
export interface ArimaSpec {
  /**
   * Ordinary differencing order, zero, one or two.
   */
  d: number;
  /**
   * Positive number of future periods to forecast in original levels.
   */
  horizon: number;
  /**
   * Estimate an additive constant c in the differenced equation. With
   * one difference the long-run drift per period is c divided by 1 − Σ φ.
   */
  intercept: boolean;
  /**
   * AR order, or the largest candidate AR order when selecting by BIC.
   */
  p: number;
  /**
   * Moving-average order. Zero uses linear least squares.
   */
  q: number;
  /**
   * Compare orders zero through p on identical response rows, choosing the
   * stationary AR fit with lowest BIC. Requires q equal to zero.
   */
  select_p: boolean;
}
/**
 * Fixed margins of a square industry table in a common monetary unit.
 */
export interface BalanceAccounts {
  /**
   * Final uses, subtracted from gross output to set intermediate sales.
   */
  final_demand: number[];
  /**
   * Nonnegative gross output per sector.
   */
  output: number[];
  /**
   * Primary inputs, subtracted from gross output to set intermediate purchases.
   */
  value_added: number[];
}
/**
 * Balanced flows, scaling and convergence diagnostics.
 */
export interface BalanceFit {
  /**
   * Difference between balanced and prior flow in each cell.
   */
  adjustments: number[][];
  /**
   * Cumulative column factors, inverted on negative flows under GRAS.
   */
  column_factors: number[];
  /**
   * Achieved purchases less targeted purchases in table units.
   */
  column_residuals: number[];
  /**
   * Required purchases, including those derived from accounts.
   */
  column_targets: number[];
  /**
   * Purchaser labels.
   */
  columns: string[];
  /**
   * Completed sweeps. Zero indicates the prior already satisfied both margins.
   */
  iterations: number;
  /**
   * Largest absolute residual scaled by the larger of gross flows and absolute target.
   */
  max_error: number;
  /**
   * Scaling rule used.
   */
  method: BalanceMethod;
  /**
   * Cumulative row factors, inverted on negative flows under GRAS.
   */
  row_factors: number[];
  /**
   * Achieved sales less targeted sales in table units.
   */
  row_residuals: number[];
  /**
   * Required sales totals, including those derived from accounts.
   */
  row_targets: number[];
  /**
   * Supplier labels.
   */
  sectors: string[];
  /**
   * Balanced matrix with unchanged structural zeros.
   */
  transactions: number[][];
}
/**
 * Labelled transaction table, target margins and balancing method.
 */
export interface BalanceSpec {
  /**
   * Optional fixed accounts in sector order, mutually exclusive with direct margins.
   */
  accounts?: BalanceAccounts | null;
  /**
   * Intermediate purchase totals in column order. Omit when supplying accounts.
   */
  column_targets?: number[];
  /**
   * Distinct purchaser labels. Omit to reuse the supplier order.
   */
  columns?: string[] | null;
  /**
   * Positive limit on complete row and column sweeps, default 1,000.
   */
  max_iterations?: number | null;
  /**
   * Scaling rule. Defaults to nonnegative RAS.
   */
  method?: BalanceMethod;
  /**
   * Intermediate sales totals in row order. Omit when supplying accounts.
   */
  row_targets?: number[];
  /**
   * Distinct supplier labels in matrix row order.
   */
  sectors: string[];
  /**
   * Relative margin tolerance in (0, 1), default 1e-10.
   */
  tolerance?: number | null;
  /**
   * Prior flows with supplier rows and purchaser columns. All zeros are structural.
   */
  transactions: number[][];
}
/**
 * Discounted values, optimal decisions and a Bellman residual.
 */
export interface BellmanFit {
  /**
   * Action names indexed by the policy.
   */
  actions: string[];
  /**
   * Completed value updates or policy evaluations, excluding the final residual check.
   */
  iterations: number;
  /**
   * Iteration used to compute the values and policy.
   */
  method: BellmanMethod;
  /**
   * Zero-based greedy action index per state. Exact ties favor the first available action.
   */
  policy: number[];
  /**
   * Maximum absolute difference between a value and its optimal one-step update.
   */
  residual: number;
  /**
   * State names in value, policy and transition order.
   */
  states: string[];
  /**
   * Flat row-major n × n transition probabilities under the selected actions.
   */
  transition: number[];
  /**
   * Estimated maximal discounted sum of rewards for each initial state.
   */
  values: number[];
}
/**
 * State and action labels, transition probabilities, rewards and discount factor.
 */
export interface BellmanSpec {
  /**
   * Nonempty, unique labels for the k actions in tie-breaking order.
   */
  actions: string[];
  /**
   * One-period discount factor in [0, 1).
   */
  discount: number;
  /**
   * Boolean n × k mask, true when the action is available in the current state.
   */
  feasible: boolean[];
  /**
   * Positive limit on value updates or policy evaluations.
   */
  max_iterations: number;
  /**
   * Choose simultaneous value updates or Howard policy iteration.
   */
  method: BellmanMethod;
  /**
   * Finite n × k one-period rewards in common units. Infeasible entries are ignored.
   */
  rewards: number[];
  /**
   * Nonempty, unique labels for the n states in current and next-state order.
   */
  states: string[];
  /**
   * Positive finite upper bound on the absolute Bellman residual in reward units.
   */
  tolerance: number;
  /**
   * Probabilities in n × k × n order by current state, action and next state.
   * Feasible rows must sum to one within 1e−12 and remain contractive after
   * discounting. Infeasible rows must contain only zeros.
   */
  transitions: number[];
}
/**
 * A named combination evaluated after the constituent models.
 */
export interface Blend {
  /**
   * Output model key distinct from every input model.
   */
  name: string;
  /**
   * Components, weighting scheme and estimation window.
   */
  spec: Combination;
}
/**
 * Models combined on the same target, horizon, update slot and outcome convention.
 */
export interface Combination {
  /**
   * Combine full predictive samples by their probability masses. Defaults to false.
   */
  distribution?: boolean;
  /**
   * Rule for the point estimate and, when requested, the empirical mixture.
   */
  method: CombinationMethod;
  /**
   * At least two distinct component names in the desired reporting order.
   */
  models: string[];
  /**
   * Positive number of latest complete matched decisions. Defaults to eight.
   */
  window?: number;
}
/**
 * Bootstrap inference for every coefficient, flattened in quantile then coefficient order.
 *
 * Uncertainty is absent if fewer than two draws succeed or more than 5% fail.
 * Intervals are pointwise. They do not provide simultaneous coverage across terms.
 */
export interface BootstrapFit {
  /**
   * Distinct resampling groups, absent for independent rows.
   */
  cluster_count?: number | null;
  /**
   * Number of failed fits omitted from every coefficient's distribution.
   */
  failed: number;
  /**
   * Requested central coverage probability.
   */
  level: number;
  /**
   * Lower interpolated percentiles in coefficient units.
   */
  lower?: number[] | null;
  /**
   * Number of attempted draws, including failures.
   */
  replications: number;
  /**
   * Initial seed used for all requested terms.
   */
  seed: number;
  /**
   * Sample deviations of successful estimates, in coefficient units.
   */
  std_errors?: number[] | null;
  /**
   * Upper interpolated percentiles in coefficient units.
   */
  upper?: number[] | null;
  /**
   * Limitations from small group counts, failed draws or suppressed inference.
   */
  warnings: string[];
}
/**
 * Pointwise percentile intervals from resampling observations or independent groups.
 */
export interface BootstrapSpec {
  /**
   * One group code per input row. Draw whole groups with replacement, or omit for independent rows.
   */
  clusters?: number[] | null;
  /**
   * Central interval coverage as a fraction in (0, 1), default 0.95.
   */
  level?: number;
  /**
   * Attempted resamples, at least two. Defaults to 999. Failed draws are never replaced.
   */
  replications?: number;
  /**
   * Explicit unsigned seed for a reproducible stream of resampling indices.
   */
  seed: number;
}
/**
 * Evidence for one slot-specific bridge, including unsupported equations.
 */
export interface BridgeEquation {
  /**
   * Intercept, lag slope and, if present, monthly predictor slope in that order.
   */
  coefficients: number[];
  /**
   * Monthly series supplying the predictor.
   */
  indicator: string;
  /**
   * Released target lag in quarters, absent if neither of the prior two is known.
   */
  lag?: number | null;
  /**
   * Visibility of months one through three of the target quarter.
   */
  mask: boolean[];
  /**
   * Explanation of an unavailable estimate.
   */
  reason?: string | null;
  /**
   * Predictor in aggregate units or decimal growth. No visible month gives a lag-only fit.
   */
  signal?: number | null;
  /**
   * Release IDs of the lagged target and contributing monthly observations.
   */
  source_ids: string[];
  /**
   * IDs of historical labels, lagged targets and contributing monthly observations.
   */
  training_ids: string[];
  /**
   * Retained historical response quarters, in chronological order.
   */
  training_periods: number[];
  /**
   * Point estimate in quarterly target units, absent for unavailable equations.
   */
  value?: number | null;
}
/**
 * A released component or the median of its eligible bridge equations.
 */
export interface BridgeEstimate {
  /**
   * Individual bridge results, empty when the outcome is known.
   */
  equations: BridgeEquation[];
  /**
   * ID of the released quarterly outcome, absent for estimates.
   */
  observed_id?: string | null;
  /**
   * Target quarter ordinal.
   */
  period: number;
  /**
   * Diagnostic when the quarterly series could not be estimated.
   */
  reason?: string | null;
  /**
   * Name of the quarterly economic series.
   */
  target: string;
  /**
   * Update when both cutoffs and all intermediate estimates are supported.
   */
  update?: BridgeUpdate | null;
  /**
   * Diagnostic when a requested update could not be reconciled.
   */
  update_reason?: string | null;
  /**
   * Latest visible outcome or median estimate in quarterly series units.
   */
  value?: number | null;
}
/**
 * Sequential decomposition of a change in the same quarterly target.
 * The old training cutoff is held through the news step. A change of
 * visible months uses the corresponding historical slot under that cutoff.
 */
export interface BridgeUpdate {
  /**
   * New slot with newly released predictors and the prior training cutoff.
   */
  after_news: number;
  /**
   * Old slot with only revisions of already visible predictor releases.
   */
  after_revisions: number;
  /**
   * New estimate after allowing newly matured or revised training labels.
   */
  current: number;
  /**
   * Change due to new observations and moving to the new release slot.
   */
  news: number;
  /**
   * Estimate at the previous information cutoff.
   */
  prior: number;
  /**
   * Remaining change from refreshing the training sample.
   */
  refit: number;
  /**
   * Change due to predictor revisions in target units.
   */
  revision: number;
}
/**
 * A quarterly equation using one indicator and a released lag of its target.
 */
export interface BridgeRule {
  /**
   * Level aggregation over the visible months in each vintage.
   */
  aggregation: Aggregation;
  /**
   * Compute decimal growth after aggregating the same months of both quarters.
   * Requires a positive prior aggregate. Leave false for an indicator in rates.
   */
  growth: boolean;
  /**
   * Monthly level series supplying the additional predictor.
   */
  indicator: string;
  /**
   * Quarterly macro series in the release archive, in its original units.
   */
  target: string;
  /**
   * Three positive relative monthly weights for an average, equal when absent.
   */
  weights?: number[] | null;
}
/**
 * Classical test of regression stability across a specified split.
 */
export interface ChowTest {
  /**
   * Residual degrees of freedom across both separate fits.
   */
  denominator_df: number;
  /**
   * Number of tested coefficients, including the intercept if fitted.
   */
  df: number;
  /**
   * Number of observations in the pooled fit.
   */
  n_obs: number;
  /**
   * Upper-tail probability under coefficient stability.
   */
  p_value: number;
  /**
   * First zero-based row in the second segment.
   */
  split: number;
  /**
   * Classical F statistic comparing the pooled and separate regressions.
   */
  statistic: number;
}
/**
 * Evidence available when the combination weights were frozen.
 */
export interface CombinationFit {
  /**
   * Matched decision days since 1970-01-01 retained in ascending order.
   */
  decisions: number[];
  /**
   * Incomplete, immature or older decision days excluded from the window.
   */
  excluded: number[];
  /**
   * Component order shared by the weights and the historical losses.
   */
  models: string[];
  /**
   * Mean squared errors in squared target units, empty without paired history.
   */
  mse: number[];
  /**
   * Explanation when the matched window is too short for the requested rule.
   */
  reason?: string | null;
  /**
   * Nonnegative weights summing to one, empty for an unavailable fit.
   */
  weights: number[];
}
/**
 * Pair counts, autocorrelations, serial-dependence test and long-run covariance.
 */
export interface CorrelogramFit {
  /**
   * Primary autocovariances divided by the lag-zero value.
   */
  acf: number[];
  /**
   * Primary series lag products divided by N, starting at lag zero.
   */
  autocovariance: number[];
  /**
   * Maximum included lag in the long-run covariance.
   */
  bandwidth: number;
  /**
   * Correlation of `y[t]` with `other[t − h]` for h from −max_lag to
   * +max_lag, absent when no second series was supplied.
   */
  cross_correlation?: number[] | null;
  /**
   * Whether sample means were removed before computing lag products.
   */
  demean: boolean;
  /**
   * Nominal chi-squared degrees of freedom, equal to max_lag minus fit_df.
   */
  df: number;
  /**
   * Weight function used for the long-run covariance.
   */
  kernel: HacKernel;
  /**
   * Ljung–Box statistic for zero autocorrelation through the requested lag.
   * Unavailable for a series with calendar gaps.
   */
  ljung_box?: number | null;
  /**
   * Symmetric HAC matrix in series order (primary, then optional second).
   * Uses divisor N, no prewhitening and no small-sample correction.
   */
  long_run_covariance: number[][];
  /**
   * Number N of observed dates, the common divisor of all lag moments.
   */
  n_obs: number;
  /**
   * Upper-tail chi-squared probability, absent when the test is unavailable.
   */
  p_value?: number | null;
  /**
   * Yule–Walker partial correlations, starting with one at lag zero.
   */
  pacf: number[];
  /**
   * Exact calendar pairs at lags zero through the requested order.
   */
  pair_counts: number[];
  /**
   * Reason for an unavailable test, absent for consecutive observations.
   */
  unavailable?: string | null;
}
/**
 * Period alignment, dependence lags and long-run covariance options.
 */
export interface CorrelogramSpec {
  /**
   * Largest included HAC lag, from zero through N − 1, independent of `max_lag`.
   */
  bandwidth: number;
  /**
   * Subtract each series' full-sample mean. False assumes known zero means.
   */
  demean: boolean;
  /**
   * Number of fitted parameters subtracted from the Ljung–Box order.
   * Must be strictly smaller than `max_lag`.
   */
  fit_df: number;
  /**
   * Symmetric lag window for the long-run covariance estimate.
   */
  kernel: HacKernel;
  /**
   * Largest reported positive lag and Ljung–Box order, from one through N − 1.
   */
  max_lag: number;
  /**
   * Optional finite second series aligned row for row with the primary one.
   */
  other?: number[] | null;
  /**
   * Unique signed integer dates in input order. Omit for consecutive rows.
   */
  periods?: number[] | null;
}
/**
 * Stability test from cumulative regression residuals.
 */
export interface CusumTest {
  /**
   * Number of observations in the fitted regression.
   */
  n_obs: number;
  /**
   * Asymptotic upper-tail probability for a two-sided Brownian bridge.
   */
  p_value: number;
  /**
   * Maximum absolute cumulative residual divided by the residual
   * standard error times the square root of the sample size.
   */
  statistic: number;
}
/**
 * Equally weighted mean across valid dates and a pointwise test of zero.
 */
export interface DateMean {
  /**
   * Mean divided by sample deviation without annualization, when resolved.
   */
  information_ratio?: number | null;
  /**
   * Lower normal confidence bound in mean units.
   */
  lower?: number | null;
  /**
   * Mean in the original units, absent if there were no valid dates.
   */
  mean?: number | null;
  /**
   * Count of decision dates with a valid estimate.
   */
  n_dates: number;
  /**
   * Asymptotic two-sided standard normal probability.
   */
  p_value?: number | null;
  /**
   * Mean divided by HAC standard error, when supported.
   */
  statistic?: number | null;
  /**
   * Sample standard deviation over dates, absent with fewer than two.
   */
  std_dev?: number | null;
  /**
   * Bartlett HAC standard error of the mean with no degrees-of-freedom correction.
   */
  std_error?: number | null;
  /**
   * Reason for withholding inference, absent when the test is supported.
   */
  unavailable?: string | null;
  /**
   * Upper normal confidence bound in mean units.
   */
  upper?: number | null;
}
/**
 * A decision and the information available to it.
 */
export interface Decision {
  /**
   * Inclusive information cutoff, strictly before the decision day.
   */
  cutoff: number;
  /**
   * Decision day since 1970-01-01.
   */
  decision: number;
  /**
   * Unique offsets from the origin. Zero means a nowcast or post-close estimate.
   */
  horizons: number[];
  /**
   * Unique decision ID.
   */
  id: string;
  /**
   * Fiscal quarter of the decision, or the closed quarter for pre-release estimates.
   */
  origin: number;
  /**
   * Closing day of the origin quarter, measured since 1970-01-01.
   */
  period_end: number;
  /**
   * Earlier snapshot of this origin to attribute nowcast revisions against.
   */
  previous_cutoff?: number | null;
  /**
   * Recurring decision slot. Compare only matching slots across quarters.
   */
  slot: string;
}
/**
 * Evidence shared by forecasts made at one decision.
 */
export interface DecisionResult {
  /**
   * Empirical association between aligned macro and borrower innovations.
   */
  dependence?: ResidualDependence | null;
  /**
   * Estimation evidence for successful models.
   */
  fits: ForecastFit[];
  /**
   * Original decision ID.
   */
  id: string;
  /**
   * IDs of the membership records active at this cutoff.
   */
  membership_ids: string[];
  /**
   * Conditional estimates for incomplete macro quarters.
   */
  nowcast?: NowcastFit | null;
  /**
   * Baseline and restricted paths used for projection.
   */
  paths: MacroPath[];
  /**
   * Stable IDs of the latest visible snapshot. Historical versions used by
   * direct fits are recorded separately in each fit's `direct.release_ids`.
   */
  source_ids: string[];
  /**
   * Selected original quarterly release indices in stable series order.
   */
  source_rows: number[];
  /**
   * Start quarter of the estimation window before lag losses.
   */
  start: number;
  /**
   * Missing inputs or model failures that limited the forecast.
   */
  warnings: string[];
}
/**
 * Sample diagnostic for the assumed independence of future macro and borrower shocks.
 * A small historical correlation does not establish independence.
 */
export interface ResidualDependence {
  /**
   * Largest absolute contemporaneous correlation, absent when all pairs are undefined.
   */
  max_absolute_correlation?: number | null;
  /**
   * Number of common training quarters used for every correlation.
   */
  observations: number;
  /**
   * Number of borrower and macro column pairs with defined Pearson correlation.
   */
  pairs: number;
}
/**
 * Reproducible fit evidence shared across forecast horizons and scenarios.
 */
export interface ForecastFit {
  /**
   * Frozen autoregressive fit for projections with later driver information.
   */
  ardl?: ArdlFit | null;
  /**
   * Point estimates, quantile-major for direct percentile forecasts.
   */
  coefficients: number[];
  /**
   * Historical feature vintages and labels, present only for direct quantile fits.
   */
  direct?: DirectEvidence | null;
  /**
   * Training periods omitted due to unavailable lags or outcomes.
   */
  excluded: number[];
  /**
   * Forecast horizon for direct horizon-specific fits.
   */
  horizon?: number | null;
  /**
   * Recovered static intercepts for retained issuers only.
   */
  intercepts: {
    [k: string]: number;
  };
  /**
   * Focal name for individual fits, absent for a pooled sample.
   */
  issuer?: string | null;
  /**
   * Distinct retained issuers in a panel fit.
   */
  issuer_count?: number | null;
  /**
   * Estimator producing the terms.
   */
  model: string;
  /**
   * Number of retained estimation records.
   */
  observations: number;
  /**
   * Selected lag design and BIC values, for dynamic regressions.
   */
  orders: ArdlScore[];
  /**
   * Distinct retained quarters in a panel fit.
   */
  period_count?: number | null;
  /**
   * Largest companion root magnitude for a dynamic fit.
   */
  spectral_radius?: number | null;
  /**
   * Standard errors in coefficient order. Empty when unavailable, with null
   * entries for zero or numerically unresolved panel standard errors.
   */
  std_errors: (number | null)[];
  /**
   * Name of the modeled series.
   */
  target: string;
  /**
   * Coefficient names in fitted order.
   */
  terms: string[];
  /**
   * Diagnostic messages from the fit.
   */
  warnings: string[];
}
/**
 * Original release evidence for a direct quantile fit.
 *
 * Training columns follow retained origins in chronological order. Source
 * positions are zero-based indices into this fit's `release_ids`, so moving
 * releases in the input archive does not change the evidence.
 */
export interface DirectEvidence {
  /**
   * Original zero-based calendar indices retained for estimation and bootstrap groups.
   */
  calendar_rows: number[];
  /**
   * Current feature positions in fitted term order, excluding the intercept.
   */
  current: number[];
  /**
   * Filing setting the current cutoff, absent for calendar-offset alignment.
   */
  current_filing?: number | null;
  /**
   * Inclusive historical information cutoffs in days since 1970-01-01.
   */
  cutoffs: number[];
  /**
   * Reconstructed decision days since 1970-01-01.
   */
  decisions: number[];
  /**
   * Reason by original calendar index, null for retained and current or future origins.
   */
  exclusions: (DirectExclusion | null)[];
  /**
   * Historical feature positions by row, in term order excluding the intercept.
   */
  features: number[][];
  /**
   * Historical filing positions setting the cutoffs, absent for calendar-offset alignment.
   */
  filings?: number[] | null;
  /**
   * Label positions selected at the current fitting cutoff, one per retained origin.
   */
  labels: number[];
  /**
   * Fiscal ordinals of retained training origins.
   */
  origins: number[];
  /**
   * Distinct stable quarterly release IDs in first-use order.
   */
  release_ids: string[];
}
/**
 * Ragged quarterly observations and estimates ordered by quarter then series.
 */
export interface NowcastFit {
  /**
   * Row-major joint sample covariance in products of series units, conditional
   * on each current contributing equation's month positions and target lag.
   * Known components have zero variance. Absent for inadequate aligned history.
   */
  covariance?: number[] | null;
  /**
   * Last quarter of each historical forecast block in the error sample.
   */
  error_periods: number[];
  /**
   * Number of prior complete, matured out-of-sample error vectors.
   */
  errors: number;
  /**
   * Last quarters excluded from error estimation because at least one pending
   * component lacked a comparable fit or an eligible matured first release.
   */
  excluded_error_periods: number[];
  /**
   * Estimates or observations in original series units, null if unavailable.
   */
  means: (number | null)[];
  /**
   * Explanation when joint uncertainty is unavailable.
   */
  reason?: string | null;
  /**
   * Source and equation diagnostics in the order of the means.
   */
  rows: BridgeEstimate[];
}
/**
 * Joint quarterly moments at fixed fitted parameters for a base or scenario path.
 */
export interface MacroPath {
  /**
   * Equation rows, each with an intercept then driver slopes from lag one onward.
   */
  coefficients: number[];
  /**
   * Joint row-major covariance on the two stacked mean axes, in products of driver units.
   */
  covariance: number[];
  /**
   * First fiscal quarter ordinal. Includes all pending quarters through the decision quarter.
   */
  first: number;
  /**
   * True because forecast uncertainty excludes parameter estimation error.
   */
  fixed_parameters: boolean;
  /**
   * Row-major covariance of one quarterly innovation, using the ML divisor.
   */
  innovation_covariance: number[];
  /**
   * Fitted innovations, oldest quarter first then driver, through the last common release.
   */
  innovations: number[];
  /**
   * Lag order selected by common-window Schwarz BIC.
   */
  lags: number;
  /**
   * Driver means in original units, by ascending quarter and then driver,
   * through the last requested forecast quarter. Later restrictions affect
   * the joint moments but only their diagnostics extend past this axis.
   */
  mean: number[];
  /**
   * Number of fitted innovation rows after losing the initial lags.
   */
  n_obs: number;
  /**
   * Scenario key, with "base" identifying the unrestricted moments.
   */
  name: string;
  /**
   * Driver labels in the same order within each quarter.
   */
  names: string[];
  /**
   * Jointly applied restrictions in input order. Empty for the base case.
   */
  restrictions: RestrictionResult[];
  /**
   * Largest absolute companion root, strictly less than one.
   */
  spectral_radius: number;
}
/**
 * Realized restriction, including the absolute target and the remaining discrepancy.
 */
export interface RestrictionResult {
  /**
   * Original unrestricted driver mean.
   */
  base: number;
  /**
   * Conditional driver mean after applying all restrictions jointly.
   */
  conditioned: number;
  /**
   * Restricted fiscal quarter ordinal.
   */
  period: number;
  /**
   * Conditional mean minus the absolute target in driver units.
   */
  residual: number;
  /**
   * Input assumption with its unit, horizon, interpretation and uncertainty.
   */
  restriction: Restriction;
  /**
   * Absolute restricted value after resolving any additive change.
   */
  target: number;
}
/**
 * Hard or noisy guidance for one driver and fiscal quarter.
 */
export interface Restriction {
  /**
   * Exact driver label in the quarterly system.
   */
  driver: string;
  /**
   * Number of fiscal quarters from the decision quarter, zero for the current quarter.
   */
  horizon: number;
  /**
   * If true, add the value to the unrestricted mean at this coordinate.
   */
  relative: boolean;
  /**
   * Same unit as the underlying series, such as decimal annual rate.
   */
  unit: string;
  /**
   * Absolute level or additive change in driver units. For a decimal rate, 200 bp is 0.02.
   */
  value: number;
  /**
   * Independent guidance noise variance in squared driver units. Zero fixes the coordinate.
   */
  variance: number;
}
/**
 * Contribution of technology and demand to the change in output.
 */
export interface DecompositionFit {
  /**
   * Earlier gross output in table units.
   */
  base_output: number[];
  /**
   * Later output less earlier output, or later divided by earlier for ratios.
   */
  change: number[];
  /**
   * Later gross output matched to base labels.
   */
  current_output: number[];
  /**
   * Category mix effect when split, in table units.
   */
  destination?: number[] | null;
  /**
   * Forward switching order, reversed for the second path.
   */
  factors: OutputFactor[];
  /**
   * Combined final-demand contribution, including any split effects.
   */
  final_demand: number[];
  /**
   * Aggregate demand effect when split, in table units.
   */
  level?: number[] | null;
  /**
   * Difference or ratio convention.
   */
  method: OutputDecomposition;
  /**
   * Product mix effect when split, in table units.
   */
  mix?: number[] | null;
  /**
   * Reported change less the sum or product of the two main contributions.
   */
  residual: number[];
  /**
   * Common labels in base-period order.
   */
  sectors: string[];
  /**
   * Effect of changing total requirements.
   */
  technology: number[];
}
/**
 * Matched sector accounts and structural decomposition choices.
 */
export interface DecompositionSpec {
  /**
   * Earlier period in the desired output order. Only baseline accounts enter effects.
   */
  base: IoSpec;
  /**
   * Required exactly when splitting demand by destination.
   */
  breakdown?: DemandBreakdown | null;
  /**
   * Later period, with the same sector set, unit, valuation and region.
   */
  current: IoSpec;
  /**
   * Switching order. Defaults to technology and final demand. For additive
   * effects, replace final demand with level and mix, plus destination if supplied.
   */
  factors?: OutputFactor[] | null;
  /**
   * Defaults to additive changes.
   */
  method?: OutputDecomposition;
}
/**
 * National table, exogenous changes and optional household and extraction scenarios.
 */
export interface IoSpec {
  /**
   * Change in primary cost per unit output, in decimals relative to unit prices.
   */
  cost_shock?: number[] | null;
  /**
   * Final sale changes in table units. Omit for zero or when using named changes.
   */
  demand_shock?: number[] | null;
  /**
   * Job counts by sector. Required for jobs per unit of final demand.
   */
  employment?: number[] | null;
  /**
   * Optional experiment on baseline industry connections.
   */
  extraction?: Extraction | null;
  /**
   * Nonnegative final sales by supplier in the same units as intermediate flows.
   */
  final_demand: number[];
  /**
   * Fixed gross output changes by sector in table units. These replace the
   * corresponding demand equations. Supply no demand shock for fixed sectors.
   */
  fixed_output_change?: {
    [k: string]: number;
  } | null;
  /**
   * Household purchases out of labor income by supplier, included in final demand.
   * Supply together with income to request household-closed multipliers.
   */
  household_consumption?: number[] | null;
  /**
   * Labor payments by sector in table units. Required for income multipliers.
   */
  income?: number[] | null;
  /**
   * Provenance and units when available.
   */
  metadata?: IoMetadata | null;
  /**
   * Final sale changes keyed by sector, with omitted sectors unchanged.
   */
  named_demand_shock?: {
    [k: string]: number;
  } | null;
  /**
   * Reported gross output by sector. Defaults to intermediate plus final sales.
   */
  output?: number[] | null;
  /**
   * Unique, nonempty labels in the order of every sector vector and both matrix axes.
   */
  sectors: string[];
  /**
   * Additive tax wedge per unit output, in decimals. Omission means zero.
   */
  tax_shock?: number[] | null;
  /**
   * Square nonnegative intermediate flows. Row i supplies column j, in table units.
   */
  transactions: number[][];
  /**
   * Reported primary inputs. Defaults to output less intermediate purchases.
   */
  value_added?: number[] | null;
}
/**
 * Counterfactual applied to the baseline, independently of demand and price shocks.
 */
export interface Extraction {
  /**
   * Directed links and final sales affected.
   */
  mode: ExtractionMode;
  /**
   * Unique labels of one or more sectors in the table.
   */
  sectors: string[];
  /**
   * Fraction removed in (0, 1]. Complete extraction requires one.
   */
  share: number;
}
/**
 * Descriptive information about one national table.
 */
export interface IoMetadata {
  /**
   * Name of the final-use aggregate.
   */
  final_demand_label: string;
  /**
   * Name of the value-added aggregate.
   */
  primary_input_label: string;
  /**
   * Economy or geographical area covered.
   */
  region: string;
  /**
   * Provider and vintage identifier.
   */
  source: string;
  /**
   * Unit of all monetary flows, for example "million CAD".
   */
  unit: string;
  /**
   * Valuation convention, for example "basic prices".
   */
  valuation: string;
  /**
   * Reference calendar year.
   */
  year: number;
}
/**
 * Final demand by use category for splitting destination and product effects.
 */
export interface DemandBreakdown {
  /**
   * Base-period sector rows by destination, summing to base final demand.
   */
  base: number[][];
  /**
   * Current-period sector rows in current order, summing to current final demand.
   */
  current: number[][];
  /**
   * Common ordered list of distinct final-use categories.
   */
  destinations: string[];
}
/**
 * Selection-adjusted evidence for a strategy’s Sharpe ratio.
 */
export interface DeflatedSharpe {
  /**
   * Standardized fourth central moment using divisor N, with Gaussian reference three.
   */
  kurtosis: number;
  /**
   * Number of consecutive excess returns.
   */
  n_obs: number;
  /**
   * Upper-tail normal probability under the selection-adjusted threshold.
   */
  p_value: number;
  /**
   * Deflated Sharpe ratio, the standard normal CDF at the test statistic.
   */
  probability: number;
  /**
   * Sample mean excess return divided by the sample standard deviation (N − 1).
   */
  sharpe: number;
  /**
   * Standardized third central moment using divisor N.
   */
  skewness: number;
  /**
   * Assumed search size and trial dispersion.
   */
  spec: DeflatedSharpeSpec;
  /**
   * Selected Sharpe less threshold in estimated standard errors.
   */
  statistic: number;
  /**
   * Estimated sampling error of the selected per-period Sharpe ratio.
   */
  std_error: number;
  /**
   * Approximate expected maximum per-period Sharpe under the search null.
   */
  threshold: number;
}
/**
 * Search history used to estimate the Sharpe threshold under the zero-skill null.
 */
export interface DeflatedSharpeSpec {
  /**
   * Positive number of independent trials, accounting for similarity across strategies.
   */
  effective_trials: number;
  /**
   * Nonnegative cross-trial standard deviation of Sharpe ratios in per-period units.
   */
  trial_std_dev: number;
}
/**
 * One cohort's change from its baseline minus the never-treated change.
 */
export interface DidCell {
  /**
   * Calendar period of first exposure.
   */
  cohort: number;
  /**
   * Pre-treatment contrast or post-treatment average effect on the treated.
   */
  effect: DidEstimate;
  /**
   * Signed calendar difference `period - cohort`. The reference is −1.
   */
  event_time: number;
  /**
   * Share of the supported cohort population at this event time.
   */
  event_weight: number;
  /**
   * Calendar period compared with the cohort's baseline.
   */
  period: number;
  /**
   * True before adoption, including the normalized reference period.
   */
  pre: boolean;
  /**
   * Share of all treated observations. Zero before adoption.
   */
  simple_weight: number;
  /**
   * Number of entities in this adoption cohort.
   */
  units: number;
}
/**
 * An outcome contrast and its pointwise normal interval in outcome units.
 */
export interface DidEstimate {
  /**
   * Estimated contrast relative to the last period before adoption.
   */
  estimate: number;
  /**
   * Lower pointwise confidence limit, absent with the standard error.
   */
  lower?: number | null;
  /**
   * Standard error across independent entities, absent for unsupported contrasts.
   */
  std_error?: number | null;
  /**
   * Reason uncertainty is withheld. The normalized reference has known zero bounds.
   */
  unavailable?: string | null;
  /**
   * Upper pointwise confidence limit, absent with the standard error.
   */
  upper?: number | null;
}
/**
 * Cohort-size-weighted contrast for a supported event time.
 */
export interface DidEvent {
  /**
   * Number of contributing adoption cohorts.
   */
  cohorts: number;
  /**
   * Weighted contrast. The reference at −1 is identically zero.
   */
  effect: DidEstimate;
  /**
   * Calendar periods since adoption, negative for pre-treatment contrasts.
   */
  event_time: number;
  /**
   * Total number of entities in cohorts observed at this event time.
   */
  units: number;
}
/**
 * Cohort-time and event-time difference-in-differences estimates with support.
 */
export interface DidFit {
  /**
   * Cohort-date contrasts ordered by adoption date, then observation date.
   */
  cells: DidCell[];
  /**
   * Number of never-treated entities used for every comparison.
   */
  controls: number;
  /**
   * Raw influence covariance in squared outcome units, indexed by `labels` on both axes.
   * Retained for diagnostics even when singleton groups preclude inference.
   */
  covariance: number[][];
  /**
   * Supported signed horizons in ascending order. An absent horizon has no
   * support and cannot be estimated. Calendar gaps are preserved.
   */
  events: DidEvent[];
  /**
   * Ordered axis names for all cells, followed by events and the simple effect.
   */
  labels: string[];
  /**
   * Two-sided coverage of each pointwise normal interval.
   */
  level: number;
  /**
   * Number of input rows. All observations are retained.
   */
  observations: number;
  /**
   * Average effect across all treated observations, weighted by cohort size.
   */
  simple: DidEstimate;
  /**
   * Number of distinct entities, including controls.
   */
  units: number;
}
/**
 * Staggered-adoption panel specification and support rules.
 */
export interface DidSpec {
  /**
   * Entity codes in outcome row order. Each entity must have the same dates.
   */
  entities: number[];
  /**
   * Two-sided pointwise confidence level, strictly between zero and one.
   */
  level: number;
  /**
   * Integer calendar periods. A difference of one denotes one time step.
   */
  periods: number[];
}
/**
 * Estimated distribution, model selection criteria and fit diagnostics.
 */
export interface DistributionFit {
  /**
   * Anderson–Darling statistic without a small-sample multiplier.
   */
  ad: number;
  /**
   * Refitted-bootstrap upper-tail probability for the AD statistic.
   */
  ad_p_value: number;
  /**
   * Akaike information criterion, counting all estimated parameters.
   */
  aic: number;
  /**
   * Bayesian information criterion using the same likelihood and parameter count.
   */
  bic: number;
  /**
   * Estimated Student-t degrees of freedom. Absent for a Normal fit.
   */
  df?: number | null;
  /**
   * True when the degrees of freedom estimate reached a constraint.
   */
  df_at_boundary: boolean;
  /**
   * Two-sided Kolmogorov–Smirnov distance from the fitted CDF.
   */
  ks: number;
  /**
   * Refitted-bootstrap upper-tail probability for the KS distance.
   */
  ks_p_value: number;
  /**
   * Fitted center in the original observation units.
   */
  location: number;
  /**
   * Sum of fitted log densities in the units supplied.
   */
  log_likelihood: number;
  /**
   * Number of observations in the likelihood and each replicate.
   */
  n_obs: number;
  /**
   * Scale in original units. Student-t standard deviation is scale times sqrt(df/(df−2)).
   */
  scale: number;
  /**
   * Family and parametric resampling controls used in the fit.
   */
  spec: DistributionSpec;
}
/**
 * Distribution to fit and reproducibility settings for goodness-of-fit tests.
 */
export interface DistributionSpec {
  /**
   * Null family. Fit each family on the same sample to compare AIC or BIC.
   */
  family: DistributionFamily;
  /**
   * Number of full parametric refits, at least two. Defaults to 999.
   */
  replications?: number;
  /**
   * PCG seed for independent draws from the estimated null distribution.
   */
  seed: number;
}
/**
 * A common quarterly economic driver, in VAR column order.
 */
export interface Driver {
  /**
   * Series key for releases under the entity `macro`.
   */
  name: string;
  /**
   * Original units, for example `decimal` for an annual rate.
   */
  unit: string;
}
/**
 * Structural economy model specification.
 */
export interface EconomySpec {
  /**
   * Constant c in equation units, one value per equation.
   */
  constant: number[];
  /**
   * Invertible n × n matrix A of current coefficients on the left side.
   */
  current: number[];
  /**
   * Positive number H of response periods, counting the impact period as the first.
   */
  horizon: number;
  /**
   * Levels of the n variables immediately before period zero. Omit to start at steady state.
   */
  initial?: number[] | null;
  /**
   * Supplied shocks in chronological T × k order. An empty path skips simulation.
   */
  innovations: number[];
  /**
   * Matrix B of n × n lag coefficients on the right side.
   */
  lagged: number[];
  /**
   * Matrix D of n × k innovation coefficients on the right side.
   */
  loadings: number[];
  /**
   * Nonempty, unique names for the k exogenous shocks in column order.
   */
  shocks: string[];
  /**
   * Nonempty, unique names for the n endogenous variables in column order.
   */
  variables: string[];
}
/**
 * Deterministic terms and lag order for a two-series residual unit-root test.
 */
export interface EngleGrangerSpec {
  /**
   * Fixed number of lagged residual changes in the second step.
   */
  lags: number;
  /**
   * First-step constant or constant and linear trend. Both are excluded
   * from the second step. The no-intercept case has no tabulated cutoffs here.
   */
  regression: AdfRegression;
}
/**
 * Hedge coefficients, residuals and Engle–Granger cointegration test.
 */
export interface EngleGrangerTest {
  /**
   * Reject below this value at 10%.
   */
  critical_10pct: number;
  /**
   * Reject below this value at 1%, using the first-step sample size minus one.
   */
  critical_1pct: number;
  /**
   * Reject below this value at 5%.
   */
  critical_5pct: number;
  /**
   * Slope on the second series in units of the first per unit of the second.
   */
  hedge_ratio: number;
  /**
   * Fitted intercept in dependent-series units.
   */
  intercept: number;
  /**
   * Number of lagged changes included in the residual regression.
   */
  lags: number;
  /**
   * Second-step observations after differencing and lagging the residuals.
   */
  n_obs: number;
  /**
   * MacKinnon asymptotic left-tail probability for two integrated series.
   */
  p_value: number;
  /**
   * Deterministic terms of the first step and the reference distribution.
   */
  regression: AdfRegression;
  /**
   * Full sample of y minus the fitted intercept, time term and hedged x.
   */
  residuals: number[];
  /**
   * Lagged-residual coefficient divided by its classical standard error.
   */
  statistic: number;
  /**
   * Slope on one-based time in dependent units per period, zero without a trend.
   */
  trend: number;
}
/**
 * Solved equilibrium values and convergence diagnostics.
 */
export interface EquilibriumFit {
  /**
   * Number H of response periods including impact.
   */
  horizon: number;
  /**
   * Reduced-form n × k effects of contemporaneous unit shocks.
   */
  impact: number[];
  /**
   * Largest equation error relative to the largest absolute term in that equation.
   * An equation with all terms equal to zero contributes zero.
   */
  max_relative_residual: number;
  /**
   * Number T of simulated periods.
   */
  periods: number;
  /**
   * Deviations from baseline in H × n × k order, starting on impact.
   */
  responses: number[];
  /**
   * Shock labels in impact and response column order.
   */
  shocks: string[];
  /**
   * Simulated levels in chronological T × n order, excluding the initial state.
   */
  simulation: number[];
  /**
   * Largest modulus among eigenvalues of the reduced-form transition matrix.
   */
  spectral_radius: number;
  /**
   * Levels that reproduce themselves with zero innovation, in variable order.
   */
  steady_state: number[];
  /**
   * Reduced-form n × n transition matrix from lagged to current variables.
   */
  transition: number[];
  /**
   * Variable labels in level, transition, impact and path order.
   */
  variables: string[];
}
/**
 * One decision's allocation and scoring status, indexed to the source row.
 */
export interface EventDecision {
  /**
   * Reason for exclusion from scoring: future, pending or censored.
   * Absent for a mature observed outcome.
   */
  exclusion?: string | null;
  /**
   * Calendar days to a realized event, only for scored events.
   */
  lead_days?: number | null;
  /**
   * Selected by the probability ranking.
   */
  model: boolean;
  /**
   * Selected after applying documented overrides.
   */
  overridden: boolean;
  /**
   * Selected by the original policy flags.
   */
  policy: boolean;
  /**
   * Zero-based input row.
   */
  row: number;
}
/**
 * Event calibration, ranking and decision outcomes on a frozen review sample.
 */
export interface EventEvaluation {
  /**
   * Inclusive evaluation cutoff.
   */
  as_of: _common.DateWire;
  /**
   * Review limit applied independently on each decision date.
   */
  capacity: number;
  /**
   * Allocation and exclusion status in input order, including pending rows.
   */
  decisions: EventDecision[];
  /**
   * Statistics by incumbent grade for scored decisions with a grade.
   */
  grades: {
    [k: string]: EventMetrics;
  };
  /**
   * Event definition supplied by the caller.
   */
  outcome: string;
  /**
   * Combined statistics for all scored decisions.
   */
  overall: EventMetrics;
  /**
   * Statistics by segment for scored decisions.
   */
  segments: {
    [k: string]: EventMetrics;
  };
  /**
   * Statistics by vintage for scored decisions.
   */
  vintages: {
    [k: string]: EventMetrics;
  };
}
/**
 * Calibration, discrimination and review counts on the same mature sample.
 */
export interface EventMetrics {
  /**
   * ROC area with half credit for equal scores. Absent unless both classes occur.
   */
  auc?: number | null;
  /**
   * Mean squared probability error, absent on an empty sample.
   */
  brier?: number | null;
  /**
   * Number of mature, available and uncensored entity decisions.
   */
  count: number;
  /**
   * Expected event count, the sum of forecast probabilities.
   */
  expected: number;
  /**
   * Number of observations with infinite log loss. Probabilities are never clipped.
   */
  impossible: number;
  /**
   * Mean negative log likelihood in nats. Absent on an empty sample or
   * when a realized outcome had zero assigned probability (infinite loss).
   */
  log_loss?: number | null;
  /**
   * Mean forecast probability, absent on an empty sample.
   */
  mean_probability?: number | null;
  /**
   * Highest predicted probabilities up to the per-date limit.
   */
  model: ReviewMetrics;
  /**
   * Number of realized events.
   */
  observed: number;
  /**
   * Realized fraction, absent on an empty sample.
   */
  observed_rate?: number | null;
  /**
   * Realized over expected event count, absent with zero expected events.
   */
  observed_to_expected?: number | null;
  /**
   * Policy flags after documented overrides, at the same limit.
   */
  overridden: ReviewMetrics;
  /**
   * Number of evaluated rows with an override instruction.
   */
  overrides: number;
  /**
   * Original policy flags up to the per-date limit.
   */
  policy: ReviewMetrics;
}
/**
 * Review outcomes among scored trials, with no capacity reassignment.
 */
export interface ReviewMetrics {
  /**
   * Reviews with no event during the observation window.
   */
  false_alerts: number;
  /**
   * Reviews followed by the target event.
   */
  hits: number;
  /**
   * Mean calendar days from decision to event among hits, absent without hits.
   */
  mean_lead_days?: number | null;
  /**
   * Events among entities outside this queue.
   */
  missed: number;
  /**
   * Hits divided by reviews, absent without reviews.
   */
  precision?: number | null;
  /**
   * Hits divided by events, absent without events.
   */
  recall?: number | null;
  /**
   * Reviews with a mature, observed outcome.
   */
  reviewed: number;
}
/**
 * Dated probability forecasts, observed events, policy flags and review capacity.
 */
export interface EventEvaluationSpec {
  /**
   * Inclusive date when outcomes must be mature and available.
   */
  as_of: _common.DateWire;
  /**
   * Maximum number of reviews available on each decision date, across segments.
   */
  capacity: number;
  /**
   * Shared, nonempty name of the event being predicted, such as default.
   */
  outcome: string;
  /**
   * One forecast per entity and decision date in original input order.
   */
  rows: EventObservation[];
}
/**
 * A dated binary forecast, policy information and subsequent observation.
 * Each decision is a separate trial, even for a previously evaluated entity.
 */
export interface EventObservation {
  /**
   * True if observation ended before the event window was resolved.
   */
  censored?: boolean;
  /**
   * Date when the probability, flags, grade and group labels were frozen.
   */
  decision: _common.DateWire;
  /**
   * Stable entity identifier. This breaks ranking ties in ascending lexical order.
   */
  entity: string;
  /**
   * First event in (decision, maturity]. An absent event means no event
   * only once a complete, uncensored outcome window is available.
   */
  event_date?: _common.DateWire | null;
  /**
   * Optional incumbent risk grade known at the decision.
   */
  grade?: string | null;
  /**
   * Inclusive last date in the forecast window, strictly after the decision.
   */
  maturity: _common.DateWire;
  /**
   * Outcome release date. Defaults to maturity. A late release delays evaluation.
   */
  outcome_available?: _common.DateWire | null;
  /**
   * Optional replacement policy signal, evaluated in a separate queue.
   */
  override_flag?: boolean | null;
  /**
   * Nonblank contemporaneous rationale required exactly when an override is supplied.
   */
  override_reason?: string | null;
  /**
   * Original policy signal before any override.
   */
  policy_flag: boolean;
  /**
   * Forecast event probability as a fraction in the closed interval [0, 1].
   */
  probability: number;
  /**
   * Segment membership known at the decision.
   */
  segment: string;
  /**
   * Last training observation date, when applicable. Must precede the decision.
   */
  trained_through?: _common.DateWire | null;
  /**
   * Vintage identifier known at the decision.
   */
  vintage: string;
}
/**
 * Frozen component forecasts, update contributions, weights and realized releases.
 */
export interface ExplanationSpec {
  /**
   * First publication and optional revision, required unless an update is supplied.
   */
  actual?: ForecastOutcome | null;
  /**
   * Original models and frozen weights. Use one model of weight one for a single fit.
   */
  components: ForecastComponent[];
  /**
   * Original decision in whole days since 1970-01-01.
   */
  decision: number;
  /**
   * Fiscal ordinal of the outcome, common to all components and decisions.
   */
  period: number;
  /**
   * Nonblank series identifier including issuer, measure, reporting basis and units.
   */
  target: string;
  /**
   * Later decision, required unless an actual is supplied.
   */
  update?: ForecastUpdate | null;
}
/**
 * Actual observations used solely to explain the original forecast error.
 */
export interface ForecastOutcome {
  /**
   * First reported amount in the forecast's units and reporting basis.
   */
  first: number;
  /**
   * First publication in days since 1970-01-01, later than all decisions.
   */
  first_day: number;
  /**
   * Optional revised amount. Supply together with latest_day.
   */
  latest?: number | null;
  /**
   * Revision day since 1970-01-01, strictly later than first_day.
   */
  latest_day?: number | null;
}
/**
 * One frozen model in the original forecast.
 */
export interface ForecastComponent {
  /**
   * Original forecast in target units, before observing any actual release.
   */
  forecast: number;
  /**
   * Distinct model identifier matched exactly across both decisions.
   */
  model: string;
  /**
   * Inputs for a Rust ARDL rerun. The original level must reconcile to forecast.
   */
  projection?: FrozenProjection | null;
  /**
   * Externally rerun forecast with realized economic drivers and the original fit
   * and borrower history. Omit for opaque forecasts or when supplying a projection.
   */
  realized?: number | null;
  /**
   * Original nonnegative share. Shares sum to one over the decision.
   */
  weight: number;
}
/**
 * Reproduce one original point and optionally substitute realized driver values.
 */
export interface FrozenProjection {
  /**
   * Original fitted equation. Hindsight calculations never re-estimate it.
   */
  fit: ArdlFit;
  /**
   * Original outcome history and full driver path at the decision.
   */
  initial: ProjectionPath;
  /**
   * Realized drivers from the first unreported quarter through the target,
   * with known values unchanged. No borrower outcomes enter this substitution.
   */
  realized?: number[][] | null;
}
/**
 * Contiguous inputs for replaying an ARDL projection in its original units.
 */
export interface ProjectionPath {
  /**
   * Consecutive driver rows ending at the target, including historical lags.
   * Column order follows the frozen fit's driver names.
   */
  drivers: number[][];
  /**
   * Consecutive observed responses through last_period, including all required lags.
   */
  history: number[];
  /**
   * Last observed borrower quarter, strictly before the target fiscal ordinal.
   */
  last_period: number;
}
/**
 * Forecast for the same period and target on a later pre-publication day.
 */
export interface ForecastUpdate {
  /**
   * All new members including entrants. Omitted original members are exits.
   */
  components: UpdatedComponent[];
  /**
   * New decision day in whole days since 1970-01-01.
   */
  decision: number;
}
/**
 * Component levels after each ordered change. Entrants supply only a final level.
 */
export interface UpdatedComponent {
  /**
   * External rerun after changed assumptions or guidance, before refitting.
   */
  assumptions?: number | null;
  /**
   * Final forecast after refitting, in original target units.
   */
  forecast: number;
  /**
   * Model identifier for the new decision.
   */
  model: string;
  /**
   * External rerun after new observations. Omission preserves the previous step.
   */
  news?: number | null;
  /**
   * ARDL reruns in place of external levels. Requires the original projection.
   */
  paths?: UpdatePaths | null;
  /**
   * External rerun after historical revisions. Omission preserves the original level.
   */
  revised?: number | null;
  /**
   * Updated nonnegative share. Shares sum to one at the new decision.
   */
  weight: number;
}
/**
 * Successive ARDL counterfactuals, omitting steps with no change.
 */
export interface UpdatePaths {
  /**
   * New assumed driver rows after the last observed quarter through the target.
   */
  assumptions?: number[][] | null;
  /**
   * New releases, including newly observed quarters, at the old coefficients.
   */
  news?: ProjectionPath | null;
  /**
   * New fit using the same driver columns. Omit to retain the original fit.
   */
  refit?: ArdlFit | null;
  /**
   * Revised data on the old borrower calendar, still using the old coefficients.
   */
  revised?: ProjectionPath | null;
}
/**
 * Losses from extraction, measured against the original table.
 */
export interface ExtractionLoss {
  /**
   * Gross loss divided by baseline value added, as a fraction.
   */
  gdp_share: number;
  /**
   * Gross loss divided by baseline aggregate gross output, as a fraction.
   */
  output_share: number;
  /**
   * Gross output displaced in each sector, in table units.
   */
  sector_loss: number[];
  /**
   * Sum of displaced gross output.
   */
  total_loss: number;
}
/**
 * One cross-sectional regression using the available entities at a date.
 */
export interface FamaMacBethDate {
  /**
   * Intercept followed by slopes in panel order, absent for unsupported fits.
   */
  coefficients?: number[] | null;
  /**
   * Number of entities in the decision universe.
   */
  eligible: number;
  /**
   * Number with observed returns and complete characteristics.
   */
  matched: number;
  /**
   * Historical decision period.
   */
  period: number;
  /**
   * Reason this date was excluded from cross-date inference.
   */
  unavailable?: string | null;
}
/**
 * Date-weighted estimates and their joint covariance at a single entry delay.
 */
export interface FamaMacBethDelay {
  /**
   * Average intercept and premia in decimal return per predictor unit.
   */
  coefficients: DateMean[];
  /**
   * Bartlett HAC covariance of mean coefficients in the same order on both axes.
   * Absent if fewer than two dates support estimation or bandwidth exceeds N−1.
   */
  covariance?: number[][] | null;
  /**
   * Time-ordered coefficient estimates, including failed dates.
   */
  dates: FamaMacBethDate[];
  /**
   * Waiting periods before the holding window begins.
   */
  delay: number;
}
/**
 * Cross-sectional coefficient histories, average risk premia and joint covariance.
 */
export interface FamaMacBethFit {
  /**
   * Results sorted by entry delay.
   */
  delays: FamaMacBethDelay[];
  /**
   * Number of periods held after each delay.
   */
  horizon: number;
  /**
   * Labels for coefficients and both covariance axes. Intercept first.
   */
  names: string[];
  /**
   * Bandwidth and interval coverage.
   */
  spec: FamaMacBethSpec;
}
/**
 * Cross-sectional regression inference settings.
 */
export interface FamaMacBethSpec {
  /**
   * Bartlett bandwidth in decision periods, at least the holding horizon minus one.
   */
  bandwidth: number;
  /**
   * Two-sided pointwise confidence level in (0, 1), default 0.95.
   */
  level?: number;
}
/**
 * Fixed-effects estimates, covariance and panel support diagnostics.
 */
export interface FeFit {
  /**
   * Entity codes in retained residual order, excluding pruned singletons.
   */
  entities: number[];
  /**
   * Regression on the transformed retained sample. Rank and residual
   * degrees of freedom include the absorbed design.
   */
  fit: LinearFit;
  /**
   * Retained rows, excluded singletons, effect counts and convergence.
   */
  panel: PanelSummary;
  /**
   * Fiscal period codes in retained residual order. Calendar gaps are preserved.
   */
  periods: number[];
  /**
   * Absolute roundoff tolerance for each retained residual, in outcome units.
   */
  residual_tolerances: number[];
}
/**
 * Coefficients and two-sided Student-t inference, ordered by `names`.
 *
 * For zero or numerically unresolved variance the test, p-value and interval
 * are absent and a warning identifies the coefficient.
 */
export interface LinearFit {
  /**
   * Number of distinct groups along the first clustering dimension.
   */
  cluster_count?: number | null;
  /**
   * Original-unit coefficients, with an estimated intercept first.
   */
  coefficients: number[];
  /**
   * Cook's distances for linear fits, absent for a unit leverage or zero residual scale.
   */
  cooks_distance?: (number | null)[] | null;
  /**
   * Symmetric sampling covariance in the order of `names` on both axes.
   */
  covariance: number[][];
  /**
   * Numerical singular-value threshold on the scaled non-absorbed design.
   */
  cutoff: number;
  /**
   * Model design governing which out-of-sample operations are defined.
   */
  design: LinearDesign;
  /**
   * Number of occupied joint cells, for two-way clustering.
   */
  intersection_count?: number | null;
  /**
   * Coverage probability for the reported intervals.
   */
  level: number;
  /**
   * Full diagonal of the whitened projection, available for ordinary linear fits.
   */
  leverage?: number[] | null;
  /**
   * Lower pointwise bounds in coefficient units, absent for unsupported inference.
   */
  lower: (number | null)[];
  /**
   * Covariance estimator and small-sample correction used.
   */
  method: Covariance;
  /**
   * Number of retained observations.
   */
  n_obs: number;
  /**
   * Labels for coefficients, both covariance axes and all coefficient summaries.
   */
  names: string[];
  /**
   * Whether all residuals are indistinguishable from zero at the fitted response scale.
   */
  negligible_residuals: boolean;
  /**
   * Number of distinct groups along the second dimension, for two-way clustering.
   */
  other_cluster_count?: number | null;
  /**
   * Two-sided Student-t probabilities, absent for undefined tests.
   */
  p_values: (number | null)[];
  /**
   * Full design rank including the constant and any absorbed effects.
   */
  rank: number;
  /**
   * Reference t degrees of freedom. For clustering, the smaller marginal count minus one.
   */
  reference_df: number;
  /**
   * Retained sample size less full design rank.
   */
  residual_df: number;
  /**
   * Unwhitened residuals in the retained response order.
   */
  residuals: number[];
  /**
   * Original zero-based row indices corresponding to the residuals.
   */
  rows: number[];
  /**
   * Raw sum of squared residuals in outcome units squared, before weighting.
   */
  rss: number;
  /**
   * Signed t statistics for the null of a zero coefficient, when defined.
   */
  statistics: (number | null)[];
  /**
   * Nonnegative square roots of covariance diagonal entries.
   */
  std_errors: number[];
  /**
   * Upper pointwise bounds in coefficient units, absent with the lower bound.
   */
  upper: (number | null)[];
  /**
   * Inference limitations, such as few clusters or undefined coefficient tests.
   */
  warnings: string[];
  /**
   * Whether analytic weights were supplied.
   */
  weighted: boolean;
}
/**
 * Sample and convergence information for the common within transformation.
 */
export interface PanelSummary {
  /**
   * Rank of the retained dummy design, including the constant.
   */
  absorbed_rank: number;
  /**
   * Connected components of the retained two-way design, or one per entity
   * when absorbing entities alone.
   */
  components: number;
  /**
   * Number of retained entities.
   */
  entities: number;
  /**
   * Largest number of full demeaning sweeps required by any input column.
   */
  iterations: number;
  /**
   * Largest absolute remaining group mean divided by the maximum absolute
   * transformed entry in its column. A zero column contributes zero.
   */
  max_relative_mean: number;
  /**
   * Number of distinct retained dates, including when only entities are absorbed.
   */
  periods: number;
  /**
   * Retained zero-based input indices in original order.
   */
  rows: number[];
  /**
   * Zero-based input indices removed by recursive singleton pruning, in input order.
   */
  singleton_rows: number[];
  /**
   * Whether date indicators were absorbed.
   */
  time_effects: boolean;
}
/**
 * Panel keys, fixed effects and inference choices for a within regression.
 */
export interface FeSpec {
  /**
   * Classical, entity-clustered or entity-period-clustered CR0 or CR1 inference.
   */
  covariance: Covariance;
  /**
   * Coverage probability of each coefficient interval, strictly between zero and one.
   */
  level: number;
  /**
   * Unique slope labels in predictor order. The effects absorb the constant.
   */
  names: string[];
  /**
   * Entity and date keys for the rows of the response and predictors.
   */
  panel: PanelIndex;
}
/**
 * Aligned unit and date codes for an unweighted panel.
 */
export interface PanelIndex {
  /**
   * Entity codes, one per input row. Codes may be nonconsecutive.
   */
  entities: number[];
  /**
   * Ordered integer periods in the original row order. Gaps are allowed,
   * and each entity-period pair must be unique.
   */
  periods: number[];
  /**
   * Absorb date effects as well as entity effects when true.
   */
  time_effects: boolean;
}
/**
 * Fiscal period with an explicit closing day. Consecutive quarters differ by one.
 */
export interface FiscalPeriod {
  /**
   * Fiscal quarter ordinal, with Q1 divisible by four.
   */
  period: number;
  /**
   * Final day of this quarter in days since 1970-01-01.
   */
  period_end: number;
}
/**
 * A dated release or revision of one realized target.
 */
export interface ForecastActual {
  /**
   * Publication day since 1970-01-01, at or after the target period end.
   */
  available: number;
  /**
   * Stable identifier unique to this actual release.
   */
  id: string;
  /**
   * Entity identifier from the schedule.
   */
  issuer: string;
  /**
   * Fiscal period measured by this release.
   */
  period: number;
  /**
   * Measure identifier from the schedule.
   */
  target: string;
  /**
   * Finite observed outcome in target units, including legitimate zeros.
   */
  value: number;
}
/**
 * Equal-issuer mean losses and a paired 95% moving-block percentile interval.
 */
export interface ForecastBlockComparison {
  /**
   * Issuer-period observations common to the models supplying this level.
   */
  count: number;
  /**
   * Number of distinct physical origin closing dates contributing to this comparison.
   */
  dates: number;
  /**
   * Earlier model in the evaluation order.
   */
  first: string;
  /**
   * Mean of the first model's issuer-specific mean losses, in loss units.
   */
  first_loss: number;
  /**
   * Distinct issuers scored at this level.
   */
  issuers: number;
  /**
   * Quantile probability for pinball loss, absent for the selected point loss.
   */
  level?: number | null;
  /**
   * Lower 2.5th percentile of resampled differences when supported.
   */
  lower?: number | null;
  /**
   * Equal-issuer average paired loss difference, negative when the first model wins.
   */
  mean_difference: number;
  /**
   * Later model in the evaluation order.
   */
  second: string;
  /**
   * Mean of the second model's issuer-specific mean losses, in loss units.
   */
  second_loss: number;
  /**
   * Reason a requested interval is unavailable, absent on success or without a request.
   */
  unavailable?: string | null;
  /**
   * Upper 97.5th percentile of resampled differences when supported.
   */
  upper?: number | null;
}
/**
 * Moving-block uncertainty for common-date cohort loss differences.
 */
export interface ForecastBootstrap {
  /**
   * Positive number of consecutive fiscal periods in one block.
   */
  block_length: number;
  /**
   * Number of replication draws, at least two.
   */
  replications: number;
  /**
   * Seed for deterministic resampling of aligned issuer panels.
   */
  seed: number;
}
/**
 * Mincer–Zarnowitz calibration on the common sample with Bartlett HAC inference.
 */
export interface ForecastCalibration {
  /**
   * Estimated constant in target units, absent if the regression cannot be fit.
   */
  intercept?: number | null;
  /**
   * Upper-tail probability under a chi-square distribution with two degrees of freedom.
   */
  p_value?: number | null;
  /**
   * Estimated forecast coefficient, absent if the regression cannot be fit.
   */
  slope?: number | null;
  /**
   * Joint Wald statistic for zero intercept and unit slope, when estimable.
   */
  statistic?: number | null;
  /**
   * Reason the joint test is undefined, absent on success.
   */
  unavailable?: string | null;
}
/**
 * Descriptive distribution checks and equal-issuer accuracy on one comparable cohort.
 */
export interface ForecastCohort {
  /**
   * Comparable issuer group supplied on the schedule.
   */
  cohort: string;
  /**
   * Point comparisons followed by quantile comparisons on shared support at each level.
   */
  comparisons: ForecastBlockComparison[];
  /**
   * Number of crossed predictions per model, excluded from interval scoring.
   */
  crossings: {
    [k: string]: number;
  };
  /**
   * Distinct physical origin closing dates on the matched point sample.
   */
  dates: number;
  /**
   * Target fiscal period minus decision period.
   */
  horizon: number;
  /**
   * Per-model central interval checks pooled over valid intervals.
   */
  intervals: {
    [k: string]: ForecastIntervalScore;
  };
  /**
   * Distinct issuers on the matched point sample.
   */
  issuers: number;
  /**
   * Number of matched issuer-period observations.
   */
  matched: number;
  /**
   * Whether the estimate followed period close and preceded publication.
   */
  post_close: boolean;
  /**
   * Per-model quantile checks pooled over observations where supplied.
   */
  quantiles: {
    [k: string]: ForecastQuantileScore[];
  };
  /**
   * Path label keeping scenario and baseline results separate.
   */
  scenario: string;
  /**
   * Recurring update slot on the fiscal calendar.
   */
  slot: string;
  /**
   * Measure shared by the matched issuers.
   */
  target: string;
  /**
   * Target units on the shared reporting basis.
   */
  unit: string;
}
/**
 * Central 80% predictive interval accuracy, excluding crossed intervals.
 */
export interface ForecastIntervalScore {
  /**
   * Number of noncrossing intervals from P10 to P90.
   */
  count: number;
  /**
   * Fraction of outcomes between the inclusive bounds.
   */
  coverage: number;
  /**
   * Mean width plus ten times each distance outside the interval.
   */
  score: number;
  /**
   * Mean width in target units.
   */
  width: number;
}
/**
 * Marginal quantile accuracy among forecasts carrying this level.
 */
export interface ForecastQuantileScore {
  /**
   * Realizations strictly below the predicted quantile.
   */
  below: number;
  /**
   * Number of scored forecasts at this level.
   */
  count: number;
  /**
   * Fraction of outcomes at or below the quantile, including ties.
   */
  coverage: number;
  /**
   * Quantile probability as a fraction.
   */
  level: number;
  /**
   * Mean asymmetric absolute loss in target units.
   */
  pinball: number;
  /**
   * Realizations exactly at the predicted quantile.
   */
  ties: number;
}
/**
 * Paired accuracy and two-sided Diebold–Mariano test of equal expected losses.
 */
export interface ForecastComparison {
  /**
   * Adjustment selected according to the spacing of the matched origins.
   */
  adjustment: ForecastAdjustment;
  /**
   * Earlier model in the requested order.
   */
  first: string;
  /**
   * Mean loss of the first minus that of the second. Negative favors the first.
   */
  mean_difference: number;
  /**
   * Two-sided probability for equal expected loss, absent when inference is unavailable.
   */
  p_value?: number | null;
  /**
   * Fraction of the second model's mean loss saved by the first, absent for zero baseline loss or overflow.
   */
  relative_improvement?: number | null;
  /**
   * Later model in the requested order, the reference for relative improvement.
   */
  second: string;
  /**
   * Signed statistic under the indicated adjustment, absent when inference is unavailable.
   */
  statistic?: number | null;
  /**
   * Reason the paired test is undefined, absent on success.
   */
  unavailable?: string | null;
}
/**
 * Weighted contributions in target units. A component absent from a calculation
 * contributes zero. The aggregate identifies which calculations were requested.
 */
export interface ForecastContribution {
  /**
   * Effect of changed assumptions or management guidance.
   */
  assumptions: number;
  /**
   * Frozen weight times the realized-driver projection less the first outcome.
   */
  borrower_error: number;
  /**
   * Frozen weight times original forecast less the realized-driver projection.
   */
  driver_error: number;
  /**
   * Original forecast, absent for an entrant.
   */
  forecast?: number | null;
  /**
   * New weighted forecast on entry or negative original weighted forecast on exit.
   */
  membership: number;
  /**
   * Original or newly entered model identifier.
   */
  model: string;
  /**
   * Effect of new observations after revisions.
   */
  news: number;
  /**
   * Original projection with observed drivers only, absent for an opaque model.
   */
  realized?: number | null;
  /**
   * Remaining change from applying the new fit.
   */
  refit: number;
  /**
   * Effect of revised historical data.
   */
  revisions: number;
  /**
   * Weight change times the updated level, for continuing members only.
   */
  reweight: number;
  /**
   * Weighted first-release error for a forecast without a driver rerun.
   */
  unattributed: number;
  /**
   * Updated forecast, absent for an exit or without an update.
   */
  updated?: number | null;
  /**
   * Updated weight, absent for an exit or without an update.
   */
  updated_weight?: number | null;
  /**
   * Original weight, absent for an entrant.
   */
  weight?: number | null;
}
/**
 * Scheduled model counts. Planned equals missing plus attempted. Attempted equals
 * failed plus pending plus matched plus excluded.
 */
export interface ForecastCounts {
  /**
   * Supplied forecasts or explicit failures.
   */
  attempted: number;
  /**
   * Usable predictions excluded for incomplete, failed or superseded comparison sets.
   */
  excluded: number;
  /**
   * Attempted predictions without usable values.
   */
  failed: number;
  /**
   * Predictions used in common-sample comparisons.
   */
  matched: number;
  /**
   * Expected attempts with no corresponding row.
   */
  missing: number;
  /**
   * Complete predictions awaiting maturity or first publication.
   */
  pending: number;
  /**
   * Expected model attempts on decisions through the scoring day.
   */
  planned: number;
}
/**
 * Matched forecasts, exclusions, point and distributional scores and paired accuracy tests.
 */
export interface ForecastEvaluation {
  /**
   * Inclusive evaluation cutoff supplied by the caller.
   */
  as_of: number;
  /**
   * Seed, replications and fiscal block length requested for cohort intervals.
   */
  bootstrap?: ForecastBootstrap | null;
  /**
   * Comparable issuer groups with paired distribution and point comparisons.
   */
  cohorts: ForecastCohort[];
  /**
   * Accounting of all expected individual model attempts.
   */
  counts: ForecastCounts;
  /**
   * Total omitted candidate sets among origins known by the cutoff.
   */
  excluded: number;
  /**
   * Frequency of the fiscal grid.
   */
  frequency: ForecastFrequency;
  /**
   * Loss used in every pairwise comparison.
   */
  loss: ForecastLoss;
  /**
   * Total scored comparisons across targets and horizons.
   */
  matched: number;
  /**
   * Model names in the order used for source row vectors and pairwise comparisons.
   */
  models: string[];
  /**
   * Actual revision rule applied to every comparison.
   */
  policy: ReleasePolicy;
  /**
   * All known candidate sets including superseded decisions and failed attempts.
   */
  rows: ForecastMatch[];
  /**
   * Comparisons in issuer, target, horizon, scenario and slot order.
   */
  summaries: ForecastSummary[];
}
/**
 * Source rows for one scheduled comparison. All indices are zero-based.
 */
export interface ForecastMatch {
  /**
   * Publication day of the selected actual, in whole days since 1970-01-01.
   */
  actual_available?: number | null;
  /**
   * Stable identifier of the scored version.
   */
  actual_id?: string | null;
  /**
   * Input actual row selected by the release policy.
   */
  actual_row?: number | null;
  /**
   * Comparable group for equal-issuer aggregation.
   */
  cohort: string;
  /**
   * Inclusive information cutoff in days since 1970-01-01, strictly before the decision.
   */
  cutoff: number;
  /**
   * Decision day since 1970-01-01. Must precede the first release for a proposed forecast.
   */
  decision: number;
  /**
   * Prediction minus realized outcome in target units for each available matched model.
   */
  errors: (number | null)[];
  /**
   * Reason for exclusion. An absent reason marks a scored comparison.
   */
  exclusion?: ForecastExclusion | null;
  /**
   * Identifier of the first publication known at the scoring cutoff.
   */
  first_actual_id?: string | null;
  /**
   * First actual input row, absent before publication.
   */
  first_actual_row?: number | null;
  /**
   * Input prediction indices in model order, absent for missing attempts.
   */
  forecast_rows: (number | null)[];
  /**
   * Target ordinal less decision ordinal, zero for current and post-close estimates.
   */
  horizon: number;
  /**
   * Original issue days by model in whole days since 1970-01-01.
   */
  issued: (number | null)[];
  /**
   * Entity identifier used to match forecasts with released actuals.
   */
  issuer: string;
  /**
   * Fiscal decision ordinal. Use the original target ordinal for a post-close decision.
   */
  origin: number;
  /**
   * Last day of the origin period, in whole days since 1970-01-01.
   */
  origin_end: number;
  /**
   * Target fiscal ordinal on the calendar specified by frequency.
   */
  period: number;
  /**
   * Last day of the target fiscal period, in whole days since 1970-01-01.
   */
  period_end: number;
  /**
   * Whether the decision was made after the target period closed.
   */
  post_close: boolean;
  /**
   * Missing or failed attempt reasons by model.
   */
  reasons: (string | null)[];
  /**
   * Scenario name. Conditional paths are scored separately from baseline forecasts.
   */
  scenario: string;
  /**
   * Original schedule identifier.
   */
  schedule_id: string;
  /**
   * Input schedule row before sorting.
   */
  schedule_row: number;
  /**
   * Recurring update label distinguishing successive estimates of a realization.
   */
  slot: string;
  /**
   * Nonblank series key including reporting basis.
   */
  target: string;
  /**
   * Unit of forecasts, actuals and signed errors for this series.
   */
  unit: string;
}
/**
 * Accuracy and paired losses for a single series at one horizon.
 */
export interface ForecastSummary {
  /**
   * Comparable group used for equal-issuer aggregation.
   */
  cohort: string;
  /**
   * Every unordered pair in model-list order, empty without matched observations.
   */
  comparisons: ForecastComparison[];
  /**
   * Candidate origin-vintage sets excluded from the common sample.
   */
  excluded: number;
  /**
   * Number of calendar periods ahead.
   */
  horizon: number;
  /**
   * Reason fiscal-grid inference is suppressed, when applicable.
   */
  inference_unavailable?: string | null;
  /**
   * Entity for this group of forecast errors.
   */
  issuer: string;
  /**
   * Exact pair counts from lag zero through tested depth minus one, empty without eligible tests.
   */
  lag_pairs: number[];
  /**
   * Origins with all named predictions and an available actual.
   */
  matched: number;
  /**
   * Actual revision rule applied to this group.
   */
  policy: ReleasePolicy;
  /**
   * Whether the group consists of post-close estimates.
   */
  post_close: boolean;
  /**
   * Scenario name, separating conditional paths from baseline forecasts.
   */
  scenario: string;
  /**
   * Accuracy and calibration keyed by model name, empty without matched observations.
   */
  scores: {
    [k: string]: ForecastScore;
  };
  /**
   * Recurring update label.
   */
  slot: string;
  /**
   * Series identifier. Scores never pool dissimilar targets or units.
   */
  target: string;
  /**
   * Verified common reporting depth used for testing, absent when unsupported.
   */
  tested_depth?: number | null;
  /**
   * Unit of forecast and actual on this reporting basis.
   */
  unit: string;
}
/**
 * Point and interval accuracy on a model's matched sample.
 */
export interface ForecastScore {
  /**
   * Mean forecast minus actual. Positive bias indicates overprediction.
   */
  bias: number;
  /**
   * Regression of realized outcomes on this model's point forecasts.
   */
  calibration: ForecastCalibration;
  /**
   * Fraction of those intervals containing the actual, absent for zero intervals.
   */
  coverage?: number | null;
  /**
   * Number of observations with any quantile inversion.
   */
  crossings: number;
  /**
   * Predictive 80% interval accuracy, absent without valid quantile pairs.
   */
  interval?: ForecastIntervalScore | null;
  /**
   * Matched predictions with explicit bounds or a valid central decile interval.
   */
  intervals: number;
  /**
   * Mean absolute error in the same units as the target.
   */
  mae: number;
  /**
   * Marginal P10, P50 and P90 scores on supplied observations.
   */
  quantiles: ForecastQuantileScore[];
  /**
   * Root mean squared error in the same units as the target.
   */
  rmse: number;
}
/**
 * Expected forecast schedule, submissions, releases and scoring policy.
 */
export interface ForecastEvaluationSpec {
  /**
   * Dated outcomes and revisions. May be empty before the first publication.
   */
  actuals: ForecastActual[];
  /**
   * Inclusive scoring day in whole days since 1970-01-01.
   */
  as_of: number;
  /**
   * Optional common-date block bootstrap for cohort comparisons.
   */
  bootstrap?: ForecastBootstrap | null;
  /**
   * Frozen attempts, possibly empty. Missing models remain visible as exclusions.
   */
  forecasts: ForecastPoint[];
  /**
   * Fiscal grid, quarterly by default.
   */
  frequency?: ForecastFrequency;
  /**
   * Loss function for paired comparisons. Defaults to absolute error.
   */
  loss?: ForecastLoss;
  /**
   * Ordered list of at least two unique nonblank names. Every comparison requires all named models.
   * The key `__proto__` is reserved for JavaScript object transport.
   */
  models: string[];
  /**
   * Actual revision rule, latest available by default.
   */
  policy?: ReleasePolicy;
  /**
   * Required schedule. Each row expects every named model at one common cutoff.
   */
  schedule: ForecastSchedule[];
}
/**
 * Reconciliation of forecast changes and errors against first and revised outcomes.
 */
export interface ForecastExplanation {
  /**
   * Old-weight effect of changed assumptions, absent without an update.
   */
  assumptions?: number | null;
  /**
   * Weighted remaining first-release error for rerunnable models only.
   */
  borrower_error?: number | null;
  /**
   * Updated less original forecast, absent without a later decision.
   */
  change?: number | null;
  /**
   * One row per model ordered by model name, including entrants and exits.
   */
  contributions: ForecastContribution[];
  /**
   * Original decision day since 1970-01-01.
   */
  decision: number;
  /**
   * Weighted error due to driver assumptions for rerunnable models only.
   */
  driver_error?: number | null;
  /**
   * First release day, absent until an actual is supplied.
   */
  first_day?: number | null;
  /**
   * Original forecast minus first publication, absent without an actual.
   */
  first_error?: number | null;
  /**
   * Original weighted forecast in target units.
   */
  forecast: number;
  /**
   * Revision day, absent without a revision.
   */
  latest_day?: number | null;
  /**
   * Original forecast minus revised publication, absent without a revision.
   */
  latest_error?: number | null;
  /**
   * Net effect of entry and exit, absent without an update.
   */
  membership?: number | null;
  /**
   * Old-weight effect of new information, absent without an update.
   */
  news?: number | null;
  /**
   * Fiscal ordinal of the forecasted outcome.
   */
  period: number;
  /**
   * Old-weight effect of refitting, absent without an update.
   */
  refit?: number | null;
  /**
   * First minus revised publication, absent without a revision.
   */
  revision?: number | null;
  /**
   * Old-weight effect of historical revisions, absent without an update.
   */
  revisions?: number | null;
  /**
   * Weight changes at final levels, absent without an update.
   */
  reweight?: number | null;
  /**
   * Original target identifier including reporting basis and units.
   */
  target: string;
  /**
   * Weighted first-release error without an available rerun.
   */
  unattributed?: number | null;
  /**
   * Updated weighted level, absent without a later decision.
   */
  updated?: number | null;
  /**
   * Later decision day, absent without an update.
   */
  updated_day?: number | null;
}
/**
 * One requested prediction, retaining unavailable cases and their causes.
 */
export interface ForecastRow {
  /**
   * Forecast less the same model's base case, in target units.
   */
  base_delta?: number | null;
  /**
   * Weight and history evidence for a combination.
   */
  combination?: CombinationFit | null;
  /**
   * Relative position in the frozen peer group.
   */
  comparison?: PeerComparison | null;
  /**
   * Decision day since 1970-01-01.
   */
  decision: number;
  /**
   * Draw diagnostics for simulated forecasts. Predictive levels live on the point.
   */
  distribution?: PredictiveDistribution | null;
  /**
   * Forecast less latest management guidance, in target units.
   */
  guidance_gap?: number | null;
  /**
   * Fiscal steps after the decision quarter.
   */
  horizon: number;
  /**
   * Forecasted issuer.
   */
  issuer: string;
  /**
   * Most recently reported target period visible to this decision.
   */
  last_reported?: number | null;
  /**
   * Compounded forecast in the underlying level units, if requested.
   */
  level?: number | null;
  /**
   * Target fiscal quarter.
   */
  period: number;
  /**
   * Canonical scoring and archive submission, including the schedule ID.
   */
  point: ForecastPoint;
  /**
   * Frozen driver and outcome lags for a subsequent explanation with the saved fit.
   */
  projection?: ProjectionPath | null;
  /**
   * Economic path name.
   */
  scenario: string;
  /**
   * Source ID for external or seasonal estimates.
   */
  source?: string | null;
  /**
   * Source publication day since 1970-01-01. It can precede issuance.
   */
  source_available?: number | null;
  /**
   * Forecast target name.
   */
  target: string;
}
/**
 * Leave-one-issuer-out comparison on a common measure and forecast date.
 */
export interface PeerComparison {
  /**
   * Number of eligible peer estimates, excluding the focal borrower.
   */
  count: number;
  /**
   * Focal estimate minus peer median in target units, absent without peers.
   */
  difference?: number | null;
  /**
   * Reasons for excluding other candidates in the supplied membership snapshot.
   */
  excluded: {
    [k: string]: string;
  };
  /**
   * True when larger values are preferred, false when smaller values are preferred.
   */
  higher_better: boolean;
  /**
   * Median peer estimate in target units, absent without comparable peers.
   */
  median?: number | null;
  /**
   * Included issuer identifiers in lexical order.
   */
  peers: string[];
  /**
   * One plus the number of strictly better peers. Ties share a rank.
   */
  rank?: number | null;
}
/**
 * Draw diagnostics. Predictive levels live on the forecast point.
 */
export interface PredictiveDistribution {
  /**
   * Count of available four-quarter aligned residual blocks before sampling.
   */
  blocks: number;
  /**
   * Optional simulated target values, unsorted for paired scenario comparisons.
   */
  draws?: number[] | null;
  /**
   * Failed draws by cause. Any failure suppresses all simulated summaries.
   */
  failures: {
    [k: string]: number;
  };
  /**
   * Fraction of simulated outcomes strictly below zero, absent on a failed draw.
   */
  negative_frequency?: number | null;
  /**
   * Number of attempted simulation paths.
   */
  replications: number;
  /**
   * Seed of the joint simulation, absent for a weighted mixture.
   */
  seed?: number | null;
  /**
   * Number of paths with finite target values.
   */
  successful: number;
}
/**
 * Forecasts by issuer, decision and scenario with fit evidence and a scoring schedule.
 */
export interface ForecastRun {
  /**
   * All target vintages for scoring and the specific historical releases
   * named by forecast bases, even outside the scheduled target periods.
   */
  actuals: ForecastActual[];
  /**
   * Ordered decision snapshots.
   */
  decisions: DecisionResult[];
  /**
   * Forecasts in schedule and model order.
   */
  rows: ForecastRow[];
  /**
   * Expected cases, including those where every model failed.
   */
  schedule: ForecastSchedule[];
}
/**
 * Aligned signal observations and realized forward returns by entity, period and delay.
 */
export interface ForwardReturns {
  /**
   * Excluded decision releases. Defaults to empty for caller-prepared panels.
   */
  exclusions?: SignalExclusion[];
  /**
   * Number of periods held for every observation.
   */
  horizon: number;
  /**
   * Labels for predictors, excluding the regression intercept.
   */
  names: string[];
  /**
   * One row per entity, decision and delay. Retain rows with missing outcomes.
   */
  rows: ForwardRow[];
}
/**
 * A decision snapshot excluded before forming forward returns.
 */
export interface SignalExclusion {
  /**
   * Reason for exclusion from the decision universe.
   */
  reason: string;
  /**
   * Index in the original signal release list.
   */
  source_row: number;
}
/**
 * A characteristic vector fixed at the decision, paired with a later outcome.
 */
export interface ForwardRow {
  /**
   * Waiting periods between the decision and start of the holding window.
   */
  delay: number;
  /**
   * Universe member at the decision, including any subsequent delisting.
   */
  entity: string;
  /**
   * Compounded decimal return over the holding window, absent when not fully observed.
   */
  outcome?: number | null;
  /**
   * Decision period, the date used for inference.
   */
  period: number;
  /**
   * Reason for a missing outcome, optional for caller-prepared panels.
   */
  unavailable?: string | null;
  /**
   * Decision-time characteristic values in panel column order, including missing cells.
   */
  values: (number | null)[];
}
/**
 * Dated signal vintages, returns, execution delays and holding horizon.
 */
export interface ForwardSpec {
  /**
   * Inclusive scoring period. Later realizations and revisions remain hidden.
   */
  as_of: number;
  /**
   * Distinct nonnegative waiting periods before entry. Use `[0]` for immediate entry.
   */
  delays: number[];
  /**
   * Number of consecutive investment periods per holding window, at least one.
   */
  horizon: number;
  /**
   * Unique nonempty characteristic names in signal column order.
   */
  names: string[];
  /**
   * One-period realized returns with publication dates.
   */
  returns: ReturnRelease[];
  /**
   * Decision snapshots, possibly including multiple vintages at different availability dates.
   */
  signals: SignalRelease[];
}
/**
 * Realized total return over a single period, including any distributions.
 */
export interface ReturnRelease {
  /**
   * First observable period, at or after the end of the return interval.
   */
  available: number;
  /**
   * Security identifier, matched exactly to the investment universe.
   */
  entity: string;
  /**
   * Period ending the return interval, on the decision grid.
   */
  period: number;
  /**
   * Simple decimal return of at least −1, or an explicit missing value.
   */
  value?: number | null;
}
/**
 * Characteristic snapshot and universe membership for one investment decision.
 */
export interface SignalRelease {
  /**
   * First observable period. A release after t cannot revise the historical decision.
   */
  available: number;
  /**
   * Security identifier, matched exactly to realized returns.
   */
  entity: string;
  /**
   * Membership at this release, defaulting to true.
   */
  member?: boolean;
  /**
   * Decision period t, on the common consecutive integer grid.
   */
  period: number;
  /**
   * One finite value or explicit missing observation per characteristic in declared order.
   */
  values: (number | null)[];
}
/**
 * Fitted conditional volatility model with residuals and estimation diagnostics.
 */
export interface GarchFit {
  /**
   * Coefficient on squared residuals or centered absolute standardized shocks.
   */
  alpha: number;
  /**
   * Loading on lagged conditional variance or log variance.
   */
  beta: number;
  /**
   * Signed standardized shock loading, present only for EGARCH.
   */
  gamma?: number | null;
  /**
   * Iterations of the best converged deterministic start.
   */
  iterations: number;
  /**
   * Sum of log densities in original units, conditional on the initial variance.
   */
  log_likelihood: number;
  /**
   * One-period expected return, zero for a fixed mean.
   */
  mean: number;
  /**
   * Number of observations including the initialization row.
   */
  n_obs: number;
  /**
   * Names of estimated parameters in standard-error order.
   */
  names: string[];
  /**
   * One-step conditional variance after the final observation.
   */
  next_variance: number;
  /**
   * Fitted Student-t degrees of freedom, absent for normal draws.
   */
  nu?: number | null;
  /**
   * Intercept in variance units for GARCH, in log variance for EGARCH.
   */
  omega: number;
  /**
   * Sum of alpha and beta for GARCH, log-variance coefficient beta for EGARCH.
   */
  persistence: number;
  /**
   * Model used in the conditional likelihood.
   */
  spec: GarchSpec;
  /**
   * Mean-adjusted returns divided by conditional standard deviations.
   */
  standardized_residuals: number[];
  /**
   * Model-based standard errors from observed information, absent near a
   * boundary or if curvature is numerically unresolved.
   */
  std_errors?: number[] | null;
  /**
   * Conditional variances at the observations, including the fixed initialization.
   */
  variance: number[];
}
/**
 * Conditional likelihood model. Defaults to zero-mean Gaussian GARCH.
 */
export interface GarchSpec {
  /**
   * Distribution of the independent standardized innovations.
   */
  distribution?: VolatilityDistribution;
  /**
   * Fixed zero or estimated constant mean.
   */
  mean?: VolatilityMean;
  /**
   * Equation for the conditional variance.
   */
  model?: GarchModel;
}
/**
 * Linear moment estimates with covariance and overidentification diagnostics.
 */
export interface GmmFit {
  /**
   * Structural parameters in original units.
   */
  coefficients: number[];
  /**
   * HC0 sandwich covariance using final residuals, indexed by `names` on both axes.
   */
  covariance: number[][];
  /**
   * Instrument count less parameter count, including any added constants on both sides.
   */
  df: number;
  /**
   * N times the objective for an overidentified, two-step robust fit.
   */
  hansen_j?: number | null;
  /**
   * Moment order, including the leading constant when requested.
   */
  instruments: string[];
  /**
   * Common sample size used by every moment.
   */
  n_obs: number;
  /**
   * Structural coefficient order and covariance axes, with any intercept first.
   */
  names: string[];
  /**
   * Minimized weighted quadratic form in the mean moments, before multiplication by N.
   */
  objective: number;
  /**
   * Upper tail of the asymptotic chi-square law with `df` degrees of freedom.
   */
  p_value?: number | null;
  /**
   * Numerical rank of the weighted moment Jacobian, including any intercept.
   */
  rank: number;
  /**
   * Observed minus structural fitted outcomes in input row order.
   */
  residuals: number[];
  /**
   * Nonnegative coefficient standard errors in the same order as `names`.
   */
  std_errors: number[];
  /**
   * Reason Hansen's test is unavailable, absent when the test is reported.
   */
  unavailable?: string | null;
  /**
   * Weight used for the reported estimates and objective.
   */
  weighting: GmmWeighting;
}
/**
 * Regressor and instrument labels, intercept and moment weighting method.
 */
export interface GmmSpec {
  /**
   * Unique instrument labels in column order. Include exogenous controls used as instruments.
   */
  instruments: string[];
  /**
   * Add a leading constant to both designs. Omit it from the supplied columns.
   */
  intercept: boolean;
  /**
   * Unique regressor labels in column order, including any exogenous controls.
   */
  names: string[];
  /**
   * Choice of moment weight. All three fits use a heteroskedasticity-robust sandwich.
   */
  weighting: GmmWeighting;
}
/**
 * Classical conditional Granger exclusion test in a single equation.
 * The null excludes all lags of the named cause given the other regressors.
 */
export interface GrangerTest {
  /**
   * Zero-based series index whose lags are jointly tested.
   */
  cause: number;
  /**
   * Unrestricted residual degrees of freedom in the response equation.
   */
  df_den: number;
  /**
   * Numerator degrees of freedom, equal to the lag order.
   */
  df_num: number;
  /**
   * Upper-tail F reference probability. Interpret cautiously for unstable systems.
   */
  p_value: number;
  /**
   * Zero-based series index of the response equation.
   */
  response: number;
  /**
   * Homoskedastic Wald F statistic for the joint exclusion.
   */
  statistic: number;
}
/**
 * External guidance as originally issued, including later updates.
 */
export interface Guidance {
  /**
   * Publication day in days since 1970-01-01.
   */
  available: number;
  /**
   * Borrower identifier.
   */
  entity: string;
  /**
   * Stable source key.
   */
  id: string;
  /**
   * External model name, for example `management`.
   */
  model: string;
  /**
   * Name of the forecast measure.
   */
  name: string;
  /**
   * Fiscal quarter covered by this forecast.
   */
  period: number;
  /**
   * Published value in original target units.
   */
  value: number;
}
/**
 * Persistence confidence set and estimated bounds on shock half-life.
 */
export interface HalfLifeInterval {
  /**
   * Estimated shock magnitude half-life in periods, absent for |phi| ≥ 1.
   */
  half_life?: number | null;
  /**
   * Inverted coverage probability for the autoregressive coefficient.
   */
  level: number;
  /**
   * Lower endpoint in periods, zero if the hull contains zero and
   * absent if the only accepted coefficient is a unit root.
   */
  lower?: number | null;
  /**
   * Number of observed one-step transitions.
   */
  n_obs: number;
  /**
   * Unrestricted AR(1) persistence point estimate.
   */
  phi: number;
  /**
   * Lower endpoint of the accepted persistence hull on [−1, 1].
   */
  phi_lower: number;
  /**
   * Upper endpoint of the accepted persistence hull on [−1, 1].
   */
  phi_upper: number;
  /**
   * Number of simulated paths at each grid point.
   */
  replications: number;
  /**
   * Common seed used to reproduce all resampled innovation paths.
   */
  seed: number;
  /**
   * True if no finite upper bound on the half-life can be established.
   */
  unbounded: boolean;
  /**
   * Upper endpoint in periods, absent when a unit root is accepted.
   */
  upper?: number | null;
}
/**
 * Seed, replication count and coverage for autoregressive grid inference.
 */
export interface HalfLifeSpec {
  /**
   * Equal-tail coverage in (0, 1 − 2/(B+1)], default 0.95.
   */
  level?: number;
  /**
   * Number B of resampled paths per candidate, default 999.
   */
  replications?: number;
  /**
   * PCG seed for the innovation indices shared across candidate coefficients.
   */
  seed: number;
}
/**
 * Hurst exponent and dispersion of changes by lag.
 */
export interface HurstFit {
  /**
   * Slope of log standard deviation on log lag, without clipping.
   */
  exponent: number;
  /**
   * Population standard deviations in level units for lags one through
   * `max_lag`. Lag h uses all n_obs − h overlapping differences.
   */
  lag_std_dev: number[];
  /**
   * Largest lag in observation periods, included in the fit.
   */
  max_lag: number;
  /**
   * Number of levels in the input series.
   */
  n_obs: number;
}
/**
 * Input-output quantities, prices and balance diagnostics.
 */
export interface IoFit {
  /**
   * Fraction of supplier sales allocated to each intermediate purchaser.
   */
  allocation: number[][];
  /**
   * Multipliers with endogenous household demand if requested.
   */
  closed?: IoMultipliers | null;
  /**
   * Final demand changes including implied sales of fixed-output industries.
   */
  demand_change: number[];
  /**
   * Counterfactual extraction losses if requested.
   */
  extraction?: ExtractionLoss | null;
  /**
   * Supply allocation inverse, related by output scaling on the active sectors.
   */
  ghosh_inverse: number[][];
  /**
   * Descriptive Ghosh pass-through, expressed as changes from unit prices.
   */
  ghosh_price_change: number[];
  /**
   * Total requirements per unit of exogenous demand, including direct output.
   */
  leontief_inverse: number[][];
  /**
   * Leontief cost pass-through, expressed as changes from unit prices.
   */
  leontief_price_change: number[];
  /**
   * Source and valuation units copied from the table.
   */
  metadata?: IoMetadata | null;
  /**
   * Sector linkages and distances based on the open table.
   */
  network: IoNetwork;
  /**
   * Open multipliers. Output multipliers also measure downstreamness.
   */
  open: IoMultipliers;
  /**
   * Baseline output in table units. Zero indicates an inactive industry.
   */
  output: number[];
  /**
   * Output responses to the demand experiment in table units.
   */
  output_change: number[];
  /**
   * Labels shared by all vectors and both matrix axes.
   */
  sectors: string[];
  /**
   * Inputs per unit of purchasing-sector output, by supplier and purchaser.
   */
  technical: number[][];
  /**
   * Baseline value added by sector in table units.
   */
  value_added: number[];
  /**
   * Sector value-added responses at unchanged primary-input coefficients.
   */
  value_added_change: number[];
}
/**
 * Effects of one additional table unit of exogenous final demand by sector.
 */
export interface IoMultipliers {
  /**
   * Jobs per unit of demand when employment is available.
   */
  employment?: number[] | null;
  /**
   * Economy-wide labor payments per unit of demand when income is available.
   */
  income?: number[] | null;
  /**
   * Economy-wide gross output per unit of demand.
   */
  output: number[];
}
/**
 * Interindustry linkage statistics with zero scores for inactive sectors.
 */
export interface IoNetwork {
  /**
   * Mean-normalized column sums of the Leontief inverse.
   */
  backward: number[];
  /**
   * Rasmussen quadrants with Ghosh forward linkages.
   */
  classification: Linkage[];
  /**
   * Herfindahl concentration of shares in aggregate gross output.
   */
  concentration: number;
  /**
   * Mean-normalized row sums of the Ghosh inverse.
   */
  forward: number[];
  /**
   * Number of distinct other suppliers to each sector.
   */
  in_degree: number[];
  /**
   * Rasmussen quadrants with Leontief forward linkages.
   */
  leontief_classification: Linkage[];
  /**
   * Mean-normalized row sums of the Leontief inverse.
   */
  leontief_forward: number[];
  /**
   * Population standard deviation of open output multipliers across active sectors.
   */
  multiplier_dispersion: number;
  /**
   * Number of distinct other customers of each sector.
   */
  out_degree: number[];
  /**
   * Average steps along intermediate paths, excluding the zero-step identity.
   * A missing cell denotes no path from the row to the column.
   */
  propagation_lengths: (number | null)[][];
  /**
   * Ghosh row sums measuring distance from final demand.
   */
  upstreamness: number[];
}
/**
 * Instrumental-variable estimates, covariance and first-stage diagnostics.
 */
export interface IvFit {
  /**
   * Joint test that the excluded instrument coefficients in the first stage are zero.
   */
  first_stage: ArTest;
  /**
   * Structural estimates in intercept, controls and treatment order, with structural errors.
   */
  fit: LinearFit;
  /**
   * Absorption and original-row provenance for panel fits only.
   */
  panel?: PanelSummary | null;
  /**
   * Fraction of treatment variation after controls explained by the excluded instruments.
   */
  partial_r_squared: number;
}
/**
 * Instrumental-variable specification and inference choices.
 */
export interface IvSpec {
  /**
   * Exogenous columns included in both stages, in input order. May be empty.
   */
  controls: string[];
  /**
   * Classical or HC1 for cross sections, entity-clustered CR0 or CR1 for panels.
   */
  covariance: Covariance;
  /**
   * Excluded instrument names in input order, disjoint from controls and treatment.
   */
  instruments: string[];
  /**
   * Include a constant in both stages. Fixed effects require `false`.
   */
  intercept: boolean;
  /**
   * Two-sided coefficient interval coverage as a fraction strictly between zero and one.
   */
  level: number;
  /**
   * Unit and period identifiers for fixed effects. Omit for cross sections.
   */
  panel?: PanelIndex | null;
  /**
   * Name of the single endogenous regressor, reported last in the structural fit.
   */
  treatment: string;
}
/**
 * Rank tests using the upper tails of the asymptotic null distributions.
 */
export interface JohansenRank {
  /**
   * Largest remaining eigenvalue statistic comparing r with r + 1.
   */
  max_eigen: number;
  /**
   * Maximum eigenvalue critical values at 10%, 5% and 1%, in that order.
   *
   * @minItems 3
   * @maxItems 3
   */
  max_eigen_critical: [number, number, number];
  /**
   * Null rank r, from zero through the number of series minus one.
   */
  rank: number;
  /**
   * Trace statistic testing rank at most r against higher ranks.
   */
  trace: number;
  /**
   * Trace critical values at significance levels 10%, 5% and 1%, in that order.
   *
   * @minItems 3
   * @maxItems 3
   */
  trace_critical: [number, number, number];
}
/**
 * Series labels, VAR order and deterministic terms for a cointegration rank test.
 */
export interface JohansenSpec {
  /**
   * Positive order p of the levels VAR. The test partials out p − 1 lagged changes.
   */
  lags: number;
  /**
   * Two to twelve unique labels, in input column and hedge order.
   */
  names: string[];
  /**
   * Unrestricted terms in the change equations. None, a constant alone or
   * a constant and time trend correspond to Johansen cases I, III and V.
   */
  regression: AdfRegression;
}
/**
 * Estimated cointegrating vectors and trace and maximum-eigenvalue rank tests.
 */
export interface JohansenTest {
  /**
   * Squared canonical correlations in descending order.
   */
  eigenvalues: number[];
  /**
   * First rank retained by the sequential 5% maximum eigenvalue tests, or full rank.
   */
  max_eigen_rank: number;
  /**
   * Common rows after excluding the first p observations.
   */
  n_obs: number;
  /**
   * Series order, level lags and deterministic specification.
   */
  spec: JohansenSpec;
  /**
   * Tests in increasing order of the null rank.
   */
  tests: JohansenRank[];
  /**
   * First rank retained by the sequential 5% trace tests, or full rank.
   */
  trace_rank: number;
  /**
   * One vector per eigenvalue, in original column order. The largest
   * absolute entry is scaled to +1. Use the leading r rows for rank r.
   */
  vectors: number[][];
}
/**
 * One component's bootstrap test, with unbounded endpoints represented by null.
 */
export interface JointMetric {
  /**
   * Probability adjusted across all returned metrics.
   */
  adjusted_p_value: number;
  /**
   * Estimate on the full original sample.
   */
  estimate: number;
  /**
   * Pointwise lower confidence bound, absent for a less-than alternative.
   */
  lower?: number | null;
  /**
   * Callback output key, or `value` for a scalar.
   */
  name: string;
  /**
   * Hypothesized value in metric units.
   */
  null_value: number;
  /**
   * Unadjusted bootstrap probability, including ties and the plus-one correction.
   */
  p_value: number;
  /**
   * Single-step maximum-statistic lower bound, absent for a less-than alternative.
   */
  simultaneous_lower?: number | null;
  /**
   * Single-step maximum-statistic upper bound, absent for a greater-than alternative.
   */
  simultaneous_upper?: number | null;
  /**
   * Signed difference from the null divided by the bootstrap standard error.
   */
  statistic: number;
  /**
   * Sample standard deviation across bootstrap estimates.
   */
  std_error: number;
  /**
   * Pointwise upper confidence bound, absent for a greater-than alternative.
   */
  upper?: number | null;
}
/**
 * Resampling controls, column labels and nulls for simultaneous metric inference.
 */
export interface JointMetricSpec {
  /**
   * Correction for the p-values. Defaults to Romano–Wolf.
   */
  adjustment?: PValueAdjustment;
  /**
   * Common alternative for all metrics. Defaults to two-sided.
   */
  alternative?: Alternative;
  /**
   * Consecutive observations per block, from one to half the row count.
   */
  block_length: number;
  /**
   * Pointwise and simultaneous confidence level in (0, B/(B+1)]. Defaults to 0.95.
   */
  level?: number;
  /**
   * Unique nonblank input names in matrix column order.
   */
  names: string[];
  /**
   * Finite nulls in metric units keyed by every output label, or empty for all zeros.
   */
  null_values?: {
    [k: string]: number;
  };
  /**
   * Number of bootstrap replications B, at least two. Defaults to 999.
   */
  replications?: number;
  /**
   * PCG seed for the common draw stream.
   */
  seed: number;
}
/**
 * Joint metric estimates, adjusted probabilities, intervals and bootstrap covariance.
 */
export interface JointMetricTest {
  /**
   * Bootstrap sample covariance matrix in the same order on both axes.
   */
  covariance: number[][];
  /**
   * Tests in lexicographic order of output labels.
   */
  metrics: JointMetric[];
  /**
   * Number of aligned dates.
   */
  n_obs: number;
  /**
   * Input labels, resampling settings and requested hypotheses.
   */
  spec: JointMetricSpec;
}
/**
 * State-space filtered and smoothed estimates with likelihood diagnostics.
 */
export interface KalmanFit {
  /**
   * k × k state covariance per date after the measurement update.
   */
  filtered_covariance: number[];
  /**
   * k state means per date including measurements at that date.
   */
  filtered_mean: number[];
  /**
   * m × m observation covariance per horizon, including measurement noise.
   */
  forecast_covariance: number[];
  /**
   * m observation means per horizon, starting one period past the sample.
   */
  forecast_mean: number[];
  /**
   * Gaussian log likelihood of the observed cells, including normalizing constants.
   */
  log_likelihood: number;
  /**
   * Total number of observed scalar measurements in the likelihood.
   */
  observed: number;
  /**
   * In-sample period count, including completely missing dates.
   */
  periods: number;
  /**
   * k × k state covariance per date before the measurement update.
   */
  predicted_covariance: number[];
  /**
   * k state means per date given all strictly earlier observations.
   */
  predicted_mean: number[];
  /**
   * Number m of series per date.
   */
  series: number;
  /**
   * k × k state covariance per date given the entire sample.
   */
  smoothed_covariance: number[];
  /**
   * k state means per date given the entire sample.
   */
  smoothed_mean: number[];
  /**
   * State dimension k.
   */
  states: number;
}
/**
 * Linear Gaussian state-space model specification.
 */
export interface KalmanSpec {
  /**
   * Number of future periods to predict. Zero returns empty forecast arrays.
   */
  horizon: number;
  /**
   * Prior k × k covariance at the first observation date, before conditioning.
   */
  initial_covariance: number[];
  /**
   * Prior state mean at the first observation date. Its positive length defines k.
   */
  initial_mean: number[];
  /**
   * m × m covariance of measurement error v, including same-date correlations.
   */
  measurement_covariance: number[];
  /**
   * m × k matrix Z, one row of state loadings per observed series.
   */
  observation: number[];
  /**
   * Intercepts d in observation units. The positive length defines m.
   */
  observation_offset: number[];
  /**
   * k × k covariance of one period's state shock w.
   */
  process_covariance: number[];
  /**
   * k entries of the per-period drift c, in state units.
   */
  state_offset: number[];
  /**
   * k × k matrix T mapping today's state to the next period.
   */
  transition: number[];
}
/**
 * Deterministic terms and bandwidth for the stationarity null.
 */
export interface KpssSpec {
  /**
   * Largest included Bartlett lag, between zero and N − 1.
   */
  bandwidth: number;
  /**
   * Deterministic terms removed before calculating partial sums.
   */
  regression: KpssRegression;
}
/**
 * KPSS statistic and stationarity test with tabulated tail bounds.
 */
export interface KpssTest {
  /**
   * Largest included Bartlett lag.
   */
  bandwidth: number;
  /**
   * Critical value at 10% significance.
   */
  critical_10pct: number;
  /**
   * Critical value at 1% significance.
   */
  critical_1pct: number;
  /**
   * Critical value at 2.5% significance.
   */
  critical_2_5pct: number;
  /**
   * Critical value at 5% significance.
   */
  critical_5pct: number;
  /**
   * Number of levels in the series.
   */
  n_obs: number;
  /**
   * Direction beyond the table, absent for an in-range statistic.
   */
  p_bound?: KpssBound | null;
  /**
   * Interpolated asymptotic probability, clipped to the published 1–10% range.
   */
  p_value: number;
  /**
   * Fitted deterministic component under the null hypothesis.
   */
  regression: KpssRegression;
  /**
   * Sum of squared partial sums divided by N² and the long-run variance.
   */
  statistic: number;
}
/**
 * Gaussian system information criteria on a fixed estimation window.
 */
export interface LagScore {
  /**
   * Akaike criterion per observation, with smaller values preferred.
   */
  aic: number;
  /**
   * Schwarz Bayesian criterion per observation, with smaller values preferred.
   */
  bic: number;
  /**
   * Hannan–Quinn criterion per observation, with smaller values preferred.
   */
  hq: number;
  /**
   * Number of lags in each equation.
   */
  lags: number;
}
/**
 * VAR lag scores and selected orders on a common estimation window.
 */
export interface LagSelection {
  /**
   * Order with minimum Akaike criterion.
   */
  aic: number;
  /**
   * Order with minimum Schwarz Bayesian criterion.
   */
  bic: number;
  /**
   * Order with minimum Hannan–Quinn criterion.
   */
  hq: number;
  /**
   * Number of observations used by every candidate after maximum lag trimming.
   */
  nobs: number;
  /**
   * Scores in increasing lag order starting at one.
   */
  scores: LagScore[];
}
/**
 * Names, intercept, covariance estimator, confidence level and optional observation weights or clusters.
 */
export interface LinearSpec {
  /**
   * First grouping dimension, one code per observation for all clustered methods.
   */
  clusters?: number[] | null;
  /**
   * Sampling covariance used for standard errors, tests and intervals.
   */
  covariance: Covariance;
  /**
   * Fit an additional constant and report it before the slopes.
   */
  intercept: boolean;
  /**
   * Two-sided coverage probability, strictly between zero and one.
   */
  level: number;
  /**
   * Distinct slope labels in design order. Exclude the automatically named intercept.
   */
  names: string[];
  /**
   * Second grouping dimension, one code per observation for two-way clustering only.
   */
  other_clusters?: number[] | null;
  /**
   * Strictly increasing integer ordinals for HAC. Gaps preserve their length.
   * Omit for consecutive observations or any other covariance estimator.
   */
  periods?: number[] | null;
  /**
   * Positive finite inverse-variance weights, one per row. None gives OLS.
   */
  weights?: number[] | null;
}
/**
 * Log odds coefficients, event probabilities, log likelihood and optional standard errors.
 */
export interface LogitFit {
  /**
   * Changes in log odds per unit of the original predictors.
   */
  coefficients: number[];
  /**
   * Whether the first coefficient is the constant.
   */
  intercept: boolean;
  /**
   * Number of damped Fisher scoring updates.
   */
  iterations: number;
  /**
   * Summed Bernoulli log likelihood at the reported coefficients, excluding any penalty.
   */
  log_likelihood: number;
  /**
   * Number of binary outcomes used in estimation.
   */
  n_obs: number;
  /**
   * Coefficient order, with "intercept" first when estimated.
   */
  names: string[];
  /**
   * Fitted probabilities of outcome one in training row order.
   */
  probabilities: number[];
  /**
   * Applied ridge multiplier on the summed likelihood scale.
   */
  ridge: number;
  /**
   * Model-based standard errors from inverse Fisher information, absent for positive ridge.
   */
  std_errors?: number[] | null;
}
/**
 * Binary logit predictor labels, intercept and optional ridge penalty.
 */
export interface LogitSpec {
  /**
   * Estimate an unpenalized constant before the slopes.
   */
  intercept: boolean;
  /**
   * Unique nonblank predictor labels in column order, excluding any implicit intercept.
   */
  names: string[];
  /**
   * Nonnegative multiplier of half the squared slope norm added to summed negative
   * log likelihood. Defaults to zero. Predictors are not standardized.
   */
  ridge?: number;
}
/**
 * Regime parameters, transition probabilities and filtered and smoothed state probabilities.
 */
export interface MarkovFit {
  /**
   * Expected uninterrupted spell lengths in observation periods.
   *
   * @minItems 2
   * @maxItems 2
   */
  durations: [number, number];
  /**
   * State probabilities conditional on observations through each row and the fitted parameters.
   */
  filtered: [number, number][];
  /**
   * Number of BFGS refinement iterations after the EM initialization.
   */
  iterations: number;
  /**
   * Stationary-initialized log likelihood in original units.
   */
  log_likelihood: number;
  /**
   * Conditional means in input units, one per state.
   *
   * @minItems 2
   * @maxItems 2
   */
  means: [number, number];
  /**
   * Number of consecutive observations in the fitted path.
   */
  n_obs: number;
  /**
   * Retrospective state probabilities conditional on the entire supplied path.
   */
  smoothed: [number, number][];
  /**
   * Transition probabilities from state i (row) to state j (column).
   *
   * @minItems 2
   * @maxItems 2
   */
  transition: [[number, number], [number, number]];
  /**
   * Conditional innovation variances in squared input units.
   *
   * @minItems 2
   * @maxItems 2
   */
  variances: [number, number];
}
/**
 * AR(1) parameters with equilibrium and shock half-life for stable fits.
 */
export interface MeanReversion {
  /**
   * Long-run mean in level units, absent unless |phi| < 1.
   */
  equilibrium?: number | null;
  /**
   * Periods for a shock's magnitude to halve, absent unless |phi| < 1.
   * Zero denotes no persistence beyond the current observation.
   */
  half_life?: number | null;
  /**
   * Fitted constant in the original level units.
   */
  intercept: number;
  /**
   * Number of adjacent transitions, one fewer than the number of levels.
   */
  n_obs: number;
  /**
   * Dimensionless one-period persistence. Negative values imply oscillation.
   */
  phi: number;
}
/**
 * Point-in-time eligibility and classification of a peer.
 */
export interface Membership {
  /**
   * False removes the issuer from this date forward.
   */
  active: boolean;
  /**
   * First effective publication day in days since 1970-01-01.
   */
  available: number;
  /**
   * Size and currency bucket for comparable dollar measures.
   */
  comparable: string;
  /**
   * Issuer identifier.
   */
  entity: string;
  /**
   * Reserve this name for evaluation and exclude it from panel estimation.
   */
  holdout?: boolean;
  /**
   * Source key of this membership record.
   */
  id: string;
  /**
   * Sector used for estimation and comparison.
   */
  sector: string;
}
/**
 * Hypothesized value and circular block bootstrap settings for a scalar statistic.
 */
export interface MetricSpec {
  /**
   * Consecutive observations per block, from one (independent rows) to floor(N/2).
   */
  block_length: number;
  /**
   * Two-sided confidence level in (0, B/(B+1)]. Defaults to 0.95.
   */
  level?: number;
  /**
   * Hypothesized value of the metric or of A minus B, in metric units. Defaults to zero.
   */
  null_value?: number;
  /**
   * Number B of bootstrap samples. Defaults to 999. At least two are required.
   */
  replications?: number;
  /**
   * Reproducible seed for the row-index stream shared by the input series.
   */
  seed: number;
}
/**
 * One-sample or paired metric estimate with bootstrap uncertainty and a two-sided test.
 */
export interface MetricTest {
  /**
   * Number of consecutive periods per block, truncating the final block as needed.
   */
  block_length: number;
  /**
   * Tested quantity, A alone or A minus B.
   */
  estimate: number;
  /**
   * Metric computed on the first original sample.
   */
  estimate_a: number;
  /**
   * Metric on the paired sample, absent for a one-sample test.
   */
  estimate_b?: number | null;
  /**
   * Requested pointwise confidence level.
   */
  level: number;
  /**
   * Lower bound of the symmetric confidence interval for the tested quantity.
   */
  lower: number;
  /**
   * Number of consecutive periods per series.
   */
  n_obs: number;
  /**
   * Hypothesized value of the tested quantity.
   */
  null_value: number;
  /**
   * Two-sided probability from absolute centered bootstrap errors, with a plus-one correction.
   */
  p_value: number;
  /**
   * Number of bootstrap samples evaluated.
   */
  replications: number;
  /**
   * Seed used for the row-index stream.
   */
  seed: number;
  /**
   * Sample standard deviation of the bootstrap estimates.
   */
  std_error: number;
  /**
   * Upper bound of the symmetric confidence interval for the tested quantity.
   */
  upper: number;
}
/**
 * One vintage of an indicator already mapped to a fiscal quarter by date.
 */
export interface MonthlyRelease {
  /**
   * First observable day in whole days since 1970-01-01.
   */
  available: number;
  /**
   * Unique release ID, including the revision identity.
   */
  id: string;
  /**
   * One-based month within the mapped fiscal quarter, from 1 to 3.
   */
  month: number;
  /**
   * Indicator name, with one consistent level unit across all vintages.
   */
  name: string;
  /**
   * Fiscal quarter ordinal, increasing by one between adjacent quarters.
   */
  period: number;
  /**
   * Finite level in indicator units, or a decimal rate for a rate series.
   */
  value: number;
}
/**
 * Point-in-time bridge inputs shared by decisions on one fiscal calendar.
 */
export interface NowcastSpec {
  /**
   * Minimum aligned prior forecast errors for sample covariance, at least two.
   */
  min_errors: number;
  /**
   * Minimum eligible quarterly outcomes per equation, at least four.
   */
  min_history: number;
  /**
   * Unsorted monthly releases. A later availability day denotes a revision.
   */
  monthly: MonthlyRelease[];
  /**
   * Distinct target and indicator pairs. Each eligible equation gets one vote.
   */
  rules: BridgeRule[];
}
/**
 * Ornstein–Uhlenbeck parameters calibrated from equally spaced observations.
 */
export interface OuFit {
  /**
   * Instantaneous diffusion in level units per square root of time.
   */
  diffusion: number;
  /**
   * Estimated long-run mean in level units.
   */
  equilibrium: number;
  /**
   * Time for the conditional mean deviation to halve, in time units.
   */
  half_life: number;
  /**
   * Number of one-step transitions.
   */
  n_obs: number;
  /**
   * Fitted one-step persistence, strictly between zero and one.
   */
  phi: number;
  /**
   * Positive speed of reversion per time unit.
   */
  speed: number;
  /**
   * Long-run marginal standard deviation in level units.
   */
  stationary_volatility: number;
  /**
   * Elapsed time per sample, in the caller's chosen unit.
   */
  time_step: number;
}
/**
 * Cross-sectional residual dependence with pairwise overlap and Pesaran CD diagnostics.
 */
export interface PanelDependence {
  /**
   * Signed CD statistic, available only for full pair support without date absorption.
   */
  cd?: number | null;
  /**
   * Number of entities after singleton removal.
   */
  entities: number;
  /**
   * Number of distinct entity pairs with insufficient overlap or no residual variation.
   */
  excluded_pairs: number;
  /**
   * Unweighted mean absolute correlation over the same valid pairs.
   */
  mean_absolute_correlation?: number | null;
  /**
   * Unweighted mean over valid pairs, absent when no correlations are defined.
   */
  mean_correlation?: number | null;
  /**
   * Two-sided asymptotic standard normal probability for the null of independence.
   */
  p_value?: number | null;
  /**
   * All unordered pairs, sorted by left then right entity code.
   */
  pairs: PanelPair[];
  /**
   * Why inference is absent, one of `too_few_entities`, `time_effects` or `undefined_pairs`.
   */
  reason?: string | null;
  /**
   * Number of distinct entity pairs with defined residual correlation.
   */
  valid_pairs: number;
}
/**
 * Residual correlation for two distinct entities over exactly shared periods.
 */
export interface PanelPair {
  /**
   * Pearson correlation after centring each residual series on the shared dates.
   */
  correlation?: number | null;
  /**
   * Smaller entity code in this unordered pair.
   */
  left: number;
  /**
   * Number of retained periods observed for both entities.
   */
  overlap: number;
  /**
   * `insufficient_overlap` for fewer than two dates or `constant_residuals` for
   * zero variation, including residuals indistinguishable from numerical noise.
   */
  reason?: string | null;
  /**
   * Larger entity code in this unordered pair.
   */
  right: number;
}
/**
 * Training means and scales, loadings, scores, residuals and retained variance.
 */
export interface PcaFit {
  /**
   * Number of retained axes, in decreasing order of variance.
   */
  components: number;
  /**
   * Sample variances of the retained scores, using an n − 1 divisor.
   */
  eigenvalues: number[];
  /**
   * Fraction of total transformed variance explained by each retained axis.
   */
  explained_variance: number[];
  /**
   * Orthonormal directions indexed by series, then retained component.
   */
  loadings: number[][];
  /**
   * Training arithmetic means in original series units.
   */
  means: number[];
  /**
   * Training observation count.
   */
  n_obs: number;
  /**
   * Original series labels in input column order.
   */
  names: string[];
  /**
   * Numerical rank of the transformed training matrix before truncation.
   */
  rank: number;
  /**
   * Original minus reconstructed training data in original units, row by series.
   */
  residuals: number[][];
  /**
   * Training sample standard deviations, or ones for centring alone.
   */
  scales: number[];
  /**
   * Transformed training observations projected onto the axes, row by component.
   */
  scores: number[][];
  /**
   * Singular values of the transformed data for the retained axes.
   */
  singular_values: number[];
  /**
   * Whether training series were divided by sample standard deviations.
   */
  standardize: boolean;
}
/**
 * Series order, scaling and principal component selection.
 */
export interface PcaSpec {
  /**
   * Positive retained rank. Supply exactly one of `components` and `threshold`.
   */
  components?: number | null;
  /**
   * Unique nonblank series labels in input column order.
   */
  names: string[];
  /**
   * After centring, divide by training sample standard deviations (n − 1 divisor).
   */
  standardize: boolean;
  /**
   * Smallest cumulative variance fraction to retain, in (0, 1].
   */
  threshold?: number | null;
}
/**
 * Conditional means with pointwise confidence intervals for new linear design rows.
 */
export interface Prediction {
  /**
   * Two-sided coverage probability inherited from the regression.
   */
  level: number;
  /**
   * Pointwise lower bounds in response units.
   */
  lower: number[];
  /**
   * Predicted means in the units of the fitted response.
   */
  mean: number[];
  /**
   * Standard errors of the fitted means, excluding new observation noise.
   */
  std_errors: number[];
  /**
   * Pointwise upper bounds in response units.
   */
  upper: number[];
}
/**
 * Conditional quantile coefficients, fitted values and solver diagnostics.
 */
export interface QuantileFit {
  /**
   * Coefficients in original units, by quantile then term.
   */
  coefficients: number[][];
  /**
   * Total adjacent quantile inversions over the fitted observations, excluding numerical ties.
   */
  crossings: number;
  /**
   * Absolute difference between the realized loss and its dual bound, in response units.
   */
  duality_gaps: number[];
  /**
   * Largest normalized constraint violation per quantile, including the residual decomposition.
   */
  feasibility: number[];
  /**
   * Conditional quantiles in response units, by quantile then training observation.
   */
  fitted: number[][];
  /**
   * Whether each coefficient vector includes a leading constant.
   */
  intercept: boolean;
  /**
   * Interior point iterations in quantile order, zero for exact intercept-only fits.
   */
  iterations: number[];
  /**
   * Number of observations used for every fit.
   */
  n_obs: number;
  /**
   * Coefficient labels, starting with "intercept" when a constant was fitted.
   */
  names: string[];
  /**
   * Summed asymmetric absolute losses in original response units, one per quantile.
   */
  objectives: number[];
  /**
   * Probability associated with each row of coefficients and fitted values.
   */
  quantiles: number[];
  /**
   * Observed minus fitted responses, by quantile then training observation.
   */
  residuals: number[][];
  /**
   * Optional bootstrap summaries flattened in quantile-major, then coefficient order.
   */
  uncertainty?: BootstrapFit | null;
}
/**
 * Predictions in quantile order with adjacent crossing count.
 */
export interface QuantilePrediction {
  /**
   * Adjacent inversions summed over observations, excluding numerical ties.
   */
  crossings: number;
  /**
   * Responses in original units, by quantile then new observation.
   */
  predictions: number[][];
}
/**
 * Conditional quantiles, design labels and optional pairs bootstrap settings.
 */
export interface QuantileSpec {
  /**
   * Optional paired resampling of rows or entire clusters, shared across quantiles.
   */
  bootstrap?: BootstrapSpec | null;
  /**
   * Estimate a separate constant for each probability.
   */
  intercept: boolean;
  /**
   * Unique slope labels in predictor order, excluding the implicit intercept.
   */
  names: string[];
  /**
   * Strictly increasing probabilities in (0, 1). Supply 0.5 for the median.
   */
  quantiles: number[];
}
/**
 * Quarterly borrower decisions, dated releases, guidance, drivers and forecast models.
 */
export interface QuarterlyForecastSpec {
  /**
   * Earlier forecasts preceding this replay. Outcomes come from dated releases.
   */
  archive?: ArchivedForecast[];
  /**
   * Optional coefficient bootstrap in the direct quantile models.
   */
  bootstrap?: BootstrapSpec | null;
  /**
   * Fiscal ends required for forward horizons and historical slot matching.
   */
  calendar?: FiscalPeriod[];
  /**
   * Additional forecasts with weights frozen at each decision.
   */
  combinations?: Blend[];
  /**
   * All expected decisions, including those for which inputs may be missing.
   */
  decisions: Decision[];
  /**
   * Common macroeconomic series in path order.
   */
  drivers?: Driver[];
  /**
   * External forecasts including budgets and revisions.
   */
  guidance?: Guidance[];
  /**
   * Issuers to predict. Other supplied issuers can contribute to estimation.
   */
  issuers: string[];
  /**
   * Maximum VAR lag order in quarterly periods. Defaults to one.
   */
  max_lags?: number;
  /**
   * Point-in-time panel membership changes.
   */
  membership?: Membership[];
  /**
   * Named external models or seasonal, arima, dynamic, pooled, within and quantile.
   */
  models: string[];
  /**
   * Monthly releases and bridge equations for the unfinished macro history.
   */
  nowcast?: NowcastSpec | null;
  /**
   * Actual vintage permitted when estimating combination weights.
   */
  policy?: ReleasePolicy;
  /**
   * Quarterly releases including earlier versions of revised values.
   */
  releases: Release[];
  /**
   * Additional driver restrictions relative to the baseline.
   */
  scenarios?: Scenario[];
  /**
   * Propagate economic and borrower shocks with fixed fitted coefficients.
   */
  simulation?: SimulationSpec | null;
  /**
   * Named outcomes and driver sets.
   */
  targets: Target[];
  /**
   * Use issuer and period clustering for panel fits instead of issuer clustering.
   */
  two_way?: boolean;
  /**
   * Fixed length of the training window in fiscal quarters. Omit to expand.
   */
  window?: number | null;
}
/**
 * One observed scalar, possibly revising an earlier release of the same series.
 */
export interface Release {
  /**
   * First publication day of this version, in days since 1970-01-01.
   */
  available: number;
  /**
   * Issuer key, or `macro` for a common economic series.
   */
  entity: string;
  /**
   * Unique source ID, stable under input reordering.
   */
  id: string;
  /**
   * Series name. Keep one unit and accounting basis per name.
   */
  name: string;
  /**
   * Fiscal quarter being measured.
   */
  period: number;
  /**
   * Final day covered, in days since 1970-01-01.
   */
  period_end: number;
  /**
   * Observation in the declared series units, with genuine zeros retained.
   */
  value: number;
}
/**
 * A named set of simultaneous restrictions on quarterly driver coordinates.
 */
export interface Scenario {
  /**
   * Nonblank unique scenario key. The unrestricted path reserves "base".
   */
  name: string;
  /**
   * Nonempty restrictions with independent guidance errors.
   */
  restrictions: Restriction[];
}
/**
 * Fixed-parameter forecast simulation with independent macro and borrower streams.
 */
export interface SimulationSpec {
  /**
   * Requested number of joint paths, at least two. No failed draws are replaced.
   */
  replications: number;
  /**
   * Include complete simulated values in replication order for each reported target.
   * Defaults to false. Summaries do not depend on this choice.
   */
  retain_draws?: boolean;
  /**
   * Unsigned seed shared across paired scenarios with the same axes and training sample.
   */
  seed: number;
}
/**
 * Target and predictor selection for one borrower equation.
 */
export interface Target {
  /**
   * Lag candidates. Names outside the macro list are lagged borrower exposures.
   */
  dynamics?: ArdlSpec | null;
  /**
   * Positive level series for compounding arithmetic quarterly growth.
   */
  growth_of?: string | null;
  /**
   * True to rank larger peer values first.
   */
  higher_better: boolean;
  /**
   * Predictors with separate sector slopes in the pooled model.
   */
  interactions?: string[];
  /**
   * Series name on actuals and external forecasts.
   */
  name: string;
  /**
   * Reporting units, e.g. `USD` or `decimal`.
   */
  unit: string;
}
/**
 * Regression-discontinuity estimates, uncertainty and local sample diagnostics.
 */
export interface RdFit {
  /**
   * Local-linear half-width in score units.
   */
  bandwidth: number;
  /**
   * Local-quadratic half-width in score units.
   */
  bias_bandwidth: number;
  /**
   * Estimate with the leading local-linear bias removed.
   */
  bias_corrected: number;
  /**
   * Lower endpoint of the conventional interval.
   */
  ci_lower: number;
  /**
   * Upper endpoint of the conventional interval.
   */
  ci_upper: number;
  /**
   * Score at the discontinuity.
   */
  cutoff: number;
  /**
   * Number of distinct scores on the left in the local-linear sample.
   */
  distinct_left: number;
  /**
   * Number of distinct scores on the right in the local-linear sample.
   */
  distinct_right: number;
  /**
   * Local-linear outcome jump, divided by the treatment jump for fuzzy designs.
   */
  estimate: number;
  /**
   * Two-sided coverage probability for both intervals.
   */
  level: number;
  /**
   * Local-linear observations strictly below the cutoff.
   */
  n_left: number;
  /**
   * Local-linear observations at or above the cutoff.
   */
  n_right: number;
  /**
   * Uncorrected outcome discontinuity in outcome units.
   */
  outcome_jump: number;
  /**
   * Number of distinct scores on the left in the pilot sample.
   */
  pilot_distinct_left: number;
  /**
   * Number of distinct scores on the right in the pilot sample.
   */
  pilot_distinct_right: number;
  /**
   * Quadratic pilot observations strictly below the cutoff.
   */
  pilot_n_left: number;
  /**
   * Quadratic pilot observations at or above the cutoff.
   */
  pilot_n_right: number;
  /**
   * Zero-based original indices with positive pilot kernel weights.
   */
  pilot_rows: number[];
  /**
   * Lower endpoint of the robust bias-corrected interval.
   */
  robust_ci_lower: number;
  /**
   * Upper endpoint of the robust bias-corrected interval.
   */
  robust_ci_upper: number;
  /**
   * HC0 standard error accounting for estimation of the bias.
   */
  robust_std_error: number;
  /**
   * Zero-based original indices with positive local-linear kernel weights.
   */
  rows: number[];
  /**
   * Conventional HC0 standard error in effect units.
   */
  std_error: number;
  /**
   * Uncorrected first-stage discontinuity, absent for sharp designs.
   */
  treatment_jump?: number | null;
  /**
   * Conventional HC0 first-stage standard error, absent for sharp designs.
   */
  treatment_std_error?: number | null;
  /**
   * True when the fuzzy first-stage normal interval includes zero.
   */
  weak_treatment: boolean;
}
/**
 * Regression-discontinuity cutoff, bandwidth and polynomial specification.
 */
export interface RdSpec {
  /**
   * Positive finite half-width of the local-linear fit, in score units.
   */
  bandwidth: number;
  /**
   * Positive finite half-width of the local-quadratic pilot, in score units.
   */
  bias_bandwidth: number;
  /**
   * Finite score at which assignment changes. Ties belong to the right side.
   */
  cutoff: number;
  /**
   * Two-sided normal interval coverage, strictly between zero and one.
   */
  level: number;
}
/**
 * Stationarity evidence, shock decay, deviation from equilibrium and stability diagnostics.
 */
export interface ReversionReport {
  /**
   * Unit-root test including finite-sample cutoffs.
   */
  adf: AdfTest;
  /**
   * Whether CUSUM rejects stability at the specified significance level.
   */
  break_detected?: boolean | null;
  /**
   * Last observed spread in the original units.
   */
  current: number;
  /**
   * OLS residual CUSUM for the stable AR(1) with an intercept.
   */
  cusum?: CusumTest | null;
  /**
   * Joint reading of ADF and KPSS at the selected cutoffs.
   */
  evidence: StationarityEvidence;
  /**
   * Half-life uncertainty in observation periods for stable, fixed-mean fits.
   */
  half_life_interval?: HalfLifeInterval | null;
  /**
   * Increment scaling on the original levels.
   */
  hurst: HurstFit;
  /**
   * Stationarity test with the corresponding deterministic terms.
   */
  kpss: KpssTest;
  /**
   * Common coverage of the interval and test cutoffs.
   */
  level: number;
  /**
   * Number of input levels, before lags.
   */
  n_obs: number;
  /**
   * Conditional AR(1) fit, omitted for trend stationarity.
   */
  reversion?: MeanReversion | null;
  /**
   * Fitted stationary standard deviation in spread units, when defined.
   */
  stationary_std?: number | null;
  /**
   * Reason that fixed-mean diagnostics are unavailable, if applicable.
   */
  unavailable?: string | null;
  /**
   * Random-walk diagnostics at the requested holding periods.
   */
  variance_ratio: VarianceRatioTest;
  /**
   * Last deviation from fitted equilibrium in stationary standard deviations.
   */
  z_score?: number | null;
}
/**
 * Jointly reported variance ratios with multiplicity correction.
 */
export interface VarianceRatioTest {
  /**
   * Number of original levels, one more than the number of increments.
   */
  n_obs: number;
  /**
   * Results in the supplied horizon order.
   */
  tests: VarianceRatio[];
}
/**
 * One overlapping variance ratio and its random-walk test.
 */
export interface VarianceRatio {
  /**
   * Holm-adjusted probability over the requested horizons.
   */
  adjusted_p_value: number;
  /**
   * Number of periods per overlapping difference.
   */
  horizon: number;
  /**
   * Unadjusted two-sided asymptotic normal probability.
   */
  p_value: number;
  /**
   * Debiased horizon variance divided by horizon times one-period variance.
   */
  ratio: number;
  /**
   * Signed heteroskedasticity-robust normal statistic against a ratio of one.
   */
  statistic: number;
}
/**
 * Lag choices, variance-ratio horizons and interval settings for a spread.
 */
export interface ReversionSpec {
  /**
   * Largest autocovariance lag in the KPSS long-run variance estimate.
   */
  bandwidth: number;
  /**
   * Holding periods at which to test variance ratios, each at least two.
   */
  horizons: number[];
  /**
   * Seed, draw count and common coverage level (0.90, 0.95 or 0.99).
   * The coverage sets the rejection thresholds even in trend mode.
   */
  interval: HalfLifeSpec;
  /**
   * Lagged changes in the ADF regression. Zero gives ordinary Dickey–Fuller.
   */
  lags: number;
  /**
   * Largest increment lag in periods for Hurst estimation, at least two.
   */
  max_lag: number;
  /**
   * Constant or linear trend. Both stationarity tests use this same choice.
   */
  regression: AdfRegression;
}
/**
 * A scheduled risk forecast together with the subsequently realized outcome.
 */
export interface RiskAttempt {
  /**
   * Signed decimal return or P&L over the target period.
   */
  actual: number;
  /**
   * True when the realized outcome falls strictly below VaR. Ties are
   * false and failed or missing forecasts have no classification.
   */
  breached?: boolean | null;
  /**
   * Signed forecast tail mean if supplied or successfully estimated.
   */
  es?: number | null;
  /**
   * Reason for a missing forecast. A failed date is never bridged for transitions.
   */
  failure?: string | null;
  /**
   * Last training date or external issue period, absent for a missing submission.
   */
  issued?: number | null;
  /**
   * Target period ordinal.
   */
  period: number;
  /**
   * Earliest inclusive training period for replayed fits, absent for external forecasts.
   */
  training_start?: number | null;
  /**
   * Signed forecast quantile when available.
   */
  var?: number | null;
}
/**
 * Coverage, breach independence and joint expected-shortfall calibration diagnostics.
 */
export interface RiskBacktest {
  /**
   * Count of outcomes strictly below the forecast quantile.
   */
  breaches: number;
  /**
   * Joint test of unconditional coverage and independence.
   */
  conditional_coverage: RiskTest;
  /**
   * Expected count under correct conditional coverage.
   */
  expected_breaches: number;
  /**
   * First-order Markov alternative against independent breach indicators.
   */
  independence: RiskTest;
  /**
   * Joint test of zero mean quantile and expected shortfall identification scores.
   */
  joint_calibration: RiskTest;
  /**
   * Unconditional coverage test of a breach frequency of one minus confidence.
   */
  kupiec: RiskTest;
  /**
   * Mean signed outcome on breach dates, absent without a breach.
   */
  mean_breach_actual?: number | null;
  /**
   * Mean of VaR minus actual over breaches in original units, absent without a breach.
   */
  mean_exceedance?: number | null;
  /**
   * Number of scored forecasts, excluding any failed replay attempts.
   */
  n_obs: number;
  /**
   * Confidence and joint test lag policy used.
   */
  spec: RiskSpec;
  /**
   * Count of exact ties, excluded from breaches.
   */
  ties: number;
  /**
   * Adjacent transition counts indexed by prior then current status.
   * Index 0 denotes a nonbreach, index 1 a breach.
   *
   * @minItems 2
   * @maxItems 2
   */
  transitions: [[number, number], [number, number]];
}
/**
 * Upper-tail chi-squared inference, with an explicit reason if unidentified.
 */
export interface RiskTest {
  /**
   * Degrees of freedom of the asymptotic reference distribution.
   */
  df: number;
  /**
   * Probability of at least this statistic under the null hypothesis.
   */
  p_value?: number | null;
  /**
   * Likelihood ratio or joint Wald statistic when identified.
   */
  statistic?: number | null;
  /**
   * Reason the statistic and probability are absent.
   */
  unavailable?: string | null;
}
/**
 * Lower-tail confidence and inference choices for matched forecasts.
 */
export interface RiskSpec {
  /**
   * Largest Bartlett lag for joint VaR and ES scores, below the number
   * of scheduled observations. Zero (default) uses only the same date.
   */
  bandwidth?: number;
  /**
   * VaR and ES confidence in (0.5, 1), e.g. 0.99 for the worst 1%.
   */
  confidence: number;
}
/**
 * One archived forecast issued before the target observation.
 */
export interface RiskForecast {
  /**
   * Signed lower-tail expectation at or below VaR. Supply for all
   * forecasts or omit throughout to evaluate VaR alone.
   */
  es?: number | null;
  /**
   * Period when forecasts were frozen, strictly before `period`.
   */
  issued: number;
  /**
   * Period ordinal of the realized return or P&L.
   */
  period: number;
  /**
   * Signed lower quantile in the same units as the observations.
   */
  var: number;
}
/**
 * Dated risk forecasts, evaluation sample and coverage diagnostics.
 */
export interface RiskReplay {
  /**
   * Backtest on successful forecasts, absent if none succeeded.
   */
  backtest?: RiskBacktest | null;
  /**
   * Number of missing or failed forecasts.
   */
  failed: number;
  /**
   * Chronological target records including failures.
   */
  forecasts: RiskAttempt[];
}
/**
 * Observation periods, forecast source, estimation window and risk confidence.
 */
export interface RiskReplaySpec {
  /**
   * Maximum Bartlett lag for the joint VaR and ES test. Defaults to zero.
   */
  bandwidth?: number;
  /**
   * Common confidence in (0.5, 1) for all forecasts.
   */
  confidence: number;
  /**
   * Grow the initial training set after each observation. False (default)
   * rolls a fixed window. External forecasts require false.
   */
  expanding?: boolean;
  /**
   * Method used for all scheduled forecasts.
   */
  model: RiskModel;
  /**
   * Consecutive period ordinals, oldest first, one per realization.
   */
  periods: number[];
  /**
   * Initial training size. At least one observation for historical estimates,
   * twelve for GARCH and zero or more for an external evaluation warm-up.
   */
  window: number;
}
/**
 * Huber coefficients, final observation weights, residual scale and optional uncertainty.
 */
export interface RobustFit {
  /**
   * Coefficients in the original predictor and response units.
   */
  coefficients: number[];
  /**
   * Estimated responses in training row order and original response units.
   */
  fitted: number[];
  /**
   * Whether the first coefficient represents a constant.
   */
  intercept: boolean;
  /**
   * Number of weighted least-squares updates after the initial ordinary fit.
   */
  iterations: number;
  /**
   * Number of observations used in the fit.
   */
  n_obs: number;
  /**
   * Coefficient labels, with "intercept" first when a constant was estimated.
   */
  names: string[];
  /**
   * Observed minus fitted responses in training row order.
   */
  residuals: number[];
  /**
   * Median absolute residual about zero divided by the standard normal 75th percentile.
   */
  scale: number;
  /**
   * Optional bootstrap standard errors and pointwise intervals in coefficient order.
   */
  uncertainty?: BootstrapFit | null;
  /**
   * Huber weights in (0, 1] evaluated at the reported residuals and scale.
   */
  weights: number[];
}
/**
 * Huber regression design, iteration controls and optional pairs bootstrap settings.
 */
export interface RobustSpec {
  /**
   * Resample rows or whole clusters for coefficient uncertainty. Omit for estimates alone.
   */
  bootstrap?: BootstrapSpec | null;
  /**
   * Estimate a constant before the slopes.
   */
  intercept: boolean;
  /**
   * Positive limit on reweighted solves after initialization. Defaults to 100.
   */
  max_iterations?: number;
  /**
   * Unique nonblank predictor labels in column order, excluding any implicit intercept.
   */
  names: string[];
  /**
   * Tolerance in (0, 1) for fitted values and scale relative to the previous scale. Defaults to 1e-8.
   */
  tolerance?: number;
  /**
   * Positive clipping threshold in residual scale units. Defaults to 1.345.
   */
  tuning?: number;
}
/**
 * Time-indexed coefficient estimates and pointwise intervals by regression window.
 */
export interface RollingFit {
  /**
   * Estimated intercept and slopes in original units, by window.
   */
  coefficients: number[][];
  /**
   * Last observed period of each window, inclusive.
   */
  end_periods: number[];
  /**
   * Pointwise two-sided coverage probability.
   */
  level: number;
  /**
   * Lower pointwise confidence limits, null for unresolved variance.
   */
  lower: (number | null)[][];
  /**
   * Coefficient labels in matrix column order, intercept first when fitted.
   */
  names: string[];
  /**
   * HAC standard errors by window and coefficient.
   */
  std_errors: number[][];
  /**
   * Upper pointwise confidence limits, null for unresolved variance.
   */
  upper: (number | null)[][];
}
/**
 * Moving regression window, period codes and covariance options.
 */
export interface RollingSpec {
  /**
   * Largest included calendar lag. Must be smaller than the window.
   */
  bandwidth: number;
  /**
   * Add a leading constant when true.
   */
  intercept: boolean;
  /**
   * Symmetric HAC kernel for the coefficient influence scores.
   */
  kernel: HacKernel;
  /**
   * Pointwise two-sided coverage probability between zero and one.
   */
  level: number;
  /**
   * Unique nonblank predictor labels in matrix column order.
   */
  names: string[];
  /**
   * Strictly increasing ordinals, or consecutive zero-based dates if omitted.
   */
  periods?: number[] | null;
  /**
   * Observations per window, strictly greater than the estimated coefficient count.
   */
  window: number;
}
/**
 * Selected vintage with original source rows, cell masks, changes and exclusions.
 */
export interface Sample {
  /**
   * Inclusive release cutoff, in whole days since 1970-01-01.
   */
  as_of: number;
  /**
   * Inclusive data cutoff, in whole days since 1970-01-01.
   */
  data_cutoff: number;
  /**
   * Missing current value takes precedence over the missing lag reason.
   */
  difference_reasons: (SampleReason | null)[][];
  /**
   * Current minus lagged value in the original column units.
   */
  differences: (number | null)[][];
  /**
   * One reason per excluded input row, null for each selected input row.
   */
  exclusions: (SampleReason | null)[];
  /**
   * Periods back for lags and changes.
   */
  lag: number;
  /**
   * Null where the lag is present, otherwise the reason it is unavailable.
   */
  lag_reasons: (SampleReason | null)[][];
  /**
   * Values at the exact period t − lag, within the same entity.
   */
  lags: (number | null)[][];
  /**
   * Periods ahead for leads.
   */
  lead: number;
  /**
   * Null where the lead is present, otherwise the reason it is unavailable.
   */
  lead_reasons: (SampleReason | null)[][];
  /**
   * Values at the exact period t + lead, within the same entity.
   */
  leads: (number | null)[][];
  /**
   * Column labels in the order supplied.
   */
  names: string[];
  /**
   * Frozen cohort in caller order, including entities with no eligible row.
   */
  peers: string[];
  /**
   * Zero-based selected position of each input row, or null for exclusions.
   */
  positions: (number | null)[];
  /**
   * True for observed primary cells, including genuine zero values.
   */
  present: boolean[][];
  /**
   * Latest eligible releases sorted by entity string then numeric period.
   */
  rows: SampleRow[];
  /**
   * Zero-based input index of each selected row.
   */
  source_rows: number[];
  /**
   * Units of the primary cells, lags, leads and differences.
   */
  units: string[];
}
/**
 * One complete release of all columns for a single entity and period.
 * A null in a revision explicitly replaces the previous value.
 */
export interface SampleRow {
  /**
   * First day on which this release is observable, in whole days since 1970-01-01.
   */
  available: number;
  /**
   * Entity identifier matched exactly against the frozen peer list.
   */
  entity: string;
  /**
   * Stable source identifier unique across the supplied releases.
   */
  id: string;
  /**
   * Signed period ordinal. Adjacent periods differ by one, including across years.
   */
  period: number;
  /**
   * Last day covered by this period, in whole days since 1970-01-01.
   */
  period_end: number;
  /**
   * Revision number, strictly increasing by release day for this entity-period.
   */
  revision: number;
  /**
   * One finite observation or explicit null per named column, in declared units.
   */
  values: (number | null)[];
}
/**
 * Dated panel releases, membership, cutoffs and exact-period offsets.
 */
export interface SampleSpec {
  /**
   * Latest admissible release date in whole days since 1970-01-01, inclusive.
   */
  as_of: number;
  /**
   * Latest admissible period end in whole days since 1970-01-01, inclusive.
   */
  data_cutoff: number;
  /**
   * Positive number of periods back for both lags and differences.
   */
  lag: number;
  /**
   * Positive number of periods ahead for leads within the frozen sample.
   */
  lead: number;
  /**
   * Unique, nonblank names in input and output column order.
   */
  names: string[];
  /**
   * Explicit nonempty, duplicate-free membership, including any focal entity.
   */
  peers: string[];
  /**
   * Unsorted releases. At least one is required. Every row is validated.
   */
  rows: SampleRow[];
  /**
   * One nonblank unit label per column, such as USD, shares or decimal.
   */
  units: string[];
}
/**
 * Candidate names and stationary bootstrap settings for a benchmark comparison.
 */
export interface SelectionSpec {
  /**
   * Mean geometric block length in periods, from one to the number of observations.
   */
  block_length: number;
  /**
   * Distinct nonblank candidate names, in loss-column order.
   */
  names: string[];
  /**
   * Number of joint stationary-bootstrap samples. Minimum two, default 999.
   */
  replications?: number;
  /**
   * Reproducible seed for the row-index stream shared by all candidates.
   */
  seed: number;
}
/**
 * Loss differentials and a joint test of benchmark outperformance.
 */
export interface SelectionTest {
  /**
   * Mean benchmark loss minus each model's loss in input order. Positive favours the model.
   */
  differences: number[];
  /**
   * Matched consecutive observations per candidate.
   */
  n_obs: number;
  /**
   * Global upper-tail probability with a plus-one correction and ties included.
   */
  p_value: number;
  /**
   * True for candidates centred at zero under the bootstrap null, in input order.
   */
  recentered: boolean[];
  /**
   * Candidate labels, seed, expected block length and bootstrap count.
   */
  spec: SelectionSpec;
  /**
   * White's maximum mean difference times √N or Hansen's nonnegative maximum t statistic.
   */
  statistic: number;
  /**
   * Stationary-bootstrap standard errors of the mean differences for SPA, absent for White.
   */
  std_errors?: number[] | null;
}
/**
 * Reporting frequency, Bartlett bandwidth and coverage for a paired Sharpe test.
 */
export interface SharpeSpec {
  /**
   * Largest included Bartlett HAC lag, from zero through N − 1.
   * Zero accounts only for contemporaneous dependence within a pair.
   */
  bandwidth: number;
  /**
   * Two-sided confidence level strictly between zero and one, e.g. 0.95.
   */
  level: number;
  /**
   * Positive finite observations per year. Use one to report per-period ratios.
   */
  periods_per_year: number;
}
/**
 * Paired Sharpe ratios, their difference, confidence interval and test of equality.
 */
export interface SharpeTest {
  /**
   * Maximum included Bartlett lag in observation periods.
   */
  bandwidth: number;
  /**
   * Annualized Sharpe of A minus that of B.
   */
  difference: number;
  /**
   * Two-sided confidence level for the difference.
   */
  level: number;
  /**
   * Lower confidence bound for the annualized difference.
   */
  lower: number;
  /**
   * Number of matched return periods.
   */
  n_obs: number;
  /**
   * Two-sided asymptotic normal probability under equal population Sharpe ratios.
   */
  p_value: number;
  /**
   * Observations per year used for square-root annualization.
   */
  periods_per_year: number;
  /**
   * Annualized arithmetic mean excess return divided by sample risk for A.
   */
  sharpe_a: number;
  /**
   * Annualized arithmetic mean excess return divided by sample risk for B.
   */
  sharpe_b: number;
  /**
   * Signed difference divided by its standard error.
   */
  statistic: number;
  /**
   * Paired HAC standard error in annualized Sharpe units.
   */
  std_error: number;
  /**
   * Upper confidence bound for the annualized difference.
   */
  upper: number;
}
/**
 * A single cross section of signal and holding-period performance.
 */
export interface SignalDate {
  /**
   * Number initially assigned to each quantile from low to high.
   */
  counts: number[];
  /**
   * Members with an observable signal at the decision.
   */
  eligible: number;
  /**
   * Pearson correlation on matched entities.
   */
  ic?: number | null;
  /**
   * Members with both signal and realized return.
   */
  matched: number;
  /**
   * Decision period before waiting and holding.
   */
  period: number;
  /**
   * Decimal mean returns. Empty and incompletely observed portfolios are absent.
   */
  quantiles: (number | null)[];
  /**
   * Spearman correlation using average ranks for ties on matched entities.
   */
  rank_ic?: number | null;
  /**
   * Highest minus lowest portfolio return when both are observed.
   */
  spread?: number | null;
  /**
   * Reason for missing correlations.
   */
  unavailable?: string | null;
}
/**
 * Cross-sectional history and independent date averages at a fixed entry delay.
 */
export interface SignalDelay {
  /**
   * Each decision cross section, oldest first.
   */
  dates: SignalDate[];
  /**
   * Number of periods waited before entry.
   */
  delay: number;
  /**
   * Mean information coefficient across dates.
   */
  ic: DateMean;
  /**
   * Mean holding-period returns in ascending signal order.
   */
  quantiles: DateMean[];
  /**
   * Mean rank information coefficient across dates.
   */
  rank_ic: DateMean;
  /**
   * Mean paired high-minus-low return over dates with both portfolios.
   */
  spread: DateMean;
}
/**
 * Signal name, quantile portfolio count and inference settings.
 */
export interface SignalSpec {
  /**
   * Largest Bartlett lag in decision periods, at least the holding horizon minus one.
   */
  bandwidth: number;
  /**
   * Two-sided pointwise confidence level in (0, 1), default 0.95.
   */
  level?: number;
  /**
   * At least two equally weighted portfolios, sorted low to high.
   */
  quantiles: number;
  /**
   * Exact name of a panel characteristic. Larger scores enter higher portfolios.
   */
  signal: string;
}
/**
 * Signal correlations, quantile performance and decay across execution delays.
 */
export interface SignalStudy {
  /**
   * Signal decay profile, sorted by delay.
   */
  delays: SignalDelay[];
  /**
   * Number of periods held after each delay.
   */
  horizon: number;
  /**
   * Characteristic, quantile count, confidence and inference settings.
   */
  spec: SignalSpec;
}
/**
 * Training hedge, frozen weights and out-of-sample spread diagnostics.
 */
export interface SpreadStudy {
  /**
   * Pairwise training test, present for two securities only.
   */
  engle_granger?: EngleGrangerTest | null;
  /**
   * Retrospective diagnostics estimated exclusively on the holdout window.
   */
  holdout: ReversionReport;
  /**
   * Levels under the original hedge vector, after the last training period.
   */
  holdout_spread: number[];
  /**
   * Holdout levels standardized with the frozen training moments only.
   */
  holdout_z_scores: number[];
  /**
   * System training tests, present for three or more securities only.
   */
  johansen?: JohansenTest | null;
  /**
   * Fitted column order, evaluation dates, split and settings.
   */
  spec: SpreadStudySpec;
  /**
   * Arithmetic mean of training spread levels.
   */
  training_mean: number;
  /**
   * In-sample hedge values in spread units, before centering.
   */
  training_spread: number[];
  /**
   * Population standard deviation of training spread levels.
   */
  training_std: number;
  /**
   * Hedge vector in input column order, fixed for the entire study.
   */
  weights: number[];
}
/**
 * Prespecified hedge training and holdout windows for one spread.
 */
export interface SpreadStudySpec {
  /**
   * Two to twelve distinct security labels in matrix order. The first is the dependent
   * leg of a two-security fit.
   */
  names: string[];
  /**
   * Consecutive, increasing ordinals aligned to matrix rows.
   */
  periods: number[];
  /**
   * Holdout diagnostics with a constant. Lagged changes also set the
   * training Engle–Granger lags or Johansen order minus one.
   */
  report: ReversionSpec;
  /**
   * Last training period inclusive. Holdout begins one period later.
   */
  train_end: number;
}
/**
 * Vector autoregression coefficients, covariance and stability diagnostics.
 */
export interface VarFit {
  /**
   * One row per response. Each row contains the optional intercept first,
   * then k slopes for lag one, k for lag two, and so on through lag p.
   */
  coefficients: number[];
  /**
   * k × k innovation cross-products divided by nobs, in squared or
   * cross-series units. No residual degrees-of-freedom correction is applied.
   */
  covariance: number[];
  /**
   * Contributions of the equation constants, nobs × k. Zero without intercepts.
   */
  deterministic: number[];
  /**
   * Forecast error variance shares, H × k × k in step, response, shock
   * order. Step h uses squared responses from impact through h − 1.
   */
  fevd: number[];
  /**
   * In-sample one-step predictions, nobs × k, starting at input row p.
   */
  fitted: number[];
  /**
   * Unconditional forecast error covariance, H × k × k starting at step
   * one. Accounts for future innovations with fitted coefficients held fixed.
   */
  forecast_covariance: number[];
  /**
   * Recursive conditional means in series units, H × k for steps 1 through H.
   */
  forecasts: number[];
  /**
   * Exclusion tests for distinct ordered pairs, cause first then response.
   * Empty for a univariate model. Predictive content does not establish causality.
   */
  granger: GrangerTest[];
  /**
   * Contributions of past and current shocks, nobs × k × k in date, response,
   * shock order. Sum over shocks and add initial and deterministic terms
   * to recover each observation beginning at row p.
   */
  history: number[];
  /**
   * Contributions of the first p observations to each response, nobs × k.
   */
  initial: number[];
  /**
   * Observed minus fitted in original series units, nobs × k.
   */
  innovations: number[];
  /**
   * Orthogonalized impulse responses, (H + 1) × k × k in time, response,
   * shock order. Impact is the lower Cholesky factor of the ML covariance.
   */
  irf: number[];
  /**
   * Estimation sample size after excluding the first p observations.
   */
  nobs: number;
  /**
   * Standardized shocks in Cholesky order, nobs × k beginning at row p.
   */
  shocks: number[];
  /**
   * Series order, lag count, deterministic term and forecast horizon.
   */
  spec: VarSpec;
  /**
   * Largest absolute eigenvalue of the fitted companion matrix.
   */
  spectral_radius: number;
  /**
   * True when the estimated spectral radius is below 1 − 64 × machine epsilon.
   */
  stable: boolean;
}
/**
 * Specification of an unrestricted VAR with a common lag order.
 */
export interface VarSpec {
  /**
   * Positive number H of future periods for forecasts and variance shares.
   * Responses include impact (period zero) and continue through H.
   */
  horizon: number;
  /**
   * Include a separate unrestricted constant in each equation when true.
   */
  intercept: boolean;
  /**
   * Positive number of consecutive past periods used by every equation.
   */
  lags: number;
  /**
   * Nonempty, unique series labels in observation and Cholesky shock order.
   */
  names: string[];
}
/**
 * Conditional variance and volatility predictions at each forecast horizon.
 */
export interface VolatilityForecast {
  /**
   * Number of simulated paths, zero for analytic forecasts.
   */
  paths: number;
  /**
   * Horizon and random stream settings used for the forecast.
   */
  spec: VolatilitySpec;
  /**
   * Individual period variances starting one period after the fitted sample.
   */
  variance: number[];
  /**
   * Square root of each expected variance, without annualization.
   */
  volatility: number[];
}
/**
 * Variance forecast settings. Horizon is always in observation periods.
 */
export interface VolatilitySpec {
  /**
   * Number of future one-period variances, at least one.
   */
  horizon: number;
  /**
   * PCG stream seed for multi-step EGARCH simulation.
   */
  seed: number;
  /**
   * Independent paths for multi-step EGARCH, at least two. Defaults to 999.
   */
  simulations?: number;
}
/**
 * Linear restrictions and their target values in coefficient order.
 */
export interface WaldSpec {
  /**
   * One independent row of R per hypothesis, with one entry per fitted coefficient.
   */
  restrictions: number[][];
  /**
   * Right-hand side r in the same order and units as the linear combinations.
   */
  targets: number[];
}
/**
 * Joint test of restrictions using the fitted coefficient covariance.
 */
export interface WaldTest {
  /**
   * Residual degrees of freedom for an F test, otherwise absent.
   */
  denominator_df?: number | null;
  /**
   * F numerator or chi-squared degrees of freedom.
   */
  df: number;
  /**
   * Fitted linear combinations minus the supplied targets in restriction order.
   */
  differences: number[];
  /**
   * Classical F or asymptotic chi-squared reference.
   */
  law: TestLaw;
  /**
   * Upper-tail probability under the joint null.
   */
  p_value: number;
  /**
   * Wald quadratic form divided by the number of restrictions for an F test.
   */
  statistic: number;
}
