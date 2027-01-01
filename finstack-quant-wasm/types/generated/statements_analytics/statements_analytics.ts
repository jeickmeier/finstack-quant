// Generated from the finstack-quant-statements-analytics JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  AblBalanceUpdate,
  AblCollateralCategory,
  AblReserve,
  Adjustment,
  AdjustmentBasketCap,
  AdjustmentCap,
  AdjustmentValue,
  AllNodes,
  AmortizationSpec,
  AmountOrScalar,
  AntiDilutionPolicy,
  AssetDynamics,
  Attributes,
  BalanceSheetArticulation,
  BarrierCrossing,
  BasketSelector,
  Bond,
  BondQuoteInput,
  BootstrapParams,
  BoundKind,
  BoundsParams,
  BreachInclusionReason,
  BreakevenConfig,
  BreakevenMode,
  BreakevenTarget,
  BuiltinCheckSpec,
  BumpConfig,
  BusinessDayConvention,
  CFKind,
  CalibrationParameter,
  CallPut,
  CallPutSchedule,
  CallRateModel,
  CapBaseMode,
  CapFloor,
  CapFloorVolType,
  CapitalFxPolicy,
  CapitalStructureCashflows,
  CapitalStructureCovenantsSpec,
  CapitalStructureSpec,
  CapitalStructureWarning,
  CashFlow,
  CashFlowAccrual,
  CashFlowMeta,
  CashFlowSchedule,
  CashReconciliation,
  CashSettlementMethod,
  CashSweepEvent,
  CashTrapSpec,
  CashTrapTrigger,
  CashflowBreakdown,
  CashflowRepresentation,
  CashflowSpec,
  CellSource,
  CellStatus,
  CheckCategory,
  CheckComparison,
  CheckConfig,
  CheckFinding,
  CheckOutcome,
  CheckReport,
  CheckResult,
  CheckSeverity,
  CheckSuiteSpec,
  CheckSummary,
  ClaimLien,
  ClaimObligor,
  ClaimRecovery,
  ClearingStatus,
  ClosedUnitIntervalF64Wire,
  CollateralAssetClass,
  CollateralEligibility,
  CollateralPool,
  CommitmentFeeBase,
  CommitmentStep,
  ComparisonRounding,
  Compounding,
  ConsequenceApplication,
  ConsequenceApplicationOutcome,
  ConsequenceConflictPolicy,
  ConversionEvent,
  ConversionPolicy,
  ConversionSpec,
  ConvertibleBond,
  ConvertibleSettlement,
  CorporateBorrowingBaseSpec,
  CouponCalculation,
  CouponContribution,
  CouponDeferral,
  CouponType,
  Covenant,
  CovenantBreach,
  CovenantConsequence,
  CovenantForecastConfig,
  CovenantObservationBinding,
  CovenantOutcome,
  CovenantReport,
  CovenantScope,
  CovenantSpec,
  CovenantStatementUnit,
  CovenantType,
  CovenantValue,
  CovenantWaiver,
  CreditSpreadProcessSpec,
  CreditStateVariable,
  CsaSpec,
  CureBasis,
  CureRecord,
  CureRule,
  Currency,
  CurvePctParams,
  CustomCashflowSpec,
  DateWire,
  DatedOpening,
  DayCount,
  DayCountContextState,
  DdtlSpec,
  DebtInstrumentSpec,
  DecimalWire,
  DefaultRateSpec,
  DilutionEvent,
  DistressCashflow,
  DistributionGateSpec,
  DistributionParams,
  DividendAdjustment,
  DownturnLgd,
  DownturnMethod,
  DrawEvent,
  DrawRepayEvent,
  DrawRepaySpec,
  DynamicRecoveryModel,
  DynamicRecoverySpec,
  EcfStepDownSpec,
  EcfSweepSpec,
  EcfSweepTier,
  EcfTerm,
  EligibleCollateralSchedule,
  EndogenousHazardSpec,
  EntityClaim,
  EntityOutcome,
  EntityRecovery,
  EquityBridge,
  EquityComparison,
  EvalWarning,
  FacilitySelection,
  FadeToTargetParams,
  FeeStep,
  FeeTier,
  FinancialModelSpec,
  FinancialStatementInstrument,
  FiscalConfig,
  FixedCouponSpec,
  FixedLegSpec,
  FloatLegSpec,
  FloatingCouponSpec,
  FloatingLegCompounding,
  FloatingRateSpec,
  ForecastBootstrapMode,
  ForecastFadeShape,
  ForecastMode,
  ForecastSpec,
  ForecastStream,
  ForecastTrendMethod,
  FormulaCheckMode,
  FormulaCheckSpec,
  FutureBreach,
  FxConversionRecord,
  GridMode,
  GrowthPctParams,
  HeadroomOverflow,
  Id,
  ImMethodology,
  ImParameters,
  IndeterminatePolicy,
  IndeterminateReason,
  InstrumentPricingOverrides,
  IntegralFeeKind,
  IntercompanyClaim,
  IntercompanyRecovery,
  InterestRateProcessSpec,
  InterestRateSwap,
  IssuePrice,
  IvControls,
  LatticeMethod,
  LcEvent,
  LetterOfCreditSpec,
  LevelPaymentResetPolicy,
  LeverageHazardMap,
  LmmBermudanConfig,
  LmmLoadingProfile,
  LoanCall,
  LoanCallSchedule,
  LoanCallType,
  LoanPricingChange,
  LoanPricingSource,
  MakeWholeSpec,
  MarginStep,
  MarginTenor,
  MarketQuoteOverrides,
  Materiality,
  MaturityConflictRule,
  MaturityConstraints,
  McConfig,
  MeanRevertingParams,
  MertonBarrierType,
  MertonMcCalibrationSpec,
  MertonMcConfig,
  MertonModel,
  MetricPricingOverrides,
  MissingMetric,
  MissingValueCheck,
  ModelConfig,
  Money,
  MonteCarloSamplingMeta,
  NodeSelection,
  NodeSpec,
  NodeType,
  NodeValueType,
  NonFiniteCheck,
  NonFiniteF64Wire,
  NonFiniteSentinel,
  NonNegativeF64Wire,
  NormalizationConfig,
  ObservationCutoff,
  OidEirSpec,
  OidPolicy,
  Opening,
  OptionType,
  OtcMarginSpec,
  OveradvancePolicy,
  OvernightCoupon,
  OvernightCouponConvention,
  OvernightFixing,
  OvernightIndexConstraintApplication,
  OvernightSpreadCompounding,
  OverrideParams,
  PayReceive,
  PaymentClassSpec,
  PaymentPriority,
  Period,
  PeriodCalendar,
  PeriodId,
  PeriodKind,
  PeriodPlan,
  PeriodScope,
  PiecewiseConstantCurve,
  PikElectionSpec,
  PikMode,
  PikSchedule,
  PikToggle,
  PikToggleSpec,
  PoolGranularity,
  PositiveF64Wire,
  PreSweepLeverageSpec,
  PrepaymentApplicationOrder,
  PrepaymentOutcome,
  PrepaymentPrice,
  PrepaymentSpec,
  PriceTrigger,
  PricingGridSpec,
  PricingTier,
  ProceedsEvent,
  ProceedsSource,
  ProceedsSweepRule,
  ProjectedFixing,
  ProtectionWindow,
  RateConflictRule,
  RateOptionType,
  RateSpec,
  RatingLevel,
  RatingScaleEntry,
  RecoveryEntity,
  RecoverySource,
  RecoverySourceKind,
  RecoveryStructure,
  RefinancingGate,
  RefinancingLimit,
  RefinancingOutcome,
  RefinancingSpec,
  RefinancingStatus,
  ReportCureStatus,
  ReserveSpec,
  ReserveTargetSpec,
  ResultCell,
  ResultsMeta,
  RetainedEarningsReconciliation,
  ReturnFloorKind,
  ReturnFloorSpec,
  RevolverLiquiditySpec,
  RevolverTermOutSpec,
  RevolvingCredit,
  RevolvingCreditFees,
  RollupMethod,
  RollupProvenance,
  RoughHestonControls,
  RoundingContext,
  RoundingMode,
  RunProvenance,
  SabrParameterData,
  SabrParameters,
  SamplingEndpointFlag,
  ScalarTimeSeries,
  ScenarioPricingOverrides,
  ScheduleParams,
  ScheduledFee,
  SchemaVersion,
  ScorecardScale,
  ScoringModel,
  ScoringResult,
  ScoringZone,
  SeasonalMode,
  SeasonalParams,
  SeedWire,
  SeriesAuthority,
  SeriesExtrapolation,
  SeriesInterpolation,
  SettledCashHistory,
  SettledCashflow,
  SettlementSource,
  SettlementType,
  ShortRateTreeModel,
  SignConventionCheck,
  SignConventionPolicy,
  SimmCreditClassification,
  SimmCreditSector,
  SpringingCondition,
  StatementEvalStats,
  StatementProceedsSweepSpec,
  StatementResult,
  StepUpCouponSpec,
  StochasticToggle,
  StochasticUtilizationSpec,
  StubKind,
  Swaption,
  SweepConflictRule,
  TailConfidenceF64Wire,
  Tenor,
  TenorUnit,
  TermLoan,
  TermLoanCovenantEvents,
  TermObservation,
  TerminalValueSpec,
  ThetaDayBasis,
  ThresholdDirection,
  ThresholdSchedule,
  ThresholdSource,
  ThresholdTest,
  ThresholdToggle,
  TimeSeriesParams,
  ToggleExerciseModel,
  TreeGridPolicy,
  UnavailableReason,
  UpfrontFee,
  UtilizationProcess,
  ValuationDiscounts,
  VarConfig,
  VarMethod,
  VmParameters,
  VolSurfaceExtrapolation,
  VolatilityModel,
  WaterfallSpec,
  YieldBasis,
  YieldCompounding,
  ZeroCouponSpec,
} from '../_common.js';

/**
 * Type of balance sheet account.
 */
export type AccountType = "asset" | "liability" | "equity";
/**
 * Balance-sheet articulation policy for a corkscrew run.
 *
 * Articulation sums every configured account by type in each period and
 * requires Assets = Liabilities + Equity within the tolerance. It only
 * means something when the accounts make up the whole balance sheet.
 */
export type ArticulationCheck = "auto" | "required" | "skip";
/**
 * Instrument or claim type of a tranche in the debt stack.
 */
export type DebtInstrumentKind =
  | "bond"
  | "convertible_bond"
  | "term_loan"
  | "revolving_credit"
  | "operating_lease"
  | "finance_lease"
  | "preferred_equity"
  | "other_debt_like";
/**
 * Rate structure classification of a debt tranche.
 */
export type DebtRateKind = "fixed" | "floating";
/**
 * CECL calculation methodology.
 *
 * [`CeclMethodology::PdLgdEad`] is the discounted PD-LGD-EAD integration;
 * [`CeclMethodology::Warm`] is the undiscounted weighted-average remaining
 * maturity loss-rate method. (A `Vintage` variant existed through 0.6.x but
 * was removed before it was ever implemented — no cohort data model exists
 * to support it honestly.)
 */
export type CeclMethodology = "pd_lgd_ead" | "warm";
/**
 * How the PD curve reverts from forecast to historical after the R&S period.
 */
export type ReversionMethod =
  | "immediate"
  | {
      linear: {
        /**
         * Positive boundary-hazard lookback in years, ending at forecast
         * close and no longer than the forecast horizon.
         */
        lookback_years: number;
        /**
         * Reversion period in years (e.g., 1.0 = 1-year linear fade).
         */
        reversion_years: number;
        [k: string]: unknown;
      };
    };
/**
 * Opaque company identifier within a peer set.
 */
export type CompanyId = string;
/**
 * Why a [`RelativeValueReport`] has no composite score.
 */
export type CompositeExclusion = "no_dimensions" | "no_usable_dimension" | "incomplete_dimensions" | "non_finite_score";
/**
 * Status of a corkscrew validation run.
 */
export type CorkscrewStatus = "success" | "failed";
/**
 * Ratio measured on the selected borrowing and verified statement period.
 */
export type CreditMeasure =
  | "cash_dscr"
  | "cash_and_pik_dscr"
  | "cash_dscr_with_fees"
  | "interest_coverage"
  | "loan_to_value"
  | "debt_to_enterprise_value";
/**
 * Typed result for one measure and period, retaining reasons for missing or zero debt service.
 */
export type CreditMeasureValue =
  | {
      /**
       * Positive denominator in reporting currency.
       */
      denominator: _common.Money;
      /**
       * Signed numerator in reporting currency.
       */
      numerator: _common.Money;
      /**
       * Unitless ratio, where 1.5 represents 1.5x or 150%.
       */
      ratio: number;
      status: "measured";
    }
  | {
      status: "inapplicable";
    }
  | {
      /**
       * Specific input or exposure admission evidence that is missing.
       */
      reason: string;
      status: "unavailable";
    };
/**
 * Explicit source of normalized annual FCFF for a perpetual-growth terminal.
 */
export type TerminalFcffBasis =
  | {
      /**
       * Signed FCFF per year, measured on a nominal currency basis.
       */
      amount: _common.Money;
      kind: "authored";
    }
  | {
      kind: "trailing_additive";
    };
/**
 * Which constraint a path reaches first.
 */
export type FirstConstraint =
  | {
      status: "none";
    }
  | {
      /**
       * First date without a usable leverage test.
       */
      date: _common.DateWire;
      status: "leverage_unavailable";
    }
  | {
      /**
       * Every constraint reached on that date.
       */
      constraints: DownsideConstraint[];
      /**
       * Earliest date with a constraint.
       */
      date: _common.DateWire;
      status: "reached";
    };
/**
 * Constraint that a downside path can reach.
 */
export type DownsideConstraint = "covenant_breach" | "cash_shortfall" | "maturity_gap";
/**
 * Elected statistical credit model and any matching market-equity observation.
 */
export type CreditScoringModel =
  | {
      /**
       * Date of market capitalization, matching the selected financial close.
       */
      as_of: _common.DateWire;
      /**
       * Dated equity market capitalization in the statement currency.
       */
      market_equity: _common.Money;
      model: "altman_z";
    }
  | {
      model: "altman_z_prime";
    }
  | {
      model: "altman_z_double_prime";
    }
  | {
      model: "altman_em";
    }
  | {
      model: "zmijewski";
    }
  | {
      model: "ohlson_o";
      /**
       * Positive finite divisor of total assets in the size predictor.
       */
      price_level_index: number;
    };
/**
 * DCF input that a sensitivity moves or [`dcf_goal_seek`] solves.
 */
export type DcfDriver = "wacc" | "terminal_growth" | "exit_multiple";
/**
 * Caller-elected policy for finding the root bracket in driver units.
 */
export type GoalSeekSearch =
  | {
      kind: "bracket";
      /**
       * Lower end of the driver range.
       */
      lower: number;
      /**
       * Upper end of the driver range.
       */
      upper: number;
    }
  | {
      /**
       * Initial positive bracket half-width in driver units.
       */
      initial_half_width: number;
      kind: "bounded";
      /**
       * Lowest driver value the solver may evaluate.
       */
      lower: number;
      /**
       * Maximum number of bracket expansions.
       */
      max_expansions: number;
      /**
       * Starting driver value in the admitted domain.
       */
      start: number;
      /**
       * Highest driver value the solver may evaluate.
       */
      upper: number;
    };
/**
 * DCF output matched by [`dcf_goal_seek`].
 */
export type DcfTarget = "enterprise_value" | "equity_value" | "equity_value_per_share";
/**
 * Explicit low and high directions for an enterprise exit multiple.
 */
export type DcfMultipleShocks =
  | {
      /**
       * Difference from baseline to the higher multiple in turns.
       */
      high: _common.DecimalWire;
      kind: "absolute";
      /**
       * Difference from baseline to the lower multiple in turns.
       */
      low: _common.DecimalWire;
    }
  | {
      /**
       * Proportion of baseline added to it.
       */
      high: _common.DecimalWire;
      kind: "relative";
      /**
       * Proportion of baseline subtracted from it.
       */
      low: _common.DecimalWire;
    };
/**
 * An explicitly requested corporate DCF sensitivity endpoint.
 */
export type DcfSensitivityEndpoint =
  | {
      /**
       * Signed difference from baseline enterprise value in the same currency.
       */
      change: _common.Money;
      /**
       * Repriced enterprise value in the baseline model currency.
       */
      enterprise_value: _common.Money;
      /**
       * Requested parameter level, in decimal rates or multiple turns.
       */
      level: number;
      status: "priced";
    }
  | {
      /**
       * Requested parameter level, in decimal rates or multiple turns.
       */
      level: number;
      /**
       * Reason the requested level cannot be valued.
       */
      reason: string;
      status: "unavailable";
    };
/**
 * Terminal dimension selected for fixed-statement DCF sensitivity.
 */
export type DcfTerminalShocks =
  | {
      parameter: "stable_growth";
      shocks: DcfRateShocks;
    }
  | {
      parameter: "exit_multiple";
      shocks: DcfMultipleShocks;
    };
/**
 * Why a configured dimension contributes no signal to the composite score.
 *
 * The conditions are tested in declaration order and the first that holds is
 * reported.
 */
export type DimensionExclusion =
  | "zero_weight"
  | "no_subject_value"
  | "no_peer_values"
  | "no_dispersion"
  | "no_subject_x"
  | "regression_unusable"
  | "no_residual_dispersion";
/**
 * LGD methodology selection.
 *
 * Selects how the base LGD carried on an [`Exposure`] (or a scenario
 * [`MacroScenario::lgd_override`]) is converted into the effective LGD used
 * in the ECL calculation. Each non-default variant requires a companion
 * [`EclConfig`] field; [`EclConfig::validate`] enforces that the field is
 * present for the selected variant and absent otherwise (a "set but unused"
 * knob is rejected symmetrically with a "used but unset" one), so a
 * misconfigured methodology cannot be silently stamped into results.
 *
 * # Variants and formulas
 *
 * - [`LgdType::PointInTime`]: `LGD_eff = base`, where `base` is
 *   [`Exposure::lgd`] or the scenario [`MacroScenario::lgd_override`] when
 *   present. No companion field.
 * - [`LgdType::ThroughTheCycle`]: `LGD_eff = EclConfig::ttc_lgd`, a
 *   cycle-average LGD that pins the effective LGD regardless of `base`.
 *   Because the pin would silently discard a scenario `lgd_override`,
 *   combining `ThroughTheCycle` with any scenario override is a validation
 *   error (see [`crate::analysis::compute_ecl_weighted`]).
 * - [`LgdType::Downturn`]: `LGD_eff = EclConfig::downturn_lgd.adjust(base)`,
 *   applied via [`DownturnLgd::adjust`] on top of `base` (so a scenario
 *   `lgd_override` sets the base and the downturn stress is layered on top
 *   of it):
 *   - Stressed (`DownturnMethod::StressedApproximation`):
 *     `LGD_eff = clamp(base + s·√ρ·Φ⁻¹(q)·√(base·(1−base)), 0, 1)`, core's
 *     documented mean-plus-Bernoulli-stdev approximation (see
 *     `core/src/credit/lgd/downturn.rs` Methodology Note; Frye & Jacobs
 *     (2012) is related literature only, not the formula implemented here).
 *   - Scenario floor (`DownturnMethod::AddOnAndFloor`):
 *     `LGD_eff = clamp(max(base + add_on, floor), 0, 1)`.
 *
 * # References
 *
 * - Basel Framework CRE36.85-36.90 -- downturn LGD requirement and
 *   scenario floors.
 * - Frye, J. & Jacobs, M. (2012). "Credit Loss and Systematic Loss Given
 *   Default." *Journal of Credit Risk*, 8(1), 109-140 (related literature
 *   only; see [`DownturnLgd`] for the exact formula implemented).
 */
export type LgdType = "point_in_time" | "through_the_cycle" | "downturn";
/**
 * IFRS 9 impairment stage for a credit exposure.
 *
 * Under IFRS 9, financial instruments are classified into three stages that
 * determine the ECL measurement horizon:
 *
 * - **Stage 1**: 12-month ECL (no significant increase in credit risk)
 * - **Stage 2**: Lifetime ECL (significant increase in credit risk detected)
 * - **Stage 3**: Lifetime ECL (credit-impaired, objective evidence of default)
 *
 * # References
 *
 * IFRS 9 Financial Instruments, Section 5.5 -- Impairment. `docs/REFERENCES.md#ifrs-9-impairment`
 */
export type Stage = "stage1" | "stage2" | "stage3";
/**
 * Availability of one scenario allowance.
 */
export type EclScenarioMeasurement =
  | {
      status: "zero_weight";
    }
  | {
      /**
       * Complete same-basis allowance from the admitted PD and LGD.
       */
      result: EclResult;
      status: "measured";
      /**
       * Weighted contribution to the total on the same basis.
       */
      weighted_allowance: number;
    }
  | {
      /**
       * Explanation of the required source evidence that is missing.
       */
      reason: string;
      status: "unavailable";
    };
/**
 * Direction of an extreme over a multi-period horizon target.
 */
export type ExtremeKind = "min" | "max";
/**
 * Where a factor's grade comes from.
 */
export type FactorScoring =
  | {
      /**
       * Inclusive `[low, high]` range of each grade. The ranges must follow the
       * scale's order and touch, so that they cover one domain. A value on a
       * shared end gets the better grade, and one outside the domain has none.
       */
      bands: {
        /**
         * @minItems 2
         * @maxItems 2
         */
        [k: string]: [number, number];
      };
      /**
       * Which end of the values is better.
       */
      direction: MetricDirection;
      /**
       * Statement formula, such as `debt / ttm(ebitda)`.
       */
      formula: string;
      kind: "metric";
      /**
       * Units the formula must have in the model.
       */
      unit: _common.NodeValueType;
    }
  | {
      kind: "analyst";
    };
/**
 * Which end of a metric's values is better.
 */
export type MetricDirection = "higher_is_better" | "lower_is_better";
/**
 * The two independently selected plan vintages.
 */
export type ReviewPlanKind = "budget" | "forecast";
/**
 * Editable driver solved by [`goal_seek`].
 */
export type GoalSeekDriver =
  | {
      kind: "cell";
      /**
       * Exact node identifier in the prepared financial statement.
       */
      node: string;
      /**
       * Existing forecast period identifier.
       */
      period: _common.PeriodId;
    }
  | {
      kind: "forecast_path";
      /**
       * Transformation applied to every forecast period's baseline value.
       */
      mode: PathShockMode;
      /**
       * Exact statement node identifier (explicit, forecast, or calculated).
       */
      node: string;
    }
  | {
      /**
       * Curve identifier in the supplied market context (e.g., `"USD-SOFR-3M"`).
       */
      curve_id: string;
      /**
       * Whether the curve is a forward or discount curve.
       */
      curve_kind: RateShockCurveKind;
      kind: "curve_parallel_bp";
    };
/**
 * How a forecast-path shock transforms each forecast period's baseline value.
 */
export type PathShockMode = "absolute" | "additive" | "multiplicative_pct";
/**
 * Interest-rate curve family targeted by a parallel rate shock.
 */
export type RateShockCurveKind = "forward" | "discount";
/**
 * Target metric matched by [`goal_seek`].
 */
export type GoalSeekTarget =
  | {
      kind: "cell";
      /**
       * Exact target node identifier.
       */
      node: string;
      /**
       * Target period identifier.
       */
      period: _common.PeriodId;
    }
  | {
      /**
       * Whether to target the horizon minimum or maximum.
       */
      extreme: ExtremeKind;
      kind: "horizon_extreme";
      /**
       * Exact target node identifier.
       */
      node: string;
      /**
       * Distinct model periods defining the monitoring horizon.
       */
      periods: _common.PeriodId[];
    };
/**
 * Dated credit-impaired measurement for one elected scenario.
 */
export type ImpairedEclOutcome =
  | {
      /**
       * Scenario identity, preserved in caller order.
       */
      id: string;
      /**
       * Exact elected scenario probability.
       */
      weight: _common.DecimalWire;
      /**
       * Sourced result before scenario weighting.
       */
      result: ImpairedEclResult;
      status: "measured";
      /**
       * Nonnegative same-currency contribution at the exact scenario weight.
       */
      weighted_allowance: _common.Money;
    }
  | {
      /**
       * Scenario identity, preserved in caller order.
       */
      id: string;
      /**
       * Exact elected scenario probability.
       */
      weight: _common.DecimalWire;
      /**
       * Explanation of the unavailable scenario.
       */
      reason: string;
      status: "unavailable";
    }
  | {
      /**
       * Scenario identity, preserved in caller order.
       */
      id: string;
      /**
       * Exact elected scenario probability.
       */
      weight: _common.DecimalWire;
      status: "zero_weight";
    };
/**
 * Economic form of the seller consideration at close.
 */
export type LboAcquisition =
  | {
      kind: "cash_free_debt_free";
    }
  | {
      /**
       * Cash contributed to transaction reserves at close.
       */
      closing_reserves: _common.Money;
      kind: "seller_and_refinancing";
      /**
       * Cash required at close to refinance resolved obligations.
       */
      refinancing: _common.Money;
      /**
       * Agreed nonnegative purchase consideration paid to the seller.
       */
      seller_consideration: _common.Money;
    };
/**
 * The check suite a dated LBO runs on its own statement result.
 */
export type LboCheckSuite =
  | {
      kind: "spec";
      /**
       * Built-in and formula checks to resolve and run.
       */
      spec: _common.CheckSuiteSpec;
    }
  | {
      kind: "lbo";
      /**
       * Openings, thresholds and comparison policy of the two suites.
       */
      policies?: LboCheckPolicies;
    };
/**
 * How a matched earnings observation is read.
 */
export type LboEarningsBasis = "as_observed" | "trailing_additive";
/**
 * Convention that determines how `growth_rate` compounds in a lease.
 *
 * - `AnnualEscalator` (default): `growth_rate` is applied once per
 *   **lease-start anniversary**, measured in model periods (every
 *   `slots_per_year()` periods from the segment start; daily and weekly
 *   models are rejected). Matches Argus /
 *   NCREIF annual bumps: rent is flat within a lease year and steps on the
 *   anniversary. The bump counter resets at each rent step.
 * - `PerPeriod`: `growth_rate` is applied every model period. Must be set
 *   explicitly; omitted / defaulted values are never per-period.
 */
export type LeaseGrowthConvention = "per_period" | "annual_escalator";
/**
 * Basis for management fee calculation.
 */
export type ManagementFeeBase = "egi" | "effective_rent";
/**
 * Identifies which metric to extract from CompanyMetrics.
 */
export type MetricExtractor =
  | {
      named: string;
    }
  | {
      multiple: Multiple;
    }
  | {
      custom: string;
    };
/**
 * Valuation multiple.
 *
 * Enterprise value multiples use EV as the numerator. Equity multiples
 * use market capitalization or share price. Credit multiples use spread
 * or yield as the numerator and a fundamental metric as denominator.
 */
export type Multiple =
  | "ev_ebitda"
  | "ev_revenue"
  | "ev_ebit"
  | "ev_fcf"
  | "pe"
  | "pb"
  | "ptbv"
  | "p_fcf"
  | "dividend_yield"
  | "spread_per_turn"
  | "yield_per_coverage";
/**
 * Outcome of the minimum-grade check.
 */
export type MinimumCheck = "passed" | "failed" | "incomplete";
/**
 * Target varied by one [`ParameterSpec`] in sensitivity analysis.
 */
export type SensitivityTarget =
  | {
      kind: "cell";
      /**
       * Exact statement node identifier.
       */
      node_id: string;
      /**
       * Forecast period identifier to override.
       */
      period_id: _common.PeriodId;
    }
  | {
      kind: "forecast_path";
      /**
       * How each perturbation transforms the baseline forecast path.
       */
      mode: PathShockMode;
      /**
       * Exact statement node identifier.
       */
      node_id: string;
    }
  | {
      /**
       * Curve identifier in the supplied market context (e.g., `"USD-SOFR-3M"`).
       */
      curve_id: string;
      /**
       * Whether the curve is a forward or discount curve.
       */
      curve_kind: RateShockCurveKind;
      kind: "curve_parallel_bp";
    };
/**
 * Time basis for computing a valuation multiple.
 */
export type PeriodBasis =
  | "ltm"
  | "ntm"
  | {
      custom: string;
    };
/**
 * Valuation input defining reorganization enterprise value for one recovery case.
 */
export type ValuationInput =
  | {
      /**
       * Reorganization enterprise value (before restructuring fees and cash).
       */
      amount: _common.Money;
      kind: "enterprise_value";
    }
  | {
      kind: "ebitda_multiple";
      /**
       * Non-negative finite EV / LTM EBITDA multiple (`5.0` means 5.0x).
       */
      multiple: number;
    }
  | {
      /**
       * Value of what each entity itself owns, by entity id, before fees and
       * cash. Leave out its collateral pools, shares in other entities and
       * intercompany loans. Every entity needs a value, zero included.
       */
      entities: {
        [k: string]: _common.Money;
      };
      kind: "group_values";
      /**
       * Realizable value of each collateral pool, by pool id.
       */
      pools?: {
        [k: string]: _common.Money;
      };
    };
/**
 * How undrawn revolving-credit availability is treated in default claim sizing.
 */
export type RevolverDefaultDrawPolicy = "drawn_only" | "full_draw_cash_retained" | "full_draw_cash_burned";
/**
 * Rich/cheap sign convention for a scoring dimension's Y metric.
 *
 * Determines how a higher-than-peers Y value maps onto the composite
 * score (positive = cheap). Spread- and yield-like metrics are cheap
 * when high ([`HigherIsCheap`](Self::HigherIsCheap)); valuation
 * multiples (P/E, EV/EBITDA) are rich when high
 * ([`HigherIsRich`](Self::HigherIsRich)).
 *
 * The direction is applied consistently to both the regression-residual
 * path and the univariate z-score path. The default,
 * `HigherIsCheap`, matches the historical regression-path convention
 * (positive residual = actual spread above fitted fair spread = cheap).
 */
export type ScoreDirection = "higher_is_cheap" | "higher_is_rich";
/**
 * How group results give the grade.
 */
export type ScorecardAggregation =
  | {
      kind: "weighted";
      /**
       * Weight of every group, not negative, with one above zero. Zero turns the
       * group off.
       */
      weights: {
        [k: string]: number;
      };
    }
  | {
      /**
       * Group whose grade picks the column.
       */
      columns: string;
      /**
       * Grade by row and then column. Every pair needs one.
       */
      grades: {
        [k: string]: {
          [k: string]: string;
        };
      };
      kind: "matrix";
      /**
       * Group whose grade picks the row.
       */
      rows: string;
    };
/**
 * Whether a scorecard gave a grade.
 */
export type ScorecardStatus = "complete" | "partial" | "incomplete";
/**
 * Sensitivity analysis mode.
 */
export type SensitivityMode = "diagonal" | "full_grid" | "tornado";
/**
 * Reason for stage assignment (audit trail).
 *
 * Each variant captures the specific values that triggered the classification,
 * enabling regulatory reporting and model governance review.
 */
export type StagingTrigger =
  | {
      dpd_stage3: {
        /**
         * Actual days past due.
         */
        dpd: number;
        /**
         * Configured threshold.
         */
        threshold: number;
      };
    }
  | {
      stage3_qualitative: {
        /**
         * Name of the default-evidence flag (e.g. `bankruptcy`,
         * `distressed_modification`, `cross_default`, or a user
         * supplied key from `other_default_evidence`).
         */
        flag: string;
      };
    }
  | {
      pd_delta_absolute: {
        /**
         * Actual PD delta (current minus origination).
         */
        delta: number;
        /**
         * Configured threshold.
         */
        threshold: number;
      };
    }
  | {
      pd_delta_relative: {
        /**
         * Actual ratio (current PD / origination PD).
         */
        ratio: number;
        /**
         * Configured threshold.
         */
        threshold: number;
      };
    }
  | {
      rating_downgrade: {
        /**
         * Actual downgrade notches.
         */
        notches: number;
        /**
         * Configured threshold.
         */
        threshold: number;
      };
    }
  | {
      dpd_stage2: {
        /**
         * Actual days past due.
         */
        dpd: number;
        /**
         * Configured threshold.
         */
        threshold: number;
      };
    }
  | {
      qualitative: {
        /**
         * Name of the active flag.
         */
        flag: string;
      };
    }
  | "no_trigger";
/**
 * Follow-up category, from most to least urgent.
 */
export type WatchStatus = "breach" | "unresolved" | "low_headroom" | "stale_filing" | "flagged" | "clear";

/**
 * A grade entered by an analyst.
 */
export interface AnalystScore {
  /**
   * Grade on the scale of the factor's group.
   */
  rating: string;
  /**
   * Why, never blank.
   */
  rationale: string;
}
/**
 * Bridge chart for a single target metric and period.
 */
export interface BridgeChart {
  /**
   * Baseline scenario label.
   */
  baseline_label: string;
  /**
   * Baseline value of the target metric.
   */
  baseline_value: number;
  /**
   * Comparison scenario label.
   */
  comparison_label: string;
  /**
   * Comparison value of the target metric.
   */
  comparison_value: number;
  /**
   * Period identifier.
   */
  period: _common.PeriodId;
  /**
   * Ordered list of driver contributions.
   */
  steps: BridgeStep[];
  /**
   * Target metric identifier (e.g. `"ebitda"`).
   */
  target_metric: string;
  /**
   * Residual not explained by the driver deltas:
   * `(comparison_value - baseline_value) - Σ steps.contribution`.
   *
   * Driver contributions are raw deltas in *driver* units, not
   * sensitivities of the target metric, so they generally do not sum
   * to the target variance; this term makes the gap explicit instead
   * of leaving the bridge silently unbalanced.
   */
  unexplained?: number;
  [k: string]: unknown;
}
/**
 * Single driver contribution entry in a bridge chart.
 */
export interface BridgeStep {
  /**
   * Contribution of this driver to the total variance, in the same units
   * as the target metric.
   */
  contribution: number;
  /**
   * Driver node identifier (e.g. `"revenue"`).
   */
  driver: string;
  [k: string]: unknown;
}
/**
 * Off-instrument debt-like, lease, or preferred claim sourced from statement
 * nodes and included alongside modeled debt instruments in
 * [`capital_structure_summary`].
 */
export interface CapitalStructureAdjustment {
  /**
   * Statement node holding the claim's period-end balance.
   */
  balance_node: string;
  /**
   * Unique identifier for this claim in the capital structure table.
   */
  id: string;
  /**
   * Optional statement node holding single-period interest, lease-interest,
   * or preferred-dividend expense (summed over the LTM window). When `None`,
   * the claim contributes zero interest to coverage ratios.
   */
  interest_node?: string | null;
  /**
   * Claim classification (`operating_lease`, `finance_lease`,
   * `preferred_equity`, or `other_debt_like`).
   */
  kind: DebtInstrumentKind;
  /**
   * Optional final contractual maturity date (`None` for perpetual preferred
   * or unscheduled obligations).
   */
  maturity?: _common.DateWire | null;
  /**
   * Optional payment-class label.
   */
  payment_class?: string | null;
  /**
   * Seniority rank (`0` is most senior).
   */
  rank: number;
  /**
   * Optional interest-rate classification (`fixed` or `floating`).
   */
  rate_kind?: DebtRateKind | null;
}
/**
 * Debt stack by seniority at one period: leverage and coverage through each payment class, and the maturity wall.
 */
export interface CapitalStructureSummary {
  /**
   * Reporting period.
   */
  as_of: _common.PeriodId;
  /**
   * Cash balance at the reporting period; `None` without a `cash_node`.
   */
  cash?: _common.Money | null;
  /**
   * Reporting currency every consolidated figure is expressed in.
   */
  currency: _common.Currency;
  /**
   * `(LTM EBITDA - LTM CapEx)` over LTM cash interest of every tranche, in
   * turns; `None` without `capex_node`, when the LTM window is short, or
   * when cash interest is unavailable or not positive.
   */
  ebitda_less_capex_coverage?: number | null;
  /**
   * Audited FX conversions from `cs_cashflows.fx_conversions` applied at the
   * reporting period to convert foreign-currency tranches or hedges into
   * `currency`. Empty for single-currency stacks.
   */
  fx_conversions?: _common.FxConversionRecord[];
  /**
   * EBITDA summed over the LTM window; `None` when the window is short. It
   * is reported when zero or negative, though the ratios are then `None`.
   */
  ltm_ebitda?: _common.Money | null;
  /**
   * Periods of the window that are in the model and hold an EBITDA value.
   */
  ltm_periods_found: number;
  /**
   * Periods a full LTM window holds: 4 for quarters, 12 for months, and for a
   * daily model the model's days in the trailing twelve months plus any
   * calendar days of that year before the model's first day.
   */
  ltm_periods_required: number;
  /**
   * Non-zero balances by calendar year of final contractual maturity,
   * ascending. Uses the balance at the reporting period and ignores any
   * scheduled amortization after it; omits perpetual/undated claims.
   */
  maturity_wall: MaturityWallBucket[];
  /**
   * Scheduled principal (amortization plus bullet maturities) falling due
   * within 12 calendar months of the reporting period close (including any
   * past-due balances).
   */
  near_term_maturities_12m: _common.Money;
  /**
   * Scheduled principal (amortization plus bullet maturities) falling due
   * within 24 calendar months of the reporting period close (including any
   * past-due balances).
   */
  near_term_maturities_24m: _common.Money;
  /**
   * `total_debt` less `cash`; `None` without a `cash_node`. Negative when
   * cash exceeds debt.
   */
  net_debt?: _common.Money | null;
  /**
   * `net_debt` over LTM EBITDA, in turns; `None` without a `cash_node` or
   * when LTM EBITDA is partial or not positive. Negative when cash exceeds
   * debt.
   */
  net_leverage?: number | null;
  /**
   * Fixed vs. floating debt composition and active interest-rate hedge
   * coverage at the reporting period close.
   */
  rate_mix: DebtRateMix;
  /**
   * Amortization-aware principal maturity wall combining future model
   * `scheduled_principal_due` payments with unamortized bullet residuals at
   * final contractual maturity, grouped by calendar year ascending.
   */
  scheduled_maturity_wall?: MaturityWallBucket[];
  /**
   * LTM EBITDA over the LTM cash interest (excluding PIK) of every tranche,
   * in turns; `None` when LTM EBITDA is partial or not positive, or cash
   * interest is unavailable or not positive.
   */
  total_cash_coverage?: number | null;
  /**
   * Sum of revolving-credit commitments at the reporting period (zero when
   * no revolver commitments are present).
   */
  total_commitment: _common.Money;
  /**
   * LTM EBITDA over the LTM total (cash plus PIK) interest of every tranche,
   * in turns; `None` when LTM EBITDA is partial or not positive, or that
   * interest is unavailable or not positive.
   */
  total_coverage?: number | null;
  /**
   * Sum of reporting-currency tranche balances at the reporting period.
   */
  total_debt: _common.Money;
  /**
   * `total_debt` over LTM EBITDA, in turns; `None` when LTM EBITDA is
   * partial or not positive.
   */
  total_leverage?: number | null;
  /**
   * `cash + total_undrawn_capacity` at the reporting period; `None` without
   * a `cash_node`.
   */
  total_liquidity?: _common.Money | null;
  /**
   * Sum of revolving-credit undrawn availability at the reporting period
   * (zero when no revolver availability is present).
   */
  total_undrawn_capacity: _common.Money;
  /**
   * Tranches by rank, then model declaration order (with `other_claims`
   * appended after instruments of the same rank).
   */
  tranches: CapitalStructureTranche[];
  /**
   * Balance-weighted average effective annual cost of debt across
   * positive-balance tranches (decimal); `None` when any positive-balance
   * tranche lacks an LTM effective rate or total debt is not positive.
   */
  weighted_average_cost_of_debt?: number | null;
  /**
   * Balance-weighted average remaining maturity in years (`ACT/365.25`)
   * across positive-balance tranches with a contractual maturity date; `None`
   * when no dated positive-balance debt exists.
   */
  weighted_average_maturity_years?: number | null;
}
/**
 * Outstanding or scheduled principal falling due in one calendar year.
 */
export interface MaturityWallBucket {
  /**
   * Reporting-currency principal amount falling due in `year`.
   */
  amount: _common.Money;
  /**
   * `amount` over total debt as a decimal; `None` when total debt is not
   * positive.
   */
  share_of_debt?: number | null;
  /**
   * Calendar year of the principal due in this bucket.
   */
  year: number;
}
/**
 * Fixed, floating, and interest-rate-hedged composition of the debt stack.
 */
export interface DebtRateMix {
  /**
   * `(fixed_debt + min(floating_debt, hedged_notional)) / total_debt` as a
   * decimal in `[0, 1]`; `None` when `total_debt` is not positive.
   */
  fixed_and_hedged_share?: number | null;
  /**
   * Total reporting-currency balance of fixed-rate debt tranches.
   */
  fixed_debt: _common.Money;
  /**
   * Total reporting-currency balance of floating-rate debt tranches.
   */
  floating_debt: _common.Money;
  /**
   * Active pay-fixed swap and interest-rate cap notional in the reporting
   * currency as of the reporting period close.
   */
  hedged_notional: _common.Money;
}
/**
 * One debt instrument or debt-like claim's row in a [`CapitalStructureSummary`].
 *
 * Tranches in one payment class are pari passu, so the figures "through this
 * class" are the same on every tranche of the class: they count the whole
 * class and every class senior to it.
 */
export interface CapitalStructureTranche {
  /**
   * Debt balance at the end of the reporting period in the summary's
   * reporting currency (`summary.currency`).
   */
  balance: _common.Money;
  /**
   * LTM EBITDA over the LTM cash interest (excluding PIK) of this class and
   * every class senior to it, in turns; `None` when LTM EBITDA is partial or
   * not positive, or cumulative cash interest is unavailable or not positive.
   */
  cash_interest_coverage?: number | null;
  /**
   * Revolving-credit total commitment at the reporting period in the
   * reporting currency (`None` for non-revolvers or when unpopulated).
   */
  commitment?: _common.Money | null;
  /**
   * Total reporting-currency balance of this payment class and every class
   * senior to it.
   */
  cumulative_debt: _common.Money;
  /**
   * Realized annual effective cost of debt (`ltm_interest / balance`) as a
   * decimal (`0.065` means 6.5%); `None` when `ltm_interest` is unavailable
   * or `balance` is not positive.
   */
  effective_rate?: number | null;
  /**
   * Instrument or claim identifier in the capital structure.
   */
  id: string;
  /**
   * LTM EBITDA over the LTM total (cash plus PIK) interest of this class and
   * every class senior to it, in turns; `None` when LTM EBITDA is partial or
   * not positive, or that interest is unavailable or not positive.
   */
  interest_coverage?: number | null;
  /**
   * Instrument or claim type.
   */
  kind: DebtInstrumentKind;
  /**
   * Revolving-credit letters of credit outstanding at the reporting period
   * in the reporting currency (`None` for non-revolvers or when unpopulated).
   */
  lc_outstanding?: _common.Money | null;
  /**
   * `cumulative_debt` over LTM EBITDA, in turns (`3.5` means 3.5x); `None`
   * when LTM EBITDA is partial or not positive.
   */
  leverage?: number | null;
  /**
   * This tranche's cash interest expense summed over the LTM window in the
   * reporting currency; `None` when `ltm_interest` is unavailable.
   */
  ltm_cash_interest?: _common.Money | null;
  /**
   * This tranche's cash plus PIK interest expense summed over the LTM window
   * in the reporting currency; `None` when the window is short or the
   * instrument has no cashflows in one of its periods.
   */
  ltm_interest?: _common.Money | null;
  /**
   * This tranche's PIK interest expense summed over the LTM window in the
   * reporting currency; `None` when `ltm_interest` is unavailable.
   */
  ltm_pik_interest?: _common.Money | null;
  /**
   * Final contractual maturity of the instrument (`None` for perpetual
   * preferred equity or unscheduled claims).
   */
  maturity?: _common.DateWire | null;
  /**
   * Debt balance at the end of the reporting period in the tranche's native
   * currency. For a revolver this is the drawn balance, not the commitment.
   */
  native_balance: _common.Money;
  /**
   * `(cumulative_debt - cash)` over LTM EBITDA, in turns; `None` without a
   * `cash_node` or when LTM EBITDA is partial or not positive.
   */
  net_leverage?: number | null;
  /**
   * Identifier of the payment class; `None` when the waterfall declares no
   * payment classes.
   */
  payment_class?: string | null;
  /**
   * Seniority rank of the payment class; `0` is most senior. Every tranche
   * has rank `0` when the waterfall declares no payment classes.
   */
  rank: number;
  /**
   * Fixed vs. floating coupon classification of the tranche.
   */
  rate_kind?: DebtRateKind | null;
  /**
   * `balance` over total debt as a decimal (`0.25` means 25%); `None` when
   * total debt is not positive.
   */
  share_of_debt?: number | null;
  /**
   * Revolving-credit undrawn cash availability at the reporting period in
   * the reporting currency (`None` for non-revolvers or when unpopulated).
   */
  undrawn_capacity?: _common.Money | null;
  /**
   * Revolving-credit utilization `(balance + lc_outstanding) / commitment`
   * as a decimal (`0.40` means 40%); `None` when `commitment` is absent or
   * not positive.
   */
  utilization?: number | null;
}
/**
 * Reporting period and statement nodes for a capital structure summary.
 */
export interface CapitalStructureSummaryConfig {
  /**
   * Optional statement node holding single-period capital expenditures
   * (positive cash outflow) for `(LTM EBITDA - LTM CapEx) / LTM Cash Interest`.
   */
  capex_node?: string | null;
  /**
   * Statement node holding the cash balance at the end of each period.
   * Omitted, the summary has no cash, net debt, net leverage, or total liquidity.
   */
  cash_node?: string | null;
  /**
   * Statement node holding EBITDA for each single period (not already
   * trailing). Never inferred from a conventional name.
   */
  ebitda_node: string;
  /**
   * Optional debt-like, lease, or preferred claims read from statement nodes
   * and merged into the ordered debt stack by `rank`.
   */
  other_claims?: CapitalStructureAdjustment[];
  /**
   * Reporting period: balances are read at it and the LTM window ends at it.
   */
  period: _common.PeriodId;
  /**
   * Optional reporting currency for consolidating multi-currency tranches
   * using the evaluated run's `cs_cashflows.fx_conversions`. Defaults to
   * `cs_cashflows.reporting_currency` when set, or the single shared tranche
   * currency when all tranches match.
   */
  reporting_currency?: _common.Currency | null;
}
/**
 * Configuration for CECL (US GAAP ASC 326) calculation.
 */
export interface CeclConfig {
  /**
   * Time bucket width in years (same as IFRS 9).
   * Must be finite and at least 0.0001 years (at most one million buckets
   * for the maximum supported 100-year maturity).
   */
  bucket_width_years: number;
  /**
   * Whether expected losses are discounted at the exposure EIR.
   */
  discount_expected_losses: boolean;
  /**
   * Reasonable and supportable (R&S) forecast period in years.
   * Beyond this horizon, PD reverts to historical average.
   * Typical range: 1-3 years.
   */
  forecast_horizon_years: number;
  /**
   * Historical long-run annual PD used after the R&S period.
   */
  historical_annual_pd: number;
  /**
   * DPD threshold at or above which an exposure is treated as
   * credit-impaired under CECL.
   */
  impaired_dpd_threshold: number;
  /**
   * Whether objective qualitative default evidence triggers the
   * credit-impaired CECL shortcut.
   */
  impaired_qualitative_triggers_enabled: boolean;
  /**
   * Expected time to recovery / resolution for credit-impaired exposures,
   * in years. Impaired allowance is current EAD less expected recovery
   * `(1 - LGD) * EAD`, discounted to this horizon when discounting is enabled.
   */
  impaired_time_to_recovery_years: number;
  /**
   * CECL methodology selection.
   */
  methodology: CeclMethodology;
  /**
   * Reversion method: how PD transitions from R&S to historical.
   */
  reversion_method: ReversionMethod;
  /**
   * Average annual net charge-off rate (decimal) for the WARM method.
   * Required when `methodology == CeclMethodology::Warm`; rejected otherwise.
   */
  warm_annual_loss_rate?: number | null;
}
/**
 * CECL result for a single exposure.
 */
export interface CeclResult {
  /**
   * Total lifetime ECL.
   */
  ecl: number;
  /**
   * Exposure identifier.
   */
  exposure_id: string;
  /**
   * ECL horizon in years (always remaining maturity).
   */
  horizon: number;
  /**
   * Methodology used.
   */
  methodology: CeclMethodology;
  [k: string]: unknown;
}
/**
 * Metrics for a single company in a peer set.
 *
 * All monetary values should be in the same currency before constructing
 * a `PeerSet`. Currency normalization is the caller's responsibility.
 * Ratios are plain scalars (e.g., `6.5` means 6.5x leverage).
 *
 * The serde document rejects unknown keys: a metric outside the named fields
 * belongs in `custom`, so a misspelt named metric is an error rather than a
 * silently missing value.
 */
export interface CompanyMetrics {
  /**
   * Optional instrument-level attributes (sector, geography, rating).
   * Used by `PeerFilter` for inclusion/exclusion decisions.
   */
  attributes?: _common.Attributes;
  /**
   * Book value of equity.
   */
  book_value?: number | null;
  /**
   * Arbitrary additional metrics keyed by name.
   * Used for custom multiples or regression factors.
   */
  custom?: {
    [k: string]: number;
  };
  /**
   * Dividends per share (annualized).
   */
  dividends_per_share?: number | null;
  /**
   * EBIT.
   */
  ebit?: number | null;
  /**
   * EBITDA (period basis determined by the PeerSet context).
   */
  ebitda?: number | null;
  /**
   * EBITDA margin (decimal, e.g., 0.25 = 25%).
   */
  ebitda_margin?: number | null;
  /**
   * Enterprise value.
   */
  enterprise_value?: number | null;
  /**
   * Company identifier.
   */
  id: CompanyId;
  /**
   * EBITDA / Interest Expense.
   */
  interest_coverage?: number | null;
  /**
   * Total debt / EBITDA.
   */
  leverage?: number | null;
  /**
   * Levered free cash flow.
   */
  lfcf?: number | null;
  /**
   * Equity market capitalization.
   */
  market_cap?: number | null;
  /**
   * Net income / earnings.
   */
  net_income?: number | null;
  /**
   * Option-adjusted spread in basis points.
   */
  oas_bp?: number | null;
  /**
   * Revenue.
   */
  revenue?: number | null;
  /**
   * Revenue growth rate (decimal, e.g., 0.05 = 5%).
   */
  revenue_growth?: number | null;
  /**
   * Share price.
   */
  share_price?: number | null;
  /**
   * Tangible book value.
   */
  tangible_book_value?: number | null;
  /**
   * Unlevered free cash flow.
   */
  ufcf?: number | null;
  /**
   * Yield to worst or yield to maturity in percent (`5.0` means 5%).
   */
  yield_pct?: number | null;
}
/**
 * Configuration for a single corkscrew account.
 */
export interface CorkscrewAccount {
  /**
   * Account type (asset, liability, equity)
   */
  account_type: AccountType;
  /**
   * Optional node supplying each period's opening balance. When set,
   * every period is validated, the first included, and a period without
   * a value is an error. When unset, the opening balance is the previous
   * period's closing balance and the first period is not validated.
   */
  beginning_balance_node?: string | null;
  /**
   * Node IDs representing increases (or signed net changes) to the balance.
   *
   * Each change node is **added** to the prior (or beginning) balance.
   * Prefer [`Self::decreases`] for positive outflows so roll-forward
   * decrease nodes do not need to be negated.
   */
  changes?: string[];
  /**
   * Node IDs representing positive decreases (repayments, outflows,
   * disposals) subtracted from the balance.
   *
   * Identity: `expected = prev + Σ changes − Σ decreases`, or
   * `beginning + Σ changes − Σ decreases` when
   * [`Self::beginning_balance_node`] is set. Empty by default so existing
   * configs that store reductions as negative `changes` still parse.
   */
  decreases?: string[];
  /**
   * Node ID for the balance account
   */
  node_id: string;
}
/**
 * Configuration for corkscrew analysis.
 */
export interface CorkscrewConfig {
  /**
   * List of balance sheet accounts to validate
   */
  accounts?: CorkscrewAccount[];
  /**
   * Whether to check balance-sheet articulation over the configured
   * accounts (default: [`ArticulationCheck::Auto`]).
   */
  articulation?: ArticulationCheck;
  /**
   * Whether to fail on inconsistencies (default: false)
   */
  fail_on_error?: boolean;
  /**
   * Tolerance for rounding differences (default: 0.01)
   */
  tolerance?: number;
}
/**
 * Report produced by `CorkscrewExtension::execute`.
 */
export interface CorkscrewReport {
  /**
   * Structured output (e.g. per-account validations as JSON)
   */
  data?: {
    [k: string]: unknown;
  };
  /**
   * Errors (fatal in strict mode, otherwise reported)
   */
  errors?: string[];
  /**
   * Human-readable summary
   */
  message: string;
  /**
   * Overall execution status
   */
  status: CorkscrewStatus;
  /**
   * Warnings (non-fatal)
   */
  warnings?: string[];
  [k: string]: unknown;
}
/**
 * Unified analysis result combining statement, equity, and credit perspectives.
 */
export interface CorporateAnalysis {
  /**
   * Verified credit reports in requested borrowing order.
   */
  credit: {
    [k: string]: CreditContextReport;
  };
  /**
   * Equity valuation when requested.
   */
  equity?: CorporateValuationResult | null;
  /**
   * Statement evaluation used by every reported result.
   */
  statement: _common.StatementResult;
  [k: string]: unknown;
}
/**
 * Dated credit measurements and coverage for an identified borrowing.
 */
export interface CreditContextReport {
  /**
   * Borrowing whose obligations and balance were measured.
   */
  borrowing_id: string;
  /**
   * Coverage counts and minima in requested measure order.
   */
  coverage: CreditMeasureCoverage[];
  /**
   * Same currency for all reported monetary operands.
   */
  currency: _common.Currency;
  /**
   * All elected period and measure pairs, including unavailable rows.
   */
  rows: CreditMeasureRow[];
  /**
   * Verified statement run that produced both cash flows and period metadata.
   */
  run: _common.RunProvenance;
}
/**
 * Coverage summary for one elected measure.
 */
export interface CreditMeasureCoverage {
  /**
   * Minimum of the eligible path, present only when every applicable period is measured.
   */
  full_path_minimum?: number | null;
  /**
   * Number of verified periods where the measure had zero debt service.
   */
  inapplicable: number;
  /**
   * Elected measure summarized.
   */
  measure: CreditMeasure;
  /**
   * Number of measured periods.
   */
  measured: number;
  /**
   * Minimum among the available observed periods.
   */
  observed_minimum?: number | null;
  /**
   * Number of requested periods where applicable coverage could not be verified.
   */
  unavailable: number;
}
/**
 * Per-period calculation evidence for one of the elected credit measures.
 */
export interface CreditMeasureRow {
  /**
   * Contractual reporting date that closes the period.
   */
  date: _common.DateWire;
  /**
   * Elected measure for this row.
   */
  measure: CreditMeasure;
  /**
   * Elected reporting period.
   */
  period: _common.PeriodId;
  /**
   * Source valuation identifier for a collateral or enterprise denominator.
   */
  reference_source_id?: string | null;
  /**
   * Ratio, absence or explicit inapplicability.
   */
  value: CreditMeasureValue;
}
/**
 * Corporate valuation result containing DCF outputs.
 *
 * Monetary outputs are returned in the model currency inferred from
 * `FinancialModelSpec::meta["currency"]`. Ratios such as
 * `equity_value_per_share` are plain scalars.
 */
export interface CorporateValuationResult {
  /**
   * Diluted share count (if shares_outstanding was provided)
   */
  diluted_shares?: number | null;
  /**
   * Enterprise value (PV of all cash flows + terminal value)
   */
  enterprise_value: _common.Money;
  /**
   * Gross debt, cash, preferred equity, minority interest, non-operating
   * assets and named adjustments, in model currency.
   * An authored flat net debt amount is recorded as debt with zero cash.
   */
  equity_bridge?: _common.EquityBridge | null;
  /**
   * Equity value (EV - Net Debt, after discounts)
   */
  equity_value: _common.Money;
  /**
   * Equity value per diluted share (if shares_outstanding was provided)
   */
  equity_value_per_share?: number | null;
  /**
   * Terminal value over the trailing-year metric of
   * [`DcfOptions::exit_multiple_metric_node`] ending at the last forecast
   * boundary: the exit multiple the terminal value implies, whatever the
   * terminal method. `None` when no metric node was elected.
   */
  implied_exit_multiple?: number | null;
  /**
   * Interest-bearing debt less cash in model currency.
   */
  net_debt: _common.Money;
  /**
   * Net non-debt claims to deduct from enterprise value in model currency.
   * A negative balance increases common equity.
   */
  other_equity_claims: _common.Money;
  /**
   * One row per explicit forecast period that was discounted, in date
   * order: the free cash flow, its discounting tenor and factor, and its
   * present value.
   *
   * The `present_value` column sums to [`pv_explicit`](Self::pv_explicit),
   * and that sum plus [`terminal_value_pv`](Self::terminal_value_pv) is
   * [`enterprise_value`](Self::enterprise_value). Rows carry unrounded
   * `f64` amounts while the `Money` totals are rounded to the currency's
   * minor unit, so the reconciliation holds to within one minor unit.
   * Empty only for a result deserialized from JSON written before this
   * field existed.
   */
  periods?: DcfPeriodRow[];
  /**
   * Present value of the explicit forecast flows: the sum of
   * `periods[i].present_value`.
   *
   * `None` only for a result deserialized from JSON written before this
   * field existed.
   */
  pv_explicit?: _common.Money | null;
  /**
   * Discounting tenor of the terminal value in years (ACT/365.25 from the
   * valuation date to the last explicit flow date).
   *
   * An exit-multiple terminal value always uses the full tenor; a
   * growth-perpetuity terminal value uses the mid-year-adjusted tenor when
   * `DcfOptions::mid_year_convention` is set. `None` only for a result
   * deserialized from JSON written before this field existed.
   */
  terminal_discount_years?: number | null;
  /**
   * Terminal value at the horizon date, before discounting to the
   * valuation date.
   *
   * `terminal_value / (1 + wacc)^terminal_discount_years` is
   * [`terminal_value_pv`](Self::terminal_value_pv). `None` only for a
   * result deserialized from JSON written before this field existed.
   */
  terminal_value?: _common.Money | null;
  /**
   * Terminal value (present value)
   */
  terminal_value_pv: _common.Money;
  /**
   * Total valuation discount (DLOM, DLOC, other) deducted after the
   * EV-to-equity bridge; zero when `DcfOptions::valuation_discounts` is unset.
   *
   * `enterprise_value - net_debt - other_equity_claims - valuation_discount` equals
   * `equity_value`, so a bridge built from these three steps reconciles to
   * the reported equity value.
   */
  valuation_discount: _common.Money;
  /**
   * Discount rate (WACC) applied to every explicit flow and to the
   * terminal value, as an annually compounded decimal (`0.10` = 10%).
   *
   * `None` only for a result deserialized from JSON written before this
   * field existed.
   */
  wacc?: number | null;
  [k: string]: unknown;
}
/**
 * One explicit forecast period of a DCF: the flow and how it was discounted.
 *
 * Amounts are unrounded `f64` values in the model currency of the owning
 * [`CorporateValuationResult`].
 */
export interface DcfPeriodRow {
  /**
   * Date the flow is discounted from: the last day of the period.
   */
  date: _common.DateWire;
  /**
   * Discount factor `(1 + wacc)^-discount_years` (unitless).
   */
  discount_factor: number;
  /**
   * Discounting tenor in years: ACT/365.25 from the valuation date to
   * `date`, less half the average flow spacing (floored at zero) under the
   * mid-year convention.
   */
  discount_years: number;
  /**
   * Unlevered free cash flow of the period, in the model currency.
   */
  free_cash_flow: number;
  /**
   * Statement period the flow was read from.
   */
  period_id: _common.PeriodId;
  /**
   * Present value `free_cash_flow / (1 + wacc)^discount_years`, in the
   * model currency.
   */
  present_value: number;
}
/**
 * Optional dated DCF, borrowing-scoped credit requests, and financial checks for one statement run.
 */
export interface CorporateAnalysisOptions {
  /**
   * Checks used by the statement evaluator. DCF, credit, and capital-structure
   * evaluation require a suite including the built-in non-finite check.
   */
  check_suite?: _common.CheckSuiteSpec | null;
  /**
   * Explicit borrowing-scoped credit requests. Empty omits credit analysis.
   */
  credit?: CorporateCreditRequest[];
  /**
   * Optional explicit cut for statement and credit analysis. If a DCF is also
   * supplied, this cut must equal the DCF request's cut.
   */
  cut?: StatementValuationCut | null;
  /**
   * Optional dated equity valuation request. Its cut applies to the entire run.
   */
  dcf?: CorporateDcfRequest | null;
}
/**
 * One borrowing's elected periods, credit measures and source evidence.
 */
export interface CorporateCreditRequest {
  /**
   * Identifier of the borrowing in the model's capital structure.
   */
  borrowing_id: string;
  /**
   * Borrowing-scoped cash fees for the fee-inclusive DSCR.
   */
  cash_fees_node?: string | null;
  /**
   * Same-currency CFADS numerator required by each requested DSCR.
   */
  cfads_node?: string | null;
  /**
   * Same-currency earnings numerator required for interest coverage.
   */
  earnings_node?: string | null;
  /**
   * Unique verified credit measures in report order.
   */
  measures: CreditMeasure[];
  /**
   * Unique reporting periods in the statement run, in display order.
   */
  periods: _common.PeriodId[];
  /**
   * Borrowing-scoped recognized interest including PIK for interest coverage.
   */
  recognized_interest_node?: string | null;
  /**
   * Dated, borrowing-scoped valuations for the elected collateral or enterprise basis.
   */
  reference_values?: CreditReferenceValue[];
}
/**
 * Identified collateral or enterprise value matched to a particular closing date and debt scope.
 */
export interface CreditReferenceValue {
  /**
   * Positive value of the specified collateral or enterprise in reporting currency.
   */
  amount: _common.Money;
  /**
   * Reported calendar close matched to an exact model period.
   */
  date: _common.DateWire;
  /**
   * Basis supported by the evidence. Use LoanToValue for collateral and DebtToEnterpriseValue for enterprise value.
   */
  measure: CreditMeasure;
  /**
   * Identifier of the underlying valuation and its direct scope evidence.
   */
  source_id: string;
}
/**
 * Explicit timing basis for a point-in-time corporate valuation.
 */
export interface StatementValuationCut {
  /**
   * Effective calendar date from which projected cash receipts are discounted.
   */
  as_of: _common.DateWire;
  /**
   * Single reporting currency shared by authored cashflows, bridges and the model.
   */
  currency: _common.Currency;
  /**
   * Latest publication date eligible for the statement run, inclusive.
   */
  observed_through: _common.DateWire;
}
/**
 * A complete point-in-time corporate valuation request.
 */
export interface CorporateDcfRequest {
  /**
   * Explicit effective valuation date, observation cutoff and currency.
   */
  cut: StatementValuationCut;
  /**
   * WACC, terminal method and explicitly named operating cashflow.
   */
  inputs: DcfInputs;
  /**
   * Additional equity bridge, dilution and timing assumptions.
   */
  options: DcfOptions;
  /**
   * Projection selection and normalized annual terminal basis.
   */
  projection: DcfProjection;
}
/**
 * Headline DCF assumptions of [`evaluate_dcf`](crate::analysis::evaluate_dcf): discount rate, terminal value,
 * cash-flow node and optional net-debt override.
 *
 * The serde form is the host input of `evaluate_dcf`: `wacc` and
 * `terminal_value` are required, `ufcf_node` defaults to
 * [`DEFAULT_UFCF_NODE`] and `net_debt_override` to `None`; an unknown field
 * is rejected. For example
 * `{"wacc": 0.10, "terminal_value": {"type": "gordon_growth", "stable_growth_rate": 0.02}}`.
 */
export interface DcfInputs {
  /**
   * Flat net-debt amount in model currency used instead of the
   * model-derived equity bridge; `None` (the default) derives net debt
   * from the model's debt and cash.
   */
  net_debt_override?: number | null;
  /**
   * Terminal-value convention applied after the explicit forecast period.
   */
  terminal_value: _common.TerminalValueSpec;
  /**
   * Node id containing monetary unlevered free cash flow for forecast
   * periods (default [`DEFAULT_UFCF_NODE`], `"ufcf"`).
   */
  ufcf_node?: string;
  /**
   * Weighted average cost of capital as a decimal (`0.10` means `10%`).
   */
  wacc: number;
}
/**
 * Optional configuration for DCF valuation beyond the core WACC/terminal parameters.
 *
 * Percentage-style inputs use decimal form, so `0.10` means `10%`.
 * Every field is optional. Missing fields take their defaults and unknown
 * fields are rejected. Elect a stable-growth ceiling in [`DcfProjection`].
 */
export interface DcfOptions {
  /**
   * Structured equity bridge; when `Some` it is used as-is and the model's
   * debt/cash (and any net-debt override) are not consulted.
   */
  equity_bridge?: _common.EquityBridge | null;
  /**
   * Statement flow node whose complete trailing calendar year supplies the
   * [`TerminalValueSpec::ExitMultiple`] metric (default: `None`).
   *
   * When `Some`, sum contiguous actual and forecast periods over the year ending
   * at the last forecast boundary. Values must be finite and monetary. Missing
   * history or a partial boundary requires an explicit annual metric. When `None`, the
   * spec's explicit `terminal_metric` is used. For Gordon Growth and
   * H-Model terminals the node does not price the terminal value; it only
   * sets [`CorporateValuationResult::implied_exit_multiple`].
   */
  exit_multiple_metric_node?: string | null;
  /**
   * Enable mid-year discounting convention (default: false).
   */
  mid_year_convention?: boolean;
  /**
   * Basic shares outstanding for per-share value.
   */
  shares_outstanding?: number | null;
  /**
   * Private company valuation discounts (DLOM, DLOC).
   *
   * Discounts apply after the DCF EV-to-equity bridge. The reported DCF
   * enterprise value remains pre-discount and will not reconcile to
   * discounted equity value plus net debt when discounts are present.
   */
  valuation_discounts?: _common.ValuationDiscounts | null;
}
/**
 * Authored terminal horizon and optional normalized annual FCFF election.
 */
export interface DcfProjection {
  /**
   * Exact monetary node for the forward portion of the one forecast period
   * straddling the cut. Its modeled receipt is the end of that period.
   */
  forward_remainder_node?: string | null;
  /**
   * Required for a growth terminal and absent for an exit multiple.
   */
  normalized_annual_fcff?: TerminalFcffBasis | null;
  /**
   * Elected maximum annual stable growth as a decimal rate; absent means no ceiling.
   */
  stable_growth_ceiling?: number | null;
  /**
   * Terminal value is discounted to the same cut on its own ACT/365.25 tenor.
   */
  terminal_date: _common.DateWire;
}
/**
 * Evidence for an explicitly selected covenant on one observation date.
 */
export interface CovenantAssessment {
  /**
   * Stable covenant instance key.
   */
  covenant_id: string;
  /**
   * Effective threshold after the active schedule and lender amendments.
   */
  effective_threshold?: _common.CovenantValue | null;
  /**
   * Missing metric identifier when `outcome` is `Incomplete`.
   */
  missing_metric?: string | null;
  /**
   * Explicit evaluation outcome.
   */
  outcome: _common.CovenantOutcome;
  /**
   * Full self-describing report produced for the test date.
   */
  report?: _common.CovenantReport | null;
  /**
   * Effective terms selected on the observation date when applicable.
   */
  terms?: _common.CovenantSpec | null;
  /**
   * Source that produced `effective_threshold`.
   */
  threshold_source?: _common.ThresholdSource | null;
}
/**
 * One covenant ratio on two dates or filing vintages, split into numerator, denominator and interaction effects.
 */
export interface CovenantBridge {
  /**
   * Later quarter or later information cutoff.
   */
  after: CovenantBridgeSide;
  /**
   * Earlier quarter or earlier information cutoff.
   */
  before: CovenantBridgeSide;
  /**
   * Ratio after less ratio before, in turns.
   */
  change: number;
  /**
   * Covenant instance identifier.
   */
  covenant_id: string;
  /**
   * Denominator change at the earlier numerator, in turns.
   */
  denominator_effect: number;
  /**
   * Joint effect of both changes, in turns. The three effects sum to `change`.
   */
  interaction: number;
  /**
   * Numerator change at the earlier denominator, in turns.
   */
  numerator_effect: number;
}
/**
 * Covenant test and its components on one side of the bridge.
 */
export interface CovenantBridgeSide {
  /**
   * Inclusive period-end observation date.
   */
  date: _common.DateWire;
  /**
   * Bound denominator amount, always positive.
   */
  denominator: _common.Money;
  /**
   * Signed distance to the threshold in turns, positive when the test passes.
   */
  headroom?: number | null;
  /**
   * Headroom divided by the absolute threshold, as a decimal.
   */
  headroom_fraction?: number | null;
  /**
   * Bound numerator amount.
   */
  numerator: _common.Money;
  /**
   * Inclusive publication cutoff of the statement run.
   */
  observed_through: _common.DateWire;
  /**
   * Test outcome on this side.
   */
  outcome: _common.CovenantOutcome;
  /**
   * Assessed period.
   */
  period: _common.PeriodId;
  /**
   * Tested ratio, in turns.
   */
  ratio: number;
  /**
   * Effective threshold after schedules and amendments, in turns.
   */
  threshold?: number | null;
}
/**
 * Statement node identifiers supplying a covenant's numerator and denominator for cushion and cure sizing.
 */
export interface CovenantCushionBinding {
  /**
   * Covenant instance identifier matching `CovenantAssessment::covenant_id`.
   */
  covenant_id: string;
  /**
   * Statement node holding the ratio denominator (e.g., LTM EBITDA for
   * max-leverage tests, or LTM cash interest / debt service for min-coverage tests).
   */
  denominator_node?: string | null;
  /**
   * Statement node holding the ratio numerator (e.g., gross/net debt for
   * max-leverage tests, or LTM EBITDA for min-coverage/DSCR tests).
   */
  numerator_node?: string | null;
}
/**
 * Per-period covenant headroom, EBITDA cushion, equity cure required, and debt paydown required.
 */
export interface CovenantCushionRow {
  /**
   * Observed covenant metric value (`None` if unassessed).
   */
  actual_value?: number | null;
  /**
   * Covenant instance identifier.
   */
  covenant_id: string;
  /**
   * Inclusive period-end observation date.
   */
  date: _common.DateWire;
  /**
   * Non-negative monetary debt paydown required to satisfy an EBITDA
   * max-leverage test (`0` when passing or in net cash;
   * `debt - threshold * ebitda` when breaching with `ebitda > 0`). `None`
   * for non-leverage covenants, non-positive EBITDA with positive debt, or
   * when debt/EBITDA bindings are absent.
   */
  debt_paydown_required?: _common.Money | null;
  /**
   * Signed monetary EBITDA cushion before breach (negative when in breach),
   * derived from the bound component nodes in their currency. `None` for
   * non-EBITDA covenants, net-cash leverage (`debt < 0`), non-positive
   * coverage debt service, or unguarded negative-EBITDA fallback cases.
   */
  denominator_cushion_amount?: _common.Money | null;
  /**
   * Percentage drop in EBITDA before breaching as a decimal (`0.25` means
   * EBITDA can fall 25% before breach; negative means EBITDA must rise to
   * cure). Computed as `1 - actual / threshold` for EBITDA max-leverage tests
   * (`MaxDebtToEbitda`, `MaxTotalLeverage`, `MaxSeniorLeverage`,
   * `MaxNetDebtToEbitda`) and `1 - threshold / actual` for EBITDA
   * min-coverage tests (`MinInterestCoverage`, `MinFixedChargeCoverage`,
   * `MinDscr`). `None` for non-EBITDA covenants, net-cash leverage
   * (`actual < 0` or negative numerator), or non-positive EBITDA / service.
   */
  ebitda_cushion_fraction?: number | null;
  /**
   * Non-negative monetary EBITDA equity cure required to satisfy an EBITDA
   * ratio test (`0` when passing or in net cash; `debt / threshold - ebitda`
   * for max-leverage breaches with `debt >= 0` and `threshold * service -
   * ebitda` for min-coverage breaches with `service > 0`). `None` for
   * non-EBITDA covenants or invalid denominator domains.
   */
  equity_cure_required?: _common.Money | null;
  /**
   * Whether the covenant passed (`None` if unassessed/waived/inactive).
   */
  passed?: boolean | null;
  /**
   * Assessment period identifier.
   */
  period: _common.PeriodId;
  /**
   * Effective covenant threshold after schedules and waivers (`None` if unassessed).
   */
  threshold?: number | null;
}
/**
 * Structured credit assessment: gross/net leverage, total/cash/EBITDA-less-CapEx coverage, FCF/Debt, free cash flow, and liquidity plus a per-period trend series.
 */
export interface CreditAssessment {
  /**
   * Cash interest coverage at `period`.
   */
  cash_interest_coverage?: number | null;
  /**
   * Reporting currency inferred from monetary nodes (`None` for scalar models).
   */
  currency?: _common.Currency | null;
  /**
   * `(TTM EBITDA - TTM CapEx) / TTM interest` at `period`.
   */
  ebitda_less_capex_coverage?: number | null;
  /**
   * TTM free cash flow to gross debt at `period`.
   */
  fcf_to_debt?: number | null;
  /**
   * Free cash flow at `period`.
   */
  free_cash_flow?: number | null;
  /**
   * Total interest coverage at `period`.
   */
  interest_coverage?: number | null;
  /**
   * Gross leverage ratio at `period`.
   */
  leverage_ratio?: number | null;
  /**
   * Net leverage ratio at `period`.
   */
  net_leverage?: number | null;
  /**
   * Assessment period rendered as a string (e.g. `"2025Q4"`).
   */
  period: string;
  /**
   * Per-period series (ascending) for trend display.
   */
  series: CreditAssessmentPoint[];
  /**
   * Total liquidity at `period`.
   */
  total_liquidity?: number | null;
  [k: string]: unknown;
}
/**
 * One period's structured credit metrics. Each metric is `None` when it
 * cannot be computed for that period (e.g. an incomplete TTM window, mixed
 * scalar/monetary representations, or different input currencies).
 */
export interface CreditAssessmentPoint {
  /**
   * TTM EBITDA / TTM cash interest expense (excluding PIK).
   */
  cash_interest_coverage?: number | null;
  /**
   * `(TTM EBITDA - TTM CapEx) / TTM interest`: over `cash_interest` when
   * the model has that item, and over `interest_expense` otherwise.
   */
  ebitda_less_capex_coverage?: number | null;
  /**
   * TTM free cash flow / period-end gross debt.
   */
  fcf_to_debt?: number | null;
  /**
   * Free cash flow at this period.
   */
  free_cash_flow?: number | null;
  /**
   * TTM EBITDA / TTM statement interest expense.
   */
  interest_coverage?: number | null;
  /**
   * Total debt / TTM EBITDA.
   */
  leverage_ratio?: number | null;
  /**
   * Net debt (`total_debt - cash`) / TTM EBITDA.
   */
  net_leverage?: number | null;
  /**
   * Period identifier rendered as a string (e.g. `"2025Q4"`).
   */
  period: string;
  /**
   * Total liquidity (cash plus undrawn revolver availability) at this period.
   */
  total_liquidity?: number | null;
  [k: string]: unknown;
}
/**
 * Explicit same-run borrowing, ratio selections and reference valuations.
 */
export interface CreditContextSpec {
  /**
   * Exact borrowing identifier carried by the verified capital result.
   */
  borrowing_id: string;
  /**
   * Named cash-fee amount required by the fee-inclusive measure.
   */
  cash_fees_node?: string | null;
  /**
   * Same-currency cash-flow numerator for every requested DSCR.
   */
  cfads_node?: string | null;
  /**
   * Reporting currency for all financial operands.
   */
  currency: _common.Currency;
  /**
   * Same-currency earnings numerator used for interest coverage.
   */
  earnings_node?: string | null;
  /**
   * Explicit nonempty list of distinct measures in reporting order.
   */
  measures: CreditMeasure[];
  /**
   * Explicit unique reporting periods from that statement run.
   */
  periods: _common.PeriodId[];
  /**
   * Verified recognized interest including PIK on the same borrowing and period basis.
   */
  recognized_interest_node?: string | null;
  /**
   * Explicit borrowing-scoped valuations, at most one date for each elected reference basis.
   */
  reference_values: CreditReferenceValue[];
  /**
   * Expected statement and capital run identity.
   */
  run_id: string;
}
/**
 * Funding gaps, leverage boundaries, physical losses and priority recoveries by scenario.
 */
export interface CreditDownside {
  /**
   * Decision date of the common exposure snapshot.
   */
  as_of: _common.DateWire;
  /**
   * Reference path and default outcomes.
   */
  base: DownsidePath;
  /**
   * Total drawn and undrawn commitments.
   */
  committed: number;
  /**
   * Currency of all monetary inputs and results.
   */
  currency: _common.Currency;
  /**
   * Downside path and default outcomes.
   */
  downside: DownsidePath;
  /**
   * Exposure at default summed over disjoint tranches.
   */
  ead: number;
  /**
   * Original tranche order, with commitment and assumed default exposure.
   */
  facilities: DownsideExposure[];
  /**
   * Total drawn balance.
   */
  funded: number;
  /**
   * Inclusive debt to EBITDA limit in turns.
   */
  leverage_limit: number;
  /**
   * Borrower key, shared by the three cases.
   */
  obligor_id: string;
  /**
   * Severe path and default outcomes.
   */
  severe: DownsidePath;
}
/**
 * One forecast path with the earliest observed constraints and default results.
 */
export interface DownsidePath {
  /**
   * Net proceeds supplied for the assumed default case, if available.
   */
  estate?: number | null;
  /**
   * Simple undiscounted one-year expected loss summed across the obligor's exposures.
   * Absent when PD or a material LGD is unavailable.
   */
  expected_loss?: number | null;
  /**
   * Earliest observed breach. Check for untestable observations separately.
   */
  first_breach?: _common.DateWire | null;
  /**
   * Earliest positive cash shortfall, including unpaid maturities.
   */
  first_cash_shortfall?: _common.DateWire | null;
  /**
   * Constraint reached first, with ties, or the reason the order is unknown.
   */
  first_constraint: FirstConstraint;
  /**
   * Earliest principal shortfall even after dedicated refinancing.
   */
  first_maturity_gap?: _common.DateWire | null;
  /**
   * Earliest missing or nonpositive EBITDA. Absence of a breach alone cannot certify compliance.
   */
  first_unavailable_leverage?: _common.DateWire | null;
  /**
   * Physical one-year obligor PD, if supplied.
   */
  pd?: number | null;
  /**
   * Reconciled results in ascending test-date order.
   */
  periods: DownsidePeriodResult[];
  /**
   * Allocation of those proceeds to assumed EAD claims by tranche identifier.
   * Independent of the LGD assumptions used in expected loss.
   * One row per facility, in input order.
   */
  recovery?: _common.EntityRecovery | null;
  /**
   * Statement run identity for this path.
   */
  run_id: string;
}
/**
 * Cash reconciliation and fixed-debt reverse leverage stress at a single test date.
 */
export interface DownsidePeriodResult {
  /**
   * True only above the inclusive limit. Missing if the covenant cannot be tested.
   */
  breach?: boolean | null;
  /**
   * Available cash plus refinancing less cash uses and principal due, in
   * reporting currency. A negative value is the shortfall.
   */
  cash_headroom: number;
  /**
   * Total cash deficit including the maturity gap, in reporting currency.
   */
  cash_shortfall: number;
  /**
   * Positive EBITDA at the fixed-debt leverage limit. Absent without a positive root.
   */
  ebitda_boundary?: number | null;
  /**
   * EBITDA minus the boundary in reporting currency. A negative value is a deficit.
   */
  ebitda_headroom?: number | null;
  /**
   * Debt to positive EBITDA, in turns. Missing if the denominator is unusable.
   * At the precision limit, rounding preserves the side of the reported boundary.
   */
  leverage?: number | null;
  /**
   * Unfunded principal after applying committed refinancing.
   */
  maturity_gap: number;
  /**
   * Original dated inputs, including explicit funding and contractual EBITDA.
   */
  observation: DownsidePeriod;
  /**
   * Principal not covered by available cash after senior cash uses, before refinancing.
   */
  refinancing_need: number;
}
/**
 * A single forecast observation from an evaluated borrower scenario.
 * All monetary inputs are in the reporting currency, without scaling.
 */
export interface DownsidePeriod {
  /**
   * Signed resources above any operating cash reserve before this period's debt service.
   * Include available operating cash and funded draws, excluding the refinancing below.
   */
  cash_available: number;
  /**
   * Nonnegative cash uses before principal, including cash interest and excluding PIK.
   */
  cash_due: _common.NonNegativeF64Wire;
  /**
   * Forecast observation date, strictly after the decision date.
   */
  date: _common.DateWire;
  /**
   * Nonnegative contractual debt numerator at the test date.
   */
  debt: _common.NonNegativeF64Wire;
  /**
   * Contractual trailing EBITDA. Missing or nonpositive values make leverage unavailable.
   */
  ebitda?: number | null;
  /**
   * Nonnegative principal payable in this interval, including maturities.
   */
  principal_due: _common.NonNegativeF64Wire;
  /**
   * Explicit funding dedicated to retiring this principal, from zero through principal due.
   */
  refinancing: _common.NonNegativeF64Wire;
}
/**
 * One facility tranche and its decision-date physical exposure.
 */
export interface DownsideExposure {
  /**
   * Drawn plus undrawn in the reporting currency.
   */
  committed: number;
  /**
   * Drawn plus the converted portion of undrawn, also the assumed default claim.
   */
  ead: number;
  /**
   * Original identifiers, priority and exposure inputs.
   */
  facility: DownsideFacility;
  /**
   * Exposure multiplied by approved LGD, unavailable for missing LGD on a positive exposure.
   */
  loss_at_default?: number | null;
}
/**
 * One non-overlapping tranche of a facility at the decision date.
 * Split a shared commitment across tranches before submitting it.
 */
export interface DownsideFacility {
  /**
   * Decimal fraction of undrawn commitment included in the default claim.
   */
  ccf: _common.ClosedUnitIntervalF64Wire;
  /**
   * Nonnegative funded balance in reporting-currency units.
   */
  drawn: _common.NonNegativeF64Wire;
  /**
   * Parent facility identifier. Several distinct tranches may share it.
   */
  facility_id: string;
  /**
   * Approved decimal loss fraction at default. Omit when unavailable.
   */
  lgd?: _common.ClosedUnitIntervalF64Wire | null;
  /**
   * Absolute-priority class, lowest first. Ties share proceeds pro rata.
   */
  rank: number;
  /**
   * Unique claim identifier within the obligor, used to match recoveries.
   */
  tranche_id: string;
  /**
   * Nonnegative remaining commitment in reporting-currency units.
   */
  undrawn: _common.NonNegativeF64Wire;
}
/**
 * One borrower, disjoint facility exposures and three dated statement paths.
 */
export interface CreditDownsideSpec {
  /**
   * Decision date of the exposures and one-year default assumptions.
   */
  as_of: _common.DateWire;
  /**
   * Reference statement path.
   */
  base: DownsideScenario;
  /**
   * Reporting currency of all monetary fields. No conversion is applied.
   */
  currency: _common.Currency;
  /**
   * Approved downside statement path.
   */
  downside: DownsideScenario;
  /**
   * Nonempty disjoint tranche exposures under one obligor.
   */
  facilities: DownsideFacility[];
  /**
   * Inclusive positive maximum debt to EBITDA in turns, for example 5.0 for 5×.
   */
  leverage_limit: _common.PositiveF64Wire;
  /**
   * Stable borrower key shared by every tranche and forecast.
   */
  obligor_id: string;
  /**
   * Approved severe statement path.
   */
  severe: DownsideScenario;
}
/**
 * A single named statement run and the default assumptions at the decision date.
 */
export interface DownsideScenario {
  /**
   * Net proceeds available to this claim perimeter after costs and outside claims.
   * Zero denotes no recovery. Omission means the estate is unavailable.
   */
  estate?: _common.NonNegativeF64Wire | null;
  /**
   * One-year physical obligor default probability as a decimal, if approved.
   */
  pd?: _common.ClosedUnitIntervalF64Wire | null;
  /**
   * Nonempty, strictly increasing dates common to all three scenarios.
   */
  periods: DownsidePeriod[];
  /**
   * Unique statement run identity, retained for replay.
   */
  run_id: string;
}
/**
 * Policy of
 * [`credit_underwriting_checks`](super::suites::credit_underwriting_checks).
 *
 * The suite reads its line items from the model by taxonomy id; nothing
 * here names a node. Unknown JSON keys are rejected.
 */
export interface CreditPolicy {
  /**
   * Comparison and reporting policy of the suite. Identities are compared
   * exactly unless a tolerance is stated here.
   */
  config?: _common.CheckConfig;
  /**
   * Minimum coverage ratio that triggers a warning; defaults to `1.5`.
   */
  coverage_min_warn?: number | null;
  /**
   * `(min, max)` leverage warning range; defaults to `(0.0, 6.0)`.
   *
   * @minItems 2
   * @maxItems 2
   */
  leverage_warn?: [number, number] | null;
}
/**
 * Borrower reviews and covenant tests at one date with the caller's follow-up thresholds.
 */
export interface CreditWatchlistSpec {
  /**
   * Review date. Every review and covenant assessment must use it as its publication cutoff.
   */
  as_of: _common.DateWire;
  /**
   * Borrowers to rank, with unique issuers, in any order.
   */
  borrowers: WatchlistBorrower[];
  /**
   * Quality flags of the latest filed quarter that escalate a borrower, matched exactly.
   */
  flags: string[];
  /**
   * Largest acceptable age of the latest filed quarter, in days from its period end to `as_of`.
   */
  maximum_filing_age: number;
  /**
   * Smallest acceptable covenant headroom, as a decimal share of the threshold.
   */
  minimum_headroom: number;
}
/**
 * Evidence on one borrower at the review date.
 */
export interface WatchlistBorrower {
  /**
   * Covenant tests over the periods the caller wants monitored.
   * Omitted tests leave the borrower unresolved.
   */
  covenants?: StatementCovenantAssessment | null;
  /**
   * Point-in-time financial review.
   */
  review: FinancialReview;
}
/**
 * Scoped compliance and evidence retained for every requested date.
 */
export interface StatementCovenantAssessment {
  /**
   * Historical and projected observations in request order.
   */
  periods: StatementCovenantPeriod[];
  /**
   * Run identity of the admitted statement.
   */
  provenance: _common.RunProvenance;
  /**
   * Maintenance or incurrence selection.
   */
  scope: _common.CovenantScope;
}
/**
 * Covenant results over one verified statement reporting interval.
 */
export interface StatementCovenantPeriod {
  /**
   * Individual effective terms, status and reports from the covenant owner.
   */
  assessments: CovenantAssessment[];
  /**
   * Last included day of the stored fiscal or calendar interval.
   */
  date: _common.DateWire;
  /**
   * Whether observations in this period are historical actuals.
   */
  is_actual: boolean;
  /**
   * Available typed observations by contractual metric identity.
   */
  observations: {
    [k: string]: _common.AmountOrScalar;
  };
  /**
   * Stored reporting period selected by the caller.
   */
  period: _common.PeriodId;
}
/**
 * Reproducible review of one borrower.
 */
export interface FinancialReview {
  /**
   * Full fiscal years only, ending in the fourth quarter.
   */
  annual: ReviewTotals[];
  /**
   * Inclusive information cutoff.
   */
  as_of: _common.DateWire;
  /**
   * Reporting currency for every monetary output.
   */
  currency: _common.Currency;
  /**
   * Issuer of the selected statements.
   */
  issuer: string;
  /**
   * Selected filings, sorted from oldest to newest.
   */
  quarters: FinancialQuarter[];
}
/**
 * Four contiguous reported quarters. An unavailable flow stays null.
 */
export interface ReviewTotals {
  /**
   * Sum of four separate analyst bridges.
   */
  adjusted_ebitda?: number | null;
  /**
   * Trailing FCF over trailing positive reported EBITDA.
   */
  cash_conversion?: number | null;
  /**
   * DSO plus DIO less DPO, in days.
   */
  cash_conversion_cycle?: number | null;
  /**
   * Trailing EBITDA over positive cash interest, in turns.
   */
  cash_interest_coverage?: number | null;
  /**
   * Four-quarter contractual earnings where supplied for every quarter.
   */
  contractual_ebitda?: number | null;
  /**
   * Inventory days on a 365-day basis.
   */
  dio?: number | null;
  /**
   * Payable days on a 365-day basis.
   */
  dpo?: number | null;
  /**
   * Receivable days on a 365-day basis.
   */
  dso?: number | null;
  /**
   * Four-quarter levered free cash flow.
   */
  free_cash_flow?: number | null;
  /**
   * Closing gross borrowings less cash over trailing EBITDA, in turns.
   */
  net_leverage?: number | null;
  /**
   * Four-quarter earnings before analyst adjustments.
   */
  reported_ebitda?: number | null;
  /**
   * Four-quarter sales.
   */
  revenue?: number | null;
  /**
   * Quarter ending the trailing window.
   */
  through: _common.PeriodId;
}
/**
 * One dated borrower spread, with nulls when a measurement is unavailable.
 */
export interface FinancialQuarter {
  /**
   * Net income less operating cash flow in the reporting currency.
   */
  accruals?: number | null;
  /**
   * Reported EBITDA plus signed analyst adjustments.
   */
  adjusted_ebitda?: number | null;
  /**
   * Assets less liabilities and equity. Nonzero amounts require reconciliation.
   */
  balance_gap?: number | null;
  /**
   * Variance against the original budget.
   */
  budget?: ReviewVariance | null;
  /**
   * Quarter FCF divided by positive reported EBITDA.
   */
  cash_conversion?: number | null;
  /**
   * Closing cash less opening cash and net movement.
   */
  cash_gap?: number | null;
  /**
   * Unrestricted cash as a decimal share of positive assets.
   */
  cash_share?: number | null;
  /**
   * Cost of goods sold as a decimal share of positive revenue.
   */
  cogs_share?: number | null;
  /**
   * Separately supplied covenant earnings.
   */
  contractual_ebitda?: number | null;
  /**
   * Gross debt as a decimal share of positive assets.
   */
  debt_share?: number | null;
  /**
   * Reported EBITDA divided by positive revenue, as a decimal.
   */
  ebitda_margin?: number | null;
  /**
   * Evidence for review, including unavailable denominators and reconciliation breaks.
   */
  flags: string[];
  /**
   * Variance against the most recent eligible management forecast.
   */
  forecast?: ReviewVariance | null;
  /**
   * Levered FCF less operating cash flow plus capex, exposing other cash items.
   */
  free_cash_flow_gap?: number | null;
  /**
   * Net income as a decimal share of positive revenue.
   */
  net_margin?: number | null;
  /**
   * Selected input, including publication, source, revision and individual adjustments.
   */
  observation: FinancialObservation;
  /**
   * Selected and rejected peer observations and margin distribution.
   */
  peers?: ReviewPeerReport | null;
  /**
   * Quarter label.
   */
  period: _common.PeriodId;
  /**
   * Variance against the immediately preceding quarter if present.
   */
  prior?: ReviewVariance | null;
  /**
   * Reported EBITDA in the statement currency.
   */
  reported_ebitda?: number | null;
  /**
   * Four-quarter trailing results, absent across a data gap.
   */
  ttm?: ReviewTotals | null;
  /**
   * Variance against the same quarter one year earlier.
   */
  year_ago?: ReviewVariance | null;
}
/**
 * Actual less comparator. Percentage changes are absent for nonpositive bases or sign reversals.
 */
export interface ReviewVariance {
  /**
   * Comparator release date.
   */
  available: _common.DateWire;
  /**
   * Change in reported earnings.
   */
  ebitda_change?: number | null;
  /**
   * Decimal change relative to positive baseline earnings.
   */
  ebitda_growth?: number | null;
  /**
   * Absolute change in free cash flow.
   */
  free_cash_flow_change?: number | null;
  /**
   * Comparator period.
   */
  period: _common.PeriodId;
  /**
   * Sales change in currency units.
   */
  revenue_change?: number | null;
  /**
   * Decimal change relative to positive baseline sales.
   */
  revenue_growth?: number | null;
  /**
   * Exact sales bridge when product data are available on both sides.
   */
  sales_bridge?: SalesBridge | null;
  /**
   * Source version of the comparator.
   */
  source: string;
}
/**
 * Signed revenue contributions in major reporting-currency units.
 * Positive amounts increase revenue relative to the baseline.
 */
export interface SalesBridge {
  /**
   * Actual reported revenue less baseline reported revenue, both at currency precision.
   */
  change: number;
  /**
   * Sum of each product's change in price times its change in quantity.
   */
  interaction: number;
  /**
   * Quantity change at product-specific baseline prices less the volume contribution.
   */
  mix: number;
  /**
   * Change in unit prices applied to baseline quantities.
   */
  price: number;
  /**
   * Reported change remaining after all four rounded product contributions.
   */
  unexplained: number;
  /**
   * Change in total units at the baseline volume-weighted average unit price.
   */
  volume: number;
}
/**
 * Discrete single-quarter flows and closing balances after source mapping.
 * A revised filing replaces the entire prior snapshot, including nulls.
 */
export interface FinancialObservation {
  /**
   * Closing trade payables.
   */
  accounts_payable?: number | null;
  /**
   * Closing trade receivables.
   */
  accounts_receivable?: number | null;
  /**
   * Signed analyst adjustments, positive for addbacks.
   */
  adjustments?: ReviewAdjustment[];
  /**
   * First day the snapshot became known.
   */
  available: _common.DateWire;
  /**
   * Positive capital expenditure outflow.
   */
  capex?: number | null;
  /**
   * Unrestricted cash and equivalents at quarter end.
   */
  cash?: number | null;
  /**
   * Net cash movement from all activities including FX.
   */
  cash_change?: number | null;
  /**
   * Cash interest excluding capitalized and payment-in-kind interest.
   */
  cash_interest?: number | null;
  /**
   * Positive cost of goods sold.
   */
  cogs?: number | null;
  /**
   * Separately verified credit-agreement earnings. Never inferred from analyst adjustments.
   */
  contractual_ebitda?: number | null;
  /**
   * Reported operating earnings before interest, taxes, depreciation and amortization.
   */
  ebitda?: number | null;
  /**
   * Levered free cash flow.
   */
  free_cash_flow?: number | null;
  /**
   * Closing inventories.
   */
  inventory?: number | null;
  /**
   * Net income for the same accounting period.
   */
  net_income?: number | null;
  /**
   * Cash at the opening of the quarter, on the same perimeter as closing cash.
   */
  opening_cash?: number | null;
  /**
   * Operating cash flow after changes in working capital.
   */
  operating_cash_flow?: number | null;
  /**
   * Quarter label such as 2025Q1 or FY2025Q1.
   */
  period: _common.PeriodId;
  /**
   * Final inclusive calendar day of this quarter.
   */
  period_end: _common.DateWire;
  /**
   * Noncash interest paid in kind.
   */
  pik_interest?: number | null;
  /**
   * Revenue for this quarter.
   */
  revenue?: number | null;
  /**
   * Increasing revision number within one quarter. The first revision defaults to zero.
   */
  revision?: number;
  /**
   * Product quantities and unit prices for a sales bridge.
   */
  sales?: SaleLine[];
  /**
   * Immutable source document and row-range reference.
   */
  source: string;
  /**
   * Closing total assets.
   */
  total_assets?: number | null;
  /**
   * Closing gross interest-bearing borrowings.
   */
  total_debt?: number | null;
  /**
   * Closing equity, possibly negative.
   */
  total_equity?: number | null;
  /**
   * Closing liabilities.
   */
  total_liabilities?: number | null;
}
/**
 * Approved monetary adjustment in the statement's currency.
 */
export interface ReviewAdjustment {
  /**
   * Signed contribution to analyst-adjusted earnings.
   */
  amount: number;
  /**
   * Stable label identifying repeated adjustments across quarters.
   */
  id: string;
  /**
   * Source row or approval reference.
   */
  source: string;
}
/**
 * Sales for a single product in a single reporting period.
 */
export interface SaleLine {
  /**
   * Finite nonnegative reporting-currency amount per unit, before currency rounding.
   */
  price: number;
  /**
   * Nonblank identifier, unique within the period and matched exactly across periods.
   */
  product: string;
  /**
   * Finite nonnegative quantity in units comparable across products and periods.
   */
  volume: number;
}
/**
 * Peer evidence at the report cutoff.
 */
export interface ReviewPeerReport {
  /**
   * Peer issuer identifiers and explicit reasons for exclusion.
   */
  excluded: ReviewPeerExclusion[];
  /**
   * Selected peer identifiers and source rows.
   */
  included: ReviewPeer[];
  /**
   * Peer margin statistics including count, median and quartiles.
   */
  margins?: PeerStats | null;
}
/**
 * Exclusion from the margin comparison.
 */
export interface ReviewPeerExclusion {
  /**
   * Excluded issuer.
   */
  issuer: string;
  /**
   * Reason the observation did not enter the distribution.
   */
  reason: string;
}
/**
 * One dated peer comparison on the borrower's reporting basis.
 */
export interface ReviewPeer {
  /**
   * First date this peer record could be used.
   */
  available: _common.DateWire;
  /**
   * Quarterly reported EBITDA.
   */
  ebitda?: number | null;
  /**
   * Stable peer issuer identifier.
   */
  issuer: string;
  /**
   * Matching fiscal period.
   */
  period: _common.PeriodId;
  /**
   * Quarterly peer sales in the same currency.
   */
  revenue?: number | null;
  /**
   * Sector membership as of this observation.
   */
  sector: string;
  /**
   * Source record, retained for review.
   */
  source: string;
}
/**
 * Descriptive statistics for a peer set metric.
 */
export interface PeerStats {
  /**
   * Number of observations.
   */
  count: number;
  /**
   * Interquartile range (`q3 - q1`).
   */
  iqr: number;
  /**
   * Maximum value.
   */
  max: number;
  /**
   * Arithmetic mean.
   */
  mean: number;
  /**
   * Median (50th percentile).
   */
  median: number;
  /**
   * Minimum value.
   */
  min: number;
  /**
   * 25th percentile.
   */
  q1: number;
  /**
   * 75th percentile.
   */
  q3: number;
  /**
   * Sample standard deviation.
   */
  std_dev: number;
  [k: string]: unknown;
}
/**
 * Coherent repriced Monte Carlo enterprise and equity values by path and quantile.
 */
export interface DcfDistributionResult {
  /**
   * One enterprise and equity result per retained path.
   */
  paths: DcfPathValue[];
  /**
   * Unchanged model and statement information cutoff shared by the samples.
   */
  provenance: _common.RunProvenance;
  /**
   * Derived valuation quantiles in the simulation's requested probability order.
   */
  quantiles: DcfPathQuantile[];
}
/**
 * One sampled company valuation, with the original Monte Carlo path identity.
 */
export interface DcfPathValue {
  /**
   * Enterprise value in reporting currency.
   */
  enterprise_value: _common.Money;
  /**
   * Common equity value after bridge and discounts.
   */
  equity_value: _common.Money;
  /**
   * Zero-based path identity shared by all sampled cash flows.
   */
  path_id: number;
}
/**
 * Same-currency values at an elected Monte Carlo quantile.
 */
export interface DcfPathQuantile {
  /**
   * R-7 enterprise-value sample quantile.
   */
  enterprise_value: _common.Money;
  /**
   * R-7 common-equity sample quantile.
   */
  equity_value: _common.Money;
  /**
   * Requested probability as a fraction between zero and one.
   */
  probability: number;
}
/**
 * Solved DCF input with the achieved output and the full valuation at that input.
 */
export interface DcfGoalSeekResult {
  /**
   * Output of `valuation`, the fresh valuation at `solved_value`.
   */
  achieved_value: _common.AmountOrScalar;
  /**
   * Input that was solved.
   */
  driver: DcfDriver;
  /**
   * Root tolerance in driver units.
   */
  driver_tolerance: number;
  /**
   * Number of DCF valuations, including the final fresh one.
   */
  evaluations: number;
  /**
   * Achieved less requested output.
   */
  residual: _common.AmountOrScalar;
  /**
   * Range searched: the requested one, or the default used in its place.
   */
  search: GoalSeekSearch;
  /**
   * Solved input: a decimal rate, or turns for an exit multiple.
   */
  solved_value: number;
  /**
   * Output that was matched.
   */
  target: DcfTarget;
  /**
   * Elected absolute tolerance in target units.
   */
  target_tolerance: _common.AmountOrScalar;
  /**
   * Requested output.
   */
  target_value: _common.AmountOrScalar;
  /**
   * Full valuation at the solved input.
   */
  valuation: CorporateValuationResult;
}
/**
 * DCF input to solve, target output, tolerances and optional search range of a `dcf_goal_seek` solve.
 */
export interface DcfGoalSeekSpec {
  /**
   * Input to solve. It must be one the request's terminal method uses.
   */
  driver: DcfDriver;
  /**
   * Finite positive root tolerance in the driver's units (decimal rate or
   * turns).
   */
  driver_tolerance: number;
  /**
   * Budget for the Brent iterations following the bracket check or search.
   */
  max_iterations: number;
  /**
   * Range of driver values to search. Omit for the default range:
   *
   * - `terminal_growth`: −10% up to the lowest of WACC less 10 bp, the
   *   request's stable-growth ceiling and the H-model high growth;
   * - `wacc`: 10 bp above the larger of zero and stable growth, up to 50%;
   * - `exit_multiple`: 0 to 100 turns.
   */
  search?: GoalSeekSearch | null;
  /**
   * Output matched to `target_value`.
   */
  target: DcfTarget;
  /**
   * Absolute residual tolerance in the type and units of `target_value`.
   */
  target_tolerance: _common.AmountOrScalar;
  /**
   * Desired output: an amount in the valuation currency, or a plain number
   * for a per-share target.
   */
  target_value: _common.AmountOrScalar;
}
/**
 * Decimal-rate distances in the low and high directions from an admitted rate.
 */
export interface DcfRateShocks {
  /**
   * Positive difference from the baseline to the requested higher rate.
   */
  high: _common.DecimalWire;
  /**
   * Positive difference from the baseline to the requested lower rate.
   */
  low: _common.DecimalWire;
}
/**
 * Corporate DCF valuation of every scenario in a `ScenarioSet`, keyed by scenario name.
 */
export interface DcfScenarioResults {
  [k: string]: CorporateValuationResult;
}
/**
 * Rectangular enterprise-value results and unavailable endpoints.
 */
export interface DcfSensitivityGridResult {
  /**
   * Row and column axes as requested, including economically unavailable levels.
   */
  axes: DcfSensitivityGridSpec;
  /**
   * Reused verified baseline enterprise value before discounts.
   */
  baseline_enterprise_value: _common.Money;
  /**
   * Rows indexed by WACC and columns indexed by the terminal parameter.
   */
  cells: DcfSensitivityEndpoint[][];
}
/**
 * Explicit axes for an enterprise-value sensitivity grid.
 */
export interface DcfSensitivityGridSpec {
  /**
   * Stable growth decimal rates or exit multiple turns, in column order.
   */
  terminal_values: number[];
  /**
   * Annual effective WACC decimal rates, in row order.
   */
  wacc_values: number[];
}
/**
 * The two independent directions for a named corporate DCF parameter.
 */
export interface DcfSensitivityPair {
  /**
   * Endpoint at the requested higher parameter level.
   */
  high: DcfSensitivityEndpoint;
  /**
   * Endpoint at the requested lower parameter level.
   */
  low: DcfSensitivityEndpoint;
  /**
   * Canonical name of the parameter changed by this pair.
   */
  parameter_id: string;
}
/**
 * Independent WACC and terminal value assumption shocks.
 */
export interface DcfSensitivityShocks {
  /**
   * Low and high terminal shocks in the compatible terminal dimension.
   */
  terminal: DcfTerminalShocks;
  /**
   * Positive low and high WACC distances in decimal rate units.
   */
  wacc: DcfRateShocks;
}
/**
 * Ranked DCF sensitivity pairs preserving unavailable endpoints.
 */
export interface DcfShockReport {
  /**
   * Enterprise value at the original WACC and terminal assumptions.
   */
  baseline_enterprise_value: _common.Money;
  /**
   * Complete pairs ranked by absolute swing, then identifier.
   * Pairs with an unavailable endpoint follow complete pairs.
   */
  pairs: DcfSensitivityPair[];
}
/**
 * Hierarchical dependency tree structure.
 */
export interface DependencyTree {
  /**
   * Child dependencies
   */
  children: DependencyTree[];
  /**
   * Formula text (if node is calculated)
   */
  formula?: string | null;
  /**
   * Node identifier
   */
  node_id: string;
}
/**
 * Decomposed score for a single dimension.
 */
export interface DimensionScore {
  /**
   * Label of the dimension.
   */
  label: string;
  /**
   * Percentile rank of the subject's Y within peers (0-1). Whether a
   * high percentile means rich or cheap depends on the dimension's
   * [`ScoringDimension::direction`].
   */
  percentile: number;
  /**
   * R-squared of the regression (confidence measure).
   */
  r_squared?: number | null;
  /**
   * Raw regression residual in Y units (actual − fitted). Positive
   * means the subject's Y is above the peer fair-value line; the
   * composite uses the standardized, direction-adjusted form.
   */
  regression_residual?: number | null;
  /**
   * Dimension weight in composite.
   */
  weight: number;
  /**
   * Z-score of the subject's Y relative to the peer distribution
   * (raw, before the direction convention is applied).
   */
  z_score: number;
  [k: string]: unknown;
}
/**
 * ECL result for a single time bucket.
 */
export interface EclBucket {
  /**
   * Discount factor at the bucket midpoint, or at recovery for Stage 3.
   */
  discount_factor: number;
  /**
   * EAD used for this bucket.
   */
  ead: number;
  /**
   * ECL contribution from this bucket.
   */
  ecl: number;
  /**
   * LGD used for this bucket.
   */
  lgd: number;
  /**
   * Unconditional default probability for the bucket,
   * `cumPD(t_end) - cumPD(t_start)`. This is the quantity that
   * multiplies `LGD * EAD * DF` for performing exposures. Stage 3
   * sets it to one and measures EAD less discounted recoveries.
   */
  marginal_pd: number;
  /**
   * End of the time bucket (years).
   */
  t_end: number;
  /**
   * Start of the time bucket (years).
   */
  t_start: number;
  [k: string]: unknown;
}
/**
 * Configuration for ECL calculation.
 */
export interface EclConfig {
  /**
   * Time bucket width in years for the PD-LGD-EAD integration.
   * Must be finite and at least 0.0001 years, limiting a 100-year
   * exposure to one million buckets. Default: quarterly (0.25).
   */
  bucket_width_years: number;
  /**
   * Downturn LGD adjuster applied when `lgd_type == `[`LgdType::Downturn`].
   */
  downturn_lgd?: _common.DownturnLgd | null;
  /**
   * LGD methodology label; see [`LgdType`] for the formulas each variant
   * applies and the companion field it requires.
   */
  lgd_type: LgdType;
  /**
   * Cycle-average LGD used when `lgd_type == `[`LgdType::ThroughTheCycle`].
   */
  ttc_lgd?: number | null;
}
/**
 * ECL result for a single exposure under a single scenario.
 */
export interface EclResult {
  /**
   * Per-bucket breakdown.
   */
  buckets: EclBucket[];
  /**
   * Currency of the exposure and of every amount in this result.
   */
  currency: _common.Currency;
  /**
   * Total ECL for this exposure under this scenario.
   */
  ecl: number;
  /**
   * Exposure identifier.
   */
  exposure_id: string;
  /**
   * ECL horizon in years.
   */
  horizon: number;
  /**
   * Audit stamp: numeric mode, rounding context, and FX policy in force.
   */
  meta?: _common.ResultsMeta;
  /**
   * Assigned IFRS 9 stage.
   */
  stage: Stage;
  [k: string]: unknown;
}
/**
 * Named cumulative-PD and LGD assumptions with an exact scenario probability.
 */
export interface EclScenario {
  /**
   * Nonempty scenario identifier, distinct within one scenario set.
   */
  id: string;
  /**
   * Elected nonnegative loss fraction in [0, 1] for this scenario.
   */
  lgd_override?: number | null;
  /**
   * Ordered year and cumulative PD observations from valuation.
   * Omit when the scenario evidence is missing. An explicitly present
   * schedule must cover the measurement horizon.
   */
  pd_schedule?: [number, number][] | null;
  /**
   * Exact decimal probability in [0, 1]; the admitted set sums to one.
   */
  weight: _common.DecimalWire;
}
/**
 * A scenario weight and its measured or unavailable allowance.
 */
export interface EclScenarioOutcome {
  /**
   * Explicit scenario identity in the portfolio policy's declared order.
   */
  id: string;
  /**
   * Elected scenario LGD override as a decimal fraction.
   */
  lgd_override?: number | null;
  /**
   * Underlying reserve calculation and status.
   */
  measurement: EclScenarioMeasurement;
  /**
   * Exact scenario probability as supplied, including any zero-weight rows.
   */
  weight: _common.DecimalWire;
}
/**
 * Detailed explanation of a node's calculation.
 */
export interface Explanation {
  /**
   * Components of the formula with the values they resolved to in this
   * period, including `cs.<component>.<instrument_or_total>`
   * capital-structure references.
   *
   * Populated only when the formula produced the value (`source` is
   * `formula`, or unknown). Empty when `source` is `value` or
   * `forecast`: the formula was not evaluated, and `source` /
   * `forecast` describe where the value came from. When the formula is a
   * pure sum/difference of references there is one step per term, in
   * formula order, each with `operation` `"+"` or `"-"`, and the signed
   * values sum to `final_value`. For any other formula each referenced
   * component is listed once with `operation` unset; a reference read
   * through `lag(x, n)` / `shift(x, n)` with a literal `n` is listed as
   * `lag(x, n)` with its value `n` periods back (omitted when that period
   * has no value), and a reference under a computed lag offset is omitted.
   */
  breakdown: ExplanationStep[];
  /**
   * Final calculated value; non-finite values serialize as `"nan"`,
   * `"inf"` or `"-inf"`.
   */
  final_value: _common.NonFiniteF64Wire;
  /**
   * The node's forecast specification (method and parameters) when
   * `source` is `forecast`; `None` for every other source.
   */
  forecast?: _common.ForecastSpec | null;
  /**
   * Formula text (if calculated). Present whenever the node has a
   * formula, including when `source` shows that an explicit value or a
   * forecast took precedence over it.
   */
  formula_text?: string | null;
  /**
   * Node identifier
   */
  node_id: string;
  /**
   * Type of node (Value, Calculated, etc.)
   */
  node_type: _common.NodeType;
  /**
   * Period being explained
   */
  period_id: _common.PeriodId;
  /**
   * Value source selected for the cell under the
   * `Value > Forecast > Formula` precedence: `value` (the explicit value
   * stored on the node), `forecast` or `formula`.
   *
   * Read from the result cell; `None` when no source was selected (a
   * masked or missing cell, or one left unavailable before a source was
   * chosen) and for hand-built results.
   */
  source?: _common.CellSource | null;
  [k: string]: unknown;
}
/**
 * Step in a calculation breakdown.
 */
export interface ExplanationStep {
  /**
   * Component identifier: a node id (e.g. `"revenue"`), a
   * `cs.<component>.<instrument_or_total>` reference, or `lag(<id>, n)` /
   * `shift(<id>, n)` for a reference the formula reads `n` periods back,
   * whose `value` is then the value `n` periods back.
   */
  component: string;
  /**
   * Sign with which the component enters the formula: `"+"` or `"-"`.
   *
   * Set only when the formula is a pure sum/difference of references, in
   * which case the signed step values sum to the explained value; unset
   * for any other formula.
   */
  operation?: string | null;
  /**
   * Value of the component; non-finite values serialize as `"nan"`,
   * `"inf"` or `"-inf"`.
   */
  value: _common.NonFiniteF64Wire;
  [k: string]: unknown;
}
/**
 * A single credit exposure for ECL computation.
 */
export interface Exposure {
  /**
   * Credit-conversion factor applied to [`Self::undrawn`], as a decimal
   * in `[0, 1]`. Required when `undrawn` is positive; may be omitted
   * when nothing is undrawn.
   */
  ccf?: number | null;
  /**
   * Number of consecutive performing periods since last Stage 2/3
   * classification. Used for curing logic. Default `0` (no cure history).
   */
  consecutive_performing_periods?: number;
  /**
   * ISO currency of every amount of the exposure (`ead`, `undrawn`, the
   * `ead_schedule`), echoed on its ECL results. No default: a caller
   * converting from another currency does so before building the exposure.
   */
  currency: _common.Currency;
  /**
   * Current rating label (must match the `PdTermStructure` scale).
   * `None` if the exposure is unrated.
   */
  current_rating?: string | null;
  /**
   * Current days past due (DPD). Used for backstop staging triggers.
   * Default `0` (performing, not past due).
   */
  days_past_due?: number;
  /**
   * Outstanding balance (drawn amount) at the reporting date.
   */
  ead: number;
  /**
   * Optional EAD amortization profile as `(time_years, ead)` knots.
   *
   * When present, the ECL engines evaluate EAD at each bucket midpoint by
   * linear interpolation between knots with flat extrapolation at both
   * ends. When `None`, the constant [`Exposure::ead`] is used for every
   * bucket. Knot times must be strictly increasing, finite, and
   * non-negative; EAD values must be finite and non-negative.
   */
  ead_schedule?: [number, number][] | null;
  /**
   * Effective interest rate (annualized, decimal). Used as the IFRS 9
   * discount rate. Example: 0.05 = 5%.
   */
  eir: number;
  /**
   * Unique identifier for the exposure (instrument ID, facility ID, etc.).
   */
  id: string;
  /**
   * Loss given default (decimal, 0..1). Can be point-in-time or
   * downturn LGD depending on methodology. For credit-impaired exposures,
   * this is the undiscounted fraction lost: recovery at the configured
   * horizon is `(1 - lgd) * ead_at(0)`; the engine discounts recovery once.
   */
  lgd: number;
  /**
   * Rating at origination (initial recognition). Used for SICR delta PD
   * comparison. `None` disables the PD delta trigger.
   */
  origination_rating?: string | null;
  /**
   * Previous reporting period's stage (for migration tracking).
   */
  previous_stage?: Stage | null;
  /**
   * Qualitative flags that can trigger Stage 2 classification.
   * Default: no flags ([`QualitativeFlags::default`]).
   */
  qualitative_flags?: QualitativeFlags;
  /**
   * Remaining maturity in years from reporting date. For revolving
   * facilities, use behavioural maturity.
   */
  remaining_maturity_years: number;
  /**
   * Caller tagging metadata (product type, geography, rating bucket,
   * etc.), passed through unchanged. No staging or ECL calculation reads
   * it, and nothing aggregates by it. Empty vec means "unclassified".
   * Default empty.
   */
  segments?: string[];
  /**
   * Undrawn commitment at the reporting date, in the same currency as
   * [`Self::ead`]. Constant across the horizon (no undrawn schedule).
   * Default `0.0` (fully drawn term loan). EAD is
   * `drawn + undrawn × ccf` via core `EadCalculator`.
   */
  undrawn?: number;
}
/**
 * Qualitative triggers for SICR detection (IFRS 9 B5.5.17) and
 * "unlikely-to-pay" evidence of default (IFRS 9 B5.5.37).
 *
 * These flags represent non-quantitative indicators. SICR flags
 * (`watchlist`, `forbearance`, `adverse_conditions`, `custom`) may
 * trigger a Stage 2 classification. The `default_evidence` flags
 * (`bankruptcy`, `distressed_modification`, `cross_default`,
 * `other_default_evidence`) represent objective evidence of default
 * and should trigger Stage 3 independently of the 90-DPD backstop.
 *
 * Every field may be omitted from the serde document: an omitted flag is
 * off and an omitted list is empty, so `{}` (the [`Default`]) carries no
 * flags. Unknown keys are rejected, so a misspelt flag is an error rather
 * than a silently dropped trigger.
 */
export interface QualitativeFlags {
  /**
   * Significant adverse change in business or financial conditions.
   */
  adverse_conditions?: boolean;
  /**
   * Obligor has filed or is subject to bankruptcy / insolvency
   * proceedings. Non-rebuttable Stage 3 trigger.
   */
  bankruptcy?: boolean;
  /**
   * Cross-default has been triggered on another obligation of the
   * same obligor.
   */
  cross_default?: boolean;
  /**
   * Custom user-defined SICR flags (e.g., sector-specific triggers).
   */
  custom?: string[];
  /**
   * Distressed restructuring / modification with material NPV loss
   * to the lender. IFRS 9 B5.5.37(e) / EBA GL on default.
   */
  distressed_modification?: boolean;
  /**
   * Forbearance or concession granted. Under IFRS 9 forbearance is
   * at minimum a SICR trigger; distressed modifications (deep
   * concessions such as haircut, maturity extension with NPV loss)
   * are tracked separately under `distressed_modification` and
   * trigger Stage 3.
   */
  forbearance?: boolean;
  /**
   * Custom user-defined Stage 3 default-evidence flags.
   */
  other_default_evidence?: string[];
  /**
   * On internal watchlist.
   */
  watchlist?: boolean;
}
/**
 * A frozen plan dated before the target quarter's first earnings release.
 */
export interface FinancialPlan {
  /**
   * Publication date of this plan.
   */
  available: _common.DateWire;
  /**
   * Planned reported earnings.
   */
  ebitda?: number | null;
  /**
   * Planned levered free cash flow.
   */
  free_cash_flow?: number | null;
  /**
   * Original budget or subsequent management forecast.
   */
  kind: ReviewPlanKind;
  /**
   * Fiscal or calendar quarter to compare.
   */
  period: _common.PeriodId;
  /**
   * Planned sales.
   */
  revenue: number;
  /**
   * Planned quantity and price per product.
   */
  sales?: SaleLine[];
  /**
   * Source row or workbook version.
   */
  source: string;
}
/**
 * Borrower quarterly revisions, budgets, forecasts and peer comparisons.
 */
export interface FinancialReviewSpec {
  /**
   * Inclusive publication cutoff by calendar day.
   */
  as_of: _common.DateWire;
  /**
   * Optional minimum acceptable quarter FCF divided by reported EBITDA, as a decimal.
   */
  conversion_floor?: number | null;
  /**
   * Reporting currency. All monetary observations are in major units.
   */
  currency: _common.Currency;
  /**
   * Opening month and day for FY labels. Omit for Gregorian quarters.
   */
  fiscal?: _common.FiscalConfig | null;
  /**
   * Borrower identifier, excluded from its own peer set.
   */
  issuer: string;
  /**
   * Historical filings, including earlier revisions, in any order.
   */
  observations: FinancialObservation[];
  /**
   * Optional sector and revenue screen for quarter-specific peer margins.
   */
  peer_screen?: ReviewPeerScreen | null;
  /**
   * Independently dated original budgets and subsequent forecasts.
   */
  plans?: FinancialPlan[];
}
/**
 * Predeclared peer universe and inclusive size bounds in the reporting currency.
 */
export interface ReviewPeerScreen {
  /**
   * Maximum quarterly revenue.
   */
  maximum_revenue: number;
  /**
   * Minimum quarterly revenue.
   */
  minimum_revenue: number;
  /**
   * Dated membership and reported margin inputs, on the same fiscal calendar.
   */
  peers: ReviewPeer[];
  /**
   * Required sector code, case-sensitive.
   */
  sector: string;
}
/**
 * Forecast accuracy metrics.
 */
export interface ForecastMetrics {
  /**
   * Mean Absolute Error: average of |actual - forecast|
   *
   * Interpretation: Average magnitude of errors in the same units as the data.
   * Lower is better. Not sensitive to outliers.
   */
  mae: _common.NonFiniteF64Wire;
  /**
   * Mean Absolute Percentage Error: average of |actual - forecast| / |actual| × 100
   *
   * Interpretation: Average error as a percentage. Scale-independent.
   * Be cautious when actual values are near zero (can produce extreme values).
   * The implementation treats `actual == 0` as a zero-weight
   * term and excludes that sample from both the numerator and the count;
   * [`ForecastMetrics::mape_effective_n`] records how many samples were
   * used so callers can tell a low MAPE from a MAPE that was computed on
   * very few points. Very small non-zero actuals can still dominate the
   * metric. If `mape_effective_n == 0`, `mape` is `None`; prefer
   * [`ForecastMetrics::smape`] in that case.
   * Lower is better.
   */
  mape?: number | null;
  /**
   * Number of samples that actually contributed to MAPE (i.e. had
   * `actual != 0`). Always `<= n`.
   */
  mape_effective_n: number;
  /**
   * Number of data points used in the calculation
   */
  n: number;
  /**
   * Root Mean Squared Error: sqrt(average((actual - forecast)²))
   *
   * Interpretation: Penalizes larger errors more heavily than MAE.
   * Same units as the data. Always >= MAE.
   * Lower is better.
   */
  rmse: _common.NonFiniteF64Wire;
  /**
   * Symmetric Mean Absolute Percentage Error:
   * `mean( |a - f| / ((|a| + |f|) / 2) ) × 100`.
   *
   * Bounded in `[0, 200]` for available observations. Preferred over MAPE
   * when the actual series contains zeros or near-zeros. Terms whose
   * denominator is exactly zero are skipped. Returns `None` when
   * every denominator is zero.
   */
  smape?: number | null;
  [k: string]: unknown;
}
/**
 * Free rent (concession) window that zeros out rent for `periods` starting at `start`.
 */
export interface FreeRentWindowSpec {
  /**
   * Number of model periods of free rent.
   */
  periods: number;
  /**
   * Period (inclusive) when free rent starts.
   */
  start: _common.PeriodId;
}
/**
 * Outcome of a `goal_seek` solve.
 */
export interface GoalSeekResult {
  /**
   * Target observed in a fresh run at the returned driver.
   */
  achieved_value: _common.AmountOrScalar;
  /**
   * Root tolerance in driver units.
   */
  driver_tolerance: number;
  /**
   * Total statement evaluations, including original admission and fresh verification.
   */
  evaluations: number;
  /**
   * Fingerprint of the market snapshot at the verified solution.
   */
  market_hash: string;
  /**
   * Verified runnable copy when requested.
   */
  model?: _common.FinancialModelSpec | null;
  /**
   * Provenance for the input statement run.
   */
  original_run: _common.RunProvenance;
  /**
   * Achieved target less requested target, in target units.
   */
  residual: _common.AmountOrScalar;
  /**
   * Provenance for the fresh run at the reported typed driver.
   */
  solved_run: _common.RunProvenance;
  /**
   * Exact reported driver in its native units (node units for `Cell` and
   * `Absolute`/`Additive` paths; scalar percentage for `MultiplicativePct`;
   * scalar basis points for `CurveParallelBp`).
   */
  solved_value: _common.AmountOrScalar;
  /**
   * Elected absolute tolerance in target units.
   */
  target_tolerance: _common.AmountOrScalar;
  /**
   * Requested amount or scalar in target units.
   */
  target_value: _common.AmountOrScalar;
}
/**
 * Driver (single cell, forecast path, or parallel rate curve shift), target (cell or horizon min/max), tolerances, and search bounds of a `goal_seek` solve.
 */
export interface GoalSeekSpec {
  /**
   * Market pricing day for all trial and final statement evaluations.
   */
  as_of: _common.DateWire;
  /**
   * Driver varied by the solver (forecast cell, full forecast path, or
   * parallel interest-rate curve shock in basis points).
   */
  driver: GoalSeekDriver;
  /**
   * Finite positive root tolerance in the driver's units.
   */
  driver_tolerance: number;
  /**
   * Budget for the Brent iterations following the bracket check or search.
   */
  max_iterations: number;
  /**
   * Inclusive publication cutoff held fixed throughout the solve.
   */
  observed_through: _common.DateWire;
  /**
   * Selected range or bounded search in the driver dimension.
   */
  search: GoalSeekSearch;
  /**
   * Target cell or horizon extreme (`Min` / `Max`) matched to `target_value`.
   */
  target: GoalSeekTarget;
  /**
   * Absolute residual tolerance in the exact type and units of the target.
   */
  target_tolerance: _common.AmountOrScalar;
  /**
   * Desired amount or scalar, in the target's native units.
   */
  target_value: _common.AmountOrScalar;
  /**
   * Return the validated trial model with the verified driver installed.
   */
  update_model: boolean;
}
/**
 * Who and what stands behind one tranche.
 */
export interface GroupClaim {
  /**
   * Pools pledged to the tranche, in the order they pay it.
   */
  liens?: _common.ClaimLien[];
  /**
   * Borrowers and guarantors, in the order they pay it.
   */
  obligors?: _common.ClaimObligor[];
}
/**
 * One legal entity of a [`RecoveryGroup`].
 */
export interface GroupEntity {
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
 * One collateral pool of a [`RecoveryGroup`].
 */
export interface GroupPool {
  /**
   * Entity that owns the assets.
   */
  entity: string;
  /**
   * Identifier.
   */
  id: string;
}
/**
 * Signed recovery shortfall and nonnegative credit-impaired allowance.
 */
export interface ImpairedEclResult {
  /**
   * Nonnegative reported allowance on the same currency basis.
   */
  allowance: _common.Money;
  /**
   * Present value discount factor at the annual effective original EIR.
   */
  discount_factor: number;
  /**
   * Admitted carrying value, date, rate and source.
   */
  exposure: ImpairedExposure;
  /**
   * Dated recovery cash discounted once to the reporting date.
   */
  present_value_recovery: _common.Money;
  /**
   * Approved estimated cash recovery and its receipt date.
   */
  recovery: RecoveryEvidence;
  /**
   * Carrying amount less discounted recovery before the nonnegative allowance floor.
   */
  signed_shortfall: _common.Money;
  /**
   * Year fraction between the reporting and recovery dates on the elected clock.
   */
  time_to_recovery_years: number;
}
/**
 * Same-currency carrying exposure and annual effective interest policy at the reporting cut.
 */
export interface ImpairedExposure {
  /**
   * Nonnegative carrying value in reporting currency.
   */
  carrying_amount: _common.Money;
  /**
   * Approved source observation or subledger position.
   */
  carrying_amount_source: string;
  /**
   * Elected annual effective original EIR as an exact decimal rate, above -100%.
   */
  effective_interest_rate: _common.DecimalWire;
  /**
   * Exposure identity from the approved reporting population.
   */
  exposure_id: string;
  /**
   * Year-fraction convention used to discount dated recovery cash.
   */
  recovery_day_count: _common.DayCount;
  /**
   * Effective reporting date for the carrying amount and discounting.
   */
  reporting_date: _common.DateWire;
}
/**
 * Dated expected recovery assessed on the same exposure and currency basis.
 */
export interface RecoveryEvidence {
  /**
   * Nonnegative expected cash recovery in the exposure currency.
   */
  amount: _common.Money;
  /**
   * Date when the recovery cash is expected to be received.
   */
  date: _common.DateWire;
  /**
   * Approved recovery estimate or sourced cash-recovery record.
   */
  source_id: string;
}
/**
 * Exact scenario probability and its scoped dated expected recovery.
 */
export interface ImpairedEclScenario {
  /**
   * Unique named economic scenario.
   */
  id: string;
  /**
   * Dated expected recovery for this scenario, or None if unavailable.
   */
  recovery?: RecoveryEvidence | null;
  /**
   * Exact probability in [0, 1].
   */
  weight: _common.DecimalWire;
}
/**
 * Policy of the LBO model check suite.
 *
 * The suite reads standard taxonomy items from the model by id and runs
 * against the same evaluated statement results used for the transaction
 * arithmetic, so the report and the returns describe one evaluation.
 */
export interface LboCheckPolicies {
  /**
   * Policy of the leverage and coverage checks. Its `config` must equal
   * the three-statement policy's.
   */
  credit?: CreditPolicy;
  /**
   * Policy of the three-statement checks: dated openings and comparison
   * policy.
   */
  three_statement?: ThreeStatementPolicy;
}
/**
 * Policy of [`three_statement_checks`](super::suites::three_statement_checks).
 *
 * The suite reads its line items from the model by taxonomy id; nothing
 * here names a node. Unknown JSON keys are rejected.
 */
export interface ThreeStatementPolicy {
  /**
   * Comparison and reporting policy of the suite. Identities are compared
   * exactly unless a tolerance is stated here.
   */
  config?: _common.CheckConfig;
  /**
   * Opening cash at the start of the model's first period. The cash
   * roll-forward is unevaluated without it.
   */
  opening_cash?: _common.DatedOpening | null;
  /**
   * Dividends payable at the start of the model's first period. When the
   * model has `dividends_payable`, the dividend reconciliation does not
   * compare the first period without it.
   */
  opening_dividends_payable?: _common.DatedOpening | null;
  /**
   * Opening retained earnings at the start of the model's first period.
   * The retained-earnings reconciliation is unevaluated without it.
   */
  opening_retained_earnings?: _common.DatedOpening | null;
}
/**
 * Actual closing proceeds and contractual opening face.
 */
export interface LboDebtFunding {
  /**
   * Actual cash proceeds credited at closing, in transaction currency.
   */
  cash_proceeds: _common.Money;
  /**
   * Unique identity matching the source debt instrument.
   */
  name: string;
  /**
   * Contractual face outstanding immediately after closing.
   */
  opening_face: _common.Money;
}
/**
 * Matched earnings basis and purchase or exit multiple.
 */
export interface LboEarnings {
  /**
   * Earnings dimension matched to the multiple's convention.
   */
  basis: LboEarningsBasis;
  /**
   * Price divided by earnings, in positive multiple turns.
   */
  multiple: _common.DecimalWire;
  /**
   * Exact node name supplying the elected earnings amount in transaction currency.
   */
  node: string;
  /**
   * Statement period the earnings are read from. At entry, an actual
   * period whose last day is on or before the entry date: the deal may
   * close any time after the accounts it is priced on, and no limit is
   * set on that gap. At exit, the projected period whose last day is the
   * exit date.
   */
  period: _common.PeriodId;
}
/**
 * Signed exit equity and available sized and funded returns.
 */
export interface LboExitBridge {
  /**
   * Enterprise value less debt and claims, before the equity option floor.
   */
  common_equity_residual: _common.Money;
  /**
   * Enterprise value at the elected exit date.
   */
  enterprise_value: _common.Money;
  /**
   * Annualized ACT/365F sponsor XIRR on actual funded sponsor cash when the
   * commitment reconciles transaction uses (`funding_gap == 0`), or `None`
   * otherwise.
   */
  funded_irr?: number | null;
  /**
   * Proceeds (including any elected interim distributions) over actual cash
   * only when the commitment reconciles the uses.
   */
  funded_moic?: number | null;
  /**
   * Debt less admitted cash at exit, which may be negative.
   */
  net_debt: _common.Money;
  /**
   * Other signed claims deducted ahead of common equity.
   */
  other_claims: _common.Money;
  /**
   * Annualized ACT/365F sponsor XIRR on implied required sponsor cash
   * (including dated interim distributions and exit proceeds), or `None` on
   * nonpositive required cash, total wipeout with no inflows, or undated bridges.
   */
  sized_irr?: number | null;
  /**
   * Proceeds (including any elected interim distributions) over implied
   * required cash, when required cash is positive.
   */
  sized_moic?: number | null;
  /**
   * Common equity distribution floored at zero.
   */
  sponsor_proceeds: _common.Money;
}
/**
 * Dated closing cash sources and uses.
 */
export interface LboFunding {
  /**
   * Purchase consideration and refinancing election.
   */
  acquisition: LboAcquisition;
  /**
   * Separate nonnegative credit against otherwise required closing uses.
   */
  closing_credits: _common.Money;
  /**
   * Effective investment and refinancing date.
   */
  date: _common.DateWire;
  /**
   * Admitted cash debt sources and their separately identified opening face.
   */
  debt: LboDebtFunding[];
  /**
   * Actual sponsor cash committed at entry, or absent for a sizing case.
   */
  sponsor_commitment?: _common.Money | null;
  /**
   * Nonnegative adviser, financing, and transaction expenses paid at close.
   */
  transaction_fees: _common.Money;
}
/**
 * Reconciled funding gap and identified debt proportions.
 */
export interface LboFundingResult {
  /**
   * Total transaction cash uses after separately authored credits.
   */
  cash_uses: _common.Money;
  /**
   * Total explicitly committed cash sources when a sponsor commitment is supplied.
   */
  committed_cash_sources?: _common.Money | null;
  /**
   * Cash proceeds from all admitted debt sources.
   */
  debt_cash_proceeds: _common.Money;
  /**
   * Uses less committed cash sources. A positive amount is a shortage.
   */
  funding_gap?: _common.Money | null;
  /**
   * Contractual face outstanding at entry, separate from proceeds.
   */
  opening_debt_face: _common.Money;
  /**
   * Uses less debt cash proceeds, before applying sponsor cash.
   */
  required_sponsor_cash: _common.Money;
  [k: string]: unknown;
}
/**
 * Optional statement check suite and its effect on the LBO qualification.
 */
export interface LboQualification {
  /**
   * Require a passing suite before publishing a funded return.
   */
  required: boolean;
  /**
   * Checks run on the same statement result used for the transaction.
   */
  suite: LboCheckSuite;
}
/**
 * Acquisition and exit dates, recognized funding and projected exit assumptions.
 */
export interface LboRequest {
  /**
   * Optional report and decision policy for statement checks.
   */
  checks?: LboQualification | null;
  /**
   * Valuation date, reporting currency and entry observation cut.
   */
  cut: StatementValuationCut;
  /**
   * Earnings basis and matching purchase multiple at entry. The period
   * is the latest actual accounts the deal is priced on: it closed on or
   * before the entry date (`cut.as_of`) and its figures were published
   * by `cut.observed_through`.
   */
  entry: LboEarnings;
  /**
   * Projected earnings basis and exit multiple at the elected exit date.
   * The exit equity bridge reads the projected closing debt, measured as
   * financing face, from the standard item `total_debt` and the eligible
   * cash from `cash`, both at the exit period.
   */
  exit: LboEarnings;
  /**
   * Exact projected non-debt claims or selling costs payable ahead of equity.
   */
  exit_claims_node?: string | null;
  /**
   * Exit date in the verified projected statement.
   */
  exit_valuation_date: _common.DateWire;
  /**
   * Date, actual closing uses and named admissible cash sources.
   */
  funding: LboFunding;
  /**
   * When `true`, read dated interim sponsor equity distributions from the
   * evaluated capital-structure waterfall (`cs_cashflows.equity_distribution`).
   * The entry date must then be the last day of a period, because a
   * waterfall distribution is a whole period's cash.
   * Mutually exclusive with `interim_distributions_node`.
   */
  include_waterfall_equity_distributions?: boolean;
  /**
   * Optional statement node holding dated interim sponsor equity distributions
   * (nonnegative monetary inflows between `entry_date` and `exit_valuation_date`).
   * Each period's amount is one flow dated at the period's last day; a
   * period that closes after `cut.as_of` and on or before the exit date
   * counts in full, so the node must hold only what the sponsor receives
   * after entry.
   * Mutually exclusive with `include_waterfall_equity_distributions`.
   */
  interim_distributions_node?: string | null;
}
/**
 * Reconciled sources and uses and qualified sponsor returns.
 */
export interface LboResult {
  /**
   * Verdict and evidence from the elected statement checks.
   */
  checks?: _common.CheckReport | null;
  /**
   * Effective closing date used for the initial funding bridge.
   */
  entry_date: _common.DateWire;
  /**
   * Resolved reported entry earnings in the transaction currency.
   */
  entry_earnings: _common.Money;
  /**
   * Entry enterprise value from the elected purchase multiple.
   */
  entry_enterprise_value: _common.Money;
  /**
   * Signed exit residual and applicable sponsor returns.
   */
  exit: LboExitBridge;
  /**
   * Projected earnings in the same currency.
   */
  exit_earnings: _common.Money;
  /**
   * Projected exit date used for the common-equity bridge.
   */
  exit_valuation_date: _common.DateWire;
  /**
   * Reconciled initial uses, cash proceeds, opening face and funding gap.
   */
  funding: LboFundingResult;
  /**
   * Accepted statement run for all financial inputs and checks.
   */
  run: _common.RunProvenance;
}
/**
 * Richer lease spec for rent roll generation: - rent steps (explicit bumps) - arbitrary free-rent windows - optional renewal with downtime + probability
 */
export interface LeaseSpec {
  /**
   * Base rent per period at `start`.
   */
  base_rent: number;
  /**
   * Last period (inclusive) of the initial term. `None` means through model end (no renewal modeling).
   */
  end?: _common.PeriodId | null;
  /**
   * Number of free rent periods from `start`.
   */
  free_rent_periods?: number;
  /**
   * Additional free rent windows (beyond the initial `free_rent_periods`).
   */
  free_rent_windows?: FreeRentWindowSpec[];
  /**
   * Convention for compounding `growth_rate`.
   *
   * Defaults to [`LeaseGrowthConvention::AnnualEscalator`]. Set
   * [`LeaseGrowthConvention::PerPeriod`] explicitly for per-period
   * compounding.
   */
  growth_convention?: LeaseGrowthConvention;
  /**
   * Growth rate applied per period or annually (depending on `growth_convention`)
   * within a rent segment (between steps).
   */
  growth_rate?: number;
  /**
   * Base id used to derive node ids:
   * `{node_id}.pgi`, `{node_id}.free_rent`, `{node_id}.vacancy_loss`, `{node_id}.effective_rent`.
   */
  node_id: string;
  /**
   * Occupancy factor in `0..=1` applied to non-free contractual rent.
   */
  occupancy?: number;
  /**
   * Optional renewal modeling after `end`.
   */
  renewal?: RenewalSpec | null;
  /**
   * Rent steps that reset rent levels at their start periods.
   */
  rent_steps?: RentStepSpec[];
  /**
   * First period (inclusive) when the lease is active.
   */
  start: _common.PeriodId;
}
/**
 * Renewal specification for a lease.
 *
 * This is modeled in an **expected value** sense via `probability`.
 */
export interface RenewalSpec {
  /**
   * Downtime (no rent) after the initial term ends.
   */
  downtime_periods?: number;
  /**
   * Free rent periods at renewal start.
   */
  free_rent_periods?: number;
  /**
   * Probability of renewal in `0..=1`.
   */
  probability: number;
  /**
   * Rent multiplier applied to the last contractual rent of the initial term.
   *
   * Example: `1.05` means renewal starts at +5% vs prior rent level.
   */
  rent_factor?: number;
  /**
   * Renewal term length in model periods.
   */
  term_periods: number;
}
/**
 * Rent step that resets the base rent starting at `start` (inclusive).
 *
 * The lease `growth_rate` then applies from this step forward until the next step.
 */
export interface RentStepSpec {
  /**
   * Rent per model period starting at `start`.
   */
  rent: number;
  /**
   * Period (inclusive) when this rent level becomes effective.
   */
  start: _common.PeriodId;
}
/**
 * Generated node identifiers for a leveraged cash-tax schedule.
 */
export interface LeveragedTaxNodes {
  /**
   * Cash income taxes payable (`taxable_income * statutory_tax_rate`).
   */
  cash_taxes: string;
  /**
   * Total interest deducted for tax purposes in the period.
   */
  deductible_interest: string;
  /**
   * Current-period interest expense disallowed above the §163(j) cap.
   */
  disallowed_interest_added: string;
  /**
   * Beginning disallowed-interest carryforward balance.
   */
  disallowed_interest_beg: string;
  /**
   * Ending disallowed-interest carryforward balance (`beg + added - utilized`).
   */
  disallowed_interest_end: string;
  /**
   * Prior disallowed-interest carryforward utilized against excess cap headroom.
   */
  disallowed_interest_utilized: string;
  /**
   * Pre-NOL tax-basis earnings before taxes (`ebit - deductible_interest`).
   */
  ebt_before_nol: string;
  /**
   * Period §163(j) interest deductibility ceiling (`max(ati, 0) * interest_limit_fraction`).
   */
  interest_deduction_cap: string;
  /**
   * Beginning NOL carryforward balance.
   */
  nol_beg: string;
  /**
   * Ending NOL carryforward balance (`beg + generated - utilized`).
   */
  nol_end: string;
  /**
   * New NOL generated when `ebt_before_nol < 0` (positive balance addition).
   */
  nol_generated: string;
  /**
   * NOL carryforward utilized against positive `ebt_before_nol`, capped by
   * `nol_utilization_cap_fraction`.
   */
  nol_utilized: string;
  /**
   * Final positive taxable income after NOL utilization.
   */
  taxable_income: string;
}
/**
 * IRC 163(j) interest-limitation and NOL carryforward cash-tax schedule configuration.
 */
export interface LeveragedTaxSpec {
  /**
   * Statement node ID holding Adjusted Taxable Income (ATI) used as the base
   * for the §163(j) interest deductibility cap (e.g., `"ebitda"` or `"ebit"`).
   */
  ati_node: string;
  /**
   * Statement node ID holding operating income (EBIT) before interest expense.
   */
  ebit_node: string;
  /**
   * Statement node ID holding total tax-relevant interest expense (positive outflow).
   */
  interest_expense_node: string;
  /**
   * Maximum deductible interest as a decimal share of positive ATI
   * (e.g., `0.30` for 30% under US IRC §163(j); must lie in `[0.0, 1.0]`).
   */
  interest_limit_fraction?: number;
  /**
   * Maximum decimal share of positive pre-NOL taxable income offsettable by
   * NOL carryforwards (e.g., `0.80` for 80% under post-TCJA US IRC §172;
   * must lie in `[0.0, 1.0]`).
   */
  nol_utilization_cap_fraction?: number;
  /**
   * Optional opening disallowed-interest carryforward entering the first
   * model period, in the same currency or scalar unit as `interest_expense_node`.
   * Defaults to zero when `None`.
   */
  opening_disallowed_interest?: _common.AmountOrScalar | null;
  /**
   * Optional opening NOL carryforward entering the first model period, in
   * the same currency or scalar unit as `ebit_node`. Defaults to zero when `None`.
   */
  opening_nol?: _common.AmountOrScalar | null;
  /**
   * Optional node-ID prefix for multi-entity schedules. When `None`,
   * standard unprefixed IDs (`cash_taxes`, `taxable_income`, `nol_end`, ...)
   * are generated.
   */
  prefix?: string | null;
  /**
   * Statutory cash income tax rate in decimal form (e.g., `0.21` for 21%;
   * must lie in `[0.0, 1.0]`).
   */
  statutory_tax_rate: number;
}
/**
 * Management fee specification.
 */
export interface ManagementFeeSpec {
  /**
   * Fee base for calculation.
   */
  base?: ManagementFeeBase;
  /**
   * Management fee rate as a decimal fraction (e.g., 0.03 for 3%).
   */
  rate: number;
}
/**
 * Parallel interest-rate curve shift applied inside a [`ScenarioDefinition`].
 */
export interface MarketRateShock {
  /**
   * Curve identifier in the supplied [`MarketContext`] (e.g., `"USD-SOFR-3M"`).
   */
  curve_id: string;
  /**
   * Whether the curve is a forward or discount curve.
   */
  curve_kind: RateShockCurveKind;
  /**
   * Parallel shift in basis points (`100.0` = +100 bp = +1.00%).
   */
  shift_bp: number;
}
/**
 * A dated change of the grade by whole notches.
 */
export interface NotchAdjustment {
  /**
   * Date of the decision.
   */
  date: _common.DateWire;
  /**
   * Name of the template's [`NotchRule`].
   */
  name: string;
  /**
   * Notches, positive to raise the grade.
   */
  notches: number;
  /**
   * Why, never blank.
   */
  rationale: string;
}
/**
 * One notch adjustment a [`ScorecardTemplate`] allows.
 */
export interface NotchRule {
  /**
   * Most notches it may lower the grade.
   */
  max_down: number;
  /**
   * Most notches it may raise the grade.
   */
  max_up: number;
  /**
   * Name, unique in the template.
   */
  name: string;
}
/**
 * Parameter to vary in sensitivity analysis.
 *
 * The wire form carries `target` plus exactly one of `perturbations` (direct
 * shock values in the target's units) or `pct_range` (relative percent moves
 * of a single cell's nonzero `base_value`). Serialization preserves the choice
 * so every run can check the base against the evaluated model.
 */
export interface ParameterSpec {
  /**
   * Cell level in node units. Required, finite, nonzero and checked against
   * the evaluated cell for `pct_range`. Defaults to zero for direct shocks.
   */
  base_value?: number;
  /**
   * Single-cell relative moves (`10.0` is a 10% increase), each converted
   * as `base_value * (1 + pct / 100)`. Mutually exclusive with `perturbations`.
   */
  pct_range?: number[] | null;
  /**
   * Absolute cell levels, forecast shifts in the selected mode's units,
   * or parallel curve shifts in basis points. Give exactly one of
   * `perturbations` and `pct_range`.
   */
  perturbations?: number[] | null;
  /**
   * Target varied by this parameter.
   */
  target: SensitivityTarget;
}
/**
 * Criteria for filtering companies into a peer set.
 */
export interface PeerFilter {
  /**
   * ISO country codes to include (meta key: "country").
   */
  countries?: string[];
  /**
   * Excluded attribute tags (none may be present).
   */
  excluded_tags?: string[];
  /**
   * GICS industry codes to include (meta key: "gics_industry").
   */
  gics_industries?: string[];
  /**
   * GICS sector codes to include (meta key: "gics_sector").
   */
  gics_sectors?: string[];
  /**
   * Market cap ceiling (inclusive).
   */
  market_cap_max?: number | null;
  /**
   * Market cap floor (inclusive).
   */
  market_cap_min?: number | null;
  /**
   * Credit rating bands to include (meta key: "rating").
   */
  ratings?: string[];
  /**
   * Required attribute tags (all must be present).
   */
  required_tags?: string[];
  /**
   * Arbitrary attribute selector strings (uses `Attributes::matches_selector`).
   */
  selectors?: string[];
}
/**
 * A set of comparable companies with their metrics.
 */
export interface PeerSet {
  /**
   * Peer companies in the comparison set.
   */
  peers: CompanyMetrics[];
  /**
   * Period basis for all metrics in this set.
   */
  period_basis: PeriodBasis;
  /**
   * The subject company being evaluated.
   */
  subject: CompanyMetrics;
  [k: string]: unknown;
}
/**
 * Standard node ids for a full property operating statement template.
 */
export interface PropertyTemplateNodes {
  /**
   * Total CapEx node id.
   */
  capex_total_node?: string;
  /**
   * Effective gross income (EGI) node id.
   */
  egi_node?: string;
  /**
   * Management fee node id (if configured).
   */
  management_fee_node?: string;
  /**
   * Net cash flow (NCF) node id: `noi - capex_total`.
   */
  ncf_node?: string;
  /**
   * Net operating income (NOI) node id.
   */
  noi_node?: string;
  /**
   * Total operating expenses node id (includes management fee if enabled).
   */
  opex_total_node?: string;
  /**
   * Total other income node id.
   */
  other_income_total_node?: string;
  /**
   * Rent roll output nodes (PGI/free rent/vacancy/effective rent).
   */
  rent_roll?: RentRollOutputNodes;
}
/**
 * Standard output node ids for a rent roll.
 *
 * The richer rent-roll helper also emits fixed transparency nodes
 * `vacancy_loss_physical` and `renewal_prob_loss` in addition to these
 * configurable aggregate outputs.
 */
export interface RentRollOutputNodes {
  /**
   * Total free rent concessions.
   */
  free_rent_node: string;
  /**
   * Total effective rent (EGI rent component): `rent_pgi - free_rent - vacancy_loss`.
   */
  rent_effective_node: string;
  /**
   * Total contractual rent (PGI) from all leases.
   */
  rent_pgi_node: string;
  /**
   * Total vacancy loss (includes occupancy and renewal probability effects).
   */
  vacancy_loss_node: string;
}
/**
 * Recovery allocation results for a single valuation case.
 */
export interface RecoveryCaseResult {
  /**
   * Restructuring and professional fees deducted (`enterprise_value * admin_cost_fraction`).
   * In a group each entity bears the fraction of its own value, pools included,
   * up to the assets it has.
   */
  admin_costs: _common.Money;
  /**
   * Valuation case label.
   */
  case_name: string;
  /**
   * Net value distributed down the waterfall (`max(0, enterprise_value - admin_costs + eligible_cash)`).
   */
  distributable_value: _common.Money;
  /**
   * Estate cash added to distributable value (including retained revolver
   * draws under `FullDrawCashRetained`).
   */
  eligible_cash: _common.Money;
  /**
   * Reorganization enterprise value before fees and cash.
   */
  enterprise_value: _common.Money;
  /**
   * Payments by pool, entity and intercompany loan. Absent for one company.
   */
  entity_recovery?: _common.EntityRecovery | null;
  /**
   * Identifiers of all fulcrum tranches (`0 < recovered < claim`).
   */
  fulcrum_tranche_ids: string[];
  /**
   * Residual value left for common equity (`distributable_value - total_recovered`).
   */
  residual_equity_value: _common.Money;
  /**
   * Group that was solved, ready for
   * [`lme_recovery`](finstack_quant_models::credit::lme_recovery::lme_recovery).
   * Absent for one company.
   */
  structure?: _common.RecoveryStructure | null;
  /**
   * Sum of default claims across all tranches.
   */
  total_claims: _common.Money;
  /**
   * Sum of recoveries across all tranches.
   */
  total_recovered: _common.Money;
  /**
   * Aggregate debt recovery fraction (`total_recovered / total_claims`);
   * `None` when `total_claims == 0`.
   */
  total_recovery_fraction?: number | null;
  /**
   * Per-tranche recoveries in seniority and declaration order.
   */
  tranches: TrancheRecovery[];
}
/**
 * One tranche's recovery outcome under one valuation case.
 */
export interface TrancheRecovery {
  /**
   * Attachment multiple (`attachment_amount / ltm_ebitda`).
   */
  attachment_multiple?: number | null;
  /**
   * Default claim sized for this tranche.
   */
  claim: _common.Money;
  /**
   * Detachment multiple (`detachment_amount / ltm_ebitda`).
   */
  detachment_multiple?: number | null;
  /**
   * Signed value cushion above full recovery of this class
   * (`distributable_value - detachment_amount`). Positive values indicate
   * residual value below this class; negative values indicate the value
   * deficit to par recovery.
   */
  equity_cushion_before_impairment: _common.Money;
  /**
   * Tranche identifier.
   */
  id: string;
  /**
   * `true` when the tranche is partially impaired (`0 < recovered < claim`),
   * identifying the fulcrum security.
   */
  is_fulcrum: boolean;
  /**
   * Instrument or claim kind.
   */
  kind: DebtInstrumentKind;
  /**
   * Optional payment-class label.
   */
  payment_class?: string | null;
  /**
   * Seniority rank (`0` is most senior).
   */
  rank: number;
  /**
   * Value recovered under strict absolute priority (APR).
   */
  recovered: _common.Money;
  /**
   * `recovered / claim` as a decimal in `[0, 1]` (`None` when `claim == 0`).
   */
  recovery_fraction?: number | null;
  /**
   * Unrecovered deficiency (`claim - recovered`).
   */
  shortfall: _common.Money;
}
/**
 * Legal entities behind a borrower's debt.
 *
 * Claim amounts come from the model and values from each case, so the group
 * holds only who owes, owns and secures what.
 */
export interface RecoveryGroup {
  /**
   * Entity that holds the estate cash.
   */
  cash_entity: string;
  /**
   * Liens and obligors of every tranche of the capital structure, by tranche id.
   */
  claims: {
    [k: string]: GroupClaim;
  };
  /**
   * Legal entities.
   *
   * @minItems 1
   */
  entities: [GroupEntity, ...GroupEntity[]];
  /**
   * Loans between the entities.
   */
  intercompany?: _common.IntercompanyClaim[];
  /**
   * Collateral pools.
   */
  pools?: GroupPool[];
}
/**
 * Default claim sizing, attachment/detachment points, and optional market
 * creation metrics for one tranche in a [`RecoveryWaterfallReport`].
 *
 * Amounts are rounded to the minor unit. Attachment and creation figures rank the
 * whole debt by payment class; a [`RecoveryGroup`] does not change them.
 */
export interface RecoveryTrancheClaim {
  /**
   * Accrued interest plus interest arrears added to the claim (zero when
   * `include_accrued_interest` is `false` or for off-instrument claims).
   */
  accrued_claim: _common.Money;
  /**
   * Sum of `total_claim` across all ranks strictly senior to `rank`.
   */
  attachment_amount: _common.Money;
  /**
   * `attachment_amount / ltm_ebitda` in turns (`None` if LTM EBITDA is
   * unavailable or not positive).
   */
  attachment_multiple?: number | null;
  /**
   * Reporting-currency principal balance from [`capital_structure_summary`].
   */
  balance: _common.Money;
  /**
   * Sum of `total_claim` across `rank` and all ranks senior to it.
   */
  detachment_amount: _common.Money;
  /**
   * `detachment_amount / ltm_ebitda` in turns (`None` if LTM EBITDA is
   * unavailable or not positive).
   */
  detachment_multiple?: number | null;
  /**
   * Tranche identifier.
   */
  id: string;
  /**
   * Implied enterprise-value creation multiple when acquiring this class at
   * market price: `(senior_claims_at_par + class_at_market - estate_cash) / ltm_ebitda`.
   * `None` without a market price or positive LTM EBITDA.
   */
  implied_creation_multiple?: number | null;
  /**
   * Instrument or claim kind.
   */
  kind: DebtInstrumentKind;
  /**
   * Supplied secondary-market trading price in `% of par`, if provided.
   */
  market_price_pct?: number | null;
  /**
   * Implied market value of the claim (`total_claim * market_price_pct / 100`).
   */
  market_value?: _common.Money | null;
  /**
   * Optional payment-class label.
   */
  payment_class?: string | null;
  /**
   * Seniority rank (`0` is most senior).
   */
  rank: number;
  /**
   * Additional default revolver draw added to the claim per
   * `revolver_default_draw`.
   */
  revolver_draw_claim: _common.Money;
  /**
   * Total default claim (`balance + accrued_claim + revolver_draw_claim`).
   */
  total_claim: _common.Money;
}
/**
 * One reorganization valuation scenario in a [`RecoveryWaterfallSpec`].
 */
export interface RecoveryValuationCase {
  /**
   * Unique case label (e.g., `"downside_4x"`, `"base_6x"`).
   */
  name: string;
  /**
   * Reorganization enterprise value input for this case.
   */
  valuation: ValuationInput;
}
/**
 * Absolute-priority tranche recovery waterfall across valuation cases with fulcrum detection and market-implied creation multiples.
 */
export interface RecoveryWaterfallReport {
  /**
   * Reporting period.
   */
  as_of: _common.PeriodId;
  /**
   * Evaluated recovery waterfall per valuation case, in input order.
   */
  cases: RecoveryCaseResult[];
  /**
   * Sized default claims and structural attachment/detachment points.
   */
  claims: RecoveryTrancheClaim[];
  /**
   * Reporting currency for every monetary value in the report.
   */
  currency: _common.Currency;
  /**
   * LTM EBITDA from the underlying capital-structure summary.
   */
  ltm_ebitda?: _common.Money | null;
}
/**
 * Enterprise-value and EBITDA-multiple recovery waterfall specification with revolver draw, admin cost, and market price assumptions.
 */
export interface RecoveryWaterfallSpec {
  /**
   * Restructuring and professional fees as a decimal fraction of enterprise
   * value in `[0.0, 1.0)` (default `0.0`, e.g., `0.05` = 5% admin costs).
   */
  admin_cost_fraction?: number;
  /**
   * Non-empty list of reorganization enterprise valuation cases to evaluate.
   */
  cases: RecoveryValuationCase[];
  /**
   * Legal entities behind the debt. Without them the borrower is one company
   * that pays its tranches by payment-class rank. With them every case is
   * [`ValuationInput::GroupValues`], and ranks come from the group.
   */
  group?: RecoveryGroup | null;
  /**
   * Whether `accrued_interest + interest_arrears` from `cs_cashflows` at the
   * reporting period are added to each modeled instrument's default claim
   * (default `false`).
   */
  include_accrued_interest?: boolean;
  /**
   * Whether estate cash (`summary_config.cash_node`) is added to
   * distributable value (default `true`).
   */
  include_cash?: boolean;
  /**
   * Optional secondary-market trading prices by tranche identifier as a
   * percentage of par (`82.5` means 82.5 cents on the dollar). Used to
   * compute market values and implied enterprise-value creation multiples.
   */
  market_prices_pct?: {
    [k: string]: number;
  };
  /**
   * Policy governing undrawn revolving-credit draws at default (default
   * [`RevolverDefaultDrawPolicy::DrawnOnly`]).
   */
  revolver_default_draw?: RevolverDefaultDrawPolicy;
  /**
   * Capital-structure summary configuration defining the reporting period,
   * EBITDA node, optional cash node, optional reporting currency, and any
   * off-instrument debt-like claims.
   */
  summary_config: CapitalStructureSummaryConfig;
}
/**
 * OLS regression result for fair-value estimation.
 */
export interface RegressionResult {
  /**
   * Fitted (fair) value for the subject.
   */
  fitted_value: number;
  /**
   * Intercept (alpha).
   */
  intercept: number;
  /**
   * Number of observations used.
   */
  n: number;
  /**
   * R-squared goodness of fit.
   */
  r_squared: number;
  /**
   * Residual: actual - fitted. Positive = cheap, negative = rich.
   */
  residual: number;
  /**
   * Slope coefficient (beta).
   */
  slope: number;
  [k: string]: unknown;
}
/**
 * One company's row in the comps table.
 */
export interface RelativeValueCompany {
  /**
   * Company identifier.
   */
  id: CompanyId;
  /**
   * Whether this row is the subject.
   */
  is_subject: boolean;
  /**
   * One value per configured multiple, in config order; `None` when an input
   * is missing, the denominator is not positive or the value is non-finite.
   */
  values: (number | null)[];
}
/**
 * One configured scoring dimension, used by the composite or not.
 */
export interface RelativeValueDimension {
  /**
   * Rich/cheap sign convention of the Y metric.
   */
  direction: ScoreDirection;
  /**
   * Why the composite leaves this dimension out; `None` when it is used.
   */
  excluded_reason?: DimensionExclusion | null;
  /**
   * Dimension label.
   */
  label: string;
  /**
   * Statistics of Y over every peer that has it, including peers missing X;
   * `None` when no peer has it.
   */
  peer_stats?: PeerStats | null;
  /**
   * Share of those peer Y values at or below the subject's, from 0 to 1.
   */
  percentile?: number | null;
  /**
   * Regression scatter: the subject first when it has both metrics, then
   * every peer with both metrics in universe order. Empty without an X
   * extractor.
   */
  points: RelativeValuePoint[];
  /**
   * Fit of Y on X over the peers that have both, evaluated at the subject:
   * `fitted_value` is the subject's fitted Y and `residual` its actual less
   * fitted, in Y units. `None` without an X extractor, without both subject
   * metrics, or when it cannot be fitted. It can be present on an excluded
   * dimension.
   */
  regression?: RegressionResult | null;
  /**
   * What this dimension contributes to the composite, positive meaning cheap:
   * the standardized regression residual, or the z-score without an X
   * extractor, with the sign set by `direction`. `None` when excluded.
   */
  signal?: number | null;
  /**
   * Subject's X metric; `None` without an X extractor or when missing or
   * non-finite.
   */
  subject_x?: number | null;
  /**
   * Subject's Y metric; `None` when missing or non-finite.
   */
  subject_y?: number | null;
  /**
   * Configured weight, not normalized.
   */
  weight: number;
  /**
   * X metric extractor; `None` for a dimension scored on its peer
   * distribution.
   */
  x?: MetricExtractor | null;
  /**
   * Y metric extractor.
   */
  y: MetricExtractor;
  /**
   * Subject's raw z-score within those peer Y values, before the direction
   * convention is applied.
   */
  z_score?: number | null;
}
/**
 * One company on a dimension's regression scatter.
 */
export interface RelativeValuePoint {
  /**
   * Company identifier.
   */
  company_id: CompanyId;
  /**
   * `intercept + slope * x` of the dimension's regression; `None` without a
   * regression.
   */
  fitted_y?: number | null;
  /**
   * Whether this point is the subject's.
   */
  is_subject: boolean;
  /**
   * X metric.
   */
  x: number;
  /**
   * Y metric.
   */
  y: number;
}
/**
 * One column of the comps table, summarised over the peers.
 */
export interface RelativeValueMultiple {
  /**
   * The multiple.
   */
  multiple: Multiple;
  /**
   * Statistics of the peers' computable values; `None` when no peer has one.
   */
  peer_stats?: PeerStats | null;
  /**
   * Share of those peer values at or below the subject's, from 0 to 1;
   * `None` without a subject value or peer values.
   */
  percentile?: number | null;
  /**
   * Subject's value; `None` when it cannot be computed.
   */
  subject_value?: number | null;
  /**
   * Subject's z-score within those peer values; `None` without a subject
   * value, with fewer than two peer values or when they do not differ.
   */
  z_score?: number | null;
}
/**
 * Comps table, peer statistics, regression scatter and composite rich/cheap score of a subject against its filtered peers.
 */
export interface RelativeValueReport {
  /**
   * Comps table: the subject first, then the peers in universe order.
   */
  companies: RelativeValueCompany[];
  /**
   * Result of [`score_relative_value`] over the same peers and dimensions;
   * `None` when `composite_excluded_reason` is set.
   */
  composite?: RelativeValueResult | null;
  /**
   * Why there is no composite; `None` when there is one.
   */
  composite_excluded_reason?: CompositeExclusion | null;
  /**
   * One entry per configured dimension, in config order, including excluded
   * ones.
   */
  dimensions: RelativeValueDimension[];
  /**
   * Universe members the filter dropped, not counting the subject.
   */
  excluded_count: number;
  /**
   * One entry per configured multiple, in config order.
   */
  multiples: RelativeValueMultiple[];
  /**
   * Number of peers, excluding the subject.
   */
  peer_count: number;
  /**
   * Period basis from the config.
   */
  period_basis: PeriodBasis;
  /**
   * Subject company identifier.
   */
  subject_id: CompanyId;
}
/**
 * Composite relative value result.
 */
export interface RelativeValueResult {
  /**
   * Company being scored.
   */
  company_id: CompanyId;
  /**
   * Composite rich/cheap score.
   *
   * Positive = cheap (trading below fair value across dimensions).
   * Negative = rich (trading above fair value).
   * Magnitude indicates conviction (bounded by number of dimensions
   * and their weights).
   */
  composite_score: number;
  /**
   * Confidence in the composite score (average R-squared across
   * regression-based dimensions, weighted by dimension weight).
   */
  confidence: number;
  /**
   * Per-dimension decomposition.
   */
  dimensions: DimensionScore[];
  /**
   * Number of peers used in the analysis.
   */
  peer_count: number;
  [k: string]: unknown;
}
/**
 * Peer filter, period basis, scoring dimensions and multiple columns for a relative value report.
 */
export interface RelativeValueReportConfig {
  /**
   * Scoring dimensions, in the order the report returns them. May be empty
   * when `multiples` is not.
   */
  dimensions: ScoringDimension[];
  /**
   * Screen applied to the universe. Omitted, every other company is a peer.
   * Any [`PeerFilter`] field may be omitted, meaning no constraint on it; an
   * unknown field is rejected.
   */
  filter?: PeerFilter;
  /**
   * Columns of the comps table, in the order the report returns them. May be
   * empty when `dimensions` is not.
   */
  multiples: Multiple[];
  /**
   * Period basis the supplied metrics are stated on. It labels the report;
   * the metrics are used as given.
   */
  period_basis: PeriodBasis;
}
/**
 * Configuration for a single rich/cheap scoring dimension.
 */
export interface ScoringDimension {
  /**
   * Rich/cheap sign convention for the Y metric (default:
   * [`ScoreDirection::HigherIsCheap`], i.e. spread-like).
   */
  direction?: ScoreDirection;
  /**
   * Human-readable label (e.g., "Spread vs Leverage").
   */
  label: string;
  /**
   * Finite, non-negative relative weight in the composite score; zero disables it.
   */
  weight: number;
  /**
   * Optional explanatory metric for single-factor regression.
   * Omit it to score the dependent metric against its peer distribution.
   */
  x_extractor?: MetricExtractor | null;
  /**
   * How to extract the Y variable (dependent) from CompanyMetrics.
   */
  y_extractor: MetricExtractor;
}
/**
 * Definition for a single named scenario.
 *
 * Scenarios are attached to a base [`FinancialModelSpec`] and specify an
 * optional parent plus typed scalar or monetary value overrides, forecast
 * specification overrides, and optional parallel interest-rate market shocks.
 *
 * The JSON representation mirrors the design docs example:
 *
 * ```json
 * "downside": {
 *   "parent": "base",
 *   "overrides": { "revenue_growth": -0.05, "margin": -0.02 },
 *   "market_shocks": [{ "curve_id": "USD-SOFR-3M", "curve_kind": "forward", "shift_bp": 200.0 }]
 * }
 * ```
 */
export interface ScenarioDefinition {
  /**
   * Forecast overrides for model nodes, keyed by `node_id`.
   *
   * Each entry replaces the node's whole [`ForecastSpec`] in this scenario:
   * the method and every parameter it reads (growth rates, `curve`
   * paths, `seed`, `std_dev` and other stochastic parameters, external
   * `series`, `min` / `max` bounds). A node without a forecast gains one.
   * Across a parent chain the child's spec replaces the parent's for the
   * same node. Parameters are validated when the scenario is evaluated.
   *
   * The forecast fills forecast periods only, and explicit values still
   * win (`Value > Forecast > Formula`): a value override, a per-period
   * override or a model value in a forecast period hides the forecast in
   * that period.
   */
  forecast_overrides?: {
    [k: string]: _common.ForecastSpec;
  };
  /**
   * Optional parallel interest-rate curve shocks applied to the supplied
   * [`MarketContext`] for this scenario. Across a parent chain, a child's
   * shock replaces its parent's shock for the same `(curve_kind, curve_id)`.
   */
  market_shocks?: MarketRateShock[];
  /**
   * Typed overrides for model nodes.
   *
   * Overrides apply to forecast periods only and must match the target
   * node's scalar or monetary type and currency.
   */
  overrides?: {
    [k: string]: _common.AmountOrScalar;
  };
  /**
   * Optional parent scenario to inherit overrides from.
   *
   * Parent chains can be arbitrarily deep but must be acyclic. Later
   * scenarios in the chain override earlier ones for the same `node_id`.
   */
  parent?: string | null;
  /**
   * Typed per-period overrides for model nodes, keyed `node_id` then
   * period id.
   *
   * A per-period override applies only to the named forecast period and
   * takes precedence over a model-wide `overrides` entry for the same node
   * in that period within the same scenario. A child's model-wide override
   * replaces all inherited overrides for that node; the child's per-period
   * entries may then override particular forecast periods.
   */
  period_overrides?: {
    [k: string]: {
      [k: string]: _common.AmountOrScalar;
    };
  };
}
/**
 * Variance-style diff between two evaluated scenarios.
 */
export interface ScenarioDiff {
  /**
   * Baseline scenario name.
   */
  baseline: string;
  /**
   * Comparison scenario name.
   */
  comparison: string;
  /**
   * Underlying variance report.
   */
  variance: VarianceReport;
  [k: string]: unknown;
}
/**
 * Full variance report between a baseline and comparison.
 */
export interface VarianceReport {
  /**
   * Label for the baseline scenario (e.g. `"management_case"`).
   */
  baseline_label: string;
  /**
   * Label for the comparison scenario (e.g. `"bank_case"`).
   */
  comparison_label: string;
  /**
   * Per-metric, per-period variance rows.
   */
  rows: VarianceRow[];
  [k: string]: unknown;
}
/**
 * One row of variance output.
 *
 * Represents variance for a single `(metric, period)` pair.
 */
export interface VarianceRow {
  /**
   * Absolute variance: `comparison - baseline`.
   */
  abs_var: number;
  /**
   * Baseline value.
   */
  baseline: number;
  /**
   * Comparison value.
   */
  comparison: number;
  /**
   * Metric / node identifier (e.g. `"revenue"`).
   */
  metric: string;
  /**
   * Period identifier (e.g. `"2025Q1"`).
   */
  period: _common.PeriodId;
  /**
   * Relative variance as a decimal fraction (`abs_var / baseline`).
   * When the baseline is exactly zero the wire field is omitted
   * and the corresponding table cell is null.
   */
  variance_fraction?: number | null;
}
/**
 * Evaluated results for all scenarios in a `ScenarioSet`.
 */
export interface ScenarioResults {
  [k: string]: _common.StatementResult;
}
/**
 * Registry of named scenarios built on top of a base model.
 */
export interface ScenarioSet {
  /**
   * Map of scenario name → definition.
   */
  scenarios: {
    [k: string]: ScenarioDefinition;
  };
}
/**
 * Fiscal periods and their native credit scores in request order.
 */
export interface ScoreSeries {
  /**
   * Distinct fiscal periods, one per score.
   */
  periods: _common.PeriodId[];
  /**
   * Native scoring results in the same order as the fiscal periods.
   */
  scores: _common.ScoringResult[];
}
/**
 * A scorecard template applied to one borrower and period.
 */
export interface ScorecardConfig {
  /**
   * Notch adjustments, at most one for each rule of the template.
   */
  adjustments?: NotchAdjustment[];
  /**
   * Grades the analyst enters, by factor name.
   */
  analyst_scores?: {
    [k: string]: AnalystScore;
  };
  /**
   * Lowest acceptable final grade. Only a complete result can meet it.
   */
  min_rating?: string | null;
  /**
   * Period to grade. Formulas read it and the periods before it.
   */
  period: _common.PeriodId;
  /**
   * Method.
   */
  template: ScorecardTemplate;
}
/**
 * A versioned method for an internal credit score.
 *
 * The result is an internal score, never an agency rating. A published agency
 * grid may be entered only by a caller who is licensed to use it.
 */
export interface ScorecardTemplate {
  /**
   * Notch adjustments the method allows.
   */
  adjustments?: NotchRule[];
  /**
   * How the groups give a grade.
   */
  aggregation: ScorecardAggregation;
  /**
   * Date of the edition.
   */
  date: _common.DateWire;
  /**
   * Edition or version.
   */
  edition: string;
  /**
   * Groups of factors.
   *
   * @minItems 1
   */
  groups: [ScorecardGroup, ...ScorecardGroup[]];
  /**
   * Most notches, up or down, that all adjustments together may move the grade.
   */
  max_total_notches?: number | null;
  /**
   * Smallest share of the weight, above 0 and at most 1, that needs evidence for
   * an advisory partial grade. Without it all evidence is required.
   */
  min_evidence?: number | null;
  /**
   * Name of the method.
   */
  name: string;
  /**
   * Id of the scale of the final grade. One notch is one level of it.
   */
  rating_scale: string;
  /**
   * Rating scales the method uses, by id.
   *
   * @minItems 1
   */
  scales: [_common.RatingScaleEntry, ..._common.RatingScaleEntry[]];
  /**
   * Who published the method, or the policy it comes from.
   */
  source: string;
}
/**
 * Factors that are scored together.
 */
export interface ScorecardGroup {
  /**
   * Factors of the group.
   *
   * @minItems 1
   */
  factors: [ScorecardFactor, ...ScorecardFactor[]];
  /**
   * Name, unique in the template.
   */
  name: string;
  /**
   * Scale of the group's factors and result. Defaults to the template's
   * `rating_scale`, which a weighted aggregation requires.
   */
  rating_scale?: string | null;
}
/**
 * One factor of a [`ScorecardGroup`].
 */
export interface ScorecardFactor {
  /**
   * What the factor measures.
   */
  description?: string | null;
  /**
   * Name, unique in the template.
   */
  name: string;
  /**
   * Where the factor's grade comes from.
   */
  scoring: FactorScoring;
  /**
   * Weight relative to the other factors of the group, not negative. Zero turns
   * the factor off; each group needs one above zero.
   */
  weight: number;
}
/**
 * Result of one factor.
 */
export interface ScorecardFactorResult {
  /**
   * Share after missing evidence is left out. Zero when there is no grade.
   */
  effective_weight: number;
  /**
   * Factor.
   */
  factor: string;
  /**
   * Group of the factor.
   */
  group: string;
  /**
   * Grade, absent without evidence.
   */
  rating?: string | null;
  /**
   * The analyst's reason for the score.
   */
  rationale?: string | null;
  /**
   * Why there is no evidence.
   */
  reason?: string | null;
  /**
   * Score of the grade, 0 to 100.
   */
  score?: number | null;
  /**
   * Units of the value.
   */
  unit?: _common.NodeValueType | null;
  /**
   * Value of the formula, absent for an analyst score.
   */
  value?: number | null;
  /**
   * Share of the total weight, or of the group's weight in a matrix.
   */
  weight: number;
}
/**
 * Result of one group of factors.
 */
export interface ScorecardGroupResult {
  /**
   * Share of the group's weight with evidence.
   */
  coverage: number;
  /**
   * Group.
   */
  group: string;
  /**
   * Grade of the score on the group's scale.
   */
  rating?: string | null;
  /**
   * Id of the group's scale.
   */
  rating_scale: string;
  /**
   * Weighted average score of the factors with evidence.
   */
  score?: number | null;
  /**
   * Share of the total weight, 0 to 1. Always 1 in a matrix.
   */
  weight: number;
}
/**
 * Internal credit score with its groups, factors and adjustments.
 */
export interface ScorecardReport {
  /**
   * Notch adjustments as entered.
   */
  adjustments: NotchAdjustment[];
  /**
   * Grade before notch adjustments.
   */
  anchor_rating?: string | null;
  /**
   * Share of the weight with evidence, 0 to 1. For a matrix, that of the group
   * with least.
   */
  coverage: number;
  /**
   * Edition of the template.
   */
  edition: string;
  /**
   * Date of the edition.
   */
  edition_date: _common.DateWire;
  /**
   * Results by factor.
   */
  factors: ScorecardFactorResult[];
  /**
   * Whether the period is a forecast.
   */
  forecast: boolean;
  /**
   * Results by group.
   */
  groups: ScorecardGroupResult[];
  /**
   * One-line summary.
   */
  message: string;
  /**
   * Minimum grade that was set.
   */
  min_rating?: string | null;
  /**
   * Whether the minimum is met, when one was set.
   */
  minimum_check?: MinimumCheck | null;
  /**
   * Notches applied after the caps and the ends of the scale, positive when up.
   */
  notches?: number | null;
  /**
   * Graded period.
   */
  period: _common.PeriodId;
  /**
   * Final grade, absent when evidence is too short.
   */
  rating?: string | null;
  /**
   * Id of the grade's scale.
   */
  rating_scale: string;
  /**
   * Source of the grade's scale.
   */
  rating_scale_source: string;
  /**
   * Publisher or policy of the template.
   */
  source: string;
  /**
   * Whether there is a grade.
   */
  status: ScorecardStatus;
  /**
   * Name of the template.
   */
  template: string;
  /**
   * Weighted average score, 0 to 100. A matrix has none.
   */
  total_score?: number | null;
}
/**
 * Sensitivity analysis configuration.
 */
export interface SensitivityConfig {
  /**
   * Analysis mode
   */
  mode: SensitivityMode;
  /**
   * Parameters to vary
   */
  parameters: ParameterSpec[];
  /**
   * Target metrics to track
   */
  target_metrics: string[];
}
/**
 * Results of sensitivity analysis.
 */
export interface SensitivityResult {
  /**
   * Unperturbed baseline evaluation of the model (populated by every run).
   * Used by tornado chart generation as the reference metric
   * when a parameter's base value is not part of the perturbation grid.
   */
  baseline?: _common.StatementResult | null;
  /**
   * Configuration used
   */
  config: SensitivityConfig;
  /**
   * All scenario results
   */
  scenarios: SensitivityScenario[];
  [k: string]: unknown;
}
/**
 * Result of a single sensitivity scenario.
 */
export interface SensitivityScenario {
  /**
   * Parameter values for this scenario keyed as `node_id@period_id`.
   */
  parameter_values: {
    [k: string]: number;
  };
  /**
   * Full evaluation results
   */
  results: _common.StatementResult;
  [k: string]: unknown;
}
/**
 * IFRS 9 stage classification with its ordered trigger audit trail.
 */
export interface StageResult {
  /**
   * Whether the exposure was cured from a higher stage.
   */
  cured: boolean;
  /**
   * Assigned stage.
   */
  stage: Stage;
  /**
   * Which trigger(s) caused the classification.
   */
  triggers: StagingTrigger[];
  [k: string]: unknown;
}
/**
 * Configuration for IFRS 9 stage classification.
 */
export interface StagingConfig {
  /**
   * Curing configuration: minimum consecutive performing periods
   * required to move from Stage 2 back to Stage 1. Default: 3.
   *
   * The default is a pragmatic 3-period observation window; EBA
   * GL on default uses a 3-month probation for Stage 2 → 1 (see
   * EBA/GL/2016/07 §32).
   */
  cure_periods_stage2_to_1: number;
  /**
   * Curing configuration: minimum consecutive performing periods
   * required to move from Stage 3 to Stage 2. Default: 12.
   *
   * The default matches the EBA GL on default probation window of
   * 12 months for cure out of default (EBA/GL/2016/07 §71–§72). If
   * your internal policy uses a shorter probation, override this
   * field explicitly.
   */
  cure_periods_stage3_to_2: number;
  /**
   * DPD threshold for Stage 2 backstop (IFRS 9 B5.5.19 rebuttable
   * presumption). Default: 30.
   */
  dpd_stage2_threshold: number;
  /**
   * DPD threshold for Stage 3 (absolute backstop). Default: 90.
   */
  dpd_stage3_threshold: number;
  /**
   * Absolute PD increase threshold for SICR (e.g., 0.01 = 1 pp).
   * If the lifetime PD has increased by more than this amount since
   * origination, the exposure is classified as Stage 2.
   */
  pd_delta_absolute: number;
  /**
   * Relative PD increase threshold for SICR (e.g., 2.0 = PD doubled).
   * `Some(threshold)` applies current_pd / origination_pd > threshold;
   * the threshold must be finite and non-negative. `None` disables this
   * trigger. Zero origination PD makes this test inapplicable without
   * disabling the absolute test.
   * Default: `Some(2.0)`.
   */
  pd_delta_relative: number | null;
  /**
   * Whether any qualitative SICR flag triggers Stage 2.
   */
  qualitative_triggers_enabled: boolean;
  /**
   * Rating downgrade notches that trigger Stage 2 (IFRS 9 B5.5.17(f):
   * external credit rating downgrade as a SICR indicator).
   *
   * Staging fires [`StagingTrigger::RatingDowngrade`] when
   * `position(current) - position(origination) >= rating_downgrade_notches`
   * on the configured scale (see [`Self::rating_scale_labels`]). Example:
   * 3 means a 3-notch downgrade from origination triggers SICR. A `0`
   * threshold disables the trigger entirely.
   */
  rating_downgrade_notches: number;
  /**
   * Ordered rating-scale labels (best -> worst) used to count downgrade
   * notches for the `rating_downgrade_notches` trigger. When `None`, the
   * core 10-state S&P/Fitch scale (AAA, AA, A, BBB, BB, B, CCC, CC, C, D)
   * is used. With the trigger enabled and no other SICR trigger active, a
   * rating absent from the scale or only one supplied rating is rejected
   * because the missing comparison could change the stage.
   */
  rating_scale_labels: string[] | null;
  /**
   * Whether objective default-evidence flags (bankruptcy,
   * distressed modification, cross-default,
   * `other_default_evidence`) trigger Stage 3 classification,
   * independently of the 90 DPD backstop. Defaults to `true`.
   *
   * Disable only when such triggers are controlled by an upstream
   * credit-event engine that already mapped them into DPD or
   * previous-stage state.
   */
  stage3_qualitative_triggers_enabled: boolean;
}
/**
 * Qualified forecast, breach evidence and per-period coverage.
 */
export interface StatementCovenantForecast {
  /**
   * Evidence and availability for every elected projected period.
   */
  assessment: StatementCovenantAssessment;
  /**
   * Base-case breaches and stochastic probability alerts from assessed dates.
   */
  breaches: _common.FutureBreach[];
  /**
   * Resolved forecast configuration used to produce this forecast.
   */
  config: _common.CovenantForecastConfig;
  /**
   * Explicit stochastic reference date (`None` in deterministic mode).
   */
  reference_date?: _common.DateWire | null;
  /**
   * Monte Carlo sampling metadata when run in Monte Carlo mode.
   */
  sampling_meta?: _common.MonteCarloSamplingMeta | null;
}
/**
 * Named covenants, result periods, publication cutoff and units.
 */
export interface StatementCovenantSpec {
  /**
   * Named metric aliases and their admitted native units.
   */
  bindings: {
    [k: string]: _common.CovenantObservationBinding;
  };
  /**
   * Existing covenant instance IDs, unique and in presentation order.
   */
  covenant_ids: string[];
  /**
   * Inclusive publication cutoff agreed with the evaluated statement run.
   */
  observed_through: _common.DateWire;
  /**
   * Existing period IDs, unique and in model timeline order.
   */
  periods: _common.PeriodId[];
  /**
   * Analysis scope applied to all selected contracts.
   */
  scope: _common.CovenantScope;
}
/**
 * Downside and upside metric impacts for one sensitivity parameter.
 */
export interface TornadoEntry {
  /**
   * Downside impact (metric change when parameter is at its minimum).
   */
  downside: number;
  /**
   * Sensitivity parameter identifier (`node@period`, `node@forecast`, or
   * `curve:<kind>:<id>`).
   */
  parameter_id: string;
  /**
   * Upside impact (metric change when parameter is at its maximum).
   */
  upside: number;
  [k: string]: unknown;
}
/**
 * Configuration for variance analysis between two `StatementResult`.
 */
export interface VarianceConfig {
  /**
   * Human-readable name for the baseline (e.g. `"management_case"`).
   */
  baseline_label: string;
  /**
   * Human-readable name for the comparison (e.g. `"bank_case"`).
   */
  comparison_label: string;
  /**
   * Node identifiers to compare (e.g. `["revenue", "ebitda"]`).
   */
  metrics: string[];
  /**
   * Periods to include in the variance report.
   */
  periods: _common.PeriodId[];
}
/**
 * Capital-structure inputs of a weighted-average cost of capital calculation.
 */
export interface WaccInputs {
  /**
   * **Pre-tax** cost of debt in decimal form: the marginal borrowing yield
   * before the tax shield (`0.06` means `6%`).
   */
  cost_of_debt: number;
  /**
   * Required return on equity in decimal form, typically from CAPM
   * (`0.115` means `11.5%`).
   */
  cost_of_equity: number;
  /**
   * Debt share of total capital as a decimal fraction (`0.4` means 40%
   * debt-funded); non-negative, and sums with `equity_weight` to `1.0`.
   */
  debt_weight: _common.DecimalWire;
  /**
   * Equity share of total capital as a decimal fraction (`0.6` means 60%
   * equity-funded); non-negative.
   */
  equity_weight: _common.DecimalWire;
  /**
   * Marginal corporate tax rate as a decimal fraction in `[0, 1]` (`0.25`
   * means `25%`).
   */
  tax_rate: number;
}
/**
 * One criterion that a borrower met.
 */
export interface WatchReason {
  /**
   * Covenant ID, quality flag or name of the missing evidence.
   */
  detail: string;
  /**
   * Fiscal period concerned, absent when no period was supplied.
   */
  period?: _common.PeriodId | null;
  /**
   * Category the criterion belongs to.
   */
  status: WatchStatus;
}
/**
 * One borrower's follow-up rank with every reason behind it.
 */
export interface WatchlistRow {
  /**
   * Covenant with the smallest headroom.
   */
  covenant_id?: string | null;
  /**
   * Latest filed quarter known at the review date.
   */
  filed_period?: _common.PeriodId | null;
  /**
   * Days from the end of that quarter to the review date.
   */
  filing_age?: number | null;
  /**
   * Smallest headroom over all numeric tests, as a decimal share of the threshold.
   */
  headroom?: number | null;
  /**
   * Issuer identifier.
   */
  issuer: string;
  /**
   * Period of the smallest headroom.
   */
  period?: _common.PeriodId | null;
  /**
   * Position in the list, from 1.
   */
  rank: number;
  /**
   * Every criterion met, from most to least urgent. Empty for a clear borrower.
   */
  reasons: WatchReason[];
  /**
   * Most urgent category among `reasons`.
   */
  status: WatchStatus;
}
/**
 * Probability-weighted ECL across macro scenarios with the per-scenario audit trail.
 */
export interface WeightedEclResult {
  /**
   * Currency of the exposure and of every amount in this result.
   */
  currency: _common.Currency;
  /**
   * Aggregate allowance, absent when any positive-probability scenario is missing.
   */
  ecl?: number | null;
  /**
   * Exposure identifier.
   */
  exposure_id: string;
  /**
   * Numeric and reporting provenance of the complete or partial calculation.
   */
  meta?: _common.ResultsMeta;
  /**
   * Elected scenarios in caller order, including zero-weight entries.
   */
  scenario_breakdown: EclScenarioOutcome[];
  /**
   * Assigned impairment stage.
   */
  stage: Stage;
}
/**
 * Weighted impairment and dated recovery scenario contributions.
 */
export interface WeightedImpairedEclResult {
  /**
   * Sum of measured scenario contributions, or None for missing positive-weight evidence.
   */
  allowance?: _common.Money | null;
  /**
   * Common carrying exposure, date, currency and original effective interest policy.
   */
  exposure: ImpairedExposure;
  /**
   * Measures and coverage in exact scenario input order.
   */
  outcomes: ImpairedEclOutcome[];
}
/**
 * Generated node identifiers for a working-capital schedule.
 */
export interface WorkingCapitalNodes {
  /**
   * Period-end Accounts Payable node ID.
   */
  ap_node: string;
  /**
   * Period-end Accounts Receivable node ID.
   */
  ar_node: string;
  /**
   * Per-period change in Net Working Capital node ID.
   */
  change_in_nwc_node: string;
  /**
   * Period-end Inventory node ID.
   */
  inventory_node: string;
  /**
   * Period-end Net Working Capital node ID (`AR + Inventory - AP`).
   */
  nwc_node: string;
}
/**
 * DSO, DIO, and DPO driver configuration for generating a working-capital and delta-NWC schedule.
 */
export interface WorkingCapitalSpec {
  /**
   * Output node ID for period-end Accounts Payable.
   */
  ap_node?: string;
  /**
   * Output node ID for period-end Accounts Receivable.
   */
  ar_node?: string;
  /**
   * Output node ID for per-period change in Net Working Capital
   * (`NWC - prior NWC`; positive denotes a cash outflow / NWC build).
   */
  change_in_nwc_node?: string;
  /**
   * Statement node ID holding per-period cost of goods sold (positive flow).
   */
  cogs_node: string;
  /**
   * Annual day-count basis used to scale annualized flows into balances
   * (must be finite and positive; defaults to `365.0`).
   */
  days_basis?: number;
  /**
   * Statement node ID holding Days Inventory Outstanding (DIO), in days.
   */
  dio_node: string;
  /**
   * Statement node ID holding Days Payable Outstanding (DPO), in days.
   */
  dpo_node: string;
  /**
   * Statement node ID holding Days Sales Outstanding (DSO), in days.
   */
  dso_node: string;
  /**
   * Output node ID for period-end Inventory.
   */
  inventory_node?: string;
  /**
   * Output node ID for period-end Net Working Capital (`AR + Inventory - AP`).
   */
  nwc_node?: string;
  /**
   * Optional opening Net Working Capital immediately prior to the first model
   * period, in the same currency or scalar unit as `revenue_node` and `cogs_node`.
   * When `None`, the opening balance defaults to zero.
   */
  opening_nwc?: _common.AmountOrScalar | null;
  /**
   * Statement node ID holding per-period revenue (positive flow).
   */
  revenue_node: string;
}
