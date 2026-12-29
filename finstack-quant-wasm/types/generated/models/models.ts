// Generated from the finstack-quant-models JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  AmortizationSpec,
  AssetDynamics,
  AveragingMethod,
  BaseVolatility,
  BusinessDayConvention,
  CFKind,
  CaptureRequest,
  CapturedCashflow,
  CapturedPath,
  CashFlow,
  CashFlowAccrual,
  CashFlowMeta,
  CashFlowSchedule,
  CashflowRepresentation,
  CheyetteRoughVolParams,
  CirParams,
  ClaimLien,
  ClaimObligor,
  ClaimRecovery,
  ClosedUnitIntervalF64Wire,
  CollateralPool,
  CopulaSpec,
  CorrelationStructure,
  CorrelationWire,
  CouponType,
  CreditStateVariable,
  Currency,
  DateWire,
  DayCount,
  DayCountContextState,
  DecimalWire,
  DefaultModelSpec,
  DistributionSummary,
  Dividend,
  DownturnLgd,
  DownturnMethod,
  DynamicRecoveryModel,
  DynamicRecoverySpec,
  EndogenousHazardSpec,
  EntityClaim,
  EntityOutcome,
  EntityRecovery,
  EquityComparison,
  ExerciseStyle,
  FactorDescriptor,
  FbmSpec,
  FloatingCouponSpec,
  FloatingLegCompounding,
  FloatingRateSpec,
  ForwardVarianceCurve,
  GbmParams,
  HullWhite1FParams,
  HullWhiteCalibrationParams,
  HurstExponent,
  Id,
  IntercompanyClaim,
  IntercompanyRecovery,
  Interpolation,
  LevelPaymentResetPolicy,
  LeverageHazardMap,
  LocalVolGridKind,
  LocalVolSurface,
  MertonBarrierType,
  MertonModel,
  Money,
  MoneyEstimate,
  NonNegativeF64Wire,
  Notional,
  OptionType,
  OvernightCoupon,
  OvernightIndexConstraintApplication,
  PathDataset,
  PathMode,
  PathRequest,
  PiecewiseConstantCurve,
  PoolGranularity,
  PrepaymentModelSpec,
  PricingCapture,
  PricingEvent,
  ProcessSpec,
  ProjectedFixing,
  RecoveryEntity,
  RecoverySource,
  RecoverySourceKind,
  RecoverySpec,
  RecoveryStructure,
  RollRule,
  RoughHestonControls,
  RunMetadata,
  SabrParameters,
  Sampling,
  SchemeSpec,
  SeedWire,
  SeriesAuthority,
  SettlementSource,
  SobolConstruction,
  SobolProfile,
  StochasticDefaultSpec,
  StochasticPrepaySpec,
  StochasticToggle,
  StubKind,
  SviParams,
  Tenor,
  TenorUnit,
  ThresholdDirection,
  ThresholdToggle,
  ToggleExerciseModel,
  TreeDataset,
  TreeEdge,
  TreeNode,
  TreeWindow,
} from '../_common.js';

/**
 * Verdict for a selected check or for a whole surface.
 */
export type ArbitrageStatus = "failed" | "incomplete" | "passed";
/**
 * Classification of the arbitrage condition that was violated.
 */
export type ArbitrageType =
  "butterfly" | "vertical_spread" | "volatility_bounds" | "premium_bounds" | "calendar_spread" | "local_vol_density";
/**
 * Simulation dates, as year fractions from the simulation start.
 */
export type TimeGridSpec =
  | {
      /**
       * Finite positive horizon in years.
       */
      expiry: number;
      /**
       * Positive number of steps.
       */
      num_steps: number;
      type: "uniform";
    }
  | {
      /**
       * Strictly increasing finite times in years, starting at exactly
       * `0.0`, with at least two entries.
       */
      times: number[];
      type: "times";
    };
/**
 * Collateral asset class with associated liquidation haircut.
 *
 * Haircuts represent the discount from book value realized in a
 * forced-sale / workout scenario. Values are in \[0, 1\] where 0 means
 * full recovery of book value and 1 means total loss.
 */
export type WorkoutCollateralType =
  "cash" | "securities" | "receivables" | "inventory" | "equipment" | "real_estate" | "intellectual_property" | "other";
/**
 * Zone classification across all scoring models.
 *
 * Represents the risk category derived from a model's score:
 * - `Safe`: low bankruptcy probability.
 * - `Grey`: ambiguous / requires further analysis.
 * - `Distress`: high bankruptcy probability.
 */
export type ScoringZone = "safe" | "grey" | "distress";
/**
 * One scoring model and its input ratios.
 */
export type CreditScoreRequest =
  | {
      input: AltmanZScoreInput;
      model: "altman_z_score";
    }
  | {
      input: AltmanZPrimeInput;
      model: "altman_z_prime";
    }
  | {
      input: AltmanZDoublePrimeInput;
      model: "altman_z_double_prime";
    }
  | {
      input: AltmanZDoublePrimeInput;
      model: "altman_em_score";
    }
  | {
      input: OhlsonOScoreInput;
      model: "ohlson_o_score";
    }
  | {
      input: ZmijewskiInput;
      model: "zmijewski_score";
    };
/**
 * Observable credit state at a point in time.
 */
export type CreditState =
  | {
      /**
       * Nonempty source and definition, including measure and horizon when relevant.
       */
      basis: string;
      type: "feature";
      /**
       * Signed distance or nonnegative annual intensity or leverage ratio.
       */
      value: number;
      /**
       * Metric supplied to the exercise rule.
       */
      variable: _common.CreditStateVariable;
    }
  | {
      /**
       * Positive firm asset value immediately before the coupon.
       */
      asset_value: number;
      /**
       * Cash outflow under the cash election.
       */
      cash_outflow: number;
      /**
       * Positive outstanding modeled debt before either action.
       */
      debt: number;
      /**
       * Principal capitalized under the PIK election.
       */
      pik_addition: number;
      type: "equity_comparison";
    };
/**
 * Structure of a distressed exchange offer.
 *
 * The variant records how the new instrument ranks against the existing claim
 * and is reported back on [`ExchangeOfferAnalysis`] for audit purposes; it
 * does not change the arithmetic.
 */
export type ExchangeType = "par_for_par" | "discount" | "uptier" | "downtier";
/**
 * Denominator of a finite spot sensitivity in the specified PV currency.
 */
export type FiniteDiffUnit = "currency_per_spot" | "currency_per_spot_squared";
/**
 * Factor model specification for configuration and serialization.
 */
export type LatentFactorSpec =
  | {
      /**
       * Finite non-negative mean-reversion speed per year.
       */
      mean_reversion: _common.NonNegativeF64Wire;
      type: "single_factor";
      /**
       * Finite non-negative decimal factor volatility.
       */
      volatility: _common.NonNegativeF64Wire;
    }
  | {
      /**
       * Gaussian correlation in [-1, 1], including endpoints.
       */
      correlation: _common.CorrelationWire;
      /**
       * Finite non-negative decimal credit-factor volatility.
       */
      credit_vol: _common.NonNegativeF64Wire;
      /**
       * Finite non-negative decimal prepayment-factor volatility.
       */
      prepay_vol: _common.NonNegativeF64Wire;
      type: "two_factor";
    }
  | {
      /**
       * Row-major square Gaussian correlation matrix with entries in [-1, 1].
       */
      correlations: _common.CorrelationWire[];
      /**
       * Positive number of factors.
       */
      num_factors: number;
      type: "multi_factor";
      /**
       * One finite non-negative decimal volatility per factor.
       */
      volatilities: _common.NonNegativeF64Wire[];
    };
/**
 * Finite liquidation time in trading days or no capacity.
 */
export type LiquidationHorizon =
  | {
      /**
       * Fractional trading days.
       */
      days: number;
      kind: "finite";
    }
  | {
      kind: "no_capacity";
    };
/**
 * Observed standard deviation of the **full** spread, including its scale.
 */
export type SpreadVolatility =
  | {
      kind: "relative";
      value: number;
    }
  | {
      kind: "absolute";
      value: number;
    };
/**
 * Liquidity tier classification based on days-to-liquidate.
 */
export type LiquidityTier = "tier1" | "tier2" | "tier3" | "tier4" | "tier5";
/**
 * Structure of a liability management exercise, retained in the issuer result.
 */
export type LmeType = "open_market_repurchase" | "tender_offer" | "amend_and_extend" | "dropdown";
/**
 * One step of a liability management exercise: drop-down, uptier, new debt or double dip.
 */
export type LmeStep =
  | {
      /**
       * Part of `from`'s own assets that moves.
       */
      assets?: _common.Money | null;
      /**
       * Entity that gives the assets up.
       */
      from: string;
      kind: "drop_down";
      /**
       * Collateral pools of `from` that move. Every lien on them is released.
       */
      pools?: string[];
      /**
       * Entity that receives them. An unknown id adds an entity owned by `from`.
       */
      to: string;
    }
  | {
      /**
       * Exchanges that share the new rank.
       *
       * @minItems 1
       */
      exchanges: [UptierExchange, ...UptierExchange[]];
      kind: "uptier";
    }
  | {
      /**
       * Entity that receives the loan.
       */
      borrower: string;
      /**
       * Part of the loan still among the borrower's assets in the default. What
       * was spent is lost to creditors.
       */
      cash_kept: _common.Money;
      /**
       * The new claim with its liens, obligors and ranks.
       */
      claim: _common.EntityClaim;
      kind: "new_debt";
    }
  | {
      /**
       * Amount borrowed and lent on.
       */
      amount: _common.Money;
      /**
       * Entity that receives the intercompany loan.
       */
      borrower: string;
      /**
       * Part of the loan still among the borrower's assets in the default.
       */
      cash_kept: _common.Money;
      /**
       * Id of the new claim, and of the intercompany loan.
       */
      claim: string;
      /**
       * Id of the new finance entity.
       */
      finance_entity: string;
      /**
       * Guarantors of the new claim, after the finance entity.
       */
      guarantors: _common.ClaimObligor[];
      kind: "double_dip";
      /**
       * Rank of the intercompany loan at the borrower.
       */
      loan_rank: number;
      /**
       * Entity that owns the finance entity, if it is in the group.
       */
      owner?: string | null;
    };
/**
 * Terms of a liability management exercise, from the issuer's side.
 */
export type LmeTerms =
  | {
      /**
       * Positive EBITDA in the same currency for optional target leverage.
       */
      ebitda?: number | null;
      lme_type: "open_market_repurchase";
      /**
       * Positive face amount in the caller’s currency.
       */
      notional: number;
      /**
       * Fraction of target principal participating after proration, in [0, 1].
       */
      participation_fraction: number;
      /**
       * Positive cash price per unit of participating par, including premiums.
       */
      purchase_price_fraction: number;
    }
  | {
      /**
       * Positive EBITDA in the same currency for optional target leverage.
       */
      ebitda?: number | null;
      lme_type: "tender_offer";
      /**
       * Positive face amount in the caller’s currency.
       */
      notional: number;
      /**
       * Fraction of target principal participating after proration, in [0, 1].
       */
      participation_fraction: number;
      /**
       * Positive cash price per unit of participating par, including premiums.
       */
      purchase_price_fraction: number;
    }
  | {
      /**
       * Positive EBITDA in the same currency for optional target leverage.
       */
      ebitda?: number | null;
      /**
       * Nonnegative fee per unit of participating par.
       */
      fee_fraction: number;
      lme_type: "amend_and_extend";
      /**
       * Positive face amount in the caller’s currency.
       */
      notional: number;
      /**
       * Fraction of target principal participating after proration, in [0, 1].
       */
      participation_fraction: number;
    }
  | {
      /**
       * Description of the assets forming the denominator of the transfer.
       */
      asset_basis: string;
      lme_type: "dropdown";
      /**
       * Share of the named asset basis transferred, in [0, 1].
       */
      transfer_fraction: number;
    };
/**
 * Where a [`merton_report`] takes its model from.
 */
export type MertonReportSource =
  | {
      kind: "model";
      /**
       * The canonical model.
       */
      model: _common.MertonModel;
    }
  | {
      /**
       * Market value of equity, in the firm's monetary unit.
       */
      equity_value: number;
      /**
       * Annualized equity-return volatility, as a decimal.
       */
      equity_vol: number;
      kind: "equity";
      /**
       * Liabilities maturing beyond one year.
       */
      long_term_debt: number;
      /**
       * Calibration horizon in years.
       */
      maturity: number;
      /**
       * Continuous payout yield on assets, as a decimal.
       */
      payout_rate: number;
      /**
       * Continuously compounded risk-free rate, as a decimal.
       */
      risk_free_rate: number;
      /**
       * Liabilities due within one year; a total-debt barrier is this with
       * no long-term debt.
       */
      short_term_debt: number;
    };
/**
 * A closed-form model and the option terms it reads.
 */
export type OptionModel =
  | {
      /**
       * Continuously compounded dividend yield or foreign rate as a decimal.
       */
      div_yield: number;
      /**
       * Time to expiry in years.
       */
      expiry: number;
      /**
       * `true` for a call, `false` for a put.
       */
      is_call: boolean;
      kind: "black_scholes";
      /**
       * Continuously compounded domestic risk-free rate as a decimal.
       */
      rate: number;
      /**
       * Underlying spot price, positive.
       */
      spot: number;
      /**
       * Exercise price in the same units as `spot`, positive.
       */
      strike: number;
      /**
       * Theta denominator in days per year; omitted uses
       * [`DEFAULT_THETA_DAYS_PER_YEAR`].
       */
      theta_days_per_year?: number | null;
    }
  | {
      /**
       * Time to expiry in years.
       */
      expiry: number;
      /**
       * Forward price or rate at expiry, positive.
       */
      forward: number;
      /**
       * `true` for a call, `false` for a put.
       */
      is_call: boolean;
      kind: "black76";
      /**
       * Exercise price in the forward's units, positive.
       */
      strike: number;
    }
  | {
      /**
       * Time to expiry in model years.
       */
      expiry: number;
      /**
       * Original forward in price or rate units.
       */
      forward: number;
      /**
       * True selects a call, false a put.
       */
      is_call: boolean;
      kind: "shifted_black";
      /**
       * Common signed displacement making both coordinates positive.
       */
      shift: number;
      /**
       * Strike in the forward's units.
       */
      strike: number;
    }
  | {
      /**
       * Time to expiry in years.
       */
      expiry: number;
      /**
       * Forward price or rate at expiry; any sign.
       */
      forward: number;
      /**
       * `true` for a call, `false` for a put.
       */
      is_call: boolean;
      kind: "bachelier";
      /**
       * Exercise price in the forward's units; any sign.
       */
      strike: number;
    };
/**
 * What the calculation solves for.
 */
export type OptionSolve =
  | {
      kind: "price";
      /**
       * Annualized volatility: a decimal Black vol for Black-Scholes and
       * Black-76, an absolute normal vol in the forward's units for
       * Bachelier.
       */
      vol: number;
    }
  | {
      /**
       * Explicit annual volatility search and premium acceptance controls.
       */
      controls: IvControls;
      kind: "implied_vol";
      /**
       * Spot premium for Black-Scholes, unit forward premium for every other model.
       */
      price: number;
    };
/**
 * Greeks of the calculated option, by model family.
 */
export type OptionGreeks =
  | {
      /**
       * Delta sensitivity per unit.
       */
      delta: number;
      /**
       * Gamma sensitivity per unit.
       */
      gamma: number;
      kind: "black_scholes";
      /**
       * Rho per percentage point (0.01) of foreign rate or dividend yield.
       */
      rho_q: number;
      /**
       * Rho per percentage point (0.01) of domestic risk-free rate.
       */
      rho_r: number;
      /**
       * Theta per day (scaled by provided day-count basis).
       */
      theta: number;
      /**
       * Vega per percentage point (0.01) of volatility.
       */
      vega: number;
    }
  | {
      /**
       * Sensitivity of the undiscounted premium to the forward (`dV/dF`).
       */
      delta: number;
      /**
       * Second derivative of the undiscounted premium to the forward (`d2V/dF2`).
       */
      gamma: number;
      kind: "forward";
      /**
       * Sensitivity of the undiscounted premium to a unit (1.0) change in vol.
       */
      vega: number;
    };
/**
 * Debt seniority classification for recovery rate modeling.
 *
 * Recovery rates vary significantly by position in the capital structure.
 * These classes align with rating agency (Moody's, S&P) reporting categories.
 */
export type SeniorityClass =
  | "1st_lien_secured"
  | "2nd_lien_secured"
  | "senior_secured"
  | "senior_unsecured"
  | "subordinated"
  | "junior_subordinated";
/**
 * Volatility quoting convention.
 */
export type VolatilityConvention =
  | "normal"
  | "lognormal"
  | {
      shifted_lognormal: {
        /**
         * Additive displacement in the same decimal rate or price units as forward and strike
         */
        shift: number;
      };
    };

/**
 * Almgren-Chriss (2001) market impact model.
 */
export interface AlmgrenChrissModel {
  /**
   * Power-law exponent for temporary impact (delta).
   * Typically 0.5-0.6 for equities.
   */
  delta: number;
  /**
   * Temporary impact coefficient (eta).
   */
  eta: number;
  /**
   * Permanent impact coefficient (gamma).
   */
  gamma: number;
}
/**
 * Input ratios for the Altman Z''-Score (non-manufacturing firms).
 */
export interface AltmanZDoublePrimeInput {
  /**
   * X4: Book Value of Equity / Book Value of Total Liabilities.
   */
  book_equity_to_total_liabilities: number;
  /**
   * X3: EBIT / Total Assets.
   */
  ebit_to_total_assets: number;
  /**
   * X2: Retained Earnings / Total Assets.
   */
  retained_earnings_to_total_assets: number;
  /**
   * X1: Working Capital / Total Assets.
   */
  working_capital_to_total_assets: number;
}
/**
 * Input ratios for the Altman Z'-Score (private firms).
 */
export interface AltmanZPrimeInput {
  /**
   * X4: Book Value of Equity / Book Value of Total Liabilities.
   */
  book_equity_to_total_liabilities: number;
  /**
   * X3: EBIT / Total Assets.
   */
  ebit_to_total_assets: number;
  /**
   * X2: Retained Earnings / Total Assets.
   */
  retained_earnings_to_total_assets: number;
  /**
   * X5: Sales / Total Assets.
   */
  sales_to_total_assets: number;
  /**
   * X1: Working Capital / Total Assets.
   */
  working_capital_to_total_assets: number;
}
/**
 * Input ratios for the original Altman Z-Score (1968).
 */
export interface AltmanZScoreInput {
  /**
   * X3: EBIT / Total Assets.
   */
  ebit_to_total_assets: number;
  /**
   * X4: Market Value of Equity / Book Value of Total Liabilities.
   */
  market_equity_to_total_liabilities: number;
  /**
   * X2: Retained Earnings / Total Assets.
   */
  retained_earnings_to_total_assets: number;
  /**
   * X5: Sales / Total Assets.
   */
  sales_to_total_assets: number;
  /**
   * X1: Working Capital / Total Assets.
   */
  working_capital_to_total_assets: number;
}
/**
 * Configuration for the arbitrage detection suite.
 */
export interface ArbitrageCheckConfig {
  /**
   * Check interior Durrleman density at the observed strike knots.
   */
  check_butterfly?: boolean;
  /**
   * Check the signs of Dupire density and time slope on strict matched support.
   */
  check_local_vol_density?: boolean;
  /**
   * One finite positive forward per expiry in surface order, in the strike's units.
   * May be omitted only when checking volatility bounds alone.
   */
  forward_prices?: number[] | null;
  /**
   * When supplied, require each grid volatility to lie in (0, cap] in its native annualized quote units.
   */
  max_volatility?: number | null;
  /**
   * Maximum nonnegative excess of unit call premiums above sampled price constraints.
   */
  price_abs_tol?: number | null;
  /**
   * Maximum nonnegative fall in total variance at matched forward moneyness.
   */
  total_variance_abs_tol?: number | null;
}
/**
 * Aggregated arbitrage report for a volatility surface.
 */
export interface ArbitrageReport {
  counts_by_type: {
    [k: string]: number;
  };
  coverage: CheckCoverage[];
  status: ArbitrageStatus;
  violations: ArbitrageViolation[];
  vol_surface_id: string;
}
/**
 * Coverage and financial verdict for one selected family of probes.
 */
export interface CheckCoverage {
  /**
   * Number of criteria breached by this family.
   */
  breaches: number;
  /**
   * Selected family, such as call_price_spreads or calendar_spread.
   */
  check: string;
  /**
   * Number of probe locations actually evaluated.
   */
  evaluated: number;
  /**
   * Locations this family could not evaluate, each with the reason. At
   * most `required - evaluated` entries; empty when every probe ran.
   */
  gaps: string[];
  /**
   * Number of locations required to complete the selected checks.
   */
  required: number;
  /**
   * Outcome for this family; any criterion breach takes precedence.
   */
  status: ArbitrageStatus;
}
/**
 * A single arbitrage violation detected on a volatility surface.
 */
export interface ArbitrageViolation {
  /**
   * Human-readable description of the violation.
   */
  description: string;
  /**
   * Where on the surface the violation occurs.
   */
  location: ViolationLocation;
  /**
   * Magnitude in the units checked. For a SABR smile this is unit forward premium;
   * for a surface this is annual volatility, undiscounted premium, total variance,
   * or the relevant density measure, according to the check.
   * For butterfly: the negative second derivative value.
   * For calendar spread: the variance decrease (w1 - w2) where w2 < w1.
   * For local volatility: the magnitude of the negative density or total-variance slope.
   */
  magnitude: number;
  /**
   * What type of arbitrage condition was violated.
   */
  violation_type: ArbitrageType;
}
/**
 * A point on the volatility surface where an arbitrage condition is violated.
 */
export interface ViolationLocation {
  /**
   * For calendar spread violations: the adjacent expiry involved.
   */
  adjacent_expiry?: number | null;
  /**
   * Expiry (years) at which the violation occurs.
   */
  expiry: number;
  /**
   * Strike, log-moneyness, or the secondary-axis coordinate of a volatility bound violation.
   */
  strike: number;
}
/**
 * One observation of the simulated spot on an Asian option's model grid.
 */
export interface AsianFixing {
  /**
   * Finite, strictly positive level multiplier. Each row counts once in the average.
   */
  multiplier: number;
  /**
   * Zero-based grid index. Step zero observes the initial spot and is ineligible for LRM.
   */
  step: number;
}
/**
 * Simulation grid, averaging rule, future rows and observed levels for Asian pricing and Greeks.
 */
export interface AsianMcSettings {
  /**
   * Arithmetic or geometric average of the history and all scheduled observations.
   */
  averaging: _common.AveragingMethod;
  /**
   * Nondecreasing grid indices. Tied rows observe the same spot with their own multipliers.
   */
  fixings: AsianFixing[];
  /**
   * Already observed contractual levels in strike units. Supply an empty list for a new trade.
   * Arithmetic levels may be signed. Geometric levels must be nonnegative.
   */
  history: number[];
  /**
   * Model years from zero to the exact market expiry, including all future fixing times.
   */
  time_grid: TimeGridSpec;
}
/**
 * Observed levels, projected forwards and payment terms for a discrete Asian option.
 */
export interface AsianPriceParams {
  /**
   * Arithmetic or geometric average, with equal weight for every supplied slot.
   */
  averaging: _common.AveragingMethod;
  /**
   * Realized levels, finite for arithmetic averaging and strictly positive for geometric.
   */
  observed_fixings: number[];
  /**
   * Call on the average or put on the average.
   */
  option_type: _common.OptionType;
  /**
   * Positive deterministic discount factor from payment to valuation. May exceed one.
   */
  payment_df: number;
  /**
   * Nonnegative payment horizon from valuation in the same model years as fixing times.
   */
  payment_time: number;
  /**
   * Future observations in nondecreasing time order. Tied times share a Brownian shock.
   */
  projected_fixings: AsianProjection[];
  /**
   * Positive strike in the same units as the observed and projected levels.
   */
  strike: number;
  /**
   * Annualized relative volatility as a nonnegative decimal, common to all future levels.
   */
  volatility: number;
}
/**
 * One future observation under the pricing measure of the payment.
 */
export interface AsianProjection {
  /**
   * Positive expected fixing level, including carry and contractual scaling.
   */
  forward: number;
  /**
   * Strictly positive time from valuation in model years, no later than payment.
   */
  time: number;
}
/**
 * Beta distribution parameterization for recovery rates.
 *
 * The Beta distribution is defined on \[0,1\] and parameterized here by
 * its mean and standard deviation, which map to shape parameters:
 *
 * ```text
 * alpha = mean * ((mean * (1 - mean) / variance) - 1)
 * beta = (1 - mean) * ((mean * (1 - mean) / variance) - 1)
 * ```
 *
 * Constraint: variance < mean * (1 - mean), ensuring alpha > 0 and beta > 0.
 *
 * # References
 *
 * - Altman, E. I., Resti, A., & Sironi, A. (2005). "Recovery Risk." Risk Books. `docs/REFERENCES.md#altman-et-al-2005-recovery`
 * - Schuermann, T. (2004). "What Do We Know About Loss Given Default?"
 *   Wharton Financial Institutions Center Working Paper 04-01. `docs/REFERENCES.md#schuermann-2004-lgd`
 */
export interface BetaRecovery {
  alpha: number;
  beta_param: number;
  mean: number;
  std_dev: number;
}
/**
 * Parameters for one-dimensional Brownian motion with drift.
 */
export interface BrownianParams {
  /**
   * Constant drift per year.
   */
  mu: number;
  /**
   * Constant diffusion scale per square root year.
   */
  sigma: number;
}
/**
 * Black–Scholes/Garman–Kohlhagen Greeks (per unit, not scaled by contract size).
 */
export interface BsGreeks {
  /**
   * Delta sensitivity per unit.
   */
  delta: number;
  /**
   * Gamma sensitivity per unit.
   */
  gamma: number;
  /**
   * Rho per percentage point (0.01) of foreign rate or dividend yield.
   */
  rho_q: number;
  /**
   * Rho per percentage point (0.01) of domestic risk-free rate.
   */
  rho_r: number;
  /**
   * Theta per day (scaled by provided day-count basis).
   */
  theta: number;
  /**
   * Vega per percentage point (0.01) of volatility.
   */
  vega: number;
}
/**
 * A single piece of collateral in the recovery waterfall.
 */
export interface CollateralPiece {
  /**
   * Book value (pre-haircut) of the collateral.
   */
  book_value: number;
  /**
   * Collateral asset class.
   */
  collateral_type: WorkoutCollateralType;
  /**
   * Liquidation haircut in \[0, 1\]. Applied as: liquidation_value = book_value * (1 - haircut).
   */
  haircut: number;
}
/**
 * COS method configuration.
 */
export interface CosConfig {
  /**
   * Positive initial multiplier on the cumulant width.
   */
  initial_l: number;
  /**
   * Initial number of cosine terms, from 2 through 65,536.
   */
  initial_terms: number;
  /**
   * Positive absolute tolerance in discounted premium units per underlying.
   */
  price_abs_tol: number;
}
/**
 * Credit Conversion Factor (CCF) for off-balance-sheet exposures.
 *
 * Represents the fraction of undrawn commitments expected to be drawn
 * at the time of default.
 */
export interface CreditConversionFactor {
  ccf: _common.ClosedUnitIntervalF64Wire;
}
/**
 * One name in a finite credit portfolio.
 */
export interface CreditExposure {
  /**
   * Unconditional default probability in `[0, 1]`.
   */
  default_probability: number;
  /**
   * Systematic-factor loadings `β`; the squared norm must not exceed one.
   */
  factor_loadings: number[];
  /**
   * Unique, nonempty literal UTF-8 identifier without leading or trailing whitespace.
   */
  id: string;
  /**
   * Loss given default in `[0, 1]`.
   */
  lgd: number;
  /**
   * Non-negative exposure notional in one caller-defined unit.
   */
  notional: number;
}
/**
 * A scoring model's result and the default master-scale grade of its implied PD.
 */
export interface CreditScoreReport {
  /**
   * Default-calibration master-scale grade of `result.implied_pd`; `None`
   * when the model has no native implied PD (the Altman family).
   */
  grade?: MasterScaleResult | null;
  /**
   * The scoring model's result.
   */
  result: ScoringResult;
}
/**
 * Result of mapping a PD to a master scale grade.
 */
export interface MasterScaleResult {
  /**
   * The central PD for the assigned grade.
   */
  central_pd: number;
  /**
   * The assigned rating grade label.
   */
  grade: string;
  /**
   * Index of the grade in the scale (0 = best).
   */
  grade_index: number;
  /**
   * The input PD that was mapped.
   */
  input_pd: number;
  [k: string]: unknown;
}
/**
 * Result from any academic scoring model.
 *
 * Provides a uniform interface across Altman Z-Score, Ohlson O-Score,
 * and Zmijewski probit models. The `score` field contains the raw
 * discriminant or regression output, `zone` classifies credit risk,
 * and `implied_pd` contains a probability only when the model has a native
 * probability transform or an explicit calibration was requested.
 */
export interface ScoringResult {
  /**
   * Optional implied probability of default.
   *
   * Altman score results leave this as `None` unless an explicit,
   * versioned heuristic calibration is requested. Ohlson and Zmijewski
   * retain their native logistic and probit probabilities.
   */
  implied_pd?: number | null;
  /**
   * Name of the model that produced this result.
   */
  model: string;
  /**
   * The raw score value (Z, Z', Z'', O, or Zmijewski Y).
   */
  score: number;
  /**
   * Risk zone classification (Safe/Grey/Distress).
   */
  zone: ScoringZone;
  [k: string]: unknown;
}
/**
 * Input for the Ohlson O-Score logistic model (1980).
 *
 * Nine predictors capturing size, leverage, performance, and liquidity.
 *
 * # References
 *
 * Ohlson, J. A. (1980). "Financial Ratios and the Probabilistic Prediction
 * of Bankruptcy." *Journal of Accounting Research*, 18(1), 109-131. `docs/REFERENCES.md#ohlson-1980`
 */
export interface OhlsonOScoreInput {
  /**
   * Current Liabilities / Current Assets.
   */
  current_liabilities_to_current_assets: number;
  /**
   * Funds from Operations / Total Liabilities.
   */
  funds_from_operations_to_total_liabilities: number;
  /**
   * 1 if Total Liabilities > Total Assets, else 0.
   */
  liabilities_exceed_assets: number;
  /**
   * Ohlson's SIZE variable: `ln(Total Assets / GNP price-level index)`.
   *
   * The published coefficient `-0.407` is calibrated to this specific
   * scale using the US GNP deflator with Ohlson's 1970s base period
   * (Ohlson 1980, Table 4). The deflator normalises for inflation so
   * firms are compared on a constant-dollar basis.
   *
   * # Unit sensitivity (IMPORTANT)
   *
   * Because the coefficient is calibrated to Ohlson's specific scale,
   * substituting a different unit shifts the score by a constant and
   * therefore shifts every implied PD and every zone boundary. For
   * example, `ln(total_assets_millions)` differs from Ohlson's SIZE
   * by `+ ln(10^6 / GNP_deflator_1970s)`, which multiplied by
   * `-0.407` shifts the O-score by roughly `-2.8` - i.e. every firm
   * looks ~60%+ "safer" than it should.
   *
   * Recommended inputs, in order of fidelity:
   * 1. `ln(total_assets_nominal_USD / GNP_deflator)` using a deflator
   *    with an explicit base period close to 1968-70. This reproduces
   *    Ohlson's original scale.
   * 2. `ln(total_assets_deflated_to_Ohlson_base_USD)` if you have
   *    pre-deflated real dollars.
   * 3. Any other rescaling, together with a re-estimated intercept and
   *    re-calibrated zone thresholds on your own sample.
   *
   * Do **not** feed raw `ln(total_assets_millions)` or
   * `ln(total_assets_billions)` unless you have re-estimated the model
   * - the out-of-the-box thresholds will mis-rank.
   */
  log_total_assets_adjusted: number;
  /**
   * 1 if net income was negative for the last two years, else 0.
   */
  negative_net_income_two_years: number;
  /**
   * (NI_t - NI_{t-1}) / (|NI_t| + |NI_{t-1}|) -- change in net income.
   */
  net_income_change: number;
  /**
   * Net Income / Total Assets (ROA).
   */
  net_income_to_total_assets: number;
  /**
   * Total Liabilities / Total Assets.
   */
  total_liabilities_to_total_assets: number;
  /**
   * Working Capital / Total Assets.
   */
  working_capital_to_total_assets: number;
}
/**
 * Input for the Zmijewski (1984) probit bankruptcy prediction model.
 *
 * # References
 *
 * Zmijewski, M. E. (1984). "Methodological Issues Related to the Estimation
 * of Financial Distress Prediction Models." *Journal of Accounting Research*,
 * 22, 59-82. `docs/REFERENCES.md#zmijewski-1984`
 */
export interface ZmijewskiInput {
  /**
   * Current Assets / Current Liabilities (current ratio / liquidity).
   */
  current_assets_to_current_liabilities: number;
  /**
   * Net Income / Total Assets (ROA).
   */
  net_income_to_total_assets: number;
  /**
   * Total Liabilities / Total Assets (leverage / financial leverage ratio).
   */
  total_liabilities_to_total_assets: number;
}
/**
 * Dated ledger of a financed, delta-hedged option position.
 */
export interface DeltaHedgeLedger {
  /**
   * Option units held: positive long, negative short.
   */
  quantity: number;
  /**
   * The opening trade, then one row per closing level, in date order.
   */
  rows: DeltaHedgeRow[];
}
/**
 * One date of a [`DeltaHedgeLedger`].
 *
 * `option_value` and `delta` are per option unit held long. `shares`, `cash`
 * and every income and P&L column are for the whole hedged position, in the
 * currency of the spot.
 */
export interface DeltaHedgeRow {
  /**
   * Cash balance after rebalancing; negative when borrowed.
   */
  cash: number;
  /**
   * Sum of `pnl` from the opening date.
   */
  cumulative_pnl: number;
  /**
   * Date of the closing level.
   */
  date: _common.DateWire;
  /**
   * Spot delta of one option unit at the close; zero on the expiry date.
   */
  delta: number;
  /**
   * Dividend yield on the shares held since the previous date.
   */
  dividends: number;
  /**
   * Estimate of `pnl` from the previous date's theta and gamma, plus
   * interest and dividends.
   */
  gamma_theta_pnl: number;
  /**
   * Interest on the previous cash balance since the previous date.
   */
  interest: number;
  /**
   * Black–Scholes value of one option unit at the close.
   */
  option_value: number;
  /**
   * P&L of option, shares and cash since the previous date.
   */
  pnl: number;
  /**
   * Units of the underlying held after rebalancing, `-quantity × delta`.
   */
  shares: number;
  /**
   * Closing level of the underlying.
   */
  spot: number;
}
/**
 * Diebold-Li (2006) dynamic Nelson-Siegel model.
 */
export interface DieboldLi {
  /**
   * Stable affine VAR dynamics, available after fitting the factor history.
   */
  dynamics?: {
    /**
     * Lower-triangular innovation root G in decimal yield units, with covariance G Gᵀ.
     *
     * @minItems 3
     * @maxItems 3
     */
    innovation_root: [number[], number, number];
    /**
     * One-step affine intercept in decimal yield units, ordered level, slope, curvature.
     *
     * @minItems 3
     * @maxItems 3
     */
    intercept: [number[], number, null];
    /**
     * Strictly stable three-by-three transition matrix in factor order.
     *
     * @minItems 3
     * @maxItems 3
     */
    phi: [number[], number, number];
  } | null;
  /**
   * Extracted factor time series.
   */
  factors?: FactorTimeSeries | null;
  /**
   * Decay parameter lambda.
   */
  lambda: number;
  /**
   * Tenor grid from the input panel.
   */
  tenors: number[];
}
/**
 * Time series of extracted Nelson-Siegel factors.
 */
export interface FactorTimeSeries {
  /**
   * Observation dates copied from the source [`YieldPanel`] (length T)
   * when the panel carried them; `None` for unlabeled panels.
   */
  dates?: _common.DateWire[] | null;
  /**
   * Factor matrix: T rows x 3 columns [beta1, beta2, beta3].
   * beta1 = level, beta2 = slope, beta3 = curvature.
   *
   * @minItems 3
   * @maxItems 3
   */
  factors: [number[], number, number];
  /**
   * Time-series R-squared per tenor. A constant observed tenor has no score.
   */
  r_squared: (number | null)[];
  /**
   * Unweighted mean when every tenor has a defined score.
   */
  r_squared_avg: number | null;
  /**
   * Residuals from OLS factor extraction: T x N.
   *
   * @minItems 3
   * @maxItems 3
   */
  residuals: [number[], number, number];
  [k: string]: unknown;
}
/**
 * Exposure at Default calculator.
 */
export interface EadCalculator {
  ccf: CreditConversionFactor;
  drawn: _common.NonNegativeF64Wire;
  undrawn: _common.NonNegativeF64Wire;
}
/**
 * Explicit path, monitoring, work and replay controls for one PIK election.
 */
export interface EquityComparisonParams {
  /**
   * Nonnegative annual decimal volatility of assets.
   */
  asset_vol: number;
  /**
   * Positive horizon in model years.
   */
  horizon: number;
  /**
   * Positive number of paired paths.
   */
  paths: number;
  /**
   * Finite continuously compounded annual decimal risk-free rate.
   */
  risk_free_rate: number;
  /**
   * Exact PCG seed, serialized as a decimal string.
   */
  seed: _common.SeedWire;
  /**
   * Positive number of discrete observation intervals including maturity.
   */
  steps: number;
  /**
   * Exact PCG stream, serialized as a decimal string.
   */
  stream: _common.SeedWire;
  /**
   * Maximum admitted path-step pairs per decision, a positive safe integer.
   */
  work_budget: number;
}
/**
 * Paired cash and PIK action comparison at one eligible coupon.
 */
export interface EquityDecision {
  /**
   * Whether the cash action touched or breached its barrier at origin.
   */
  cash_breached: boolean;
  /**
   * Supplied model assumptions, work limit and actual PCG replay identity.
   */
  controls: EquityComparisonParams;
  /**
   * Mean undiscounted PIK equity minus cash equity.
   */
  mean_difference: number;
  /**
   * Whether the PIK action touched or breached its barrier at origin.
   */
  pik_breached: boolean;
  /**
   * True only for a strictly positive paired mean.
   */
  should_pik: boolean;
}
/**
 * Numeric Monte Carlo estimate for discounted path values.
 */
export interface Estimate {
  /**
   * 95% confidence interval for the discounted mean.
   *
   * @minItems 2
   * @maxItems 2
   */
  ci_95: [number, number];
  /**
   * Mean of the discounted path values.
   */
  mean: number;
  /**
   * Number of independent path estimators contributing to the estimate.
   *
   * With variance reduction disabled (`antithetic = false`), this equals the
   * number of simulated sample paths. With antithetic variates enabled each
   * estimator is the mean of an antithetic pair, so
   * `num_simulated_paths == 2 * num_paths`. The engine records both so
   * downstream consumers can distinguish statistical sample size from
   * simulation work.
   */
  num_paths: number;
  /**
   * Total number of simulated sample paths driving the estimator.
   *
   * Equal to `num_paths` without variance reduction. When
   * [`crate::monte_carlo::engine::McEngineConfig::antithetic`] is enabled this is twice
   * `num_paths` because each estimator averages an antithetic pair of
   * paths.
   */
  num_simulated_paths: number;
  /**
   * Optional sample standard deviation of independent discounted estimates
   * (pair averages when antithetic sampling is enabled).
   */
  std_dev?: number | null;
  /**
   * Standard error of the discounted mean.
   */
  stderr: number;
}
/**
 * Terms of a distressed exchange offer, from the creditor's side.
 */
export interface ExchangeOffer {
  /**
   * Nonnegative PV of equity or warrants delivered on tender.
   */
  equity_pv: _common.Money;
  /**
   * Structure of the exchange, retained for provenance.
   */
  exchange_type: ExchangeType;
  /**
   * Nonnegative holdout PV including proceeds retained by the holder.
   */
  holdout_pv: _common.Money;
  /**
   * Nonnegative minimum gain in the same currency. Equality does not clear it.
   */
  minimum_gain: _common.Money;
  /**
   * Positive old face for the same position, when a per-par ratio is requested.
   */
  old_par?: _common.Money | null;
  /**
   * Nonblank identifier for the old holder position.
   */
  position_id: string;
  /**
   * Nonnegative PV of replacement claims, including note-form premiums.
   */
  replacement_claims_pv: _common.Money;
  /**
   * Nonnegative PV of separate tender cash including eligible fees or accrued interest.
   */
  tender_cash_pv: _common.Money;
  /**
   * Common present-value date for both choices.
   */
  valuation_date: _common.DateWire;
}
/**
 * Hold-versus-tender economics of a distressed exchange offer.
 */
export interface ExchangeOfferAnalysis {
  /**
   * Holdout PV that would equal the tender PV before applying the hurdle.
   */
  breakeven_holdout_pv: _common.Money;
  /**
   * True exactly when the signed gain exceeds the caller's minimum gain.
   */
  clears_hurdle: boolean;
  /**
   * Resolved inputs and common valuation basis.
   */
  offer: ExchangeOffer;
  /**
   * Signed tender PV less holdout PV.
   */
  pv_gain: _common.Money;
  /**
   * Total PV of the replacement claims, separate cash and equity.
   */
  tender_pv: _common.Money;
  /**
   * Uncapped tender PV per unit of old par, absent without old par.
   */
  tender_pv_per_old_par?: number | null;
}
/**
 * Bucketed inventory, execution costs and variance.
 */
export interface ExecutionTrajectory {
  /**
   * Variance of execution cost in currency squared.
   */
  cost_variance: number;
  /**
   * Expected execution cost in currency.
   */
  expected_cost: number;
  /**
   * Signed trade quantity in each bucket.
   */
  quantities: number[];
  /**
   * Signed inventory at each knot, ending at zero.
   */
  remaining: number[];
  /**
   * Trading-day boundaries, including origin and horizon.
   */
  time_points: number[];
}
/**
 * Training diagnostics for one interior exercise date.
 */
export interface ExerciseBoundaryPoint {
  /**
   * Training maximum absolute column values in coefficient order.
   */
  column_scales: number[];
  /**
   * Coefficients on scaled strike-centered powers in ascending order, empty for continue-only.
   */
  continuation_coeffs: number[];
  /**
   * True when eligible groups could not support the requested fit.
   */
  continue_only: boolean;
  /**
   * Strike-adjacent crossing within observed in-the-money training spots, when found.
   */
  critical_spot?: number | null;
  /**
   * Training legs selected for immediate exercise before earlier decisions.
   */
  exercised_paths: number;
  /**
   * Distinct training groups contributing eligible legs.
   */
  itm_groups: number;
  /**
   * Eligible training legs, including antithetic partners.
   */
  itm_paths: number;
  /**
   * Minimum to maximum singular-value ratio for a dense fit.
   */
  rank_ratio?: number | null;
  /**
   * Training response scale, one for the unscaled intercept and absent for sparse dates.
   */
  response_scale?: number | null;
  /**
   * Exact grid index, excluding inception and expiry.
   */
  step: number;
  /**
   * Model years from inception.
   */
  time: number;
}
/**
 * Paired finite-difference sensitivity, Student-t interval, actual stencil and work counts.
 */
export interface FiniteDiffEstimate {
  /**
   * Whether every primary path was paired with a reflected path.
   */
  antithetic: boolean;
  /**
   * Requested decimal relative bump.
   */
  bump_fraction: number;
  /**
   * Effective number of independent groups per reduction chunk.
   */
  chunk_size: number;
  /**
   * Two-sided 95% Student-t bounds using N − 1 degrees of freedom.
   *
   * @minItems 2
   * @maxItems 2
   */
  ci_95: [number, number];
  /**
   * PV currency of all payoff legs.
   */
  currency: _common.Currency;
  /**
   * Lower represented spot.
   */
  down_spot: number;
  /**
   * Actual distance from the lower node to the original spot.
   */
  down_width: number;
  /**
   * Exact time grid in year fractions, including zero and the horizon.
   */
  grid: number[];
  /**
   * Standard error the same stencil would have if each spot were priced
   * on its own independent draws with the same group count: the
   * stencil weights applied to each spot's own price standard error,
   * combined as independent. Its ratio to `stderr` is what the shared
   * draws save.
   */
  independent_stderr: number;
  /**
   * Original unbumped spot.
   */
  initial_spot: number;
  /**
   * Mean of complete leg stencils, averaging paired legs within each group.
   */
  mean: number;
  /**
   * Count of independent Philox groups.
   */
  num_paths: number;
  /**
   * Physical paths per spot scenario, including reflected trajectories.
   */
  num_simulated_paths: number;
  /**
   * Physical trajectories across all two or three spot scenarios.
   */
  num_valuations: number;
  /**
   * Root Philox key as an unsigned decimal string on the wire.
   */
  seed: _common.SeedWire;
  /**
   * Sample standard deviation of the independent groups, divisor N − 1.
   */
  std_dev: number;
  /**
   * Standard error of the group mean.
   */
  stderr: number;
  /**
   * Sensitivity units, including the spot denominator.
   */
  unit: FiniteDiffUnit;
  /**
   * Upper represented spot.
   */
  up_spot: number;
  /**
   * Actual distance from the original spot to the upper node.
   */
  up_width: number;
  /**
   * Whether deterministic chunks were scheduled in native parallel mode.
   */
  use_parallel: boolean;
}
/**
 * Undiscounted forward Greeks of a European option on a forward.
 */
export interface ForwardGreeks {
  /**
   * Sensitivity of the undiscounted premium to the forward (`dV/dF`).
   */
  delta: number;
  /**
   * Second derivative of the undiscounted premium to the forward (`d2V/dF2`).
   */
  gamma: number;
  /**
   * Sensitivity of the undiscounted premium to a unit (1.0) change in vol.
   */
  vega: number;
}
/**
 * Inputs of the GBM European Monte Carlo finite-difference Greeks.
 */
export interface GbmEuropeanFdSpec {
  /**
   * Average two reflected leg stencils per independent observation.
   */
  antithetic: boolean;
  /**
   * Relative spot fraction strictly between zero and one.
   */
  bump_fraction: number;
  /**
   * Present-value currency for all scenarios.
   */
  currency: _common.Currency;
  /**
   * Continuous dividend yield as a signed annual decimal.
   */
  dividend_yield: number;
  /**
   * Count of independent Philox groups, from two through ten million.
   */
  num_paths: number;
  /**
   * Direction of the unit cash-settled payoff.
   */
  option_type: _common.OptionType;
  /**
   * Continuously compounded risk-free rate as a signed annual decimal.
   */
  rate: number;
  /**
   * Exact Philox key, transported as an unsigned decimal string.
   */
  seed: _common.SeedWire;
  /**
   * Positive initial spot in payoff price units.
   */
  spot: number;
  /**
   * Positive exercise price in the same units as spot.
   */
  strike: number;
  /**
   * Positive expiry in years.
   */
  time_to_expiry: number;
  /**
   * Request native parallel execution. Must be false on WebAssembly.
   */
  use_parallel: boolean;
  /**
   * Annualized GBM volatility as a nonnegative decimal.
   */
  volatility: number;
}
/**
 * Continuous-time generator (intensity) matrix for a CTMC.
 *
 * Off-diagonal entry `q_ij` (i ≠ j) is the instantaneous rate of transitioning
 * from state i to state j. Diagonal entry `q_ii = -Σ_{j≠i} q_ij` so rows sum
 * to zero.
 *
 * # Validation
 *
 * - Off-diagonal entries ≥ 0
 * - Diagonal entries ≤ 0
 * - Each row sums to 0 (tolerance: 1e-8)
 * - If a default state is set, its row must be zero (absorbing)
 *
 * # References
 *
 * - Lando, D., & Skodeberg, T. M. (2002). "Analyzing Rating Transitions and
 *   Rating Drift with Continuous Observations." *Journal of Banking & Finance*,
 *   26(2-3), 423-444. `docs/REFERENCES.md#lando-skodeberg-2002`
 */
export interface GeneratorMatrix {
  /**
   * @minItems 3
   * @maxItems 3
   */
  data: [number[], number, number];
  regularization_l1?: number;
  round_trip_error?: number;
  scale: RatingScale;
}
/**
 * An ordered set of states defining a transition matrix's row/column layout.
 *
 * States are identified by string labels for flexibility across rating
 * granularities (coarse, notched, with/without NR, or custom). The scale
 * defines which index is the absorbing default state (if any).
 */
export interface RatingScale {
  default_state?: number | null;
  index_map: {
    [k: string]: number;
  };
  labels: string[];
}
/**
 * Monte Carlo run settings of the Heston European pricer.
 */
export interface HestonMcSettings {
  /**
   * Optional diagnostic selection for physical spot and variance trajectories.
   */
  capture?: _common.PathRequest | null;
  /**
   * Currency stamped on the result.
   */
  currency?: _common.Currency | null;
  /**
   * Independent path estimators in `2..=10_000_000`; each antithetic pair
   * counts once.
   */
  num_paths?: number | null;
  /**
   * Root seed of the Philox path streams, a canonical decimal string in
   * JSON.
   */
  seed?: _common.SeedWire | null;
  /**
   * Uniform or explicit year fractions starting at zero and ending at contract expiry.
   */
  time_grid: TimeGridSpec;
}
/**
 * Heston stochastic volatility model parameters.
 */
export interface HestonParams {
  /**
   * Mean reversion speed.
   */
  kappa: number;
  /**
   * Spot-variance correlation.
   */
  rho: number;
  /**
   * Long-run variance.
   */
  theta: number;
  /**
   * Initial variance.
   */
  v0: number;
  /**
   * Vol-of-vol.
   */
  vol_of_vol: number;
}
/**
 * Hull-White parameters with piecewise-constant short-rate volatility.
 */
export interface HullWhiteParams {
  kappa: number;
  volatility: _common.PiecewiseConstantCurve;
}
/**
 * Estimated market-impact execution *costs* from a trade.
 */
export interface ImpactEstimate {
  /**
   * Basis points of traded notional, null for a zero trade.
   */
  cost_bp: number | null;
  /**
   * Standard deviation of timing cost in currency.
   */
  execution_risk: number;
  /**
   * Integrated permanent impact in currency.
   */
  permanent_impact: number;
  /**
   * Integrated temporary impact in currency.
   */
  temporary_impact: number;
  /**
   * Total expected impact in currency.
   */
  total_cost: number;
}
/**
 * Search interval and paired premium replay tolerances. No defaults are inferred.
 */
export interface IvControls {
  /**
   * Positive budget of Brent updates after endpoint evaluation.
   */
  max_iterations: number;
  /**
   * Inclusive upper bound on annual volatility in model units.
   */
  max_vol: number;
  /**
   * Absolute premium tolerance in the original price units.
   */
  price_abs_tol: number;
  /**
   * Relative tolerance as a fraction of each target premium.
   */
  price_rel_tol: number;
  /**
   * Positive absolute stopping tolerance in annual volatility units.
   */
  vol_tol: number;
}
/**
 * Kyle (1985) price impact model.
 */
export interface KyleLambdaModel {
  /**
   * Price impact per unit of order flow.
   */
  lambda: number;
}
/**
 * Gross-leverage impact of a liability management exercise.
 *
 * Leverage is gross debt over EBITDA, so a value of `8.0` reads as 8.0x.
 * Only debt retired at par reduces leverage; consent fees and collateral
 * transfers leave gross debt unchanged.
 */
export interface LeverageImpact {
  /**
   * Turns of leverage removed: `pre_leverage - post_leverage`.
   */
  leverage_reduction: number;
  /**
   * Gross debt over EBITDA after the exercise, as a multiple.
   */
  post_leverage: number;
  /**
   * Gross debt of the target instrument after the exercise.
   */
  post_total_debt: number;
  /**
   * Gross debt over EBITDA before the exercise, as a multiple.
   */
  pre_leverage: number;
  /**
   * Gross debt of the target instrument before the exercise.
   */
  pre_total_debt: number;
  [k: string]: unknown;
}
/**
 * Bid, ask and observed volume and spread statistics.
 */
export interface LiquidityProfile {
  /**
   * Quoted ask in currency per unit.
   */
  ask: number;
  /**
   * Average daily volume in units per trading day.
   */
  avg_daily_volume: number;
  /**
   * Quoted bid in currency per unit.
   */
  bid: number;
  /**
   * Trimmed case-sensitive instrument identifier.
   */
  instrument_id: string;
  /**
   * Observation window in trading days.
   */
  observation_days: number;
  /**
   * Full-spread standard deviation, null if unavailable.
   */
  spread_volatility: SpreadVolatility | null;
}
/**
 * Issuer-side economics of a liability management exercise.
 */
export interface LmeAnalysis {
  /**
   * Cash paid by the issuer, in the caller's monetary unit.
   */
  cost: number;
  /**
   * Par retired less cash paid — the discount captured by the issuer.
   */
  discount_capture: number;
  /**
   * Signed price discount per unit of retired par. Unavailable without retirement.
   */
  discount_capture_fraction?: number | null;
  /**
   * Target debt over EBITDA, present only when positive EBITDA is supplied.
   */
  leverage_impact?: LeverageImpact | null;
  /**
   * Structure of the exercise, echoed back in canonical form.
   */
  lme_type: LmeType;
  /**
   * Face amount retired; zero for structures that do not extinguish debt.
   */
  notional_reduction: number;
  /**
   * Share of the named assets transferred on a dropdown, zero otherwise.
   * This is the exposure transferred, with no separate valuation of impairment.
   */
  remaining_holder_impact_fraction: number;
}
/**
 * What the exercise does to the holders of one claim.
 */
export interface LmeClaimChange {
  /**
   * Their claim after the exercise.
   */
  amount_after: _common.Money;
  /**
   * Their share of the original claim, zero for new debt.
   */
  amount_before: _common.Money;
  /**
   * `recovered_after - recovered_before`.
   */
  change: _common.Money;
  /**
   * Claim identifier after the exercise.
   */
  id: string;
  /**
   * Original claim of these holders. Absent for new debt.
   */
  original?: string | null;
  /**
   * Their recovery after the exercise.
   */
  recovered_after: _common.Money;
  /**
   * Their recovery without the exercise, shared by original amount.
   */
  recovered_before: _common.Money;
}
/**
 * Recoveries before and after a liability management exercise.
 */
export interface LmeRecovery {
  /**
   * Recoveries after every step.
   */
  after: _common.EntityRecovery;
  /**
   * Recoveries in the original structure.
   */
  before: _common.EntityRecovery;
  /**
   * One row per claim of the new structure, in its order.
   */
  claims: LmeClaimChange[];
  /**
   * Structure after every step.
   */
  structure: _common.RecoveryStructure;
}
/**
 * Part of one claim exchanged in an [`LmeStep::Uptier`].
 */
export interface UptierExchange {
  /**
   * Claim that the participating lenders give up.
   */
  claim: string;
  /**
   * New claim for each unit given up, above 0: `0.9` is a 10% discount.
   */
  exchange_rate: number;
  /**
   * Id of the new claim. It keeps the old claim's liens and obligors, and its
   * share of any guarantee cap.
   */
  new_claim: string;
  /**
   * Fraction of the claim that participates, above 0 and at most 1.
   */
  participation: number;
}
/**
 * Parameters for the LMM/BGM model.
 */
export interface LmmParams {
  /**
   * Accrual factors τ_i = T_{i+1} − T_i (length N).
   */
  accrual_factors: number[];
  /**
   * Displacement per forward for negative-rate support (length N).
   */
  displacements: number[];
  /**
   * Initial forward rates F_i(0) from the curve (length N).
   */
  initial_forwards: number[];
  /**
   * Number of Brownian factors (2 or 3).
   */
  num_factors: number;
  /**
   * Number of forward rates (N).
   */
  num_forwards: number;
  /**
   * Tenor dates T_0, T_1, ..., T_N (N+1 dates, year fractions).
   */
  tenors: number[];
  /**
   * Piecewise-constant vol breakpoints (ascending, length M).
   */
  vol_times: number[];
  /**
   * Factor loadings λ_{i,k}(t) per forward, per time period.
   *
   * Outer: M+1 time periods.
   * Inner: N forwards, each with up to 3 factor loadings.
   */
  vol_values: [number, number, number][][];
}
/**
 * Rates and local volatility surface of the Dupire local-volatility process.
 */
export interface LocalVolParams {
  /**
   * Dividend yield or foreign rate, continuously compounded (annualized
   * decimal).
   */
  q: number;
  /**
   * Risk-free rate, continuously compounded (annualized decimal).
   */
  r: number;
  /**
   * Local volatility `σ_loc(t, S)`: expiry axis in years from the
   * simulation start, strike axis in spot price units. Flat outside its
   * grid.
   */
  surface: _common.LocalVolSurface;
}
/**
 * Monte Carlo price with likelihood-ratio delta and vega from the same paths.
 */
export interface LrmGreeks {
  /**
   * Delta: change in price per unit change in the initial spot.
   */
  delta: Estimate;
  /**
   * Discounted price estimate in the payoff currency.
   */
  price: _common.MoneyEstimate;
  /**
   * Distribution of all discounted price estimators, with one mean per antithetic pair.
   */
  price_distribution: _common.DistributionSummary;
  /**
   * Vega: change in price per one volatility point (`0.01` of annualized
   * volatility).
   */
  vega: Estimate;
}
/**
 * Least-squares Monte Carlo price estimate and fitted exercise diagnostics.
 */
export interface LsmcResult {
  /**
   * Highest power requested by the holder.
   */
  basis_degree: number;
  /**
   * Optional pricing paths and the aggregate opening decision under the frozen policy.
   * Immediate exercise has no pricing legs. A positive-step zero-volatility
   * policy has one deterministic trajectory. Training paths are never exposed.
   */
  capture?: _common.PricingCapture | null;
  /**
   * Known exercise step for a deterministic path or frozen origin exercise.
   */
  deterministic_step?: number | null;
  /**
   * Price with sampling error conditional on the policy. Counts cover pricing only.
   */
  estimate: _common.MoneyEstimate;
  /**
   * Training dates in chronological order, including sparse continue-only rules.
   */
  exercise_boundary: ExerciseBoundaryPoint[];
  /**
   * Whether the frozen decision exercises at the opening spot.
   */
  exercised_at_start: boolean;
  /**
   * First held-out Philox stream, absent when pricing requires no simulation.
   */
  pricing_start?: _common.SeedWire | null;
  /**
   * Strict minimum scaled singular-value ratio selected for training.
   */
  rank_tolerance: number;
  /**
   * Independent groups actually used to determine the policy.
   */
  training_groups: number;
  /**
   * Actual training trajectories including antithetic partners.
   */
  training_simulated_paths: number;
}
/**
 * Explicit GBM exercise, fitting, sampling and reporting controls.
 */
export interface LsmcSettings {
  /**
   * Pair each trajectory with the trajectory driven by the reflected normals.
   * Defaults to true.
   */
  antithetic?: boolean;
  /**
   * Highest power of (spot minus strike) divided by strike, from 0 to 4.
   * Defaults to 3.
   */
  basis_degree?: number;
  /**
   * Currency of spot, strike and discounted unit payoff.
   */
  currency: _common.Currency;
  /**
   * Whether the holder may exercise at the opening spot. A contract term
   * that changes the price, so it has no default.
   */
  exercise_at_start: boolean;
  /**
   * Positive iteration budget for the singular value decomposition.
   * Defaults to 100.
   */
  max_iterations?: number;
  /**
   * Independent Philox groups reserved for pricing, 2 through 10 million.
   * Defaults to 20,000.
   */
  num_paths?: number;
  /**
   * Strict lower bound on the scaled singular-value ratio, in (0, 1).
   * Defaults to 1e-10.
   */
  rank_tolerance?: number;
  /**
   * Root seed shared by disjoint training and pricing stream ranges.
   * Defaults to 42.
   */
  seed?: _common.SeedWire;
  /**
   * Exact model-year grid beginning at zero and ending at the market expiry.
   */
  time_grid: TimeGridSpec;
  /**
   * Independent Philox groups reserved for training, 2 through 10 million.
   * Defaults to 20,000.
   */
  training_paths?: number;
  /**
   * Generate path rows in parallel. Results are identical either way.
   * Defaults to true on native targets and to false on WASM, which rejects
   * true.
   */
  use_parallel?: boolean;
}
/**
 * Single-position VaR adjusted for a supplied stressed full spread.
 */
export interface LvarBangiaScalar {
  /**
   * Adjusted VaR in currency.
   */
  lvar: number;
  /**
   * Unrounded adjusted-to-base ratio, null at zero VaR.
   */
  lvar_ratio: number | null;
  /**
   * One-way spread cost in currency.
   */
  spread_cost: number;
  /**
   * Base VaR in currency, with losses negative.
   */
  var: number;
}
/**
 * A master scale mapping continuous PDs to discrete rating grades.
 */
export interface MasterScale {
  grades: MasterScaleGrade[];
}
/**
 * A single grade in a master scale.
 */
export interface MasterScaleGrade {
  /**
   * Central (representative) PD for the grade.
   *
   * Typically the geometric mean of the grade's PD range.
   */
  central_pd: number;
  /**
   * Grade label (e.g., "AAA", "Aaa", "1", etc.).
   */
  label: string;
  /**
   * Upper PD boundary for this grade (**inclusive**).
   *
   * A PD <= this value maps to this grade (checked in order), so a PD
   * exactly on the boundary maps to the better grade.
   */
  upper_pd: number;
}
/**
 * Implied equity of a Merton model at the report's maturity.
 */
export interface MertonImpliedEquity {
  /**
   * Implied market value of equity, in the firm's monetary unit.
   */
  value: number;
  /**
   * Implied annualized equity volatility, as a decimal.
   */
  vol: number;
}
/**
 * One-call Merton report: model, term structure, grades and CDS terms.
 */
export interface MertonReport {
  /**
   * [`MertonModel::cds_par_spread`] at `maturity`, decimal per year.
   */
  cds_par_spread?: number | null;
  /**
   * [`MertonModel::debt_spread`] per horizon, decimal per year.
   */
  debt_spread?: number[] | null;
  /**
   * KMV default point of an equity source; `None` for a supplied model.
   */
  default_point?: number | null;
  /**
   * Default probability per horizon, as a decimal.
   */
  default_probabilities: number[];
  /**
   * Distance to default per horizon, in standard deviations.
   */
  distance_to_default: number[];
  /**
   * Message of each rejected measure, keyed by the measure's field name
   * (`implied_spread`, `debt_spread`, `cds_par_spread`, `implied_equity`);
   * empty when all computed.
   */
  errors: {
    [k: string]: string;
  };
  /**
   * Default-calibration master-scale grade of each default probability.
   */
  grades: MasterScaleResult[];
  /**
   * The requested horizons in years, in request order.
   */
  horizons: number[];
  /**
   * [`MertonModel::implied_equity`] at `maturity`.
   */
  implied_equity?: MertonImpliedEquity | null;
  /**
   * [`MertonModel::implied_spread`] per horizon, decimal per year.
   */
  implied_spread?: number[] | null;
  /**
   * The requested CDS and implied-equity maturity in years.
   */
  maturity: number;
  /**
   * The model the report was computed from.
   */
  model: _common.MertonModel;
  /**
   * The requested recovery, as a decimal fraction of par.
   */
  recovery: number;
}
/**
 * Inputs of a Merton report: model source, horizons, CDS maturity and recovery.
 */
export interface MertonReportRequest {
  /**
   * Horizons in years for the term structure, in display order; each must be
   * finite and strictly positive.
   */
  horizons: number[];
  /**
   * CDS and implied-equity maturity in years.
   */
  maturity: number;
  /**
   * Recovery at default as a decimal fraction of par, for the implied and
   * CDS spreads.
   */
  recovery: number;
  /**
   * Where the model comes from.
   */
  source: MertonReportSource;
}
/**
 * Simulator for generating rating paths from a generator matrix.
 */
export interface MigrationSimulator {
  generator: GeneratorMatrix;
  horizon: number;
}
/**
 * Monte Carlo pricing result with optional captured paths.
 */
export interface MonteCarloResult {
  /**
   * Requested diagnostics, including any capture failure independent of pricing.
   */
  capture?: _common.PricingCapture | null;
  /**
   * Discounted pricing estimate for the full simulation.
   */
  estimate: _common.MoneyEstimate;
  /**
   * Reproducibility metadata for the run (execution policy and seed).
   */
  run?: _common.RunMetadata | null;
}
/**
 * Parameters for a multi-dimensional Ornstein-Uhlenbeck process.
 */
export interface MultiOuParams {
  /**
   * Optional row-major `n x n` correlation matrix.
   */
  correlation?: number[] | null;
  /**
   * Mean-reversion speeds `κ_i` per year.
   */
  kappas: number[];
  /**
   * Diffusion scales `σ_i` per square root year.
   */
  sigmas: number[];
  /**
   * Long-run means `θ_i` in state units.
   */
  thetas: number[];
}
/**
 * One closed-form option calculation: a model with its terms and a price or implied-volatility solve.
 */
export interface OptionCalculation {
  /**
   * Closed-form model and option terms.
   */
  model: OptionModel;
  /**
   * Price at a volatility, or implied volatility of a price.
   */
  solve: OptionSolve;
}
/**
 * Price, volatility and Greeks of one closed-form option calculation.
 */
export interface OptionCalculationResult {
  /**
   * Whole Greek bundle, null at zero volatility or zero time.
   */
  greeks: OptionGreeks | null;
  /**
   * Price per unit, equal to the supplied premium for an inverse.
   */
  price: number;
  /**
   * Supplied or solved annual model volatility.
   */
  vol: number;
}
/**
 * Spot, strike, carry, expiry and direction shared by option pricing models.
 */
export interface OptionContractParams {
  /**
   * Continuous dividend yield or cost of carry as a decimal.
   */
  dividend_yield: number;
  /**
   * Call or put payoff direction.
   */
  option_type: _common.OptionType;
  /**
   * Continuously compounded annual risk-free rate as a decimal.
   */
  rate: number;
  /**
   * Current spot or forward price in the instrument's quote units.
   */
  spot: number;
  /**
   * Strike price in the same quote units as `spot`.
   */
  strike: number;
  /**
   * Time to expiry in years.
   */
  time_to_expiry: number;
}
/**
 * Spot, strike, rates, volatility, expiry and payoff direction of an option model call.
 */
export interface OptionMarketParams {
  /**
   * Continuous dividend yield or cost of carry as a decimal.
   */
  dividend_yield: number;
  /**
   * Call or put payoff direction.
   */
  option_type: _common.OptionType;
  /**
   * Continuously compounded annual risk-free rate as a decimal.
   */
  rate: number;
  /**
   * Current spot or forward price in the instrument's quote units.
   */
  spot: number;
  /**
   * Strike price in the same quote units as `spot`.
   */
  strike: number;
  /**
   * Time to expiry in years.
   */
  time_to_expiry: number;
  /**
   * Annualized volatility as a decimal.
   */
  volatility: number;
}
/**
 * Complete, serializable description of one path simulation.
 */
export interface PathSimulationSpec {
  /**
   * Emit an antithetic partner after each path, driven by the negated
   * normal draws of the same stream.
   */
  antithetic?: boolean;
  /**
   * Fractional-noise generator for `rough_bergomi` and `cheyette_rough`;
   * omitted selects `volterra`, the generator the pricers use. Setting it
   * for any other process is a validation error.
   */
  fbm?: _common.FbmSpec | null;
  /**
   * State at time zero, in the layout documented on the [`ProcessSpec`]
   * variant. Heston and rough Heston take only spot here and use their
   * own `v0` for the starting variance.
   */
  initial_state: number[];
  /**
   * Number of independent random streams, in `1..=100_000`. Each stream
   * yields one path, or two when `antithetic` is set.
   */
  num_paths: number;
  /**
   * Process and parameters.
   */
  process: _common.ProcessSpec;
  /**
   * Discretization scheme; defaults to the process's canonical scheme.
   */
  scheme?: _common.SchemeSpec;
  /**
   * Root seed of the Philox generator. The same spec always reproduces the
   * same paths bit for bit.
   */
  seed: _common.SeedWire;
  /**
   * Simulation dates.
   */
  time_grid: TimeGridSpec;
}
/**
 * Simulated paths on a shared time grid.
 */
export interface PathSummary {
  /**
   * State dimension; equals `factor_names.len()`.
   */
  dim: number;
  /**
   * Name of each state component, in state-vector order.
   */
  factor_names: string[];
  /**
   * Number of independent random streams requested.
   */
  num_paths: number;
  /**
   * Number of stored paths: `num_paths`, or `2 * num_paths` with
   * antithetic sampling, where stored paths `2k` and `2k + 1` are stream
   * `k` and its antithetic partner.
   */
  num_simulated_paths: number;
  /**
   * Simulation times in years, starting at zero; length `num_steps + 1`.
   */
  times: number[];
  /**
   * States in row-major `[path][time][factor]` order: the value of factor
   * `f` on stored path `p` at `times[s]` is
   * `values[(p * times.len() + s) * dim + f]`.
   */
  values: number[];
  [k: string]: unknown;
}
/**
 * Parameters for the Merton-Vasicek single-factor PiT/TtC conversion.
 */
export interface PdCycleParams {
  /**
   * Asset correlation rho in (0, 1).
   *
   * Basel II uses rho in [0.12, 0.24] for corporates.
   */
  asset_correlation: number;
  /**
   * Systematic risk factor (cycle index).
   *
   * - z = 0 corresponds to average conditions (PiT == TtC).
   * - z < 0 corresponds to downturn (stressed PiT > TtC).
   * - z > 0 corresponds to benign conditions (PiT < TtC).
   */
  cycle_index: number;
  [k: string]: unknown;
}
/**
 * Portfolio credit-loss simulation settings.
 */
export interface PortfolioLossConfig {
  /**
   * Loss-positive VaR and expected-shortfall confidence in `(0, 1)`.
   */
  confidence: number;
  /**
   * Gaussian or Student-t copula specification.
   */
  copula: _common.CopulaSpec;
  /**
   * Number of simulated paths in `1..=MAX_PORTFOLIO_LOSS_PATHS`.
   */
  num_paths: number;
  /**
   * Zero-based coordinate in the unscaled common Gaussian vector for stochastic
   * recovery with nonzero systematic loading. All other severities omit it.
   */
  recovery_factor_index?: number | null;
  /**
   * Root seed for path-indexed Philox streams.
   */
  seed: _common.SeedWire;
}
/**
 * Portfolio credit-loss distribution and tail statistics.
 */
export interface PortfolioLossResult {
  /**
   * Loss-positive confidence used for `var` and `expected_shortfall`, in
   * `(0, 1)`.
   */
  confidence: number;
  /**
   * Arithmetic mean path loss.
   */
  expected_loss: number;
  /**
   * Probability-weighted mean of the worst `1 - confidence` share of losses.
   */
  expected_shortfall: number;
  /**
   * Loss for each path in ascending path-index order.
   */
  losses: number[];
  /**
   * Loss-positive nearest-rank VaR at the configured confidence.
   */
  var: number;
  [k: string]: unknown;
}
/**
 * Rating factor table for a specific rating-agency methodology.
 */
export interface RatingFactorTable {
  agency: string;
  default_factor: number;
  /**
   * Factors in rating-ladder order (`NR` first); ratings have no total
   * order, so the map keeps a deterministic storage order instead.
   */
  factors: {
    [k: string]: number;
  };
  methodology: string;
  [k: string]: unknown;
}
/**
 * A simulated rating trajectory: sequence of (time, state_index) pairs.
 */
export interface RatingPath {
  /**
   * Total simulation horizon.
   */
  horizon: number;
  /**
   * Rating scale used for the simulation. Shared via `Arc` so the
   * hot batch-simulation loops bump a refcount per path instead of
   * re-allocating the labels `Vec` and rebuilding the index map. The serde
   * "rc" feature keeps the wire format identical to an inline `RatingScale`.
   */
  scale: RatingScale;
  /**
   * Transition events as (time, state_index) pairs, starting with (0.0, s₀).
   */
  transitions: [number, number][];
  [k: string]: unknown;
}
/**
 * Batch of simulated rating migration paths produced by MigrationSimulator::simulate.
 */
export interface RatingPaths {
  /**
   * Simulated rating paths in simulation order.
   */
  paths: RatingPath[];
}
/**
 * rBergomi model parameters.
 */
export interface RoughBergomiParams {
  /**
   * Vol-of-vol scaling (η > 0).
   */
  eta: number;
  /**
   * Hurst exponent H ∈ (0, 0.5), typically 0.07–0.12 for equity indices.
   */
  hurst: _common.HurstExponent;
  /**
   * Dividend yield (annual, continuously compounded).
   */
  q: number;
  /**
   * Risk-free rate (annual, continuously compounded).
   */
  r: number;
  /**
   * Spot-vol correlation ρ ∈ [-1, 1].
   */
  rho: number;
  /**
   * Initial forward variance curve ξ₀(t).
   */
  xi: _common.ForwardVarianceCurve;
}
/**
 * Rough Heston model parameters for Fourier-based European option pricing.
 */
export interface RoughHestonFourierParams {
  /**
   * Hurst exponent.
   */
  hurst: number;
  /**
   * Mean reversion speed.
   */
  kappa: number;
  /**
   * Spot-vol correlation.
   */
  rho: number;
  /**
   * Long-run variance.
   */
  theta: number;
  /**
   * Initial variance.
   */
  v0: number;
  /**
   * Vol-of-vol.
   */
  vol_of_vol: number;
}
/**
 * Rough Heston model parameters.
 */
export interface RoughHestonParams {
  /**
   * Hurst exponent H ∈ (0, 0.5) — controls the roughness of the variance.
   */
  hurst: _common.HurstExponent;
  /**
   * Mean reversion speed (κ > 0).
   */
  kappa: number;
  /**
   * Dividend yield (annual, continuously compounded).
   */
  q: number;
  /**
   * Risk-free rate (annual, continuously compounded).
   */
  r: number;
  /**
   * Spot–variance correlation ρ ∈ (−1, 1).
   */
  rho: number;
  /**
   * Long-run variance level (θ > 0).
   */
  theta: number;
  /**
   * Initial variance (v₀ > 0).
   */
  v0: number;
  /**
   * Volatility of variance — vol-of-vol (σᵥ > 0).
   */
  vol_of_vol: number;
}
/**
 * Calibrated SABR parameters and deterministic solver diagnostics.
 */
export interface SabrCalibrationOutcome {
  /**
   * Largest absolute quote error divided by its positive market quote.
   */
  max_relative_quote_error: number;
  /**
   * Calibrated model parameters.
   */
  parameters: _common.SabrParameters;
  /**
   * Parameter names whose calibrated values landed on configured bounds.
   */
  parameters_at_bounds: string[];
  /**
   * Signed model-minus-market errors, in the original quote units: decimal
   * absolute rate volatility for normal quotes, relative decimals for Black.
   */
  quote_errors: number[];
  /**
   * Actual objective residual invocations across all deterministic starts,
   * including attempts rejected by the solver or final quote-fit checks.
   */
  residual_evaluations: number;
  /**
   * Total iterations consumed across all attempted starts.
   */
  total_iterations: number;
  /**
   * Iterations consumed by the selected start.
   */
  winning_iterations: number;
  /**
   * Initial alpha, nu, and rho values for the selected start.
   *
   * @minItems 3
   * @maxItems 3
   */
  winning_start: [number, number, number];
}
/**
 * Schwartz-Smith process parameters.
 */
export interface SchwartzSmithParams {
  /**
   * Mean reversion speed for short-term deviation (κ_X)
   */
  kappa: number;
  /**
   * Constant risk-premium drift shift for the short-term factor (λ_X).
   *
   * Under the risk-neutral measure the short-term factor follows
   * `dX = (−κ_X X − λ_X) dt + σ_X dW*` (Schwartz & Smith 2000): a constant
   * drift shift at unchanged κ_X. Defaults to 0 (physical measure).
   */
  lambda_x?: number;
  /**
   * Drift of long-term trend (μ_Y)
   */
  mu_y: number;
  /**
   * Correlation between X and Y (ρ)
   */
  rho_xy: number;
  /**
   * Volatility of short-term component (σ_X)
   */
  sigma_x: number;
  /**
   * Volatility of long-term component (σ_Y)
   */
  sigma_y: number;
}
/**
 * Historical recovery calibration by seniority class.
 */
export interface SeniorityCalibration {
  /**
   * Per-seniority Beta recovery parameters.
   */
  classes: [SeniorityClass, BetaRecovery][];
  /**
   * Source label (e.g., "Moody's 1982-2023").
   */
  source: string;
  [k: string]: unknown;
}
/**
 * Results from Monte Carlo path simulation.
 */
export interface SimulatedPaths {
  asset_values: number[];
  num_paths: number;
  num_steps: number;
  times: number[];
}
/**
 * Input parameters for a market impact calculation.
 */
export interface TradeParams {
  /**
   * Daily return standard deviation as a decimal.
   */
  daily_volatility: number;
  /**
   * Execution horizon in trading days.
   */
  horizon_days: number;
  /**
   * Signed units to execute, positive for purchases.
   */
  quantity: number;
  /**
   * Arrival price in currency per unit.
   */
  reference_price: number;
}
/**
 * Spread, illiquidity and volume measures read from a daily close and volume history.
 */
export interface TradingLiquidity {
  /**
   * Amihud illiquidity, mean absolute return per unit of cash traded
   * (close times volume), in inverse currency (see [`amihud_illiquidity`]).
   */
  amihud?: number | null;
  /**
   * Mean traded units per day over every day of the history.
   */
  avg_daily_volume: number;
  /**
   * Kyle volume proxy at the last close, in currency per traded unit
   * squared (see [`kyle_volume_proxy`]).
   */
  kyle_proxy?: number | null;
  /**
   * Last close in currency per traded unit.
   */
  last_close: number;
  /**
   * Number of daily observations (closes) in the history.
   */
  observation_days: number;
  /**
   * Roll's relative full spread (see [`roll_effective_spread`]); null when the
   * adjacent-return covariance is not negative.
   */
  roll_spread?: number | null;
}
/**
 * Loss statistics for one attachment/detachment tranche over a simulated pool loss distribution.
 */
export interface TrancheLossStatistics {
  /**
   * Tranche attachment point as a fraction of pool notional, in `[0, 1)`.
   */
  attachment: number;
  /**
   * Tranche detachment point as a fraction of pool notional, in `(0, 1]`.
   */
  detachment: number;
  /**
   * Mean tranche loss in pool-notional units.
   */
  expected_loss_amount: number;
  /**
   * Mean tranche loss as a fraction of tranche notional, in `[0, 1]`.
   */
  expected_loss_fraction: number;
  /**
   * Probability-weighted mean tranche loss amount in the worst confidence tail.
   */
  expected_shortfall_amount: number;
  /**
   * Probability-weighted mean tranche loss fraction in the worst confidence tail.
   */
  expected_shortfall_fraction: number;
  /**
   * Share of paths whose loss strictly exceeds the exact attachment amount.
   */
  prob_attachment_breached: number;
  /**
   * Share of paths whose loss reaches or exceeds the exact detachment amount.
   */
  prob_full_writedown: number;
  /**
   * Original pool amount times the exact percentage-point width divided by 100.
   */
  tranche_notional: number;
  /**
   * Nearest-rank tranche loss amount at the distribution's confidence.
   */
  var_amount: number;
  /**
   * Nearest-rank tranche loss fraction at the distribution's confidence.
   */
  var_fraction: number;
  [k: string]: unknown;
}
/**
 * Row-stochastic N×N transition matrix representing migration probabilities over a fixed time horizon.
 */
export interface TransitionMatrix {
  /**
   * @minItems 3
   * @maxItems 3
   */
  data: [number[], number, number];
  horizon: number;
  scale: RatingScale;
}
/**
 * Workout and resolution costs.
 *
 * These reduce the net recovery available to creditors.
 */
export interface WorkoutCosts {
  /**
   * Direct costs as fraction of EAD (legal fees, administrative). Typical: 3-8%.
   */
  direct_cost_rate: number;
  /**
   * Indirect costs as fraction of EAD (opportunity cost, management distraction). Typical: 2-5%.
   */
  indirect_cost_rate: number;
}
/**
 * Workout-based LGD model using a collateral-first recovery waterfall.
 */
export interface WorkoutLgd {
  /**
   * Ordered collateral waterfall (highest priority first).
   */
  collateral: CollateralPiece[];
  /**
   * Direct and indirect resolution costs.
   */
  costs: WorkoutCosts;
  /**
   * Discount rate for time-value-of-money during workout.
   */
  discount_rate: number;
  /**
   * Expected workout duration in years. Typical: 1-5 years.
   */
  workout_years: number;
}
/**
 * Outcome of evaluating a `WorkoutLgd` model at one exposure at default.
 */
export interface WorkoutLgdResult {
  /**
   * Loss given default as a decimal fraction of EAD in `[0, 1]`.
   */
  lgd: number;
  /**
   * Net recovery amount in the same monetary units as the EAD, after the
   * collateral cap, workout costs, and discounting to the default date.
   */
  net_recovery: number;
  /**
   * Recovery rate `1 - lgd` as a decimal fraction in `[0, 1]`.
   */
  recovery_rate: number;
  [k: string]: unknown;
}
/**
 * h-step ahead yield curve forecast with confidence bands.
 */
export interface YieldForecast {
  /**
   * Factor point forecast [beta1, beta2, beta3].
   *
   * @minItems 3
   * @maxItems 3
   */
  factors: [number, number, number];
  /**
   * Forecast horizon in periods.
   */
  horizon: number;
  /**
   * 95% confidence band lower bound per tenor (length N).
   */
  lower_95: number[];
  /**
   * Tenor grid (length N).
   */
  tenors: number[];
  /**
   * 95% confidence band upper bound per tenor (length N).
   */
  upper_95: number[];
  /**
   * Point forecast: zero rates at each tenor (length N).
   */
  yields: number[];
  [k: string]: unknown;
}
/**
 * A panel of yield observations: rows = dates, columns = tenors.
 */
export interface YieldPanel {
  /**
   * Observation dates (optional, for labeling). Length T if provided.
   */
  dates?: _common.DateWire[] | null;
  /**
   * Tenor grid in years, length N. Must be sorted ascending, all > 0.
   */
  tenors: number[];
  /**
   * Yield matrix: T rows (dates) x N columns (tenors).
   * Entry (t, i) is the zero rate at observation t for tenor i.
   *
   * @minItems 3
   * @maxItems 3
   */
  yields: [number[], number, number];
  [k: string]: unknown;
}
/**
 * PCA decomposition of yield curve changes.
 */
export interface YieldPca {
  /**
   * Loadings matrix: N tenors x K components (columns are eigenvectors).
   *
   * @minItems 3
   * @maxItems 3
   */
  loadings: [number[], number, number];
  /**
   * Centered offsets relative to `mean_origin` in decimal yield units (length N).
   *
   * @minItems 3
   * @maxItems 3
   */
  mean_offset: [number[], number, null];
  /**
   * Shifted centering origins in decimal yield units (length N).
   *
   * @minItems 3
   * @maxItems 3
   */
  mean_origin: [number[], number, null];
  /**
   * Scores matrix: (T-1) dates x K components.
   *
   * @minItems 3
   * @maxItems 3
   */
  scores: [number[], number, number];
  /**
   * Tenor grid (length N).
   */
  tenors: number[];
  [k: string]: unknown;
}
/**
 * Serializable view of the leading components of a `YieldPca` fit.
 */
export interface YieldPcaView {
  /**
   * Cumulative explained-variance fraction through each leading component.
   */
  cumulative_variance: number[];
  /**
   * Leading eigenvalues in descending order.
   */
  eigenvalues: number[];
  /**
   * Fraction of total variance explained by each leading component.
   */
  explained_variance_ratio: number[];
  /**
   * Row-major loadings `loadings[tenor][k]` for the leading components.
   */
  loadings: number[][];
  /**
   * Column means subtracted from the yield changes before PCA (one per tenor).
   */
  mean_change: number[];
  /**
   * Centered offsets relative to `mean_origin` in decimal yield units (one per tenor).
   */
  mean_offset: number[];
  /**
   * Shifted centering origins in decimal yield units (one per tenor).
   */
  mean_origin: number[];
  /**
   * Row-major scores `scores[t][k]` (one row per yield-change observation).
   */
  scores: number[][];
  /**
   * Tenor grid in years, in loading-row order.
   */
  tenors: number[];
  /**
   * Variance of the complete decomposition, including omitted components.
   */
  total_variance: number;
  [k: string]: unknown;
}
