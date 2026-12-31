// Generated from the finstack-quant-margin JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  ClearingStatus,
  CollateralAssetClass,
  CollateralEligibility,
  CsaSpec,
  Currency,
  DateWire,
  DecimalWire,
  DrcPosition,
  DrcSector,
  DrcSeniority,
  EligibleCollateralSchedule,
  FrtbSensitivities,
  Id,
  ImCollateralResult,
  ImMethodology,
  ImParameters,
  MarginTenor,
  MaturityConstraints,
  Money,
  NettingSetId,
  OtcMarginSpec,
  ResultsMeta,
  RoundingContext,
  RoundingMode,
  RraoPosition,
  SimmCreditClassification,
  SimmCreditIdentity,
  SimmCreditSector,
  SimmCurvatureSensitivity,
  SimmRiskClass,
  SimmSensitivitiesJson,
  VmParameters,
} from '../_common.js';

/**
 * Built-in [`ScheduleAssetClass`] spellings.
 */
export type BuiltInScheduleAssetClass = "interest_rate" | "credit" | "equity" | "commodity" | "fx" | "other";
/**
 * CCP methodology type.
 */
export type CcpMethodology =
  "lch_swap_clear" | "lch_cds_clear" | "cme" | "ice_clear_credit" | "ice_clear_us" | "jscc" | "eurex" | "generic_proxy";
/**
 * FRTB correlation scenario for capital charge aggregation.
 *
 * The final SBA capital charge is max(low, medium, high).
 * Low and high scenarios scale prescribed correlations per BCBS d457,
 * floored/capped by the scenario-specific Basel formulas.
 */
export type CorrelationScenario = "low" | "medium" | "high";
/**
 * Provenance and basis of all observations in an XVA exposure profile.
 */
export type ExposureBasis =
  | {
      kind: "external";
      /**
       * Identifier of the common netting, collateral and model-time policy.
       */
      policy_id: string;
      /**
       * Stable identifier of the source data and its completeness attestation.
       */
      source_id: string;
    }
  | {
      kind: "simulated_uncollateralized";
      /**
       * Number of complete simulated paths including any antithetic partners.
       */
      path_count: number;
      /**
       * Fingerprint of the pricing, market, portfolio and process inputs.
       */
      source_id: string;
    }
  | {
      kind: "simulated_cash_vm";
      /**
       * Number of complete paths including antithetic partners.
       */
      path_count: number;
      /**
       * Fingerprint of the market, priced book, simulation and CSA.
       */
      source_id: string;
    };
/**
 * FRTB risk classes per BCBS d457.
 */
export type FrtbRiskClass = "girr" | "csr_non_sec" | "csr_sec_ctp" | "csr_sec_non_ctp" | "equity" | "commodity" | "fx";
/**
 * Source of the expected posted initial margin on a dated grid.
 */
export type ImProjectionBasis =
  | {
      kind: "external";
      /**
       * Legal portfolio scope measured by the supplied calculation.
       */
      netting_set: _common.NettingSetId;
      /**
       * Permanent identifier of the supplied evidence and methodology.
       */
      source_id: string;
    }
  | {
      /**
       * Elected deterministic approximation applied to the opening margin.
       */
      decay: ImDecayProfile;
      kind: "simm_decay";
      /**
       * Legal portfolio scope supplying the opening margin.
       */
      netting_set: _common.NettingSetId;
      /**
       * Fingerprint of the admitted inputs, calculation and projection.
       */
      source_id: string;
      /**
       * Selected historical margin parameter version.
       */
      version: "v2_6";
    };
/**
 * Deterministic decay applied to today's SIMM IM to approximate `E[IM(t)]`.
 *
 * `IM(t) = IM(0) × factor(t)`. This is the standard first-order practitioner
 * approximation for MVA (Green 2015, ch. 10): IM shrinks as the portfolio's
 * remaining risk runs off.
 *
 * # Variants
 *
 * | Variant | `factor(t)` | Use case |
 * |---|---|---|
 * | `Constant` | `1` | Evergreen / constantly re-hedged books |
 * | `LinearToMaturity` | `max(1 − t/T, 0)` | Amortizing linear-risk books |
 * | `SqrtTime` | `sqrt(max(1 − t/T, 0))` | DV01-style risk ∝ √(remaining time) |
 */
export type ImDecayProfile =
  | "constant"
  | {
      linear_to_maturity: {
        /**
         * Portfolio maturity `T` in years (must be positive and finite).
         */
        maturity_years: number;
      };
    }
  | {
      sqrt_time: {
        /**
         * Portfolio maturity `T` in years (must be positive and finite).
         */
        maturity_years: number;
      };
    };
/**
 * Funding-spread election in basis points for a dated IM profile.
 */
export type MarginFundingSpread =
  | {
      kind: "flat";
      /**
       * Spread in basis points (for example 25 represents 0.25%).
       */
      spread_bp: number;
    }
  | {
      kind: "dated";
      /**
       * Calendar dates and spread quotes in basis points. The dates must
       * cover the open and close of the admitted IM horizon.
       */
      knots: [_common.DateWire, number][];
    };
/**
 * Type of margin call.
 *
 * Classifies the nature of a margin call for proper processing
 * and accounting treatment.
 */
export type MarginCallType = "variation_margin_post" | "variation_margin_collect";
/**
 * OTC derivative margin specifications including CSA terms, thresholds, and collateral eligibility. Covers ISDA CSA, BCBS-IOSCO regulatory margin, and CCP clearing requirements.
 */
export type MarginEnvelope =
  | {
      /**
       * OTC margin specification payload.
       */
      otc_margin_spec: _common.OtcMarginSpec;
      /**
       * Required contract marker.
       */
      schema: MarginSchema;
    }
  | {
      /**
       * CSA specification payload.
       */
      csa_spec: _common.CsaSpec;
      /**
       * Required contract marker.
       */
      schema: MarginSchema;
    }
  | {
      /**
       * Margin call payload.
       */
      margin_call: MarginCall;
      /**
       * Required contract marker.
       */
      schema: MarginSchema;
    };
/**
 * Typed value of the required margin schema marker.
 */
export type MarginSchema = "finstack_quant.margin/1";
/**
 * SA-CCR asset class for add-on computation.
 *
 * Each derivative trade is assigned to exactly one asset class.
 * The add-on formula and supervisory parameters differ by class.
 */
export type SaCcrAssetClass = "interest_rate" | "fx" | "credit" | "equity" | "commodity";
/**
 * SA-CCR option type for delta computation.
 */
export type SaCcrOptionType = "call_long" | "call_short" | "put_long" | "put_short";
/**
 * Supervisory classification required for credit, equity and commodity trades.
 * Parameters are prescribed by CRE52.72; this is independent of hedging-set identity.
 */
export type SaCcrSupervisoryCategory =
  | "credit_aa"
  | "credit_a"
  | "credit_bbb"
  | "credit_bb"
  | "credit_b"
  | "credit_ccc"
  | "credit_index_ig"
  | "credit_index_hy"
  | "equity_single_name"
  | "equity_index"
  | "commodity_electricity"
  | "commodity_other";
/**
 * Asset class for schedule-based IM calculation.
 */
export type ScheduleAssetClass = BuiltInScheduleAssetClass | string;
/**
 * SIMM version identifier.
 */
export type SimmVersion = "v2_6";

/**
 * A breach of a collateral concentration limit.
 */
export interface ConcentrationBreach {
  /**
   * Asset class that breached
   */
  asset_class: _common.CollateralAssetClass;
  /**
   * Excess fraction above limit
   */
  excess: number;
  /**
   * Actual fraction of total collateral
   */
  fraction: number;
  /**
   * Allowed concentration limit
   */
  limit: number;
}
/**
 * One time bucket of a CVA or DVA sum.
 *
 * The bucket ends at `time` and starts at the previous row's `time` (the
 * first bucket starts at the valuation date, where survival and the discount
 * factor are `1` and the exposure is held flat at the first profile node).
 * The row records the factors exactly as multiplied:
 *
 * ```text
 * contribution = loss_given_default × exposure_mid
 *              × marginal_default_probability × discount_factor_mid
 *              × survival_weight
 * ```
 *
 * For CVA the defaulting party is the counterparty and the exposure is EPE;
 * for DVA the defaulting party is the institution and the exposure is the
 * supplied ENE as-is (posted initial margin is not deducted; any collateral
 * adjustment must already be reflected in the input exposure profile).
 */
export interface CreditXvaRow {
  /**
   * This bucket's term of the adjustment, in the exposure profile's
   * currency (non-negative).
   */
  contribution: number;
  /**
   * Discount factor `DF(time)` read from the discount curve.
   */
  discount_factor: number;
  /**
   * Average of the discount factors at the bucket start and end.
   */
  discount_factor_mid: number;
  /**
   * Average of the exposure at the bucket start and end, in the exposure
   * profile's currency (non-negative).
   */
  exposure_mid: number;
  /**
   * Loss given default `1 − recovery rate` of the defaulting party, as a
   * decimal fraction; identical on every row.
   */
  loss_given_default: number;
  /**
   * Probability that the defaulting party defaults inside the bucket:
   * `max(S(previous time) − S(time), 0)`.
   */
  marginal_default_probability: number;
  /**
   * Survival probability `S(time)` of the defaulting party read from its
   * hazard curve, in `[0, 1]`.
   */
  survival_probability: number;
  /**
   * Average over the bucket of the *other* party's survival probability
   * (first-to-default weighting): the institution's for CVA, the
   * counterparty's for DVA. Exactly `1` for a unilateral adjustment.
   */
  survival_weight: number;
  /**
   * Bucket end in years from the valuation date.
   */
  time: number;
}
/**
 * SA-CCR Exposure at Default result.
 */
export interface EadResult {
  /**
   * Aggregate add-on before multiplier.
   */
  add_on_aggregate: number;
  /**
   * Add-on by asset class.
   */
  add_on_by_asset_class: {
    [k: string]: number;
  };
  /**
   * Alpha multiplier (1.4 per regulation).
   */
  alpha: number;
  /**
   * Exposure at Default: `alpha * (RC + PFE)`, capped for margined sets
   * at the same netting set calculated on an unmargined basis (excluding
   * collected variation margin while retaining NICA and posted collateral).
   */
  ead: number;
  /**
   * Whether the unmargined EAD cap strictly reduced `ead` below
   * `pre_cap_ead` (`unmargined_cap < pre_cap_ead`). Always `false` for
   * unmargined netting sets.
   */
  is_capped: boolean;
  /**
   * Maturity factor applied.
   */
  maturity_factor: number;
  /**
   * Policy metadata stamped by the computing layer: numeric mode, active
   * rounding context, any applied FX policy, and the parallel-execution
   * flag.
   */
  meta?: _common.ResultsMeta;
  /**
   * PFE multiplier (accounts for over-collateralization).
   */
  multiplier: number;
  /**
   * Potential future exposure component (pre-cap for margined sets).
   */
  pfe: number;
  /**
   * Pre-cap Exposure at Default (`alpha * (RC + PFE)`), equal to `ead` for
   * unmargined netting sets and before applying the unmargined cap for
   * margined netting sets.
   */
  pre_cap_ead: number;
  /**
   * Replacement cost component (pre-cap for margined sets).
   */
  rc: number;
  /**
   * Unmargined EAD cap for margined netting sets (computed without
   * collected variation margin while retaining NICA and posted collateral
   * per Basel CRE52.10/23), or `None` for unmargined netting sets.
   */
  unmargined_cap?: number | null;
}
/**
 * Excess collateral result.
 */
export interface ExcessCollateral {
  /**
   * Collateral value
   */
  collateral_value: _common.Money;
  /**
   * Excess amount (positive) or shortfall (negative)
   */
  excess: _common.Money;
  /**
   * Required value
   */
  required_value: _common.Money;
}
/**
 * Diagnostics from exposure simulation capturing data quality metrics.
 *
 * Populated by the exposure computation engine to let callers distinguish
 * genuine zero exposure from missing data.
 */
export interface ExposureDiagnostics {
  /**
   * Number of time grid points where market data could not be rolled forward.
   */
  market_roll_failures: number;
  /**
   * Total time grid points evaluated.
   */
  total_time_points: number;
  /**
   * Total number of individual instrument valuation failures across all time points.
   */
  valuation_failures: number;
}
/**
 * Exposure profile computed at each time grid point.
 */
export interface ExposureProfile {
  /**
   * Valuation cut and required opening observation date.
   */
  as_of: _common.DateWire;
  /**
   * Provenance of the exposure model and the complete observation grid.
   */
  basis: ExposureBasis;
  /**
   * Reporting currency shared by all marks, exposures and adjustments.
   */
  currency: _common.Currency;
  /**
   * Strictly increasing calendar observations starting on the valuation cut.
   */
  dates: _common.DateWire[];
  /**
   * Completeness counters for the admitted grid. Failed points or valuations invalidate it.
   */
  diagnostics: ExposureDiagnostics;
  /**
   * Expected positive part of the negated exposed mark at each date,
   * after any settled collateral in the elected basis.
   */
  ene: number[];
  /**
   * Expected positive part of the exposed mark at each date, after any
   * settled collateral in the elected basis.
   */
  epe: number[];
  /**
   * Portfolio mark-to-market value at each time point (may be negative).
   */
  mtm_values: number[];
  /**
   * Aligned model year fractions, starting at zero and strictly increasing.
   */
  times: number[];
}
/**
 * Complete FRTB SBA capital charge result.
 */
export interface FrtbSbaResult {
  /**
   * Which correlation scenario produced the binding charge for each component.
   */
  binding_scenario: CorrelationScenario;
  /**
   * Curvature risk charge by risk class.
   */
  curvature_by_risk_class: {
    [k: string]: number;
  };
  /**
   * Delta risk charge by risk class.
   */
  delta_by_risk_class: {
    [k: string]: number;
  };
  /**
   * Default Risk Charge (credit + equity).
   */
  drc: number;
  /**
   * Policy metadata stamped by the computing layer: numeric mode, active
   * rounding context, any applied FX policy, and the parallel-execution
   * flag.
   */
  meta?: _common.ResultsMeta;
  /**
   * Residual Risk Add-On.
   */
  rrao: number;
  /**
   * Per-risk-class delta, vega and curvature charges under every evaluated
   * correlation scenario, in the reporting currency.
   *
   * Has one entry per key of `scenario_charges`; the three maps of an
   * entry sum to that scenario's `scenario_charges` value, and the entry
   * for `binding_scenario` equals `delta_by_risk_class`,
   * `vega_by_risk_class` and `curvature_by_risk_class`. Empty only when
   * deserialized from JSON written before this field existed.
   */
  scenario_breakdown?: {
    [k: string]: FrtbScenarioCharges;
  };
  /**
   * Delta+Vega+Curvature charge under each scenario (for transparency).
   */
  scenario_charges: {
    [k: string]: number;
  };
  /**
   * Total capital charge (sum of all components).
   */
  total: number;
  /**
   * Vega risk charge by risk class.
   */
  vega_by_risk_class: {
    [k: string]: number;
  };
}
/**
 * Delta, vega and curvature charges by risk class under one correlation scenario.
 *
 * Risk classes whose charge is zero are omitted, as in the top-level
 * [`FrtbSbaResult`] maps. Amounts are in the reporting currency of the
 * sensitivities.
 */
export interface FrtbScenarioCharges {
  /**
   * Curvature risk charge by risk class under this scenario.
   */
  curvature_by_risk_class: {
    [k: string]: number;
  };
  /**
   * Delta risk charge by risk class under this scenario.
   */
  delta_by_risk_class: {
    [k: string]: number;
  };
  /**
   * Vega risk charge by risk class under this scenario.
   */
  vega_by_risk_class: {
    [k: string]: number;
  };
}
/**
 * Funding cost/benefit configuration for FVA and MVA calculation.
 */
export interface FundingConfig {
  /**
   * Funding benefit spread in basis points (benefit on negative exposure).
   *
   * If `None`, symmetric funding is assumed: `funding_benefit = funding_spread`.
   * In practice, the benefit spread may be lower than the cost spread
   * due to asymmetric funding conditions.
   */
  funding_benefit_bp?: number | null;
  /**
   * Funding spread in basis points (cost on positive exposure).
   *
   * This is the spread over the risk-free rate that the institution
   * pays to fund positive (out-of-the-money to counterparty) exposure.
   * Typical values: 20–100 bp depending on the institution's credit quality.
   */
  funding_spread_bp: number;
  /**
   * Expected initial-margin profile `E[IM(t)]` that drives MVA.
   *
   * When `Some`, [`crate::xva::cva::compute_bilateral_xva`] prices the
   * lifetime funding cost of posting this IM and reports it as
   * [`XvaResult::mva`]. When `None`, MVA is not computed and
   * [`XvaResult::mva`] is `None`.
   *
   * Build the profile with
   * [`crate::xva::mva::im_profile_from_simm`] (deterministic SIMM decay), or
   * supply the path-consistent mean IM from your own simulation.
   */
  im_profile?: ImProfile | null;
  /**
   * Explicit, separately elected funding spread for posted IM.
   * Supply it together with the IM profile to enable MVA.
   */
  margin_funding_spread?: MarginFundingSpread | null;
}
/**
 * Complete dated expected posted initial margin in one currency and netting set.
 */
export interface ImProfile {
  /**
   * Reporting date and first observation.
   */
  as_of: _common.DateWire;
  /**
   * Legal scope, source and election for the expected IM.
   */
  basis: ImProjectionBasis;
  /**
   * Currency of the opening and every projected amount.
   */
  currency: _common.Currency;
  /**
   * Calendar observations starting with the valuation date and ending at the horizon.
   */
  dates: _common.DateWire[];
  /**
   * Expected posted IM in major units of the calculation currency, nonnegative.
   */
  im_values: number[];
}
/**
 * One time bucket of an FVA sum.
 *
 * The bucket ends at `time` and starts at the previous row's `time` (the
 * first bucket starts at the valuation date). The row records the factors
 * exactly as multiplied:
 *
 * ```text
 * contribution = (epe_mid × funding_spread − ene_mid × funding_benefit_spread)
 *              × discount_factor_mid × dt × joint_survival_mid
 * ```
 */
export interface FundingXvaRow {
  /**
   * This bucket's term of the FVA, in the exposure profile's currency
   * (positive = funding cost).
   */
  contribution: number;
  /**
   * Discount factor `DF(time)` read from the discount curve.
   */
  discount_factor: number;
  /**
   * Average of the discount factors at the bucket start and end.
   */
  discount_factor_mid: number;
  /**
   * Bucket length in years: `time` minus the previous row's `time`.
   */
  dt: number;
  /**
   * Average expected negative exposure over the bucket, in the exposure
   * profile's currency (non-negative magnitude).
   */
  ene_mid: number;
  /**
   * Average expected positive exposure over the bucket, in the exposure
   * profile's currency.
   */
  epe_mid: number;
  /**
   * Funding benefit spread applied to `ene_mid`, as a decimal fraction per
   * year (basis points / 10 000); identical on every row.
   */
  funding_benefit_spread: number;
  /**
   * Funding cost spread applied to `epe_mid`, as a decimal fraction per
   * year (basis points / 10 000); identical on every row.
   */
  funding_spread: number;
  /**
   * Product of the bucket-average counterparty and own survival
   * probabilities. Exactly `1` when no hazard curves are applied.
   */
  joint_survival_mid: number;
  /**
   * Bucket end in years from the valuation date.
   */
  time: number;
}
/**
 * Haircut sensitivity (Haircut01) result.
 */
export interface Haircut01 {
  /**
   * Collateral value
   */
  collateral_value: _common.Money;
  /**
   * Current haircut (decimal)
   */
  current_haircut: number;
  /**
   * PV change for +1bp haircut
   */
  pv_change: _common.Money;
}
/**
 * Dated admitted SIMM netting scope and deterministic projection election.
 */
export interface ImProjectionSpec {
  /**
   * Day on which opening SIMM and the projected profile are measured.
   */
  as_of: _common.DateWire;
  /**
   * Currency for aggregation and all values in the projection.
   */
  currency: _common.Currency;
  /**
   * Dated projection grid starting at valuation and ending at the horizon; any within-horizon runoff date is inserted automatically if absent.
   */
  dates: _common.DateWire[];
  /**
   * Explicitly elected deterministic margin runoff approximation.
   */
  decay: ImDecayProfile;
  /**
   * Distinct, qualified bilateral or cleared netting scope with legal agreement identity.
   */
  netting_set: _common.NettingSetId;
  /**
   * Identity of the admitted margin run or snapshot.
   */
  scope_source: string;
}
/**
 * Initial margin calculation result.
 */
export interface ImResult {
  /**
   * Calculated initial margin amount
   */
  amount: _common.Money;
  /**
   * Whether the amount is an approximation rather than
   * an exact computation under the named methodology.
   *
   * Approximations need not be conservative. Historical SIMM sets this flag
   * because its input dimensions and some aggregation stages are simplified.
   * Also set by the clearing-house calculator when it computes a conservative
   * `|exposure_base| x conservative_rate` proxy. Portfolio-level consumers
   * should surface this flag: an approximated IM is suitable for indicative
   * funding/capacity analysis, not for reconciling actual CCP margin calls.
   */
  approximation: boolean;
  /**
   * Calculation date
   */
  as_of: _common.DateWire;
  /**
   * Breakdown by risk class (if available)
   *
   * Keys are methodology-specific component labels. SIMM publishes
   * `IR_Delta`, `IR_Vega`, `IR_Curvature`, `Credit_Qualifying_Delta`,
   * `Credit_Qualifying_Vega`, `Credit_Qualifying_Curvature`,
   * `Credit_NonQualifying_Delta`, `Credit_NonQualifying_Vega`,
   * `Credit_NonQualifying_Curvature`, `Equity_Delta`, `Equity_Vega`,
   * `Equity_Curvature`, `FX_Delta`, `FX_Vega`, `FX_Curvature`,
   * `Commodity_Delta`, `Commodity_Vega`, and `Commodity_Curvature`; the
   * schedule calculator publishes the normalised asset class (for example
   * `interest_rate`, or `interest_rate_ngr` for NGR netting-set results).
   * Values are IM amounts for that component.
   */
  breakdown: {
    [k: string]: _common.Money;
  };
  /**
   * Methodology used for calculation
   */
  methodology: _common.ImMethodology;
  /**
   * Margin Period of Risk in business days used in calculation
   */
  mpor_days: number;
  /**
   * SIMM aggregation detail behind `breakdown` and `amount`: weighted
   * sensitivities, concentration factors and bucket-level `K` for every
   * component, plus the per-risk-class totals and the MPOR scale.
   *
   * `Some` only for results produced by the SIMM calculator; `None` for
   * every other methodology and for JSON written before this field
   * existed.
   */
  simm_detail?: SimmDetail | null;
}
/**
 * Aggregation detail of one SIMM calculation.
 *
 * All amounts are in the calculation currency (USD) and are stated
 * **before** the MPOR scale, so:
 *
 * ```text
 * breakdown[c.component]      = c.margin × mpor_scale
 * risk_class_margins[class]   = Σ c.margin over components of that class
 * amount                      = sqrt(Σᵢ Σⱼ ψᵢⱼ Kᵢ Kⱼ) × mpor_scale
 * ```
 *
 * where `Kᵢ` are the `risk_class_margins` and `ψ` is the SIMM
 * inter-risk-class correlation matrix of the calculator's parameters.
 */
export interface SimmDetail {
  /**
   * One entry per key of [`ImResult::breakdown`], in calculation order.
   */
  components: SimmComponentDetail[];
  /**
   * Multiplier applied to the aggregate and to every breakdown amount:
   * `sqrt(mpor_days / 10)` (dimensionless; `1` at the standard 10-day
   * MPOR).
   */
  mpor_scale: number;
  /**
   * Margin per risk class before inter-risk-class correlation and before
   * the MPOR scale: the sum of that class's delta, vega and curvature
   * component margins. Risk classes with no positive component are absent.
   */
  risk_class_margins: {
    [k: string]: number;
  };
}
/**
 * Bucket-level detail of one SIMM breakdown component.
 */
export interface SimmComponentDetail {
  /**
   * Buckets in the canonical order used by the cross-bucket aggregation.
   */
  buckets: SimmBucketDetail[];
  /**
   * Component label; equals the matching [`ImResult::breakdown`] key (for
   * example `IR_Delta`).
   */
  component: string;
  /**
   * Historical volatility ratio (dimensionless). For equity, FX and
   * commodity vega components it multiplies every `sensitivity` before
   * risk weighting. For the interest-rate curvature component the
   * component margin is divided by its square. `1` everywhere else.
   */
  historical_volatility_ratio: number;
  /**
   * Component margin after cross-bucket aggregation, before the MPOR
   * scale, in the calculation currency.
   */
  margin: number;
  /**
   * Risk class whose margin this component adds to.
   */
  risk_class: _common.SimmRiskClass;
}
/**
 * One SIMM bucket: its weighted sensitivities and intra-bucket aggregate.
 *
 * What a bucket is depends on the component: a currency for interest rate,
 * a credit sector for credit qualifying, `residual` for credit
 * non-qualifying, one name for equity, `fx` for FX, and the commodity
 * bucket number for commodity.
 */
export interface SimmBucketDetail {
  /**
   * Bucket label (see the type documentation).
   */
  bucket: string;
  /**
   * Intra-bucket aggregate `K_b = sqrt(Σᵢ Σⱼ ρᵢⱼ WSᵢ WSⱼ)` in the
   * calculation currency, with `ρ` from the calculator's parameters.
   */
  k: number;
  /**
   * Sum of the weighted sensitivities capped to `[-k, k]`: the `S_b` term
   * used wherever the component correlates this bucket with another.
   */
  signed_sum: number;
  /**
   * Weighted sensitivities in the order they enter the intra-bucket
   * correlated sum.
   */
  weighted_sensitivities: SimmWeightedSensitivity[];
}
/**
 * One weighted sensitivity inside a SIMM bucket.
 *
 * For delta and vega components
 * `weighted_sensitivity = sensitivity × historical_volatility_ratio ×
 * risk_weight × concentration_factor` (the ratio is the component's). For
 * curvature components `sensitivity` is the factor's curvature risk
 * exposure after the expiry scaling factor and netting, and the weight and
 * concentration factor are `1`.
 */
export interface SimmWeightedSensitivity {
  /**
   * Concentration risk factor `max(1, sqrt(|net sensitivity| / threshold))`
   * applied to this sensitivity (dimensionless, `≥ 1`).
   */
  concentration_factor: number;
  /**
   * Risk factor label: currency, issuer or name, currency pair
   * (`AAA/BBB`), or commodity bucket number.
   */
  risk_factor: string;
  /**
   * SIMM risk weight from the calculator's parameters, as published and
   * multiplied directly against the sensitivity.
   */
  risk_weight: number;
  /**
   * Net input sensitivity for this factor, in the units documented on
   * [`SimmSensitivities`](crate::types::SimmSensitivities) (calculation currency
   * per unit move).
   */
  sensitivity: number;
  /**
   * Tenor label of the sensitivity; `None` for factors without a tenor
   * dimension.
   */
  tenor?: string | null;
  /**
   * Weighted sensitivity `WS` entering the intra-bucket aggregation, in
   * the calculation currency.
   */
  weighted_sensitivity: number;
}
/**
 * Margin call event.
 *
 * Represents a single margin call with all relevant details for
 * processing and settlement.
 */
export interface MarginCall {
  /**
   * Nonnegative transfer amount; call_type specifies the desk cashflow direction.
   */
  amount: _common.Money;
  /**
   * Date the margin call is issued
   */
  call_date: _common.DateWire;
  /**
   * Type of margin call
   */
  call_type: MarginCallType;
  /**
   * Specific collateral type requested (if applicable)
   */
  collateral_type?: _common.CollateralAssetClass | null;
  /**
   * MTA applied (may have reduced the call amount)
   */
  mta_applied: _common.Money;
  /**
   * Mark-to-market value that triggered the call
   */
  mtm_trigger: _common.Money;
  /**
   * Settlement date for the margin transfer
   */
  settlement_date: _common.DateWire;
  /**
   * Threshold in effect at time of call
   */
  threshold: _common.Money;
}
/**
 * Margin constants a host needs to interpret inputs and results.
 */
export interface MarginConstants {
  /**
   * Registry id of the BCBS-IOSCO regulatory IM schedule.
   */
  BCBS_IOSCO_SCHEDULE_ID: string;
  /**
   * [`CALENDAR_DAYS_PER_YEAR`]: days per year for ACT/365 Fixed year fractions.
   */
  CALENDAR_DAYS_PER_YEAR: number;
  /**
   * Margin period of risk, in business days, stamped on haircut-based IM results.
   */
  HAIRCUT_MPOR_DAYS: number;
  /**
   * One basis point as a decimal ([`finstack_quant_core::math::units::ONE_BASIS_POINT`]).
   */
  ONE_BP: number;
  /**
   * Number of SIMM commodity buckets.
   */
  SIMM_COMMODITY_BUCKET_COUNT: number;
  /**
   * SIMM tenor bucket labels accepted by the sensitivity containers, shortest first.
   */
  SIMM_TENORS: string[];
  /**
   * SIMM tenor bucket boundaries in years, keyed by the [`tenor_buckets`] constant names.
   */
  tenor_buckets: TenorBucketYears;
}
/**
 * SIMM tenor bucket boundaries in years (the [`tenor_buckets`] constants).
 */
export interface TenorBucketYears {
  /**
   * 3 month bucket threshold.
   */
  BUCKET_3M: number;
}
/**
 * Margin funding cost result.
 */
export interface MarginFundingCost {
  /**
   * Net funding cost (annualized)
   */
  annual_cost: _common.Money;
  /**
   * Collateral return rate (e.g., Fed Funds)
   */
  collateral_rate: number;
  /**
   * Funding rate (annualized)
   */
  funding_rate: number;
  /**
   * Posted margin amount
   */
  margin_posted: _common.Money;
}
/**
 * Margin utilization result.
 */
export interface MarginUtilization {
  posted: _common.Money;
  required: _common.Money;
}
/**
 * Replayable interval on the merged IM and funding-spread grid.
 */
export interface MvaInterval {
  /**
   * Funding cost contributed by this interval, in profile currency.
   */
  contribution: number;
  /**
   * Factors at the end of the interval.
   */
  end: MvaPoint;
  /**
   * Factors at the start of the interval.
   */
  start: MvaPoint;
  /**
   * Year fraction of this interval on ACT/365 Fixed.
   */
  years: number;
}
/**
 * Full set of observed dated factors at one end of an MVA interval.
 */
export interface MvaPoint {
  /**
   * Counterparty survival relative to valuation, or one when excluded.
   */
  counterparty_survival: number;
  /**
   * Calendar date at which each curve is sampled on its own clock.
   */
  date: _common.DateWire;
  /**
   * Risk-free discount factor relative to the valuation date.
   */
  discount_factor: number;
  /**
   * Expected posted IM in major units of the result currency.
   */
  expected_im: number;
  /**
   * Institution's survival probability relative to valuation, or one when excluded.
   */
  own_survival: number;
  /**
   * Elected funding spread in basis points.
   */
  spread_bp: number;
}
/**
 * Result of an MVA computation.
 */
export interface MvaResult {
  /**
   * Mean IM weighted only by elapsed time, in reporting currency.
   */
  average_im: number;
  /**
   * Dated and identified expected posted IM used for the cost.
   */
  im_profile: ImProfile;
  /**
   * Exact merged grid with start and end factors and costs contributed.
   */
  intervals: MvaInterval[];
  /**
   * Expected funding cost in reporting currency per calculation horizon.
   */
  mva: number;
}
/**
 * Netting set configuration for SA-CCR.
 */
export interface SaCcrNettingSetConfig {
  /**
   * Valuation date used for forward-start and remaining-maturity calculations.
   */
  as_of: _common.DateWire;
  /**
   * Net variation margin held, excluding NICA (positive = bank holds
   * collateral). Total recognized adjusted collateral `C` is
   * `collateral + nica`, formed by the replacement-cost kernel, so NICA must
   * not also be included here.
   */
  collateral: number;
  /**
   * Whether the netting set is subject to a margin agreement.
   */
  is_margined: boolean;
  /**
   * Margin period of risk in business days (default: 10 for bilateral).
   */
  mpor_days: number;
  /**
   * Minimum transfer amount (MTA).
   */
  mta: number;
  /**
   * Netting set identifier.
   */
  netting_set_id: _common.NettingSetId;
  /**
   * Net independent collateral amount (NICA), held separately from
   * `collateral` and added to it when forming `C`.
   */
  nica: number;
  /**
   * Threshold amount (TH) under the margin agreement.
   */
  threshold: number;
}
/**
 * A single derivative trade for SA-CCR EAD computation.
 */
export interface SaCcrTrade {
  /**
   * Asset class assignment.
   */
  asset_class: SaCcrAssetClass;
  /**
   * Long (+1.0) or short (-1.0) direction.
   */
  direction: number;
  /**
   * Underlying end date used for supervisory duration; linear trade maturity.
   */
  end_date: _common.DateWire;
  /**
   * Hedging set identifier within the asset class.
   * Trades with the same hedging set can partially offset.
   */
  hedging_set: string;
  /**
   * Whether this trade is an option.
   */
  is_option: boolean;
  /**
   * Current mark-to-market value.
   */
  mtm: number;
  /**
   * Notional in reporting currency before supervisory duration for IR/credit.
   * FX, equity and commodity notionals must already use CRE52 adjusted notionals.
   */
  notional: number;
  /**
   * Option expiry for maturity-factor calculation, distinct from the
   * underlying start/end dates used for supervisory duration.
   */
  option_maturity_date?: _common.DateWire | null;
  /**
   * Option exercise type if applicable.
   */
  option_type?: SaCcrOptionType | null;
  /**
   * Underlying start date used for IR/credit supervisory duration.
   */
  start_date: _common.DateWire;
  /**
   * Explicit supervisory category; required outside IR and FX.
   */
  supervisory_category?: SaCcrSupervisoryCategory | null;
  /**
   * Supervisory delta adjustment.
   * For linear trades: +1 (long) or -1 (short).
   * For options: delta from Black-Scholes or equivalent.
   */
  supervisory_delta: number;
  /**
   * Unique trade identifier.
   */
  trade_id: string;
  /**
   * Underlier reference (e.g., currency pair, issuer, equity name, commodity).
   */
  underlier: string;
}
/**
 * Variation margin calculation result.
 */
export interface VmResult {
  /**
   * Signed collateral balance netted against `net_exposure`, exactly as
   * passed to the calculator: positive when the desk holds collateral,
   * negative when the desk has posted it.
   */
  collateral_balance: _common.Money;
  /**
   * Amount to collect from the counterparty, including returned collateral
   */
  collect_amount: _common.Money;
  /**
   * Call date: the requested valuation date rolled to the next business
   * day of the CSA calendar (Following) when it is not one.
   */
  date: _common.DateWire;
  /**
   * Gross mark-to-market exposure
   */
  gross_exposure: _common.Money;
  /**
   * CSA independent amount added to the threshold-adjusted exposure to
   * give `net_exposure`, in the CSA base currency.
   */
  independent_amount: _common.Money;
  /**
   * CSA minimum transfer amount in the CSA base currency. When
   * `|unrounded_call| < mta`, no transfer is made and both `post_amount`
   * and `collect_amount` are zero.
   */
  mta: _common.Money;
  /**
   * Net exposure after applying threshold and independent amount
   */
  net_exposure: _common.Money;
  /**
   * Amount to post to the counterparty, including returned collateral
   */
  post_amount: _common.Money;
  /**
   * CSA rounding increment in the CSA base currency. A transfer that
   * passes the MTA test has its magnitude rounded to a multiple of this
   * increment: up when `unrounded_call` has the same sign as
   * `net_exposure` (a delivery), down otherwise (a return). Zero disables
   * rounding.
   */
  rounding_increment: _common.Money;
  /**
   * Settlement date for the margin transfer
   */
  settlement_date: _common.DateWire;
  /**
   * CSA threshold applied symmetrically to `|gross_exposure|`, in the CSA
   * base currency (non-negative).
   */
  threshold: _common.Money;
  /**
   * Signed credit support amount before the minimum-transfer test and
   * rounding: `net_exposure − collateral_balance`. Positive means collect
   * from the counterparty, negative means the desk pays (post or return).
   */
  unrounded_call: _common.Money;
}
/**
 * Result of XVA calculations.
 */
export interface XvaResult {
  /**
   * CVA (positive = cost to the desk): unilateral when produced by
   * [`crate::xva::cva::compute_cva`], or bilateral (weighted by own
   * survival) when produced by [`crate::xva::cva::compute_bilateral_xva`].
   *
   * Represents the expected loss due to counterparty default,
   * discounted to present value.
   */
  cva: number;
  /**
   * Per-time-bucket terms of the CVA sum, one row per exposure-profile
   * node, in time order. Summing `contribution` in row order reproduces
   * `cva`. Empty only when deserialized from JSON written before this
   * field existed.
   */
  cva_rows?: CreditXvaRow[];
  /**
   * DVA (Debit Valuation Adjustment): own-default benefit.
   *
   * Positive DVA represents the expected gain to the desk from
   * the institution's own default on negative-exposure positions.
   *
   * `None` when DVA is not computed (unilateral CVA only).
   */
  dva?: number | null;
  /**
   * Per-time-bucket terms of the DVA sum, in time order; `contribution`
   * sums to `dva`. `Some` exactly when `dva` is `Some` (bilateral XVA).
   */
  dva_rows?: CreditXvaRow[] | null;
  /**
   * Time-weighted diagnostic of the right-endpoint running maximum of EPE.
   *
   * Computed as:
   * ```text
   * Effective_EPE_avg = (1 / min(1, M)) × Σₖ Effective_EPE(tₖ) × Δtₖ
   * ```
   *
   * where `M` is the portfolio maturity and `Δtₖ = tₖ - tₖ₋₁`.
   * Reported as an XVA exposure diagnostic matching the Basel Internal
   * Models Method (IMM, Basel Framework CRE53) Effective EPE concept;
   * it is distinct from SA-CCR (CRE52 / BCBS 279) and is not consumed by
   * [`crate::regulatory::sa_ccr::SaCcrEngine`].
   *
   * # References
   *
   * - Gregory XVA Challenge: `docs/REFERENCES.md#gregory-xva-challenge`
   * - Basel Framework CRE53 (Internal Models Method for counterparty credit risk)
   */
  effective_epe: number;
  /**
   * Effective EPE profile: `(time, Effective_EPE(t))`.
   *
   * Running maximum of expected positive exposure:
   * `Effective_EPE(t_k) = max(Effective_EPE(t_{k-1}), EPE(t_k))`
   *
   * Reported as an XVA exposure diagnostic following the Basel Internal
   * Models Method (IMM, Basel Framework CRE53) effective-EE convention;
   * this is distinct from SA-CCR and is not consumed by
   * [`crate::regulatory::sa_ccr::SaCcrEngine`].
   *
   * # References
   *
   * - Gregory XVA Challenge: `docs/REFERENCES.md#gregory-xva-challenge`
   * - Basel Framework CRE53 (Internal Models Method for counterparty credit risk)
   */
  effective_epe_profile: [number, number][];
  /**
   * Expected Negative Exposure profile: `(time, ENE(t))`.
   *
   * ENE(t) = E[max(-V(t), 0)] — the average negative mark-to-market
   * at each time point (own-default exposure).
   */
  ene_profile: [number, number][];
  /**
   * Expected Positive Exposure profile: `(time, EPE(t))`.
   *
   * EPE(t) = E[max(V(t), 0)] — the average positive mark-to-market
   * at each time point.
   */
  epe_profile: [number, number][];
  /**
   * FVA (Funding Valuation Adjustment): net funding cost/benefit.
   *
   * Positive FVA represents a net funding cost; negative FVA
   * represents a net funding benefit. Captures the cost of
   * funding uncollateralized derivative positions.
   *
   * `None` when FVA is not computed.
   */
  fva?: number | null;
  /**
   * Per-time-bucket terms of the FVA sum, in time order; `contribution`
   * sums to `fva`. `Some` exactly when `fva` is `Some` (bilateral XVA with
   * a funding configuration).
   */
  fva_rows?: FundingXvaRow[] | null;
  /**
   * Maximum expected positive exposure across the profile, in reporting currency.
   */
  max_epe: number;
  /**
   * Policy metadata stamped by the computing layer: numeric mode, active
   * rounding context, any applied FX policy, and the parallel-execution
   * flag.
   */
  meta?: _common.ResultsMeta;
  /**
   * MVA (Margin Valuation Adjustment): funding cost of posted initial margin.
   *
   * Positive MVA represents the lifetime cost of funding the initial
   * margin the desk posts against the netting set. Uses the same sign
   * convention as CVA and FVA.
   *
   * `None` when MVA is not computed — that is, when no
   * [`FundingConfig::im_profile`] was supplied.
   *
   * # References
   *
   * - Green, A. (2015). *XVA*. Wiley. Chapter 10. `docs/REFERENCES.md#green-xva`
   */
  mva?: number | null;
  /**
   * Dated expected IM, average IM and replayable funding intervals when MVA was computed.
   */
  mva_detail?: MvaResult | null;
  /**
   * All-in valuation adjustment: `CVA − DVA + FVA + MVA`.
   *
   * Uncomputed components contribute zero. This is the quantity subtracted
   * from the risk-free value of the netting set.
   *
   * # References
   *
   * - Gregory, J. (2020). *The xVA Challenge*, 4th ed. Wiley. Chapter 14. `docs/REFERENCES.md#gregory-xva-challenge`
   * - Green, A. (2015). *XVA*. Wiley. Chapters 9-10. `docs/REFERENCES.md#green-xva`
   */
  total_xva: number;
}
