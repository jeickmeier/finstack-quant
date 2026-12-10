// Generated from the finstack-quant-core JSON schemas by scripts/generate-contract-types.mjs. Do not edit.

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
 * ISO 8601 calendar date encoded as a `YYYY-MM-DD` JSON string.
 */
export type DateWire = string;
/**
 * Absolute short-rate volatility per square root ACT/365F model year.
 */
export type CapFloorHullWhiteVolatility =
  | {
      scalar: number;
    }
  | {
      piecewise: PiecewiseConstantCurve;
    };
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
      series?: InflationSeries | null;
      type: "inflation";
    }
  | {
      correlations: number[];
      detachment_points: number[];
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
 * Enum of supported interpolation styles. The default is `Linear`.
 */
export type InterpStyle = "linear" | "log_linear" | "monotone_convex" | "cubic_hermite" | "piecewise_quadratic_forward";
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
 * Rounding modes supported by the library (record CORE-CONVENTIONS-012 #8).
 *
 * There is no default mode: every financial rounding names one explicitly.
 */
export type RoundingMode = "bankers" | "midpoint_away_from_zero" | "toward_zero" | "floor" | "ceil";
/**
 * Finite JSON number that is strictly greater than zero.
 *
 * This type is used by serde field adapters so runtime deserialization and
 * generated schemas enforce the same positive-number contract.
 */
export type PositiveF64Wire = number;
/**
 * At-the-money strike convention on [`FxDeltaVolSurface`].
 */
export type FxAtmConvention = "delta_neutral_straddle";
/**
 * Butterfly quote convention on [`FxDeltaVolSurface`].
 */
export type FxButterflyConvention = "smile";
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
 * Delta convention governing how [`FxDeltaVolSurface`] maps wing deltas onto strikes.
 */
export type FxSurfaceDeltaConvention = "forward_unadjusted";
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
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "forward_curve";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "parametric_curve";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "hazard_curve";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "inflation_curve";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "price_curve";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "vol_index_curve";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "base_correlation";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "vol_surface";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "price_scalar";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "unitless_scalar";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "series";
      [k: string]: unknown;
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
      unitless: number;
    }
  | {
      price: Money;
    };
/**
 * Numeric schema revision for contracts whose sole supported revision is v1.
 */
export type SchemaVersion = number;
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
 * Interpolation contract for vol surfaces.
 */
export type VolInterpolationMode = "vol" | "total_variance";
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
 * Semantic meaning of the secondary axis on a [`VolSurface`].
 *
 * Most option surfaces are defined on `expiry × strike`, but some calibration
 * workflows materialize ATM matrices on `expiry × tenor`. Keeping the axis type
 * explicit prevents consumers from accidentally interpreting tenor buckets as
 * strikes.
 */
export type VolSurfaceAxis = "strike" | "tenor";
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
 * Identifier for a Gregorian period like `2025Q1` or a fiscal period like
 * `FY2025W53`.
 */
export type PeriodId = string;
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
 * Market identities of a calibrated cap/floor volatility strip.
 */
export interface CapFloorHullWhiteKey {
  /**
   * Discount curve used for premium and coupon present values.
   */
  discount_curve_id: Id;
  /**
   * Projection curve used for the coupon's term forward rate.
   */
  forward_curve_id: Id;
  /**
   * Contractual rate index defining the quoted caplet schedule.
   */
  index_id: Id;
}
/**
 * Complete fitted model for one cap/floor strip.
 */
export interface CapFloorHullWhiteModel {
  /**
   * Valuation date at which the volatility clock starts.
   */
  base_date: DateWire;
  /**
   * Mean reversion in inverse model years, finite and positive.
   */
  kappa: number;
  /**
   * Market roles identifying the fitted strip.
   */
  key: CapFloorHullWhiteKey;
  /**
   * Volatility fitted together with this mean reversion.
   */
  volatility: CapFloorHullWhiteVolatility;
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
   * Exact dated correlation sources for calibrated tranches of this index.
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
  /**
   * Optional map of issuer ID → hazard curve ID
   */
  issuer_credit_curve_ids?: {
    [k: string]: string;
  } | null;
  /**
   * Optional map of issuer ID → recovery rate
   */
  issuer_recovery_rates?: {
    [k: string]: number;
  } | null;
  /**
   * Optional map of issuer ID → weight
   */
  issuer_weights?: {
    [k: string]: number;
  } | null;
  /**
   * Number of constituents
   */
  num_constituents: number;
  /**
   * Recovery rate
   */
  recovery_rate: number;
}
/**
 * Exact contractual scope of one fitted base-correlation curve within an index.
 */
export interface TrancheCorrelationBinding {
  /**
   * Canonical digest of the pricing copula, including its fitted-model parameters.
   */
  copula_fingerprint: string;
  /**
   * Exact market ID of the fitted detachment curve.
   */
  curve_id: Id;
  /**
   * Published series version, starting at one.
   */
  index_version: number;
  /**
   * Literal contractual maturity before payment-date adjustment.
   */
  maturity: DateWire;
  /**
   * Published index series number.
   */
  series: number;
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
  execution?: RateCalibrationExecution | null;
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
   * Whether the original fit passed its recorded acceptance policy.
   */
  accepted: boolean;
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
   * Original par-spread or upfront inputs used to calibrate the curve.
   */
  calibration_inputs: HazardCalibrationInput[];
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
   * Published reference period and index scale, for example `1982-84=100`.
   */
  reference_base: string;
  /**
   * True for seasonally adjusted levels and false for unadjusted levels.
   */
  seasonally_adjusted: boolean;
  /**
   * Publisher-qualified identifier of the statistical series.
   */
  series_id: string;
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
 * One gross cash distribution per entitled share on its schedule's share basis.
 */
export interface DividendEvent {
  amount: Money;
  event_id: string;
  ex_date: DateWire;
  pay_date: DateWire;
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
  tolerances?: ToleranceConfig;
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
  mode?: RoundingMode | null;
  /**
   * Decimal places used at output/serialization for each currency.
   */
  output_scale: CurrencyScalePolicy;
}
/**
 * Numerical tolerance configuration for floating-point comparisons.
 *
 * Provides the configurable epsilon for generic floating-point zero-checks.
 * The default is chosen to balance numerical stability with practical
 * precision requirements.
 */
export interface ToleranceConfig {
  /**
   * Epsilon for generic floating-point comparisons (default: 1e-10).
   *
   * Used for general numerical comparisons where higher tolerance is acceptable.
   */
  generic_epsilon?: PositiveF64Wire;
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
 * Delta-quoted FX volatility surface.
 *
 * Stores market-standard FX vol quotes (ATM DNS, 25-delta risk-reversal,
 * 25-delta arithmetic smile butterfly, optional 10-delta wings) together with
 * explicit currency pair, quote profile conventions, and optional [`VolatilityClock`].
 * Models-layer functions perform delta conversion and volatility evaluation.
 */
export interface FxDeltaVolSurface {
  /**
   * At-the-money strike convention.
   */
  atm_convention: FxAtmConvention;
  /**
   * ATM delta-neutral straddle vols per expiry.
   */
  atm_vols: number[];
  /**
   * Optional 10-delta arithmetic smile butterfly per expiry.
   */
  bf_10d?: number[] | null;
  /**
   * 25-delta arithmetic smile butterfly per expiry.
   */
  bf_25d: number[];
  /**
   * Butterfly quote convention.
   */
  butterfly_convention: FxButterflyConvention;
  /**
   * Delta convention governing wing delta-to-strike conversion.
   */
  delta_convention: FxSurfaceDeltaConvention;
  /**
   * Expiry times in years.
   */
  expiries: number[];
  /**
   * Optional volatility clock translating calendar expiry dates to `expiries`.
   */
  expiry_clock?: VolatilityClock | null;
  /**
   * Surface identifier.
   */
  id: Id;
  /**
   * Currency pair (`base/quote`) matching quoted FX forward orientation.
   */
  pair: CurrencyPair;
  /**
   * Optional 10-delta risk reversal per expiry.
   */
  rr_10d?: number[] | null;
  /**
   * 25-delta risk reversal per expiry.
   */
  rr_25d: number[];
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
  pinned_quotes: [Currency, Currency, string, FxConversionPolicy, number][];
  /**
   * Captured date/policy-scoped provider quotes. These override captured
   * pair-global provider quotes for their scope while remaining below
   * explicit matrix quotes in either direction. Required even when empty.
   */
  provider_pinned_quotes: [Currency, Currency, string, FxConversionPolicy, number][];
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
   * Reporting currency association.
   */
  currency: Currency;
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
  series?: InflationSeries | null;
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
 * Canonical v1 persisted snapshot of a complete market-data context.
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
   * Dated single-tranche Student-t fits in authored ID order.
   */
  student_t_fits?: StudentTFit[];
  /**
   * Volatility surfaces
   */
  surfaces: VolSurface[];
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
 * Date-indexed time series with flexible interpolation.
 *
 * Provides lightweight storage for historical or forecast data with step or
 * linear interpolation. Unlike full term structures, this is optimized for
 * sparse, irregularly-spaced observations.
 *
 * # Storage
 *
 * Uses columnar format with parallel arrays:
 * - Dates stored as i32 (days since Unix epoch) for compact size
 * - Values stored as f64
 * - Binary search for O(log n) lookup
 *
 * # Interpolation
 *
 * - **Step**: Last observation carried forward (LOCF)
 * - **Linear**: Linear interpolation between observations
 *
 * # Use Cases
 *
 * - **Economic indicators**: GDP, unemployment rate, PMI
 * - **Credit metrics**: Historical credit spreads, CDS levels
 * - **Commodity fundamentals**: Inventory levels, production data
 * - **Any sparse time series**: Where full curve infrastructure is overkill
 */
export interface ScalarTimeSeries {
  /**
   * Optional currency
   */
  currency?: Currency | null;
  /**
   * Right-tail extrapolation policy
   */
  extrapolation: SeriesExtrapolation;
  /**
   * Series identifier
   */
  id: string;
  /**
   * Interpolation method
   */
  interpolation: SeriesInterpolation;
  /**
   * Observations as (date, value) pairs
   */
  observations: [DateWire, number][];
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
 * Volatility surface defined on an expiry × secondary-coordinate grid.
 *
 * Internally stores annual volatilities in row-major order as a boxed slice.
 */
export interface VolSurface {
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
 * Data-only SABR parameters for one volatility-cube node.
 *
 * This type records calibrated market data. SABR evaluation, interpolation,
 * calibration, and convention conversion are owned by
 * `finstack-quant-models`.
 */
export interface SabrParameterData {
  /**
   * Initial volatility level, strictly positive.
   */
  alpha: number;
  /**
   * CEV exponent in the closed interval `[0, 1]`.
   */
  beta: number;
  /**
   * Volatility of volatility, nonnegative; zero is the deterministic-volatility limit.
   */
  nu: number;
  /**
   * Forward-volatility correlation in the open interval `(-1, 1)`.
   */
  rho: number;
  /**
   * Optional finite displacement applied to forward and strike.
   */
  shift?: number | null;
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
 * A concrete period with start/end dates and actual/forecast flag.
 */
export interface Period {
  /**
   * Exclusive end date.
   */
  end: string;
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
  start: string;
}
/**
 * Ordered reporting periods with their calendar bounds and actual/forecast flags.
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
  dates: DateWire[];
  /**
   * Fixing date for each accrual period, or empty when no fixing lag is
   * configured.
   */
  fixing_dates: DateWire[];
  /**
   * Payment date for each accrual period (one per period end).
   */
  payment_dates: DateWire[];
}
/**
 * Persisted inputs of a date schedule: range, frequency, stub, adjustment and lags.
 */
export interface ScheduleSpec {
  business_day_convention: BusinessDayConvention;
  calendar_id?: string | null;
  end: DateWire;
  fixing_lag_business_days?: number | null;
  frequency: Tenor;
  grid: GridMode;
  payment_lag_days?: number;
  start: DateWire;
  stub: StubKind;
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
 * Tenor-by-strike volatility quotes at a fixed option expiry, preserving quote convention and displacement.
 */
export interface VolCubeExpirySlice {
  displacements?: number[] | null;
  expiry: number;
  expiry_clock?: VolatilityClock | null;
  id: string;
  quote_type: VolQuoteType;
  strikes: number[];
  tenors: number[];
  vols_row_major: number[];
}
