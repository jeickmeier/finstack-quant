// Generated from the finstack-quant crates' shared JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type { Autocallable, BarrierOption, BasisSwap, Basket, BermudanSwaption, BondFuture, BootstrapParams, BoundsParams, CallableRangeAccrual, CapFloor, CashFlowSchedule, CdsIndex, CdsOption, CdsTranche, CirParams, CliquetOption, CmsOption, CmsSpreadOption, CmsSwap, CommodityAsianOption, CommodityForward, CommodityFuture, CommodityFutureOption, CommoditySpotOption, CommoditySpreadOption, CommoditySwap, CommoditySwaption, CompositeInstrument, ConvertibleBond, CreditDefaultSwap, DealFees, DelinquencyModel, Deposit, DiscountedCashFlow, DollarRoll, DrawEvent, DrawRepayEvent, Equity, EquityComparison, EquityFuture, EquityFutureOption, EquityOption, EquityTotalReturnFuture, EquityTotalReturnSwap, Expr, FiIndexTotalReturnSwap, FloatingRateSpec, ForwardRateAgreement, FundingPeriod, FxBarrierOption, FxDigitalOption, FxForward, FxFuture, FxFutureOption, FxOption, FxSpot, FxSwap, FxTouchOption, FxVarianceSwap, InflationCapFloor, InflationLinkedBond, InflationSwap, InstrumentExerciseOverride, InterestRateFuture, InterestRateFutureOption, InterestRateSwap, LeveredRealEstateEquity, LookbackOption, MertonMcConfig, MonthlyControls, Ndf, PriceTrigger, PrivateMarketsFund, QuantoOption, RangeAccrual, RatingFactorTable, RealEstateAsset, ReinvestmentPeriod, RepLine, Repo, ReturnFloorSpec, RevolvingCredit, SabrParameterData, Snowball, StepUpCouponSpec, StochasticToggle, StochasticUtilizationSpec, StructuredCredit, StructuredCreditTranche, Swaption, Tarn, TaylorAttributionConfig, TermLoan, TermOutSpec, ThresholdToggle, TrancheClaim, TrancheSlice, VarianceSwap, VolatilityIndexFuture, VolatilityIndexFutureOption, XccySwap, YoYInflationSwap } from './part-1.js';
import type { CompositeValuationDetails, CreditCalibrationConfig, CreditCalibrationInputs, CreditDerivativeValuationDetails, CreditHierarchicalConfig, CreditMemberState, CurvePctParams, DistributionParams, FadeToTargetParams, ForwardVarianceCurve, FxDeltaVolSurface, FxValuationDetails, GbmParams, GrowthPctParams, HierarchicalConfig, HullWhite1FParams, HurstExponent, LocalVolSurface, MappingRule, MeanRevertingParams, MonteCarloValuationDetails, OverrideParams, RevolvingCreditValuationDetails, SeasonalParams, SobolProfile, StochasticPricingResult, TimeSeriesParams, VolCube } from './part-2.js';

/**
 * Exact decimal encoded only as a JSON string.
 *
 * Restoration routes through [`crate::decimal::parse_decimal`], the single
 * exact text-admission rule: JSON numbers, malformed text and inexact values
 * are rejected rather than rounded. Serialization writes canonical
 * fixed-point text with trailing zeros removed and signed zero normalized
 * (`"1.5"`, `"0"`), never scientific notation.
 */
export type DecimalWire = string;
/**
 * ISO 4217 currency enumeration
 */
export type Currency =
  | "AED"
  | "AFN"
  | "ALL"
  | "AMD"
  | "ANG"
  | "AOA"
  | "ARS"
  | "AUD"
  | "AWG"
  | "AZN"
  | "BAM"
  | "BBD"
  | "BDT"
  | "BGN"
  | "BHD"
  | "BIF"
  | "BMD"
  | "BND"
  | "BOB"
  | "BRL"
  | "BSD"
  | "BTN"
  | "BWP"
  | "BYN"
  | "BZD"
  | "CAD"
  | "CDF"
  | "CHF"
  | "CLF"
  | "CLP"
  | "CNY"
  | "COP"
  | "CRC"
  | "CUC"
  | "CUP"
  | "CVE"
  | "CZK"
  | "DJF"
  | "DKK"
  | "DOP"
  | "DZD"
  | "EGP"
  | "ERN"
  | "ETB"
  | "EUR"
  | "FJD"
  | "FKP"
  | "GBP"
  | "GEL"
  | "GHS"
  | "GIP"
  | "GMD"
  | "GNF"
  | "GTQ"
  | "GYD"
  | "HKD"
  | "HNL"
  | "HRK"
  | "HTG"
  | "HUF"
  | "IDR"
  | "ILS"
  | "INR"
  | "IQD"
  | "IRR"
  | "ISK"
  | "JMD"
  | "JOD"
  | "JPY"
  | "KES"
  | "KGS"
  | "KHR"
  | "KMF"
  | "KPW"
  | "KRW"
  | "KWD"
  | "KYD"
  | "KZT"
  | "LAK"
  | "LBP"
  | "LKR"
  | "LRD"
  | "LSL"
  | "LYD"
  | "MAD"
  | "MDL"
  | "MGA"
  | "MKD"
  | "MMK"
  | "MNT"
  | "MOP"
  | "MRU"
  | "MUR"
  | "MVR"
  | "MWK"
  | "MXN"
  | "MYR"
  | "MZN"
  | "NAD"
  | "NGN"
  | "NIO"
  | "NOK"
  | "NPR"
  | "NZD"
  | "OMR"
  | "PAB"
  | "PEN"
  | "PGK"
  | "PHP"
  | "PKR"
  | "PLN"
  | "PYG"
  | "QAR"
  | "RON"
  | "RSD"
  | "RUB"
  | "RWF"
  | "SAR"
  | "SBD"
  | "SCR"
  | "SDG"
  | "SEK"
  | "SGD"
  | "SHP"
  | "SLE"
  | "SLL"
  | "SOS"
  | "SRD"
  | "SSP"
  | "STN"
  | "SYP"
  | "SZL"
  | "THB"
  | "TJS"
  | "TMT"
  | "TND"
  | "TOP"
  | "TRY"
  | "TTD"
  | "TWD"
  | "TZS"
  | "UAH"
  | "UGX"
  | "USD"
  | "UYU"
  | "UZS"
  | "VED"
  | "VES"
  | "VND"
  | "VUV"
  | "WST"
  | "XAF"
  | "XCD"
  | "XCG"
  | "XOF"
  | "XPF"
  | "YER"
  | "ZAR"
  | "ZMW"
  | "ZWG"
  | "ZWL";
/**
 * A proleptic Gregorian calendar date in canonical YYYY-MM-DD or -YYYY-MM-DD
 * form, including year 0000. Years range from -9999 to 9999. Runtime admission
 * checks the exact day of the month and leap years.
 */
export type DateWire = string;
/**
 * Execution phases in their required publication order.
 */
export type ActionPhase = "roll" | "market" | "statement";
/**
 * Serializable state representation for any curve type.
 *
 * Produced when persisting market data snapshots through serde.
 */
export type CurveState =
  | {
      /**
       * Base date
       */
      base: DateWire;
      /**
       * Registered holiday calendar id of the business-day time axis.
       */
      calendar_id?: string | null;
      /**
       * Day count convention for discount time basis
       */
      day_count: DayCount;
      /**
       * Extrapolation policy
       */
      extrapolation: ExtrapolationPolicy;
      /**
       * Opaque FX policy stamp; see [`DiscountCurve::fx_policy`].
       */
      fx_policy?: string | null;
      /**
       * Curve identifier
       */
      id: string;
      /**
       * Interpolation style
       */
      interp_style: InterpStyle;
      /**
       * Time/value pairs stored on the curve (must already contain origin `(0.0, 1.0)`).
       */
      knot_points: [number, number][];
      /**
       * Exact typed calibration replay recipe.
       */
      rate_calibration?: RateCalibrationRecipe | null;
      /**
       * Canonical source interpolation and accumulated continuous transformations.
       */
      transform?: DiscountCurveTransform | null;
      type: "discount";
    }
  | {
      /**
       * Base date.
       */
      base: DateWire;
      /**
       * Registered holiday calendar id of the business-day time axis.
       */
      calendar_id?: string | null;
      /**
       * Day-count convention for projection factor time basis.
       */
      day_count: DayCount;
      /**
       * Extrapolation policy.
       */
      extrapolation: ExtrapolationPolicy;
      /**
       * Opaque FX policy stamp; see [`ForwardCurve::fx_policy`].
       */
      fx_policy?: string | null;
      /**
       * Curve identifier.
       */
      id: string;
      /**
       * Optional index accrual tenor metadata.
       */
      index_tenor?: Tenor | null;
      /**
       * Interpolation style.
       */
      interp_style: InterpStyle;
      /**
       * Time/factor pairs stored on the curve (must already contain origin `(0.0, 1.0)`).
       */
      knot_points: [number, number][];
      /**
       * Exact typed calibration replay recipe.
       */
      rate_calibration?: RateCalibrationRecipe | null;
      /**
       * Dated short-end quotes, mutually exclusive with `rate_calibration`.
       */
      short_rate_quotes?: ShortRateQuotes | null;
      /**
       * Canonical source interpolation and accumulated continuous transformations.
       */
      transform?: ForwardCurveTransform | null;
      type: "forward";
    }
  | {
      /**
       * Merged continuous piecewise-linear intensity overlay in source-clock coordinates.
       */
      adjustment?: PiecewiseLinearAdjustment | null;
      /**
       * Base date.
       */
      base: DateWire;
      /**
       * Registered holiday calendar id of the business-day time axis.
       */
      calendar_id?: string | null;
      /**
       * Currency.
       */
      currency?: Currency | null;
      /**
       * Day count convention.
       */
      day_count: DayCount;
      /**
       * Opaque FX policy stamp; see [`crate::market_data::term_structures::DiscountCurve::fx_policy`].
       */
      fx_policy?: string | null;
      /**
       * Exact calibration replay inputs.
       */
      hazard_calibration?: HazardCalibrationRecipe | null;
      /**
       * Curve identifier.
       */
      id: string;
      /**
       * Optional issuer.
       */
      issuer?: string | null;
      /**
       * Strictly positive ending `(time_years, hazard_rate)` pillars.
       */
      knot_points: [number, number][];
      /**
       * Recovery rate in `[0, 1]`.
       */
      recovery_rate: number;
      /**
       * Seniority.
       */
      seniority?: Seniority | null;
      /**
       * Source coordinate anchor for conditioned curves.
       */
      source?: HazardConditionSource | null;
      type: "hazard";
    }
  | {
      /**
       * Anchor date represented by the `t = 0.0` CPI pillar.
       */
      base_date: DateWire;
      /**
       * Optional registered holiday calendar identifier (`"brbd"`, `"usny+target2"`, etc.).
       */
      calendar_id?: string | null;
      /**
       * Explicit day-count convention.
       */
      day_count: DayCount;
      /**
       * Explicit extrapolation policy (`flat`, `extend`, or `error`).
       */
      extrapolation: ExtrapolationPolicy;
      /**
       * Curve identifier.
       */
      id: string;
      /**
       * Explicit scalar interpolation style (`linear`, `cubic_hermite`, or `log_linear`).
       */
      interp_style: InterpStyle;
      /**
       * Strictly increasing `(time_years, cpi_level)` pillars starting at `0.0`.
       */
      knot_points: [number, number][];
      series: InflationSeries;
      type: "inflation";
    }
  | {
      correlations: number[];
      detachment_points: number[];
      /**
       * Canonical digest of the index, original exposures and fitted quote binding.
       */
      fit_fingerprint?: string | null;
      id: Id;
      type: "base_correlation";
    }
  | {
      /**
       * Base date
       */
      base: DateWire;
      /**
       * Registered holiday calendar for the source clock.
       */
      calendar_id?: string | null;
      /**
       * Day count convention
       */
      day_count: DayCount;
      /**
       * Extrapolation policy
       */
      extrapolation: ExtrapolationPolicy;
      /**
       * Curve identifier
       */
      id: string;
      /**
       * Interpolation style
       */
      interp_style: InterpStyle;
      /**
       * Time/value pairs used to construct the curve
       */
      knot_points: [number, number][];
      /**
       * Native level family.
       */
      level_kind: PriceCurveKind;
      type: "price";
    }
  | {
      /**
       * Accumulated continuous-zero shock adjustment on the source clock.
       */
      adjustment?: PiecewiseLinearAdjustment | null;
      /**
       * Base date.
       */
      base_date: DateWire;
      /**
       * Registered holiday calendar id for Bus/252.
       */
      calendar_id?: string | null;
      /**
       * Day count convention.
       */
      day_count: DayCount;
      /**
       * Curve identifier.
       */
      id: string;
      /**
       * Validated Nelson-Siegel model parameters.
       */
      model: NelsonSiegelModel;
      /**
       * Original anchor date when the curve has been conditioned.
       */
      source_base_date?: DateWire | null;
      type: "parametric";
    };
/**
 * Supported day-count conventions with industry-standard definitions.
 *
 * Each variant implements a specific day count convention as defined by
 * ISDA, ICMA, or local market conventions. The conventions determine how
 * interest accrues between payment dates.
 *
 * The variant docs are deliberately short: they are published verbatim as the
 * `description` of each wire value in the `common/1/day_count` JSON Schema,
 * which every instrument contract inlines. Each one carries the convention
 * name, its defining rule and its standards citation. Formulas, market usage
 * and worked examples live in the sections below.
 *
 * # Standards References
 *
 * Implementations follow:
 * - **ISDA**: 2006 ISDA Definitions, Section 4.16.
 *   `docs/REFERENCES.md#isda-2006-definitions`
 * - **ICMA**: ICMA Rule Book, Rule 251. `docs/REFERENCES.md#icma-rule-book`
 * - **ISMA** (1999). "Recommendations for Accrued Interest Calculations."
 * - **SIA/PSA**: Standard Securities Calculation Methods (SIA Standard Formulas)
 * - **ISO**: ISO 20022 Day Count Fraction Codes
 *
 * # Formulas
 *
 * The 30/360 family shares one day-count formula and differs only in how the
 * day-of-month values are adjusted:
 *
 * ```text
 * Days = 360(Y₂ - Y₁) + 30(M₂ - M₁) + (D₂' - D₁')
 * year_fraction = Days / 360
 *
 * Thirty360 (fixed US 30U/360 EOM):
 *   D₁' = 30   if D₁ is 31 or last day of February
 *   D₂' = 30   if D₂ is 31 and D₁' = 30
 *   D₂' = 30   if D₂ is last day of Feb and D₁ is last day of Feb
 *
 * Thirty360Isda (ISDA bond basis, §4.16(f)):
 *   D₁' = min(D₁, 30)
 *   D₂' = 30   if D₂ is 31 and D₁' = 30
 *
 * ThirtyE360 (ISDA §4.16(g)):
 *   D₁' = min(D₁, 30)
 *   D₂' = min(D₂, 30)
 *
 * ThirtyE360Isda (ISDA §4.16(h)):
 *   D₁' = 30   if D₁ is the last day of its month (incl. end of February)
 *   D₂' = 30   if D₂ is 31, or if D₂ is the last day of February and the
 *              period does not end on the termination (maturity) date
 *
 * Thirty360It (QuantLib `Thirty360::Italian`):
 *   D₁' = 30   if D₁ is 31 or (month is February and D₁ > 27)
 *   D₂' = 30   if D₂ is 31 or (month is February and D₂ > 27)
 * ```
 *
 * - **`Thirty360` versus `Thirty360Isda`**: `Thirty360` is the fixed US
 *   30U/360 EOM algorithm with its paired February month-end rule (QuantLib
 *   `Thirty360::USA`); it is not `30/360 PSA`, which lacks the paired end
 *   adjustment. `Thirty360Isda` is ISDA 2006 §4.16(f) bond basis without any
 *   February rule (QuantLib `Thirty360::BondBasis`). They differ for periods
 *   that start or end on the last day of February.
 * - **`ThirtyE360Isda` termination-date exception**: ISDA §4.16(h) keeps D₂
 *   unadjusted when the period ends on the termination date and that date is
 *   the last day of February. [`DayCountContext::end_is_termination_date`]
 *   must be explicit for this convention: `Some(true)` when the
 *   chronologically later endpoint is the contractual termination date,
 *   `Some(false)` otherwise. QuantLib's `Thirty360::ISDA` is this convention.
 * - **`Thirty360It`** is distinct from US 30U/360 EOM (February EOM only when both
 *   ends are February EOM) and from 30E/360 (no February-after-27 rule).
 *
 * The actual-day conventions:
 *
 * - **`Act365L`** (ISDA, A009): requires the enclosing calculation period
 *   `coupon_period` in [`DayCountContext`]; no frequency is needed. The
 *   denominator is 366 if that period's end date is in a leap year, else
 *   365, for every coupon frequency. Partial accrual keeps the enclosing
 *   coupon's denominator.
 *   Accrual dates outside that coupon are rejected; sum separate coupon
 *   slices for calculations spanning multiple coupon periods. This is **not**
 *   ACT/ACT AFB, which uses a sub-period splitting algorithm; use
 *   [`DayCount::ActActAfb`] for AFB / Actual/Actual Euro.
 * - **`Nl365`**: counts the actual calendar days in `(start, end]` and removes
 *   every February 29 that falls in the period, so a full leap year still
 *   yields exactly 1.0.
 * - **`ActAct`** (ISDA): split the period at calendar-year boundaries, take
 *   (days in segment) / (days in that year) for each segment, and sum.
 * - **`ActActIsma`** (ICMA): single-period contained ICMA fraction
 *   `actual_days(start, end) / (coupons_per_year * actual_days(coupon_period))`.
 *   Requires both `frequency` (`1M`, `2M`, `3M`, `4M`, `6M`, `12M` or `1Y`)
 *   and the enclosing unadjusted nominal `coupon_period` in
 *   [`DayCountContext`]; spans crossing nominal coupon boundaries must be
 *   sliced by the schedule builder before calling `year_fraction`.
 * - **`ActActAfb`** (QuantLib `ActualActual::AFB`): walk whole years
 *   **backwards from `end`** until the candidate is before `start`; each
 *   accepted year-step adds `1.0`. A year-step that lands on 28 February of a
 *   leap year is bumped to 29 February. The residual fraction is
 *   `days(start, residual_end) / den`, where `den` is 366 if 29 February lies
 *   in `[start, residual_end)`, else 365. No [`DayCountContext`] is required.
 * - **`Bus252`**: requires `calendar` in [`DayCountContext`] and counts its
 *   business days in `[start, end)` through
 *   [`HolidayCalendar::count_business_days`](crate::dates::HolidayCalendar::count_business_days).
 *   Built-in calendars answer from a cached per-year prefix count; custom
 *   calendars scan each calendar day unless they override the count. A count
 *   outside `0..=elapsed days` is an error.
 * - **`OneOne`**: inflation fixed legs compound across annual periods using
 *   this convention. Empty intervals return zero and reversed intervals are
 *   rejected, as for all day counts in this API.
 *
 * # Usage
 *
 * | Convention | Standard for |
 * | --- | --- |
 * | `Act360` | USD and EUR money markets, short-term rate derivatives (SOFR, €STR), FX swaps and forwards |
 * | `Act365F` | GBP money markets (SONIA), cable (GBP/USD) FX, some Commonwealth bond markets |
 * | `Act365L` | GBP floating-rate notes, some European bond markets |
 * | `Thirty360` | US corporate bonds, US municipal bonds, US agency debt |
 * | `ThirtyE360` | Eurobonds, international bonds, some interest rate swaps |
 * | `Nl365` | Some Canadian money-market and mortgage instruments, legacy systems that ignore leap days |
 * | `ActAct` | US Treasury bonds, USD and EUR swap fixed legs, government bonds in many markets |
 * | `ActActIsma` | International bonds with regular coupons, Eurobonds, ICMA-governed securities |
 * | `Bus252` | BRL-denominated instruments (ANBIMA), some equity derivatives and variance swaps |
 */
export type DayCount =
  | "one_one"
  | "act_360"
  | "act_365f"
  | "act_365l"
  | "30_360"
  | "30_360_isda"
  | "30e_360"
  | "30e_360_isda"
  | "30_360_it"
  | "nl_365"
  | "act_act"
  | "act_act_isma"
  | "act_act_afb"
  | "bus_252";
/**
 * Extrapolation policy for evaluation outside the knot range.
 *
 * Every interpolation strategy honours this policy at both ends of the knot
 * range. Callers must choose an explicit policy:
 *
 * - `Flat`: hold the boundary ordinate constant outside the knot range
 *   (and return derivative `0.0` strictly outside the knot range).
 * - `Extend`: extend the boundary segment's slope in the interpolation style's
 *   working space (table below).
 * - `Error`: refuse to extrapolate; return an explicit error for queries
 *   outside `[knots[0], knots[last]]`.
 *
 * What `Extend` extends depends on the [`InterpStyle`]:
 *
 * | Style | `Extend` extends | On a discount-factor curve | On a rate-valued curve |
 * |---|---|---|---|
 * | `Linear` | the value linearly | - | rates keep trending |
 * | `CubicHermite` | the value linearly, with the end-knot slope | - | rates keep trending |
 * | `LogLinear` | `ln(value)` linearly | flat forward rate | - |
 * | `PiecewiseQuadraticForward` | `ln(value)` linearly | flat forward rate | - |
 * | `MonotoneConvex` | the boundary instantaneous forward | flat forward rate | - |
 *
 * The market-standard tail for a discount-factor curve is a flat forward
 * rate (`Extend` with a log-space style). For a curve that stores rates or
 * spreads, holding the last rate constant is `Flat`.
 */
export type ExtrapolationPolicy = "flat" | "extend" | "error";
/**
 * Enum of supported interpolation styles.
 */
export type InterpStyle = "linear" | "log_linear" | "monotone_convex" | "cubic_hermite" | "piecewise_quadratic_forward";
/**
 * Provenance of the benchmark list attached to a rate curve.
 */
export type RateCalibrationOrigin =
  | "benchmark"
  | {
      fit: RateCalibrationExecution;
    };
/**
 * Numerical method used to calibrate a rate curve.
 */
export type RateCalibrationMethod =
  | "bootstrap"
  | {
      global_solve: {
        /**
         * Whether the original solve requested its specialized Jacobian.
         */
        use_analytical_jacobian: boolean;
        [k: string]: unknown;
      };
    };
/**
 * OIS floating-leg compounding convention used during calibration.
 */
export type RateCalibrationOisCompounding =
  | "simple"
  | {
      compounded_in_arrears: {
        /**
         * Business-day lookback applied to rate observations.
         */
        lookback_days: number;
        [k: string]: unknown;
      };
    }
  | {
      compounded_with_observation_shift: {
        /**
         * Business days by which observations and accrual weights are shifted.
         */
        shift_days: number;
        [k: string]: unknown;
      };
    }
  | {
      compounded_with_rate_cutoff: {
        /**
         * Number of business days in the rate-cutoff window.
         */
        cutoff_days: number;
        [k: string]: unknown;
      };
    };
/**
 * Lossless rate quote representation used by calibration replay.
 */
export type RateCalibrationQuote =
  | {
      deposit: {
        /**
         * Referenced rate index.
         */
        index_id: Id;
        /**
         * Relative-tenor or absolute-date pillar.
         */
        pillar: RateCalibrationPillar;
        /**
         * Quoted deposit rate.
         */
        rate: number;
      };
    }
  | {
      fra: {
        /**
         * FRA end pillar.
         */
        end: RateCalibrationPillar;
        /**
         * Referenced rate index.
         */
        index_id: Id;
        /**
         * Quoted FRA rate.
         */
        rate: number;
        /**
         * FRA start pillar.
         */
        start: RateCalibrationPillar;
      };
    }
  | {
      futures: {
        /**
         * Convention-registry identifier for the futures contract.
         */
        contract: Id;
        /**
         * Optional pre-computed convexity adjustment.
         */
        convexity_adjustment?: number | null;
        /**
         * Futures expiry date.
         */
        expiry: DateWire;
        /**
         * Quoted futures price.
         */
        price: number;
      };
    }
  | {
      swap: {
        /**
         * Referenced floating-rate index.
         */
        index_id: Id;
        /**
         * Relative-tenor or absolute-date maturity pillar.
         */
        pillar: RateCalibrationPillar;
        /**
         * Quoted fixed rate.
         */
        rate: number;
        /**
         * Optional floating-leg spread.
         */
        spread_decimal?: number | null;
      };
    }
  | {
      basis: {
        /**
         * Referenced projection-rate index.
         */
        index_id: Id;
        /**
         * Relative-tenor or absolute-date maturity pillar.
         */
        pillar: RateCalibrationPillar;
        /**
         * Quoted basis spread in decimal form.
         */
        spread_decimal: number;
      };
    };
/**
 * A phantom-typed identifier that prevents mixing different kinds of IDs.
 *
 * This type wraps a string identifier with a phantom type parameter to ensure
 * type safety at compile time. Different `Id<T>` types with different `T`
 * cannot be compared or mixed accidentally, preventing entire classes of bugs.
 *
 * # Type Parameters
 *
 * * `T` - Phantom type tag that distinguishes this ID from IDs with different tags
 *
 * # Invariants
 *
 * - Storage uses `Arc<str>` for efficient cloning
 * - The phantom marker has zero size and runtime cost
 * - Two `Id<T>` values are equal if their string values are equal
 * - IDs with different type tags (`Id<A>` vs `Id<B>`) cannot be compared
 *
 * # Thread Safety
 *
 * `Id<T>` is `Send + Sync` as it wraps an `Arc<str>`. Multiple threads can
 * safely share and clone IDs with minimal synchronization overhead.
 */
export type Id = string;
/**
 * Typed maturity specification retained from an original market quote.
 */
export type RateCalibrationPillar =
  | {
      tenor: Tenor;
    }
  | {
      date: DateWire;
    };
/**
 * Unit of a tenor period.
 */
export type TenorUnit = "days" | "weeks" | "months" | "years";
/**
 * Role of a curve and its linked rate-curve identifier during calibration.
 */
export type RateCalibrationCurveRole =
  | {
      discount: {
        /**
         * Projection curve identifier used by the calibration instruments.
         */
        projection_curve_id: Id;
        [k: string]: unknown;
      };
    }
  | {
      linked_overnight: {
        /**
         * Source of the calibrated factors and original quote recipe.
         */
        discount_curve_id: Id;
        /**
         * Exact overnight fixing benchmark qualified by the calibration.
         */
        index_id: Id;
        /**
         * Identifier under which the overnight projection is queried.
         */
        projection_curve_id: Id;
        [k: string]: unknown;
      };
    }
  | {
      projection: {
        /**
         * Discount curve identifier used by the calibration instruments.
         */
        discount_curve_id: Id;
        [k: string]: unknown;
      };
    };
/**
 * Provenance of a hazard curve's CDS bindings.
 */
export type HazardCalibrationOrigin =
  | "benchmark"
  | {
      fit: CalibrationOutcome;
    };
/**
 * Seniority level for credit exposures.
 *
 * Order is **not** total — `SeniorSecured` is strictly senior to `Senior`,
 * `Subordinated`, and `Junior`, but the relative ordering of `Subordinated`
 * vs. `Junior` is jurisdiction-dependent. Do not rely on `Ord` semantics.
 */
export type Seniority = "senior_secured" | "senior" | "subordinated" | "junior";
/**
 * Level family a [`PriceCurve`] represents.
 *
 * The kind determines level validation and the typed market-context lookup.
 */
export type PriceCurveKind = "price" | "vol_index";
/**
 * Validated Nelson-Siegel or Nelson-Siegel-Svensson model parameters.
 */
export type NelsonSiegelModel =
  | {
      beta0: number;
      beta1: number;
      beta2: number;
      tau: number;
      variant: "ns";
    }
  | {
      beta0: number;
      beta1: number;
      beta2: number;
      beta3: number;
      tau1: number;
      tau2: number;
      variant: "nss";
    };
/**
 * Individual operation within a scenario.
 *
 * Each variant represents a specific type of shock or adjustment that can be
 * applied to market data, instruments, statements, or the valuation horizon.
 * Units are encoded in the variant name and field docs:
 * - `Pct` fields use percentage points (`5.0 = +5%`)
 * - `Bp` fields use additive rate basis points (1 bp = 1e-4)
 * - Vol-index `Pts` are **index points** (`1.0` on 18.5 → 19.5)
 * - Correlation / base-corr `Pts` are **decimal correlation** (`0.02` = +0.02)
 *
 * Hierarchy-targeted variants are resolved into direct identifiers during
 * [`crate::ScenarioEngine::apply`] using the market hierarchy attached
 * to the execution context.
 */
export type OperationSpec =
  | {
      /**
       * Elected original-quote or frozen-intensity action.
       */
      action: HazardAction;
      /**
       * Exact identifier of the hazard curve to replace.
       */
      curve_id: Id;
      kind: "hazard_replay";
    }
  | {
      /**
       * Base currency in the FX pair.
       */
      base: Currency;
      kind: "market_fx_pct";
      /**
       * Percentage change (positive means base strengthens).
       */
      pct: number;
      /**
       * Required reference lookup purpose at the scenario's effective date.
       * The frozen shock still covers every retained date and policy.
       */
      policy: FxConversionPolicy;
      /**
       * Quote currency in the FX pair.
       */
      quote: Currency;
    }
  | {
      /**
       * Exact listing and share-class identifiers, each listed once. Every
       * key must bind a nonnegative monetary price or numeric equity quote
       * with a currency. Historical fixings (`FIXING:` keys) are protected.
       */
      ids: string[];
      kind: "equity_price_pct";
      /**
       * Percentage price change.
       */
      pct: number;
    }
  | {
      /**
       * Attributes to match. Matching uses AND semantics with
       * case-sensitive key/value comparison. Empty strings differ from absent values.
       */
      attrs: {
        [k: string]: string;
      };
      kind: "instrument_price_pct_by_attr";
      /**
       * Percentage price change.
       */
      pct: number;
    }
  | {
      /**
       * Additive rate shift in basis points.
       */
      bp: number;
      /**
       * Curve identifier.
       */
      curve_id: Id;
      /**
       * Rate curve family (Discount, Forward, HazardIntensity, ParCDS or Inflation).
       */
      curve_kind: CurveKind;
      /**
       * Discount curve a par-CDS bump re-bootstraps the hazard curve against.
       * Required when `curve_kind` is `ParCDS` and rejected for every other
       * kind; no discount curve is inferred from the market or a currency.
       */
      discount_curve_id?: Id | null;
      kind: "curve_parallel_bp";
    }
  | {
      /**
       * Curve identifier.
       */
      curve_id: Id;
      /**
       * Rate curve family (Discount, Forward, HazardIntensity, ParCDS or Inflation).
       */
      curve_kind: CurveKind;
      /**
       * Discount curve a par-CDS bump re-bootstraps the hazard curve against.
       * Required when `curve_kind` is `ParCDS` and rejected for every other
       * kind; no discount curve is inferred from the market or a currency.
       */
      discount_curve_id?: Id | null;
      kind: "curve_node_bp";
      /**
       * How requested tenors map to curve pillars: one pillar per node
       * (`Exact`), or a shock curve evaluated at every pillar
       * (`Interpolate`).
       */
      match_mode: TenorMatchMode;
      /**
       * Pairs of node label (see [`TenorMatchMode`]) and shift in basis points.
       * Exact par-CDS nodes bind a contractual maturity, `quote:<ID>` or
       * `index:<zero-based recipe index>`. Each named quote must be unique.
       * Numeric times may shape an interpolated shock but cannot name an
       * exact CDS observation.
       * Two tenors resolving to the same curve time must carry the same
       * shift (it is then applied once); different shifts are an error.
       */
      nodes: [string, number][];
    }
  | {
      /**
       * Identifier of the commodity price curve.
       */
      curve_id: Id;
      kind: "commodity_curve_parallel_pct";
      /**
       * Percentage change, such that `5.0` raises prices by five percent.
       */
      pct: number;
    }
  | {
      /**
       * Identifier of the commodity price curve.
       */
      curve_id: Id;
      kind: "commodity_curve_node_pct";
      /**
       * Policy for requested tenors between curve pillars.
       */
      match_mode: TenorMatchMode;
      /**
       * Pairs of node label (see [`TenorMatchMode`]) and percentage price change, e.g. `5.0` for +5%.
       */
      nodes: [string, number][];
    }
  | {
      /**
       * Curve identifier.
       */
      curve_id: Id;
      kind: "vol_index_parallel_pts";
      /**
       * Absolute index-point shift.
       */
      points: number;
    }
  | {
      /**
       * Curve identifier.
       */
      curve_id: Id;
      kind: "vol_index_node_pts";
      /**
       * How to handle tenors not in the curve.
       */
      match_mode: TenorMatchMode;
      /**
       * Pairs of node label (see [`TenorMatchMode`]) and absolute index points.
       */
      nodes: [string, number][];
    }
  | {
      kind: "base_corr_parallel_pts";
      /**
       * Absolute shift in decimal correlation (`0.02` = +0.02).
       */
      points: number;
      /**
       * Exact source ID with credit-index, maturity and model bindings.
       * The same qualification applies to a zero shift or empty selection.
       */
      surface_id: Id;
    }
  | {
      /**
       * Unique original-pool detachments in whole basis points from 0 through
       * 10,000, e.g. 700 for 7%. Each must identify an exact curve knot.
       * Omitting the filter selects all knots and an empty list selects none.
       */
      detachment_bp?: number[] | null;
      kind: "base_corr_bucket_pts";
      /**
       * Absolute shift in decimal correlation (`0.02` = +0.02).
       */
      points: number;
      /**
       * Exact source ID with credit-index, maturity and model bindings.
       * The same qualification applies to a zero shift or empty selection.
       */
      surface_id: Id;
    }
  | {
      kind: "vol_surface_parallel_pct";
      /**
       * Percentage change in volatility.
       */
      pct: number;
      /**
       * Volatility-surface identifier.
       */
      vol_surface_id: Id;
    }
  | {
      /**
       * Native source years (`time:0.25`), ISO date, or unadjusted calendar tenor
       * from the execution date (`3M`) or explicit origin (`2025-01-31+3M`).
       * Dated selectors require the surface expiry clock. A bare tenor also
       * requires the execution date to equal the clock's calibration date.
       */
      expiries?: string[] | null;
      kind: "vol_surface_bucket_pct";
      /**
       * Relative percentage of each selected annual sigma, at least -100.
       */
      pct: number;
      /**
       * Exact strike or underlying tenor filter in native grid units.
       */
      secondary?: VolSurfaceFilter | null;
      /**
       * Exact volatility-surface identifier.
       */
      vol_surface_id: Id;
    }
  | {
      kind: "stmt_forecast_percent";
      /**
       * Statement node identifier.
       */
      node_id: Id;
      /**
       * Percentage change to apply.
       */
      pct: number;
    }
  | {
      kind: "stmt_forecast_assign";
      /**
       * Statement node identifier.
       */
      node_id: Id;
      /**
       * Finite scalar or exact Money in the node's currency.
       */
      value: AmountOrScalar;
    }
  | {
      /**
       * The rate binding specification to apply.
       */
      binding: RateBindingSpec;
      kind: "rate_binding";
    }
  | {
      /**
       * Attributes to match. Matching uses AND semantics with
       * case-sensitive key/value comparison. Empty strings differ from absent values.
       */
      attrs: {
        [k: string]: string;
      };
      /**
       * Basis point shift to apply.
       */
      bp: number;
      kind: "instrument_spread_bp_by_attr";
    }
  | {
      /**
       * Instrument types to shock; at least one.
       */
      instrument_types: InstrumentType[];
      kind: "instrument_price_pct_by_type";
      /**
       * Percentage price change.
       */
      pct: number;
    }
  | {
      /**
       * Basis point shift to apply.
       */
      bp: number;
      /**
       * Instrument types to shock; at least one.
       */
      instrument_types: InstrumentType[];
      kind: "instrument_spread_bp_by_type";
    }
  | {
      /**
       * Additive decimal correlation change. A value of 0.01 adds one point.
       */
      delta_pts: number;
      /**
       * Ordered, nonempty list of distinct top-level deal IDs.
       *
       * @minItems 1
       */
      instrument_ids: [string, ...string[]];
      kind: "asset_correlation_pts";
    }
  | {
      /**
       * Replacement default model (annual CDR or SDA curve).
       */
      default_spec?: DefaultModelSpec | null;
      kind: "structured_credit_assumptions";
      /**
       * Replacement prepayment model (annual CPR or PSA curve).
       */
      prepayment_spec?: PrepaymentModelSpec | null;
      /**
       * Replacement recovery rate and recovery lag.
       */
      recovery_spec?: RecoveryModelSpec | null;
    }
  | {
      /**
       * Additive rate shift in basis points.
       */
      bp: number;
      /**
       * Rate curve family (Discount, Forward, HazardIntensity, ParCDS or Inflation).
       */
      curve_kind: CurveKind;
      /**
       * Discount curve for par-CDS hazard-curve recalibration.
       *
       * Required when `curve_kind` is `ParCDS` and rejected for every other
       * kind; propagated to each expanded [`OperationSpec::CurveParallelBp`].
       */
      discount_curve_id?: Id | null;
      kind: "hierarchy_curve_parallel_bp";
      /**
       * Hierarchy target to resolve to curves.
       */
      target: HierarchyTarget;
    }
  | {
      kind: "hierarchy_commodity_curve_parallel_pct";
      /**
       * Percentage change, such that `5.0` raises prices by five percent.
       */
      pct: number;
      /**
       * Predicate identifying the target commodity curves.
       */
      target: HierarchyTarget;
    }
  | {
      kind: "hierarchy_vol_surface_parallel_pct";
      /**
       * Percentage change in volatility.
       */
      pct: number;
      /**
       * Hierarchy target to resolve to surfaces.
       */
      target: HierarchyTarget;
    }
  | {
      kind: "hierarchy_equity_price_pct";
      /**
       * Percentage price change.
       */
      pct: number;
      /**
       * Hierarchy target to resolve to equity IDs.
       */
      target: HierarchyTarget;
    }
  | {
      kind: "hierarchy_base_corr_parallel_pts";
      /**
       * Absolute shift in decimal correlation (`0.02` = +0.02).
       */
      points: number;
      /**
       * Hierarchy target to resolve to surfaces.
       */
      target: HierarchyTarget;
    }
  | {
      /**
       * Continue with shocks after the roll. False requires a sole operation.
       */
      apply_shocks: boolean;
      kind: "time_roll_forward";
      /**
       * YYYY-MM-DD for exact dates or a positive tenor such as 1M for all other modes.
       */
      period: string;
      /**
       * Observation, volatility, carry and hazard elections for this roll.
       */
      policy: TimeRollPolicy;
      /**
       * Explicit date interpretation and business-day convention.
       */
      roll_mode: TimeRollMode;
    };
/**
 * Hazard-curve changes that do not shock a CDS spread.
 */
export type HazardAction =
  | {
      /**
       * Exact discount dependency in the recorded calibration.
       */
      discount_curve_id: Id;
      kind: "refit_original";
    }
  | {
      /**
       * Exact discount dependency in the recorded calibration.
       */
      discount_curve_id: Id;
      kind: "recovery_replay";
      /**
       * Replacement fractional recovery in [0, 1).
       */
      recovery_rate: number;
    }
  | {
      kind: "frozen_recovery";
      /**
       * Replacement fractional recovery in [0, 1].
       */
      recovery_rate: number;
    };
/**
 * Provider-selection purpose of a point-date FX query (record
 * CORE-CONVENTIONS-013 #1/#2).
 *
 * The policy tells a provider which source purpose the rate serves; it does
 * not calculate dates or choose spot versus forward. There is no default:
 * every query names its policy. Period averages are not point queries; an
 * owner that needs one computes the oriented aggregate itself.
 */
export type FxConversionPolicy = "cashflow_date" | "period_end";
/**
 * Identifies which family of curve an operation targets.
 *
 * These variants map to the market data collections exposed by
 * `finstack_quant_core::market_data::context::MarketContext`.
 * They also determine which quoting and interpolation conventions apply when
 * downstream helpers extract rates or apply node shocks.
 */
export type CurveKind = "discount" | "forward" | "par_cds" | "hazard_intensity" | "inflation" | "commodity";
/**
 * Strategy for aligning node shocks with the original source grid.
 *
 * A node label selects an exact ISO date (`2026-01-15`), a native coordinate
 * (`time:0.25`, signed for rate factors relative to the conditioning
 * reference), or an unadjusted tenor from a named origin
 * (`2025-01-15+1Y`). A tenor alone uses the selected curve's base date and
 * no business-day adjustment, except for a par-CDS quote tenor which uses
 * its calibration rule. A zero tenor is invalid. Use `time:0` to select an
 * actual commodity or volatility-index origin pillar. Discount and forward
 * coordinates are differences on the original source clock from the current
 * conditioning reference. CPI and price coordinates use original source time.
 * No approximate-year alias or nearest-knot matching is performed.
 *
 * [`TenorMatchMode::Exact`] requires each requested tenor to coincide with an
 * eligible original pillar and moves only that pillar by the node's size.
 * Repeated targets are invalid, including aliases for the same pillar.
 *
 * [`TenorMatchMode::Interpolate`] reads the nodes as a **shock curve in
 * time**: linear in time between adjacent requested tenors, flat before the
 * first and after the last. Every native pillar of the target curve moves by
 * the shock curve's value at that pillar's time, in the coordinate each kind
 * shocks (continuous zero rate for discount and forward curves, annual CPI
 * growth for inflation, par spread quotes for par-CDS, ending intensity
 * parameters for hazard intensity, relative price for
 * commodity, absolute points for volatility index). A pillar exactly at a
 * requested tenor moves by that node's size; a pillar between two requested
 * tenors `t₁ < t < t₂` moves by `s₁ + (s₂ − s₁)(t − t₁)/(t₂ − t₁)`. A single
 * node is therefore a parallel shift, and any steepener, flattener or twist
 * applies as written. Equal-size requests resolving to the same coordinate
 * coalesce. Conflicting sizes are invalid. Between pillars the curve follows its own
 * interpolation of the moved pillars, so a requested tenor that is not a
 * pillar is not guaranteed to move by exactly its size where the shock
 * curve has a kink between two pillars. A requested tenor outside the
 * pillar range emits [`Warning::TenorExtrapolated`](crate::warning::Warning::TenorExtrapolated).
 * An inflation curve's base CPI and a par-CDS curve's origin have no pillar
 * to move.
 */
export type TenorMatchMode = "exact" | "interpolate";
/**
 * Semantic meaning of the secondary axis on a [`VolSurface`].
 *
 * Most option surfaces are defined on `expiry × strike`, but some calibration
 * workflows materialize ATM matrices on `expiry × tenor`. Keeping the axis type
 * explicit prevents consumers from accidentally interpreting tenor buckets as
 * strikes.
 */
export type VolSurfaceAxis = "strike" | "tenor";
/**
 * Value that can be currency-aware or unitless.
 *
 * Used for node values that can represent:
 * - **Amount**: Currency-aware monetary values (e.g., USD 1,000,000)
 * - **Scalar**: Unitless values (e.g., ratios, percentages, counts)
 */
export type AmountOrScalar = Money | number;
/**
 * Compounding convention for interest rates.
 *
 * Used to specify how interest rates should be quoted or converted.
 * All variants produce mathematically equivalent discount factors when
 * applied consistently.
 *
 * # Relationship Between Conventions
 *
 * For a given discount factor DF at time t, the rates under different
 * conventions are related by:
 *
 * ```text
 * DF = e^(-r_cc × t)                    [Continuous]
 *    = (1 + r_ann)^(-t)                 [Periodic(1)]
 *    = (1 + r_per/n)^(-n×t)             [Periodic(n)]
 *    = 1 / (1 + r_simple × t)           [Simple]
 * ```
 *
 * # Ordering of Rates
 *
 * For a common discount factor below one, annual and simple rates both exceed
 * the continuous rate. Their ordering depends on the maturity `t` in years:
 * `r_annual > r_simple` for `0 < t < 1`, they agree at `t = 1`, and
 * `r_simple > r_annual` for `t > 1`.
 */
export type Compounding =
  | "continuous"
  | {
      periodic: number;
    }
  | "simple";
/**
 * Financial source for a statement assumption. A projection identifies both
 * the contractual index and its elected projection evaluator.
 */
export type RateSource =
  | {
      /**
       * Exact discounting source identifier.
       */
      curve_id: Id;
      kind: "discount";
    }
  | {
      /**
       * Exact projection identifier, including a registered overnight role.
       */
      curve_id: Id;
      /**
       * Exact contractual index, without a fixing-series prefix.
       */
      index_id: Id;
      kind: "projection";
    };
/**
 * Strongly-typed instrument classification for pricer dispatch.
 *
 * Each variant represents a distinct instrument type with its own pricing
 * logic and risk characteristics. Used by the pricing registry to route
 * instruments to appropriate pricer implementations.
 */
export type InstrumentType =
  | "bond"
  | "credit_default_swap"
  | "cds_index"
  | "cds_tranche"
  | "cds_option"
  | "interest_rate_swap"
  | "cap_floor"
  | "swaption"
  | "bermudan_swaption"
  | "basis_swap"
  | "basket"
  | "convertible_bond"
  | "deposit"
  | "equity_option"
  | "fx_option"
  | "fx_spot"
  | "fx_swap"
  | "xccy_swap"
  | "inflation_linked_bond"
  | "inflation_swap"
  | "yoy_inflation_swap"
  | "inflation_cap_floor"
  | "interest_rate_future"
  | "variance_swap"
  | "fx_variance_swap"
  | "equity"
  | "repo"
  | "forward_rate_agreement"
  | "structured_credit"
  | "private_markets_fund"
  | "revolving_credit"
  | "asian_option"
  | "barrier_option"
  | "lookback_option"
  | "quanto_option"
  | "autocallable"
  | "cms_option"
  | "cms_swap"
  | "cliquet_option"
  | "range_accrual"
  | "fx_barrier_option"
  | "term_loan"
  | "discounted_cash_flow"
  | "real_estate_asset"
  | "levered_real_estate_equity"
  | "trs_equity"
  | "trs_fixed_income_index"
  | "bond_future"
  | "commodity_forward"
  | "commodity_swap"
  | "commodity_spot_option"
  | "commodity_asian_option"
  | "commodity_swaption"
  | "commodity_spread_option"
  | "volatility_index_future"
  | "fx_forward"
  | "ndf"
  | "agency_mbs_passthrough"
  | "agency_tba"
  | "dollar_roll"
  | "agency_cmo"
  | "fx_digital_option"
  | "fx_touch_option"
  | "tarn"
  | "cms_spread_option"
  | "callable_range_accrual"
  | "snowball"
  | "composite"
  | "commodity_future"
  | "fx_future"
  | "equity_future"
  | "equity_total_return_future"
  | "interest_rate_future_option"
  | "equity_future_option"
  | "fx_future_option"
  | "commodity_future_option"
  | "volatility_index_future_option"
  | "asset_backed_facility"
  | "structured_credit_tranche";
/**
 * Immutable default assumptions, checked across the entire model horizon.
 */
export type DefaultModelSpec = DefaultCurve;
/**
 * Default curve shape.
 */
export type DefaultCurve =
  | {
      /**
       * Annual decimal CDR in `[0, 1]`.
       */
      cdr: number;
      curve: "constant";
    }
  | {
      curve: "sda_age";
      /**
       * Speed multiplier (1.0 = 100% SDA)
       */
      speed_multiplier: number;
    }
  | {
      /**
       * Annual CDR per month of seasoning as decimals, month 1 first.
       *
       * @minItems 1
       * @maxItems 4294967295
       */
      annual_cdr: [number, ...number[]];
      curve: "vector";
    }
  | {
      /**
       * Cumulative net loss in percent of the original balance per month
       * of seasoning (`1.5` = 1.5%), non-decreasing, month 1 first; the
       * last value is held.
       *
       * @minItems 1
       * @maxItems 4294967295
       */
      cumulative_net_loss_pct: [number, ...number[]];
      curve: "cumulative_loss";
      /**
       * Loss severity as a decimal fraction of defaulted par in `(0, 1]`.
       */
      severity: number;
    }
  | {
      /**
       * Nonnegative relative weights by seasoning year. At least one weight must
       * be positive. For instance, `[1, 3]` allocates 25% and 75%.
       *
       * @minItems 1
       * @maxItems 357913941
       */
      annual_weights: [number, ...number[]];
      /**
       * Lifetime defaults as a decimal fraction of the original balance.
       */
      cumulative_default_rate: number;
      curve: "timing";
    };
/**
 * An immutable prepayment assumption. Every parameter is checked at construction
 * and on deserialization, including rates that apply only to future months.
 */
export type PrepaymentModelSpec = PrepaymentCurve;
/**
 * Curve parameters for inspection and risk transformations.
 * Only a validated [`PrepaymentModelSpec`] can evaluate mortality.
 */
export type PrepaymentCurve =
  | {
      /**
       * Annual decimal CPR in [0, 1].
       */
      cpr: number;
      curve: "constant";
    }
  | {
      curve: "psa";
      /**
       * Nonnegative speed multiplier (1.0 = 100% PSA).
       */
      speed_multiplier: number;
    }
  | {
      curve: "lockout";
      /**
       * Initial number of months with zero prepayment.
       */
      lockout_months: number;
      /**
       * Annual decimal CPR after lockout, in [0, 1].
       */
      post_lockout_cpr: number;
    }
  | {
      curve: "abs";
      /**
       * Monthly fraction of the original loan count in [0, 1].
       */
      speed: number;
    }
  | {
      /**
       * Annual decimal CPRs, month one first.
       *
       * @minItems 1
       * @maxItems 4294967295
       */
      annual_cpr: [number, ...number[]];
      curve: "vector";
    };
/**
 * Immutable, validated assumptions with exactly one primary credit input.
 */
export type RecoveryModelSpec = RecoveryCurve;
/**
 * Primary recovery input and its associated receipt lag.
 */
export type RecoveryCurve =
  | {
      curve: "constant";
      /**
       * Unsigned calendar months after default.
       */
      lag_months: number;
      /**
       * Primary recovery fraction in [0, 1].
       */
      rate: number;
    }
  | {
      curve: "vector";
      /**
       * Unsigned calendar months after default.
       */
      lag_months: number;
      /**
       * Loss fractions in [0, 1], starting with month one and holding the last value.
       *
       * @minItems 1
       * @maxItems 4294967295
       */
      severity_by_month: [number, ...number[]];
    };
/**
 * A predicate for filtering nodes by their tags.
 */
export type TagPredicate =
  | {
      equals: {
        /**
         * Non-blank tag key to match.
         */
        key: string;
        /**
         * Expected tag value.
         */
        value: string;
      };
    }
  | {
      in: {
        /**
         * Non-blank tag key to match.
         */
        key: string;
        /**
         * Accepted tag values.
         */
        values: string[];
      };
    }
  | {
      exists: {
        /**
         * Non-blank tag key that must be present.
         */
        key: string;
      };
    };
/**
 * Publication policy for observations crossed during a roll.
 */
export type RollFixings = "preserve" | "project";
/**
 * Treatment of the calibrated numeric expiry axes during a roll.
 */
export type RollVolatility = "preserve" | "constant_tenor";
/**
 * Explicit civil date or positive tenor plus one final adjustment.
 */
export type TimeRollMode =
  | "exact_date"
  | "calendar_days"
  | "weekends_only_modified_following"
  | "following"
  | "modified_following"
  | "preceding"
  | "modified_preceding";
/**
 * Source provenance of an issuer's idiosyncratic vol estimate.
 */
export type AdderVolSource =
  | "from_history"
  | {
      bucket_peer_proxy: {
        /**
         * Number of issuers with measured, non-overridden history in the bucket.
         */
        eligible_count: number;
        /**
         * Dotted bucket path used as proxy (e.g. `"IG.EU.FIN"`).
         */
        peer_bucket: string;
        /**
         * Why the issuer did not qualify for a history estimate.
         */
        reason: ResidualUnavailable;
      };
    }
  | {
      global_peer_proxy: {
        /**
         * Number of issuers with measured, non-overridden history in the pool.
         */
        eligible_count: number;
        /**
         * Why the issuer did not qualify for a history estimate.
         */
        reason: ResidualUnavailable;
      };
    }
  | "caller_supplied";
/**
 * Reason the issuer cannot supply an independent residual volatility estimate.
 */
export type ResidualUnavailable = "singleton" | "insufficient_history";
/**
 * A cap on the magnitude of one adjustment. The adjustment keeps its sign.
 * Each cap applies to its own adjustment only; it is not a shared basket.
 */
export type AdjustmentCap =
  | {
      /**
       * Non-negative limit: a scalar for a scalar target, money in the
       * target's currency for a monetary one.
       */
      amount: AmountOrScalar;
      type: "absolute";
    }
  | {
      /**
       * When `base_node` is the target: size the cap against its reported
       * value (the default) or against the reported value plus every
       * earlier applied adjustment. Any other base node is always read at
       * its reported value.
       */
      base_mode?: CapBaseMode;
      /**
       * Node the cap is sized against; it must share the target's units.
       */
      base_node: string;
      /**
       * Non-negative decimal fraction of the base (0.30 for 30%). It may
       * exceed 1.
       */
      fraction: number;
      type: "reference";
    };
/**
 * How a self-referential cap base (where `base_node == target_node`) is
 * resolved each period.
 */
export type CapBaseMode = "reported" | "progressive";
/**
 * Defines how an adjustment value is derived.
 */
export type AdjustmentValue =
  | {
      /**
       * Map of period_id -> signed amount
       */
      amounts: {
        [k: string]: AmountOrScalar;
      };
      type: "fixed";
    }
  | {
      /**
       * Signed decimal fraction to apply (0.05 for 5%)
       */
      fraction: number;
      /**
       * Node ID to reference (e.g., "revenue")
       */
      node_id: string;
      type: "fraction_of_node";
    };
/**
 * Selects which adjustments share an aggregate cap basket.
 */
export type BasketSelector =
  | {
      /**
       * Identifiers matching [`Adjustment::id`].
       */
      ids: string[];
      type: "adjustment_ids";
    }
  | {
      /**
       * Category labels matched against [`Adjustment::category`].
       */
      categories: string[];
      type: "categories";
    };
/**
 * Servicer advancing policy for missed principal and interest.
 */
export type AdvancingPolicy =
  | {
      policy: "none";
    }
  | {
      policy: "principal_and_interest";
      /**
       * Cap on advances outstanding as a percent of the delinquent
       * balance (`100.0` = advance up to the full delinquent balance).
       */
      recoverability_cap_pct: number;
      /**
       * `true` reimburses non-recoverable advances from all pool
       * collections at the top of the waterfall (the trust bears the
       * shortfall); `false` (default) leaves them with the servicer.
       */
      reimburse_from_collections?: boolean;
    };
/**
 * Agency program enumeration.
 *
 * Identifies the government-sponsored enterprise (GSE) or government agency
 * that guarantees the mortgage-backed security.
 *
 * # GNMA Programs
 *
 * Ginnie Mae has two distinct programs with different payment delay conventions:
 * - **GNMA I**: Single-issuer pools with a 45-day stated delay. Payments on the 15th.
 * - **GNMA II**: Multi-issuer pools with a 50-day stated delay. Payments on the 20th.
 *
 * Use `GnmaI` or `GnmaII` to select the appropriate convention. Their
 * persisted values are exactly `gnma_i` and `gnma_ii`, respectively.
 */
export type AgencyProgram = "fnma" | "fhlmc" | "gnma_i" | "gnma_ii";
/**
 * Explicit resolution of each name's period default.
 */
export type PoolGranularity = "per_name" | "conditional_fraction";
/**
 * Short-rate lattice used by the rates-only bond tree.
 *
 * Selected by `instrument_pricing_overrides.model_config.tree_model`; when the
 * field is absent the bond tree uses Hull-White.
 */
export type ShortRateTreeModel = "hull_white" | "black_derman_toy" | "black_karasinski";
/**
 * Policy for evaluating volatility surfaces outside their calibrated grid.
 *
 * Market-standard production systems typically make this choice explicit because
 * extrapolation can materially affect PV and greeks.
 *
 * # Market Standards
 *
 * - **Error**: Conservative approach for production systems; forces explicit handling.
 * - **Clamp**: Simple flat extrapolation; common for quick prototyping.
 */
export type VolSurfaceExtrapolation = "error" | "clamp";
/**
 * Risk calculation basis for callable/putable bonds.
 *
 * Selects whether analytical risk metrics (duration, convexity, DV01) evaluate
 * the maturity/workout cashflow path under quoted yields or reprice the embedded
 * option via the callable OAS/tree model.
 */
export type BondRiskBasis = "bullet_discountable" | "callable_oas";
/**
 * Linear (first-order) or iterative (full-reprice root-find) solve mode.
 *
 * # Why the two modes disagree
 *
 * The gap between them is usually **not** dominated by convexity. `Linear`
 * divides by the sensitivity measured at `as_of`, whereas `Iterative`
 * reprices at the horizon date, where the instrument has less remaining time
 * and therefore a different sensitivity. On a 5Y bond over a 6M horizon the
 * two differ by several percent even though convexity over the ~9bp solved
 * shift contributes only a fraction of that. The gap grows with horizon
 * length, not just with curvature.
 *
 * `Iterative` is the more accurate answer where it is supported; `Linear` is
 * the fast approximation and the default.
 */
export type BreakevenMode = "linear" | "iterative";
/**
 * Which valuation parameter to solve the breakeven for.
 *
 * # Result units
 *
 * The breakeven metric is a bare `f64` whose unit depends on the target. Read
 * the per-variant docs before interpreting a value:
 *
 * | Target             | Sensitivity     | Result unit          |
 * |--------------------|-----------------|----------------------|
 * | `ZSpread`          | CS01            | basis points         |
 * | `Ytm`              | DV01            | basis points         |
 * | `Oas`              | unavailable (no dedicated OAS sensitivity metric) | basis points |
 * | `ImpliedVol`       | Vega            | vol points (1 = 1%)  |
 * | `BaseCorrelation`  | Correlation01   | correlation points   |
 * | `Price`            | Delta           | underlying points    |
 * | `Fx`               | FX01            | relative percent     |
 * | `VolIndex`         | DeltaVol        | index points         |
 * | `Wacc`             | DCF WACC01      | basis points         |
 * | `DiscountRate`     | property rate01 | basis points         |
 * | `Nav`              | NAV01           | relative percent     |
 * | `BasketMark`       | BasketMarkShock | relative percent     |
 */
export type BreakevenTarget =
  | "z_spread"
  | "ytm"
  | "implied_vol"
  | "base_correlation"
  | "oas"
  | "price"
  | "fx"
  | "vol_index"
  | "wacc"
  | "discount_rate"
  | "nav"
  | "basket_mark";
/**
 * Day basis used to convert annual analytic option theta into a per-day amount.
 *
 * Applied by the analytic-theta pricers (EquityOption, FxOption,
 * FxDigitalOption) through `metric_pricing_overrides.theta_day_basis`.
 */
export type ThetaDayBasis = "calendar_365" | "trading_252";
/**
 * Finite JSON number in the open interval `(0.5, 1)`.
 */
export type TailConfidenceF64Wire = number;
/**
 * VaR calculation method.
 */
export type VarMethod = "full_revaluation" | "taylor_approximation";
/**
 * Pool type classification.
 *
 * Labels a pool as generic (TBA-eligible) or specified. The label is
 * informational metadata carried with the instrument: pricing, prepayment
 * and metrics treat both variants identically.
 */
export type PoolType = "generic" | "specified";
/**
 * CMO tranche type enumeration.
 */
export type CmoTrancheType = "sequential" | "pac" | "support" | "interest_only" | "principal_only" | "accrual";
/**
 * SIFMA MBS settlement class.
 *
 * SIFMA publishes distinct settlement dates for four classes of agency MBS.
 * The class determines which specific settlement date applies within a given
 * month. There is no default class: every lookup selects one explicitly. See <https://www.sifma.org/resources/general/mbs-notification-and-settlement-dates/>.
 */
export type SifmaSettlementClass = "a" | "b" | "c" | "d";
/**
 * TBA term enumeration (original loan term).
 */
export type TbaTerm = "fifteen_year" | "twenty_year" | "thirty_year";
/**
 * The explicit selection of every modeled node (`"all"`).
 */
export type AllNodes = "all";
/**
 * Allocation mode within a tier
 */
export type AllocationMode = "sequential" | "pro_rata";
/**
 * Event that ends the revolving period early and turns the facility out
 * (principal collections then repay the lender sequentially).
 */
export type AmortizationEvent =
  | {
      /**
       * Date revolving stops.
       */
      date: DateWire;
      kind: "date";
    }
  | {
      kind: "cumulative_loss";
      /**
       * Loss threshold as a decimal fraction of the original collateral
       * (`0.04` = 4%), in `(0, 1]`.
       */
      max_cumulative_loss: number;
    }
  | {
      kind: "excess_spread";
      /**
       * Excess-spread floor as an annual decimal (`0.01` = 1%).
       */
      min_excess_spread_3m: number;
    };
/**
 * Amortization specification for principal over time.
 *
 * Describes how principal amortizes or is exchanged during the life of the contract.
 * Used by instruments (e.g., bonds, term loans) and cashflow legs for consistent behavior.
 */
export type AmortizationSpec =
  | "none"
  | {
      linear_to: {
        /**
         * Target remaining principal at the end of the amortization schedule.
         */
        final_notional: Money;
      };
    }
  | {
      step_remaining: {
        /**
         * Ordered list of `(date, remaining_principal_after_amortization)`.
         */
        schedule: [DateWire, Money][];
      };
    }
  | {
      percent_of_original_per_period: {
        /**
         * Exact fraction in `[0, 1]`, encoded as a decimal string. `"0.05"` repays
         * 5% of original principal per boundary, with no annualization.
         */
        fraction: DecimalWire;
      };
    }
  | {
      percent_of_remaining_per_period: {
        /**
         * Exact fraction in `[0, 1]`, encoded as a decimal string. `"0.05"` repays
         * 5% of the remaining balance per boundary, with no annualization.
         */
        fraction: DecimalWire;
      };
    }
  | {
      linear_between: {
        /**
         * Economic end of amortization (full repayment), which must be an
         * actual coupon accrual boundary on or before the effective terminal
         * accrual date. Cash settlement may follow this date due to payment lag.
         */
        end: DateWire;
        /**
         * Economic amortization start, on or after issue; installments fall
         * on coupon accrual boundaries strictly after it.
         */
        start: DateWire;
      };
    }
  | {
      custom_principal: {
        /**
         * List of `(date, principal_amount)` exchanges; amounts are absolute cashflows.
         */
        items: [DateWire, Money][];
      };
    }
  | {
      sculpted: {
        /**
         * Strictly increasing economic dates and signed amounts in the loan currency.
         */
        items: [DateWire, Money][];
      };
    }
  | {
      level_payment: {
        /**
         * Optional total amortization period count (must be at least the number
         * of active coupon boundaries; values greater than the active count
         * leave a natural balloon redeemed as `CFKind::Notional` at maturity).
         * Mutually exclusive with `final_notional`.
         */
        amortization_periods?: number | null;
        /**
         * Optional economic end of level-payment amortization (defaults to the
         * terminal coupon accrual boundary).
         */
        end?: DateWire | null;
        /**
         * Optional target remaining balloon principal at `end`. Mutually
         * exclusive with `amortization_periods`. Defaults to zero when neither
         * is set.
         */
        final_notional?: Money | null;
        /**
         * Policy for floating-rate resets and step-up coupon changes. Defaults
         * to [`LevelPaymentResetPolicy::ReamortizeOnReset`].
         */
        reset_policy?: LevelPaymentResetPolicy;
        /**
         * Optional economic amortization start (interest-only grace period ends
         * on `start`; installments fall on coupon boundaries strictly after it).
         * Defaults to the issue date.
         */
        start?: DateWire | null;
      };
    }
  | {
      weighted_schedule: {
        /**
         * Optional economic end of weighted amortization (defaults to the
         * terminal coupon accrual boundary).
         */
        end?: DateWire | null;
        /**
         * Optional target remaining principal after the weighted schedule
         * completes. Defaults to zero.
         */
        final_notional?: Money | null;
        /**
         * Optional economic amortization start (grace/IO period ends on `start`;
         * weights apply to coupon boundaries strictly after it). Defaults to
         * the issue date.
         */
        start?: DateWire | null;
        /**
         * Non-negative period weights aligned 1-to-1 with active coupon
         * boundaries in `(start, end]`. Must be non-empty with strictly
         * positive sum.
         */
        weights: number[];
      };
    };
/**
 * Policy controlling how [`AmortizationSpec::LevelPayment`] responds to
 * coupon rate changes (floating-rate resets or step-up coupon steps).
 */
export type LevelPaymentResetPolicy = "reamortize_on_reset" | "fixed_payment_cap_zero" | "fixed_payment_negative_amort";
/**
 * Anti-dilution protection applied to conversion terms.
 */
export type AntiDilutionPolicy = "none" | "full_ratchet" | "weighted_average";
/**
 * What one applied shock was applied to.
 */
export type AppliedShockTarget =
  | {
      scope: "market";
      /**
       * Concrete market-data target that was shocked.
       */
      target: ScenarioMarketTarget;
    }
  | {
      /**
       * Zero-based inventory indices of the instruments the shock changed,
       * ascending.
       */
      indices: number[];
      /**
       * Ordered parameter observations, including valid identities.
       */
      overrides: InstrumentOverrideEffect[];
      scope: "instruments";
    };
/**
 * A concrete market-data target changed while applying a scenario.
 *
 * Targets are recorded from hierarchy-expanded operations together with the
 * effects that were actually accepted by the engine. Consequently, every
 * identifier is a resolved market identifier rather than an unresolved
 * hierarchy path or a best-effort reconstruction of the original spec.
 */
export type ScenarioMarketTarget =
  | {
      /**
       * Concrete identifier changed in that collection.
       */
      curve_id: Id;
      /**
       * Curve family used to select the market-data collection.
       */
      curve_kind: CurveKind;
      kind: "curve";
    }
  | {
      /**
       * Concrete volatility-index curve identifier.
       */
      curve_id: Id;
      kind: "volatility_index";
    }
  | {
      kind: "base_correlation";
      /**
       * Concrete base-correlation surface identifier.
       */
      surface_id: Id;
    }
  | {
      kind: "vol_surface";
      /**
       * Concrete volatility-surface identifier.
       */
      vol_surface_id: Id;
    }
  | {
      kind: "equity_price";
      /**
       * Concrete `MarketContext::get_price` scalar identifier.
       */
      spot_id: Id;
    }
  | {
      /**
       * Base currency strengthened or weakened by the operation.
       */
      base: Currency;
      kind: "fx";
      /**
       * Quote currency used for the shocked rate.
       */
      quote: Currency;
    };
/**
 * Instrument parameter whose stored value was observed during application.
 */
export type InstrumentParameter = "price_decimal" | "spread_bp" | "default_copula";
/**
 * Size and shape of one applied shock.
 *
 * Sizes are the shock as requested on the (hierarchy-expanded) operation, in
 * that operation's own quote space, with the resolved location where the
 * engine produced one. The elected hazard action distinguishes original
 * quote refits and frozen recovery from additive shocks.
 */
export type ShockMagnitude =
  | {
      /**
       * Selected deals and notes, including unchanged replacements.
       */
      changes: CollateralChange[];
      kind: "collateral_assumptions";
    }
  | {
      /**
       * Admitted post-shock spot on the same share and currency basis.
       */
      after: MarketScalar;
      /**
       * Exact Money or qualified numeric spot before the action.
       */
      before: MarketScalar;
      kind: "equity";
      /**
       * Percentage unit of the request.
       */
      unit: ShockUnit;
      /**
       * Requested relative change, expressed in percent.
       */
      value: number;
    }
  | {
      /**
       * Reference rate read from the admitted replacement matrix.
       */
      after: number;
      /**
       * Complete replacement, retaining independent reverse quotes and generated directions.
       */
      after_state: FxMatrixState;
      /**
       * Reference rate before the shock, in quote currency per base unit.
       */
      before: number;
      /**
       * Complete frozen source used to resolve this action, excluding cache entries.
       */
      before_state: FxMatrixState;
      /**
       * Directed checks in currency order. Empty when no comparison applies.
       */
      comparisons: FxCrossComparison[];
      kind: "fx";
      /**
       * Effective date of the reference lookup and all cross comparisons.
       */
      on: DateWire;
      /**
       * Configured routing currency, absent for a direct-only matrix.
       */
      pivot?: Currency | null;
      /**
       * Purpose of the reference lookup and both legs.
       */
      policy: FxConversionPolicy;
      /**
       * Percentage unit of the request.
       */
      unit: ShockUnit;
      /**
       * Requested relative change in percent.
       */
      value: number;
    }
  | {
      /**
       * Selected replay basis and any absolute fractional recovery.
       */
      action: HazardAction;
      kind: "hazard_replay";
    }
  | {
      kind: "uniform";
      /**
       * Unit of `value`.
       */
      unit: ShockUnit;
      /**
       * Shock size in `unit`.
       */
      value: number;
    }
  | {
      kind: "key_rate";
      /**
       * Knot time the bump is centred on, in years on the curve's own time
       * axis.
       */
      time_years: number;
      /**
       * Unit of `value`.
       */
      unit: ShockUnit;
      /**
       * Bump size delivered at that knot, in `unit`. Under
       * `TenorMatchMode::Interpolate` this is the value at the knot's time
       * of the shock curve through the requested nodes.
       */
      value: number;
    }
  | {
      kind: "nodes";
      /**
       * Requested `(tenor, size)` nodes in operation order.
       */
      nodes: ShockNode[];
      /**
       * Unit of every node `value`.
       */
      unit: ShockUnit;
    }
  | {
      /**
       * Native meaning of the secondary coordinates, even without a filter.
       */
      axis: VolSurfaceAxis;
      /**
       * Selected quotes in source row-major order. Empty for intentional nonselection.
       */
      cells: VolCellChange[];
      /**
       * Resolved source years. Omission selects every row, an empty list selects none.
       */
      expiries_years?: number[] | null;
      /**
       * Represented multiplier applied to the selected annual sigmas.
       */
      factor: number;
      /**
       * On a flat surface the sole stored cell represents the whole level.
       */
      flat: boolean;
      kind: "vol_bucket";
      /**
       * Quote convention determining the units of annual sigma.
       */
      quote_type: VolQuoteType;
      /**
       * Exact secondary filter. Omission selects every column.
       */
      secondary?: VolSurfaceFilter | null;
      /**
       * Relative percentage.
       */
      unit: ShockUnit;
      /**
       * Authored relative change in percentage points.
       */
      value: number;
    }
  | {
      /**
       * Qualified maturities, model fingerprints and original fit quote IDs.
       */
      bindings: TrancheCorrelationBinding[];
      /**
       * Requested detachments in bp. Null selects all, an empty list none.
       */
      detachments_bp?: number[] | null;
      /**
       * Original roster, weight and hazard-role identity including the index ID.
       */
      exposure_fingerprint: string;
      /**
       * Construction identity of a fitted source. Absent for numeric inputs.
       */
      fit_fingerprint?: string | null;
      /**
       * Exact credit-index owner in the candidate market.
       */
      index_id: Id;
      kind: "base_correlation";
      /**
       * Levels for each selected coordinate, including unchanged knots.
       */
      levels: DetachmentChange[];
      /**
       * Unit of `value`.
       */
      unit: ShockUnit;
      /**
       * Shock size in `unit`.
       */
      value: number;
    };
/**
 * Single market observable that doesn't require a full curve.
 *
 * Represents point-in-time market data like spot prices, spreads, or unitless
 * parameters. Stored in [`MarketContext`](crate::market_data::context::MarketContext)
 * alongside curves for simple lookups.
 *
 * # Use Cases
 *
 * - **Spot prices**: Equity spots, commodity prices, FX spots
 * - **Recovery rates**: Credit recovery assumptions (unitless)
 * - **Correlation parameters**: Equity-FX correlation, basis correlations
 * - **Spreads**: Credit spreads, basis spreads (unitless or monetary)
 * - **Multipliers**: Beta, vega notionals, adjustment factors
 */
export type MarketScalar =
  | {
      equity_quote: {
        currency: Currency;
        value: number;
      };
    }
  | {
      unitless: number;
    }
  | {
      price: Money;
    };
/**
 * Unit in which an applied shock's size is expressed.
 */
export type ShockUnit = "bp" | "percent" | "absolute";
/**
 * Availability of a dimensionless discrepancy at the selected pivot.
 */
export type FxCrossOutcome =
  | {
      /**
       * Two-leg rate in units of the quote currency per base unit.
       */
      implied: number;
      /**
       * Absolute difference divided by the larger rate. Values above 1e-8 warn.
       */
      relative_difference: number;
      status: "compared";
    }
  | {
      /**
       * Failing leg or arithmetic failure from the frozen candidate.
       */
      reason: string;
      status: "unavailable";
    };
/**
 * Quoting convention of the volatilities stored on a [`VolSurface`].
 *
 * The same `vol_surface_id` channel is read by consumers with very different
 * expectations: rates calibrations typically read normal (Bachelier, absolute)
 * vols on an `expiry × tenor` ATM matrix, while equity/FX/swaption smile
 * consumers read Black (lognormal, relative) vols on `expiry × strike`. The
 * stored numbers are an order of magnitude apart (e.g. 0.008 normal vs 0.20
 * Black), so misreading one as the other silently mis-prices. Tagging the
 * quote type lets consumers enforce their convention via
 * [`VolSurface::require_quote_type`].
 */
export type VolQuoteType = "black_lognormal" | "shifted_black_lognormal" | "normal";
/**
 * Why direct dependency keys alone cannot prove safe position reuse.
 */
export type RepriceReason = "effective_date" | "fx_routing" | "volatility_index" | "unknown_target";
/**
 * Canonical family-typed identifier for an addressable entry in
 * [`MarketContext`](crate::market_data::context::MarketContext).
 *
 * Identifiers in `MarketContext` are namespace-local: the same `CurveId` may
 * coexist across distinct stores (for example a `VolSurface` and a
 * `ScalarTimeSeries`). `MarketDataTarget` pairs an exact [`CurveId`] with the
 * exact store and subkind to select without multi-store probing.
 */
export type MarketDataTarget =
  | {
      id: Id;
      kind: "discount_curve";
    }
  | {
      id: Id;
      kind: "forward_curve";
    }
  | {
      id: Id;
      kind: "parametric_curve";
    }
  | {
      id: Id;
      kind: "hazard_curve";
    }
  | {
      id: Id;
      kind: "inflation_curve";
    }
  | {
      id: Id;
      kind: "price_curve";
    }
  | {
      id: Id;
      kind: "vol_index_curve";
    }
  | {
      id: Id;
      kind: "base_correlation";
    }
  | {
      id: Id;
      kind: "vol_surface";
    }
  | {
      id: Id;
      kind: "price_scalar";
    }
  | {
      id: Id;
      kind: "unitless_scalar";
    }
  | {
      id: Id;
      kind: "series";
    };
/**
 * Rounding modes supported by the library (record CORE-CONVENTIONS-012 #8).
 *
 * There is no default mode: every financial rounding names one explicitly.
 */
export type RoundingMode = "bankers" | "midpoint_away_from_zero" | "toward_zero" | "floor" | "ceil";
/**
 * Input transformation as requested, including the quote basis of a binding.
 */
export type StatementRequest =
  | {
      kind: "percent";
      /**
       * Percentage change. Minus one hundred sets the value to zero.
       */
      pct: number;
    }
  | {
      kind: "assign";
      /**
       * Exact input in the series units.
       */
      value: AmountOrScalar;
    }
  | {
      /**
       * Typed factor source, accrual dates and annual decimal convention.
       */
      binding: RateBindingSpec;
      kind: "rate";
    };
/**
 * Tagged enum describing any built-in check in a serializable form.
 *
 * Each variant wraps its check struct, so the struct is the single schema;
 * the JSON shape is the struct's fields plus a `type` tag. Convert into a
 * boxed [`Check`] via [`BuiltinCheckSpec::to_check`].
 */
export type BuiltinCheckSpec =
  | (BalanceSheetArticulation & {
      type: "balance_sheet_articulation";
      [k: string]: unknown;
    })
  | (RetainedEarningsReconciliation & {
      type: "retained_earnings_reconciliation";
      [k: string]: unknown;
    })
  | (CashReconciliation & {
      type: "cash_reconciliation";
      [k: string]: unknown;
    })
  | (MissingValueCheck & {
      type: "missing_value";
      [k: string]: unknown;
    })
  | (SignConventionCheck & {
      type: "sign_convention";
      [k: string]: unknown;
    })
  | (NonFiniteCheck & {
      type: "non_finite";
      [k: string]: unknown;
    });
/**
 * Declared sign convention for a flow / magnitude input to a reconciliation
 * check.
 *
 * Each reconciliation declares its input expectation so callers can
 * validate data at construction time rather than at P&L
 * reconciliation. Previously each reconciliation embedded its sign
 * assumptions implicitly (e.g. `CapexReconciliation` expected
 * `capex_cf` to be a positive magnitude while INVARIANTS.md §3
 * documented the CFS convention as negative), which produced silent
 * cross-check failures on any model that used the other convention.
 *
 * # Variants
 *
 * * [`Self::MagnitudePositive`] — the value is a non-negative magnitude;
 *   direction (inflow vs outflow) is encoded in the reconciliation's
 *   formula via `+` / `-` operators. Used by capex, depreciation,
 *   dividends, and disposal magnitudes across the cross-statement
 *   reconciliations.
 * * [`Self::InflowPositive`] — the value is a signed flow where positive
 *   means "inflow" / "addition" and negative means "outflow" /
 *   "reduction". Used by `total_cash_flow` in `CashReconciliation` and
 *   `net_income` in `RetainedEarningsReconciliation`.
 */
export type SignConventionPolicy = "magnitude_positive" | "inflow_positive";
/**
 * Scope that determines which periods a check applies to.
 */
export type PeriodScope = "all_periods" | "actuals_only" | "forecast_only";
/**
 * The nodes a validity check covers: every modeled node, selected
 * explicitly, or a named list.
 *
 * The JSON form is the string `"all"` or an array of node identifiers.
 */
export type NodeSelection = AllNodes | Id[];
/**
 * Severity level for a check finding, ordered from least to most severe.
 */
export type CheckSeverity = "info" | "warning" | "error";
/**
 * Category that groups related checks together.
 */
export type CheckCategory =
  | "accounting_identity"
  | "cross_statement_reconciliation"
  | "internal_consistency"
  | "credit_reasonableness"
  | "data_quality";
/**
 * How a formula check judges its formula.
 */
export type FormulaCheckMode = "predicate" | "residual";
/**
 * Which explicit observations an evaluation may read.
 *
 * On the wire: `"full_snapshot"`, or `{"through": "2025-04-25"}`.
 */
export type ObservationCutoff =
  | "full_snapshot"
  | {
      through: DateWire;
    };
/**
 * Why a cell has no value although its node and period are valid.
 *
 * An unavailable cell is not an error: the model is well formed and the run
 * continues. Invalid arithmetic, an invalid mask and unrepresentable money
 * are errors instead and fail the run.
 */
export type UnavailableReason =
  | "missing_mask"
  | "hidden_by_cutoff"
  | "missing_input"
  | "undefined_base"
  | "missing_forecast_base"
  | "missing_peer_shock"
  | "missing_fx_quote";
/**
 * Which value source produced a statement cell (one node in one period).
 *
 * The evaluator resolves every unmasked cell by the precedence
 * `Value > Forecast > Formula`. The selected source is recorded on the cell,
 * including when that source's result is unavailable.
 */
export type CellSource = "value" | "forecast" | "formula";
/**
 * Whether a cell has a value, and if not, which kind of absence it is.
 */
export type CellStatus = "value" | "missing" | "masked" | "unavailable";
/**
 * Verdict of a check, or of a whole report, decided from every outcome
 * before any reporting filter is applied.
 */
export type CheckOutcome = "pass" | "fail" | "incomplete" | "unevaluated";
/**
 * Typed value carried by covenant thresholds, observations, and headroom.
 *
 * The three wire representations are disjoint JSON tokens:
 * - `Money`: JSON object `{"amount": "<decimal>", "currency": "<ISO>"}`
 * - `Decimal`: JSON string `"<decimal>"` (exact via [`finstack_quant_core::wire::DecimalWire`])
 * - `Scalar`: finite JSON number (ratios in turns, fractions, or dimensionless scalars)
 */
export type CovenantValue = Money | DecimalWire | number;
/**
 * Direction of inequality for numeric covenants.
 */
export type BoundKind = "at_most" | "at_least";
/**
 * Consequence of a covenant breach.
 */
export type CovenantConsequence =
  | {
      kind: "default";
    }
  | {
      /**
       * Exact non-negative increase in basis points (for example `"200"` or `"12.5"`).
       */
      bp_increase: DecimalWire;
      kind: "rate_increase";
    }
  | {
      kind: "cash_sweep";
      /**
       * Exact decimal fraction of excess cash flow to sweep, in `[0, 1]`.
       */
      sweep_fraction: DecimalWire;
    }
  | {
      kind: "block_distributions";
    }
  | {
      /**
       * Non-blank description of the collateral requirement.
       */
      description: string;
      kind: "require_collateral";
    }
  | {
      kind: "accelerate_maturity";
      /**
       * New accelerated maturity date; must be `>= execution_date` and earlier than current maturity.
       */
      new_maturity: DateWire;
    }
  | {
      kind: "draw_stop";
    }
  | {
      kind: "cash_trap";
      /**
       * Optional reserve account ID in a waterfall; falls back to retained cash when omitted.
       */
      reserve_id?: string | null;
      /**
       * Explicit exact fraction of distributable cash to trap, in `(0, 1]`.
       */
      trap_fraction: DecimalWire;
    };
/**
 * Outcome of attempting one captured consequence action against a target.
 */
export type ConsequenceApplicationOutcome = "applied" | "deferred_missing_input" | "failed";
/**
 * Basis under which a breach episode was cured.
 */
export type CureBasis = "numerical_recovery" | "documented_cure";
/**
 * Cure rule captured immutably when a breach episode opens.
 */
export type CureRule =
  | {
      kind: "no_cure_period";
    }
  | {
      /**
       * Captured non-negative cure period in calendar days.
       */
      cure_period_days: number;
      /**
       * Inclusive last date on which numerical recovery cures the episode.
       */
      deadline: DateWire;
      kind: "numerical_recovery";
    };
/**
 * Reason a built-in ratio covenant could not be meaningfully assessed.
 */
export type IndeterminateReason =
  "non_positive_denominator" | "negative_gross_leverage" | "negative_gross_leverage_and_non_positive_denominator";
/**
 * Whether a covenant is tested periodically or only upon an action.
 */
export type CovenantScope = "maintenance" | "incurrence";
/**
 * Source that produced the effective covenant threshold on a test date.
 */
export type ThresholdSource = "static" | "schedule" | "amendment";
/**
 * Enumeration of cash-flow kinds for classification and ordering.
 *
 * Used to distinguish between different types of cashflows for
 * proper sequencing, risk calculation, and accounting treatment.
 *
 * # Sign Convention
 *
 * The enum itself is **view agnostic**: individual instruments are
 * responsible for mapping these kinds into a holder or issuer view.
 * By convention in this crate:
 *
 * | Kind | Holder View (Long) | Issuer View (Short) |
 * |------|-------------------|---------------------|
 * | Interest (Fixed/Float) | Positive (receive) | Negative (pay) |
 * | Notional (initial) | Negative (pay) | Positive (receive) |
 * | Notional (final) | Positive (receive) | Negative (pay) |
 * | Amortization | Positive (receive) | Negative (pay) |
 * | PIK | Increases notional | Increases liability |
 * | Fee | Negative (pay) | Positive (receive) |
 *
 * When constructing cashflow schedules, instruments should apply the appropriate
 * sign based on the economic perspective being represented.
 *
 * # Cashflow Categories
 *
 * Variants are grouped by category:
 * - **Interest**: `Fixed`, `Floating`, `Stub`
 * - **Inflation**: `InflationCoupon`
 * - **Fees**: `Fee`, `CommitmentFee`, `UsageFee`, `FacilityFee`, `LcFee`, `FrontingFee`
 * - **Principal**: `Notional`, `PIK`, `Amortization`, `PrePayment`
 * - **Revolving**: `RevolvingDraw`, `RevolvingRepayment`
 * - **Credit Events**: `DefaultedNotional`, `Recovery`
 * - **Margin/Collateral**: `InitialMarginPost`, `VariationMarginPay`, etc.
 *
 * # Labels
 *
 * `Display`, `FromStr`, and serde share one snake_case label per kind
 * (`"fixed"`, `"floating"`, `"pre_payment"`). `FromStr` is ASCII
 * case-insensitive and ignores surrounding whitespace; serde accepts only
 * the canonical label.
 */
export type CFKind =
  | "fixed"
  | "floating"
  | "inflation_coupon"
  | "fee"
  | "commitment_fee"
  | "usage_fee"
  | "facility_fee"
  | "lc_fee"
  | "fronting_fee"
  | "notional"
  | "pik"
  | "amortization"
  | "pre_payment"
  | "revolving_draw"
  | "revolving_repayment"
  | "defaulted_notional"
  | "recovery"
  | "accrued_on_default"
  | "protection_payment"
  | "stub"
  | "initial_margin_post"
  | "initial_margin_return"
  | "variation_margin_receive"
  | "variation_margin_pay"
  | "margin_interest"
  | "collateral_substitution_in"
  | "collateral_substitution_out"
  | "derivative_settlement";
/**
 * Payment priority levels in the waterfall.
 */
export type PaymentPriority =
  | "fees"
  | "interest"
  | "amortization"
  | "reserve"
  | "mandatory_prepayment"
  | "voluntary_prepayment"
  | "sweep"
  | "equity";
/**
 * What moved a facility's pricing.
 */
export type LoanPricingSource = "pricing_grid" | "default_interest" | "covenant";
/**
 * Whether a refinancing happened, and why not.
 */
export type RefinancingStatus =
  "issued" | "gate_failed" | "gate_unavailable" | "maximum_too_small" | "not_callable" | "nothing_to_retire";
/**
 * Warning emitted during evaluation.
 */
export type EvalWarning =
  | {
      division_by_zero: {
        /**
         * Identifier of the node that triggered the warning.
         */
        node_id: string;
        /**
         * Period in which the warning occurred.
         */
        period: string;
        [k: string]: unknown;
      };
    }
  | {
      non_finite_value: {
        /**
         * Identifier of the node that produced the non-finite value.
         */
        node_id: string;
        /**
         * Period in which the warning occurred.
         */
        period: string;
        /**
         * The actual non-finite value, encoded as `"nan"`, `"inf"`, or `"-inf"`.
         */
        value: NonFiniteF64Wire;
        [k: string]: unknown;
      };
    }
  | {
      capital_structure: {
        /**
         * Period in which the warning was raised.
         */
        period: string;
        /**
         * Typed reason and associated diagnostic values.
         */
        warning: CapitalStructureWarning;
        [k: string]: unknown;
      };
    }
  | {
      forecast_clipped: {
        /**
         * Identifier of the forecast node.
         */
        node_id: string;
        /**
         * Period whose published level was clipped.
         */
        period: string;
        /**
         * Level published after the bound, in the node's units.
         */
        published: number;
        /**
         * Level the forecast generated, in the node's units.
         */
        raw: number;
        [k: string]: unknown;
      };
    }
  | {
      gapped_sample: {
        /**
         * Name of the statistic.
         */
        function: string;
        /**
         * Identifier of the node whose statistic has gaps.
         */
        node_id: string;
        /**
         * Observations that had a value.
         */
        observations: number;
        /**
         * Period the statistic was computed for.
         */
        period: string;
        /**
         * Plan slots from the model start through the period.
         */
        slots: number;
        [k: string]: unknown;
      };
    };
/**
 * An `f64` in the [`non_finite_f64`] wire form: a JSON number when finite,
 * otherwise one of the strings `"inf"`, `"-inf"` or `"nan"`.
 *
 * Contract types store plain `f64` fields with
 * `#[serde(with = "finstack_quant_core::wire::non_finite_f64")]` and name this
 * type in `#[schemars(with = ...)]`, so the generated schema describes the
 * sentinel strings the serializer actually writes.
 */
export type NonFiniteF64Wire = number | NonFiniteSentinel;
/**
 * Sentinel string the [`non_finite_f64`] adapter writes for a non-finite `f64`.
 */
export type NonFiniteSentinel = "inf" | "-inf" | "nan";
/**
 * Typed reason for a capital-structure evaluation warning.
 */
export type CapitalStructureWarning =
  | {
      /**
       * Negative amount that was floored, in the waterfall currency.
       */
      amount: number;
      kind: "negative_available_cash_floored";
      /**
       * Statement node supplying the available-cash amount.
       */
      node_id: string;
      [k: string]: unknown;
    }
  | {
      /**
       * Unpaid amount in the waterfall currency.
       */
      amount: number;
      /**
       * Instrument carrying the unpaid claim forward.
       */
      instrument_id: string;
      kind: "interest_shortfall";
      [k: string]: unknown;
    }
  | {
      /**
       * Unpaid amount in the waterfall currency.
       */
      amount: number;
      /**
       * Instrument carrying the unpaid claim forward.
       */
      instrument_id: string;
      kind: "fee_shortfall";
      [k: string]: unknown;
    }
  | {
      /**
       * Unpaid amount in the waterfall currency.
       */
      amount: number;
      /**
       * Instrument carrying the unpaid claim forward.
       */
      instrument_id: string;
      kind: "principal_shortfall";
      [k: string]: unknown;
    }
  | {
      /**
       * Blocked cash amount in the waterfall currency (retained or swept).
       */
      amount: number;
      kind: "distribution_blocked";
      [k: string]: unknown;
    }
  | {
      kind: "revolver_exhausted";
      /**
       * Remaining uncovered cash deficit in the waterfall currency.
       */
      shortfall: number;
      [k: string]: unknown;
    };
/**
 * Node value type classification.
 *
 * Determines whether a node represents monetary values (with a specific currency)
 * or scalar values (ratios, percentages, counts, etc.).
 */
export type NodeValueType =
  | {
      /**
       * Currency of the monetary value
       */
      currency: Currency;
      type: "monetary";
      [k: string]: unknown;
    }
  | {
      type: "scalar";
      [k: string]: unknown;
    };
/**
 * Calendar context that bounds and steps period identifiers.
 *
 * An unprefixed identifier belongs to `Gregorian`, an `FY` identifier to
 * `Fiscal(config)`. A [`PeriodPlan`] retains its calendar once; operations
 * that resolve or step an identifier take this context explicitly (record
 * CORE-CONVENTIONS-014 #4).
 */
export type PeriodCalendar =
  | "gregorian"
  | {
      fiscal: FiscalConfig;
    };
/**
 * Identifier for a Gregorian period like `2025Q1` or a fiscal period like
 * `FY2025W53`.
 */
export type PeriodId = string;
/**
 * Schema of a random seed on the wire: the canonical decimal string of an
 * unsigned 64-bit integer.
 *
 * A seed spans the full `u64` range, and an integer above 2^53 does not
 * survive a JSON number in every host: JavaScript rounds it, and a rounded
 * seed replays a different simulation. A string carries all 64 bits
 * everywhere. Pair it with the [`seed`] or [`optional_seed`] adapter:
 */
export type SeedWire = string;
/**
 * Period frequency type.
 *
 * Defines the frequency of periodic schedules (cashflow rolls, return-series
 * resampling, statement reporting). Two different yearly counts exist:
 * [`PeriodKind::annualization_factor`] is the conventional statistical
 * factor for explicitly selected observations (daily trading 252), and
 * [`PeriodKind::slots_per_year`] is the calendar partition count, defined
 * only for the month-block kinds (record CORE-CONVENTIONS-014 #9).
 *
 * Parses only the canonical snake_case wire values via [`std::str::FromStr`]:
 * `daily`, `weekly`, `monthly`, `quarterly`, `semi_annual`, and `annual`.
 * Aliases, whitespace padding and case variants are rejected.
 *
 * Ordering is daily, weekly, monthly, quarterly, semi-annual, annual. It is a
 * deterministic key order, not a chronology.
 */
export type PeriodKind = "daily" | "quarterly" | "monthly" | "weekly" | "semi_annual" | "annual";
/**
 * How one node's values combine over the source periods of a target period.
 */
export type RollupMethod = "sum" | "period_end" | "formula";
/**
 * Numeric schema revision for contracts whose sole supported revision is v1.
 */
export type SchemaVersion = number;
/**
 * Evidence basis of the catalogue's fixed shocks.
 */
export type TemplateClassification = "stylized_event_inspired";
/**
 * Exact persistence marker for scenario-template documents.
 */
export type ScenarioTemplateSchema = "finstack_quant.scenario_template/1";
/**
 * First failure excluding this entire slot from the native totals.
 */
export type CarryStage = "opening_price" | "closing_price" | "settlement" | "measurement" | "aggregation";
/**
 * Status of an optional carry measurement.
 */
export type CarryStatus = "skipped" | "identity" | "complete" | "incomplete";
/**
 * A single warning emitted by an adapter, the engine, or a downstream helper.
 *
 * New variants will be added over time; pattern matches on `Warning` should
 * always include a wildcard arm.
 */
export type Warning =
  | {
      /**
       * Free-text detail naming the inconsistent pair and computed values.
       */
      detail: string;
      kind: "fx_triangulation_inconsistent";
    }
  | {
      /**
       * Curve identifier.
       */
      curve_id: string;
      /**
       * Free-text describing the tenor and the gap.
       */
      detail: string;
      kind: "tenor_extrapolated";
    }
  | {
      kind: "vol_surface_bucket_empty_selection";
      /**
       * Volatility-surface identifier.
       */
      vol_surface_id: string;
    }
  | {
      /**
       * Instrument identifier.
       */
      instrument_id: string;
      kind: "time_roll_instrument_failed";
      /**
       * Underlying valuation error message.
       */
      reason: string;
    };
/**
 * Asian averaging method.
 *
 * Serialized as `"arithmetic"` / `"geometric"`; this is the single definition
 * shared by the Monte Carlo payoffs and the `averaging_method` wire field of
 * the Asian option instruments.
 */
export type AveragingMethod = "arithmetic" | "geometric";
/**
 * Option payoff direction used by analytical and numerical model engines.
 */
export type OptionType = "call" | "put";
/**
 * Dimension a concentration limit is measured on.
 */
export type ConcentrationScope = "obligor" | "industry" | "asset_class";
/**
 * Asset type classification for pool composition (flattened hierarchy)
 */
export type AssetType =
  | {
      type: "first_lien_loan";
    }
  | {
      type: "second_lien_loan";
    }
  | {
      type: "revolver_loan";
    }
  | {
      type: "bridge_loan";
    }
  | {
      type: "mezzanine_loan";
    }
  | {
      type: "high_yield_bond";
    }
  | {
      type: "investment_grade_bond";
    }
  | {
      type: "distressed_bond";
    }
  | {
      type: "emerging_markets_bond";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "single_family_mortgage";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "multifamily_mortgage";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "commercial_mortgage";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "industrial_mortgage";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "retail_mortgage";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "office_mortgage";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "hospitality_mortgage";
    }
  | {
      /**
       * Free-text description of the property type.
       */
      description: string;
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "other_mortgage";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "new_auto_loan";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "used_auto_loan";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "lease_auto_loan";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "fleet_auto_loan";
    }
  | {
      type: "prime_credit_card";
    }
  | {
      type: "sub_prime_credit_card";
    }
  | {
      type: "super_prime_credit_card";
    }
  | {
      type: "commercial_credit_card";
    }
  | {
      type: "federal_student_loan";
    }
  | {
      type: "private_student_loan";
    }
  | {
      type: "ffelp_student_loan";
    }
  | {
      type: "consolidation_student_loan";
    }
  | {
      /**
       * Equipment type.
       */
      equipment_type: string;
      type: "equipment";
    }
  | {
      /**
       * Asset class.
       */
      asset_class: string;
      /**
       * Description.
       */
      description: string;
      type: "generic";
    };
/**
 * Prepayment protection on a commercial mortgage.
 *
 * The premium a prepayment owes is collected by the trust as interest
 * (nothing is charged after `through`); a lockout blocks voluntary
 * prepayment outright.
 */
export type PrepaymentPenalty =
  | {
      kind: "lockout";
      /**
       * Last date of the lockout; `None` locks out to maturity.
       */
      through?: DateWire | null;
    }
  | {
      kind: "fixed";
      /**
       * Premium in percent of the prepaid balance (`3.0` = 3%).
       */
      pct: number;
      /**
       * Last date the penalty applies; `None` applies it to maturity.
       */
      through?: DateWire | null;
    }
  | {
      kind: "step_down";
      /**
       * Steps in ascending `through` order, at least one.
       */
      schedule: PenaltyStep[];
    }
  | {
      /**
       * Discount curve the lost coupons are valued on; `None` leaves them
       * undiscounted.
       */
      discount_curve_id?: Id | null;
      /**
       * Minimum premium in percent of the prepaid balance; `None` for no
       * floor.
       */
      floor_pct?: number | null;
      kind: "yield_maintenance";
      /**
       * Annual reinvestment rate as a decimal; `None` uses the curve's
       * zero rate to maturity (then `discount_curve_id` is required).
       */
      reinvestment_rate?: number | null;
      /**
       * Last date the penalty applies; `None` applies it to maturity.
       */
      through?: DateWire | null;
    };
/**
 * Unified credit rating scale with notch-level precision (agency-agnostic).
 *
 * Each variant represents a specific notch in the rating scale. Ratings
 * without a `Plus`/`Minus` suffix represent the "flat" (middle) notch.
 *
 * | Variant     | S&P/Fitch | Moody's |
 * |-------------|-----------|---------|
 * | `AAA`       | AAA       | Aaa     |
 * | `AAPlus`    | AA+       | Aa1     |
 * | `AA`        | AA        | Aa2     |
 * | `AAMinus`   | AA-       | Aa3     |
 * | `APlus`     | A+        | A1      |
 * | `A`         | A         | A2      |
 * | `AMinus`    | A-        | A3      |
 * | `BBBPlus`   | BBB+      | Baa1    |
 * | `BBB`       | BBB       | Baa2    |
 * | `BBBMinus`  | BBB-      | Baa3    |
 * | `BBPlus`    | BB+       | Ba1     |
 * | `BB`        | BB        | Ba2     |
 * | `BBMinus`   | BB-       | Ba3     |
 * | `BPlus`     | B+        | B1      |
 * | `B`         | B         | B2      |
 * | `BMinus`    | B-        | B3      |
 * | `CCCPlus`   | CCC+      | Caa1    |
 * | `CCC`       | CCC       | Caa2    |
 * | `CCCMinus`  | CCC-      | Caa3    |
 * | `CC`        | CC        | Ca      |
 * | `C`         | C         | C       |
 * | `D`         | D         | (none)  |
 * | `NR`        | NR        | NR      |
 *
 * # Ladder, ordering and grades
 *
 * The rated ladder is consecutive, `AAA` = 0 through `C` = 20 and `D` = 21:
 * library notch positions, not equally spaced risks. `NR` is explicit
 * unrated status outside the ladder (CORE-CONVENTIONS-019). Ratings are
 * partially ordered: rated values compare by ladder position (`<` means
 * better quality), `NR` is incomparable with every rated value and equal to
 * itself. There is no total order, so a rating cannot key an ordered map.
 *
 * Investment grade is `AAA` through `BBB-`; speculative grade is `BB+`
 * through `D`, so `D` is both speculative and the generic default marker.
 * `NR` is neither.
 */
export type CreditRating =
  | "AAA"
  | "AA+"
  | "AA"
  | "AA-"
  | "A+"
  | "A"
  | "A-"
  | "BBB+"
  | "BBB"
  | "BBB-"
  | "BB+"
  | "BB"
  | "BB-"
  | "B+"
  | "B"
  | "B-"
  | "CCC+"
  | "CCC"
  | "CCC-"
  | "CC"
  | "C"
  | "D"
  | "NR";
/**
 * Primary structured credit deal classification
 */
export type DealType = "clo" | "cbo" | "abs" | "rmbs" | "cmbs" | "auto" | "card";
/**
 * Thin facade over canonical builder coupon specs for bond cashflows.
 *
 * Wraps `FixedCouponSpec` and `FloatingCouponSpec` from the cashflow builder,
 * providing convenience constructors with sensible defaults for common bond use cases.
 * This ensures parity with all builder features (floors/caps, BDC, calendars, PIK, etc.)
 * while keeping the bond API simple.
 */
export type CashflowSpec =
  | {
      fixed: FixedCouponSpec;
    }
  | {
      floating: FloatingCouponSpec;
    }
  | {
      step_up: StepUpCouponSpec;
    }
  | {
      amortizing: {
        /**
         * Base cashflow specification (fixed or floating).
         */
        base: CashflowSpec;
        /**
         * Amortization schedule.
         */
        schedule: AmortizationSpec;
        [k: string]: unknown;
      };
    };
/**
 * Coupon cashflow type for fixed/floating coupons.
 *
 * - `Cash`: 100% paid in cash.
 * - `PIK`: 100% capitalized into principal.
 * - `Split`: pay the quoted cash share and capitalize its exact complement.
 */
export type CouponType =
  | "cash"
  | "pik"
  | {
      split: {
        /**
         * Exact fraction of the coupon paid in cash, in [0, 1].
         */
        cash_fraction: DecimalWire;
      };
    };
/**
 * Business day adjustment conventions per ISDA standards.
 *
 * Defines how dates are adjusted when they fall on non-business days
 * (weekends or holidays). Used throughout fixed income and derivatives
 * markets for determining payment dates, fixing dates, and maturity dates.
 *
 * # Standards References
 *
 * - **ISDA**: 2006 ISDA Definitions, Section 4.12
 * - **FpML**: BusinessDayConventionEnum
 * - **ISO 20022**: Business Day Convention codes
 */
export type BusinessDayConvention =
  "unadjusted" | "following" | "modified_following" | "preceding" | "modified_preceding" | "nearest";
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
 * Stub period handling when start/end dates don't align with payment frequency.
 *
 * Controls how schedules are generated when the start and end dates don't
 * divide evenly by the payment frequency, resulting in an irregular period
 * (stub) at the beginning or end of the schedule.
 *
 * # Variants
 *
 * - **`None`**: No stub allowed (default). Generates regular periods from
 *   start to end and returns an error
 *   ([`InputError::NonIntegerScheduleTenor`]) when the dates don't divide
 *   evenly by the frequency. Use a stub variant for misaligned schedules.
 *
 * [`InputError::NonIntegerScheduleTenor`]: crate::InputError::NonIntegerScheduleTenor
 * - **`ShortFront`**: Short stub period at the start. Schedule is built
 *   backward from the end date, creating a short first period.
 * - **`ShortBack`**: Short stub period at the end. Schedule is built forward
 *   from the start date, creating a short final period.
 * - **`LongFront`**: Long stub period at the start. Combines the first two
 *   periods into a single longer period.
 * - **`LongBack`**: Long stub period at the end. Combines the last two periods
 *   into a single longer period.
 *
 * # Financial Context
 *
 * Stub conventions are important for:
 * - Interest accrual calculations (short/long first coupons)
 * - Cash flow present value computations
 * - Matching market conventions for specific instruments
 *
 * # See Also
 *
 * - [`ScheduleBuilder::stub_rule`] to configure stub behavior
 */
export type StubKind = "none" | "short_front" | "short_back" | "long_front" | "long_back";
/**
 * How the fixings of one accrual period combine into the period rate.
 *
 * One canonical enum for every floating leg and coupon: swaps, basis and
 * cross-currency legs, TRS financing, IR futures, FRN / loan / structured
 * credit coupons.
 *
 * | Variant | Period rate | Typical use |
 * |---------|-------------|-------------|
 * | `simple` | One term fixing / forward over the period | EURIBOR, Term SOFR, legacy IBOR |
 * | `simple_average` | `(Σ rᵢ·dᵢ) / D` of daily overnight fixings | Averaged overnight loans, Fed-Funds futures |
 * | `compounded_in_arrears` | `[∏(1 + rᵢ·dᵢ/B) − 1]·B/D` | SOFR / SONIA / €STR / TONA OIS (lookback 0) |
 * | `compounded_with_observation_shift` | as above, over a window ending before the period does | ISDA 2021 observation shift |
 * | `compounded_with_rate_cutoff` | as above, last fixings frozen | ARRC lockout / SWPM "Rate Cut-Off Days" |
 *
 * `dᵢ` and `D` are calendar days and `B` is the index's day-count basis. The
 * lookback, shift and cut-off are business days and must be non-negative.
 *
 * # References
 *
 * - ISDA 2021 Definitions, compounded RFR conventions `docs/REFERENCES.md#isda-2021-definitions`
 * - ARRC (2020). "SOFR: A User's Guide." `docs/REFERENCES.md#arrc-sofr-users-guide`
 * - BoE SONIA conventions `docs/REFERENCES.md#boe-sonia-key-features`
 */
export type FloatingLegCompounding =
  | "simple"
  | "simple_average"
  | {
      compounded_in_arrears: {
        /**
         * Business days by which observation dates move backward while the
         * day-count weights stay on the original accrual dates ("lookback
         * without observation shift", ISDA 2021 / ARRC). `0` is plain
         * in-arrears, the cleared-OIS convention.
         */
        lookback_days: number;
      };
    }
  | {
      compounded_with_observation_shift: {
        /**
         * Business days to count back from each end of the accrual period.
         */
        shift_days: number;
      };
    }
  | {
      compounded_with_rate_cutoff: {
        /**
         * Business days before period end over which the rate is frozen.
         */
        cutoff_days: number;
      };
    };
/**
 * Where overnight index floors/caps are applied for daily-compounded rates.
 */
export type OvernightIndexConstraintApplication = "daily" | "period";
/**
 * Meaning of the emitted schedule relative to pricing and waterfall policy.
 */
export type CashflowRepresentation = "contractual" | "projected" | "no_residual";
/**
 * Right-tail extrapolation policy for [`ScalarTimeSeries`].
 *
 * Applies only to dates strictly after the latest observation; queries on an
 * empty series or strictly before the earliest observation always fail.
 */
export type SeriesExtrapolation = "flat" | "error";
/**
 * Interpolation strategy for [`ScalarTimeSeries`].
 */
export type SeriesInterpolation = "step" | "linear";
/**
 * Barrier-crossing detection policy for first-passage default simulation.
 *
 * `Discrete` only checks the barrier at grid points (fast but biased for
 * coarse time steps). `BrownianBridge` uses a Brownian-bridge crossing
 * probability between grid points to approximate continuous monitoring.
 */
export type BarrierCrossing = "discrete" | "brownian_bridge";
/**
 * Time-varying PIK schedule for the MC engine.
 *
 * Controls per-coupon PIK behavior, either uniformly or as a step
 * function over time.
 */
export type PikSchedule =
  | {
      uniform: PikMode;
    }
  | {
      stepped: [number, PikMode][];
    };
/**
 * Per-coupon PIK behavior for the MC engine.
 *
 * Determines how each coupon payment is handled: paid in cash, accreted
 * to notional (PIK), split between cash and PIK, or decided dynamically
 * by a [`ToggleExerciseModel`].
 */
export type PikMode =
  | "cash"
  | "pik"
  | {
      split: {
        /**
         * Fraction paid in cash (e.g. 0.5 for 50%).
         */
        cash_fraction: number;
        /**
         * Fraction accreted to notional.
         */
        pik_fraction: number;
      };
    }
  | {
      toggle: {
        /**
         * Nonnegative annual decimal rate if paid in cash.
         */
        cash_rate: number;
        /**
         * Nonnegative annual decimal rate if capitalized.
         */
        pik_rate: number;
      };
    };
/**
 * Which structural parameter to calibrate in the MC engine.
 */
export type CalibrationParameter = "debt_barrier" | "asset_vol";
/**
 * Quote input for the bond quote engine.
 *
 * All spreads are expressed in **decimal** (`0.01 = 100bp`).
 */
export type BondQuoteInput =
  | {
      clean_price_pct: number;
    }
  | {
      dirty_price_currency: number;
    }
  | {
      ytm: number;
    }
  | {
      ytw: number;
    }
  | {
      z_spread: number;
    }
  | {
      discount_margin: number;
    }
  | {
      oas: number;
    }
  | {
      asw_market: number;
    }
  | {
      i_spread: number;
    }
  | {
      japanese_simple_yield: number;
    };
/**
 * Recovery model specification.
 */
export type DynamicRecoveryModel =
  | "constant"
  | "inverse_linear"
  | {
      inverse_power: {
        /**
         * Power exponent (`alpha`).
         */
        exponent: number;
      };
    }
  | {
      floored_inverse: {
        /**
         * Minimum recovery rate floor.
         */
        floor: number;
      };
    }
  | {
      linear_decline: {
        /**
         * Minimum recovery rate floor.
         */
        floor: number;
        /**
         * Sensitivity of recovery to leverage increase (`beta`).
         */
        sensitivity: number;
      };
    };
/**
 * Map from leverage to hazard rate.
 */
export type LeverageHazardMap =
  | {
      power_law: {
        /**
         * Power-law exponent (`beta`).
         */
        exponent: number;
      };
    }
  | {
      exponential: {
        /**
         * Exponential sensitivity (`beta`).
         */
        sensitivity: number;
      };
    }
  | {
      tabular: {
        /**
         * Corresponding hazard rates at each breakpoint.
         */
        hazard_points: number[];
        /**
         * Leverage breakpoints (must be sorted ascending).
         */
        leverage_points: number[];
      };
    };
/**
 * Barrier monitoring type for default determination.
 */
export type MertonBarrierType =
  | "terminal"
  | {
      first_passage: {
        /**
         * Growth rate of the default barrier over time.
         */
        barrier_growth_rate: number;
      };
    };
/**
 * Asset dynamics specification for the Merton model.
 *
 * Controls the stochastic process assumed for the firm's asset value.
 */
export type AssetDynamics =
  | "geometric_brownian"
  | {
      jump_diffusion: {
        /**
         * Poisson jump arrival intensity (jumps per year).
         */
        jump_intensity: number;
        /**
         * Mean log-jump size.
         */
        jump_mean: number;
        /**
         * Volatility of log-jump size.
         */
        jump_vol: number;
        /**
         * Maximum conditional normal components, from 1 through 1,000,000.
         */
        max_terms: number;
        /**
         * Maximum omitted Poisson probability, strictly between zero and one half.
         */
        omitted_mass_budget: number;
      };
    }
  | {
      credit_grades: {
        /**
         * Log-normal barrier volatility `λ`: the standard deviation of the
         * natural log of the default barrier (Finger et al. 2002,
         * "CreditGrades Technical Document"). Despite the field name, this
         * is *not* a generic uncertainty scalar — it is the lognormal
         * dispersion of the global recovery rate, entering the survival
         * formula as `a_t² = σ²t + λ²` and the barrier shift `exp(λ²)`.
         */
        barrier_uncertainty: number;
        /**
         * Barrier mean recovery on the model's debt basis, independent of
         * the recovery of a priced obligation.
         */
        mean_recovery: number;
      };
    };
/**
 * Election rule for one eligible coupon.
 */
export type ToggleExerciseModel =
  | {
      threshold: ThresholdToggle;
    }
  | {
      stochastic: StochasticToggle;
    }
  | {
      equity_comparison: EquityComparison;
    };
/**
 * Strict threshold direction. Equality elects cash.
 */
export type ThresholdDirection = "above" | "below";
/**
 * Observable feature selected by a threshold or logistic rule.
 */
export type CreditStateVariable = "hazard_rate" | "distance_to_default" | "leverage";
/**
 * Issue price = invested capital `V0` (amount funded at issue; IRR initial outflow
 * and MOIC denominator).
 *
 * Defaults to [`IssuePrice::Par`] when not specified.
 */
export type IssuePrice =
  | "par"
  | {
      amount: Money;
    }
  | {
      pct_of_par: number;
    };
/**
 * Which return metric is guaranteed by the floor, and its target.
 *
 * Use [`ReturnFloorKind::Moic`] for money-multiple protection (common in
 * leveraged loans and private credit) or [`ReturnFloorKind::Xirr`] for
 * annualized IRR protection.
 */
export type ReturnFloorKind =
  | {
      moic: number;
    }
  | {
      xirr: number;
    };
/**
 * When the return-floor protection window applies.
 *
 * The window defines the interval over which the issuer can trigger a
 * floor-protected early redemption. Outside this window the floor is
 * inactive (the bond behaves as uncallable or follows its normal call
 * schedule). The floor binds only on early issuer-called redemptions; it
 * never applies at maturity.
 */
export type ProtectionWindow =
  | "full"
  | {
      from: DateWire;
    }
  | {
      between: {
        /**
         * Last date on which the floor-protected call window closes (inclusive).
         */
        end: DateWire;
        /**
         * First date on which the floor-protected call window opens.
         */
        start: DateWire;
        [k: string]: unknown;
      };
    };
/**
 * Rule the pool engine applies to issuer call options on the collateral.
 *
 * Set at the deal level on [`InstrumentCollateral::call_exercise`] and
 * overridable per instrument through [`InstrumentExerciseOverride`].
 */
export type CallExercisePolicy =
  | {
      policy: "contractual";
    }
  | {
      policy: "first_call";
    }
  | {
      policy: "worst";
    }
  | {
      policy: "refinancing_incentive";
      /**
       * Minimum coupon-over-refinancing-rate saving, in basis points, that
       * triggers exercise.
       */
      threshold_bp: number;
    };
/**
 * Rule the pool engine applies to holder put options on the collateral.
 */
export type PutExercisePolicy =
  | {
      policy: "never";
    }
  | {
      policy: "first_put";
    }
  | {
      policy: "reinvestment_incentive";
      /**
       * Minimum reinvestment-rate-over-coupon pickup, in basis points,
       * that triggers exercise.
       */
      threshold_bp: number;
    };
/**
 * Corporate ABL borrowing-base specification capping drawable availability on a
 * [`RevolvingCredit`](super::RevolvingCredit).
 */
export type CorporateBorrowingBaseSpec =
  | {
      /**
       * Ordered `(effective_date, borrowing_base_cap)` pairs with strictly
       * increasing dates and non-negative amounts in the facility currency.
       */
      caps: [DateWire, Money][];
      type: "schedule";
    }
  | {
      /**
       * Dated borrowing-base certificate updates, strictly increasing in date.
       */
      balance_updates?: AblBalanceUpdate[];
      /**
       * Opening collateral buckets and advance-rate rules.
       */
      categories: AblCollateralCategory[];
      /**
       * Opening availability/dilution reserves deducted from gross
       * borrowing base.
       */
      reserves?: AblReserve[];
      type: "collateral";
    };
/**
 * Draw and repayment specification.
 *
 * Determines whether the facility uses a known (deterministic) schedule
 * or stochastic utilization for Monte Carlo pricing.
 */
export type DrawRepaySpec =
  | {
      deterministic: DrawRepayEvent[];
    }
  | {
      stochastic: StochasticUtilizationSpec;
    };
/**
 * Credit spread process specification.
 */
export type CreditSpreadProcessSpec =
  | {
      cir: {
        /**
         * Initial credit spread
         */
        initial: number;
        /**
         * Mean reversion speed (κ)
         */
        kappa: number;
        /**
         * Volatility (σ)
         */
        sigma: number;
        /**
         * Long-term mean (θ)
         */
        theta: number;
        [k: string]: unknown;
      };
    }
  | {
      constant: number;
    }
  | {
      market_anchored: {
        /**
         * Credit curve identifier in `MarketContext` used to anchor spreads.
         */
        credit_curve_id: Id;
        /**
         * Annualized CDS (index) option implied volatility for spreads.
         */
        implied_vol: number;
        /**
         * Mean reversion speed (κ) of the CIR process.
         */
        kappa: number;
        /**
         * Optional tenor in years; if None, uses facility maturity horizon.
         */
        tenor_years?: number | null;
        [k: string]: unknown;
      };
    };
/**
 * Interest rate process specification (for floating rates).
 */
export type InterestRateProcessSpec = {
  hull_white_1f: {
    /**
     * Hull-White 1F mean reversion speed κ per year. Zero selects the Ho–Lee limit.
     */
    hw1f_mean_reversion: number;
    /**
     * Hull-White 1F short-rate volatility σ, absolute annual decimal
     * (`0.01` = 100 bp).
     */
    hw1f_sigma: number;
  };
};
/**
 * Utilization process for stochastic draws/repayments.
 *
 * For the 80/20 implementation, we support a single mean-reverting process.
 * This can be extended in the future to support other processes (jump-diffusion,
 * regime-switching, etc.).
 */
export type UtilizationProcess = {
  mean_reverting: {
    /**
     * Mean-reversion speed κ, per year.
     */
    kappa: number;
    /**
     * Utilization volatility σ, annualized (absolute utilization units).
     */
    sigma: number;
    /**
     * Sensitivity of the utilization target to the simulated credit
     * spread (adverse selection), as a decimal per unit of relative
     * spread change.
     *
     * The target used by the OU step becomes
     * `θ(t) = clamp(theta + spread_sensitivity · (s(t) / s(0) − 1), 0, 1)`
     * where `s(t)` is the simulated spread and `s(0)` its initial level,
     * so a spread that doubles raises the target by `spread_sensitivity`.
     * Defaults to `0.0` (no link); the utilization/credit shock
     * correlation in `McConfig` applies on top of it. Ignored when the
     * facility has no credit-spread process.
     */
    spread_sensitivity?: number;
    /**
     * Long-run utilization level θ, as a fraction in `[0, 1]`.
     */
    theta: number;
  };
};
/**
 * Upfront (arrangement or original-issue-discount) fee of a facility.
 *
 * Paid by the borrower to the lender on the issue date. Enters the
 * present value only while the commitment date lies after the valuation
 * date, and the effective-interest-rate metrics always.
 */
export type UpfrontFee =
  | {
      amount: Money;
    }
  | {
      fraction_of_commitment: number;
    };
/**
 * Policy applied when a commitment step-down, borrowing-base contraction, or
 * letter-of-credit issuance causes `drawn + lc_outstanding` to exceed the
 * facility's effective limit `min(commitment, borrowing_base)`.
 */
export type OveradvancePolicy = "error" | "auto_paydown";
/**
 * A fixed all-in coupon or a floating benchmark plus contractual controls.
 */
export type RateSpec =
  | {
      fixed: {
        /**
         * Annual decimal rate, e.g. 0.06 for 6%.
         */
        rate: DecimalWire;
      };
    }
  | {
      floating: FloatingRateSpec;
    };
/**
 * Annual basis of an effective-rate quote.
 *
 * A rate `q` on a basis with `B` days per year grows one unit to
 * `(1 + q)^(days / B)` over `days` calendar days. ACT/365F and ACT/360 are
 * the supported bases because each is exactly days over a constant, which
 * makes the conversion from the canonical ACT/365F rate exact.
 */
export type YieldBasis = "act_365f" | "act_360";
/**
 * Type of borrower call provision on a term loan.
 *
 * Institutional term loans use several types of call provisions:
 * - **Hard call**: Non-callable until the call date, then callable at the stated price.
 * - **Soft call**: Callable at any time, but subject to a premium (call protection).
 *   Typically applies for the first 6-24 months ("non-call period").
 * - **Make-whole**: Borrower must pay the present value of remaining cashflows
 *   discounted at a reference rate (typically a Treasury rate) plus a spread.
 *   This ensures the lender receives full economic value upon early prepayment.
 *
 * # Industry Practice
 *
 * Leveraged term loans typically have 6-12 months of soft call protection
 * (101% of par, sometimes called "soft call 101"), after which they become
 * callable at par. Make-whole provisions are more common in investment-grade
 * term loans and private placements.
 */
export type LoanCallType =
  | "hard"
  | "soft"
  | {
      make_whole: MakeWholeSpec;
    };
/**
 * Event-driven mandatory prepayment proceeds source category.
 */
export type ProceedsSource =
  "asset_disposal" | "equity_issuance" | "debt_issuance" | "insurance" | "condemnation" | "extraordinary_receipt";
/**
 * Policy controlling how unscheduled prepayments (`CFKind::PrePayment`, such as
 * cash sweeps, proceeds sweeps, or external waterfall postings) reduce future
 * scheduled amortization installments.
 *
 * [`AmortizationSpec::StepRemaining`] fixes the balance after each date instead
 * of the installments, so no order changes it: a prepayment always reduces the
 * next payments.
 */
export type PrepaymentApplicationOrder = "inverse_order" | "pro_rata" | "forward_order";
/**
 * Basis for calculating commitment fees on undrawn portions.
 *
 * Determines the denominator for commitment fee calculations on
 * revolving or delayed-draw facilities.
 */
export type CommitmentFeeBase = "undrawn" | "commitment_minus_outstanding";
/**
 * Original Issue Discount (OID) policy for term loan origination.
 *
 * OID represents the discount from par value at loan origination. The policy
 * determines how the discount is handled: withheld from proceeds or tracked separately.
 *
 * # Industry Practice
 *
 * OID is common in institutional term loans and private credit, particularly for:
 * - Leveraged buyout financing (LBO loans)
 * - Distressed refinancings
 * - High-yield institutional term loans
 *
 * Typical OID ranges from 1-5% (100-500 bp) of par value.
 *
 * # Accounting Treatment
 *
 * OID affects accounting under GAAP/IFRS:
 * - **Withheld**: Reduces initial cash proceeds, increases effective yield
 * - **Separate**: May be accounted as upfront fee or amortized discount
 *
 * For effective interest rate (EIR) amortization schedules, see [`OidEirSpec`](crate::loan_terms::OidEirSpec).
 *
 * # Variants
 *
 * - `WithheldBp`: Discount in basis points of each funded draw, withheld
 *   from proceeds
 * - `WithheldAmount`: Fixed facility-level amount withheld from funded
 *   proceeds, pro-rated across draws by draw size
 * - `SeparateBp`: Discount in basis points of each draw, tracked
 *   separately and not withheld
 * - `SeparateAmount`: Fixed facility-level amount tracked separately,
 *   pro-rated across draws by draw size
 */
export type OidPolicy =
  | {
      withheld_bp: DecimalWire;
    }
  | {
      withheld_amount: Money;
    }
  | {
      separate_bp: DecimalWire;
    }
  | {
      separate_amount: Money;
    };
/**
 * Where the interest earned on the deal reserve account is paid.
 */
export type ReserveInterestDestination =
  | {
      kind: "waterfall";
    }
  | {
      kind: "tranche";
      /**
       * Identifier of the receiving tranche; must exist in the deal.
       */
      tranche_id: string;
    }
  | {
      kind: "retain";
    };
/**
 * Correlation structure specification.
 *
 * Captures the various correlation parameters needed for
 * stochastic structured credit modeling.
 */
export type CorrelationStructure =
  | {
      asset_correlation: number;
      structure: "flat";
    }
  | {
      inter_sector: number;
      intra_sector: number;
      structure: "sectored";
    }
  | {
      correlations: number[];
      labels: string[];
      /**
       * Explicit PSD pivot tolerance in [0, 1) for unit-diagonal coefficients.
       */
      psd_tolerance: number;
      structure: "matrix";
    };
/**
 * Stochastic default model specification.
 *
 * Allows default model selection and configuration without
 * constructing the full model.
 */
export type StochasticDefaultSpec =
  | (DefaultModelSpec & {
      model: "deterministic";
      [k: string]: unknown;
    })
  | {
      /**
       * Unconditional annual default probability in [0, 1].
       */
      base_cdr: ClosedUnitIntervalF64Wire;
      /**
       * Copula specification
       */
      copula_spec: CopulaSpec;
      /**
       * Latent asset correlation in [0, 1].
       */
      correlation: ClosedUnitIntervalF64Wire;
      model: "copula";
    }
  | {
      /**
       * Nonnegative base intensity in inverse years.
       */
      base_hazard: number;
      /**
       * Signed log-intensity response to a one-sigma adverse factor move.
       */
      log_loading: number;
      /**
       * Stationary product factor reversion in inverse years. Zero selects persistence.
       */
      mean_reversion: number;
      model: "lognormal_intensity";
    }
  | {
      /**
       * Conditional CDR assumption, excluding original-balance targets.
       */
      base_spec: DefaultModelSpec;
      /**
       * Signed log-rate loading. Positive values increase default at low factors.
       */
      log_loading: number;
      model: "factor_correlated";
      /**
       * Explicit maximum monthly conditional default probability.
       */
      monthly_cap: ClosedUnitIntervalF64Wire;
    };
/**
 * Finite JSON number in the closed interval `[0, 1]`.
 */
export type ClosedUnitIntervalF64Wire = number;
/**
 * Copula model specification for configuration and serialization.
 *
 * Allows copula selection without constructing the full model,
 * enabling deferred construction with market data.
 */
export type CopulaSpec =
  | {
      type: "gaussian";
    }
  | {
      /**
       * Degrees of freedom (must lie in `(2, 1e8]`)
       */
      degrees_of_freedom: number;
      type: "student_t";
    }
  | {
      /**
       * Standard deviation of the loading before clipping.
       */
      loading_volatility: number;
      type: "random_factor_loading";
    }
  | {
      /**
       * Fraction of shared variance assigned to the sector, in [0, 1].
       */
      sector_share: number;
      type: "two_factor_gaussian";
    };
/**
 * Product-owned prepayment scenario applied once per model month.
 */
export type StochasticPrepaySpec =
  | (PrepaymentModelSpec & {
      model: "deterministic";
      [k: string]: unknown;
    })
  | {
      /**
       * Conditional CPR curve. ABS count benchmarks cannot be shocked.
       */
      base_spec: PrepaymentModelSpec;
      /**
       * Signed log-CPR response to a one-sigma common factor move.
       */
      log_loading: number;
      model: "factor_correlated";
    }
  | {
      /**
       * Full-season annual CPR in [0,1].
       */
      base_cpr: number;
      /**
       * Required for a nonzero stochastic burnout baseline. Bounds all
       * Gaussian integration work for one monthly baseline calculation.
       */
      baseline_controls?: MonthlyControls | null;
      /**
       * Monthly feedback coefficient in [0,1].
       */
      burnout_rate: number;
      /**
       * Remaining prepayment propensity in [0,1] at the start of the first simulation month.
       */
      initial_burnout: number;
      /**
       * Signed log-CPR response to a one-sigma common factor move.
       */
      log_loading: number;
      model: "refinancing_burnout";
      /**
       * Annual decimal weighted average coupon.
       */
      pool_coupon: number;
      /**
       * Nonnegative amplitude of the refinancing response.
       */
      refi_sensitivity: number;
      /**
       * Nonnegative arctangent slope per unit decimal rate.
       */
      refi_slope: number;
    }
  | {
      /**
       * Upper annual CPR in [low_cpr,1].
       */
      high_cpr: number;
      /**
       * Observed prior regime or explicit age-only initialization from Low.
       */
      initialization: RegimeInitialization;
      /**
       * Signed log-CPR response to a one-sigma common factor move.
       */
      log_loading: number;
      /**
       * Lower annual CPR in [0,1].
       */
      low_cpr: number;
      model: "regime_switching";
      /**
       * Monthly probability of switching from high to low.
       */
      transition_down: number;
      /**
       * Monthly probability of switching from low to high.
       */
      transition_up: number;
    };
/**
 * Initial regime immediately before the first simulated month.
 */
export type RegimeInitialization = "age_only" | "known_low" | "known_high";
/**
 * An explicitly selected common recovery law.
 */
export type RecoverySpec =
  | {
      rate: ClosedUnitIntervalF64Wire;
      type: "constant";
    }
  | {
      center: OpenUnitIntervalF64Wire;
      logit_scale: PositiveF64Wire;
      systematic_loading: CorrelationWire;
      type: "logistic_normal";
    };
/**
 * Finite JSON number in the open interval `(0, 1)`.
 */
export type OpenUnitIntervalF64Wire = number;
/**
 * Finite JSON number that is strictly greater than zero.
 *
 * This type is used by serde field adapters so runtime deserialization and
 * generated schemas enforce the same positive-number contract.
 */
export type PositiveF64Wire = number;
/**
 * Finite correlation coefficient in the closed interval `[-1, 1]`.
 */
export type CorrelationWire = number;
/**
 * Evidence for the cash earned at an observed qualifying barrier hit.
 * Only complete payment and a fully outstanding amount are represented.
 */
export type AtHitPayment =
  | {
      /**
       * Confirmed cash date, including any separately established lag.
       */
      due_date: DateWire;
      /**
       * Eligible first hit, on the contract calendar.
       */
      hit_date: DateWire;
      status: "unpaid";
    }
  | {
      /**
       * Effective settlement or discharge date.
       */
      discharge_date: DateWire;
      /**
       * Eligible first hit, on the contract calendar.
       */
      hit_date: DateWire;
      status: "discharged";
    };
/**
 * Factor types for P&L attribution.
 *
 * Groups `MarketContext` inputs by their economic role:
 * - **RatesCurves**: discount_curves + forward_curves
 * - **CreditCurves**: hazard_curves
 * - **InflationCurves**: inflation_curves + published inflation_indices
 * - **Correlations**: base_correlation_curves
 * - **Fx**: FxMatrix
 * - **Volatility**: surfaces and declared scalar volatility quotes
 * - **MarketScalars**: other prices, non-fixing series and dividends
 */
export type AttributionFactor =
  | "carry"
  | "rates_curves"
  | "credit_curves"
  | "inflation_curves"
  | "correlations"
  | "fx"
  | "volatility"
  | "market_scalars"
  | "model_parameters";
/**
 * Pricing model selection for the pricer registry.
 *
 * Determines which mathematical model is used to price an instrument.
 * Each model has different computational characteristics and accuracy
 * profiles for different instrument types.
 *
 * # Model Categories
 *
 * ## Analytical Models
 * - [`Discounting`](Self::Discounting): Simple present value discounting
 * - [`Black76`](Self::Black76): Black-76 formula for options
 * - [`Normal`](Self::Normal): Bachelier (normal) model for rate options
 *
 * ## Tree Models
 * - [`Tree`](Self::Tree): Binomial/trinomial lattice
 * - [`HullWhite1F`](Self::HullWhite1F): Hull-White one-factor short rate
 *
 * ## Credit Models
 * - [`HazardRate`](Self::HazardRate): Fractional-recovery hazard-rate pricing
 * - [`RatesCredit`](Self::RatesCredit): Joint short-rate and hazard-rate pricing
 * - [`TsiveriotisFernandes`](Self::TsiveriotisFernandes): Convertible lattice with
 *   spread-discounted cash component
 *
 * ## Monte Carlo Models
 * - [`MonteCarloGBM`](Self::MonteCarloGBM): GBM simulation
 * - [`MonteCarloHeston`](Self::MonteCarloHeston): Heston stochastic vol
 * - [`MonteCarloThreeFactor`](Self::MonteCarloThreeFactor): revolver
 *   utilization, short-rate and credit-spread simulation
 *
 * ## Exotic Analytical
 * - [`BarrierBSContinuous`](Self::BarrierBSContinuous): Reiner-Rubinstein barriers
 * - [`AsianGeometricBS`](Self::AsianGeometricBS): Geometric Asian (exact)
 * - [`AsianTurnbullWakeman`](Self::AsianTurnbullWakeman): Arithmetic Asian (approx)
 */
export type ModelKey =
  | "discounting"
  | "tree"
  | "black76"
  | "hull_white_1f"
  | "hazard_rate"
  | "rates_credit"
  | "normal"
  | "monte_carlo_gbm"
  | "monte_carlo_heston"
  | "monte_carlo_hull_white_1f"
  | "monte_carlo_three_factor"
  | "barrier_bs_continuous"
  | "asian_geometric_bs"
  | "asian_turnbull_wakeman"
  | "lookback_bs_continuous"
  | "quanto_bs"
  | "fx_barrier_bs_continuous"
  | "heston_fourier"
  | "merton_mc"
  | "monte_carlo_schwartz_smith"
  | "static_replication"
  | "lmm_monte_carlo"
  | "structured_credit_stochastic"
  | "bond_future_clean_price_proxy"
  | "monte_carlo_rough_bergomi"
  | "monte_carlo_rough_heston"
  | "rough_heston_fourier"
  | "pde_crank_nicolson_1d"
  | "pde_adi_2d"
  | "cds_spread_quadrature"
  | "tsiveriotis_fernandes";
/**
 * Controls where attribution repricing work spends parallelism.
 *
 * `Serial` is the default: typical standalone factor sets are small enough
 * that inner Rayon costs more than it saves. `Parallel` opts into Rayon for
 * independent factor repricings when the caller is not already parallelizing
 * an outer portfolio or batch loop.
 */
export type ExecutionPolicy = "parallel" | "serial";
/**
 * Attribution methodology for decomposing P&L.
 *
 * Four methodologies are supported:
 * - **Parallel**: Independent factor isolation (may not sum due to cross-effects)
 * - **Waterfall**: Sequential application (guarantees sum = total, order matters)
 * - **MetricsBased**: Linear approximation using existing metrics (fast but approximate)
 * - **Taylor**: Sensitivity-based Taylor expansion (first/second order via bump-and-reprice)
 */
export type AttributionMethod =
  | "parallel"
  | {
      waterfall: AttributionFactor[];
    }
  | "metrics_based"
  | {
      taylor: TaylorAttributionConfig;
    };
/**
 * Recorded disposition of a contractual cash leg as of valuation.
 */
export type PaymentDisposition = "pending" | "discharged";
/**
 * Final payoff type for autocallable products.
 */
export type FinalPayoffType =
  | {
      capital_protection: {
        /**
         * Maximum final performance ratio applied before participation.
         */
        cap_level: number;
        /**
         * Minimum return floor (e.g., 1.0 for 100% protection)
         */
        floor: number;
        /**
         * Decimal multiplier on the capped performance ratio (1.0 = 100%).
         */
        participation_rate: number;
      };
    }
  | {
      participation: {
        /**
         * Maximum final performance ratio applied before participation.
         */
        cap_level: number;
        /**
         * Decimal multiplier on the capped upside (1.0 = 100% participation).
         */
        participation_rate: number;
      };
    }
  | {
      knock_in_put: {
        /**
         * Inclusive discrete knock-in threshold as a multiple of the initial spot.
         */
        final_barrier: number;
        /**
         * Put strike as a ratio of the initial level (`1.0` = 100%, the same
         * units as `final_barrier`); the put loss is
         * `max(strike_ratio - S_T / S_0, 0)`.
         */
        strike_ratio: number;
      };
    };
/**
 * Inequality sense of an inclusive barrier touch.
 *
 * At a contractually eligible observation `x` of barrier `H` (finite, same
 * units), `Up` is hit when `x >= H` and `Down` when `x <= H`. Equality is a
 * hit. The direction does not assert where the barrier sits relative to
 * current spot: an observation already at or beyond the barrier is a hit.
 */
export type BarrierDirection = "up" | "down";
/**
 * Four-state barrier option classification.
 *
 * In/out describes whether a qualifying hit deactivates or activates the
 * option. It does not describe payment entitlement or the option's current
 * state.
 */
export type BarrierType = "up_and_out" | "up_and_in" | "down_and_out" | "down_and_in";
/**
 * Contractual barrier-monitoring convention.
 */
export type Monitoring =
  | {
      type: "continuous";
    }
  | {
      /**
       * Strictly increasing dates on which the barrier level is observed.
       */
      observation_dates: DateWire[];
      type: "discrete";
    };
/**
 * When an otherwise entitled barrier-conditional cash amount is paid.
 *
 * The timing schedules a payment; it does not grant entitlement, choose the
 * amount or currency, or set a settlement lag, curve or clock. Each product
 * validates which timings its payoff supports. For example, a no-hit
 * (knock-in) rebate is only determined at expiry, so products reject
 * `AtHit` for it rather than silently replacing the selection.
 */
export type PayoutTiming = "at_hit" | "at_expiry";
/**
 * Cheyette base volatility in decimal rate units per square-root model year.
 *
 * A level of 0.005 is a 50 basis point rate amplitude. The process samples
 * the amplitude at the left endpoint of each step and squares it for the
 * variance-state drift.
 */
export type BaseVolatility =
  | {
      amplitudes: [number, number][];
      interpolation: "linear";
    }
  | {
      amplitudes: [number, number][];
      interpolation: "constant_intervals";
    };
/**
 * Reference to a constituent asset in the basket
 */
export type ConstituentReference =
  | {
      kind: "instrument";
      value: InstrumentJson;
    }
  | {
      kind: "market_data";
      value: {
        /**
         * Type of asset for validation
         */
        asset_type: BasketAssetType;
        /**
         * Price identifier in MarketContext
         */
        price_id: Id;
      };
    };
/**
 * Canonical tagged union of all supported instrument serde types.
 */
export type InstrumentJson =
  | {
      spec: Bond;
      type: "bond";
    }
  | {
      spec: ConvertibleBond;
      type: "convertible_bond";
    }
  | {
      spec: InflationLinkedBond;
      type: "inflation_linked_bond";
    }
  | {
      spec: TermLoan;
      type: "term_loan";
    }
  | {
      spec: RevolvingCredit;
      type: "revolving_credit";
    }
  | {
      spec: AgencyMbsPassthrough;
      type: "agency_mbs_passthrough";
    }
  | {
      spec: AgencyTba;
      type: "agency_tba";
    }
  | {
      spec: AgencyCmo;
      type: "agency_cmo";
    }
  | {
      spec: DollarRoll;
      type: "dollar_roll";
    }
  | {
      spec: InterestRateSwap;
      type: "interest_rate_swap";
    }
  | {
      spec: BasisSwap;
      type: "basis_swap";
    }
  | {
      spec: XccySwap;
      type: "xccy_swap";
    }
  | {
      spec: InflationSwap;
      type: "inflation_swap";
    }
  | {
      spec: YoYInflationSwap;
      type: "yoy_inflation_swap";
    }
  | {
      spec: InflationCapFloor;
      type: "inflation_cap_floor";
    }
  | {
      spec: ForwardRateAgreement;
      type: "forward_rate_agreement";
    }
  | {
      spec: Swaption;
      type: "swaption";
    }
  | {
      spec: BermudanSwaption;
      type: "bermudan_swaption";
    }
  | {
      spec: InterestRateFuture;
      type: "interest_rate_future";
    }
  | {
      spec: InterestRateFutureOption;
      type: "interest_rate_future_option";
    }
  | {
      spec: CapFloor;
      type: "cap_floor";
    }
  | {
      spec: CmsSwap;
      type: "cms_swap";
    }
  | {
      spec: CmsOption;
      type: "cms_option";
    }
  | {
      spec: Deposit;
      type: "deposit";
    }
  | {
      spec: Repo;
      type: "repo";
    }
  | {
      spec: CreditDefaultSwap;
      type: "credit_default_swap";
    }
  | {
      spec: CdsIndex;
      type: "cds_index";
    }
  | {
      spec: CdsTranche;
      type: "cds_tranche";
    }
  | {
      spec: CdsOption;
      type: "cds_option";
    }
  | {
      spec: Equity;
      type: "equity";
    }
  | {
      spec: EquityOption;
      type: "equity_option";
    }
  | {
      spec: AsianOption;
      type: "asian_option";
    }
  | {
      spec: BarrierOption;
      type: "barrier_option";
    }
  | {
      spec: LookbackOption;
      type: "lookback_option";
    }
  | {
      spec: VarianceSwap;
      type: "variance_swap";
    }
  | {
      spec: VolatilityIndexFuture;
      type: "volatility_index_future";
    }
  | {
      spec: VolatilityIndexFutureOption;
      type: "volatility_index_future_option";
    }
  | {
      spec: FxSpot;
      type: "fx_spot";
    }
  | {
      spec: FxSwap;
      type: "fx_swap";
    }
  | {
      spec: FxForward;
      type: "fx_forward";
    }
  | {
      spec: Ndf;
      type: "ndf";
    }
  | {
      spec: FxOption;
      type: "fx_option";
    }
  | {
      spec: FxDigitalOption;
      type: "fx_digital_option";
    }
  | {
      spec: FxTouchOption;
      type: "fx_touch_option";
    }
  | {
      spec: FxBarrierOption;
      type: "fx_barrier_option";
    }
  | {
      spec: FxVarianceSwap;
      type: "fx_variance_swap";
    }
  | {
      spec: QuantoOption;
      type: "quanto_option";
    }
  | {
      spec: CommoditySpotOption;
      type: "commodity_spot_option";
    }
  | {
      spec: CommodityAsianOption;
      type: "commodity_asian_option";
    }
  | {
      spec: CommodityForward;
      type: "commodity_forward";
    }
  | {
      spec: CommoditySwap;
      type: "commodity_swap";
    }
  | {
      spec: CommoditySwaption;
      type: "commodity_swaption";
    }
  | {
      spec: CommoditySpreadOption;
      type: "commodity_spread_option";
    }
  | {
      spec: CommodityFuture;
      type: "commodity_future";
    }
  | {
      spec: CommodityFutureOption;
      type: "commodity_future_option";
    }
  | {
      spec: FxFuture;
      type: "fx_future";
    }
  | {
      spec: FxFutureOption;
      type: "fx_future_option";
    }
  | {
      spec: EquityFuture;
      type: "equity_future";
    }
  | {
      spec: EquityFutureOption;
      type: "equity_future_option";
    }
  | {
      spec: EquityTotalReturnFuture;
      type: "equity_total_return_future";
    }
  | {
      spec: Autocallable;
      type: "autocallable";
    }
  | {
      spec: CliquetOption;
      type: "cliquet_option";
    }
  | {
      spec: RangeAccrual;
      type: "range_accrual";
    }
  | {
      spec: Tarn;
      type: "tarn";
    }
  | {
      spec: Snowball;
      type: "snowball";
    }
  | {
      spec: CmsSpreadOption;
      type: "cms_spread_option";
    }
  | {
      spec: EquityTotalReturnSwap;
      type: "trs_equity";
    }
  | {
      spec: FiIndexTotalReturnSwap;
      type: "trs_fixed_income_index";
    }
  | {
      spec: Basket;
      type: "basket";
    }
  | {
      spec: PrivateMarketsFund;
      type: "private_markets_fund";
    }
  | {
      spec: RealEstateAsset;
      type: "real_estate_asset";
    }
  | {
      spec: DiscountedCashFlow;
      type: "discounted_cash_flow";
    }
  | {
      spec: CallableRangeAccrual;
      type: "callable_range_accrual";
    }
  | {
      spec: BondFuture;
      type: "bond_future";
    }
  | {
      spec: StructuredCredit;
      type: "structured_credit";
    }
  | {
      spec: StructuredCreditTranche;
      type: "structured_credit_tranche";
    }
  | {
      spec: AssetBackedFacility;
      type: "asset_backed_facility";
    }
  | {
      spec: LeveredRealEstateEquity;
      type: "levered_real_estate_equity";
    }
  | {
      spec: CompositeInstrument;
      type: "composite";
    };
/**
 * How dividends affect conversion terms (dividend protection).
 */
export type DividendAdjustment = "none" | "adjust_price" | "adjust_ratio";
/**
 * Defines how and when conversion can occur.
 */
export type ConversionPolicy =
  | "voluntary"
  | {
      mandatory_on: DateWire;
    }
  | {
      window: {
        /**
         * End.
         */
        end: DateWire;
        /**
         * Start.
         */
        start: DateWire;
      };
    }
  | {
      upon_event: ConversionEvent;
    }
  | {
      mandatory_variable: {
        /**
         * Date of mandatory conversion.
         */
        conversion_date: DateWire;
        /**
         * Lower conversion price (below this, holder receives max shares).
         */
        lower_conversion_price: number;
        /**
         * Upper conversion price (above this, holder receives min shares).
         */
        upper_conversion_price: number;
      };
    };
/**
 * Events that may trigger conversion.
 */
export type ConversionEvent =
  | "qualified_ipo"
  | "change_of_control"
  | {
      price_trigger: PriceTrigger;
    };
/**
 * Deflation protection type
 */
export type DeflationProtection = "none" | "maturity_only" | "all_payments";
/**
 * Indexation method for inflation adjustment
 */
export type IndexationMethod = "canadian" | "tips" | "uk" | "french";
/**
 * Contractual observation lag for inflation index reference dates.
 *
 * Specifies how far before a contractual reference date the historical or
 * projected CPI anchor is sampled. Publication and knowledge cutoffs are
 * tracked separately on [`InflationIndex`].
 */
export type InflationLag =
  | {
      months: number;
    }
  | {
      days: number;
    }
  | "none";
/**
 * Clearing status for OTC derivatives.
 *
 * Determines whether a trade is cleared through a CCP or remains bilateral
 * under a CSA agreement.
 */
export type ClearingStatus =
  | "bilateral"
  | {
      cleared: {
        /**
         * CCP identifier (e.g., "LCH", "CME", "ICE", "JSCC")
         */
        ccp: string;
      };
    };
/**
 * Collateral asset classes per BCBS-IOSCO standards.
 *
 * Asset classes determine baseline haircuts and eligibility criteria.
 * The BCBS-IOSCO framework specifies minimum haircuts by asset class.
 *
 * # Reference
 *
 * BCBS-IOSCO "Margin requirements for non-centrally cleared derivatives" (2020)
 * Annex A: Standardized haircut schedule `docs/REFERENCES.md#bcbs-iosco-uncleared-margin`
 */
export type CollateralAssetClass =
  | "cash"
  | "government_bonds"
  | "agency_bonds"
  | "covered_bonds"
  | "corporate_bonds"
  | "equity"
  | "gold"
  | "mutual_funds";
/**
 * Initial margin calculation methodology.
 *
 * Different methodologies are used depending on regulatory requirements,
 * product type, and whether trades are cleared or bilateral.
 *
 * # BCBS-IOSCO Standards
 *
 * For bilateral (uncleared) OTC derivatives, either SIMM or the regulatory
 * schedule approach may be used. SIMM is the industry standard for large
 * dealers due to its risk-sensitivity.
 */
export type ImMethodology = "haircut" | "simm" | "schedule" | "clearing_house";
/**
 * Margin call frequency.
 *
 * Determines how often margin calls are made and collateral is exchanged.
 * Industry standard for OTC derivatives is daily under BCBS-IOSCO rules.
 */
export type MarginTenor = "daily" | "weekly" | "monthly" | "on_demand";
/**
 * Explicit ISDA SIMM credit risk-class and bucket assignment.
 *
 * Corporate, sovereign, and index credit exposures belong to credit
 * qualifying, including high-yield sectors represented by SIMM buckets 7-12.
 * Credit non-qualifying is reserved for securitizations and other exposures
 * governed by the non-qualifying risk class.
 */
export type SimmCreditClassification =
  | {
      risk_class: "qualifying";
      /**
       * Sector bucket used for credit-qualifying delta aggregation.
       */
      sector: SimmCreditSector;
    }
  | {
      risk_class: "non_qualifying";
    };
/**
 * SIMM credit sector for bucket assignment.
 *
 * Maps reference entities to ISDA SIMM credit qualifying buckets.
 * See ISDA SIMM v2.6 Table 2.
 */
export type SimmCreditSector =
  | "sovereign"
  | "financial"
  | "basic_materials"
  | "consumer_goods"
  | "technology_media"
  | "health_care"
  | "high_yield_sovereign"
  | "high_yield_financial"
  | "high_yield_basic_materials"
  | "high_yield_consumer_goods"
  | "high_yield_technology_media"
  | "high_yield_health_care"
  | "residual";
/**
 * Direction for instrument legs (universal for IRS, CDS, variance swaps, etc.)
 *
 * For interest rate swaps: Pay = pay fixed/receive floating, Receive = receive fixed/pay floating
 * For credit default swaps: Pay = buy protection (pay premium), Receive = sell protection (receive premium)
 * For variance swaps: Pay = short variance, Receive = long variance
 */
export type PayReceive = "pay" | "receive";
/**
 * Principal exchange schedule options for cross-currency swaps.
 */
export type NotionalExchange =
  | "none"
  | "final"
  | "initial_and_final"
  | {
      mtm_resetting: {
        /**
         * Which leg (`Leg1` or `Leg2`) has its notional reset each period.
         */
        resetting_side: ResettingSide;
      };
    };
/**
 * Identifies which leg of an XCCY swap has its notional reset under
 * MtM-resetting. `Leg1` and `Leg2` refer to `XccySwap::leg1` and `XccySwap::leg2`
 * respectively.
 */
export type ResettingSide = "leg1" | "leg2";
/**
 * Type of interest rate option
 */
export type RateOptionType = "cap" | "floor" | "caplet" | "floorlet";
/**
 * Expiry convention of the annualized inflation-option volatility surface.
 */
export type InflationVolatilityExpiry = "reference_date" | "publication_date";
/**
 * Cash settlement annuity method for cash-settled swaptions.
 *
 * The trade confirmation or ISDA settlement matrix determines the method.
 * Modern EUR cash-settled swaptions use collateralized cash price; legacy
 * trades may retain par-yield or ISDA par-par terms.
 */
export type CashSettlementMethod = "collateralized_cash_price" | "par_yield" | "isda_par_par" | "zero_coupon";
/**
 * A checked SABR backbone with optional signed displacement.
 */
export type SabrParameters = SabrParameterData;
/**
 * Settlement type for options
 */
export type SettlementType = "physical" | "cash";
/**
 * Swaption quote convention. Both Black families use Black76 pricing.
 */
export type VolatilityModel = "black" | "shifted_black" | "normal";
/**
 * Position direction for futures and forwards.
 */
export type Position = "long" | "short";
/**
 * Final settlement mode for a listed future.
 */
export type ListedFutureSettlement =
  | {
      type: "cash";
    }
  | {
      /**
       * Deliverable asset, grade, location, or basket identifier.
       */
      asset: string;
      /**
       * Physical units delivered per exchange contract.
       */
      quantity_per_contract: number;
      type: "physical";
    };
/**
 * Exercise schedule convention for option models.
 */
export type ExerciseStyle = "european" | "american" | "bermudan";
/**
 * Quotation model used for an option on a futures price.
 */
export type FutureOptionModel = "black76" | "normal";
/**
 * Premium-settlement convention.
 */
export type FutureOptionPremiumStyle = "premium_paid" | "futures_style";
/**
 * Settlement delivered by exercise or assignment.
 */
export type FutureOptionSettlement =
  | {
      /**
       * Date on which the fixed exercise payoff is paid, including after
       * early exercise; this date is not relative to the exercise date.
       */
      payment_date: DateWire;
      type: "cash";
    }
  | {
      type: "future";
      /**
       * Last trading date of the delivered underlying future.
       */
      underlying_last_trading_date: DateWire;
      /**
       * Final settlement date of the delivered underlying future.
       */
      underlying_settlement_date: DateWire;
      /**
       * Official final settlement of the delivered future once trading has ended.
       */
      underlying_settlement_price?: number | null;
    };
/**
 * Whether a contractual spread is included in overnight daily compounding.
 *
 * ISDA-standard RFR coupons normally compound only the overnight index and add
 * any spread as simple interest after compounding. `Include` represents the
 * less common contract where the spread enters every daily compound factor.
 */
export type OvernightSpreadCompounding = "exclude" | "include";
/**
 * Volatility convention for cap/floor pricing.
 *
 * The volatility type determines how the input volatility is interpreted
 * and which pricing model is used:
 *
 * # Lognormal (Black-Scholes)
 *
 * The standard market convention where volatility is expressed as a
 * proportion of the forward rate. Uses the Black (1976) formula.
 *
 * **Constraints**: Requires positive forward rates and strikes.
 *
 * # Normal (Bachelier)
 *
 * Volatility expressed in absolute rate terms (e.g., 50bp = 0.50%).
 * Uses the Bachelier model, which naturally handles negative rates.
 *
 * **Use case**: EUR/CHF markets with negative rates.
 *
 * # Market Convention Notes
 *
 * - **USD**: Historically lognormal, shifting to normal post-SOFR
 * - **EUR**: Predominantly normal since negative rates became common
 * - **GBP/JPY**: Mixed, check dealer quotes
 *
 * Always verify the vol convention with your data provider as using
 * the wrong type will produce materially incorrect prices.
 */
export type CapFloorVolType = "lognormal" | "shifted_lognormal" | "normal" | "auto";
/**
 * Funding leg specification for a CMS swap.
 */
export type FundingLeg =
  | {
      /**
       * Day count convention used to calculate period year fractions.
       */
      day_count: DayCount;
      /**
       * Funding accrual and payment schedule, in chronological order.
       */
      periods: FundingPeriod[];
      /**
       * Fixed coupon rate as a decimal annual rate (0.03 = 3%).
       */
      rate: DecimalWire;
      type: "fixed";
    }
  | {
      /**
       * Day count convention used to calculate period year fractions.
       */
      day_count: DayCount;
      /**
       * Forward curve for floating rate projection.
       */
      forward_curve_id: Id;
      /**
       * Funding accrual, reset and payment schedule, in chronological order.
       */
      periods: FundingPeriod[];
      /**
       * Additive spread over the floating index in basis points (10 = 10bp).
       */
      spread_bp: DecimalWire;
      type: "floating";
    };
/**
 * Classification of collateral for repos.
 */
export type CollateralType =
  | "general"
  | {
      special: {
        /**
         * Optional special rate adjustment in basis points (negative = lower rate)
         */
        rate_adjustment_bp?: number | null;
      };
    };
/**
 * Regional ISDA CDS schedule family.
 *
 * Exact documentation clauses stay on the instrument or quote. This enum
 * identifies the regional schedule family used to resolve calendars,
 * day-count, frequency, stub, and settlement from the convention registry.
 */
export type CdsConvention = "isda_na" | "isda_eu" | "isda_as" | "custom";
/**
 * CDS market standard documentation clauses.
 *
 * Represents the ISDA documentation clause used for CDS contracts. Different clauses
 * define different restructuring events and settlement procedures. Used as part of
 * [`CdsConventionKey`] to look up CDS conventions.
 */
export type CdsDocClause =
  "cr14" | "mr14" | "mm14" | "xr14" | "isda_na" | "isda_eu" | "isda_as" | "isda_au" | "isda_nz" | "custom";
/**
 * Named contractual date regime of a CDS product.
 *
 * The regime owns how the premium grid, its stub and its endpoints are
 * derived; no regime is inferred and none is a default.
 */
export type CdsDateRegime = "standard" | "bespoke";
/**
 * Valuation presentation and pricing policy for CDS marks.
 *
 * Each variant bundles a coherent set of choices (premium-leg accrual schedule,
 * Act/360 accrual day counting, accrual-on-default bias, clean/dirty NPV,
 * par-spread denominator). Mixing those choices via separate boolean
 * overrides is intentionally not supported — the variants here are the only
 * conventions traded in practice.
 */
export type CdsValuationConvention =
  "isda_dirty" | "bloomberg_cdsw_clean" | "bloomberg_cdsw_clean_full_premium" | "quant_lib_isda_parity";
/**
 * Pricing mode for CDS indices.
 */
export type IndexPricing = "single_curve" | "constituents";
/**
 * Confirmed legal settlement for one index credit event.
 */
export type IndexEventCash =
  | {
      status: "settled";
    }
  | {
      /**
       * Signed cash received by the protection buyer.
       */
      amount: Money;
      /**
       * Contractual payment date.
       */
      due: DateWire;
      status: "net";
    }
  | {
      /**
       * Signed accrued premium, negative when the buyer pays.
       */
      accrued: Money;
      /**
       * Contractual payment date.
       */
      due: DateWire;
      /**
       * Protection payment received by the buyer.
       */
      protection: Money;
      status: "components";
    };
/**
 * Explicit source of the copula used by a tranche and its risk calculations.
 */
export type TrancheCopula =
  | {
      /**
       * Fully specified dependence law.
       */
      spec: CopulaSpec;
      type: "explicit";
    }
  | {
      /**
       * Authored ID of the fitted Student-t law, fixed correlation and tranche identity.
       */
      fit_id: string;
      type: "fitted_student_t";
    };
/**
 * Authored premium dates, independent of trade, valuation and quote settlement.
 */
export type TrancheSchedule =
  | {
      /**
       * Explicit registered Following payment calendar.
       */
      calendar_id: string;
      /**
       * Inclusive original accrual anchor.
       */
      first_accrual_day: DateWire;
      type: "quarterly";
    }
  | {
      /**
       * Positive slices ending at maturity plus one day exclusive.
       */
      slices: TrancheSlice[];
      type: "bespoke";
    };
/**
 * Explicit entitlement election for completed coupon periods, premium earned
 * through exhaustion, and actual event or upfront cash. Live premium remains
 * on the prospective projection until the period ends or exposure is exhausted.
 */
export type TrancheClaims =
  | {
      type: "settled";
    }
  | {
      type: "scheduled";
    }
  | {
      /**
       * Close at which all supplied balances and event history are authoritative.
       */
      as_of: DateWire;
      /**
       * Full list of adjustments. Other coupons and upfront settle as scheduled.
       */
      rows: TrancheClaim[];
      type: "confirmed";
    };
/**
 * Origin of a confirmed cash obligation. Effective event dates identify
 * the corresponding recognized close in the trade's credit history.
 */
export type TrancheClaimKind =
  | {
      /**
       * Inclusive first accrual date of the original coupon slice.
       */
      period_start: DateWire;
      type: "earned";
    }
  | {
      type: "upfront";
    }
  | {
      /**
       * Date the principal loss became effective at close.
       */
      effective: DateWire;
      /**
       * Covered date on which the event occurred.
       */
      occurrence: DateWire;
      type: "protection";
    }
  | {
      /**
       * Recognition close of the underlying event.
       */
      effective: DateWire;
      /**
       * Covered event date.
       */
      occurrence: DateWire;
      /**
       * Inclusive start of the coupon being adjusted, including an earlier period.
       */
      period_start: DateWire;
      type: "rebate";
    }
  | {
      /**
       * At least two distinct IDs of non-net components on this trade.
       */
      components: string[];
      type: "net";
    };
/**
 * Payment state of one contractual component or a net settlement.
 */
export type TranchePayment =
  | {
      status: "unpaid";
    }
  | {
      status: "settled";
    }
  | {
      /**
       * Aggregate amount already exchanged, in signed buyer cash.
       */
      paid: Money;
      status: "partial";
      /**
       * Remaining obligation due on the supplied date, in signed buyer cash.
       */
      unpaid: Money;
    };
/**
 * Rule applied to each modeled loss day, independently of coupon dates.
 */
export type ProtectionSettlement =
  | {
      type: "civil_day";
    }
  | {
      /**
       * Registered settlement calendar identifier.
       */
      calendar_id: string;
      /**
       * Positive number of business days.
       */
      lag: number;
      type: "business_days";
    };
/**
 * Residual running-quote basis. Economic value always uses earned premium.
 */
export type TrancheQuoteBasis =
  | {
      type: "dirty";
    }
  | {
      /**
       * Date on which the quoted upfront exchanges.
       */
      settlement: DateWire;
      type: "clean";
    };
/**
 * Authoritative exercise or earlier default status for a CDS option.
 * Cash is signed to the holder and still owed on the contractual exercise
 * payment date. Use settled or transferred status after rights leave the option.
 */
export type CdsOptionOutcome =
  | {
      status: "expired";
    }
  | {
      status: "settled";
    }
  | {
      status: "transferred";
    }
  | {
      /**
       * Effective date of the covered credit event.
       */
      effective: DateWire;
      status: "knocked_out";
    }
  | {
      /**
       * Actual signed holder entitlement in the notional currency.
       */
      amount: Money;
      /**
       * Effective date of the covered credit event.
       */
      effective: DateWire;
      status: "default_cash";
    }
  | {
      /**
       * Actual signed holder entitlement in the notional currency.
       */
      amount: Money;
      status: "cash";
    }
  | {
      /**
       * Signed holder exercise cash in the notional currency.
       */
      amount: Money;
      /**
       * Delivered trade, excluding separate option exercise cash.
       */
      cds: CreditDefaultSwap;
      status: "delivery";
    }
  | {
      /**
       * Signed holder exercise cash in the notional currency.
       */
      amount: Money;
      /**
       * Delivered index, excluding separate option exercise cash.
       */
      index: CdsIndex;
      status: "index_delivery";
    };
/**
 * Accrual-start convention for the synthetic underlying CDS used by CDSO.
 */
export type ProtectionStartConvention = "spot" | "forward";
/**
 * Mapping from lognormal exercise spreads to clean index or CDS values.
 * Both models resolve the legal strike and forward from dated CDS legs.
 */
export type CdsOptionSpreadModel = "dated" | "cdx_market";
/**
 * Typed CDS-option strike: forward-spread or clean-price convention.
 *
 * Wire format: externally tagged JSON — `{"spread": "0.0325"}` or
 * `{"clean_price_pct": "107.0"}` — with no bare-decimal fallback.
 */
export type CdsOptionStrike =
  | {
      spread: DecimalWire;
    }
  | {
      clean_price_pct: DecimalWire;
    };
/**
 * Lookback option type.
 */
export type LookbackType = "fixed_strike" | "floating_strike";
/**
 * Evidence of the outstanding claim, separate from the observation cutoff.
 */
export type VariancePayment =
  | {
      status: "unpaid";
    }
  | {
      /**
       * Effective date of the discharge.
       */
      date: DateWire;
      status: "discharged";
    }
  | {
      /**
       * Outstanding signed amount in the contractual settlement currency.
       */
      amount: Money;
      /**
       * Agreed date of payment for the residual amount.
       */
      due: DateWire;
      status: "residual";
    };
/**
 * Event state at the information cutoff on a scheduled observation date.
 */
export type VariancePhase = "before_close" | "unpublished" | "released";
/**
 * Methods for calculating realized variance from price series.
 */
export type RealizedVarMethod = "close_to_close" | "parkinson" | "garman_klass" | "rogers_satchell" | "yang_zhang";
/**
 * Value-date basis of the selected ordered FX quote.
 */
export type FxSpotBasis =
  | {
      type: "cash";
    }
  | {
      /**
       * Fixed value date of the spot quote.
       */
      date: DateWire;
      type: "value_date";
    };
/**
 * Official NDF fixing source/benchmark.
 *
 * NDF settlements reference official fixing rates published by central banks
 * or designated fixing bodies. Using the correct fixing source is critical
 * for proper settlement calculations.
 *
 * # Market Standards
 *
 * | Currency | Fixing Source | Publisher | Settlement |
 * |----------|---------------|-----------|------------|
 * | CNY | PBOC | People's Bank of China | USD T+2 |
 * | CNH | CNHFIX | Treasury Markets Association (HK) | USD T+2 |
 * | INR | RBI | Reserve Bank of India | USD T+2 |
 * | KRW | KFTC | Korea Financial Telecommunications | USD T+1 |
 * | BRL | PTAX | Banco Central do Brasil | USD T+2 |
 * | TWD | TAIFX | Taipei Forex Inc. | USD T+2 |
 * | PHP | PHP BVAL | Bankers Association of the Philippines | USD T+1 |
 * | IDR | JISDOR | Bank Indonesia | USD T+2 |
 * | MYR | BNM | Bank Negara Malaysia | USD T+2 |
 */
export type NdfFixingSource =
  "pboc" | "cnhfix" | "rbi" | "kftc" | "ptax" | "taifx" | "php_bval" | "jisdor" | "bnm" | "other";
/**
 * Non-Deliverable Forward (NDF) rate quote convention.
 *
 * Determines how fixing and contracted forward rates are expressed and settled.
 */
export type NdfQuoteConvention = "base_per_settlement" | "settlement_per_base";
/**
 * Settlement profile of the FX option.
 */
export type FxOptionDelivery =
  | {
      type: "cash_at_expiry";
    }
  | {
      /**
       * Booked value date of both currency legs, on or after expiry.
       */
      date: DateWire;
      /**
       * Confirmed expiry outcome. The live option has no known outcome.
       */
      exercised?: boolean | null;
      /**
       * Signed holder position with positive base notional.
       */
      position: FxOptionPosition;
      type: "physical";
    };
/**
 * Holder direction of a physically delivered FX option.
 */
export type FxOptionPosition = "long" | "short";
/**
 * Payout type for digital (binary) options.
 */
export type DigitalPayoutType = "cash_or_nothing" | "asset_or_nothing";
/**
 * Touch type: one-touch (pays if barrier is hit) or no-touch (pays if not hit).
 */
export type TouchType = "one_touch" | "no_touch";
/**
 * Standard commodity market conventions by product type.
 *
 * Each variant provides market-standard defaults for settlement days and
 * business day convention. Use when constructing commodity forwards, options,
 * or swaps without explicitly specifying these parameters.
 */
export type CommodityConvention =
  "wti_crude" | "brent_crude" | "natural_gas" | "gold" | "silver" | "copper" | "agricultural" | "power";
/**
 * Final-settlement price fixing rule for a linear commodity future: which
 * observations set the official settlement price and how they are averaged.
 * The cash/physical delivery method lives in `terms.settlement`.
 */
export type CommodityFutureFixing =
  | {
      /**
       * Date whose forward or realized price determines final settlement.
       */
      observation_date: DateWire;
      /**
       * Official observed price once the observation date has passed.
       */
      realized_price?: number | null;
      type: "single";
    }
  | {
      /**
       * Ordered, unique exchange observation dates.
       */
      fixing_dates: DateWire[];
      /**
       * Official prices already fixed, keyed by observation date.
       */
      past_fixings?: [DateWire, number][];
      type: "arithmetic_average";
    };
/**
 * Cliquet payoff aggregation type.
 */
export type CliquetPayoffType = "additive" | "multiplicative";
/**
 * Specifies how the range bounds are interpreted.
 */
export type BoundsType = "absolute" | "relative_to_initial_spot";
/**
 * Snowball note variant.
 */
export type SnowballVariant = "snowball" | "inverse_floater";
/**
 * Settlement timing for manufactured discrete dividends on an equity TRS.
 */
export type TrsDividendSettlement = "on_dividend_date" | "at_period_end";
/**
 * Type of fund event.
 */
export type FundEventKind = "contribution" | "distribution" | "proceeds";
/**
 * Catch-up mode for GP profit sharing.
 */
export type CatchUpMode = "full" | "partial";
/**
 * Waterfall allocation style.
 */
export type WaterfallStyle = "european" | "american";
/**
 * Individual tranche in the waterfall.
 */
export type PeFundWaterfallTranche =
  | "return_of_capital"
  | {
      preferred_irr: {
        /**
         * LP preferred-return hurdle as an annual decimal IRR (`0.08` = 8%),
         * compounded on the spec's `day_count`; must be finite and greater than -1.
         */
        hurdle_irr: number;
      };
    }
  | {
      catch_up: {
        /**
         * GP share of each catch-up dollar, in `[0, 1]`. In
         * [`CatchUpMode::Partial`] this caps the GP's take per dollar; in
         * [`CatchUpMode::Full`] the GP takes 100% of catch-up dollars and
         * this value is only the fallback target share when no promote tier
         * follows.
         */
        gp_share: number;
      };
    }
  | {
      promote_tier: {
        /**
         * GP share of each split dollar, in `[0, 1]`; must sum to 1 with
         * `lp_share`.
         */
        gp_share: number;
        /**
         * Annual decimal IRR hurdle (`0.12` = 12%) the LP must reach (at
         * 100% payout) before this tier's split activates; must be finite and greater than -1.
         */
        hurdle_irr: number;
        /**
         * LP share of each split dollar, in `[0, 1]`; must sum to 1 with
         * `gp_share`.
         */
        lp_share: number;
      };
    };
/**
 * Broad property classification for reporting / tagging.
 */
export type RealEstatePropertyType =
  "office" | "multifamily" | "retail" | "industrial" | "hospitality" | "mixed_use" | "other";
/**
 * Valuation method for a real estate asset.
 */
export type RealEstateValuationMethod = "dcf" | "direct_cap";
/**
 * Timing election for the dates of the explicit FCFF projection.
 */
export type ForecastTiming =
  | {
      kind: "dated_receipts";
    }
  | {
      kind: "midpoints";
      /**
       * Actual start date for each forecast period, aligned to its authored
       * flow end date. A forward stub begins on the valuation date.
       */
      period_starts: DateWire[];
    };
/**
 * Terminal value calculation method for DCF.
 */
export type TerminalValueSpec =
  | {
      /**
       * Perpetual stable growth rate as an annual decimal (e.g., 0.02 for
       * 2%). Must be < WACC.
       */
      stable_growth_rate: number;
      type: "gordon_growth";
      [k: string]: unknown;
    }
  | {
      /**
       * Multiple to apply (e.g., 10.0 for 10x EBITDA)
       */
      multiple: number;
      /**
       * Terminal metric in major currency units (for example, EBITDA).
       * Required for standalone pricing. A statement DCF can resolve it from a metric node.
       */
      terminal_metric?: number | null;
      type: "exit_multiple";
      [k: string]: unknown;
    }
  | {
      /**
       * Half-life of the growth fade in years (e.g., 5.0).
       */
      half_life_years: number;
      /**
       * Initial high growth rate (e.g., 0.15 for 15%).
       */
      high_growth_rate: number;
      /**
       * Long-run stable growth rate (e.g., 0.03 for 3%). Must be < WACC.
       */
      stable_growth_rate: number;
      type: "h_model";
      [k: string]: unknown;
    };
export type RepoDayCountWire = "act_360" | "act_365f";
/**
 * Which notes an assumed call redeems.
 */
export type CallScope =
  | "deal"
  | {
      tranche: string;
    };
/**
 * How defaulted collateral enters the OC numerator until its recovery cash
 * arrives.
 */
export type DefaultedValuation =
  | "recovery"
  | {
      market_value: {
        /**
         * Percent of defaulted par carried (`40.0` = 40%).
         */
        pct: number;
        [k: string]: unknown;
      };
    };
/**
 * What a failing coverage test does with the interest it diverts.
 */
export type CoverageTestAction = "pay_down_senior" | "reinvest";
/**
 * Type of coverage test (simplified to OC/IC only)
 */
export type CoverageTestType = "oc" | "ic" | "borrowing_base";
/**
 * Where the template places a coverage test tier.
 */
export type CoveragePlacement =
  | {
      kind: "after_tranche";
      /**
       * Tranche whose interest tier the test follows.
       */
      tranche_id: string;
    }
  | {
      kind: "after_junior_fees";
    };
/**
 * Notional a hedge swap's flows are scaled to each period.
 */
export type SwapNotional =
  | "contractual"
  | {
      tranche_par: string;
    }
  | "pool_par";
/**
 * Where a hedge swap's net payments rank in the waterfall.
 */
export type SwapPriority = "senior_fee" | "junior_fee";
/**
 * How collateral losses reach the note balances.
 *
 * Realized net loss (`default × (1 − recovery)`) is always tracked for the
 * cumulative-loss triggers; this policy decides whether it also reduces the
 * notes' outstanding principal before legal final.
 *
 * | Policy | Market | Note balances | Loss realized |
 * |---|---|---|---|
 * | `WriteDown` | RMBS, CMBS | reduced junior-first at each default | at default |
 * | `ParPreserving` | CLO, CBO, ABS, cards | carried at par; OC tests and the residual absorb losses | unpaid principal at legal final / liquidation |
 *
 * Under `ParPreserving` a subordinated note keeps accruing its full coupon
 * ahead of the residual holder; the OC numerator carries each defaulted
 * asset at its modeled recovery value until the recovery cash arrives.
 */
export type LossAllocationPolicy = "write_down" | "par_preserving";
/**
 * When a collateral loss is booked: at default (expected net loss, the
 * INTEX/Moody's Analytics convention for corporate collateral) or when the
 * defaulted loan liquidates and its recovery settles (mortgage servicing
 * convention, where the realized loss is known only at liquidation).
 *
 * The timing drives every cumulative-loss quantity: note write-downs under
 * [`LossAllocationPolicy::WriteDown`], the step-down and early-amortization
 * loss triggers and the excess-spread trap. The OC tests carry defaulted
 * collateral at its recovery value from the default date under both.
 */
export type LossRecognition = "at_default" | "at_liquidation";
/**
 * Consequences when triggers are breached
 */
export type TriggerConsequence =
  "divert_cash_flow" | "trap_excess_spread" | "accelerate_amortization" | "stop_reinvestment";
/**
 * Tranche seniority levels
 */
export type TrancheSeniority = "senior" | "mezzanine" | "subordinated" | "equity";
/**
 * Collection account(s) a waterfall tier draws on.
 *
 * Interest and principal proceeds are separate accounts in the executor.
 * A tier normally draws on the account matching its [`PaymentType`]; a
 * `Fee` or `Interest` tier may instead be allowed to top up from principal
 * proceeds (the CLO principal-waterfall convention that senior fees and
 * senior note interest shortfalls are paid from principal before any note
 * is redeemed). Cash taken from principal this way is reported as
 * [`WaterfallDistribution::principal_used_for_interest`].
 */
export type FundingSource = "interest" | "principal" | "interest_then_principal";
/**
 * Payment type classification
 */
export type PaymentType = "fee" | "interest" | "principal" | "residual" | "coverage_test";
/**
 * How to calculate payment amount
 */
export type PaymentCalculation =
  | {
      fixed_amount: {
        /**
         * Amount.
         */
        amount: Money;
        /**
         * Rounding convention.
         */
        rounding?: RoundingConvention | null;
      };
    }
  | {
      percentage_of_collateral: {
        /**
         * Annualized.
         */
        annualized: boolean;
        /**
         * Day count convention for annualization.
         */
        day_count?: DayCount | null;
        /**
         * Rate.
         */
        rate: number;
        /**
         * Rounding convention.
         */
        rounding?: RoundingConvention | null;
      };
    }
  | {
      percentage_of_special_serviced: {
        /**
         * Annualized.
         */
        annualized: boolean;
        /**
         * Day count convention for annualization.
         */
        day_count?: DayCount | null;
        /**
         * Rate.
         */
        rate: number;
        /**
         * Rounding convention.
         */
        rounding?: RoundingConvention | null;
      };
    }
  | {
      tranche_interest: {
        /**
         * Rounding convention.
         */
        rounding?: RoundingConvention | null;
        /**
         * Tranche id.
         */
        tranche_id: string;
      };
    }
  | {
      tranche_principal: {
        /**
         * Rounding convention.
         */
        rounding?: RoundingConvention | null;
        /**
         * Balance the regular principal pass amortizes the tranche down to;
         * `None` pays it in full. A coverage-test cure diversion at an earlier
         * position pays toward zero and counts toward this target, so the
         * regular pass only completes the remaining distance to it.
         */
        target_balance?: Money | null;
        /**
         * Tranche id.
         */
        tranche_id: string;
      };
    }
  | "residual_cash"
  | {
      reserve_replenishment: {
        /**
         * Target reserve balance the account should be replenished to.
         */
        target_balance: Money;
      };
    }
  | {
      capped_tranche_interest: {
        /**
         * Cap on the annualized coupon rate (decimal, e.g. `0.03` = 3%).
         */
        cap_rate: number;
        /**
         * Rounding convention.
         */
        rounding?: RoundingConvention | null;
        /**
         * Tranche id.
         */
        tranche_id: string;
      };
    }
  | {
      net_wac_carryover: {
        /**
         * Carryover balance outstanding at the period's opening.
         */
        amount: Money;
        /**
         * Tranche id.
         */
        tranche_id: string;
      };
    }
  | {
      incentive_fee: {
        /**
         * Equity IRR hurdle as an annual decimal.
         */
        hurdle_irr: number;
        /**
         * Share of the residual paid once the hurdle is met, in `[0, 1]`.
         */
        share: number;
      };
    };
/**
 * Rounding convention for payments
 */
export type RoundingConvention = "nearest" | "floor" | "ceiling";
/**
 * Recipient of waterfall payments
 */
export type RecipientType =
  | {
      service_provider: string;
    }
  | {
      manager_fee: ManagementFeeType;
    }
  | {
      tranche: string;
    }
  | "equity"
  | {
      reserve_account: string;
    };
/**
 * Type of management fee
 */
export type ManagementFeeType = "senior" | "subordinated" | "incentive";
/**
 * Target balance of the deal reserve account, re-evaluated every period.
 */
export type ReserveTarget =
  | {
      fixed: Money;
    }
  | {
      fraction_of_current: number;
    }
  | {
      fraction_of_original: number;
    }
  | {
      /**
       * @minItems 2
       * @maxItems 2
       */
      max: [ReserveTarget, ReserveTarget];
    };
/**
 * How a shifting-interest schedule value is read.
 */
export type ShiftMode = "shift_of_subordinate" | "senior_share";
/**
 * A single step-down performance trigger.
 *
 * Each variant is a per-period *health check* the deal must pass (in addition
 * to seasoning past the step-down date) for principal to switch to pro-rata.
 * All configured triggers must pass simultaneously; while any is breached the
 * deal reverts to sequential, so the switch is re-evaluated every period.
 *
 * Conventions (all evaluated on *current* balances each period):
 * - cumulative loss is a fraction of the *original* pool balance;
 * - the OC ratio is `current pool balance ÷ rated (non-equity) note balance`;
 * - credit enhancement is the senior cushion `(pool − senior note) ÷ pool`,
 *   where the senior note is the tranche with the lowest `payment_priority`.
 *   `TrancheStructure` gives every tranche a distinct priority, so for
 *   same-seniority senior classes (e.g. A-1/A-2) this is the first one in
 *   input order: A-1 is subtracted and A-2, ranked behind it, is not.
 *
 * `MaxDelinquency` reads the delinquent share of the pool, which is zero
 * unless the deal carries a `credit_model.delinquency` model.
 */
export type StepDownTrigger =
  | {
      max_cumulative_loss: number;
    }
  | {
      min_oc_ratio: number;
    }
  | {
      min_credit_enhancement: number;
    }
  | {
      max_delinquency: number;
    };
/**
 * Financing instruments supported by levered real-estate valuation and metrics.
 */
export type RealEstateFinancing =
  | {
      spec: Bond;
      type: "bond";
    }
  | {
      spec: TermLoan;
      type: "term_loan";
    }
  | {
      spec: RevolvingCredit;
      type: "revolving_credit";
    }
  | {
      spec: Repo;
      type: "repo";
    };
/**
 * Rule controlling when dynamic quantities may be explicitly recalculated.
 */
export type RebalanceRule =
  | {
      kind: "manual";
    }
  | {
      /**
       * Strictly increasing dates on which the new state becomes eligible.
       */
      dates: DateWire[];
      kind: "dates";
    }
  | {
      /**
       * Business-day adjustment applied to each generated date.
       */
      business_day_convention: BusinessDayConvention;
      /**
       * Registered holiday-calendar identifier.
       */
      calendar_id: string;
      /**
       * Optional final unadjusted schedule date.
       */
      end?: DateWire | null;
      /**
       * Rebalance cadence as a tenor (for example `1D`, `1W`, `1M`, `3M`).
       */
      frequency: Tenor;
      kind: "calendar";
      /**
       * Unadjusted schedule start.
       */
      start: DateWire;
    };
/**
 * Policy used to resolve signed leg quantities at initialization or rebalance.
 *
 * Each variant consumes the signed `score` on [`CompositeLegSpec`] as either
 * the quantity itself or a target score. Resolution happens only in
 * [`CompositeSpec::initialize`] / [`CompositeSpec::initialize_fixed`] or
 * [`CompositeInstrument::rebalance`].
 *
 * [`CompositeSpec::initialize`]: crate::instruments::composite::CompositeSpec::initialize
 * [`CompositeSpec::initialize_fixed`]: crate::instruments::composite::CompositeSpec::initialize_fixed
 * [`CompositeInstrument::rebalance`]: crate::instruments::composite::CompositeInstrument::rebalance
 *
 * # Formulas
 *
 * Let `w_i` be the leg score, `G` a positive reporting-currency gross
 * notional, `N_i` the absolute unit notional, `m_i` the unit metric, `s_i`
 * the (optionally neutralized) score, and `σ_i` annualized unit-P&L
 * volatility. With an anchor quantity `q_a`:
 *
 * ```text
 * FixedQuantity:     q_i = w_i
 * NotionalWeighted:  q_i = sign(w_i) · G · |w_i| / Σ|w| / N_i
 * MetricWeighted:    q_i = (s_i / s_a) · (q_a · m_a) / m_i
 * VolatilityWeighted:q_i = (w_i / w_a) · q_a · σ_a / σ_i
 * ```
 *
 * Neutralization rescales positive scores to sum to `+1` and negative scores
 * to sum to `-1` before metric weighting. User-defined expressions replace
 * these closed forms and must return a finite non-zero quantity per leg.
 *
 * # References
 *
 * - DV01-neutral and duration-weighted curve trades:
 *   `docs/REFERENCES.md#tuckman-serrat-fixed-income`
 */
export type WeightingMethod =
  | {
      kind: "fixed_quantity";
    }
  | {
      /**
       * Positive gross notional in the composite reporting currency.
       */
      gross_notional: Money;
      kind: "notional_weighted";
    }
  | {
      /**
       * Leg whose resolved quantity fixes the overall scale.
       */
      anchor_leg_id: Id;
      /**
       * Non-zero signed quantity assigned to the anchor leg.
       */
      anchor_quantity: number;
      kind: "metric_weighted";
      /**
       * Metric used as the weighting measure, such as `dv01` or `delta`.
       */
      metric: MetricId;
      /**
       * Whether positive and negative scores are normalized to `+1` and `-1`.
       */
      neutralize: boolean;
    }
  | {
      /**
       * Leg whose resolved quantity fixes the overall scale.
       */
      anchor_leg_id: Id;
      /**
       * Non-zero signed quantity assigned to the anchor leg.
       */
      anchor_quantity: number;
      /**
       * Positive periods-per-year factor used to annualize sample volatility.
       */
      annualization_factor: number;
      kind: "volatility_weighted";
      /**
       * Maximum number of most-recent P&L observations used.
       */
      lookback: number;
      /**
       * Minimum P&L observations required for every active leg.
       */
      min_observations: number;
    }
  | {
      /**
       * Positive periods-per-year factor used to annualize the
       * `leg.{id}.volatility` column (for example `252.0` for daily history).
       */
      annualization_factor: number;
      kind: "user_defined";
      /**
       * One scalar expression per leg, keyed by instrument identifier.
       *
       * Available columns: `as_of_days`, `leg.{id}.score`,
       * `leg.{id}.value`, `leg.{id}.fx_rate`, optional `leg.{id}.notional`,
       * `leg.{id}.metric.{metric}` for each required metric, and
       * `leg.{id}.volatility` when history has at least three observations
       * (annualized with `sqrt(annualization_factor)`). `leg.{id}.notional`
       * is the signed reporting-currency notional.
       */
      quantity_expressions: {
        [k: string]: Expr;
      };
      /**
       * Metrics populated into the expression context for every leg.
       */
      required_metrics: MetricId[];
    };
/**
 * Strongly-typed metric identifier.
 *
 * Provides compile-time validation, autocomplete support, and safe refactoring
 * when metric names change. Covers bond, IRS, deposit, and risk metrics.
 *
 * See unit tests and `examples/` for usage.
 */
export type MetricId = string;
/**
 * The core expression node types.
 *
 * Deserialization is strict (`deny_unknown_fields`): unknown fields inside
 * struct variants (`CsRef`, `BinOp`, `UnaryOp`, `IfThenElse`) are rejected.
 */
export type ExprNode =
  | {
      column: string;
    }
  | {
      cs_ref: {
        /**
         * Capital-structure component.
         */
        component: string;
        /**
         * Instrument id or `total`.
         */
        instrument_or_total: string;
      };
    }
  | {
      literal: number;
    }
  | {
      money_literal: Money;
    }
  | {
      /**
       * @minItems 2
       * @maxItems 2
       */
      call: [Function, Expr[]];
    }
  | {
      bin_op: {
        /**
         * Left operand
         */
        left: Expr;
        /**
         * Operator
         */
        op: BinOp;
        /**
         * Right operand
         */
        right: Expr;
      };
    }
  | {
      unary_op: {
        /**
         * Operator
         */
        op: UnaryOp;
        /**
         * Operand
         */
        operand: Expr;
      };
    }
  | {
      if_then_else: {
        /**
         * Condition expression
         */
        condition: Expr;
        /**
         * Else branch
         */
        else_expr: Expr;
        /**
         * Then branch
         */
        then_expr: Expr;
      };
    };
/**
 * Built-in function identifiers.
 */
export type Function =
  | "lag"
  | "diff"
  | "pct_change"
  | "cum_sum"
  | "cum_prod"
  | "cum_min"
  | "cum_max"
  | "rolling_mean"
  | "rolling_sum"
  | "ewm_mean"
  | "std"
  | "var"
  | "median"
  | "rolling_std"
  | "rolling_var"
  | "rolling_median"
  | "shift"
  | "rank"
  | "quantile"
  | "rolling_min"
  | "rolling_max"
  | "rolling_count"
  | "ewm_std"
  | "ewm_var"
  | "sum"
  | "mean"
  | "annualize"
  | "annualize_rate"
  | "ttm"
  | "ytd"
  | "qtd"
  | "fiscal_ytd"
  | "coalesce"
  | "ratio"
  | "min"
  | "max"
  | "abs"
  | "sign"
  | "growth_rate"
  | "pow"
  | "round"
  | "floor"
  | "ceil"
  | "ln"
  | "exp"
  | "log10"
  | "sqrt"
  | "clamp"
  | "is_missing";
/**
 * Binary operators for expressions.
 */
export type BinOp = "add" | "sub" | "mul" | "div" | "mod" | "eq" | "ne" | "lt" | "le" | "gt" | "ge" | "and" | "or";
/**
 * Unary operators for expressions.
 */
export type UnaryOp = "neg" | "not";
/**
 * Type of asset in the basket
 */
export type BasketAssetType = "equity" | "bond" | "etf" | "cash" | "commodity" | "derivative";
/**
 * Operating expense accrued at the basket's valuation cut.
 */
export type BasketExpense =
  | {
      type: "none";
    }
  | {
      /**
       * Nonnegative accrued cash per basket unit in the reporting currency.
       */
      amount: Money;
      type: "accrued";
    };
/**
 * OLS β shrinkage rule.
 */
export type BetaShrinkage =
  | "none"
  | {
      toward_one: {
        /**
         * Shrinkage weight in `[0, 1]`.
         */
        alpha: number;
      };
    };
/**
 * How a published loading was selected.
 */
export type BetaSource = "fitted" | "elected" | "folded" | "unit_proxy" | "supplied";
/**
 * What a bootstrap resamples from its historical series.
 */
export type ForecastBootstrapMode = "growth" | "diff";
/**
 * Reason a forecast entry appears in `BatchCovenantForecast::breaches`.
 */
export type BreachInclusionReason = "base_case_breach" | "probability_alert";
/**
 * How bucket factor means are weighted across issuers in the bucket.
 *
 * DTS (duration-times-spread) is the desk-standard credit-factor weight
 * (Ben Dor / Barclays): it avoids overweighting tight or short-duration
 * names. Position risk exposure remains `β × CS01`; DTS does not replace
 * CS01. [`BucketWeighting::Equal`] is the opt-out for tests and simple
 * equally-weighted books.
 *
 * The historical peel weights each date by **contemporaneous** DTS
 * (`SD × begin-of-period spread` in Returns space, `SD × same-date spread`
 * in Levels space), so no as-of information enters historical factor
 * construction. The anchor peel and decomposition use the as-of / current
 * cross-section DTS. Spread durations are a single per-issuer value across
 * the window; duration drift within the window is a documented
 * simplification.
 */
export type BucketWeighting = "equal" | "dts";
/**
 * Units for the bump magnitude. These control normalization to fraction or factor.
 */
export type BumpUnits = "rate_bp" | "percent" | "fraction" | "factor";
/**
 * Absolute short-rate volatility per square root ACT/365F model year.
 */
export type CapFloorHullWhiteVolatility =
  | {
      scalar: number;
    }
  | {
      piecewise: PiecewiseConstantCurve;
    }
  | {
      dated: {
        /**
         * Ordered effective dates beginning at the fit origin.
         */
        dates: DateWire[];
        /**
         * Absolute annual short-rate volatilities, one per date. The last extends flat.
         */
        values: number[];
      };
    };
/**
 * How capital-structure totals are converted into the reporting currency.
 *
 * Period-close conversion is the only supported policy. It must still be
 * chosen explicitly before instruments of more than one currency are
 * consolidated.
 */
export type CapitalFxPolicy = "period_end";
/**
 * Comparable units of an elected statement observation bound to a covenant metric.
 */
export type CovenantStatementUnit =
  | {
      kind: "ratio";
    }
  | {
      /**
       * Expected consistent ISO reporting currency.
       */
      currency: Currency;
      kind: "money";
    };
/**
 * Resolution rule when multiple active episodes emit `AccelerateMaturity`.
 */
export type MaturityConflictRule = "earliest_date" | "reject_conflict";
/**
 * Resolution rule when multiple active episodes emit `CashSweep` or `CashTrap`.
 */
export type SweepConflictRule = "max_fraction" | "reject_conflict";
/**
 * Resolution rule when multiple active episodes emit `RateIncrease`.
 */
export type RateConflictRule = "cumulative" | "max_rate" | "reject_conflict";
/**
 * The facilities a prepayment may repay.
 *
 * Eligibility is elected, never implied: either every eligible facility of
 * the structure (its term loans and revolvers), or the named ones.
 */
export type FacilitySelection =
  | "all_eligible"
  | {
      named: string[];
    };
/**
 * Type of financial, monetary, basket, custom, or qualitative covenant.
 */
export type CovenantType =
  | {
      kind: "max_debt_to_ebitda";
      /**
       * Maximum allowed ratio in turns.
       */
      threshold: number;
    }
  | {
      kind: "min_interest_coverage";
      /**
       * Minimum required ratio in turns.
       */
      threshold: number;
    }
  | {
      kind: "min_fixed_charge_coverage";
      /**
       * Minimum required coverage in turns.
       */
      threshold: number;
    }
  | {
      kind: "max_total_leverage";
      /**
       * Maximum allowed leverage in turns.
       */
      threshold: number;
    }
  | {
      kind: "max_senior_leverage";
      /**
       * Maximum allowed senior leverage in turns.
       */
      threshold: number;
    }
  | {
      kind: "min_asset_coverage";
      /**
       * Minimum required coverage in turns.
       */
      threshold: number;
    }
  | {
      kind: "negative";
      /**
       * Non-blank description of the restriction.
       */
      restriction: string;
    }
  | {
      kind: "affirmative";
      /**
       * Non-blank description of the requirement.
       */
      requirement: string;
    }
  | {
      kind: "custom";
      /**
       * Non-blank name of the custom metric.
       */
      metric: string;
      /**
       * Threshold test (maximum or minimum).
       */
      test: ThresholdTest;
    }
  | {
      kind: "basket";
      /**
       * Maximum allowed utilization (exact `Decimal`/`Money` or finite non-negative scalar).
       */
      limit: CovenantValue;
      /**
       * Non-blank basket identifier.
       */
      name: string;
    }
  | {
      kind: "min_dscr";
      /**
       * Minimum required coverage in turns.
       */
      threshold: number;
    }
  | {
      kind: "max_net_debt_to_ebitda";
      /**
       * Maximum allowed ratio in turns.
       */
      threshold: number;
    }
  | {
      kind: "max_capex";
      /**
       * Maximum allowed capex amount (`Money` or `Decimal`).
       */
      threshold: CovenantValue;
    }
  | {
      kind: "min_liquidity";
      /**
       * Minimum required liquidity (`Money` or `Decimal`).
       */
      threshold: CovenantValue;
    }
  | {
      kind: "max_ltv";
      /**
       * Maximum allowed LTV ratio (decimal fraction).
       */
      threshold: number;
    }
  | {
      kind: "min_debt_yield";
      /**
       * Minimum required debt yield (decimal fraction).
       */
      threshold: number;
    };
/**
 * Threshold test direction and typed bound.
 */
export type ThresholdTest =
  | {
      kind: "maximum";
      value: CovenantValue;
    }
  | {
      kind: "minimum";
      value: CovenantValue;
    };
/**
 * Policy electing how invalid ratio domains are reported.
 */
export type IndeterminatePolicy = "indeterminate" | "contractual_breach";
/**
 * Piecewise-constant threshold schedule for covenants.
 *
 * Entries are stored sorted by date ascending and must all share the same
 * [`CovenantValue`] domain and currency. If no entry applies on a test date,
 * [`ThresholdSchedule::threshold_for`] returns `None`.
 */
export type ThresholdSchedule = [DateWire, CovenantValue][];
/**
 * Instruments supported by company financial statement capital structures.
 *
 * This intentionally smaller union keeps the financial statement schema
 * focused on debt and its common interest-rate hedges. The payloads are
 * converted to the canonical valuations registry only when a model is
 * evaluated.
 */
export type FinancialStatementInstrument =
  | {
      spec: Bond;
      type: "bond";
    }
  | {
      spec: ConvertibleBond;
      type: "convertible_bond";
    }
  | {
      spec: RevolvingCredit;
      type: "revolving_credit";
    }
  | {
      spec: TermLoan;
      type: "term_loan";
    }
  | {
      spec: InterestRateSwap;
      type: "interest_rate_swap";
    }
  | {
      spec: CapFloor;
      type: "cap_floor";
    }
  | {
      spec: Swaption;
      type: "swaption";
    };
/**
 * Pricing when the metric of a [`PricingGridSpec`] has no value.
 */
export type MissingMetric = "error" | "highest_tier";
/**
 * Limit of a [`RefinancingGate`]. A metric exactly on the limit passes.
 */
export type RefinancingLimit =
  | {
      at_most: number;
    }
  | {
      at_least: number;
    };
/**
 * What a prepayment costs the borrower.
 */
export type PrepaymentPrice = "at_par" | "call_schedule";
/**
 * One elected deduction from, or credit to, the excess-cash-flow measure.
 */
export type EcfTerm =
  | {
      /**
       * Node id or formula.
       */
      expression: string;
      type: "input";
    }
  | {
      type: "paid_cash_interest";
    }
  | {
      type: "paid_fees";
    }
  | {
      type: "paid_scheduled_principal";
    }
  | {
      type: "paid_voluntary_prepayment";
    };
/**
 * Trigger condition for an inline reserve cash trap.
 */
export type CashTrapTrigger =
  | {
      /**
       * Pre-waterfall CFADS/cash-measure node or formula in the waterfall currency.
       */
      cash_measure: string;
      /**
       * Minimum DSCR required to keep distributions open (positive finite turns).
       */
      threshold: number;
      type: "min_paid_dscr";
    }
  | {
      /**
       * Strict Boolean DSL expression (may not read same-period `cs.*`).
       */
      condition: string;
      type: "expression";
    };
/**
 * Target balance rule for a waterfall reserve account (such as a DSRA).
 */
export type ReserveTargetSpec =
  | {
      /**
       * Non-negative target amount.
       */
      amount: Money;
      type: "fixed";
    }
  | {
      /**
       * Node id or formula evaluating to a non-negative amount in waterfall currency.
       */
      expression: string;
      type: "expression";
    }
  | {
      /**
       * Number of months of scheduled debt service to hold (e.g. `6` for a 6-month DSRA).
       */
      months: number;
      type: "months_of_debt_service";
    };
/**
 * Physical trajectory membership policy.
 */
export type PathMode = "all" | "sample";
/**
 * Kind of a [`RecoverySource`].
 */
export type RecoverySourceKind = "collateral" | "obligor";
/**
 * Model-specific typed valuation details.
 *
 * These details are for rich structured outputs that do not fit the scalar
 * `measures` map while still belonging in the standard valuation envelope.
 */
export type ValuationDetails =
  | {
      data: CompositeValuationDetails;
      type: "composite";
    }
  | {
      data: CreditDerivativeValuationDetails;
      type: "credit_derivative";
    }
  | {
      data: StochasticPricingResult;
      type: "structured_credit_stochastic";
    }
  | {
      data: FxValuationDetails;
      type: "fx";
    }
  | {
      data: MonteCarloValuationDetails;
      type: "monte_carlo";
    }
  | {
      data: RevolvingCreditValuationDetails;
      type: "revolving_credit";
    };
/**
 * Linear measure basis declared by the instrument's metric owner.
 */
export type MetricAggregation = "native_money" | "theta_period_money" | "factor_quantity" | "position_only";
/**
 * Financial experiment underlying a sensitivity in its published unit.
 */
export type ShockBasis =
  | "none"
  | "direct_rate"
  | "discount_rate"
  | "forward_rate"
  | "per_curve_rate"
  | "rate_quote"
  | "primary_quote_down"
  | "basis_quote_down"
  | "workout_yield"
  | "callable_oas"
  | "par_spread"
  | "z_spread"
  | "option_adjusted_spread"
  | "index_spread_duration"
  | "hazard_rate";
/**
 * Stochastic pricing mode.
 *
 * Monte Carlo is the only engine: each scenario path draws its monthly
 * systematic factors from a seeded Philox substream and runs the full deal
 * waterfall. The mode is echoed on
 * [`StochasticPricingResult::pricing_mode`]
 * so a result records the estimator count it was produced with.
 *
 * Test coverage:
 * `tests/instruments/structured_credit/unit/{stochastic_pricing_tests,stochastic_tranche_pv_tests}`
 * plus the convergence tests.
 */
export type StructuredCreditPricingMode = {
  monte_carlo: {
    /**
     * Pair each estimator's path with its sign-flipped mirror.
     */
    antithetic: boolean;
    /**
     * Number of independent estimators; must be at least two to estimate
     * sampling uncertainty. With `antithetic` each estimator averages a
     * `(Z, -Z)` pair, so the engine prices `2 × num_paths` scenario paths.
     * Sample standard error and the Student-t interval use this estimator
     * count, with `num_paths - 1` degrees of freedom.
     */
    num_paths: number;
  };
};
/**
 * Statistical unit of a monetary Monte Carlo estimate.
 */
export type Sampling =
  | {
      type: "independent";
    }
  | {
      type: "antithetic";
    }
  | {
      type: "deterministic";
    }
  | {
      /**
       * Complete replay profile with root seed and block shape.
       */
      profile: SobolProfile;
      /**
       * Sample standard deviation across equal block means in price units.
       */
      replicate_std_dev: number;
      /**
       * Actual grid knots in years from time zero to maturity.
       *
       * @minItems 2
       * @maxItems 41
       */
      times: [number, number, ...number[]];
      type: "sobol";
      /**
       * Whether evaluation used worker threads. Always false for Sobol.
       */
      use_parallel: false;
    };
/**
 * Assignment of a Sobol point to exact GBM increments.
 */
export type SobolConstruction = "chronological" | "brownian_bridge";
/**
 * A checked diagnostic record. Cashflow views do not reconstruct exact money.
 */
export type TraceEntry =
  | {
      /**
       * Finite cash amount in major cashflow currency units.
       */
      cashflow_amount: number;
      /**
       * Currency of the cashflow.
       */
      cashflow_currency: Currency;
      /**
       * Nonblank discount curve identifier.
       */
      curve_id: string;
      /**
       * Payment date in the supported calendar range.
       */
      date: DateWire;
      /**
       * Positive finite discount factor to payment.
       */
      discount_factor: number;
      kind: "cashflow_pv";
      /**
       * Finite projected present value in major PV currency units.
       */
      pv_amount: number;
      /**
       * Currency of the present value.
       */
      pv_currency: Currency;
      /**
       * Optional conditional survival to payment as a fraction in `[0, 1]`.
       */
      survival_probability?: number | null;
    }
  | {
      /**
       * Human-readable description of the step.
       */
      description: string;
      kind: "computation_step";
      /**
       * Optional JSON detail.
       */
      metadata?: {
        [k: string]: unknown;
      };
      /**
       * Producer step label.
       */
      name: string;
    };
/**
 * Quantity or reference level underlying a normalized metric.
 */
export type MetricDenominator =
  | "current_face"
  | "contract_face"
  | "rate_index"
  | "equity_underlying"
  | "total_return_index"
  | "base_currency"
  | "commodity_unit"
  | "pool_balance"
  | "collateral_value"
  | "short_rate_sigma"
  | "market_volatility"
  | "annualized_variance"
  | "no_default_pv"
  | "initial_face";
/**
 * Scale of the value relative to its denominator. A quote or fraction
 * remains unchanged when a portfolio sizes the holding.
 */
export type MetricNormalization = "amount" | "fraction" | "per_hundred" | "per_unit" | "per_vol_point" | "index_level";
/**
 * Unit family of a metric value.
 *
 * The classification follows the unit documented on each `MetricId`
 * constant. Currency-per-bump sensitivities (`dv01`, `cs01` and `rho` per
 * 1bp, `vega` per volatility point) are reported as
 * [`MetricUnit::Currency`]: the value is a currency amount and the bump is
 * part of the metric's definition, not of its unit.
 */
export type MetricUnit =
  | "currency"
  | "decimal"
  | "basis_points"
  | "years"
  | "percent"
  | "price_points"
  | "index_points"
  | "fx_rate"
  | "currency_per_unit"
  | "dimensionless"
  | "unknown";
/**
 * Coarse classification of an [`Error`] for host-language exception mapping.
 *
 * Language bindings map this three-way split onto their native exception
 * types (Python `KeyError` / `ValueError` / `RuntimeError`; JS error
 * `kind` of `"not_found"` / `"validation"` / `"computation"`), so the
 * partition is defined once here, by variant, never by message text.
 */
export type ErrorKind = "not_found" | "validation" | "computation";
/**
 * Estimator for issuer residuals and standalone factor variances.
 *
 * Sample variance divides the sum of squared, demeaned changes by n−1.
 * Zero-mean EWMA divides the sum of squared changes weighted by λ^age by
 * the sum of those same finite-window weights. The newest observation
 * has age zero. Both estimators require at least two aligned bp changes.
 * Under [`PanelSpace::Levels`] these are differences of peeled levels.
 *
 * The final covariance supplies published marginals and forecasts. They
 * may differ from standalone estimates after ridge or shrinkage.
 */
export type VolModelChoice =
  | "sample"
  | {
      ewma: {
        /**
         * Smoothing parameter λ ∈ (0, 1) (RiskMetrics daily default 0.94).
         */
        lambda: number;
      };
    };
/**
 * Strategy for assembling the factor covariance matrix.
 */
export type CovarianceStrategy =
  | "diagonal"
  | {
      ridge: {
        /**
         * Ridge regularisation in annualized **bp²**; must be `>= 0`.
         */
        alpha: number;
      };
    }
  | "full_sample_repaired"
  | "ledoit_wolf";
/**
 * Explicit covenant forecast mode (no hidden default mode or seed).
 */
export type ForecastMode =
  | {
      kind: "deterministic";
    }
  | {
      kind: "analytic";
      /**
       * Explicit horizon anchor date (must be on or before all test dates).
       */
      reference_date: DateWire;
      /**
       * Finite non-negative annualized log-volatility on the ACT/365.25 basis.
       */
      volatility: number;
    }
  | {
      /**
       * Simulate `(Z, -Z)` antithetic pairs treated as single sampling units.
       */
      antithetic: boolean;
      kind: "monte_carlo";
      /**
       * Exact path count (`>= 2` plain, or even `>= 4` with `antithetic == true`).
       */
      num_paths: number;
      /**
       * Explicit horizon anchor date (must be on or before all test dates).
       */
      reference_date: DateWire;
      /**
       * Explicit RNG seed (encoded as a decimal string on JSON wire).
       */
      seed: SeedWire;
      /**
       * Finite non-negative annualized log-volatility on the ACT/365.25 basis.
       */
      volatility: number;
    };
/**
 * Outcome of evaluating one covenant test on one date.
 *
 * Only `Passed` and `Breached` represent a contractual pass/fail result.
 */
export type CovenantOutcome =
  | "passed"
  | "breached"
  | "indeterminate"
  | "inactive"
  | "waived"
  | "untriggered"
  | "incomplete"
  | "requires_external_assessment";
/**
 * Arithmetic overflow encountered when computing headroom measures.
 */
export type HeadroomOverflow = "absolute_and_relative" | "relative_only";
/**
 * A single level in the credit factor hierarchy.
 *
 * Built-in variants (`Rating`, `Region`, `Sector`) have canonical tag keys.
 * `Custom(key)` reads `issuer_tags[key]` for arbitrary user-defined dimensions
 * such as `"Currency"` or `"AssetType"`.
 */
export type HierarchyDimension =
  | "rating"
  | "region"
  | "sector"
  | {
      custom: string;
    };
/**
 * Observation frequency of a complete, regular credit history panel.
 *
 * Annualization used for sample/EWMA variance and Ledoit-Wolf covariance
 * is derived from this enum (`252` / `12` / `4`). There is no free
 * annualization float.
 */
export type PanelFrequency = "daily" | "monthly" | "quarterly";
/**
 * Calibration policy governing which issuers receive a per-issuer regression.
 *
 * - `Dynamic` — apply a minimum-history threshold and honour per-issuer overrides.
 * - `GloballyOff` — every issuer is treated as `BucketOnly`; no per-issuer
 *   regression is run.  Useful for simpler factor models or data-sparse periods.
 */
export type IssuerBetaPolicy =
  | {
      dynamic: {
        /**
         * Minimum number of monthly return observations needed to attempt OLS.
         *
         * Default is 24 months.
         */
        min_history: number;
        /**
         * Per-issuer overrides that can force or suppress per-issuer regression.
         *
         * Keys without an entry default to [`IssuerBetaOverride::Auto`].
         */
        overrides: {
          [k: string]: IssuerBetaOverride;
        };
      };
    }
  | "globally_off";
/**
 * Per-issuer regression behavior override supplied by the user before calibration.
 *
 * This is the *input* override; the *resolved* outcome is [`IssuerBetaMode`].
 *
 * - `Auto` — let the calibration decide based on `min_history`.
 * - `ForceIssuerBeta` — always run per-issuer regression regardless of history.
 * - `ForceBucketOnly` — never run per-issuer regression for this issuer.
 */
export type IssuerBetaOverride = "auto" | "force_issuer_beta" | "force_bucket_only";
/**
 * Whether the calibrator works in price-difference (return) or raw-level space.
 *
 * `Returns` (the default) matches the spec's reference math: `r_i(t) =
 * S_i(t) - S_i(t-1)` and the generic factor is differenced the same way.
 */
export type PanelSpace = "returns" | "levels";
/**
 * Required credit pool composition. Named entries remain a list until duplicate checks.
 */
export type CreditCompositionState =
  | {
      mode: "homogeneous";
      /**
       * Positive original pool size.
       */
      num_constituents: number;
      /**
       * Future cash recovery fraction.
       */
      recovery_rate: number;
    }
  | {
      /**
       * One complete entry per issuer, including zero-weight names.
       */
      members: CreditMemberState[];
      mode: "named";
    };
/**
 * Broad classification of a risk factor.
 */
export type FactorType =
  | "rates"
  | "credit"
  | "equity"
  | "fx"
  | "volatility"
  | "commodity"
  | "inflation"
  | {
      custom: string;
    };
/**
 * How a factor movement translates to market-data perturbations.
 */
export type MarketMapping =
  | {
      curve_parallel: {
        /**
         * Curves bumped by the factor.
         */
        curve_ids: Id[];
        /**
         * Rate and credit factors use additive basis points. Commodity price
         * curves use relative percent (`5` moves a price of `80` to `84`).
         */
        units: BumpUnits;
      };
    }
  | {
      curve_bucketed: {
        /**
         * Curve receiving the bucketed bump.
         */
        curve_id: Id;
        /**
         * `(tenor_years, weight)` pairs describing the bucketed shift.
         *
         * Weights are typically chosen to sum to `1.0` across the buckets used
         * by the factor so that the factor move preserves the intended overall
         * shock size while localizing it along the tenor axis.
         */
        tenor_weights: [number, number][];
      };
    }
  | {
      equity_spot: {
        /**
         * Tickers moved by the factor.
         */
        tickers: string[];
      };
    }
  | {
      fx_rate: {
        /**
         * Currency pair moved by the factor.
         *
         * @minItems 2
         * @maxItems 2
         */
        pair: [Currency, Currency];
      };
    }
  | {
      vol_shift: {
        /**
         * Volatility factors use `Percent` as absolute percentage points
         * (`1` shifts decimal volatility from `0.20` to `0.21`).
         */
        units: BumpUnits;
        /**
         * Volatility surfaces moved by the factor.
         */
        vol_surface_ids: string[];
      };
    };
/**
 * Declarative matcher configuration that can be serialized and rebuilt.
 */
export type MatchingConfig =
  | {
      mapping_table: MappingRule[];
    }
  | {
      cascade: MatchingConfig[];
    }
  | {
      hierarchical: HierarchicalConfig;
    }
  | {
      credit_hierarchical: CreditHierarchicalConfig;
    };
/**
 * Classification of a curve dependency's role.
 */
export type CurveType = "discount" | "forward" | "hazard" | "inflation" | "base_correlation";
/**
 * Classification used by dependency filters and declarative matching config.
 */
export type DependencyType = "discount" | "forward" | "credit" | "spot" | "vol" | "fx" | "series";
/**
 * Finite JSON number greater than or equal to zero.
 */
export type NonNegativeF64Wire = number;
/**
 * Resolved regression mode stored in the calibrated artifact.
 *
 * A `BucketOnly` issuer's betas are all 1.0 and carry no fit statistics.
 */
export type IssuerBetaMode = "issuer_beta" | "bucket_only";
/**
 * Risk measure used when aggregating factor exposures.
 */
export type RiskMeasure =
  | "variance"
  | "volatility"
  | {
      var: {
        /**
         * Confidence level in the open interval `(0.5, 1)`.
         */
        confidence: number;
      };
    }
  | {
      expected_shortfall: {
        /**
         * Confidence level in the open interval `(0.5, 1)`.
         */
        confidence: number;
      };
    };
/**
 * Policy for handling dependencies that do not match any factor.
 *
 * Serializes in `snake_case`, matching the crate-wide wire convention and
 * this type's own `Display` representation.
 */
export type UnmatchedPolicy = "strict" | "warn";
/**
 * Sole supported credit-factor-model contract marker.
 */
export type CreditFactorModelSchema = "finstack_quant.credit_factor_model/1";
/**
 * Origin of the published issuer rows and covariance.
 *
 * A supplied model declares its coefficients directly. Only a replayable
 * calibration may claim fitted loadings or calibrated covariance diagnostics.
 */
export type CreditModelSource =
  | "supplied"
  | {
      calibrated_v1: {
        /**
         * Canonical digest of the actual observed dates and sampling frequency.
         */
        calendar_id: string;
        /**
         * Effective estimator choices, weighting and proxy authorizations.
         */
        config: CreditCalibrationConfig;
        /**
         * Canonical digest of input observations, overrides and effective settings.
         */
        input_id: string;
        /**
         * Original decimal spread observations and dated cross-section.
         */
        inputs: CreditCalibrationInputs;
      };
    };
/**
 * Volatility model for a systematic factor or an issuer's idiosyncratic adder.
 *
 * The `Sample` variant stores a single variance estimate; `Ewma` additionally
 * persists the smoothing parameter used at calibration time.
 */
export type VolModel =
  | {
      sample: {
        /**
         * Annualized variance estimate.
         */
        variance: number;
      };
    }
  | {
      ewma: {
        /**
         * Annualized one-step-ahead variance forecast.
         */
        variance: number;
      };
    };
/**
 * Stage of persisted artifact loading that produced a diagnostic.
 */
export type LoadPhase = "parse" | "version" | "structure" | "semantic" | "hash" | "build";
/**
 * Severity assigned to a persisted artifact diagnostic.
 */
export type Severity = "error" | "warning";
/**
 * Dividend payment specification.
 */
export type Dividend =
  | {
      cash: number;
    }
  | {
      proportional: number;
    };
/**
 * Method for computing downturn LGD from base (through-the-cycle) LGD.
 */
export type DownturnMethod =
  | {
      stressed_approximation: {
        /**
         * Asset correlation in [0, 1].
         */
        asset_correlation: number;
        /**
         * Nonnegative LGD sensitivity to the systematic factor.
         */
        lgd_sensitivity: number;
        /**
         * Stress quantile for the downturn scenario in [0.5, 1).
         */
        stress_quantile: number;
      };
    }
  | {
      add_on_and_floor: {
        /**
         * Additive LGD increment in [0, 1].
         */
        add_on: number;
        /**
         * Absolute LGD floor in [0, 1].
         */
        floor: number;
      };
    };
/**
 * DRC sector classification.
 */
export type DrcSector = "sovereign" | "corporate" | "local_government";
/**
 * DRC seniority for LGD assignment.
 */
export type DrcSeniority = "covered_bond" | "senior_unsecured" | "subordinated" | "equity";
/**
 * Source snapshot and sampling choices of a derived strike grid.
 * A shock changes current quotes while preserving their construction basis.
 */
export type VolConstruction =
  | {
      /**
       * Parameters, construction forwards, interpolation and source clock.
       */
      cube: VolCube;
      kind: "cube";
      /**
       * Fixed underlying tenor in years on the source axis.
       */
      tenor: number;
    }
  | {
      /**
       * Outright delivery forwards in quote per base unit, in exact row order.
       */
      delivery_forwards: number[];
      /**
       * Relative acceptance tolerance for represented forward delta.
       */
      delta_rel_tol: number;
      kind: "fx_delta";
      /**
       * Original ordered pair, quote rows, expiries and source clock.
       */
      surface: FxDeltaVolSurface;
    };
/**
 * Interpolation contract for vol surfaces.
 */
export type VolInterpolationMode = "vol" | "total_variance";
/**
 * Support for fixed-moneyness observations beyond a neighboring smile's strike grid.
 */
export type ImpliedWingPolicy = "strict" | "flat";
/**
 * Path of a fade to target.
 */
export type ForecastFadeShape = "linear" | "geometric" | "exponential";
/**
 * A forecast method with its typed parameters.
 *
 * Serializes as `{ "method": ..., "params": { ... } }`. `params` may be
 * omitted when the method needs none.
 */
export type ForecastSpec =
  | {
      method: "forward_fill";
      params?: BoundsParams;
      [k: string]: unknown;
    }
  | {
      method: "growth_pct";
      params: GrowthPctParams;
      [k: string]: unknown;
    }
  | {
      method: "curve_pct";
      params: CurvePctParams;
      [k: string]: unknown;
    }
  | {
      method: "normal";
      params: DistributionParams;
      [k: string]: unknown;
    }
  | {
      method: "log_normal";
      params: DistributionParams;
      [k: string]: unknown;
    }
  | {
      method: "override";
      params: OverrideParams;
      [k: string]: unknown;
    }
  | {
      method: "time_series";
      params: TimeSeriesParams;
      [k: string]: unknown;
    }
  | {
      method: "seasonal";
      params: SeasonalParams;
      [k: string]: unknown;
    }
  | {
      method: "mean_reverting";
      params: MeanRevertingParams;
      [k: string]: unknown;
    }
  | {
      method: "bootstrap";
      params: BootstrapParams;
      [k: string]: unknown;
    }
  | {
      method: "fade_to_target";
      params: FadeToTargetParams;
      [k: string]: unknown;
    };
/**
 * Trend model of a time-series forecast.
 */
export type ForecastTrendMethod = "linear" | "exponential" | "moving_average";
/**
 * Seasonal decomposition mode.
 */
export type SeasonalMode = "additive" | "multiplicative";
/**
 * Node computation type.
 *
 * Determines how a node's value is computed:
 * - **Value**: Only explicit values (actuals, assumptions)
 * - **Calculated**: Only formula-derived
 * - **Mixed**: Value OR Forecast OR Formula (precedence: Value > Forecast > Formula)
 */
export type NodeType = "value" | "calculated" | "mixed";
export type Interpolation = "linear" | "constant_intervals";
/**
 * Discloses whether a Monte Carlo estimate hit an endpoint (zero SE conveys no certainty).
 */
export type SamplingEndpointFlag = "interior" | "zero_hit" | "all_hit";
/**
 * Canonical schema marker for persisted instrument envelopes.
 */
export type InstrumentSchema = "finstack_quant.instrument/1";
/**
 * Origin and time interpretation of a local volatility grid.
 */
export type LocalVolGridKind = "explicit" | "pointwise" | "calibrated";
/**
 * A single market dependency extracted from an instrument.
 */
export type MarketDependency =
  | {
      curve: {
        /**
         * Role played by the curve.
         */
        curve_type: CurveType;
        /**
         * Curve identifier.
         */
        id: Id;
      };
    }
  | {
      credit_curve: {
        /**
         * Curve identifier.
         */
        id: Id;
      };
    }
  | {
      spot: {
        /**
         * Spot identifier or ticker.
         */
        id: string;
      };
    }
  | {
      vol_surface: {
        /**
         * Surface identifier.
         */
        id: string;
      };
    }
  | {
      fx_pair: {
        /**
         * Base currency.
         */
        base: Currency;
        /**
         * Quote currency.
         */
        quote: Currency;
      };
    }
  | {
      series: {
        /**
         * Series identifier.
         */
        id: string;
      };
    };
/**
 * Unit of a [`SensitivityStep`] market move; the sensitivity is a currency
 * amount per one such unit.
 */
export type MoveUnit = "basis_point" | "vol_point" | "percent" | "price_unit";
/**
 * Identifies a margin netting set.
 *
 * Instruments in the same netting set can offset each other for margin
 * calculation purposes. The netting set is typically defined by the
 * CSA agreement (bilateral) or by CCP membership (cleared) — these two
 * shapes are mutually exclusive, so the type encodes them as enum
 * variants rather than as a struct with two `Option<String>` fields
 * that could in principle both be set or both be unset.
 */
export type NettingSetId =
  | {
      /**
       * Counterparty identifier
       */
      counterparty_id: string;
      /**
       * CSA identifier
       */
      csa_id: string;
      kind: "bilateral";
    }
  | {
      /**
       * CCP identifier (also used as the counterparty id)
       */
      ccp_id: string;
      kind: "cleared";
    };
/**
 * Source of a per-position residual variance contribution.
 *
 * Distinguishes residuals derived from a credit factor model (where the
 * idiosyncratic adder is calibrated per issuer) from generic / unattributed
 * residual sources used by other decomposers.
 */
export type ResidualContributionSource =
  | {
      /**
       * Issuer whose idiosyncratic vol drives this residual contribution.
       */
      issuer_id: string;
      kind: "from_credit_model";
    }
  | {
      kind: "other";
    };
/**
 * Stochastic process to simulate, with its parameters.
 *
 * Serialized as an internally tagged object: `{"type": "gbm", "r": 0.03, ...}`.
 * Parameters are re-validated when [`simulate_paths`](super::simulate_paths) runs, so a spec read
 * from JSON cannot bypass the range checks of the Rust constructors.
 */
export type ProcessSpec =
  | {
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
      type: "gbm";
    }
  | {
      /**
       * Dividend schedule as `[time, dividend]` pairs. `time` is the
       * ex-dividend time in years, strictly positive and increasing. Uniform
       * grids include these times. Explicit grids must already contain them.
       * A cash dividend is a non-negative ex-value in spot units and
       * a proportional dividend a non-negative decimal fraction of spot.
       */
      dividends: [number, Dividend][];
      /**
       * Diffusion parameters between dividend dates. Set `q` to zero when
       * every dividend is listed explicitly.
       */
      params: GbmParams;
      type: "gbm_with_dividends";
    }
  | {
      /**
       * Per-asset parameters; the vector length is the state dimension.
       */
      assets: GbmParams[];
      /**
       * Row-major `n x n` correlation matrix of the driving Brownian
       * motions; omitted means independent assets.
       */
      correlation?: number[] | null;
      /**
       * Conditional-variance threshold in [0, 1), required exactly with a matrix.
       */
      pivot_tolerance?: number | null;
      type: "multi_gbm";
    }
  | {
      /**
       * Constant drift per year.
       */
      mu: number;
      /**
       * Constant diffusion scale per square root year.
       */
      sigma: number;
      type: "brownian";
    }
  | {
      /**
       * Row-major `n x n` correlation matrix of the driving Brownian
       * motions; omitted means independent components.
       */
      correlation?: number[] | null;
      /**
       * Per-component drifts per year; the vector length is the state
       * dimension.
       */
      mus: number[];
      /**
       * Conditional-variance threshold in [0, 1), required exactly with a matrix.
       */
      pivot_tolerance?: number | null;
      /**
       * Per-component diffusion scales per square-root year, non-negative.
       */
      sigmas: number[];
      type: "multi_brownian";
    }
  | {
      /**
       * Optional row-major `n x n` correlation matrix.
       */
      correlation?: number[] | null;
      /**
       * Mean-reversion speeds `κ_i` per year.
       */
      kappas: number[];
      /**
       * Conditional-variance tolerance in [0, 1), supplied only with a correlation matrix.
       */
      pivot_tolerance?: number | null;
      /**
       * Diffusion scales `σ_i` per square root year.
       */
      sigmas: number[];
      /**
       * Long-run means `θ_i` in state units.
       */
      thetas: number[];
      type: "multi_ou";
    }
  | (HullWhite1FParams & {
      type: "hull_white_1f";
      [k: string]: unknown;
    })
  | {
      /**
       * Positive mean reversion speed per model year.
       */
      kappa: number;
      /**
       * Diffusion in square-root factor units per square root model year.
       */
      sigma: number;
      /**
       * Nonnegative long-run level in factor units.
       */
      theta: number;
      type: "cir";
    }
  | {
      /**
       * Parameters of the unshifted CIR factor.
       */
      params: CirParams;
      /**
       * Shift values `φ` as decimal rates, one per entry of `shift_times`;
       * each applies from its time until the next.
       */
      shift_curve: number[];
      /**
       * Strictly increasing start times in years from zero. The final
       * shift remains constant beyond its knot.
       */
      shift_times: number[];
      type: "cir_plus_plus";
    }
  | {
      /**
       * Mean reversion speed.
       */
      kappa: number;
      /**
       * Continuously compounded dividend or foreign yield as an annual decimal.
       */
      q: number;
      /**
       * Continuously compounded risk-free rate as an annual decimal.
       */
      r: number;
      /**
       * Spot-variance correlation.
       */
      rho: number;
      /**
       * Long-run variance.
       */
      theta: number;
      type: "heston";
      /**
       * Initial variance.
       */
      v0: number;
      /**
       * Vol-of-vol.
       */
      vol_of_vol: number;
    }
  | {
      /**
       * Mean reversion per model year.
       */
      kappa: number;
      /**
       * Signed constant short drift shift per model year.
       */
      lambda_x: number;
      /**
       * Effective long log drift per model year.
       */
      mu_y: number;
      /**
       * Instantaneous Brownian correlation.
       */
      rho_xy: number;
      /**
       * Short log volatility per square root of model year.
       */
      sigma_x: number;
      /**
       * Long log volatility per square root of model year.
       */
      sigma_y: number;
      type: "schwartz_smith";
    }
  | {
      /**
       * Explicit out-of-grid coordinate policy.
       */
      boundary: VolBoundary;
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
       * simulation start, strike axis in spot price units.
       */
      surface: LocalVolSurface;
      type: "local_vol";
    }
  | {
      accrual_factors: number[];
      displacements: number[];
      initial_forwards: number[];
      num_factors: number;
      tenors: number[];
      type: "lmm";
      vol_times: number[];
      vol_values: number[][][];
    }
  | {
      /**
       * Vol-of-vol scaling (η ≥ 0).
       */
      eta: number;
      /**
       * Hurst exponent H ∈ (0, 0.5), typically 0.07–0.12 for equity indices.
       */
      hurst: HurstExponent;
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
      type: "rough_bergomi";
      /**
       * Initial forward variance curve ξ₀(t).
       */
      xi: ForwardVarianceCurve;
    }
  | {
      /**
       * Hurst exponent H ∈ (0, 0.5) — controls the roughness of the variance.
       */
      hurst: HurstExponent;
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
      type: "rough_heston";
      /**
       * Initial variance (v₀ > 0).
       */
      v0: number;
      /**
       * Volatility of variance — vol-of-vol (σᵥ > 0).
       */
      vol_of_vol: number;
    }
  | {
      /**
       * Vol-of-vol scaling (η ≥ 0).
       */
      eta: number;
      /**
       * Hurst exponent H ∈ (0, 0.5) for the rough vol driver.
       */
      hurst: HurstExponent;
      /**
       * Mean reversion of the short rate (κ ≥ 0).
       */
      kappa: number;
      /**
       * Time knots for the initial forward rate curve φ(t) = f(0, t).
       */
      phi_times: number[];
      /**
       * Value knots for the initial forward rate curve φ(t) = f(0, t).
       */
      phi_values: number[];
      /**
       * Correlation between rate and vol innovations ρ ∈ [-1, 1].
       */
      rho: number;
      /**
       * Base volatility term structure σ₀(t) for the rate process.
       */
      sigma_base: BaseVolatility;
      type: "cheyette_rough";
    };
/**
 * How to handle coordinates beyond a sampled volatility grid.
 */
export type VolBoundary = "strict" | "flat";
/**
 * Why part of a position's risk is not in a decomposition.
 */
export type UnmodelledReason =
  | {
      unmatched_dependency: {
        /**
         * The unmatched dependency, as its debug description.
         */
        dependency: string;
      };
    }
  | {
      undeclared_factor: {
        /**
         * The undeclared factor identifier.
         */
        factor_id: Id;
      };
    }
  | {
      uncalibrated_issuer: {
        /**
         * The position's issuer id; `None` when the instrument carries none.
         */
        issuer_id?: string | null;
      };
    };
/**
 * Free alpha or a root on the supplied increasing branch of the observed ATM quote.
 */
export type SabrFitMode =
  | "free"
  | {
      pinned: {
        /**
         * Positive closed alpha bracket in model scale units.
         *
         * @minItems 2
         * @maxItems 2
         */
        alpha_bracket: [number, number];
        /**
         * Positive absolute root tolerance in alpha units.
         */
        alpha_tolerance: number;
        /**
         * Positive maximum Brent updates per pin.
         */
        max_updates: number;
        /**
         * Positive ATM volatility error budget, no greater than the slice cap.
         */
        quote_tolerance: number;
      };
    };
/**
 * Model-owned transition used to advance the process.
 */
export type SchemeSpec =
  | "exact"
  | "exact_schwartz_smith"
  | "log_euler"
  | "qe"
  | "qe_m"
  | "lmm_predictor_corrector"
  | "rough_bergomi_euler"
  | "rough_heston_hybrid"
  | "cheyette_rough_frozen_amplitude";
/**
 * Historical scoring specification, using the same tags as the request.
 */
export type ScoringModel =
  | "altman_z_score"
  | "altman_z_prime"
  | "altman_z_double_prime"
  | "altman_em_score"
  | "ohlson_o_score"
  | "zmijewski_score";
/**
 * Descriptive Altman screen, with both boundaries in the grey interval.
 */
export type ScoringZone = "safe" | "grey" | "distress";
/**
 * Risk classes for SIMM categorization.
 */
export type SimmRiskClass =
  "interest_rate" | "credit_qualifying" | "credit_non_qualifying" | "equity" | "commodity" | "fx";
/**
 * Column storage variants supported by the table envelope.
 */
export type TableColumnData =
  | {
      type: "string";
      values: string[];
    }
  | {
      type: "nullable_string";
      values: (string | null)[];
    }
  | {
      type: "float64";
      values: NonFiniteF64Wire[];
    }
  | {
      type: "nullable_float64";
      values: (NonFiniteF64Wire | null)[];
    }
  | {
      type: "u_int32";
      values: number[];
    }
  | {
      type: "nullable_u_int32";
      values: (number | null)[];
    }
  | {
      type: "int64";
      values: number[];
    }
  | {
      type: "nullable_int64";
      values: (number | null)[];
    }
  | {
      type: "boolean";
      values: boolean[];
    }
  | {
      type: "nullable_boolean";
      values: (boolean | null)[];
    }
  | {
      type: "date";
      values: DateWire[];
    }
  | {
      type: "nullable_date";
      values: (DateWire | null)[];
    };
/**
 * Optional semantic hint for a column.
 */
export type TableColumnRole = "dimension" | "index" | "measure" | "attribute";
/**
 * Dated borrowing-base certificate update revising collateral balances and/or
 * availability reserves from `date` onward (piecewise constant).
 */
export interface AblBalanceUpdate {
  /**
   * Updated eligible balances keyed by [`AblCollateralCategory::name`].
   * Categories omitted from the map retain their prior balance.
   */
  category_balances?: {
    [k: string]: Money;
  };
  /**
   * Effective date of the borrowing-base certificate (strictly after
   * `issue_date` and on or before `maturity`).
   */
  date: DateWire;
  /**
   * Optional replacement reserve schedule effective from `date` onward.
   * `None` retains the previously active reserves.
   */
  reserves?: AblReserve[] | null;
}
/**
 * Currency-tagged monetary amount with safe arithmetic.
 *
 * Values retain decimal precision independently of ISO 4217 display precision.
 *
 * When you need configurable rounding during ingestion, use
 * [`Money::new_with_config`].
 */
export interface Money {
  /**
   * Monetary amount, carried on the wire as an exact decimal string rather
   * than a JSON number so no precision is lost in transit. Construction with
   * configuration applies the selected ingest scale; raw construction does not.
   */
  amount: DecimalWire;
  /**
   * ISO 4217 currency of `amount`. Arithmetic between two `Money` values
   * requires this to match; there is no implicit conversion.
   */
  currency: Currency;
}
/**
 * Availability or dilution reserve deducted from the gross ABL borrowing base
 * (for example landlord rent reserve, dilution reserve, or bank-product reserve).
 */
export interface AblReserve {
  /**
   * Reserve amount deducted from gross borrowing base, in the facility
   * currency (non-negative).
   */
  amount: Money;
  /**
   * Human-readable reserve name (for example `"dilution_reserve"`).
   */
  name: string;
}
/**
 * One collateral bucket contributing to a corporate ABL borrowing base
 * (for example eligible accounts receivable at an 85% advance rate or
 * eligible inventory at a 50% advance rate with a sublimit).
 */
export interface AblCollateralCategory {
  /**
   * Advance rate applied to eligible collateral, as a decimal in `[0, 1]`
   * (for example `0.85` for 85%).
   */
  advance_rate: number;
  /**
   * Opening eligible collateral balance in force from `issue_date`, in the
   * facility currency (non-negative).
   */
  eligible_balance: Money;
  /**
   * Optional maximum share of the gross borrowing base that this category
   * may represent, as a decimal in `(0, 1]` (for example `0.35` caps
   * inventory at 35% of gross borrowing base).
   */
  max_concentration?: number | null;
  /**
   * Unique identifier for the collateral category (for example `"accounts_receivable"`).
   */
  name: string;
  /**
   * Optional dollar cap on this category's borrowing-base contribution, in
   * the facility currency.
   */
  sublimit?: Money | null;
}
/**
 * Evidence for one active operation. Configured bindings have a separate
 * ordered ledger in the statement report.
 */
export interface ActionReport {
  /**
   * Changed parameters, quotes, inventory occurrences, dates or input cells.
   */
  changed_effects: number;
  /**
   * Full native delivery for a curve action, including zero requests.
   */
  curve?: CurveDelivery | null;
  /**
   * Zero-based position in the original specification, shared by expansions.
   */
  operation_index: number;
  /**
   * Stage in which this action ran.
   */
  phase: ActionPhase;
  /**
   * Contiguous shock entries emitted for this action, including identities.
   */
  shock_count: number;
  /**
   * First entry in the application's ordered shock list.
   */
  shock_start: number;
}
/**
 * Actual native states bounding a single executed curve action.
 *
 * Factor states retain the interpolant and cumulative zero-shock shape,
 * including the origin wing. CPI levels retain their series and fixed
 * anchor. Price levels retain their kind and original grid. Hazard states
 * include the recovery, calibration evidence and exact quote bindings.
 */
export interface CurveDelivery {
  /**
   * State after the entire action, including unchanged and zero rows.
   */
  after: CurveState;
  /**
   * State immediately preceding the action, after all earlier actions.
   */
  before: CurveState;
  /**
   * One entry per par-risk quote for a CDS spread action, otherwise empty.
   */
  par_spreads: ParSpreadChange[];
  /**
   * Resolved direct instruction including node coordinates, elected match
   * mode and any named discount dependency. This survives even when a
   * zero request emits no key-rate bumps.
   */
  request: OperationSpec;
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
 * The outcome of one calibration, independent of any later transformations.
 */
export interface CalibrationOutcome {
  /**
   * Whether the original fit passed its recorded acceptance policy.
   */
  accepted: boolean;
  /**
   * Required external evaluators keyed by curve ID, excluding their recipe sidecars.
   */
  dependencies: {
    [k: string]: unknown;
  };
  /**
   * Original evaluator, excluding the recipe itself and post-fit FX policy.
   */
  output: {
    [k: string]: unknown;
  };
  /**
   * Implementation and release that produced this record.
   */
  producer: string;
  /**
   * Signed quote residuals in present value per unit of notional.
   */
  residuals_per_unit: {
    [k: string]: number;
  };
}
/**
 * A parsed tenor representing a time period.
 *
 * Tenors are commonly used in financial markets to specify maturities,
 * payment frequencies, and rate fixing periods.
 */
export interface Tenor {
  /**
   * Number of `unit` periods in the tenor. Must be at least 1; `0` is
   * rejected because a zero-length period makes schedule generation loop.
   */
  count: number;
  /**
   * Calendar unit the count is expressed in, such as days, weeks, months,
   * or years.
   */
  unit: TenorUnit;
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
 * Publication identity and units of an observed or projected inflation level.
 */
export interface InflationSeries {
  /**
   * Currency of contracts referencing this index.
   */
  currency: Currency;
  /**
   * Published reference period and index scale, for example `1982-84=100`.
   */
  reference_base: string;
  /**
   * True for seasonally adjusted levels and false for unadjusted levels.
   */
  seasonally_adjusted: boolean;
  /**
   * Publisher release or contract-frozen vintage required for this series.
   */
  selection: string;
  /**
   * Publisher-qualified identifier of the statistical series.
   */
  series_id: string;
}
/**
 * Realized move of one uniquely bound quote in the par-risk basis.
 */
export interface ParSpreadChange {
  /**
   * Par spread in basis points recorded by the resulting fit.
   */
  after_bp: number;
  /**
   * Par spread in basis points before this action.
   */
  before_bp: number;
  /**
   * Signed difference in basis points, measured on the two admitted recipes.
   */
  delta_bp: number;
  /**
   * ID shared by the opening and rebuilt quote.
   */
  id: string;
  /**
   * Contractual CDS maturity after applying its quote rule.
   */
  pillar_date: DateWire;
  /**
   * Exact quote pillar in years on the hazard source clock.
   */
  pillar_time: number;
}
/**
 * Exact secondary-axis coordinates for a stored annual volatility grid.
 */
export interface VolSurfaceFilter {
  /**
   * Must match the surface, including for an empty selection.
   */
  axis: VolSurfaceAxis;
  /**
   * Absolute strikes in quoted underlying units or reference tenors in years.
   * Every value must be a distinct stored coordinate. An empty list selects none.
   */
  values: number[];
}
/**
 * Bind an annual decimal rate for one resolved interval to an existing
 * scalar forecast series. Endpoint factors use the source curve clock.
 * Only the output quote uses the requested day count and compounding.
 */
export interface RateBindingSpec {
  /**
   * Annual decimal quote convention.
   */
  compounding: Compounding;
  /**
   * Calendar or coupon context required by the elected output convention.
   */
  context?: DayCountContextState;
  /**
   * Convention for the positive output accrual fraction.
   */
  day_count: DayCount;
  /**
   * Resolved end of the accrual interval, strictly after start.
   */
  end: DateWire;
  /**
   * Exact scalar statement node to receive the rate.
   */
  node_id: Id;
  /**
   * Typed factor source and any contractual index association.
   */
  source: RateSource;
  /**
   * Resolved start of the accrual interval. No business-day adjustments are applied.
   */
  start: DateWire;
}
/**
 * Serializable snapshot of [`DayCountContext`] state for persistence and interchange.
 *
 * This struct captures the optional context parameters (calendar, frequency, business-day basis)
 * needed to reconstruct a [`DayCountContext`] at runtime using the built-in calendar lookup.
 * `Default` is the empty context (no calendar, frequency, basis, coupon
 * period or termination status), the snapshot of
 * [`DayCountContext::default`].
 */
export interface DayCountContextState {
  /**
   * Optional custom business-day divisor (defaults to 252 when `None`).
   */
  bus_basis?: number | null;
  /**
   * Optional calendar code (e.g. "target2").
   */
  calendar_id?: string | null;
  /**
   * Optional unadjusted regular ICMA reference period or ACT/365L enclosing
   * coupon `(start, end)`, serialized as two ISO dates.
   *
   * Required for exact ICMA accrual on round-trip. `None` selects the
   * frequency-only ICMA calculation path; ACT/365L requires these dates.
   *
   * @minItems 2
   * @maxItems 2
   */
  coupon_period?: [DateWire, DateWire] | null;
  /**
   * Whether the later accrual endpoint is the contractual termination
   * date; `None` (omitted or `null` on the wire) means unspecified, which
   * 30E/360 ISDA rejects.
   */
  end_is_termination_date?: boolean | null;
  /**
   * Optional coupon frequency, required for ACT/ACT ISMA.
   */
  frequency?: Tenor | null;
}
/**
 * A target specifying a hierarchy path with an optional tag filter.
 */
export interface HierarchyTarget {
  /**
   * Non-empty path through the hierarchy (e.g., `["Credit", "US", "IG"]`).
   *
   * @minItems 1
   */
  path: [string, ...string[]];
  /**
   * Optional tag filter applied to nodes in the subtree; an empty filter
   * canonicalizes to `None`.
   */
  tag_filter?: TagFilter | null;
}
/**
 * A filter combining multiple tag predicates (AND semantics).
 */
export interface TagFilter {
  /**
   * All predicates must match (AND semantics).
   */
  predicates: TagPredicate[];
}
/**
 * Complete policy for an advancing scenario roll.
 */
export interface TimeRollPolicy {
  /**
   * Measure optional inventory carry before any later shocks.
   */
  carry: boolean;
  /**
   * Treatment of newly released observations.
   */
  fixings: RollFixings;
  /**
   * Ordered horizon requotes. An empty list leaves conditioned intensities in place.
   */
  hazard_rolls: HazardRoll[];
  /**
   * Treatment of volatility expiry clocks.
   */
  volatility: RollVolatility;
}
/**
 * Elected horizon CDS refit and its dated survival-equivalence budget.
 */
export interface HazardRoll {
  /**
   * Exact discount dependency in the original and conditioned markets.
   */
  discount_curve_id: Id;
  /**
   * Last inclusive date to qualify, covering all surviving pillars and intended uses.
   */
  end_date: DateWire;
  /**
   * Exact original hazard curve with its immutable calibration recipe.
   */
  hazard_id: Id;
  /**
   * Maximum absolute difference of dimensionless cumulative hazards.
   */
  max_abs_error: number;
  /**
   * Maximum number of civil dates to check, including both endpoints.
   */
  max_days: number;
}
/**
 * Specification for a single adjustment (add-back or deduction).
 */
export interface Adjustment {
  /**
   * Optional cap on the adjustment amount
   */
  cap?: AdjustmentCap | null;
  /**
   * Category for grouping (optional)
   */
  category?: string | null;
  /**
   * Unique identifier for this adjustment
   */
  id: string;
  /**
   * Human-readable name (e.g., "Synergies", "Management Fees")
   */
  name: string;
  /**
   * How the adjustment value is calculated
   */
  value: AdjustmentValue;
}
/**
 * Shared aggregate cap across a group of adjustments.
 */
export interface AdjustmentBasketCap {
  /**
   * Aggregate limit on the summed magnitudes of member adjustments.
   */
  cap: AdjustmentCap;
  /**
   * Unique identifier for the shared basket.
   */
  id: string;
  /**
   * Human-readable label shown in the normalization bridge.
   */
  name: string;
  /**
   * Which adjustments share this basket's cap headroom.
   */
  selector: BasketSelector;
}
/**
 * Advance rate applied to one collateral class.
 *
 * `asset_class` is the wire name of the [`AssetType`](super::AssetType)
 * variant (`"first_lien_loan"`, `"new_auto_loan"`, ...) or `"*"` for every
 * class without a more specific entry; collateral with no matching entry is
 * ineligible.
 */
export interface AdvanceRate {
  /**
   * Collateral class the rate applies to (`AssetType` wire name or `"*"`).
   */
  asset_class: string;
  /**
   * Eligibility criteria the collateral must meet to count.
   */
  eligibility?: EligibilityRule;
  /**
   * Advance rate as a decimal share of eligible balance (`0.8` = 80%).
   */
  rate: number;
}
/**
 * Eligibility criteria for collateral under an advance rate.
 */
export interface EligibilityRule {
  /**
   * Defaulted collateral is ineligible (the default).
   */
  exclude_defaulted?: boolean;
  /**
   * Non-performing rows (an unresolved `liquidation` timeline) are
   * ineligible (the default); the re-performing share becomes eligible
   * once the timeline resolves.
   */
  exclude_non_performing?: boolean;
  /**
   * Delinquent balance more than this many days past due is ineligible
   * (delinquency buckets are 30 days each, so `60` keeps the 30- and
   * 60-day buckets and drops the rest). `None` keeps every delinquent
   * balance eligible.
   */
  max_days_past_due?: number | null;
  /**
   * Collateral maturing after this date is ineligible.
   */
  max_maturity?: DateWire | null;
}
/**
 * Available-funds cap (net-WAC cap) specification.
 */
export interface AfcSpec {
  /**
   * Ids of tranches whose interest coupon is capped at the collateral's
   * (net) weighted-average coupon.
   */
  capped_tranches: string[];
  /**
   * Net-WAC carryover: the interest the cap withholds from each capped
   * tranche accrues as a carryover balance (no interest on it) repaid from
   * excess interest through a `net_wac_carryover` tier ahead of the
   * incentive fee and the residual. Off by default: the capped-off coupon
   * is then simply never owed.
   */
  carryover?: boolean;
  /**
   * Senior fee load (annualized basis points) ranking ahead of the capped
   * interest — typically servicing plus trustee fees. Subtracted from the
   * gross collateral WAC to form the **net**-WAC cap. When `None` the cap is
   * the gross collateral WAC.
   */
  net_wac_fee_bp?: number | null;
}
/**
 * Agency CMO instrument.
 *
 * Represents a CMO deal backed by agency MBS collateral with multiple
 * tranches that receive cashflows according to waterfall rules.
 */
export interface AgencyCmo {
  /**
   * Agency program
   */
  agency: AgencyProgram;
  /**
   * Attributes for tagging and selection.
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Collateral pool (optional - for detailed cashflow projection)
   */
  collateral?: AgencyMbsPassthrough | null;
  /**
   * Weighted average age of the collateral loans, in whole months, at the
   * start of the deal's issue month. It places the generated pool on the
   * PSA ramp. Use `0` for loans that begin amortizing in the issue month.
   * Required when `collateral` is omitted, because a seasoned pool would
   * otherwise price as new. Ignored when `collateral` is supplied.
   */
  collateral_issue_loan_age_months?: number | null;
  /**
   * Collateral WAC (if no explicit collateral)
   */
  collateral_wac?: number | null;
  /**
   * Remaining collateral WAM in months (if no explicit collateral).
   */
  collateral_wam_months?: number | null;
  /**
   * Deal name (e.g., "FNR 2024-1")
   */
  deal_name: Id;
  /**
   * Discount curve identifier.
   */
  discount_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Issue date
   */
  issue_date: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Reference tranche ID for pricing (which tranche to value)
   */
  reference_tranche_id: string;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Waterfall configuration with tranches
   */
  waterfall: CmoWaterfall;
}
/**
 * User-defined tags and key-value metadata for instrument classification.
 *
 * Tags are a sorted set of labels. Metadata is a sorted string-to-string map.
 * Both fields are public so callers can insert, remove, and iterate entries
 * directly. [`Attributes::add_tag`] and [`Attributes::set_meta`] are the
 * in-place writers; [`Attributes::with_tag`] and [`Attributes::with_meta`]
 * return the bag for construction chains.
 *
 * [`Attributes::matches_selector`] accepts three forms:
 *
 * - `"*"` matches every attribute set
 * - `"tag:<name>"` matches when that tag is present
 * - `"meta:<key>=<value>"` matches an exact metadata entry
 *
 * Any other selector text returns `false`.
 */
export interface Attributes {
  /**
   * Structured metadata associated with the instrument.
   */
  meta?: {
    [k: string]: string;
  };
  /**
   * User-defined tags for categorization.
   */
  tags?: string[];
}
/**
 * Agency MBS passthrough instrument (pool or specified pool).
 *
 * Represents an agency mortgage-backed security where principal and interest
 * payments from the underlying mortgage pool are passed through to investors,
 * net of servicing and guarantee fees.
 *
 * # Cashflow Sign Convention
 *
 * All cashflows are from the holder's (investor's) perspective:
 * - Principal and interest received are positive
 * - The initial purchase price is handled at trade level
 *
 * # Payment Delay
 *
 * Agency MBS have standardized payment delays measured from the **start**
 * of the accrual period (first day of the month) to the payment date:
 * - FNMA / FHLMC (UMBS): ~55 days → payment on the 25th of M+1
 * - GNMA I: ~45 days → payment on the 15th of M+1
 * - GNMA II: ~50 days → payment on the 20th of M+1
 */
export interface AgencyMbsPassthrough {
  /**
   * Agency program (FNMA, FHLMC, GNMA).
   */
  agency: AgencyProgram;
  /**
   * Attributes for scenario selection and tagging.
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Net pass-through coupon paid to the investor, as an annual decimal
   * (`0.04` = 4%): `wac` less the servicing and guarantee fees.
   */
  coupon: number;
  /**
   * Current face amount (remaining principal balance).
   */
  current_face: Money;
  /**
   * Day count convention for accrual.
   */
  day_count: DayCount;
  /**
   * Discount curve identifier for pricing.
   */
  discount_curve_id: Id;
  /**
   * Annual agency guarantee fee (g-fee) in basis points (`25.0` = 0.25%).
   *
   * Defaults to `0.0` when omitted.
   */
  guarantee_fee_bp?: number;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Issue date of the pool.
   */
  issue_date: DateWire;
  /**
   * Weighted average loan age in whole months at the start of the issue
   * month. It places the pool on the PSA/CDR ramp: the issue month's accrual
   * reads PSA month `issue_loan_age_months + 1`, and each later accrual month
   * one more.
   *
   * Take it from the pool's disclosed loan age (WALA), less the calendar
   * months since the issue month. Use `0` for loans that begin amortizing in
   * the issue month. Required: without it a seasoned pool would price as new.
   */
  issue_loan_age_months: number;
  /**
   * End date of the latest accrual period whose delayed P&I payment has
   * settled and is already reflected in `current_face`.
   *
   * When omitted, pricing infers the latest paid period from the agency
   * payment-delay rule and `as_of`.
   */
  last_paid_accrual_end?: DateWire | null;
  /**
   * Legal maturity date.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Original face amount (initial principal balance).
   */
  original_face: Money;
  /**
   * Pool identifier (CUSIP or internal pool ID).
   */
  pool_id: Id;
  /**
   * Pool type label (generic or specified). Informational only: no
   * pricing, prepayment or metric calculation reads it.
   */
  pool_type?: PoolType;
  /**
   * Prepayment model specification.
   */
  prepayment_spec: PrepaymentModelSpec;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Annual servicing fee in basis points (`25.0` = 0.25%).
   *
   * Defaults to `0.0` when omitted.
   */
  servicing_fee_bp?: number;
  /**
   * Optional custom stated payment delay in days (overrides the agency
   * rule). A delay `D` pays on day `D − 30k` of the month `k = (D − 1)/30`
   * months after the accrual month, rolled Following on the `usny`
   * calendar (55 → 25th of the next month, 75 → 15th two months later).
   * Must be at least 1.
   */
  stated_delay_days?: number | null;
  /**
   * Weighted average coupon (gross rate on underlying mortgages).
   */
  wac: number;
  /**
   * Remaining weighted average maturity in months as of the valuation
   * date (current WAM, not the original term). Loan age for seasoning
   * ramps comes separately from `issue_loan_age_months` and `issue_date`.
   */
  wam_months: number;
}
/**
 * Instrument-owned pricing inputs that can materially change valuation.
 */
export interface InstrumentPricingOverrides {
  /**
   * Market-quoted values (prices, implied vol, spreads, upfront payments).
   */
  market_quotes?: MarketQuoteOverrides;
  /**
   * Model selection and tree pricing parameters.
   */
  model_config?: ModelConfig;
}
/**
 * Overrides for market-quoted values (prices, vols, spreads, upfront payments).
 *
 * # Price-driving fields
 *
 * The following fields, when set, override the model PV returned by
 * [`Instrument::base_value`](crate::instruments::Instrument::base_value)
 * for bonds. At most one may be set at a time — [`Self::validate`] enforces this.
 * Precedence (applied top-to-bottom inside `Bond::base_value`):
 *
 * 1. `quoted_dirty_price_currency` — currency units (bond native currency)
 * 2. `quoted_clean_price_pct` — percentage of par
 * 3. `quoted_ytm` — decimal YTM (e.g. `0.055` = 5.5%)
 * 4. `quoted_ytw` — decimal yield-to-worst
 * 5. `quoted_z_spread` — decimal Z-spread
 * 6. `quoted_oas` — decimal OAS
 * 7. `quoted_discount_margin` — decimal DM (FRNs)
 * 8. `quoted_i_spread` — decimal I-spread
 * 9. `quoted_asw_market` — decimal ASW (market convention)
 * 10. `quoted_japanese_simple_yield` — decimal Tokyo simple yield (単利)
 */
export interface MarketQuoteOverrides {
  /**
   * CreditDefaultSwap clean par-spread quote in basis points.
   *
   * Used only by CreditDefaultSwap risk replay, where it replaces the
   * matching contractual hazard-curve pillar. It does not drive PV, and no
   * other instrument (CdsIndex included) reads it.
   */
  cds_quote_bp?: number | null;
  /**
   * Implied volatility (overrides vol surface). When set on surface-driven
   * pricers, it is used as a flat σ across tenor and strike. Options on
   * futures read it as their only volatility input: decimal lognormal for
   * Black-76, futures-price points per √year for the normal model.
   */
  implied_volatility?: number | null;
  /**
   * Quoted asset-swap spread (market convention) in decimal.
   */
  quoted_asw_market?: number | null;
  /**
   * Quoted clean price in percent of par (e.g., `99.5` = 99.5% of par).
   *
   * Inflation-linked bonds quote this per 100 of real (unindexed) face.
   */
  quoted_clean_price_pct?: number | null;
  /**
   * Quoted dirty price in the bond's currency units.
   */
  quoted_dirty_price_currency?: number | null;
  /**
   * Quoted discount margin (for FRNs) in decimal.
   */
  quoted_discount_margin?: number | null;
  /**
   * Quoted I-spread in decimal.
   */
  quoted_i_spread?: number | null;
  /**
   * Quoted Japanese simple yield (単利) in decimal.
   *
   * Seeds a JGB from the Tokyo quoted yield without touching Street
   * [`Self::quoted_ytm`].
   */
  quoted_japanese_simple_yield?: number | null;
  /**
   * Quoted OAS (option-adjusted spread) in decimal: the whole spread over the
   * risk-free curve after the instrument's options. A credit curve adds nothing
   * to it. It has the instrument's `quote_compounding`, unless
   * `model_config.oas_quote_compounding` is set.
   */
  quoted_oas?: number | null;
  /**
   * Observed option premium: the total trade PV in the instrument currency
   * (notional, contract multiplier and position included).
   *
   * This is the target every `ImpliedVol` calculator inverts; it does not
   * drive PV and is not one of the mutually exclusive price-driving fields.
   */
  quoted_premium?: number | null;
  /**
   * Quoted yield-to-maturity in decimal (e.g., `0.055` = 5.5%).
   */
  quoted_ytm?: number | null;
  /**
   * Quoted yield-to-worst in decimal.
   */
  quoted_ytw?: number | null;
  /**
   * Quoted Z-spread in decimal (e.g., `0.0125` = 125bp).
   */
  quoted_z_spread?: number | null;
}
/**
 * Model selection and tree pricing parameters.
 */
export interface ModelConfig {
  /**
   * Select geometric control for a GBM arithmetic Asian by supplying 2 through
   * 10 million independent pilot groups. Requires an explicit held-out
   * `mc_paths` budget. Omission selects plain Monte Carlo.
   */
  asian_control_pilot_groups?: number | null;
  /**
   * Optional forward curve identifier for asset-swap spread metrics.
   *
   * When set, ASW par/market metrics project the floating receiver leg from
   * this forward curve instead of using a discount-curve par-rate proxy.
   */
  asw_forward_curve_id?: Id | null;
  /**
   * Contractual floating index used for asset-swap accruals and historical resets.
   */
  asw_index_id?: Id | null;
  /**
   * Black-Derman-Toy lognormal short-rate volatility (σ), as an annual
   * decimal proportion of the short rate (`0.20` = 20%).
   */
  bdt_sigma?: number | null;
  /**
   * Black-Karasinski mean-reversion speed (κ) of the log short rate, in
   * annualised units (`0.03` = 3% per year).
   */
  bk_mean_reversion?: number | null;
  /**
   * Black-Karasinski lognormal short-rate volatility (σ), as an annual
   * decimal proportion of the short rate (`0.20` = 20%).
   */
  bk_sigma?: number | null;
  /**
   * Exercise friction cost for issuer/borrower calls, expressed as **cents per 100 of par**.
   *
   * This models the real-world costs of refinancing / reissue (fees, OID, documentation),
   * by requiring the issuer/borrower to see sufficient economic benefit before exercising.
   *
   * ## Convention
   * - `0.0` (or `None`) means frictionless optimal exercise (pure model)
   * - `50.0` means **$0.50 per $100** of outstanding principal (0.50 points)
   * - `200.0` means **$2.00 per $100** of outstanding principal (2.00 points)
   *
   * The friction affects the **exercise decision threshold**, but redemption still occurs
   * at the contractual call price.
   *
   * On a term loan this selects the price-friction call rule. Set
   * [`Self::call_rate`] instead to select the call-rate rule; setting both is
   * an error.
   */
  call_friction_cents?: number | null;
  /**
   * Call-rate rule for borrower calls on a term loan priced on a tree.
   *
   * Selects how the borrower uses the loan's call schedule:
   * - unset, with `call_friction_cents` unset or zero: an optimal call as soon
   *   as the loan is worth more than its call price;
   * - `call_friction_cents` set: a call once the loan is worth that much more
   *   than its call price;
   * - `call_rate` set: a yearly call rate that moves smoothly with the loan's
   *   value, so price has no jump at a cutoff.
   *
   * It has no effect on a loan without a call schedule. Bonds reject it.
   */
  call_rate?: CallRateModel | null;
  /**
   * Optional government discount curve identifier for the bond `g_spread` metric.
   *
   * The metric subtracts this curve's par yield from the bond's yield. It
   * enters no price, and `g_spread` is an error when it is unset.
   */
  government_curve_id?: Id | null;
  /**
   * Mean-reversion speed of the hazard factor (κ_λ) on the rates-credit
   * lattice, annualised.
   *
   * `None` and `0.0` both mean no reversion. The centered binary law
   * requires interior branch weights and checks correlation at every row.
   */
  hazard_mean_reversion?: number | null;
  /**
   * Credit hazard-rate volatility for the two-factor rates-credit callable
   * lattice (σ_λ), annualised, in **absolute** decimal hazard-rate points
   * per √year.
   *
   * This is an additive-normal hazard volatility on the same scale as the
   * hazard rate itself: `0.02` means the instantaneous hazard diffuses by
   * about 2 percentage points of hazard per √year. It is **not** a relative
   * or lognormal credit-spread volatility — inserting a CDS-option quote
   * such as `0.35` here would be roughly an order of magnitude too large.
   * Convert a fractional spread vol first (see
   * [`models::credit::market_anchored`](finstack_quant_models::credit::market_anchored)):
   * `σ_λ = σ_fractional · λ_ref`.
   *
   * `None` and `0.0` are equivalent and both mean a **deterministic** credit
   * factor: the lattice still reprices the survival curve exactly, it just
   * carries no hazard diffusion. Requires `credit_curve_id` on the
   * instrument; setting it without one is a validation error rather than a
   * silent no-op.
   */
  hazard_sigma?: number | null;
  /**
   * Hull-White 1F mean-reversion speed override (κ), in annualised units.
   *
   * Companion to [`Self::hw1f_sigma`] or, on supported paths,
   * [`Self::hw1f_sigma_schedule`]. Omit both model inputs to use a
   * complete pre-fitted market model. Typical values range from 0.01 to 0.10.
   */
  hw1f_mean_reversion?: number | null;
  /**
   * Hull-White 1F short-rate absolute volatility override (σ), in annual decimal units.
   *
   * This is the **short-rate** σ used directly in the HW1F stochastic differential
   * equation `dr = [θ(t) − κr] dt + σ dW`. It is **not** an option implied
   * volatility (Black/Normal) and must not be confused with `implied_volatility`.
   *
   * Typical values: 0.005–0.015 (50–150 bp/year annualised short-rate vol).
   * A value of 0.20 (a typical lognormal swaption vol) would be approximately
   * 13–40× too large and would produce a wildly mis-priced HW tree.
   *
   * Supply this override with [`Self::hw1f_mean_reversion`]. Pricing
   * requires a complete finite pair or a complete pre-fitted market
   * model. Explicit cap and floor inputs admit zero volatility and
   * zero mean reversion. A scalar cap or floor override conflicts with
   * a fitted volatility schedule for the same discount curve, projection
   * curve and index. Other models require positive parameters
   * except for the deterministic bond cases below.
   *
   * This is the only short-rate volatility input of both bond lattices:
   * the rates-only Hull-White tree (callable bond without
   * `credit_curve_id`) and the **rates-credit** callable path. Neither
   * reads `implied_volatility`, which is an option quote; the rates-credit
   * path rejects it outright. On both bond lattices an explicit `0.0`
   * selects deterministic rates (the rates-only tree still requires a
   * positive `hw1f_mean_reversion`); it is the only rates-only setting
   * that prices floating coupons. The rates-credit model
   * checks stochastic support and variance retention on the actual grid.
   */
  hw1f_sigma?: number | null;
  /**
   * Optional piecewise-constant Hull-White short-rate volatility schedule.
   *
   * The schedule is right-continuous and starts at time zero. Each knot
   * sets the absolute annual short-rate volatility until the next knot.
   * For caps and floors, supply it with [`Self::hw1f_mean_reversion`]
   * and omit [`Self::hw1f_sigma`]. Times are ACT/365F years from valuation.
   */
  hw1f_sigma_schedule?: PiecewiseConstantCurve | null;
  /**
   * Additional independent base streams for fitting a callable HW1F issuer policy. Defaults to the pricing group count.
   */
  hw1f_training_groups?: number | null;
  /**
   * Pre-calibrated flat LMM forward-rate volatility loading scale.
   *
   * This is the positive annualized decimal scale applied to the Bermudan
   * LMM loading shape. Obtain it from the top-level calibration helper;
   * pricing never reads or fits a volatility surface.
   */
  lmm_base_vol?: number | null;
  /**
   * Optional antithetic-variates override for Monte Carlo pricing.
   *
   * `None` keeps the selected pricer's default. Structured equity pricers
   * default to `true`; set `Some(false)` only for controlled diagnostics.
   */
  mc_antithetic?: boolean | null;
  /**
   * Optional independent-estimator count for Monte Carlo pricers.
   *
   * When set, overrides the selected pricer's default simulation size.
   * Antithetic sampling evaluates two factor paths per independent estimator.
   * The rates-credit bond engine defaults to 20,000 estimators per training
   * and pricing stage; other pricers retain their own defaults. Intended for
   * tests, benchmarks, and controlled revaluation, not as a market quote.
   */
  mc_paths?: number | null;
  /**
   * Optional Monte Carlo seed label.
   *
   * Monte Carlo pricers derive their RNG seed as
   * `derive_seed(instrument_id, label)`, so the same label always replays
   * the same random streams for the same instrument. `None` seeds with the
   * pricer's base label. Finite-difference Greeks set a fixed label on the
   * repriced clone so base and bumped legs share common random numbers.
   */
  mc_seed_scenario?: string | null;
  /**
   * Optional absolute target for the Monte Carlo confidence-interval
   * half-width in instrument currency.
   *
   * The Heston, piecewise GBM and rates-credit bond engines consume
   * their full budgets. They reject the completed estimate if its
   * 95% confidence interval exceeds this positive finite half-width.
   */
  mc_target_ci_half_width?: number | null;
  /**
   * Compounding of the OAS, when it differs from the instrument's other
   * spread quotes. Unset, the OAS uses the instrument's `quote_compounding`;
   * agency MBS and structured-credit tranches, which state none, use semiannual.
   *
   * The OAS is added to the risk-free rate on its compounding: a semiannual
   * (`{"periodic": 2}`) OAS discounts at `1 + (z + oas) / 2` per half
   * year. Must be `"continuous"` or periodic. The Bloomberg OAS screen shows
   * a semiannual curve for a euro bond too, whose Z-spread is annual, so set
   * this to `{"periodic": 2}` to compare such a bond with it.
   */
  oas_quote_compounding?: Compounding | null;
  /**
   * Instantaneous correlation between the short-rate and hazard-rate
   * shocks on the rates-credit lattice, in `[-1, 1]`.
   *
   * Supply an explicit value for two positive volatilities, including
   * zero for independence. Omit when either factor is deterministic.
   * Requires `credit_curve_id`.
   *
   * Feasibility depends on the mean-reversion settings — see
   * [`Self::hazard_mean_reversion`].
   */
  rate_credit_correlation?: number | null;
  /**
   * Required absolute premium and relative time-value tolerances on the rough Heston Fourier route.
   */
  rough_heston_fourier?: RoughHestonControls | null;
  /**
   * Maximum total kernel-cell visits plus state updates, including both
   * antithetic legs. Required on live rough equity Monte Carlo routes.
   */
  rough_history_budget?: number | null;
  /**
   * Positive count of uniform base intervals for live rough equity Monte Carlo.
   * Rough Bergomi adds interior strip ends before checking the history budget.
   */
  rough_steps?: number | null;
  /**
   * Explicitly select parallel (true) or serial (false) execution for live
   * rough equity Monte Carlo. Either choice uses the same estimator streams.
   */
  rough_use_parallel?: boolean | null;
  /**
   * Pool-granularity policy for structured-credit copula default models.
   *
   * Required for copula defaults. `PerName` realizes finite-pool indicators
   * and `ConditionalFraction` applies each name's conditional probability.
   * Ignored for other default models.
   */
  structured_credit_pool_granularity?: PoolGranularity | null;
  /**
   * Optional discount curve identifier for tree-based option/OAS models.
   *
   * Some vendor OAS screens use a model curve distinct from the bond's pricing
   * or spread curve. When set, tree pricers calibrate to this curve while
   * non-tree spread metrics continue to use the instrument's discount curve.
   */
  tree_discount_curve_id?: Id | null;
  /**
   * Short-rate lattice for the rates-only bond tree (`hull_white`,
   * `black_derman_toy` or `black_karasinski`). `None` selects Hull-White.
   */
  tree_model?: ShortRateTreeModel | null;
  /**
   * Maximum node evaluations per dated equity, commodity or convertible tree. The owner default is 10,000,000.
   */
  tree_node_budget?: number | null;
  /**
   * Tree step count; dated equity, commodity and convertible lattices treat this as the minimum target for exact event alignment.
   */
  tree_steps?: number | null;
  /**
   * Volatility surface extrapolation policy when `implied_volatility` is not set.
   */
  vol_surface_extrapolation?: VolSurfaceExtrapolation;
}
/**
 * How often borrowers call a term loan, as a yearly rate that depends on the
 * loan's value and its time to maturity.
 *
 * The borrower does not call at a fixed cutoff. With `x` the loan's value if
 * held less its call price, in points per 100 of outstanding principal, and
 * `tau` the years to maturity, loans are called at a yearly rate that
 *
 * - equals `base_rate` at the call price;
 * - halves for every `discount_halving_points * tau` points of discount, so a
 *   distressed loan is rarely repaid at par;
 * - gains `(x / premium_scale_points)^2` above the call price, so a loan worth
 *   well above it is almost certain to be refinanced;
 * - rises inside the last two years, so that `maturity_refinanced_share` of the
 *   loans at the call price are refinanced between two years and one year
 *   before maturity, on top of `base_rate`.
 *
 * The four inputs describe the market rather than one borrower, so the same
 * set serves premium, par and distressed loans. All four are required and none
 * has a default. The lender receives the contractual call price. Yearly rates
 * run on actual days over 365. Where calls are allowed only on coupon dates,
 * each date covers the time up to the next one.
 */
export interface CallRateModel {
  /**
   * Share of loans called in a year when the loan is worth its call price,
   * as a decimal in `[0, 1)`: `0.22` means 22% a year. Raise it when
   * acquisition and refinancing activity is high.
   */
  base_rate: number;
  /**
   * Discount to the call price that halves the call rate, in points per 100
   * of outstanding principal **for each year to maturity**. Must be positive.
   */
  discount_halving_points: number;
  /**
   * Share of loans worth their call price that are refinanced between two
   * years and one year before maturity, beyond `base_rate`, as a decimal in
   * `[0, 1)`. The same yearly rate continues to maturity.
   */
  maturity_refinanced_share: number;
  /**
   * Premium over the call price, in points per 100 of outstanding principal,
   * that adds a continuously compounded call rate of 100% a year. Twice the
   * premium adds four times the rate. Must be positive; smaller values move
   * the rule towards an optimal call.
   */
  premium_scale_points: number;
}
/**
 * A finite, right-continuous piecewise-constant curve.
 */
export interface PiecewiseConstantCurve {
  /**
   * @minItems 1
   */
  times: [number, ...number[]];
  /**
   * @minItems 1
   */
  values: [number, ...number[]];
}
/**
 * Explicit error controls for a discounted rough Heston premium.
 */
export interface RoughHestonControls {
  /**
   * Positive absolute tolerance in discounted premium per unit.
   */
  price_abs_tol: number;
  /**
   * Relative tolerance strictly between zero and one, applied to time value.
   */
  price_rel_tol: number;
}
/**
 * Metric-time overrides derived from an instrument's pricing metadata.
 */
export interface MetricPricingOverrides {
  /**
   * Basis used for bond duration, convexity, and DV01-style risk metrics.
   */
  bond_risk_basis?: BondRiskBasis | null;
  /**
   * Breakeven configuration: which parameter to solve for and solve mode.
   */
  breakeven_config?: BreakevenConfig | null;
  /**
   * Bump sizes for finite-difference sensitivities.
   */
  bump_config?: BumpConfig;
  /**
   * Day basis for the per-day analytic option theta (`calendar_365` or
   * `trading_252`). `None` uses calendar-day theta (annual theta / 365).
   */
  theta_day_basis?: ThetaDayBasis | null;
  /**
   * Theta / carry horizon over which time decay is measured (for example
   * 1D, 1W, 1M, 3M; wire form `{"count": 1, "unit": "weeks"}`). Day and
   * week tenors roll a fixed number of days, month and year tenors roll
   * calendar months (EOM-aware). `None` uses one day.
   */
  theta_period?: Tenor | null;
  /**
   * Historical VaR / Expected Shortfall configuration override.
   */
  var_config?: VarConfig | null;
}
/**
 * Configuration for the breakeven calculator.
 */
export interface BreakevenConfig {
  /**
   * Solve mode.
   */
  mode: BreakevenMode;
  /**
   * Which valuation parameter to solve for.
   */
  target: BreakevenTarget;
}
/**
 * Bump sizes for finite-difference sensitivity calculations.
 */
export interface BumpConfig {
  /**
   * Enable adaptive bump sizes based on volatility and moneyness.
   *
   * When true, bump sizes are scaled based on:
   * - Volatility level (higher vol → larger bumps)
   * - Time to expiry (longer dated → larger bumps)
   * - Moneyness (deep ITM/OTM → smaller bumps)
   *
   * Default: false (use fixed bump sizes)
   */
  adaptive_bumps?: boolean;
  /**
   * Custom credit spread bump size override (in basis points, e.g., 1.0 for 1bp).
   *
   * Used by CS01 calculations that bump par spreads / hazard calibration quotes.
   */
  credit_spread_bump_bp?: number | null;
  /**
   * Parallel rate bump in basis points (1.0 = 1bp).
   *
   * Sizes DV01, rho, foreign rho and forward PV01. Results stay reported per
   * 1bp: `(pv_bumped - pv) / rate_bump_bp`. `None` uses the
   * `valuations.sensitivities.v1` value (default 1bp).
   */
  rate_bump_bp?: number | null;
  /**
   * Spot bump as a decimal fraction of spot (0.01 = 1%).
   *
   * Sizes every finite-difference spot greek (delta, gamma, vanna, charm,
   * speed, color, FX delta). When set it also replaces the adaptive spot
   * bump. `None` uses the `valuations.sensitivities.v1` value (default 1%).
   */
  spot_bump_decimal?: number | null;
  /**
   * Absolute volatility bump in decimal volatility (0.01 = 1 vol point).
   *
   * Sizes every finite-difference volatility greek (vega, vanna, volga, FX
   * vega). `None` uses the `valuations.sensitivities.v1` value (default
   * 1 vol point). Results stay reported per 1 vol point.
   */
  vol_bump_decimal?: number | null;
  /**
   * Yield bump in basis points (1.0 = 1bp) for numerical yield duration and
   * convexity: InflationLinkedBond `RealDuration` and structured-credit
   * `DurationMod`/`Convexity`.
   *
   * `None` keeps each metric's default shock (1bp for duration, 10bp for
   * structured-credit convexity).
   */
  ytm_bump_bp?: number | null;
}
/**
 * Configuration for VaR calculation.
 *
 * Controls statistical properties such as confidence level and pricing method.
 * The historical window/observation count is derived from
 * [`crate::metrics::risk::MarketHistory`].
 */
export interface VarConfig {
  /**
   * Confidence level strictly in `(0.5, 1)` (e.g., 0.95 for 95% VaR, 0.99 for 99% VaR)
   */
  confidence_level?: TailConfidenceF64Wire;
  /**
   * VaR calculation method
   */
  method?: VarMethod;
  /**
   * Optional reporting currency for portfolio aggregation.
   *
   * When omitted, same-currency portfolios use their natural currency.
   * Mixed-currency portfolios must set this explicitly.
   */
  reporting_currency?: Currency | null;
}
/**
 * Scenario-only valuation adjustments.
 */
export interface ScenarioPricingOverrides {
  /**
   * Scenario price shock as a decimal fraction (`-0.05` = a -5% price
   * shock).
   *
   * When set, valuation helpers apply it as a multiplier:
   * `price * (1 + scenario_price_shock_decimal)`.
   */
  scenario_price_shock_decimal?: number | null;
  /**
   * Scenario spread shock in basis points (e.g., `150.0` for +150 bp widening).
   *
   * Applied as an additional flat Z-spread during valuation by pricers that
   * support spread-based revaluation. Currently consumed by `Bond::base_value`
   * for bonds without embedded options, without an assigned credit curve, and
   * without a price-pinning quote override other than `quoted_z_spread`
   * (where the shock is additive on the quoted spread). See
   * [`Instrument::scenario_spread_shock_supported`](crate::instruments::Instrument::scenario_spread_shock_supported).
   *
   * Setting this on an unsupported configuration produces a validation error
   * at pricing time rather than a silent no-op. For hazard-priced (credit
   * curve) bonds, shock the hazard curve instead (e.g. a par-CDS curve bump).
   */
  scenario_spread_shock_bp?: number | null;
}
/**
 * CMO waterfall configuration.
 */
export interface CmoWaterfall {
  /**
   * Whether to use pro-rata allocation within same priority
   */
  pro_rata_same_priority: boolean;
  /**
   * Tranches in the deal (ordered by priority for sequential)
   */
  tranches: CmoTranche[];
}
/**
 * CMO tranche definition.
 */
export interface CmoTranche {
  /**
   * Coupon rate (0.0 for PO)
   */
  coupon: number;
  /**
   * Current face amount
   */
  current_face: Money;
  /**
   * Tranche identifier (e.g., "A", "B", "IO")
   */
  id: string;
  /**
   * Original face amount
   */
  original_face: Money;
  /**
   * Original dated PAC principal targets and collar; required only for PAC tranches.
   */
  pac_schedule?: PacSchedule | null;
  /**
   * Payment priority (1 = highest for sequential)
   */
  priority: number;
  /**
   * Tranche type
   */
  tranche_type: CmoTrancheType;
}
/**
 * Original contractual PAC schedule. Pricing never regenerates these targets.
 */
export interface PacSchedule {
  /**
   * PAC collar
   */
  collar: PacCollar;
  /**
   * Strictly increasing dated principal targets fixed at construction.
   */
  payments: PacPayment[];
}
/**
 * PAC collar boundaries.
 */
export interface PacCollar {
  /**
   * Lower collar speed as a multiple of the standard PSA curve (`1.0` =
   * 100% PSA).
   */
  lower_speed_multiplier: number;
  /**
   * Upper collar speed as a multiple of the standard PSA curve (`3.0` =
   * 300% PSA).
   */
  upper_speed_multiplier: number;
}
/**
 * Dated contractual PAC principal target, in the tranche currency's major units.
 */
export interface PacPayment {
  /**
   * Contractual payment date, including the collateral's payment delay.
   */
  date: DateWire;
  /**
   * Planned principal payment, finite and nonnegative.
   */
  principal: number;
}
/**
 * TBA (To-Be-Announced) forward trade.
 *
 * Represents a forward contract to buy or sell agency MBS at a specified
 * price for a future settlement date. The specific pools delivered are
 * not known at trade time.
 *
 * # Good Delivery Standards
 *
 * TBA trades must meet SIFMA good delivery guidelines:
 * - Pool must be from the specified agency program
 * - Pool coupon must match the TBA coupon
 * - Pool term must match the TBA term
 * - Variance rules for face amount (±0.01% of trade amount)
 *
 * # Pricing
 *
 * TBA value is calculated as the difference between the forward value
 * of assumed pool characteristics and the trade price, discounted to
 * the valuation date.
 */
export interface AgencyTba {
  /**
   * Agency program (FNMA, FHLMC, GNMA).
   */
  agency: AgencyProgram;
  /**
   * Optional assumed pool for valuation.
   * Its current and original faces are scaled together to the trade's
   * purchased current face. If absent, generic pool characteristics apply.
   */
  assumed_pool?: AgencyMbsPassthrough | null;
  /**
   * Attributes for tagging and selection.
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Pass-through coupon rate (e.g., 0.04 for 4%).
   */
  coupon: number;
  /**
   * Discount curve identifier.
   */
  discount_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Current face amount purchased at settlement, in the trade currency.
   */
  notional: Money;
  /**
   * Current/original face ratio in `(0, 1]` for the assumed delivered pool.
   * Defaults to 1.0 for a generic pool. Original face is `notional / factor`;
   * the purchased current face remains `notional`. When an explicit pool is
   * supplied, its factor is used and any specified factor must agree.
   */
  pool_factor?: number | null;
  /**
   * Prepayment model of the generic assumed pool.
   *
   * Applies only when `assumed_pool` is absent (an explicit pool carries its
   * own model); `None` uses the embedded generic PSA assumption. Setting it
   * together with `assumed_pool` is rejected.
   */
  prepayment_spec?: PrepaymentModelSpec | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * SIFMA settlement class of the deliverable pools (A/B/C/D).
   *
   * Required: it is never inferred from agency or term, because those
   * labels do not establish security eligibility for a class.
   */
  settlement_class: SifmaSettlementClass;
  /**
   * Explicit settlement date override.
   *
   * When set, bypasses the SIFMA calendar lookup for
   * `settlement_year`/`settlement_month` in
   * [`AgencyTba::effective_settlement_date`]. Dollar rolls use this to keep leg
   * pricing consistent with explicit roll settlement dates.
   */
  settlement_date?: DateWire | null;
  /**
   * Settlement month (1-12).
   */
  settlement_month: number;
  /**
   * Settlement year.
   */
  settlement_year: number;
  /**
   * Original loan term.
   */
  term: TbaTerm;
  /**
   * Trade date.
   */
  trade_date?: DateWire | null;
  /**
   * Trade price (percentage of par, e.g., 98.5).
   */
  trade_price: number;
}
/**
 * Report describing what happened during [`crate::ScenarioEngine::apply`].
 */
export interface ApplicationReport {
  /**
   * Active actions in phase order. Configured bindings are listed separately.
   */
  actions: ActionReport[];
  /**
   * Size of every market and instrument shock applied, in application
   * order. Includes intermediate moves, offsetting moves and delivered
   * identities. [`changes`](Self::changes) describes final invalidation.
   *
   * Statement actions and the time roll have separate evidence. Empty
   * when no market or instrument shock was emitted.
   */
  applied_shocks?: AppliedShock[];
  /**
   * Active actions that changed at least one native input.
   */
  changed_actions: number;
  /**
   * Individual represented changes, including changes later reversed.
   */
  changed_effects: number;
  /**
   * Authoritative metadata describing the state changed by applied effects.
   */
  changes: ScenarioChangeManifest;
  /**
   * Number of direct (non-hierarchy) operations produced after hierarchy
   * expansion and resolution-mode deduplication. Deduplication can make
   * this smaller than `user_operations`. Because
   * `operations_applied` counts effects rather than operations, the two
   * counters are not directly comparable.
   */
  expanded_operations: number;
  /**
   * Ordered compatible candidates, including suppressed matches. Empty for
   * scenarios without hierarchy selectors.
   */
  hierarchy_selections: HierarchySelection[];
  /**
   * Audit stamp describing the numeric mode, rounding context, and FX
   * policy under which the scenario was applied.
   */
  meta?: ResultsMeta | null;
  /**
   * Number of effects successfully applied to the execution context.
   *
   * One user-level operation can produce zero, one, or many effects after
   * hierarchy expansion and target resolution. Inspect the ordered
   * actions for unchanged targets and hierarchy suppression. A missing
   * mandatory target aborts execution.
   */
  operations_applied: number;
  /**
   * Exact resulting scenario identifier, including for retargeted and composed blocks.
   */
  scenario_id: string;
  /**
   * Ordered stored-input effects and checked evaluation for an active statement phase.
   */
  statements?: StatementReport | null;
  /**
   * Validated source documents, components and bindings in authored operation order.
   * Empty for a scenario without built-in template provenance. Confirming
   * instrument attributes such as SVB sector membership requires the
   * execution inventory in addition to this standalone report.
   */
  template_lineage: TemplateLineage[];
  /**
   * Roll-forward report from the Phase 0 `TimeRollForward` operation,
   * when the scenario contained one. Carries the per-instrument carry
   * decomposition and the new valuation date; instruments whose valuation
   * failed during the roll are also surfaced as
   * [`Warning::TimeRollInstrumentFailed`] entries in `warnings`.
   */
  time_roll?: RollForwardReport | null;
  /**
   * Admitted active identities, including intentional empty selections.
   */
  unchanged_actions: number;
  /**
   * Number of user-provided `OperationSpec` entries in the scenario
   * (before hierarchy expansion and deduplication).
   */
  user_operations: number;
  /**
   * Structured warnings generated during application (non-fatal).
   */
  warnings: Warning[];
}
/**
 * One shock the engine applied, in application order.
 *
 * [`ScenarioChangeManifest`] says *which* targets changed (deduplicated, for
 * cache invalidation); this says *by how much*. A target shocked by several
 * effects has one entry per effect.
 */
export interface AppliedShock {
  /**
   * Market target or instruments the shock was applied to.
   */
  applies_to: AppliedShockTarget;
  /**
   * Stored level before and after the shock.
   *
   * Present only for scalar price targets
   * ([`ScenarioMarketTarget::EquityPrice`]), where both levels are read
   * from the market context around the mutation. Absent for FX, curves,
   * surfaces and instruments.
   */
  level_change?: LevelChange | null;
  /**
   * Size, unit and shape of the shock.
   */
  shock: ShockMagnitude;
}
/**
 * Observed parameter transition at one selected inventory occurrence.
 */
export interface InstrumentOverrideEffect {
  /**
   * Override immediately after this action, absent for an unset slot.
   */
  after?: number | null;
  /**
   * Override immediately before this action, absent for an unset slot.
   */
  before?: number | null;
  /**
   * Ordered leg identifiers from the root to the selected node, empty at the root.
   */
  leg_path: string[];
  /**
   * Parameter and unit of both observed values.
   */
  parameter: InstrumentParameter;
  /**
   * Exact identifier at the inventory position.
   */
  root_id: string;
  /**
   * Zero-based position of the top-level holding.
   */
  root_index: number;
}
/**
 * Level of a scalar market value immediately before and after a shock.
 */
export interface LevelChange {
  /**
   * Stored level after the shock, in the same units.
   */
  after: number;
  /**
   * Stored level before the shock, in the scalar's own units (the amount
   * for a monetary price).
   */
  before: number;
}
/**
 * One deal or tranche occurrence reached by a collateral model replacement.
 */
export interface CollateralChange {
  /**
   * Selected models on the validated replacement.
   */
  after: CollateralModels;
  /**
   * Selected models immediately before replacement.
   */
  before: CollateralModels;
  /**
   * Identifier of the deal whose collateral models were selected.
   */
  deal_id: string;
  /**
   * Identifier of the top-level deal or tranche.
   */
  root_id: string;
  /**
   * Zero-based position in the inventory.
   */
  root_index: number;
}
/**
 * Selected collateral model specifications on one deal. A missing model
 * was outside the scope of the operation and remains unchanged.
 */
export interface CollateralModels {
  /**
   * Default model, including any annual CDR assumption.
   */
  default?: DefaultModelSpec | null;
  /**
   * Prepayment model, including any annual CPR assumption.
   */
  prepayment?: PrepaymentModelSpec | null;
  /**
   * Recovery rate and timing model.
   */
  recovery?: RecoveryModelSpec | null;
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
   * Generated reverse directions in key order. Empty for ordinary quote feeds.
   */
  generated?: GeneratedFxQuote[];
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
 * Generated reverse direction materialized to preserve ordered shocked-rate bits.
 * Such a quote answers a lookup but is not an independently supplied cross.
 */
export interface GeneratedFxQuote {
  /**
   * Currency of one unit being converted.
   */
  from: Currency;
  /**
   * Whether this key belongs to the frozen provider or the matrix itself.
   */
  provider: boolean;
  /**
   * Exact pinned date and purpose, absent for a global quote.
   *
   * @minItems 2
   * @maxItems 2
   */
  scope?: [DateWire, FxConversionPolicy] | null;
  /**
   * Currency in which that unit is priced.
   */
  to: Currency;
}
/**
 * Comparison for a single affected direct cross at the FX reference scope.
 */
export interface FxCrossComparison {
  /**
   * Winning supplied or explicitly shocked direct quote.
   */
  direct: number;
  /**
   * Currency of one unit converted.
   */
  from: Currency;
  /**
   * Checked pivot-leg comparison or its unavailable outcome.
   */
  outcome: FxCrossOutcome;
  /**
   * Currency in which that unit is priced.
   */
  to: Currency;
}
/**
 * One requested curve-node shock, as written on the operation.
 */
export interface ShockNode {
  /**
   * Tenor label of the node as supplied on the operation (for example `"5Y"`).
   */
  tenor: string;
  /**
   * Shock size requested at that tenor, in the enclosing
   * [`ShockMagnitude::Nodes`] unit.
   */
  value: number;
}
/**
 * One selected stored annual volatility, including quotes that did not move.
 */
export interface VolCellChange {
  /**
   * Native annual sigma read from the admitted replacement.
   */
  after: number;
  /**
   * Native annual sigma immediately before the shock.
   */
  before: number;
  /**
   * Stored expiry in source years.
   */
  expiry_years: number;
  /**
   * Absolute strike or reference tenor in years, as specified by the source.
   */
  secondary_value: number;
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
 * One selected native base-correlation knot, in selection order.
 */
export interface DetachmentChange {
  /**
   * Decimal base correlation in the admitted candidate.
   */
  after: number;
  /**
   * Decimal base correlation immediately before this action.
   */
  before: number;
  /**
   * Percent of original pool notional, so 700 bp is 7.0.
   */
  detachment_pct: number;
}
/**
 * Authoritative change manifest produced while applying a scenario.
 *
 * Readers use the manifest to invalidate only the market factors and
 * instruments that actually changed, while `all_dirty` provides a
 * conservative escape hatch for changes that cannot be represented precisely.
 */
export interface ScenarioChangeManifest {
  /**
   * Whether callers must conservatively treat every dependency as dirty.
   *
   * This is set for effective time rolls because date-sensitive values can
   * change even when no explicit market or instrument target was mutated.
   */
  all_dirty: boolean;
  /**
   * Whether the execution context's effective valuation date changed.
   */
  as_of_changed: boolean;
  /**
   * Zero-based indices of portfolio instruments mutated in place.
   */
  changed_instrument_indices: number[];
  /**
   * Why a complete native reprice is necessary despite known direct targets.
   */
  full_reprice_reason?: RepriceReason | null;
  /**
   * Concrete market-data targets changed by applied effects.
   */
  market_targets: ScenarioMarketTarget[];
  /**
   * Whether reporting-currency conversion inputs must also be refreshed.
   */
  refresh_reporting_fx: boolean;
  /**
   * Nodes whose stored inputs differ from their opening state, in first-use order.
   */
  statement_nodes: string[];
}
/**
 * One compatible hierarchy candidate, including those suppressed by precedence.
 *
 * Candidates are ordered by authored operation and then by source placement in
 * the opening hierarchy. Direct operations have no selection entry.
 */
export interface HierarchySelection {
  /**
   * Number of segments in the matched path, counting the root as one.
   */
  matched_depth: number;
  /**
   * Deepest matching ancestor, or the selector path for an unfiltered operation.
   *
   * @minItems 1
   */
  matched_path: [string, ...string[]];
  /**
   * Zero-based position in the authored scenario, before expansion.
   */
  operation_index: number;
  /**
   * True if retained as an action, false if suppressed by a deeper match.
   */
  retained: boolean;
  /**
   * Authored path and effective predicates. An empty filter is unfiltered.
   */
  selector: HierarchyTarget;
  /**
   * Exact namespace, subkind and source identifier selected on the opening tree.
   */
  target: MarketDataTarget;
}
/**
 * Execution facts supplied by the producer. Omitted facts are unknown.
 */
export interface ResultsMeta {
  fx_policy_applied?: string | null;
  numeric_mode: "f64";
  parallel?: boolean | null;
  rounding_applied?: RoundingContext | null;
  /**
   * Timestamp when result was computed (ISO 8601 format).
   * Useful for audit trails and reproducibility.
   */
  timestamp?: string | null;
  version?: string | null;
}
/**
 * Immutable version 2 snapshot of declared IO controls.
 */
export interface RoundingContext {
  /**
   * Validated ingest scale snapshot by currency code, with values in `0..=28`.
   */
  ingest_scale_by_currency: {
    [k: string]: number;
  };
  /**
   * Explicitly selected rounding mode; absent when none was selected.
   */
  mode?: RoundingMode | null;
  /**
   * Validated output scale snapshot by currency code, with values in `0..=28`.
   */
  output_scale_by_currency: {
    [k: string]: number;
  };
  version: 2;
}
/**
 * Outcome of an active statement phase on a candidate model.
 */
export interface StatementReport {
  /**
   * Configured actions followed by inline actions in execution order.
   */
  actions: StatementAction[];
  /**
   * Immutable configured bindings, snapshot election and check policy.
   */
  config: StatementConfig;
  /**
   * Evaluated cells, provenance and completed checks after all input edits.
   */
  result: StatementResult;
}
/**
 * One ordered input action, including identities.
 */
export interface StatementAction {
  /**
   * True for the initial configured list, false for inline scenario operations.
   */
  configured: boolean;
  /**
   * Every eligible stored input, in canonical timeline order.
   */
  effects: StatementEffect[];
  /**
   * Exact node that supplied the stored inputs.
   */
  node_id: Id;
  /**
   * Zero-based position within that list or the original scenario.
   */
  position: number;
  /**
   * Requested edit before dispatch to the input type.
   */
  request: StatementRequest;
}
/**
 * A single stored observation before and after the action. Equal values
 * indicate an admitted identity, regardless of evaluation visibility.
 */
export interface StatementEffect {
  /**
   * Stored input seen by the next action.
   */
  after: AmountOrScalar;
  /**
   * Stored input as left by the preceding action.
   */
  before: AmountOrScalar;
  /**
   * Nonactual period containing this observation.
   */
  period: string;
}
/**
 * Ordered statement inputs. Supply a cutoff explicitly for an active phase.
 */
export interface StatementConfig {
  /**
   * Configured assumptions keyed by their own unique node identifiers,
   * evaluated in list order before any inline statement actions.
   */
  bindings: RateBindingSpec[];
  /**
   * Checks to attach to the single evaluation. Execution errors abort the
   * transaction, while completed verdicts are part of the statement result.
   */
  checks?: CheckSuiteSpec | null;
  /**
   * All selected observations or those available by the inclusive cutoff date.
   */
  cutoff: ObservationCutoff;
}
/**
 * Serializable descriptor for a [`CheckSuite`] that can be saved/loaded as
 * JSON for team-wide check policies.
 *
 * Both built-in and formula checks are resolved by [`CheckSuiteSpec::resolve`].
 */
export interface CheckSuiteSpec {
  /**
   * Built-in checks to include.
   */
  builtin_checks?: BuiltinCheckSpec[];
  /**
   * Suite configuration.
   */
  config?: CheckConfig;
  /**
   * Suite description.
   */
  description?: string | null;
  /**
   * User-defined formula checks.
   */
  formula_checks?: FormulaCheckSpec[];
  /**
   * Suite name.
   */
  name: string;
}
/**
 * Verifies that Assets = Liabilities + Equity at every model period close.
 *
 * Each group names known nodes, with no identifier repeated within a group
 * or shared between groups: the caller includes each account once, through
 * its subtotal or its components. All operands have compatible units and
 * one currency; the check performs no FX conversion. Signed balances and
 * typed zeros are used as they are.
 *
 * Monetary balances are summed exactly and scalar balances with compensated
 * sums. The signed difference is `assets - (liabilities + equity)`; the
 * relative reference of the tolerance is `|assets|`. A period with a
 * missing balance is incomplete and names the nodes without a value; the
 * check passes only when every period is complete and within tolerance.
 */
export interface BalanceSheetArticulation {
  /**
   * Node IDs whose values represent total assets.
   */
  assets_nodes: Id[];
  /**
   * Node IDs whose values represent total equity.
   */
  equity_nodes: Id[];
  /**
   * Node IDs whose values represent total liabilities.
   */
  liabilities_nodes: Id[];
  /**
   * Absolute tolerance override in the balances' units; replaces both
   * terms of the suite's
   * [`CheckConfig`](crate::checks::CheckConfig) allowance.
   */
  tolerance?: number | null;
  [k: string]: unknown;
}
/**
 * Reconciles retained earnings in every model period:
 * `closing = opening + net income + dividend effect + direct adjustments`.
 *
 * The first opening is the explicit `opening_balance` at the first period
 * boundary; each later opening is the close of the immediately adjacent
 * prior period. All inputs share one ownership scope, compatible units and
 * one currency; the check performs no FX conversion.
 *
 * # Sign convention
 *
 * * `net_income_node` is signed: a profit increases retained earnings and
 *   a loss decreases it.
 * * `dividends_node` is, by default
 *   ([`SignConventionPolicy::MagnitudePositive`]), a non-negative magnitude
 *   that the identity subtracts; a negative magnitude is rejected. Under
 *   [`SignConventionPolicy::InflowPositive`] it is a signed amount the
 *   identity adds.
 * * `other_adjustments` are signed entries recorded directly in retained
 *   earnings, each a distinct node included once. A restatement appears
 *   once: in an already-restated opening balance or as one such entry.
 *
 * Omit a dividend or adjustment series only when it does not apply; a
 * configured series without a value makes the period coverage_finding, and a
 * known zero is a typed zero. Monetary comparisons are exact and scalar
 * ones compensated. The relative reference of the tolerance is
 * `|opening retained earnings|`, with no floor. The check passes only when
 * every period is complete and within tolerance.
 */
export interface RetainedEarningsReconciliation {
  /**
   * Node for dividends recognized in retained earnings in each period.
   */
  dividends_node?: Id | null;
  /**
   * Sign convention of `dividends_node`. Defaults to
   * [`SignConventionPolicy::MagnitudePositive`].
   */
  dividends_sign_convention?: SignConventionPolicy;
  /**
   * Node for net income of each period, signed.
   */
  net_income_node: Id;
  /**
   * Opening retained earnings at the start of the model's first period.
   */
  opening_balance: DatedOpening;
  /**
   * Signed direct retained-earnings entries, each a distinct node.
   */
  other_adjustments?: Id[];
  /**
   * Node for the closing retained-earnings balance of each period.
   */
  retained_earnings_node: Id;
  /**
   * Absolute tolerance override in the balance units; replaces both terms
   * of the suite's [`CheckConfig`](crate::checks::CheckConfig) allowance.
   */
  tolerance?: number | null;
  [k: string]: unknown;
}
/**
 * An explicit opening balance at the first period boundary of a
 * roll-forward identity.
 */
export interface DatedOpening {
  /**
   * Date of the balance: the start of the model's first period.
   */
  date: DateWire;
  /**
   * The balance on that date, in the units and currency of the
   * reconciled balance node. A known zero is a typed zero.
   */
  value: AmountOrScalar;
}
/**
 * Reconciles closing cash to opening cash plus classified cash flows and
 * separately identified adjustments, and independently reconciles total
 * classified cash flows to CFO + CFI + CFF.
 *
 * The roll-forward is evaluated for every model period:
 * `closing = opening + total cash flow + adjustments`. The first opening is
 * the explicit `opening_balance` at the first period boundary; each later
 * opening is the close of the immediately adjacent prior period. Cash
 * inflows are positive and outflows negative. All inputs share one cash
 * scope, compatible units and one currency; the check performs no FX
 * conversion.
 *
 * The component identity `total cash flow = CFO + CFI + CFF` runs for every
 * period when all three component nodes are configured, and not at all when
 * none is; configuring only some of them is an error.
 *
 * Monetary comparisons are exact and scalar ones compensated. The relative
 * reference of the tolerance is `|opening cash|` for the roll-forward and
 * `|total cash flow|` for the components, with no floor. A comparison with
 * a missing input is incomplete; the check passes only when every enabled
 * comparison is complete and within tolerance.
 */
export interface CashReconciliation {
  /**
   * Signed FX and cash-scope adjustment nodes, each included once.
   */
  adjustment_nodes?: Id[];
  /**
   * Node for the closing cash balance of each period.
   */
  cash_balance_node: Id;
  /**
   * Node for cash from financing.
   */
  cff_node?: Id | null;
  /**
   * Node for cash from investing.
   */
  cfi_node?: Id | null;
  /**
   * Node for cash from operations; configure all three components or
   * none.
   */
  cfo_node?: Id | null;
  /**
   * Opening cash at the start of the model's first period.
   */
  opening_balance: DatedOpening;
  /**
   * Absolute tolerance override in the cash units; replaces both terms of
   * the suite's [`CheckConfig`](crate::checks::CheckConfig) allowance.
   */
  tolerance?: number | null;
  /**
   * Node for total classified cash flow of each period, inflows positive.
   */
  total_cash_flow_node: Id;
  [k: string]: unknown;
}
/**
 * Checks that every required node has a value in every period of the
 * selected scope.
 *
 * The required nodes and the period scope (actuals, forecasts or both) are
 * stated explicitly. An observation that is missing, or unavailable for a
 * stated reason, makes the covered scope incomplete: it is a coverage
 * finding, and the check's outcome is `incomplete`. A typed zero is a valid
 * observation. A scope with no required node or no period in it examines
 * nothing and is `unevaluated`. `evaluated` counts the required cells
 * examined; the findings list the missing and unavailable ones.
 *
 * A required node the model does not know, or one listed twice, is a
 * configuration error.
 */
export interface MissingValueCheck {
  /**
   * Nodes that must have a value in every in-scope period.
   */
  required_nodes: Id[];
  /**
   * Which periods are in scope: all, actuals only or forecasts only.
   */
  scope: PeriodScope;
  [k: string]: unknown;
}
/**
 * Flags finite values with an unexpected sign (revenue below zero, an
 * expense above zero).
 *
 * **Advisory only**: every finding is `Severity::Warning`, so the check
 * never fails. Zero is valid in either group, and a cell without a value is
 * not examined: mandatory sign rules belong to the operation that owns
 * them (the retained-earnings dividend convention, for example).
 *
 * A node the model does not know, a node listed twice, or a node in both
 * groups is a configuration error.
 */
export interface SignConventionCheck {
  /**
   * Nodes expected to be non-positive.
   */
  negative_nodes?: Id[];
  /**
   * Nodes expected to be non-negative.
   */
  positive_nodes?: Id[];
  [k: string]: unknown;
}
/**
 * Detects values that are not valid numbers: a NaN or an infinity.
 *
 * **Gating**: findings are `Severity::Error`, so one invalid value fails
 * the check, whether or not any other check requires the cell. A typed
 * zero is valid, and a cell that is missing, masked or unavailable for a
 * stated reason is not a value and is not examined: coverage belongs to
 * [`MissingValueCheck`](super::MissingValueCheck).
 *
 * The covered nodes are selected explicitly: all modeled nodes, or a named
 * list in which an unknown or repeated identifier is a configuration
 * error. A cell in a period the model's plan does not have, and a node
 * whose result units contradict the model's, are errors.
 */
export interface NonFiniteCheck {
  /**
   * The nodes to check: `"all"` or a list of node identifiers.
   */
  nodes: NodeSelection;
  [k: string]: unknown;
}
/**
 * Configuration parameters that govern check execution.
 *
 * The identity tolerance is zero unless one is stated: an identity then
 * holds only when its two sides are equal. An explicit tolerance allows
 * `|difference| <= max(default_tolerance, default_relative_tolerance *
 * |reference|)`, where the reference is the identity owner's (total assets
 * for the balance sheet, for example); a difference equal to the allowance
 * is within tolerance. A per-check absolute override replaces both terms.
 *
 * `materiality_threshold` and `min_severity` are reporting filters for
 * advisory findings. They never change a verdict, and they never remove an
 * error-severity finding, a coverage finding or a recorded comparison.
 */
export interface CheckConfig {
  /**
   * **Relative** tolerance as a fraction of the identity's reference
   * value (1e-9 allows 10 on a reference of 1e10). Zero, the default,
   * disables the relative term.
   */
  default_relative_tolerance?: number;
  /**
   * **Absolute** tolerance for equality comparisons, in the units of the
   * compared values (0.01 is one cent when nodes are in whole dollars).
   * Zero, the default, requires exact equality.
   */
  default_tolerance?: number;
  /**
   * Advisory findings whose absolute materiality is below this threshold
   * are left out of the report. Error-severity and coverage findings are
   * always reported.
   */
  materiality_threshold?: number;
  /**
   * Minimum severity an advisory finding must have to appear in the
   * report. Coverage findings are always reported.
   */
  min_severity?: CheckSeverity;
}
/**
 * Serializable, runnable user-defined formula-check specification.
 *
 * Full suite definitions (built-in + formula) can be stored as a single JSON
 * document and resolved directly with [`CheckSuiteSpec::resolve`].
 *
 * The mode and the period scope are stated explicitly. In each in-scope
 * period the check ends in one of three ways: pass, breach (a finding with
 * the configured `severity`), or incomplete. The formula is evaluated on
 * the typed cells of the verified run and consumes observations only on the
 * paths it takes: an untaken branch may read a missing cell, and an
 * explicit `coalesce` supplies a fallback. A period is incomplete (a
 * coverage finding) when a needed observation, or the eligibility
 * condition, is missing or unavailable. A division by zero, a domain error
 * or an overflow is an execution error, for an advisory check too.
 */
export interface FormulaCheckSpec {
  /**
   * Category grouping.
   */
  category: CheckCategory;
  /**
   * Optional Boolean formula; a period in which it is false is out of
   * scope, and one in which it has no value is incomplete.
   */
  eligibility?: string | null;
  /**
   * Statements DSL expression to evaluate: Boolean in predicate mode
   * (`"revenue > 0"`), a scalar or monetary amount in residual mode
   * (`"assets - liabilities - equity"`).
   *
   * Formula checks use the same evaluator as calculated statement nodes,
   * including time-series functions and `cs.*` capital-structure references.
   */
  formula: string;
  /**
   * Unique identifier for this check instance.
   */
  id: string;
  /**
   * Template for the breach message (`{period}` is replaced at runtime).
   */
  message_template: string;
  /**
   * Whether the formula is a Boolean predicate or a residual.
   */
  mode: FormulaCheckMode;
  /**
   * Human-readable name shown in reports.
   */
  name: string;
  /**
   * Which periods the check covers: all, actuals only or forecasts only.
   */
  scope: PeriodScope;
  /**
   * Severity assigned to a breach.
   */
  severity: CheckSeverity;
  /**
   * Residual mode only: finite, non-negative absolute bound in the
   * residual's units. Omitted means zero, an exact comparison.
   */
  tolerance?: number | null;
}
/**
 * Results from evaluating a financial model.
 *
 * [`cells`](Self::cells) is the authoritative typed result: one
 * [`ResultCell`] per node and period, in declaration and timeline order. A
 * cell is a finite scalar, an exact currency-tagged [`Money`], or a cell
 * without a value that says whether it is missing, masked or unavailable and
 * why. A zero is a value; a cell without a value is never a zero.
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
 * Full report aggregating all [`CheckResult`]s from a check run.
 */
export interface CheckReport {
  /**
   * Verdict of the suite from the unfiltered check outcomes: `fail` when
   * any check failed, else `incomplete` when any check is incomplete,
   * else `pass` when at least one check passed, else `unevaluated` (an
   * empty suite, or one with no applicable check).
   */
  outcome: CheckOutcome;
  /**
   * Individual results for each check, in declared order.
   */
  results: CheckResult[];
  /**
   * Aggregate summary.
   */
  summary: CheckSummary;
  [k: string]: unknown;
}
/**
 * Outcome of a single check execution.
 */
export interface CheckResult {
  /**
   * Category this check belongs to.
   */
  category: CheckCategory;
  /**
   * Identifier of the check.
   */
  check_id: string;
  /**
   * Human-readable name of the check.
   */
  check_name: string;
  /**
   * Every numeric comparison the check evaluated, passing and failing
   * alike, in evaluation order. A passing check therefore still reports
   * the actual value, expected value and tolerance it was judged on.
   * Unlike `findings`, this list is not reduced by the suite's
   * `min_severity` / `materiality_threshold` reporting filters. Empty for
   * checks that do not compare two numbers, for periods a check skipped,
   * and for reports serialized before this field existed.
   */
  comparisons?: CheckComparison[];
  /**
   * Number of periods or cells the check examined.
   */
  evaluated: number;
  /**
   * Findings produced by the check. The suite's `min_severity` and
   * `materiality_threshold` filters remove advisory findings only: an
   * error-severity or coverage finding is always retained.
   */
  findings: CheckFinding[];
  /**
   * Verdict of the check, decided from all of its findings before the
   * suite's reporting filters: `fail` on an error-severity finding, else
   * `incomplete` on a coverage finding, else `unevaluated` when
   * `evaluated` is zero, else `pass`.
   */
  outcome: CheckOutcome;
  [k: string]: unknown;
}
/**
 * The two values a check compared, their difference and the tolerance it
 * allowed.
 *
 * Recorded for every numeric comparison a check performs, whether it passed
 * or failed, so the verdict can be reconstructed from exported data: the
 * comparison fails exactly when `|difference| > tolerance`.
 *
 * Every value is typed in the units of the compared nodes: exact money in
 * their currency, or a scalar. `difference` is the one exact residual the
 * check computed (an exact sum for money), not a difference of the two
 * recorded sides; `tolerance` is an absolute amount in the same units.
 */
export interface CheckComparison {
  /**
   * Observed (left-hand) value, in the compared nodes' units.
   */
  actual: AmountOrScalar;
  /**
   * Signed residual `actual - expected`, in the same units.
   */
  difference: AmountOrScalar;
  /**
   * Value the identity requires (right-hand side), in the same units.
   */
  expected: AmountOrScalar;
  /**
   * Stable snake_case name of the identity that was tested (for example
   * `"balance_sheet_articulation"` or `"cash_flow_components"`); a check
   * that tests several identities per period uses a distinct label for each.
   */
  identity: string;
  /**
   * Period the comparison was evaluated for, if it is period-specific.
   */
  period?: string | null;
  /**
   * Absolute tolerance applied to `|difference|`, in the same units. This
   * is the effective tolerance: the per-check override when one is
   * configured, otherwise
   * `max(default_tolerance, default_relative_tolerance * |reference|)`.
   */
  tolerance: AmountOrScalar;
  [k: string]: unknown;
}
/**
 * A single finding produced by a check for a specific period or node.
 */
export interface CheckFinding {
  /**
   * Identifier of the check that produced this finding.
   */
  check_id: string;
  /**
   * The failed numeric comparison behind this finding (actual, expected and
   * tolerance). `None` for findings that do not compare two numbers:
   * skipped periods, missing or non-finite inputs, sign-convention
   * warnings, and formula checks without a tolerance (a formula check
   * with a tolerance compares its value against zero).
   */
  comparison?: CheckComparison | null;
  /**
   * True for a coverage finding: required data was missing or unavailable,
   * so the check could not evaluate the period or cell it names. A
   * coverage finding makes its check incomplete and is never removed by
   * the reporting filters.
   */
  coverage?: boolean;
  /**
   * Materiality context, if applicable.
   */
  materiality?: Materiality | null;
  /**
   * Human-readable description of the issue.
   */
  message: string;
  /**
   * Node identifiers involved in the finding.
   */
  nodes?: Id[];
  /**
   * Period the finding relates to, if applicable.
   */
  period?: string | null;
  /**
   * Severity of the finding.
   */
  severity: CheckSeverity;
  [k: string]: unknown;
}
/**
 * Materiality context attached to a finding, describing its quantitative
 * significance.
 */
export interface Materiality {
  /**
   * Absolute amount of the discrepancy.
   */
  absolute: number;
  /**
   * Human-readable label for the reference (e.g. "total_assets").
   */
  reference_label: string;
  /**
   * The reference (denominator) value used when computing `relative`.
   */
  reference_value: number;
  /**
   * Discrepancy as a decimal fraction of the reference value (0.025 is 2.5%);
   * `None` when the fraction is undefined (a zero reference) or does not apply.
   */
  relative?: number | null;
  [k: string]: unknown;
}
/**
 * Aggregate counts for a completed check run.
 */
export interface CheckSummary {
  /**
   * Total number of error-severity findings across all checks.
   */
  errors: number;
  /**
   * Number of checks whose outcome is `fail` (an error-severity finding).
   */
  failed: number;
  /**
   * Number of checks whose outcome is `incomplete` (a coverage finding).
   */
  incomplete: number;
  /**
   * Total number of info-severity findings across all checks.
   */
  infos: number;
  /**
   * Number of checks whose outcome is `pass`.
   */
  passed: number;
  /**
   * Total number of checks executed.
   */
  total_checks: number;
  /**
   * Number of checks whose outcome is `unevaluated` (nothing examined).
   */
  unevaluated: number;
  /**
   * Total number of warning-severity findings across all checks.
   */
  warnings: number;
  [k: string]: unknown;
}
/**
 * Aggregated cashflows from capital structure instruments by period.
 *
 * Instances of this type are produced by the evaluator and exposed to the DSL
 * via the `cs.*` namespace. It keeps both per-instrument details and totals so
 * that downstream consumers can drill down or report aggregates.
 *
 * Monetary fields are stored as [`Money`] to preserve currency identity. The
 * component accessor returns raw `f64` amounts in the instrument's native
 * currency or the reporting currency for totals. Callers that need currency
 * metadata should inspect the underlying maps directly.
 */
export interface CapitalStructureCashflows {
  /**
   * Cash the waterfall had to allocate in each period: the value of
   * `WaterfallSpec.available_cash_node`, floored at zero (a negative pool
   * is reported as a `NegativeAvailableCashFloored` warning), in the
   * waterfall's currency.
   *
   * Only populated for periods in which a waterfall ran; empty for models
   * without a waterfall and for JSON written before this field existed.
   * Reconciles the period's uses:
   * `fees + cash interest + principal + prepayment premium + reserve funding +
   * equity_distribution + retained_cash == available_cash`.
   */
  available_cash?: {
    [k: string]: Money;
  };
  /**
   * Map of instrument_id → (period_id → cashflow_type → amount)
   */
  by_instrument: {
    [k: string]: {
      [k: string]: CashflowBreakdown;
    };
  };
  /**
   * Why a period has no consolidated `totals`, when consolidation was
   * requested and could not be completed (for example a missing FX quote).
   * Per-instrument and native-currency values of the period are
   * unaffected.
   */
  consolidation_unavailable?: {
    [k: string]: string;
  };
  /**
   * Covenant breach snapshots recorded at the close of each evaluated period
   * when `CapitalStructureSpec::covenants` is configured.
   */
  covenant_breaches?: {
    [k: string]: CovenantBreach[];
  };
  /**
   * Distress cash by period: recoveries, accrual paid on default and
   * protection payments, each with its instrument, native currency and
   * actual payment date, in schedule order.
   *
   * These amounts are outside scheduled debt service: they are no
   * interest, principal or fee amount and no waterfall claim, and they
   * change no principal. Their signed sum per instrument and period is the
   * breakdown's `distress_cash`, which the native-currency and reporting
   * totals carry. Only periods with a distress row have an entry.
   */
  distress_cash?: {
    [k: string]: DistressCashflow[];
  };
  /**
   * Residual cash distributed to equity per period: the cash left after
   * fees, interest and principal when `Equity` is the waterfall's terminal
   * priority, and zero when it is not.
   *
   * Only populated for periods in which a waterfall ran. With the
   * per-period allocations,
   * `fees + cash interest + principal + prepayment premium + reserve funding +
   * equity + retained == available cash` exactly.
   */
  equity_distribution?: {
    [k: string]: Money;
  };
  /**
   * Every FX conversion applied to form the consolidated `totals`, by
   * period: the currency pair, the rate, the date it was read on and how
   * it was obtained. Empty when every instrument is in the reporting
   * currency.
   */
  fx_conversions?: {
    [k: string]: FxConversionRecord[];
  };
  /**
   * What each configured prepayment requested, paid and left unpaid in
   * each period, in the waterfall's priority order.
   *
   * Only populated for periods in which a waterfall with a prepayment
   * priority ran. An unpaid amount is not carried forward: a prepayment
   * request is not a dated contractual obligation.
   */
  prepayments?: {
    [k: string]: PrepaymentOutcome[];
  };
  /**
   * Loan pricing changes decided at the close of each period: pricing-grid
   * tiers, default interest and covenant rate increases. Each takes effect
   * on its own later date. Only periods with a change have an entry.
   */
  pricing_changes?: {
    [k: string]: LoanPricingChange[];
  };
  /**
   * What became of each refinancing, in the period that contains its date.
   */
  refinancings?: {
    [k: string]: RefinancingOutcome[];
  };
  /**
   * Reporting currency used for `totals` (if populated)
   */
  reporting_currency?: Currency | null;
  /**
   * Closing reserve account balances by reserve id and period (for example
   * `"dsra"`). Populated only when `WaterfallSpec::reserves` is non-empty.
   */
  reserve_balances?: {
    [k: string]: {
      [k: string]: Money;
    };
  };
  /**
   * Total cash deposited into reserve accounts (replenishment plus trapped
   * cash retained in reserves) in each period, in the waterfall currency.
   */
  reserve_funding?: {
    [k: string]: Money;
  };
  /**
   * Total cash released from reserve accounts (debt-service draws plus
   * excess releases) in each period, in the waterfall currency.
   */
  reserve_release?: {
    [k: string]: Money;
  };
  /**
   * Residual cash the company retains per period: the cash left after the
   * payment stack when `Equity` is not a priority, and zero when it is.
   *
   * Only populated for periods in which a waterfall ran.
   */
  retained_cash?: {
    [k: string]: Money;
  };
  /**
   * Total dynamic revolving-credit liquidity draws funded by the waterfall
   * in each period, in the waterfall currency.
   *
   * Populated only for periods in which a waterfall with
   * `revolver_liquidity` ran; zero when no draw was needed.
   */
  revolver_draws?: {
    [k: string]: Money;
  };
  /**
   * Total cashflows across all instruments in the reporting currency (if available)
   */
  totals?: {
    [k: string]: CashflowBreakdown;
  };
  /**
   * Totals bucketed by native instrument currency
   */
  totals_by_currency?: {
    [k: string]: {
      [k: string]: CashflowBreakdown;
    };
  };
}
/**
 * Breakdown of cashflows by type for a single period.
 *
 * Outflow-like fields such as interest, fees, and principal payments are
 * stored as positive amounts representing debt service paid or accrued during
 * the period.
 *
 * Interest expense is split into cash and PIK components for visibility
 * into non-cash interest accrual. Use `interest_expense_total()` for the
 * combined value. All monetary fields use the Money type for currency safety.
 *
 * Interest *expense* and interest *income* are tracked separately rather than
 * as one signed field: a two-leg instrument (an interest-rate swap) can net to
 * a receipt in a period — a pay-fixed hedge is in the money whenever the
 * floating leg exceeds the fixed leg — and a receipt is not debt service. The
 * waterfall allocates cash against expense claims, so folding a receipt into
 * `interest_expense_cash` as a negative claim would corrupt pro-rata
 * allocation. See [`Self::net_interest_expense_cash`] for the combined view.
 */
export interface CashflowBreakdown {
  /**
   * Contractual cash interest earned through the period close and due
   * after it (liability), from the instrument's own earning terms. Interest
   * already due and unpaid is `interest_arrears`, not part of this amount.
   * Hedge-leg accrual valuation is outside the debt-service contract and is zero.
   */
  accrued_interest: Money;
  /**
   * Revolving-credit facility commitment in force at the period close
   * (`0` before issue or on/after maturity). `Some` on evaluator-produced
   * breakdowns of a revolving credit facility.
   */
  commitment?: Money | null;
  /**
   * Outstanding debt balance at period end
   */
  debt_balance: Money;
  /**
   * Signed distress cash that settled in the period: recoveries, accrual
   * paid on default and protection payments, in the company's cash
   * perspective (a receipt positive, a payment negative). It is outside
   * scheduled debt service: it is no interest, principal or fee amount,
   * no waterfall claim, and changes no principal. The dated rows are in
   * [`CapitalStructureCashflows::distress_cash`]. `Some` on
   * evaluator-produced breakdowns.
   */
  distress_cash?: Money | null;
  /**
   * Fee cash the company received in the period: a rebate of a fee it
   * paid. A receipt, reported apart from `fees` and never a waterfall
   * claim. Positive amount in the breakdown's currency; `Some` on
   * evaluator-produced breakdowns.
   */
  fee_rebates?: Money | null;
  /**
   * Fees (commitment fees, etc.)
   */
  fees: Money;
  /**
   * Principal established by funding that took effect in the period:
   * draws and issuance at their explicit principal effect, whatever cash
   * was received. `Some` on evaluator-produced breakdowns of a borrowing.
   */
  funding_principal?: Money | null;
  /**
   * Signed company cash of the funding rows that settled in the period:
   * positive for proceeds received (net of any discount), negative for
   * cash paid. It is the cash, not the principal it establishes. `Some`
   * on evaluator-produced breakdowns of a borrowing.
   */
  funding_proceeds?: Money | null;
  /**
   * Cash interest already due and still unpaid at the period close:
   * overdue arrears carried as a claim into the next period. It is separate
   * from `accrued_interest`, which is interest earned but not yet due.
   * Positive amount in the breakdown's currency. Always `Some` on
   * breakdowns produced by the evaluator or the waterfall; `None` on
   * hand-built breakdowns.
   */
  interest_arrears?: Money | null;
  /**
   * Cash interest payments (coupons, floating resets)
   */
  interest_expense_cash: Money;
  /**
   * PIK (payment-in-kind) interest accrued but not paid in cash
   */
  interest_expense_pik: Money;
  /**
   * Net cash interest **received** during the period.
   *
   * Includes net hedge receipts and receipts from negative-rate debt coupons.
   * Stored as a positive amount, like the
   * outflow-oriented fields, and reported through the `cs.interest_income`
   * namespace.
   *
   * `None` means that no income leg applies. Read it via
   * [`Self::interest_income_cash_or_zero`] when a currency-preserving zero
   * is more convenient than an optional value.
   */
  interest_income_cash?: Money | null;
  /**
   * Letters of credit outstanding at the period close on a revolving
   * credit facility. `Some` on evaluator-produced breakdowns of a
   * revolving credit facility.
   */
  lc_outstanding?: Money | null;
  /**
   * Part of `principal_payment` paid at the waterfall's
   * `MandatoryPrepayment` priority (`WaterfallSpec.mandatory_prepayment`).
   * Zero when no waterfall ran. Same sign, currency and absence rule as
   * [`Self::scheduled_principal`].
   */
  mandatory_prepayment?: Money | null;
  /**
   * Original issue discount and upfront fees amortized in the period, a
   * non-cash financing cost apart from `interest_expense_cash` and
   * `interest_expense_pik`. Term loans follow the effective-interest method;
   * a revolver spreads its upfront fee evenly over the commitment. Outside
   * the waterfall. `Some` on evaluator-produced breakdowns of a term loan or
   * revolver.
   */
  oid_amortization?: Money | null;
  /**
   * Unamortized discount and upfront fees written off in the period because
   * a term loan was prepaid or either facility ended early. Non-cash. A part
   * prepayment writes off the share of principal it repaid. With
   * `prepayment_premium` it is the loss on extinguishment. `Some` as for
   * `oid_amortization`.
   */
  oid_write_off?: Money | null;
  /**
   * Outstanding debt balance at period start, before this period's draws,
   * repayments and PIK capitalization. Positive amount in the breakdown's
   * currency. On `totals` it is the sum across instruments.
   *
   * Always `Some` on breakdowns produced by the evaluator. `None` on
   * hand-built breakdowns and on JSON written before this field existed.
   */
  opening_balance?: Money | null;
  /**
   * Call premium paid in cash with the period's prepayments, above the
   * principal they repaid. It is part of neither `principal_payment` nor
   * interest expense. Zero when no premium was owed, and negative when a
   * refinancing called the debt below par. Same currency and absence rule as
   * [`Self::scheduled_principal`].
   */
  prepayment_premium?: Money | null;
  /**
   * Face already paid for whose reduction takes effect after the period
   * close. It is still part of `debt_balance` and is reserved from further
   * prepayment until then. Positive amount in the breakdown's currency;
   * `Some` on evaluator-produced breakdowns.
   */
  principal_advance_reserve?: Money | null;
  /**
   * Scheduled principal cash due and still unpaid at the period close,
   * carried as a claim into the next period. It is a cash obligation
   * separate from `debt_balance`, which follows the contract's effective
   * dates whether or not the cash was paid. Positive amount in the
   * breakdown's currency; `Some` on evaluator-produced breakdowns.
   */
  principal_arrears?: Money | null;
  /**
   * Principal repayments (amortization, maturity)
   */
  principal_payment: Money;
  /**
   * Scheduled principal cash whose face reduction is already effective
   * and whose payment falls due after the period close: owed, not yet
   * due. `debt_balance` is already net of that face. Positive amount in
   * the breakdown's currency; `Some` on evaluator-produced breakdowns.
   */
  principal_pending?: Money | null;
  /**
   * Principal cash the company received back in the period: a refund of a
   * repayment. A receipt, reported apart from `principal_payment`; the
   * balance moves only through the row's explicit principal effect.
   * Positive amount in the breakdown's currency; `Some` on
   * evaluator-produced breakdowns.
   */
  repayment_refunds?: Money | null;
  /**
   * Dynamic liquidity draw funded by the waterfall on a revolving credit
   * facility in this period (`0` when no dynamic draw occurred). `Some` on
   * evaluator-produced breakdowns of a revolving credit facility.
   */
  revolver_draw?: Money | null;
  /**
   * Scheduled cash interest that fell due in the period under the
   * borrowing's contractual schedule, recognized once on its due date
   * whether or not it was paid. It excludes PIK, fees, arrears settled
   * from an earlier period and hedge flows. Positive amount in the
   * breakdown's currency. `Some` on evaluator-produced breakdowns of a
   * borrowing; `None` for a hedge and on hand-built breakdowns.
   */
  scheduled_cash_interest_due?: Money | null;
  /**
   * Part of `principal_payment` paid against the instrument's own
   * contractual schedule: amortization, maturity redemption,
   * schedule-embedded prepayments and revolver repayments, including
   * scheduled principal carried in arrears from an earlier period. Under a
   * waterfall this is the cash allocated at the `Amortization` priority.
   * Positive amount in the breakdown's currency.
   *
   * The four principal components
   * (`scheduled_principal`, `mandatory_prepayment`, `sweep_prepayment`,
   * `voluntary_prepayment`) sum to `principal_payment`. Always `Some` on
   * breakdowns produced by the evaluator or the waterfall; `None` on
   * hand-built breakdowns and on JSON written before this field existed.
   */
  scheduled_principal?: Money | null;
  /**
   * Scheduled principal that fell due in the period under the borrowing's
   * contractual schedule (amortization and maturity), recognized once on
   * its due date whether or not it was paid. It excludes prepayments,
   * sweeps, arrears settled from an earlier period and advance payments.
   * Same sign, currency and absence rule as
   * [`Self::scheduled_cash_interest_due`].
   */
  scheduled_principal_due?: Money | null;
  /**
   * Part of `principal_payment` paid by the excess-cash-flow sweep at the
   * waterfall's `Sweep` priority. Zero when no waterfall ran. Same sign,
   * currency and absence rule as [`Self::scheduled_principal`].
   */
  sweep_prepayment?: Money | null;
  /**
   * Discount and upfront fees not yet amortized or written off at the period
   * close: the amount by which the carrying value of the debt is below
   * `debt_balance`. `Some` as for `oid_amortization`.
   */
  unamortized_oid?: Money | null;
  /**
   * Undrawn borrowing capacity at the period close:
   * `max(commitment - debt_balance - lc_outstanding, 0)`. `Some` on
   * evaluator-produced breakdowns of a revolving credit facility.
   */
  undrawn_capacity?: Money | null;
  /**
   * Part of `principal_payment` paid at the waterfall's
   * `VoluntaryPrepayment` priority (`WaterfallSpec.voluntary_prepayment`).
   * Zero when no waterfall ran. Same sign, currency and absence rule as
   * [`Self::scheduled_principal`].
   */
  voluntary_prepayment?: Money | null;
}
/**
 * Immutable captured breach episode and its cure and consequence progress.
 */
export interface CovenantBreach {
  /**
   * Completed action ID for incurrence breaches; `None` for maintenance.
   */
  action_id?: string | null;
  /**
   * Actual value that caused the breach (`None` for indeterminate breaches).
   */
  actual_value?: CovenantValue | null;
  /**
   * Agreement rounding actually applied when the breach was assessed.
   */
  applied_rounding?: ComparisonRounding | null;
  /**
   * Inequality direction captured at breach (used for numerical recovery).
   */
  bound_kind?: BoundKind | null;
  /**
   * Date of the first confirmed breach.
   */
  breach_date: DateWire;
  /**
   * Dated applied prefix of `consequences` for a single target `instrument_id`; retries resume at `len()`.
   */
  consequence_applications?: ConsequenceApplication[];
  /**
   * Consequences captured immutably from the effective specification at breach.
   */
  consequences: CovenantConsequence[];
  /**
   * Stable covenant instance identifier matching `Covenant::label`.
   */
  covenant_id: string;
  /**
   * Human-readable description aligned with the effective threshold at breach.
   */
  covenant_type: string;
  /**
   * Dated cure evidence when the episode has been cured.
   */
  cure?: CureRecord | null;
  /**
   * Captured cure rule governing whether and when numerical recovery may close this episode.
   */
  cure_rule: CureRule;
  /**
   * Stable episode identifier unique across `breach_history`.
   */
  episode_id: string;
  /**
   * Indeterminate reason when a contractual-breach election triggered this episode.
   */
  indeterminate_reason?: IndeterminateReason | null;
  /**
   * Scope of the breached covenant.
   */
  scope: CovenantScope;
  /**
   * Effective threshold captured at breach.
   */
  threshold?: CovenantValue | null;
  /**
   * Source of the captured threshold.
   */
  threshold_source?: ThresholdSource | null;
}
/**
 * Agreement-specified rounding applied before covenant compliance comparison.
 */
export interface ComparisonRounding {
  /**
   * Rounding mode specified by the credit agreement.
   */
  mode: RoundingMode;
  /**
   * Decimal places to round to (`0..=28`).
   */
  scale: number;
}
/**
 * Immutable dated record of a committed consequence application.
 */
export interface ConsequenceApplication {
  /**
   * Zero-based position in `CovenantBreach::consequences`.
   */
  action_index: number;
  /**
   * Date on which the consequence was committed.
   */
  applied_date: DateWire;
  /**
   * Consequence action executed.
   */
  consequence: CovenantConsequence;
  /**
   * Stable breach episode identifier.
   */
  episode_id: string;
  /**
   * Target instrument or facility identifier.
   */
  instrument_id: string;
  /**
   * Recorded outcome (`Applied` for committed prefix entries).
   */
  outcome: ConsequenceApplicationOutcome;
}
/**
 * Dated evidence recording how and when a breach episode cured.
 */
export interface CureRecord {
  /**
   * Permitted cure basis.
   */
  basis: CureBasis;
  /**
   * Calendar date on which cure occurred.
   */
  cured_date: DateWire;
  /**
   * Non-blank description or reference for the cure evidence.
   */
  evidence: string;
  /**
   * Observed value demonstrating numerical recovery when applicable.
   */
  observed_value?: CovenantValue | null;
}
/**
 * One distress cash amount of a capital-structure instrument.
 *
 * Distress cash is a recovery, an accrual paid on default or a protection
 * payment. It is reported separately from scheduled debt service.
 */
export interface DistressCashflow {
  /**
   * Signed cash in the company's perspective and the instrument's native
   * currency: a receipt is positive and a payment is negative.
   */
  amount: Money;
  /**
   * Capital-structure identifier of the instrument.
   */
  instrument_id: string;
  /**
   * The cashflow kind: `recovery`, `accrued_on_default` or
   * `protection_payment`.
   */
  kind: CFKind;
  /**
   * Actual payment date of the cash.
   */
  payment_date: DateWire;
}
/**
 * One FX conversion applied to consolidate capital-structure totals.
 */
export interface FxConversionRecord {
  /**
   * Inclusive period-close date the rate was read on.
   */
  date: DateWire;
  /**
   * Native currency converted from.
   */
  from: Currency;
  /**
   * Units of `to` per unit of `from` (1.20 converts EUR 1 to USD 1.20).
   */
  rate: number;
  /**
   * How the rate was obtained: `direct` for a quoted pair, `triangulated`
   * when it was built through the FX matrix's pivot currency.
   */
  source: string;
  /**
   * Reporting currency converted to.
   */
  to: Currency;
}
/**
 * What one prepayment priority requested and paid in a period.
 */
export interface PrepaymentOutcome {
  /**
   * The part of `unpaid` carried as arrears into the next period: all of
   * it for a sweep with a dated payment obligation, zero otherwise (an
   * unpaid amount without one is reported, not carried).
   */
  carried: Money;
  /**
   * The prepayment priority: mandatory prepayment, voluntary prepayment
   * or sweep.
   */
  kind: PaymentPriority;
  /**
   * Elected loans with principal outstanding that were skipped because their
   * call schedule has no provision in force on the payment date.
   */
  not_callable?: string[];
  /**
   * Principal repaid: the request limited by the eligible principal net of
   * reserves and by the cash the earlier priorities left, which must also
   * pay `premium`.
   */
  paid: Money;
  /**
   * Call premium paid in cash on top of `paid`, each loan's rounded to the
   * currency's minor unit. Zero for a prepayment at par.
   */
  premium: Money;
  /**
   * Principal the priority requested: the mandatory or voluntary amount, or
   * the sweep fraction of positive excess cash flow.
   */
  requested: Money;
  /**
   * `requested - paid`.
   */
  unpaid: Money;
}
/**
 * Pricing one source sets on a facility from a date, until its next change.
 *
 * The amounts of different sources add up.
 */
export interface LoanPricingChange {
  /**
   * Commitment fee this source adds to a revolver's own, in basis points.
   */
  commitment_fee_delta_bp: DecimalWire;
  /**
   * First day of the new pricing.
   */
  effective_date: DateWire;
  /**
   * Capital-structure identifier of the facility.
   */
  instrument_id: string;
  /**
   * Margin this source adds to the loan's own, in basis points. Zero once the
   * source no longer applies.
   */
  margin_delta_bp: DecimalWire;
  /**
   * What moved the pricing.
   */
  source: LoanPricingSource;
}
/**
 * What became of one refinancing on its date.
 *
 * The amounts are zero unless the status says that the replacement was issued.
 */
export interface RefinancingOutcome {
  /**
   * Refinancing date: the replacement's issue date.
   */
  date: DateWire;
  /**
   * Upfront fees of the replacement, paid from the proceeds.
   */
  fees: Money;
  /**
   * Gate metric at the previous close, when there is a gate and a value.
   */
  gate_value?: number | null;
  /**
   * Principal of the replacement.
   */
  issued: Money;
  /**
   * Proceeds left for the company: the new money, and any part of a cent by
   * which the issue was rounded up.
   */
  new_money: Money;
  /**
   * Call premium paid from the proceeds, negative for a call below par.
   */
  premium: Money;
  /**
   * Principal of the retired debt paid from the proceeds.
   */
  principal_repaid: Money;
  /**
   * Cash raised, after the replacement's discount and before its upfront fees.
   */
  proceeds: Money;
  /**
   * Id of the replacement.
   */
  replacement: string;
  /**
   * Id of the retired debt.
   */
  retires: string;
  /**
   * Whether it happened.
   */
  status: RefinancingStatus;
  /**
   * Principal due on the date that the proceeds did not cover. It stays an
   * ordinary claim on the company's cash.
   */
  uncovered: Money;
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
 * An ordered bridge from a reported metric to a separately named adjusted
 * metric (for example reported EBITDA to adjusted EBITDA).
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
 * Provenance of a contiguous built-in template block in an authored scenario.
 */
export interface TemplateLineage {
  /**
   * Effective identifier of each selected market role, including unchanged identifiers.
   */
  bindings: {
    [k: string]: string;
  };
  /**
   * Canonical serialization version used for the document digest.
   */
  canonical_version: "c2";
  /**
   * Evidence basis of the selected shocks.
   */
  classification: TemplateClassification;
  /**
   * Exact selected component IDs in execution order.
   */
  components: string[];
  /**
   * Canonical digest of the complete admitted document before selection or binding.
   */
  content_hash: string;
  /**
   * Zero-based start in the scenario's authored operations.
   */
  operation_start: number;
  /**
   * Version of the admitted template document.
   */
  schema: ScenarioTemplateSchema;
  /**
   * Exact identifier of the catalogue document.
   */
  template_id: string;
}
/**
 * Report from time roll-forward operation.
 */
export interface RollForwardReport {
  /**
   * Canonical execution calendar for calendar-adjusted tenor rolls.
   * Exact dates, unadjusted tenors and explicit weekends-only rolls omit it.
   */
  calendar_id?: string | null;
  /**
   * Coverage, indexed marks, cash and typed failure stages.
   */
  coverage: CarryCoverage;
  /**
   * Calendar days between `old_date` and `new_date`.
   *
   * Always a calendar-day span, including under
   * [`TimeRollMode::ModifiedFollowing`](crate::TimeRollMode::ModifiedFollowing):
   * the target date is business-day adjusted, but the span back to
   * `old_date` is still calendar days. Downstream ACT/365F annualization
   * depends on this.
   */
  days: number;
  /**
   * Instruments whose carry calculation failed but did not abort the roll.
   */
  failed_instruments: [string, string][];
  /**
   * Admitted horizon replay evidence in election order.
   */
  hazard_replays: HazardRollEvidence[];
  /**
   * Contributions in successful inventory and currency order.
   * Each slot adds the mark change and cash through its product payment cut.
   * Deliverable FX forwards and swaps retain both native exchanges. Other
   * products supply period cash in mark currency. See `coverage.rows` for details.
   */
  instrument_carry: [string, Money][];
  /**
   * New as-of date after roll.
   */
  new_date: DateWire;
  /**
   * Original as-of date.
   */
  old_date: DateWire;
  /**
   * Sum of `instrument_carry` by reported currency, without further conversion.
   */
  total_carry: {
    [k: string]: Money;
  };
}
/**
 * Scope and outcome of a single optional carry measurement.
 */
export interface CarryCoverage {
  /**
   * Number of slots excluded from every currency.
   */
  failed: number;
  /**
   * Number of inventory slots submitted for measurement.
   */
  requested: number;
  /**
   * Indexed evidence for every requested slot.
   */
  rows: CarryRow[];
  /**
   * Whether measurement ran and all slots were admitted.
   */
  status: CarryStatus;
  /**
   * Number of slots contributing to totals.
   */
  successful: number;
}
/**
 * Evidence retained in original slot order, including rejected occurrences.
 */
export interface CarryRow {
  /**
   * Mark movement plus eligible cash in each currency for an admitted row.
   */
  carry: {
    [k: string]: Money;
  };
  /**
   * Period cash by reported currency. Deliverable FX retains both native legs.
   */
  cash: {
    [k: string]: Money;
  };
  /**
   * Signed closing product mark, capped at the last payment inside the roll.
   */
  closing?: Money | null;
  /**
   * First failed stage, absent only for an admitted row.
   */
  failure?: CarryStage | null;
  /**
   * Instrument identifier. Repeated identifiers remain separate rows.
   */
  instrument_id: string;
  /**
   * Signed opening product mark when available.
   */
  opening?: Money | null;
  /**
   * Portfolio identity and signed size. Absent for a standalone embedded deal.
   */
  position?: CarryPosition | null;
  /**
   * Zero-based occurrence in the supplied inventory.
   */
  slot: number;
}
/**
 * Portfolio-owner sizing for one exact inventory occurrence.
 */
export interface CarryPosition {
  /**
   * Deal identity expected at this slot.
   */
  instrument_id: string;
  /**
   * Unique portfolio lot identifier.
   */
  position_id: string;
  /**
   * Signed units of the embedded deal after percentage normalization.
   */
  scale: DecimalWire;
}
/**
 * Dated qualification of one explicit horizon CDS requote.
 */
export interface HazardRollEvidence {
  /**
   * Requested curve, bound discount, inclusive window end and admission limits.
   */
  election: HazardRoll;
  /**
   * Expired zero-based indices in the original spread-risk recipe.
   */
  expired_indices: number[];
  /**
   * Number of live contracts repriced and refitted.
   */
  live_count: number;
  /**
   * Largest absolute cumulative-hazard difference across the complete window.
   */
  max_abs_error: number;
  /**
   * Derived horizon evaluator and dated synthetic quote bindings before subsequent shocks.
   */
  replayed: HazardCurve;
  /**
   * Opening evaluator and complete quote, fit and risk recipe history.
   */
  source: HazardCurve;
  /**
   * First civil date attaining the maximum error.
   */
  worst_date: DateWire;
}
/**
 * Piecewise-constant credit hazard curve for default probability modeling.
 *
 * Stores non-negative intensities `λᵢ ≥ 0` on strictly positive ending knots
 * `0 < t₁ < ... < tₙ` with left-continuous intervals `(tᵢ₋₁, tᵢ]` (`λ(0) = λ₁`)
 * and constant tail `λₙ` beyond `tₙ`.
 */
export interface HazardCurve {
  /**
   * Merged continuous piecewise-linear intensity overlay in source-clock coordinates.
   */
  adjustment?: PiecewiseLinearAdjustment | null;
  /**
   * Base date.
   */
  base: DateWire;
  /**
   * Registered holiday calendar id of the business-day time axis.
   */
  calendar_id?: string | null;
  /**
   * Currency.
   */
  currency?: Currency | null;
  /**
   * Day count convention.
   */
  day_count: DayCount;
  /**
   * Opaque FX policy stamp; see [`crate::market_data::term_structures::DiscountCurve::fx_policy`].
   */
  fx_policy?: string | null;
  /**
   * Exact calibration replay inputs.
   */
  hazard_calibration?: HazardCalibrationRecipe | null;
  /**
   * Curve identifier.
   */
  id: string;
  /**
   * Optional issuer.
   */
  issuer?: string | null;
  /**
   * Strictly positive ending `(time_years, hazard_rate)` pillars.
   */
  knot_points: [number, number][];
  /**
   * Recovery rate in `[0, 1]`.
   */
  recovery_rate: number;
  /**
   * Seniority.
   */
  seniority?: Seniority | null;
  /**
   * Source coordinate anchor for conditioned curves.
   */
  source?: HazardConditionSource | null;
}
/**
 * Asian option instrument.
 *
 * Asian options depend on the average price over a period rather than
 * just the terminal price. Supports both call and put options with
 * arithmetic or geometric averaging.
 *
 * # Averaging Methods
 *
 * - **Arithmetic**: `A = (1/n) × Σ S(t_i)` - Market standard, approximated via Turnbull-Wakeman
 * - **Geometric**: `G = [Π S(t_i)]^(1/n)` - Closed-form solution available (Kemna-Vorst)
 *
 * # Fixing Dates and Business Day Conventions
 *
 * **Important**: The `fixing_dates` field expects dates that have already been adjusted
 * for business day conventions. In production use, callers should:
 *
 * 1. Generate the schedule of observation dates (e.g., monthly end-of-month)
 * 2. Apply the appropriate business day convention (typically Modified Following)
 * 3. Adjust for the relevant holiday calendar (based on underlying asset's market)
 *
 * Common conventions by market:
 * - **US Equity (SPX)**: NYSE calendar, Modified Following
 * - **FX Options**: Joint calendar of currency pair, Modified Following
 * - **Commodities**: Exchange-specific calendar
 *
 * The number of fixing dates directly affects the averaging calculation and pricing.
 * Typical configurations:
 * - Daily averaging: ~252 dates per year (trading days)
 * - Weekly averaging: ~52 dates per year
 * - Monthly averaging: 12 dates per year (typically month-end)
 *
 * # Pricing Models
 *
 * | Averaging | Model | Accuracy |
 * |-----------|-------|----------|
 * | Geometric | Kemna-Vorst (1990) | Exact closed-form |
 * | Arithmetic | Turnbull-Wakeman two-moment lognormal fit | Approximate for distinct stochastic times |
 * | Either | Monte Carlo | Configurable accuracy |
 */
export interface AsianOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Averaging method (arithmetic or geometric)
   */
  averaging_method: AveragingMethod;
  /**
   * Currency of the strike, premium and present value.
   */
  currency: Currency;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Discount curve ID for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Optional dividend-yield scalar ID
   */
  div_yield_id?: Id | null;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Dates on which underlying is observed for averaging.
   *
   * **Note**: These dates should be pre-adjusted for business day conventions.
   * The pricer uses these dates directly without further adjustment.
   * See struct-level documentation for business day convention guidance.
   */
  fixing_dates: DateWire[];
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Option type (call or put)
   */
  option_type: OptionType;
  /**
   * Past fixings for seasoned options (date, observed price pairs).
   *
   * For seasoned options where some averaging observations have already occurred,
   * provide the historical fixings here. Only fixings that match dates in
   * `fixing_dates` and are on or before the valuation date are considered.
   */
  past_fixings?: [DateWire, number][];
  /**
   * Number of underlying units the option is written on; PV and Greeks scale linearly with it.
   */
  quantity: number;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Spot price identifier
   */
  spot_id: Id;
  /**
   * Strike price
   */
  strike: number;
  /**
   * Underlying asset ticker symbol
   */
  underlying_ticker: string;
  /**
   * Volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * Committed asset-backed facility (warehouse line) against a collateral pool.
 *
 * The facility lends `drawn` of a `commitment` against `collateral`; the
 * borrowing base is the advance-rate-weighted eligible collateral after the
 * concentration limits. Each period the structured-credit engine runs a
 * synthetic two-class deal (the facility note and the residual): a
 * borrowing-base deficiency is a mandatory repayment ahead of the residual,
 * collateral principal recycles into new collateral while revolving and
 * repays the facility sequentially afterwards, the undrawn commitment
 * accrues `commitment_fee_bp`, and the residual keeps what is left. See
 * [`Self::synthesized_deal`] for the exact mapping.
 *
 * Rates are decimals (`rate`) or basis points (`*_bp`); `*_pct` fields are
 * percent values (`20.0` = 20%) and loss thresholds are decimal fractions
 * (`max_cumulative_loss`).
 */
export interface AssetBackedFacility {
  /**
   * Events that end revolving early.
   */
  amortization_events?: AmortizationEvent[];
  /**
   * Free-form attributes (tags and metadata).
   */
  attributes?: Attributes;
  /**
   * Advance rates, eligibility and concentration limits that define the
   * borrowing base.
   */
  borrowing_base_rules: BorrowingBaseRules;
  /**
   * Holiday calendar for the payment schedule (e.g. `"nyse"`); required
   * for pricing.
   */
  calendar_id?: Id | null;
  /**
   * Optional credit-card master-trust portfolio model. Asset and rep-line
   * pools only: the pool is the investor interest in the receivables, the
   * spec's payment rate, portfolio yield and charge-off rate replace the
   * prepayment, coupon and default assumptions. See [`CardPortfolioSpec`].
   */
  card?: CardPortfolioSpec | null;
  /**
   * Closing date; the first payment date is one `frequency` later.
   */
  closing_date: DateWire;
  /**
   * Collateral pool the facility lends against (asset rows, rep lines or
   * instrument collateral).
   */
  collateral: AssetPool;
  /**
   * Total commitment in the collateral currency.
   */
  commitment: Money;
  /**
   * Commitment fee on the undrawn commitment, in basis points per annum
   * (`50` = 0.50%). Defaults to zero.
   */
  commitment_fee_bp?: DecimalWire;
  /**
   * Optional correlation structure for stochastic modeling.
   */
  correlation_structure?: CorrelationStructure | null;
  /**
   * Accrual convention of the facility interest and commitment fee.
   */
  day_count?: DayCount;
  /**
   * Required deterministic default model specification.
   */
  default_spec: DefaultModelSpec;
  /**
   * Optional roll-rate delinquency model with servicer advancing and loan
   * modification. Asset and rep-line pools only: the default model then
   * feeds the first delinquency bucket and only the roll out of the last
   * bucket charges off. See [`DelinquencyModel`].
   */
  delinquency?: DelinquencyModel | null;
  /**
   * Discount curve for the facility and residual cashflows.
   */
  discount_curve_id: Id;
  /**
   * Amount drawn at closing, in the collateral currency; at most the
   * commitment and strictly below the collateral balance.
   */
  drawn: Money;
  /**
   * Scheduled draws after closing, ascending by date; each funds on the
   * first payment date at or after its date. The advance buys collateral
   * while the line revolves, so draws need asset or rep-line collateral
   * (instrument collateral is rejected).
   */
  draws?: DrawEvent[];
  /**
   * Transaction fees paid through the synthetic deal's waterfall ahead of
   * the facility's interest (trustee, servicing, ...); `None` for none.
   */
  fees?: DealFees | null;
  /**
   * Payment frequency of interest, fees and the borrowing-base test.
   */
  frequency: Tenor;
  /**
   * Stable facility identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Price the collateral realizes when the term-out ends and the
   * remaining collateral is liquidated to repay the facility, as a percent
   * of par (`None` = par).
   */
  liquidation_price_pct?: number | null;
  /**
   * Legal final maturity of the facility.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Required deterministic prepayment model specification.
   */
  prepayment_spec: PrepaymentModelSpec;
  /**
   * Quote compounding of the facility's spread (z-spread CS01), stated
   * independently of `frequency` (record CORE-CONVENTIONS-007 #9, O6).
   */
  quote_compounding: Compounding;
  /**
   * Facility coupon: a fixed all-in rate (decimal) or a floating index
   * plus spread.
   */
  rate: RateSpec;
  /**
   * Re-advance the facility each revolving period up to the commitment
   * and the borrowing base; needs asset or rep-line collateral.
   */
  readvance_to_borrowing_base?: boolean;
  /**
   * Required deterministic recovery model specification.
   */
  recovery_spec: RecoveryModelSpec;
  /**
   * Scheduled end of the revolving period.
   */
  revolving_end: DateWire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Optional stochastic default model specification.
   */
  stochastic_default_spec?: StochasticDefaultSpec | null;
  /**
   * Optional stochastic prepayment model specification.
   */
  stochastic_prepay_spec?: StochasticPrepaySpec | null;
  /**
   * Optional stochastic recovery model for `price_stochastic`:
   * `LogisticNormal` recoveries move with the systematic factor (and
   * disperse per name), so a path with heavy defaults also recovers
   * less. `None` keeps recoveries constant at the supplied flat recovery.
   */
  stochastic_recovery_spec?: RecoverySpec | null;
  /**
   * Term-out window after revolving; `None` lets the collateral run to
   * `maturity`.
   */
  term_out?: TermOutSpec | null;
}
/**
 * Advance rates and concentration limits that define a borrowing base.
 */
export interface BorrowingBaseRules {
  /**
   * Advance rate per collateral class (first match wins, `"*"` last).
   */
  advance_rates: AdvanceRate[];
  /**
   * Concentration limits applied to the eligible collateral before the
   * advance rates, in order.
   */
  concentration_limits?: ConcentrationLimit[];
}
/**
 * Cap on the eligible collateral any one obligor, industry or asset class
 * may contribute; balance above the cap is excluded from the borrowing base.
 */
export interface ConcentrationLimit {
  /**
   * Maximum share of the eligible collateral, in percent (`20.0` = 20%).
   */
  max_pct: number;
  /**
   * Dimension the cap is measured on.
   */
  scope: ConcentrationScope;
}
/**
 * Portfolio assumptions for a credit-card master trust.
 */
export interface CardPortfolioSpec {
  /**
   * Annual charge-off rate as a decimal of the receivables balance;
   * replaces the default model unless an asset carries `mdr_override`.
   */
  charge_off_rate: number;
  /**
   * Investor allocation of trust collections fixed at the end of the
   * revolving period, as a decimal in `(0, 1]`. `None` freezes the
   * allocation at the investor's floating share
   * `investor_interest / (investor_interest + seller_interest)`.
   */
  fixed_allocation_decimal?: number | null;
  /**
   * Share of the receivables balance paid down each month, as a decimal
   * (`0.15` = 15% monthly payment rate). Drives principal collections in
   * place of the prepayment model.
   */
  monthly_payment_rate: number;
  /**
   * Annual portfolio yield (finance charges, interchange and fees) as a
   * decimal of the receivables balance; replaces the assets' coupons.
   */
  portfolio_yield: number;
  /**
   * Seller's interest in the trust receivables at the deal's valuation
   * date, in the pool currency. The pool is the investor interest; the
   * trust receivables are the two together. `None` means no seller
   * interest.
   */
  seller_interest?: Money | null;
}
/**
 * Main asset pool structure
 */
export interface AssetPool {
  /**
   * Underlying assets
   */
  assets: PoolAsset[];
  /**
   * AssetPool-level accounts
   * Collection account balance (collected but not yet distributed)
   */
  collection_account: Money;
  /**
   * Performance tracking
   * Cumulative defaults to date
   */
  cumulative_defaults: Money;
  /**
   * Cumulative prepayments (voluntary early repayment)
   */
  cumulative_prepayments: Money;
  /**
   * Cumulative recoveries on defaulted assets
   */
  cumulative_recoveries: Money;
  /**
   * Cumulative scheduled amortization (level-pay principal for amortizing assets).
   *
   * Part of the reconstructed original balance
   * ([`AssetPool::original_balance_or_reconstructed`]) when no explicit
   * `original_balance` is supplied.
   */
  cumulative_scheduled_amortization: Money;
  /**
   * Base currency for every asset and pool-level account.
   */
  currency: Currency;
  /**
   * Deal type classification
   */
  deal_type: DealType;
  /**
   * Excess spread account (accumulated excess interest)
   */
  excess_spread_account: Money;
  /**
   * AssetPool identifier
   */
  id: Id;
  /**
   * Real instruments held as collateral (bonds, term loans, revolvers).
   * Must be used with an empty `assets` vector and no `rep_lines`; the
   * simulation engine drives period flows from the instruments' own
   * schedules and materializes them into asset rows for every balance
   * consumer.
   */
  instruments?: InstrumentCollateral | null;
  /**
   * Original (cut-off) pool balance the deal's cumulative-loss triggers,
   * clean-up call factor and cumulative-loss/timing default curves are
   * stated against. `None` reconstructs it as the current balance plus
   * `cumulative_defaults`, `cumulative_prepayments` and
   * `cumulative_scheduled_amortization` (see
   * [`Self::original_balance_or_reconstructed`]); supply it when those
   * tallies are incomplete. Target curves require an explicit positive balance.
   * Current collateral may exceed it following par build.
   */
  original_balance?: Money | null;
  /**
   * Selected dimensionless rating-factor snapshot for performing collateral.
   * A missing selection leaves optional WARF unavailable.
   */
  rating_factor_table?: RatingFactorTable | null;
  /**
   * Reinvestment management
   * Reinvestment period configuration (if applicable)
   */
  reinvestment_period?: ReinvestmentPeriod | null;
  /**
   * Aggregated representative lines (optional optimization)
   * Must be used with an empty `assets` vector; normalized into the same engine.
   */
  rep_lines?: RepLine[] | null;
  /**
   * Reserve account balance (for credit enhancement)
   */
  reserve_account: Money;
  /**
   * Annual simple interest rate (decimal, ACT/360 on the opening balance
   * per legal period) earned by `reserve_account`. Defaults to `0.0`.
   */
  reserve_account_rate?: number;
  /**
   * Where the interest earned on `reserve_account` is paid.
   */
  reserve_interest_destination?: ReserveInterestDestination;
  /**
   * Target reserve balance that revolver repayments replenish toward
   * before counting as principal collections. `None` disables
   * replenishment from repayments.
   */
  reserve_target?: Money | null;
}
/**
 * Individual asset held in a structured-credit collateral pool.
 *
 * Monetary fields use the asset's native currency. Rates are annual decimal
 * rates unless a field explicitly says basis points.
 */
export interface PoolAsset {
  /**
   * Date on which the pool acquired the asset, if known.
   */
  acquisition_date?: DateWire | null;
  /**
   * Amortization schedule length in months from origination
   * (`acquisition_date`, else the deal closing) for level-pay assets, e.g.
   * `360` for a 30-year schedule on a 10-year loan: the level payment is
   * sized over `term − age` and the unamortized balance pays as a balloon
   * at maturity. `None` amortizes fully by maturity. Ignored when
   * `contractual_payment` is set.
   */
  amortization_term_months?: number | null;
  /**
   * Economic asset classification used by pool-level assumptions.
   */
  asset_type: AssetType;
  /**
   * Current outstanding principal balance in the asset currency.
   */
  balance: Money;
  /**
   * Balloon maturity behavior (commercial mortgages): the share that does
   * not refinance at maturity is extended instead of paid.
   */
  balloon?: BalloonSpec | null;
  /**
   * Total commitment for revolving or delayed-draw collateral; `balance` is
   * the drawn part. `None` for fully funded assets.
   */
  commitment?: Money | null;
  /**
   * Contractual periodic payment for level-pay assets. Required for exact
   * seasoned-loan amortization; when absent it is inferred once from the
   * current state and the amortization term (or the remaining contractual
   * periods to maturity).
   */
  contractual_payment?: Money | null;
  /**
   * Day-count convention used for coupon and accrual calculations.
   */
  day_count: DayCount;
  /**
   * Economic default date for the outstanding recovery claim; required for defaulted assets.
   */
  default_date?: DateWire | null;
  /**
   * Whether the asset has defaulted (optional on the wire, default `false`).
   */
  defaulted?: boolean;
  /**
   * Delinquent balance per bucket (30, 60, 90 days past due, ...) at the
   * valuation date, in the pool's currency. Requires
   * `credit_model.delinquency` with the same number of buckets; the sum
   * must not exceed `balance`. `None` for a fully current asset.
   */
  delinquency_buckets?: Money[] | null;
  /**
   * Rates forward-curve identifier for floating-rate assets, such as SOFR-3M.
   */
  forward_curve_id?: string | null;
  /**
   * Stable identifier used to match the asset to diagnostics and scenarios.
   */
  id: Id;
  /**
   * Floor on the floating index in basis points (100 = 1%), applied before
   * `spread_bp` is added, matching `FloatingRateSpec::index_floor_bp`;
   * `None` for no floor. Ignored on fixed-rate rows.
   */
  index_floor_bp?: number | null;
  /**
   * Optional industry classification used by concentration checks.
   */
  industry?: string | null;
  /**
   * Interest-only period in months from origination: no scheduled
   * principal while the loan is younger than this, then the level payment
   * over the remaining schedule. `None` for no interest-only period.
   */
  io_months?: number | null;
  /**
   * Non-performing loan resolution: the loan pays nothing until the
   * resolution date, where a share liquidates (a default whose recovery
   * is the net proceeds) and the rest re-performs. The timeline replaces
   * the default flag: `defaulted` stays `false` and
   * `recovery_amount`/`default_date` stay unset.
   */
  liquidation?: LiquidationSpec | null;
  /**
   * Market price as percent of par (`60.0` = 60% of par). Read by the
   * excess-CCC coverage rule; an asset without a price is carried at par.
   */
  market_price_pct?: number | null;
  /**
   * Contractual maturity date of the asset.
   */
  maturity: DateWire;
  /**
   * Optional decimal Monthly Default Rate override.
   */
  mdr_override?: number | null;
  /**
   * Net operating income per annum of the property securing the loan,
   * in the loan's currency. The only NOI input of the CMBS pool
   * debt-service coverage ratio.
   */
  noi?: Money | null;
  /**
   * Optional obligor identifier used for single-name concentration limits.
   */
  obligor_id?: string | null;
  /**
   * Origination date of the loan or receivable, if known: the anchor for
   * the seasoning-dependent prepayment/default curves (PSA, SDA, ABS,
   * vector) and the amortization schedule. Falls back to
   * `acquisition_date`, then to the deal closing date (new collateral).
   */
  origination_date?: DateWire | null;
  /**
   * Prepayment penalty the borrower pays on voluntary prepayment; the
   * premium is collected as interest.
   */
  prepayment_penalty?: PrepaymentPenalty | null;
  /**
   * Acquisition price in the asset currency, used for trading gain/loss.
   */
  purchase_price?: Money | null;
  /**
   * Current all-in coupon as an annual decimal rate.
   */
  rate: number;
  /**
   * Optional agency credit rating of the obligor or asset; drives WARF,
   * the CCC bucket and `CoverageRules.rating_haircuts`.
   */
  rating?: CreditRating | null;
  /**
   * Realized or modeled recovery amount when the asset is defaulted.
   */
  recovery_amount?: Money | null;
  /**
   * Per-asset recovery fraction in [0, 1]; overrides the deal recovery model.
   */
  recovery_rate?: number | null;
  /**
   * Business days before each coupon period start on which the floating
   * index fixes (positive T-minus; `2` for term-SOFR loans, `0` fixes on
   * the period start). Days count on the index's publication calendar, or
   * on a weekends-only calendar for an index without published conventions.
   * Required when `forward_curve_id` is set; must be absent on fixed-rate
   * rows.
   */
  reset_lag_days?: number | null;
  /**
   * Optional decimal Single Monthly Mortality override.
   */
  smm_override?: number | null;
  /**
   * Special-servicing state: an appraisal reduction cuts the interest
   * advanced on the loan, and the special servicing fee accrues on it.
   */
  special_servicing?: SpecialServicingSpec | null;
  /**
   * Spread over the reference index in basis points for floating-rate assets.
   * Weighted-average-spread calculations use this field rather than the
   * all-in coupon because the index component is not a credit spread.
   */
  spread_bp?: number | null;
}
/**
 * Balloon terms of a commercial mortgage at its maturity.
 *
 * The performing balance at maturity splits three ways: `loss_prob` defaults
 * (a workout that recovers `100 − severity_pct` percent after
 * `workout_months`), `extension_prob` is extended `extension_months` at
 * `extension_rate` (the loan's coupon when `None`), and the rest pays as the
 * balloon. An extended level-pay balance keeps its schedule scaled by the
 * extended fraction; a fixed `extension_rate` on a floating loan replaces the
 * index and spread (an all-in modification rate).
 */
export interface BalloonSpec {
  /**
   * Months the extended share is extended.
   */
  extension_months: number;
  /**
   * Share of the balloon balance that fails to refinance and is extended,
   * as a decimal in `[0, 1]`.
   */
  extension_prob: number;
  /**
   * Annual coupon of the extended balance as a decimal; `None` keeps the
   * loan's coupon (index plus spread for a floating loan). A value is an
   * all-in fixed rate that replaces the index and spread.
   */
  extension_rate?: number | null;
  /**
   * Share of the balloon balance that defaults at maturity, as a decimal
   * in `[0, 1]`; `extension_prob + loss_prob ≤ 1`. Defaults to `0.0`.
   */
  loss_prob?: number;
  /**
   * Loss severity on the defaulted share in percent of its balance
   * (`40.0` = a 60% recovery). Defaults to `0.0`.
   */
  severity_pct?: number;
  /**
   * Months from maturity until the workout recovery is received; `0`
   * uses the deal's recovery lag. Defaults to `0`.
   */
  workout_months?: number;
}
/**
 * Resolution timeline of a non-performing loan.
 *
 * The loan pays no interest or principal until the first payment date at
 * or after `months_to_resolution` months from its origination (the asset's
 * `acquisition_date`, else the deal closing). On that date the share
 * `1 − reperformance_prob` of the balance liquidates: it is booked as a
 * default whose recovery is `(proceeds_pct − carry_cost_pct)%` of the
 * liquidated balance, released on the resolution date itself (the workout
 * is the timeline). The share `reperformance_prob` re-performs: it becomes a
 * performing loan on its original amortization terms at `modified_rate`
 * (the loan's coupon when `None`) from the following period on, with the
 * level payment recast on the re-performing balance.
 */
export interface LiquidationSpec {
  /**
   * Carry costs over the workout (taxes, insurance, legal, servicing
   * advances) as a percent of the liquidated balance, deducted from the
   * proceeds.
   */
  carry_cost_pct?: number;
  /**
   * Annual coupon the re-performing share pays as a decimal; `None` keeps
   * the loan's coupon.
   */
  modified_rate?: number | null;
  /**
   * Months from the loan's origination (`acquisition_date`, else the deal
   * closing) to the resolution date.
   */
  months_to_resolution: number;
  /**
   * Gross liquidation proceeds as a percent of the liquidated balance.
   */
  proceeds_pct: number;
  /**
   * Share of the balance that re-performs at resolution instead of
   * liquidating, as a decimal in `[0, 1]`.
   */
  reperformance_prob?: number;
}
/**
 * One step of a step-down prepayment penalty: `pct` applies to
 * prepayments on or before `through`.
 */
export interface PenaltyStep {
  /**
   * Premium in percent of the prepaid balance (`3.0` = 3%).
   */
  pct: number;
  /**
   * Last date this step applies.
   */
  through: DateWire;
}
/**
 * Special-servicing state of a commercial mortgage.
 *
 * The appraisal reduction cuts the interest advanced on the loan
 * (an appraisal subordinate entitlement reduction, ASER): the trust
 * collects interest on `1 − appraisal_reduction_pct / 100` of the balance
 * and the shortfall falls on the most junior classes first through the
 * sequential interest waterfall. The special servicing fee accrues only on
 * specially serviced balances. The reduction is applied to the interest
 * collected; it is not booked as a servicer advance, so
 * `servicer_advances_outstanding` stays zero unless the deal carries a
 * delinquency model with principal-and-interest advancing.
 */
export interface SpecialServicingSpec {
  /**
   * Appraisal reduction in percent of the loan balance (`40.0` = 40%).
   */
  appraisal_reduction_pct: number;
}
/**
 * Real instruments held as pool collateral.
 *
 * Exactly one collateral representation may be populated on an
 * [`super::AssetPool`]: `assets`, `rep_lines` or `instruments`.
 */
export interface InstrumentCollateral {
  /**
   * Bonds in any form: fixed, floating, step-up, amortizing, custom
   * cashflows, with call/put schedules and return floors.
   */
  bonds?: Bond[];
  /**
   * Deal-level call exercise rule.
   */
  call_exercise?: CallExercisePolicy;
  /**
   * Per-instrument exercise overrides.
   */
  overrides?: InstrumentExerciseOverride[];
  /**
   * Deal-level put exercise rule.
   */
  put_exercise?: PutExercisePolicy;
  /**
   * Revolving credit facilities.
   */
  revolvers?: RevolvingCredit[];
  /**
   * Term loans, including delayed-draw commitments, PIK and call schedules.
   */
  term_loans?: TermLoan[];
}
/**
 * Bond instrument with fixed, floating, or amortizing cashflows.
 *
 * Cashflow sign convention (holder view):
 * - All contractual cashflows **received by a long holder** (coupons,
 *   amortization, final redemption) are represented as **positive** amounts.
 * - Cash outflows for the holder (e.g., purchase price, funding, short
 *   positions) are represented as **negative** amounts and are handled at
 *   trade level rather than in the bond's contractual schedule.
 *
 * Supports call/put schedules, quoted prices for yield-to-maturity calculations,
 * and custom cashflow schedule overrides. Uses a clean `CashflowSpec` that wraps
 * the canonical builder coupon specs for maximum flexibility and parity.
 *
 * [`finstack_quant_valuations_core::instruments::Instrument::value`] is the **dirty NPV at `as_of`**,
 * not the market dirty quote at settlement. Quoted YTM, z-spread, and DM
 * remain settlement-anchored.
 */
export interface Bond {
  /**
   * Attributes for scenario selection and tagging.
   */
  attributes: Attributes;
  /**
   * Optional call/put schedule (dates and redemption prices as % of par amount).
   */
  call_put?: CallPutSchedule | null;
  /**
   * Cashflow specification (fixed, floating, or amortizing).
   */
  cashflow_spec: CashflowSpec;
  /**
   * Optional credit curve identifier (default intensity). When present,
   * credit-rate pricing is enabled.
   */
  credit_curve_id?: Id | null;
  /**
   * Optional pre-built cashflow schedule. If provided, this will be used instead of
   * generating cashflows from the cashflow_spec.
   */
  custom_cashflows?: CashFlowSchedule | null;
  /**
   * Discount curve identifier for pricing.
   */
  discount_curve_id: Id;
  /**
   * Whether the offset denotes the last settlement carrying the coupon. For gilts,
   * settlement goes ex on the next eligible business day after this record date.
   */
  ex_coupon_after_record?: boolean;
  /**
   * Calendar identifier for ex-coupon day counting.
   */
  ex_coupon_calendar_id?: Id | null;
  /**
   * Number of ex-coupon days before coupon date.
   */
  ex_coupon_days?: number;
  /**
   * Unique identifier for the bond.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Issue date of the bond.
   */
  issue_date: DateWire;
  /**
   * Maturity date of the bond.
   */
  maturity: DateWire;
  /**
   * Optional Merton Monte Carlo configuration for structural credit PIK/toggle pricing.
   *
   * Used when pricing this bond with the `"merton_mc"` model key.
   */
  merton_mc_config?: MertonMcConfig | null;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Principal amount of the bond.
   */
  notional: Money;
  /**
   * Quote compounding of the z-spread and OAS (spread pricing, quote
   * inversion and CS01), stated independently of the coupon frequency (record
   * CORE-CONVENTIONS-007 #9, O6). Required: there is no default.
   */
  quote_compounding: Compounding;
  /**
   * Optional repo (financing) discount curve for carry cost computation.
   */
  repo_curve_id?: Id | null;
  /**
   * Optional guaranteed minimum-return ("return floor") call protection.
   *
   * When present, the bond is treated as prepayable across the protection
   * window with redemption floored so the investor meets the target MOIC/XIRR.
   * Deterministic pricing lowers it into `call_put`; stochastic
   * rates-credit pricing evaluates it against each simulated distribution
   * and balance path.
   */
  return_floor?: ReturnFloorSpec | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Calendar for counting the regular-way secondary-market settlement lag.
   * When omitted, settlement uses the coupon schedule's calendar.
   */
  settlement_calendar_id?: Id | null;
  /**
   * Number of settlement days after trade date (e.g., 2 for T+2).
   */
  settlement_days?: number;
}
/**
 * Schedule of call and put options for a bond.
 *
 * Contains lists of call and put options that can be exercised during the bond's life.
 * Used for pricing callable/putable bonds and calculating yield-to-worst.
 */
export interface CallPutSchedule {
  /**
   * Call options (issuer can redeem early).
   */
  calls: CallPut[];
  /**
   * Put options (holder can redeem early).
   */
  puts: CallPut[];
}
/**
 * Call or put option on a bond.
 *
 * Represents a single call or put option with an exercise period and redemption price.
 * Call options allow the issuer to redeem early; put options allow the holder to redeem early.
 */
export interface CallPut {
  /**
   * Last date when the option can be exercised, inclusive.
   *
   * Use the same value as `start` for one-day/discrete exercise.
   */
  end: DateWire;
  /**
   * Optional make-whole call specification.
   *
   * When set, the call price is computed as:
   *   `max(clean_floor, PV of remaining cashflows - accrued) + accrued`
   *
   * Here `clean_floor` is notional times `price_pct_of_par / 100`; the
   * reference PV discounts remaining cashflows at the reference curve plus
   * spread, and accrued interest is paid exactly once.
   *
   * This ensures the holder is compensated at treasury + spread for early redemption.
   * Common in investment-grade corporate and convertible bonds.
   */
  make_whole?: MakeWholeSpec | null;
  /**
   * Clean redemption price as percentage of par amount (100 means par).
   * Accrued coupon interest at exercise is added to determine the cash payment.
   */
  price_pct_of_par: number;
  /**
   * First date when the option can be exercised.
   */
  start: DateWire;
}
/**
 * Make-whole call specification.
 *
 * Defines the reference curve and spread used to compute the make-whole redemption
 * price. The issuer pays the holder the greater of par and the present value of
 * remaining cashflows discounted at the reference rate plus a spread.
 *
 * # Industry Practice
 *
 * - Investment-grade corporates: typically Treasury + 25-50 bp
 * - High-yield: typically Treasury + 50-100 bp
 * - Convertibles: typically Treasury + 50 bp
 */
export interface MakeWholeSpec {
  /**
   * Reference curve identifier (e.g., "USD-TREASURY").
   */
  reference_curve_id: Id;
  /**
   * Spread over the reference curve in basis points (e.g., 50.0 = T+50bps).
   */
  spread_bp: number;
}
/**
 * Fixed-rate coupon specification.
 *
 * This type combines the coupon quote, payment behavior, and schedule
 * conventions required to emit a fixed-rate leg.
 */
export interface FixedCouponSpec {
  /**
   * Coupon settlement behavior: cash, PIK, or an explicit split of the
   * coupon amount.
   */
  coupon_type: CouponType;
  /**
   * Coupon rate as a decimal (e.g., 0.05 for 5%). Uses Decimal for exact representation.
   */
  rate: DecimalWire;
  /**
   * Accrual and payment schedule conventions.
   */
  schedule: ScheduleParams;
}
/**
 * Validated contractual schedule conventions for coupons and periodic fees.
 */
export interface ScheduleParams {
  /**
   * Apply the payment adjustment rule to each shared accrual boundary.
   */
  adjust_accrual_dates: boolean;
  /**
   * Adjustment applied to payment dates and, if selected, accrual dates.
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Registered schedule calendar. Required for adjustments, positive payment lags and Bus/252.
   */
  calendar_id?: Id | null;
  /**
   * Contractual basis for coupon year fractions.
   */
  day_count: DayCount;
  /**
   * Positive interval between nominal coupons.
   */
  frequency: Tenor;
  /**
   * Natural tenor, calendar month-end or quarterly IMM roll.
   */
  grid: GridMode;
  /**
   * Nonnegative business days added after payment adjustment. Defaults to zero on the wire.
   */
  payment_lag_days?: number;
  /**
   * Which endpoint may depart from a regular grid and how to handle the stub.
   */
  stub: StubKind;
}
/**
 * Floating coupon specification (composes FloatingRateSpec).
 *
 * Used by the cashflow builder for instruments with floating rate coupons.
 * Embeds the canonical `FloatingRateSpec` for rate projection and adds
 * coupon-specific settings like payment frequency and PIK behavior.
 */
export interface FloatingCouponSpec {
  /**
   * Coupon type (Cash/PIK/Split).
   */
  coupon_type: CouponType;
  /**
   * Floating rate specification (contains index, spread, floor, cap, etc).
   */
  rate_spec: FloatingRateSpec;
  /**
   * Accrual and payment schedule conventions.
   */
  schedule: ScheduleParams;
}
