// Generated from the finstack-quant-statements JSON schemas by scripts/generate-contract-types.mjs. Do not edit.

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
 * ISO 8601 calendar date encoded as a `YYYY-MM-DD` JSON string.
 */
export type DateWire = string;
/**
 * Generic accrual method usable across instruments.
 *
 * This mirrors the semantics of bond accrual methods but is defined at the
 * cashflow layer so it can be reused by any instrument that exposes a
 * `CashFlowSchedule`.
 */
export type AccrualMethod = "linear" | "compounded";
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
 * Value that can be currency-aware or unitless.
 *
 * Used for node values that can represent:
 * - **Amount**: Currency-aware monetary values (e.g., USD 1,000,000)
 * - **Scalar**: Unitless values (e.g., ratios, percentages, counts)
 */
export type AmountOrScalar = Money | number;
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
      [k: string]: unknown;
    }
  | {
      /**
       * Node ID to reference (e.g., "revenue")
       */
      node_id: string;
      /**
       * Signed decimal percentage to apply (0.05 for 5%)
       */
      percentage: number;
      type: "percentage_of_node";
      [k: string]: unknown;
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
 * The explicit selection of every modeled node (`"all"`).
 */
export type AllNodes = "all";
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
         * Ordered list of `(date, remaining_principal_after_date)`.
         */
        schedule: [DateWire, Money][];
      };
    }
  | {
      percent_of_original_per_period: {
        /**
         * Fraction of original notional paid per period (e.g., 0.05 = 5%).
         */
        pct: number;
      };
    }
  | {
      percent_of_remaining_per_period: {
        /**
         * Fraction of the outstanding principal paid per period (e.g.,
         * 0.025 = 2.5%), in `[0, 1]`.
         */
        pct: number;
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
         * Mean recovery rate at default.
         */
        mean_recovery: number;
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
 * Barrier-crossing detection policy for first-passage default simulation.
 *
 * `Discrete` only checks the barrier at grid points (fast but biased for
 * coarse time steps). `BrownianBridge` uses a Brownian-bridge crossing
 * probability between grid points to approximate continuous monitoring.
 */
export type BarrierCrossing = "discrete" | "brownian_bridge";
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
 * Coupon cashflow type for fixed/floating coupons.
 *
 * - `Cash`: 100% paid in cash.
 * - `PIK`: 100% capitalized into principal.
 * - `Split { cash_fraction, pik_fraction }`: decimal shares (summing to 1) of
 *   the coupon amount paid in cash and capitalized.
 */
export type CouponType =
  | "cash"
  | "pik"
  | {
      split: {
        /**
         * Fraction of the coupon paid in cash, expressed as a decimal share in
         * `[0, 1]`.
         */
        cash_fraction: DecimalWire;
        /**
         * Fraction of the coupon capitalized as PIK, expressed as a decimal
         * share in `[0, 1]`.
         */
        pik_fraction: DecimalWire;
      };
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
 * Unit of a tenor period.
 */
export type TenorUnit = "days" | "weeks" | "months" | "years";
/**
 * Roll-date rule applied when generating schedule anchors.
 *
 * Selects the core `ScheduleBuilder` date-generation mode.
 *
 * # Variants
 *
 * - **`None`**: plain tenor stepping from the schedule boundaries (default).
 * - **`Imm`**: the IMM roll convention (FpML `IMM`). Regular periods roll on
 *   the third Wednesday of Mar/Jun/Sep/Dec at the schedule `frequency`, which
 *   must be a whole number of quarters; the `stub` rule picks forward or
 *   backward generation and short or long stubs, as in
 *   `ScheduleBuilder::imm`. The contractual start and maturity are always
 *   kept, so an off-cycle date becomes a stub period, and a schedule with no
 *   IMM date strictly inside it is a single period.
 *
 * There is no generic CDS grid: a CDS product selects its own named date
 * regime (record CALIBRATION-FRAMEWORK-007, O7).
 *
 * An IMM roll grid cannot be combined with `end_of_month`. Third-Wednesday
 * IMM with ACT/ACT ICMA is rejected because the available ICMA reference
 * calculation requires nominal month-grid coupons.
 *
 * # References
 *
 * - `docs/REFERENCES.md#isda-cds-standard-model`
 * - CME IMM date rules (third Wednesday of the contract month)
 */
export type RollRule = "none" | "imm";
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
 * | `compounded_with_observation_shift` | as above, observations and weights shifted | ISDA 2021 observation shift |
 * | `compounded_with_rate_cutoff` | as above, last fixings frozen | ARRC lockout / SWPM "Rate Cut-Off Days" |
 *
 * Day counts are business days and must be non-negative.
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
         * Business days to shift both observation dates and weights.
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
 * Policy for handling floating rate projection failures.
 *
 * The cashflow builder consults it whenever projecting a floating coupon
 * fails: a missing forward curve, a pre-cutoff observation with no
 * `FIXING:{index_id}` series supplied, a reset before the curve base
 * date, or an overnight or day-count projection error. It never fills a gap
 * in recorded history: when a curve and a fixing series are both supplied, a
 * missing pre-cutoff observation is an error under every policy.
 *
 * A non-`Error` policy replaces the index for the whole coupon (every
 * overnight observation of the period, not only a failing one), logs
 * `warn!`, and the coupon still records the substituted index as its
 * `projected_index_rate`. The default (`Error`) surfaces failures
 * explicitly; the other variants are explicit opt-in degradation modes. The
 * bond LSMC pricer applies the policy per overnight observation instead.
 *
 * # References
 *
 * - `docs/REFERENCES.md#andersen-piterbarg-interest-rate-modeling`
 * - `docs/REFERENCES.md#hull-options-futures`
 */
export type FloatingRateFallback =
  | "error"
  | "spread_only"
  | {
      fixed_rate: DecimalWire;
    };
/**
 * Where overnight index floors/caps are applied for daily-compounded rates.
 */
export type OvernightIndexConstraintApplication = "daily" | "period";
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
 * Meaning of the emitted schedule relative to pricing and waterfall policy.
 */
export type CashflowRepresentation = "contractual" | "projected" | "placeholder" | "no_residual";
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
 * AssetPool-granularity policy for the structured-credit default engine.
 *
 * Selects whether each scenario realizes defaults name-by-name (finite-pool
 * copula simulation) or applies the closed-form LHP conditional default
 * probability uniformly to the pool.
 */
export type PoolGranularity = "per_name" | "large_homogeneous";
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
        [k: string]: unknown;
      };
    }
  | {
      floored_inverse: {
        /**
         * Minimum recovery rate floor.
         */
        floor: number;
        [k: string]: unknown;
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
        [k: string]: unknown;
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
        [k: string]: unknown;
      };
    }
  | {
      exponential: {
        /**
         * Exponential sensitivity (`beta`).
         */
        sensitivity: number;
        [k: string]: unknown;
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
        [k: string]: unknown;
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
  | "toggle";
/**
 * Toggle exercise model for PIK/cash decision.
 */
export type ToggleExerciseModel =
  | {
      threshold: ThresholdToggle;
    }
  | {
      stochastic: StochasticToggle;
    }
  | {
      optimal_exercise: OptimalToggle;
    };
/**
 * Direction for threshold comparison.
 */
export type ThresholdDirection = "above" | "below";
/**
 * Which credit metric drives the toggle decision.
 */
export type CreditStateVariable = "hazard_rate" | "distance_to_default" | "leverage";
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
 * | `Oas`              | CS01            | basis points         |
 * | `ImpliedVol`       | Vega            | vol points (1 = 1%)  |
 * | `BaseCorrelation`  | Correlation01   | correlation points   |
 */
export type BreakevenTarget = "z_spread" | "ytm" | "implied_vol" | "base_correlation" | "oas";
/**
 * Day basis used to convert annual analytic option theta into a per-day amount.
 *
 * Applied by the analytic-theta pricers (EquityOption, FxOption,
 * FxDigitalOption) through `metric_pricing_overrides.theta_day_basis`.
 */
export type ThetaDayBasis = "calendar_365" | "trading_252";
/**
 * Finite JSON number in the open interval `(0, 1)`.
 */
export type OpenUnitIntervalF64Wire = number;
/**
 * VaR calculation method.
 */
export type VarMethod = "full_revaluation" | "taylor_approximation";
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
 * What a bootstrap resamples from its historical series.
 */
export type ForecastBootstrapMode = "growth" | "diff";
/**
 * Direction of a Monte Carlo threshold breach test.
 */
export type BreachDirection = "above" | "below";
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
 * Exercise schedule convention for option models.
 */
export type ExerciseStyle = "european" | "american" | "bermudan";
/**
 * Whether a contractual spread is included in overnight daily compounding.
 *
 * ISDA-standard RFR coupons normally compound only the overnight index and add
 * any spread as simple interest after compounding. `Include` represents the
 * less common contract where the spread enters every daily compound factor.
 */
export type OvernightSpreadCompounding = "exclude" | "include";
/**
 * Type of interest rate option
 */
export type RateOptionType = "cap" | "floor" | "caplet" | "floorlet";
/**
 * Settlement type for options
 */
export type SettlementType = "physical" | "cash";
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
 * How capital-structure totals are converted into the reporting currency.
 *
 * Period-close conversion is the only supported policy. It must still be
 * chosen explicitly before instruments of more than one currency are
 * consolidated.
 */
export type CapitalFxPolicy = "period_end";
/**
 * Consequence of covenant breach
 */
export type CovenantConsequence =
  | "default"
  | {
      rate_increase: {
        /**
         * Increase in basis points
         */
        bp_increase: number;
      };
    }
  | {
      cash_sweep: {
        /**
         * Percentage of cash flow to sweep
         */
        sweep_percentage: number;
      };
    }
  | "block_distributions"
  | {
      require_collateral: {
        /**
         * Description of collateral requirement
         */
        description: string;
      };
    }
  | {
      accelerate_maturity: {
        /**
         * New accelerated maturity date
         */
        new_maturity: DateWire;
      };
    }
  | "draw_stop"
  | {
      cash_trap: {
        /**
         * Optional reserve account id in a waterfall; falls back to retained cash when omitted.
         */
        reserve_id?: string | null;
        /**
         * Fraction of distributable cash to trap, in `(0, 1]`. Defaults to `1.0`.
         */
        trap_percentage?: number;
      };
    };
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
 * Type of financial or operational covenant
 */
export type CovenantType =
  | {
      max_debt_to_ebitda: {
        /**
         * Maximum allowed ratio
         */
        threshold: number;
      };
    }
  | {
      min_interest_coverage: {
        /**
         * Minimum required ratio
         */
        threshold: number;
      };
    }
  | {
      min_fixed_charge_coverage: {
        /**
         * Minimum required coverage
         */
        threshold: number;
      };
    }
  | {
      max_total_leverage: {
        /**
         * Maximum allowed leverage
         */
        threshold: number;
      };
    }
  | {
      max_senior_leverage: {
        /**
         * Maximum allowed senior leverage
         */
        threshold: number;
      };
    }
  | {
      min_asset_coverage: {
        /**
         * Minimum required coverage
         */
        threshold: number;
      };
    }
  | {
      negative: {
        /**
         * Description of restriction
         */
        restriction: string;
      };
    }
  | {
      affirmative: {
        /**
         * Description of requirement
         */
        requirement: string;
      };
    }
  | {
      custom: {
        /**
         * Name of metric to test
         */
        metric: string;
        /**
         * Threshold test (min or max)
         */
        test: ThresholdTest;
      };
    }
  | {
      basket: {
        /**
         * Maximum allowed utilization of the basket
         */
        limit: number;
        /**
         * Basket identifier/metric name
         */
        name: string;
      };
    }
  | {
      min_dscr: {
        /**
         * Minimum required coverage
         */
        threshold: number;
      };
    }
  | {
      max_net_debt_to_ebitda: {
        /**
         * Maximum allowed ratio
         */
        threshold: number;
      };
    }
  | {
      max_capex: {
        /**
         * Maximum allowed capex amount
         */
        threshold: number;
      };
    }
  | {
      min_liquidity: {
        /**
         * Minimum required liquidity
         */
        threshold: number;
      };
    }
  | {
      max_ltv: {
        /**
         * Maximum allowed LTV ratio (decimal, e.g. `0.65` for 65%)
         */
        threshold: number;
      };
    }
  | {
      min_debt_yield: {
        /**
         * Minimum required debt yield (decimal, e.g. `0.09` for 9%)
         */
        threshold: number;
      };
    };
/**
 * Threshold test type (maximum or minimum bound)
 */
export type ThresholdTest =
  | {
      maximum: number;
    }
  | {
      minimum: number;
    };
/**
 * Whether a covenant is tested periodically or only upon an action.
 */
export type CovenantScope = "maintenance" | "incurrence";
/**
 * Piecewise-constant threshold schedule for covenants.
 *
 * Entries are stored sorted by date ascending. The effective threshold for a
 * test date is the last entry with date <= test_date. If no entry applies,
 * [`ThresholdSchedule::threshold_for`] returns `None`.
 */
export type ThresholdSchedule = [DateWire, number][];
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
 * Contractual coupon of a loan facility or note: a fixed all-in rate or a
 * floating index plus spread.
 *
 * Shared by the valuations term loan, revolving credit facility, asset-backed
 * facility and structured-credit tranche coupons.
 */
export type RateSpec =
  | {
      fixed: {
        /**
         * Annual rate as a decimal (`0.06` = 6%).
         */
        rate: number;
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
        [k: string]: unknown;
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
export type ImMethodology = "haircut" | "simm" | "schedule" | "internal_model" | "clearing_house";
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
 * Cash settlement annuity method for cash-settled swaptions.
 *
 * The trade confirmation or ISDA settlement matrix determines the method.
 * Modern EUR cash-settled swaptions use collateralized cash price; legacy
 * trades may retain par-yield or ISDA par-par terms.
 */
export type CashSettlementMethod = "collateralized_cash_price" | "par_yield" | "isda_par_par" | "zero_coupon";
/**
 * Option payoff direction used by analytical and numerical model engines.
 */
export type OptionType = "call" | "put";
/**
 * Volatility convention (Black lognormal or Bachelier normal) used to price
 * a swaption. Wire values: `black`, `normal`.
 */
export type VolatilityModel = "black" | "normal";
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
 * Category that groups related checks together.
 */
export type CheckCategory =
  | "accounting_identity"
  | "cross_statement_reconciliation"
  | "internal_consistency"
  | "credit_reasonableness"
  | "data_quality";
/**
 * Severity level for a check finding, ordered from least to most severe.
 */
export type CheckSeverity = "info" | "warning" | "error";
/**
 * Verdict of a check, or of a whole report, decided from every outcome
 * before any reporting filter is applied.
 */
export type CheckOutcome = "pass" | "fail" | "incomplete" | "unevaluated";
/**
 * How a formula check judges its formula.
 */
export type FormulaCheckMode = "predicate" | "residual";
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
 * Identifier for a Gregorian period like `2025Q1` or a fiscal period like
 * `FY2025W53`.
 */
export type PeriodId = string;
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
        value: ResultNumber;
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
export type ResultNumber = number | ("nan" | "inf" | "-inf");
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
/**
 * How one node's values combine over the source periods of a target period.
 */
export type RollupMethod = "sum" | "period_end" | "formula";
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
 * Numeric schema revision for contracts whose sole supported revision is v1.
 */
export type SchemaVersion = number;
/**
 * What a positive amount of a statement node means at the pricing boundary.
 *
 * Serialized as `"inflow_positive"` / `"outflow_magnitude"`.
 */
export type FlowSign = "inflow_positive" | "outflow_magnitude";
/**
 * The method tag of a forecast specification.
 */
export type ForecastMethod =
  | "forward_fill"
  | "growth_pct"
  | "curve_pct"
  | "normal"
  | "log_normal"
  | "override"
  | "time_series"
  | "seasonal"
  | "fade_to_target"
  | "mean_reverting"
  | "bootstrap";
/**
 * Unit type for metric values.
 */
export type UnitType = "percentage" | "currency" | "ratio" | "count" | "time_period";
/**
 * One named change to a financial model, applied atomically with the others in its batch.
 */
export type ModelEdit =
  | {
      edit: "add_node";
      /**
       * Complete node to add under its own `node_id`.
       */
      node: NodeSpec;
    }
  | {
      edit: "replace_node";
      /**
       * Complete replacement, stored in the original node's position.
       */
      node: NodeSpec;
    }
  | {
      edit: "remove_node";
      /**
       * Identifier of the node to remove.
       */
      node_id: Id;
    }
  | {
      /**
       * Date the observation was published. `None` clears a stored date.
       */
      availability_date?: DateWire | null;
      edit: "set_observation";
      /**
       * Node that takes the observation.
       */
      node_id: Id;
      /**
       * Period of the model timeline the observation belongs to.
       */
      period: string;
      /**
       * Finite scalar, or `Money` in the node's currency.
       */
      value: AmountOrScalar;
    }
  | {
      edit: "remove_observation";
      /**
       * Node that holds the observation.
       */
      node_id: Id;
      /**
       * Period whose observation is removed.
       */
      period: string;
    }
  | {
      edit: "set_formula";
      /**
       * Statements DSL formula text.
       */
      formula: string;
      /**
       * Node that takes the formula.
       */
      node_id: Id;
    }
  | {
      edit: "set_forecast";
      /**
       * Forecast method and parameters.
       */
      forecast: ForecastSpec;
      /**
       * Node that takes the forecast.
       */
      node_id: Id;
    }
  | {
      edit: "remove_forecast";
      /**
       * Node whose forecast is removed.
       */
      node_id: Id;
    }
  | {
      edit: "set_where";
      /**
       * Node the predicate masks.
       */
      node_id: Id;
      /**
       * Scalar DSL predicate.
       */
      predicate: string;
    }
  | {
      edit: "remove_where";
      /**
       * Node whose predicate is removed.
       */
      node_id: Id;
    };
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
 * Optional semantic hint for a column.
 */
export type TableColumnRole = "dimension" | "index" | "measure" | "attribute";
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
 * Which date of a half-open period `[start, end)` anchors its exported cell.
 *
 * Serialized and parsed as `"start"` / `"end"`. There is no default: every
 * dated export states its anchor.
 */
export type PeriodDateConvention = "start" | "end";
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
 * Ordering follows [`PeriodKind::rank`] (daily through annual). It is a
 * deterministic key order, not a chronology.
 */
export type PeriodKind = "daily" | "quarterly" | "monthly" | "weekly" | "semi_annual" | "annual";
/**
 * Numeric mode used for evaluation.
 */
export type StatementNumericMode = "float64";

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
 * One row of a normalization bridge.
 */
export interface AppliedAdjustment {
  /**
   * Target value through this adjustment: the period's `base_value` plus
   * the applied amounts of this and every earlier adjustment, in
   * declaration order. The last row's value equals the period's
   * `final_value`.
   */
  adjusted_value: AmountOrScalar;
  /**
   * ID of the adjustment
   */
  adjustment_id: string;
  /**
   * The value the cap was sized against, for a reference cap.
   */
  cap_base?: AmountOrScalar | null;
  /**
   * The non-negative limit on the adjustment's magnitude, when it has a
   * cap.
   */
  cap_limit?: AmountOrScalar | null;
  /**
   * The signed amount applied after any cap
   */
  capped_amount: AmountOrScalar;
  /**
   * Whether the cap reduced the amount
   */
  is_capped: boolean;
  /**
   * Name of the adjustment
   */
  name: string;
  /**
   * The signed amount before capping
   */
  raw_amount: AmountOrScalar;
}
/**
 * Applied aggregate headroom and haircut summary for one shared cap basket in
 * a single reporting period.
 */
export interface AppliedBasketCap {
  /**
   * Signed sum of member applied amounts after individual and basket caps.
   */
  applied_total: AmountOrScalar;
  /**
   * Identifier of the shared basket.
   */
  basket_id: string;
  /**
   * Value the basket cap was sized against, for a reference cap.
   */
  cap_base?: AmountOrScalar | null;
  /**
   * Non-negative aggregate limit on member adjustment magnitudes.
   */
  cap_limit: AmountOrScalar;
  /**
   * Non-negative magnitude haircut specifically imposed by this basket cap.
   */
  haircut: AmountOrScalar;
  /**
   * Whether this basket cap reduced at least one member adjustment.
   */
  is_capped: boolean;
  /**
   * Display name of the shared basket.
   */
  name: string;
  /**
   * Signed sum of member raw amounts before individual or basket caps.
   */
  raw_total: AmountOrScalar;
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
   * Accrual method for interest calculation between coupon dates.
   *
   * Determines how accrued interest is calculated:
   * - `Linear` (default): Simple interest interpolation (most bonds)
   * - `Compounded`: Actuarial accrual per ICMA Rule 251 (some European bonds)
   *
   * For inflation-linked bonds (TIPS, UK Linkers), use the dedicated
   * `InflationLinkedBond` instrument which handles index-ratio accrual.
   */
  accrual_method?: AccrualMethod;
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
   * Quote compounding of the z-spread (spread pricing, quote inversion
   * and CS01), stated independently of the coupon frequency (record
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
   * Whether accrual-period boundaries are business-day adjusted with
   * `business_day_convention`.
   *
   * - `false` (default, bond convention): accrual periods run between the
   *   unadjusted schedule anchors; only payment dates roll.
   * - `true` (swap convention, ISDA 2006 §4.10 / ARRC SOFR conventions):
   *   both accrual-period boundaries are rolled with `business_day_convention` before year
   *   fractions and overnight observation windows are computed. The swap
   *   presets ([`Self::usd_sofr_swap`], [`Self::eur_estr_swap`],
   *   [`Self::gbp_sonia_swap`], [`Self::jpy_tona_swap`]) set this to
   *   `true`.
   *
   * Serialized only when `true`, so existing wire payloads are unchanged.
   */
  adjust_accrual_dates?: boolean;
  /**
   * Business-day convention applied when rolling **payment dates** onto
   * valid business days.
   *
   * Accrual boundaries are left unadjusted (bond/ICMA convention) unless
   * [`Self::adjust_accrual_dates`] is `true`, in which case the same
   * convention also rolls both accrual-period boundaries (swap/ISDA 2006
   * §4.10 convention). Required: there is no default convention.
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Holiday calendar identifier used together with `business_day_convention`.
   *
   * Use `"weekends_only"` when only Saturday/Sunday adjustment is needed.
   */
  calendar_id: Id;
  /**
   * Coupon settlement behavior: cash, PIK, or an explicit split of the
   * coupon amount.
   */
  coupon_type?: CouponType;
  /**
   * Day-count convention used to convert each generated accrual period into a
   * year fraction.
   */
  day_count: DayCount;
  /**
   * Whether end-of-month rolling should be preserved when generating the
   * schedule.
   *
   * Incompatible with explicit IMM roll rules. With ACT/ACT ICMA, the
   * regular grid anchor must be month-end: maturity for front stubs, or
   * start for back stubs and schedules without stubs. An irregular opposite
   * endpoint remains supported.
   */
  end_of_month?: boolean;
  /**
   * Accrual and payment frequency used to generate the schedule boundaries.
   */
  frequency: Tenor;
  /**
   * Payment lag in business days after the adjusted accrual end date.
   */
  payment_lag_days?: number;
  /**
   * Coupon rate as a decimal (e.g., 0.05 for 5%). Uses Decimal for exact representation.
   */
  rate: DecimalWire;
  /**
   * Roll-date rule for schedule anchors (plain or standard IMM grid).
   *
   * [`RollRule::None`] (default) keeps plain tenor stepping.
   * [`RollRule::Imm`] rolls on IMM dates at `frequency` with `stub`;
   * See [`RollRule`].
   *
   * Serialized only when not `None`, so existing wire payloads are
   * unchanged.
   */
  roll_rule?: RollRule;
  /**
   * Stub-handling rule used when the start/end dates do not fit an exact
   * whole number of periods.
   */
  stub?: StubKind;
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
 * Floating coupon specification (composes FloatingRateSpec).
 *
 * Used by the cashflow builder for instruments with floating rate coupons.
 * Embeds the canonical `FloatingRateSpec` for rate projection and adds
 * coupon-specific settings like payment frequency and PIK behavior.
 */
export interface FloatingCouponSpec {
  /**
   * Whether accrual-period boundaries are business-day adjusted with
   * `business_day_convention`.
   *
   * - `false` (default, bond convention): accrual periods run between the
   *   unadjusted schedule anchors; only payment dates roll.
   * - `true` (swap convention, ISDA 2006 §4.10 / ARRC SOFR conventions):
   *   both accrual-period boundaries are rolled with `business_day_convention` before year
   *   fractions and overnight observation windows are computed. The swap
   *   presets ([`Self::usd_sofr_swap`], [`Self::eur_estr_swap`],
   *   [`Self::gbp_sonia_swap`], [`Self::jpy_tona_swap`]) set this to
   *   `true`.
   *
   * Serialized only when `true`, so existing wire payloads are unchanged.
   */
  adjust_accrual_dates?: boolean;
  /**
   * Business-day convention applied when rolling **payment dates** onto
   * valid business days.
   *
   * Accrual boundaries are left unadjusted (bond/ICMA convention) unless
   * [`Self::adjust_accrual_dates`] is `true`, in which case the same
   * convention also rolls both accrual-period boundaries (swap/ISDA 2006
   * §4.10 convention). Required: there is no default convention.
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Holiday calendar identifier used together with `business_day_convention`.
   *
   * Use `"weekends_only"` when only Saturday/Sunday adjustment is needed.
   */
  calendar_id: Id;
  /**
   * Coupon type (Cash/PIK/Split).
   */
  coupon_type?: CouponType;
  /**
   * Day-count convention used to convert each generated accrual period into a
   * year fraction.
   */
  day_count: DayCount;
  /**
   * Whether end-of-month rolling should be preserved when generating the
   * schedule.
   *
   * Incompatible with explicit IMM roll rules. With ACT/ACT ICMA, the
   * regular grid anchor must be month-end: maturity for front stubs, or
   * start for back stubs and schedules without stubs. An irregular opposite
   * endpoint remains supported.
   */
  end_of_month?: boolean;
  /**
   * Accrual and payment frequency used to generate the schedule boundaries.
   */
  frequency: Tenor;
  /**
   * Payment lag in business days after the adjusted accrual end date.
   */
  payment_lag_days?: number;
  /**
   * Floating rate specification (contains index, spread, floor, cap, etc).
   */
  rate_spec: FloatingRateSpec;
  /**
   * Roll-date rule for schedule anchors (plain or standard IMM grid).
   *
   * [`RollRule::None`] (default) keeps plain tenor stepping.
   * [`RollRule::Imm`] rolls on IMM dates at `frequency` with `stub`;
   * See [`RollRule`].
   *
   * Serialized only when not `None`, so existing wire payloads are
   * unchanged.
   */
  roll_rule?: RollRule;
  /**
   * Stub-handling rule used when the start/end dates do not fit an exact
   * whole number of periods.
   */
  stub?: StubKind;
}
/**
 * Canonical floating rate specification for all instruments.
 *
 * Used by bonds, swaps, credit facilities, and structured products.
 * All instruments should compose this type rather than defining their own
 * floating rate specifications.
 *
 * # Rate Calculation
 *
 * The all-in rate is computed as:
 * 1. Look up forward rate from `forward_curve_id` curve for the accrual period
 * 2. Apply `index_floor_bp` / `index_cap_bp` to the index rate (if specified),
 *    BEFORE adding spread
 * 3. Combine with `spread_bp` and `gearing`: `(index + spread) * gearing` by
 *    default, `index * gearing + spread` when `gearing_includes_spread` is false
 * 4. Apply `all_in_floor_bp` / `all_in_cap_bp` to the result (if specified),
 *    AFTER spread and gearing
 *
 * Default formula: `all_in_bounds(gearing * (index_bounds(index) + spread))`
 *
 * # Negative Rate Handling
 *
 * Negative index rates are supported and will flow through calculations
 * unless constrained by floors. For markets with negative rates (EUR, JPY, CHF):
 *
 * - Set `index_floor_bp: Some(0.0)` to floor the index at zero
 * - Set `all_in_floor_bp: Some(0.0)` to floor the total coupon at zero
 * - Omit floors to allow negative coupons (rare but valid in some structures)
 *
 * The implementation does not reject negative rates; the policy is controlled
 * by the floor configuration.
 *
 * # Seasoned Instruments (Historical Fixings)
 *
 * Historical fixings **are supported** via the `MarketContext`: store a
 * `ScalarTimeSeries` under the canonical id `FIXING:{index_id}` (see
 * `finstack_quant_core::market_data::fixings`) containing realized index
 * observations. Observation dates strictly before the valuation cutoff then
 * resolve from that series instead of the curve. The cutoff is the forward
 * curve base date under `build` and the valuation date under `build_as_of`:
 *
 * - **Overnight observations** (compounded/averaged paths) use exact-date
 *   lookup on the index's fixing business days. Weekend and holiday carry
 *   comes from each observation's accrual-day weight, so a missing required
 *   business-day fixing is an error rather than reuse of an older fixing.
 *   A partially seasoned compounding window mixes realized fixings and
 *   curve-projected forwards with identical `(rate, days)` weighting.
 * - **Term-rate resets** use exact-date lookup on the (business-day
 *   adjusted) reset date — a term rate fixes on a specific published date.
 *   The fixing is the index rate only; gearing/spread/floors/caps apply on
 *   top exactly as for projected rates.
 *
 * An observation exactly on the cutoff prefers a published same-day fixing
 * when the series has one, otherwise projects on the curve clock.
 *
 * The [`FloatingRateFallback`] policy applies when projection fails and never
 * fills a gap in a supplied fixing series (see its doc): `Error` (the
 * default) fails the build with a descriptive message naming the date,
 * index, and expected series id; `FixedRate(r)` uses `r` as the index rate
 * for the whole coupon; `SpreadOnly` projects spread-only.
 */
export interface FloatingRateSpec {
  /**
   * Cap on all-in rate in basis points (applied after spread and gearing).
   *
   * Example: all_in_cap_bp = Some(1000.0) ensures all-in rate <= 10%.
   */
  all_in_cap_bp?: DecimalWire | null;
  /**
   * Floor on all-in rate in basis points (Min Coupon).
   *
   * Applied to the final calculated rate after gearing and spread.
   */
  all_in_floor_bp?: DecimalWire | null;
  /**
   * How each accrual period's fixings combine into the period rate.
   *
   * An overnight variant (anything but `simple`) computes the period rate
   * from daily overnight fixings. `simple` projects one term forward over
   * the period. `None` leaves the choice to the instrument: pricers that
   * know the index resolve it from the rate-index convention registry, and
   * the bare cashflow builder treats it as `simple`.
   */
  compounding?: FloatingLegCompounding | null;
  /**
   * Policy when projecting a coupon fails; see [`FloatingRateFallback`]
   * for when it applies and what it replaces.
   *
   * Defaults to `Error`, which surfaces projection failures.
   * Set to `SpreadOnly` for spread-only projection, or `FixedRate(r)`
   * to use a fixed index rate.
   */
  fallback?: FloatingRateFallback;
  /**
   * Optional calendar for rate fixing (reset lag).
   *
   * If not provided, defaults to the coupon schedule calendar.
   */
  fixing_calendar_id?: Id | null;
  /**
   * Forward curve identifier (e.g., "USD-SOFR-3M", "EUR-EURIBOR-6M").
   */
  forward_curve_id: Id;
  /**
   * Gearing/leverage multiplier (default: 1.0), applied before the all-in
   * floor and cap; [`Self::gearing_includes_spread`] sets whether it also
   * scales the spread.
   *
   * Example: gearing = 2.0 with the default `gearing_includes_spread`
   * doubles `index + spread`.
   *
   * **Restriction:** gearing must be strictly positive (`gearing > 0`);
   * projection rejects zero or negative gearing, so inverse floaters
   * (negative gearing) are not currently expressible with this field.
   */
  gearing?: DecimalWire;
  /**
   * Whether gearing includes the spread (default: true).
   *
   * - `true`: `rate = (index + spread) * gearing`
   * - `false`: `rate = (index * gearing) + spread` (Affine model)
   */
  gearing_includes_spread?: boolean;
  /**
   * Cap on index rate in basis points (applied to index component).
   */
  index_cap_bp?: DecimalWire | null;
  /**
   * Floor on index rate in basis points (applied to index component).
   *
   * Example: index_floor_bp = Some(0.0) ensures index rate >= 0%.
   */
  index_floor_bp?: DecimalWire | null;
  /**
   * Contractual rate index used for historical observations in FIXING series.
   */
  index_id: Id;
  /**
   * Expected term-index tenor, checked against the resolved forward curve.
   *
   * The named forward curve is already the term index (for example a 3M
   * EURIBOR curve) and owns the quoted tenor. Projection is
   * `fwd.rate(reset_date)`, not a FRA-style average over
   * `[reset, reset + tenor]`. The builder and
   * [`RateSpec::rate_for_period`](crate::builder::RateSpec::rate_for_period)
   * reject schedules when it disagrees with the resolved curve's tenor by
   * more than 10%; the curve remains authoritative. Ignored for
   * overnight-compounded legs.
   */
  index_tenor?: Tenor | null;
  /**
   * Day-count basis for the overnight compounding denominator.
   *
   * This controls the annualization factor used when compounding daily
   * overnight fixings (e.g., 360 for SOFR/€STR/TONA, 365 for SONIA).
   * It is independent of the leg's accrual day count when set explicitly.
   *
   * When `None` and `compounding` is an overnight variant, the coupon
   * `schedule.day_count` is used if it is `Act360` or `Act365F`. Other
   * coupon day counts (for example `Thirty360`) error unless an explicit
   * `Act360` or `Act365F` basis is supplied. Ignored when
   * `compounding` is not an overnight variant.
   */
  overnight_basis?: DayCount | null;
  /**
   * Index floor/cap application policy for overnight-compounded coupons.
   *
   * With changing principal, the builder retains daily compounded-rate
   * increments. Any bound applied to the final period index or all-in
   * rate contributes a uniform annual-rate adjustment over the coupon's
   * contractual accrual time; interim cumulative prefixes are not bounded.
   */
  overnight_index_constraints?: OvernightIndexConstraintApplication;
  /**
   * Index reset cadence, for instruments that reset inside a payment period.
   *
   * The bare cashflow builder does not read it: it observes one term fixing
   * at each coupon period's accrual start, with the configured reset lag,
   * and overnight methods observe their compiled daily fixing schedule. The
   * revolving credit facility builds its intra-period reset grid from it.
   */
  reset_frequency: Tenor;
  /**
   * Reset lag in business days (e.g., 2 for T-2 SOFR convention).
   */
  reset_lag_days?: number;
  /**
   * Spread/margin over index in basis points. Uses Decimal for exact representation.
   */
  spread_bp: DecimalWire;
}
/**
 * Step-up/step-down coupon specification.
 *
 * Defines a coupon that changes rate at specified dates, commonly used
 * in bank capital instruments (AT1/Tier 2) and some agency bonds.
 *
 * The rate for each coupon period is determined by the last step date
 * that falls on or before the period start date. If no step has occurred,
 * the initial rate is used.
 */
export interface StepUpCouponSpec {
  /**
   * Whether accrual-period boundaries are business-day adjusted with
   * `business_day_convention`.
   *
   * - `false` (default, bond convention): accrual periods run between the
   *   unadjusted schedule anchors; only payment dates roll.
   * - `true` (swap convention, ISDA 2006 §4.10 / ARRC SOFR conventions):
   *   both accrual-period boundaries are rolled with `business_day_convention` before year
   *   fractions and overnight observation windows are computed. The swap
   *   presets ([`Self::usd_sofr_swap`], [`Self::eur_estr_swap`],
   *   [`Self::gbp_sonia_swap`], [`Self::jpy_tona_swap`]) set this to
   *   `true`.
   *
   * Serialized only when `true`, so existing wire payloads are unchanged.
   */
  adjust_accrual_dates?: boolean;
  /**
   * Business-day convention applied when rolling **payment dates** onto
   * valid business days.
   *
   * Accrual boundaries are left unadjusted (bond/ICMA convention) unless
   * [`Self::adjust_accrual_dates`] is `true`, in which case the same
   * convention also rolls both accrual-period boundaries (swap/ISDA 2006
   * §4.10 convention). Required: there is no default convention.
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Holiday calendar identifier used together with `business_day_convention`.
   *
   * Use `"weekends_only"` when only Saturday/Sunday adjustment is needed.
   */
  calendar_id: Id;
  /**
   * Coupon type (Cash/PIK/Split).
   */
  coupon_type?: CouponType;
  /**
   * Day-count convention used to convert each generated accrual period into a
   * year fraction.
   */
  day_count: DayCount;
  /**
   * Whether end-of-month rolling should be preserved when generating the
   * schedule.
   *
   * Incompatible with explicit IMM roll rules. With ACT/ACT ICMA, the
   * regular grid anchor must be month-end: maturity for front stubs, or
   * start for back stubs and schedules without stubs. An irregular opposite
   * endpoint remains supported.
   */
  end_of_month?: boolean;
  /**
   * Accrual and payment frequency used to generate the schedule boundaries.
   */
  frequency: Tenor;
  /**
   * Initial coupon rate (annual, decimal). Used until the first step date.
   */
  initial_rate: DecimalWire;
  /**
   * Payment lag in business days after the adjusted accrual end date.
   */
  payment_lag_days?: number;
  /**
   * Roll-date rule for schedule anchors (plain or standard IMM grid).
   *
   * [`RollRule::None`] (default) keeps plain tenor stepping.
   * [`RollRule::Imm`] rolls on IMM dates at `frequency` with `stub`;
   * See [`RollRule`].
   *
   * Serialized only when not `None`, so existing wire payloads are
   * unchanged.
   */
  roll_rule?: RollRule;
  /**
   * Step schedule: (effective_date, new_rate). Must be sorted by date.
   * Each entry sets the rate from that date forward until the next step.
   *
   * **Date convention:** `effective_date` is compared against each
   * accrual period's *unadjusted* `accrual_start`. Specify dates as
   * unadjusted accrual-period boundaries (typically the issue date plus
   * integer multiples of `frequency`); business-day adjustment is not
   * applied here. The rate is set at accrual start (per market
   * convention for step-up bonds).
   */
  step_schedule: [DateWire, DecimalWire][];
  /**
   * Stub-handling rule used when the start/end dates do not fit an exact
   * whole number of periods.
   */
  stub?: StubKind;
}
/**
 * Cashflow schedule output from the composable builder.
 *
 * Contains ordered cashflows plus notional and a representative `DayCount`.
 * Methods provide convenient accessors commonly used by pricing and analysis.
 */
export interface CashFlowSchedule {
  /**
   * Day count convention for interest calculations
   */
  day_count: DayCount;
  /**
   * Ordered cashflows (coupons, principal payments, fees)
   */
  flows: CashFlow[];
  /**
   * Additional metadata (calendars, facility limits)
   */
  meta: CashFlowMeta;
  /**
   * Notional schedule (constant or amortizing)
   */
  notional: Notional;
}
/**
 * A single dated cash-flow (payment or reset).
 *
 * Represents a monetary flow at a specific date with metadata
 * for proper classification and risk calculation.
 *
 * Deserialization validates the row (record CORE-CONVENTIONS-015 #10), so no
 * wire format can create an invalid cashflow.
 */
export interface CashFlow {
  /**
   * Optional contractual accrual metadata owned by this flow.
   */
  accrual?: CashFlowAccrual | null;
  /**
   * Accrual factor used for coupon amount and sensitivity.
   */
  accrual_factor: number;
  /**
   * Monetary amount including its currency.
   */
  amount: Money;
  /**
   * Payment date (or payment date for principal/fee, or reset date for `CFKind::Floating`).
   */
  date: DateWire;
  /**
   * Category/kind of cash-flow.
   */
  kind: CFKind;
  /**
   * Economic date of the principal movement, independent of cash payment.
   * Required with `principal_delta` on every principal-like row and absent
   * otherwise; there is no payment-date fallback. PIK and write-down rows
   * are dated at it (record CORE-CONVENTIONS-015 #6).
   */
  principal_date?: DateWire | null;
  /**
   * Explicit change in outstanding principal, in the cashflow currency.
   * Positive increases outstanding. Required on every principal-like row
   * (zero included) and absent on every other kind; nothing is inferred
   * from the amount or kind (record CORE-CONVENTIONS-015 #4, #5).
   */
  principal_delta?: Money | null;
  /**
   * Effective rate used to calculate this cashflow (None if not rate-based or unknown).
   *
   * For interest/fees: the annual rate used in the calculation
   * For notional/amortization/PIK: typically None
   *
   * This is stored at cashflow creation time when available.
   * For instruments with intra-period events (e.g., revolving credit with draws/repays),
   * this may represent a time-weighted average rate across sub-periods.
   * Serialization rejects non-finite rates instead of encoding them as absent.
   */
  rate?: number | null;
  /**
   * Optional index reset date (for floating coupons).
   */
  reset_date?: DateWire | null;
}
/**
 * Contractual accrual metadata attached to one cashflow.
 *
 * Deserialization validates the slice (record CORE-CONVENTIONS-015 #10).
 */
export interface CashFlowAccrual {
  /**
   * The complete day-count context the accrual factor was calculated with
   * (record CORE-CONVENTIONS-015 #7): the calendar for calendar-dependent
   * conventions (BUS/252 requires it; joint calendars use `+`), the coupon
   * frequency and the regular ICMA reference period or full ACT/365L coupon
   * bounds (`coupon_period`, retained for every subinterval of that
   * coupon), and whether `end` is the instrument termination date for the
   * 30E/360 ISDA February exception (`None` is unspecified, which that
   * convention rejects).
   */
  context: DayCountContextState;
  /**
   * Day-count convention used for the accrual factor.
   */
  day_count: DayCount;
  /**
   * Contractual accrual-period end date.
   */
  end: DateWire;
  /**
   * Consecutive nominal boundaries for a coupon spanning multiple ICMA reference periods.
   */
  nominal_dates?: DateWire[];
  /**
   * Projected index rate before spread, gearing, caps, or floors.
   * Serialization rejects non-finite rates instead of encoding them as absent.
   */
  projected_index_rate?: number | null;
  /**
   * Contractual accrual-period start date.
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
 * Metadata shared by an entire cashflow schedule.
 *
 * Carries the representation tag, the issue and maturity dates, projected
 * fixings for time rolls, and two informational fields (`calendar_ids`,
 * `commitment`) that no Rust engine reads.
 */
export interface CashFlowMeta {
  /**
   * Holiday calendar IDs used for schedule adjustments.
   *
   * Informational: carried through merge and host views, but no Rust
   * engine reads it; accrual uses each flow's `accrual.calendar_id`.
   */
  calendar_ids: string[];
  /**
   * Total facility commitment for revolving and delayed-draw facilities;
   * `None` for instruments without one.
   *
   * Informational: carried through merge and host views, but no Rust
   * engine reads it.
   */
  commitment?: Money | null;
  /**
   * Issue date of the instrument.
   *
   * Required by accrual and by `outstanding_by_date` /
   * `outstanding_at_dates`, which return an error when it is missing rather
   * than infer the first coupon period start from flow dates. `validate`
   * and the public lifecycle normalization instead fall back to the first
   * flow date to locate the issue funding row. Merging schedules keeps it
   * only when every input carries the same date.
   */
  issue_date?: DateWire | null;
  /**
   * Contractual maturity date, distinct from an adjusted final payment date.
   */
  maturity?: DateWire | null;
  /**
   * Raw index observations used by projected floating coupons, before spread,
   * gearing, caps and floors; retained for deterministic time-roll fixings.
   */
  projected_fixings?: ProjectedFixing[];
  /**
   * Meaning of the schedule relative to waterfall policy.
   */
  representation?: CashflowRepresentation;
}
/**
 * One raw index observation needed by a projected floating coupon.
 */
export interface ProjectedFixing {
  /**
   * Contractual index observation date, after fixing-calendar adjustments.
   */
  date: DateWire;
  /**
   * Canonical market-series identifier, including the `FIXING:` prefix.
   */
  series_id: string;
  /**
   * Raw observed quantity in the index convention: annualized decimal rate
   * before spread/gearing/caps/floors for rates, or quote currency per base
   * currency for an FX fixing series. The series identifier fixes orientation.
   * `None` records an observation for which the coupon's fallback policy
   * masked a missing projection dependency; a time roll must supply an
   * existing fixing or fail explicitly when crossing that date. Serialization
   * rejects non-finite values so they cannot be mistaken for an unavailable fixing.
   */
  value?: number | null;
}
/**
 * Notional amount with an optional amortisation rule.
 *
 * Combines initial principal with amortization behavior for complete
 * notional lifecycle management.
 */
export interface Notional {
  /**
   * Amortisation rule applied after each period.
   */
  amort: AmortizationSpec;
  /**
   * Initial principal amount outstanding at leg inception.
   */
  initial: Money;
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
   * Quoted OAS (option-adjusted spread) in decimal.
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
   */
  call_friction_cents?: number | null;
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
   * `None` and `0.0` both mean no reversion. Capped by
   * [`KAPPA_MAX`](finstack_quant_models::trees::two_factor_rates_credit::KAPPA_MAX),
   * above which the binomial lattice's conditional variance collapses far
   * enough to distort option values. Requires `credit_curve_id`.
   *
   * Note that mean reversion narrows the feasible correlation range: it
   * skews the per-node marginal transition probabilities away from ½, and
   * two Bernoulli marginals admit only correlations inside their Fréchet
   * bounds. At `KAPPA_MAX` on both factors over a five-year lattice the
   * feasible `|ρ|` can fall to around `0.12`. Calibration rejects an
   * unattainable correlation and reports the lattice-wide maximum, which is
   * also available up front from
   * [`RatesCreditTree::max_feasible_correlation`](finstack_quant_models::trees::two_factor_rates_credit::RatesCreditTree::max_feasible_correlation).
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
   * Companion to [`Self::hw1f_sigma`]. The two values must be supplied
   * together unless the market context contains a complete pre-fitted
   * scalar pair or volatility schedule. Typical values: 0.01–0.10.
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
   * This override is valid only with [`Self::hw1f_mean_reversion`]. Pricing
   * requires a complete, positive, finite parameter pair (or a complete
   * pre-fitted pair/schedule in the market context), except for the
   * explicit zero the bond lattices accept (below); partial inputs are
   * rejected and no volatility surface is queried.
   *
   * This is the only short-rate volatility input of both bond lattices:
   * the rates-only Hull-White tree (callable bond without
   * `credit_curve_id`) and the **rates-credit** callable path. Neither
   * reads `implied_volatility`, which is an option quote; the rates-credit
   * path rejects it outright. On both bond lattices an explicit `0.0`
   * selects deterministic rates (the rates-only tree still requires a
   * positive `hw1f_mean_reversion`); it is the only rates-only setting
   * that prices floating coupons. The rates-credit mean reversion is
   * additionally capped by
   * [`KAPPA_MAX`](finstack_quant_models::trees::two_factor_rates_credit::KAPPA_MAX);
   * Hull-White trees on other paths keep their own wider range.
   */
  hw1f_sigma?: number | null;
  /**
   * Optional piecewise-constant Hull-White short-rate volatility schedule.
   *
   * When supplied, this replaces the scalar [`Self::hw1f_sigma`] override.
   * The schedule is left-continuous, starts at time zero, and carries
   * absolute annual short-rate volatilities.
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
   * Engines that support adaptive sampling may stop before `mc_paths` after
   * their minimum sample count when this positive finite target is reached.
   * The rates-credit bond engine always consumes its fixed estimator budget
   * and validates this target against the final 95% confidence interval.
   */
  mc_target_ci_half_width?: number | null;
  /**
   * Quote compounding convention for OAS inputs and outputs.
   *
   * The OAS is added to each short rate on this basis: a semiannual
   * (`{"periodic": 2}`) OAS discounts at `1 + (z + oas) / 2` per half
   * year, the bond-equivalent convention of the Bloomberg OAS screen.
   */
  oas_quote_compounding?: Compounding;
  /**
   * Instantaneous correlation between the short-rate and hazard-rate
   * shocks on the rates-credit lattice, in `[-1, 1]`.
   *
   * `None` and `0.0` both mean independent factors. A non-zero value is
   * only meaningful when **both** factor volatilities are positive;
   * otherwise it is rejected as an inert input rather than ignored.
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
   * Pool-granularity policy for structured-credit copula default models.
   *
   * When set, overrides the default
   * [`PoolGranularity::PerName`]
   * finite-pool simulation. Pass
   * `PoolGranularity::LargeHomogeneous` to opt into the closed-form LHP
   * fast-path for genuinely granular pools. Ignored by non-copula default
   * models and by non-structured-credit instruments.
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
   * Maximum node evaluations per dated equity or commodity tree. The owner default is 10,000,000.
   */
  tree_node_budget?: number | null;
  /**
   * Tree step count; dated equity and commodity lattices treat this as the minimum target for exact event alignment.
   */
  tree_steps?: number | null;
  /**
   * Volatility surface extrapolation policy when `implied_volatility` is not set.
   */
  vol_surface_extrapolation?: VolSurfaceExtrapolation;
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
 * Configuration for Monte Carlo PIK bond pricing.
 */
export interface MertonMcConfig {
  /**
   * Barrier-crossing policy used for `MertonBarrierType::FirstPassage`.
   *
   * Default: `BrownianBridge` when the Merton model uses `FirstPassage`,
   * otherwise `Discrete`.
   */
  barrier_crossing: BarrierCrossing;
  /**
   * Optional market-calibration specification.
   *
   * When set, the pricer first calibrates a structural parameter
   * (barrier or asset vol) to match a market quote using low-path MC
   * with common random numbers, then re-prices with full paths.
   */
  calibration?: MertonMcCalibrationSpec | null;
  /**
   * Pre-computed discount factors for term-structure cashflow discounting.
   *
   * Each entry is `(year_fraction, discount_factor)`, sorted by time.
   * When set, cashflows are discounted using log-linear interpolation of
   * these factors instead of the flat `discount_rate`. The flat rate is
   * still used for the Merton risk-neutral drift.
   */
  cashflow_dfs?: [number, number][] | null;
  /**
   * Optional dynamic (notional-dependent) recovery rate model.
   *
   * Recovery on default is evaluated pathwise as
   * `DynamicRecoverySpec::recovery_at_notional(N(τ))`, which hard-clamps
   * the result to `[0, base_recovery]`. The clamp introduces a small kink
   * in recovery as a function of the accreted notional; paths far into
   * the clamped region all contribute the same (floored/capped) recovery.
   * No smoothed (e.g. logistic) recovery rule is applied.
   */
  dynamic_recovery?: DynamicRecoverySpec | null;
  /**
   * Optional endogenous (leverage-dependent) hazard rate model.
   */
  endogenous_hazard?: EndogenousHazardSpec | null;
  /**
   * Merton structural credit model.
   */
  merton: MertonModel;
  /**
   * PIK schedule controlling per-coupon cash/PIK/toggle behavior.
   */
  pik_schedule: PikSchedule;
  /**
   * Recovery on default as a decimal fraction in `[0, 1]`.
   *
   * `dynamic_recovery`, when set, takes precedence over this flat rate.
   */
  recovery_rate: number;
  /**
   * Time steps per year for the simulation grid.
   */
  steps_per_year: number;
  /**
   * Optional toggle exercise model for PIK/cash coupon decisions.
   * Active only for coupon dates where [`PikSchedule`] resolves to
   * [`PikMode::Toggle`].
   */
  toggle_model?: ToggleExerciseModel | null;
}
/**
 * Calibration settings for MC-to-market matching.
 *
 * When set on [`MertonMcConfig::calibration`], the pricer runs a low-path
 * bisection to solve for a structural parameter so that the cash base-case
 * MC price matches the target market quote, then re-prices with full paths.
 */
export interface MertonMcCalibrationSpec {
  /**
   * Search bracket for the calibrated parameter (low, high).
   * When `None`, auto-brackets based on the calibration parameter type.
   *
   * @minItems 2
   * @maxItems 2
   */
  bracket?: [number, number] | null;
  /**
   * Number of independent MC estimators used during calibration iterations (low paths).
   */
  low_paths: number;
  /**
   * Maximum bisection iterations.
   */
  max_iterations: number;
  /**
   * Which structural parameter to solve for.
   */
  parameter: CalibrationParameter;
  /**
   * Optional seed override used for the calibration run.
   */
  seed?: number | null;
  /**
   * Target market quote to match (interpreted at quote/settlement date).
   */
  target: BondQuoteInput;
  /**
   * Absolute tolerance on the **PV residual** (currency units at `as_of`).
   */
  tolerance_pv: number;
}
/**
 * Specification for dynamic (notional-dependent) recovery rate.
 *
 * Models the relationship between the accreted notional and the recovery
 * rate in default. As PIK accrual increases the notional relative to the
 * original base, recovery declines according to the chosen [`DynamicRecoveryModel`].
 * Deserialization enforces the same parameter invariants as the constructors.
 */
export interface DynamicRecoverySpec {
  /**
   * Base (reference) notional `N_0`.
   */
  base_notional: number;
  /**
   * Base (reference) recovery rate `R_0`.
   */
  base_recovery: number;
  /**
   * Recovery model governing the notional-to-recovery mapping.
   */
  model: DynamicRecoveryModel;
}
/**
 * Specification for endogenous (leverage-dependent) hazard rate.
 *
 * Models the relationship between a firm's leverage and its instantaneous
 * hazard rate, enabling a feedback loop where PIK accrual increases the
 * notional (and hence leverage), which drives the hazard rate higher.
 * Deserialization validates the parameters and rejects incomplete or
 * inconsistent tabular calibrations before they can be evaluated.
 */
export interface EndogenousHazardSpec {
  /**
   * Base (reference) hazard rate `lambda_0`.
   */
  base_hazard_rate: number;
  /**
   * Base (reference) leverage level `L_0`.
   */
  base_leverage: number;
  /**
   * Mapping function from leverage to hazard rate.
   */
  leverage_hazard_map: LeverageHazardMap;
}
/**
 * Merton structural credit model.
 *
 * Models a firm's equity as a call option on its assets, where default
 * occurs when asset value falls below the debt barrier.
 *
 * # Fields
 *
 * - `asset_value` (V_0): Current market value of the firm's assets.
 * - `asset_vol` (sigma_V): Annualized volatility of asset returns.
 * - `debt_barrier` (B): Face value of debt / default point.
 * - `risk_free_rate` (r): Continuous risk-free rate.
 * - `payout_rate` (q): Continuous dividend / payout yield on assets.
 * - `barrier_type`: Terminal or first-passage barrier monitoring.
 * - `dynamics`: Asset return dynamics specification.
 *
 * # Wire format
 *
 * Deserialization is routed through [`MertonModel::new`] via
 * `RawMertonModel`, so a model loaded from JSON satisfies exactly the same
 * invariants as one built in Rust. Unknown fields are rejected.
 */
export interface MertonModel {
  /**
   * Current firm asset value `V_0`, in the issuer's reporting currency.
   * Strictly positive.
   */
  asset_value: number;
  /**
   * Asset volatility `sigma_V`, annualized and expressed as a decimal
   * fraction (`0.25` is 25%). Strictly positive.
   */
  asset_vol: number;
  /**
   * Whether default is tested only at maturity or continuously over the
   * life of the debt.
   */
  barrier_type: MertonBarrierType;
  /**
   * Default barrier `B`, the debt face value the asset value is compared
   * against. Strictly positive and in the same currency as `asset_value`.
   */
  debt_barrier: number;
  /**
   * Stochastic process governing the asset value.
   */
  dynamics: AssetDynamics;
  /**
   * Continuous payout (dividend) rate on assets, as a decimal fraction.
   * Reduces the drift of the asset process under the risk-neutral measure.
   */
  payout_rate: number;
  /**
   * Continuously compounded risk-free rate `r`, as a decimal fraction.
   */
  risk_free_rate: number;
}
/**
 * Hard threshold toggle configuration.
 */
export interface ThresholdToggle {
  /**
   * Direction for comparison.
   */
  direction: ThresholdDirection;
  /**
   * Credit metric to observe.
   */
  state_variable: CreditStateVariable;
  /**
   * Threshold value.
   */
  threshold: number;
  [k: string]: unknown;
}
/**
 * Stochastic (sigmoid) toggle configuration.
 */
export interface StochasticToggle {
  /**
   * Intercept of the logistic function: `P(PIK) = 1 / (1 + exp(-(intercept + sensitivity * state)))`.
   */
  intercept: number;
  /**
   * Sensitivity (slope) of the logistic function with respect to the state variable.
   */
  sensitivity: number;
  /**
   * Credit metric to observe.
   */
  state_variable: CreditStateVariable;
  [k: string]: unknown;
}
/**
 * Optimal toggle configuration using nested Monte Carlo simulation.
 *
 * At each coupon date the toggle runs a small nested MC to estimate the
 * equity value (call-option payoff on the firm's assets) under two
 * scenarios:
 *
 * 1. **Cash** – the firm pays out the coupon, reducing asset value by
 *    the coupon amount while notional stays unchanged.
 * 2. **PIK** – the coupon accretes to notional (no cash outflow), so
 *    asset value is preserved but the default barrier rises.
 *
 * PIK is elected when the estimated equity value under PIK exceeds
 * that under cash.  The nested simulation uses a simple GBM forward
 * evolution of asset value with a first-passage barrier check.
 */
export interface OptimalToggle {
  /**
   * Annualised asset volatility for the nested GBM simulation.
   */
  asset_vol: number;
  /**
   * Forward-looking horizon in years for the nested simulation (e.g. 1.0).
   */
  horizon: number;
  /**
   * Number of nested Monte Carlo paths for continuation value estimation.
   * Recommended range: 100–500.
   */
  nested_paths: number;
  /**
   * Risk-free rate (continuous) used as drift in the nested simulation.
   */
  risk_free_rate: number;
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
   * Confidence level (e.g., 0.95 for 95% VaR, 0.99 for 99% VaR)
   */
  confidence_level?: OpenUnitIntervalF64Wire;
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
 * Guaranteed minimum-return call protection on a bond or loan.
 *
 * Attaching this spec declares that on any early issuer-called or prepaid
 * redemption within the protection window, the redemption price will be
 * floored so the investor's realized return meets the target. This is the
 * standard private-credit loan model (often called a "prepayment premium" or
 * "call protection" in credit agreements). The floor is anchored at the issue
 * date and issue price `V0`. The spec is lowered into a concrete call schedule
 * deterministically or evaluated path by path by the rates-credit LSMC engine.
 *
 * **Call-protection only**: the floor applies to EARLY issuer redemptions
 * within the [`ProtectionWindow`] and never at maturity. The held-to-maturity
 * path is unfloored. Use [`finstack_quant_valuations_core::metrics::MetricId::MoicToWorst`] /
 * [`finstack_quant_valuations_core::metrics::MetricId::XirrToWorst`] to see the honest worst-case
 * return across all paths including the unfloored maturity path.
 *
 * # Mathematical Foundation
 *
 * Let:
 * - `V0` = invested capital (issue price).
 * - `t` = early-redemption date.
 * - `cash_through(t)` = sum of positive cashflows received by the holder in
 *   the half-open interval `(issue, t]` (coupons and amortization; excludes
 *   the redemption itself).
 * - `yf(a, b)` = year fraction from date `a` to date `b` under `Act/365F`.
 *
 * **MOIC floor** — minimum money-on-invested-capital multiple `m`:
 *
 * ```text
 * dirty_required(t) = m · V0 − cash_through(t)
 * ```
 *
 * The clean redemption amount is `dirty_required(t) − accrued(t)`, floored by
 * the contractual clean call amount and par. The exercise engine adds
 * `accrued(t)` exactly once, so the holder's total cash meets the target when
 * the return floor binds.
 *
 * **XIRR floor** — minimum annualized IRR `r`:
 *
 * ```text
 * dirty_required(t) = (1 + r)^yf(issue, t)
 *                     · (V0 − Σ_{q ≤ t} coupon_q / (1 + r)^yf(issue, q))
 * ```
 *
 * The day-count convention for `yf` defaults to `Act/365F`, matching
 * [`finstack_quant_core::cashflow::xirr`] so the verification metrics
 * reproduce the floor target exactly.
 *
 * For both floors, accrued interest is subtracted before the clean redemption
 * is clamped at par and divided by outstanding notional. Accrued is added once
 * to the exercise proceeds by the pricing kernel.
 *
 * # Pricing behavior
 *
 * - Deterministic pricing produces a daily concrete call schedule.
 * - Stochastic factors use pathwise cash and PIK state in the bond LSMC engine,
 *   including term-reset and overnight floating coupons.
 * - Contractual make-whole calls compose with the floor: every issuer exercise
 *   amount is the greater of the return floor and that call's effective amount.
 * - **`min_moic` / `min_xirr` shortcuts** set
 *   [`ProtectionWindow::Full`] (prepayable across the bond's entire life).
 *   Narrow the window via [`ReturnFloorSpec::window`] if a no-call period
 *   applies.
 *
 * # Invariants
 *
 * - MOIC multiple must be positive (`> 0`).
 * - XIRR rate must be finite and greater than `-1` (i.e., `-100%`).
 * - A [`ProtectionWindow::Between`] window must have `start < end`.
 *
 * # References
 *
 * - **MOIC**: Standard private-equity and private-credit return metric.
 *   MOIC = total distributions / invested capital. See e.g. Rosenbaum, J. &
 *   Pearl, J. (2013). *Investment Banking: Valuation, Leveraged Buyouts, and
 *   Mergers & Acquisitions* (2nd ed.). Wiley Finance. `docs/REFERENCES.md#rosenbaum-pearl-2020`
 * - **XIRR / IRR**: Internal rate of return. See Brealey, R. A., Myers, S.
 *   C. & Allen, F. (2023). *Principles of Corporate Finance* (14th ed.).
 *   McGraw-Hill. Chapter 5 ("Net Present Value and Other Investment Criteria").
 * - **Call-protection / prepayment premiums**: Standard private-credit
 *   agreement term. LSTA (Loan Syndications and Trading Association).
 *   *The Handbook of Loan Syndications and Trading* (2nd ed.). Chapter on
 *   loan documentation and call protection.
 * - **Act/365F day count**: ISDA 2006 Definitions, Section 4.16(f). `docs/REFERENCES.md#isda-2006-definitions`
 */
export interface ReturnFloorSpec {
  /**
   * Issue price = invested capital `V0` (amount funded at issue). Default: par.
   */
  issue_price?: IssuePrice;
  /**
   * Which return metric is guaranteed, and its target.
   */
  kind: ReturnFloorKind;
  /**
   * Protection window. Default: [`ProtectionWindow::Full`].
   */
  window?: ProtectionWindow;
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
 * Parameters of [`ForecastSpec::Bootstrap`].
 */
export interface BootstrapParams {
  /**
   * At least 2 observations in the line's base units, oldest first.
   */
  historical: number[];
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * What to resample; defaults to growth rates.
   */
  mode: ForecastBootstrapMode;
  /**
   * Random seed; the same seed reproduces the same path.
   */
  seed: string;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
}
/**
 * Parameters of a method with only the cross-cutting bounds.
 */
export interface BoundsParams {
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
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
 * Interest rate option instrument.
 *
 * # Pre-1.0 API evolution
 *
 * Compounded-RFR contractual terms and contractual spread are typed public
 * fields. Adding them is intentionally source-breaking for downstream exhaustive
 * struct literals; canonical constructors and the generated builder retain
 * backward-compatible defaults. Prefer those construction APIs for forward
 * compatibility.
 */
export interface CapFloor {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Schedule business day convention
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional holiday calendar identifier for schedule and roll conventions
   */
  calendar_id?: Id | null;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Discount curve identifier
   */
  discount_curve_id: Id;
  /**
   * Exercise style (defaults to European; caps/floors are virtually always European)
   */
  exercise_style?: ExerciseStyle;
  /**
   * Forward curve identifier
   */
  forward_curve_id: Id;
  /**
   * Payment frequency for caps/floors
   */
  frequency: Tenor;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * End date of underlying period
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Optional compounded-overnight coupon terms.
   *
   * `None` preserves the legacy term-index/simple-forward caplet contract.
   * Set this explicitly for caps on compounded SOFR, SONIA, €STR, or another
   * overnight RFR coupon.
   */
  overnight_coupon?: OvernightCouponConvention | null;
  /**
   * Optional dated premium paid by the cap/floor holder.
   *
   * A positive amount is an outflow from the holder and reduces NPV while
   * the payment date is strictly after `as_of`. The premium currency must
   * match the notional currency.
   *
   * @minItems 2
   * @maxItems 2
   */
  premium?: [DateWire, Money] | null;
  /**
   * Option type
   */
  rate_option_type: RateOptionType;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement type (defaults to Cash; caps/floors are virtually always cash-settled)
   */
  settlement?: SettlementType;
  /**
   * Contractual margin added to the referenced rate, in basis points (10 = 10bp).
   *
   * Term-index coupons add this spread after projecting the index. For
   * overnight coupons, [`OvernightSpreadCompounding`] determines whether it
   * is added after compounding or included in every daily factor.
   */
  spread_bp?: DecimalWire;
  /**
   * Start date of underlying period
   */
  start_date: DateWire;
  /**
   * Strike (as decimal, e.g., 0.05 for 5%)
   */
  strike: DecimalWire;
  /**
   * Schedule stub convention
   */
  stub?: StubKind;
  /**
   * Displacement shift for shifted-lognormal pricing (default: 0.0 = no shift).
   *
   * When `vol_type = ShiftedLognormal`, rates and strikes are shifted by this amount:
   * `F' = F + vol_shift`, `K' = K + vol_shift`.
   *
   * Typical values are 0.01–0.03 (1%–3%) to push rates into positive territory
   * in low-rate environments. A shift of 0.0 is equivalent to plain lognormal.
   *
   * **Validation**: Must be ≥ 0.0. The shifted forward `F + vol_shift` must be
   * positive for the Black model to be well-defined.
   */
  vol_shift?: number;
  /**
   * Volatility surface identifier
   */
  vol_surface_id: Id;
  /**
   * Volatility type convention (lognormal/Black or normal/Bachelier).
   *
   * **Critical**: This must match the convention of your vol surface data.
   * Using lognormal vol with a normal surface (or vice versa) will produce
   * incorrect prices.
   *
   * - `Auto` (default): follow source convention and displacement metadata.
   * - `Lognormal`: Black model, with the source displacement if present;
   *   shifted forward and strike must both be positive.
   * - `Normal`: Bachelier model using normal quotes in decimal rate units;
   *   handles negative rates. Incompatible source conventions return errors.
   */
  vol_type?: CapFloorVolType;
}
/**
 * Contractual terms for an option on a compounded overnight RFR coupon.
 *
 * The shared [`FloatingLegCompounding`] type is reused so lookback,
 * observation-shift, and rate-cutoff semantics cannot drift from IRS pricing.
 * Payment and fixing calendars are separate because operational payment
 * delays need not use the index publication calendar.
 */
export interface OvernightCouponConvention {
  /**
   * Daily overnight compounding convention.
   */
  compounding: FloatingLegCompounding;
  /**
   * Calendar used for overnight observations and fixings.
   */
  fixing_calendar_id?: Id | null;
  /**
   * Calendar used to apply the payment delay.
   */
  payment_calendar_id?: Id | null;
  /**
   * Payment lag in business days after the accrual end date.
   */
  payment_lag_days?: number;
  /**
   * Whether any contractual spread is compounded or added afterward.
   */
  spread_compounding?: OvernightSpreadCompounding;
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
   * `fees + cash interest + principal + equity_distribution + retained_cash == available_cash`.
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
   * These amounts are outside scheduled debt service: they are in no
   * breakdown, total or waterfall claim, and they change no principal.
   * Only periods with a distress row have an entry.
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
   * `fees + cash interest + principal + equity + retained == available cash`
   * exactly.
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
   * Outstanding debt balance at period start, before this period's draws,
   * repayments and PIK capitalization. Positive amount in the breakdown's
   * currency. On `totals` it is the sum across instruments.
   *
   * Always `Some` on breakdowns produced by the evaluator. `None` on
   * hand-built breakdowns and on JSON written before this field existed.
   */
  opening_balance?: Money | null;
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
 * Covenant breach tracking.
 */
export interface CovenantBreach {
  /**
   * Actual value that caused the breach
   */
  actual_value?: number | null;
  /**
   * Successfully applied prefix of `consequences`; retries resume after it.
   */
  applied_consequences: CovenantConsequence[];
  /**
   * Date of the breach
   */
  breach_date: DateWire;
  /**
   * Consequences captured from the effective specification at the breach date.
   * This immutable execution order survives later amendments and window changes.
   */
  consequences: CovenantConsequence[];
  /**
   * Stable identifier matching [`Covenant::label`].
   */
  covenant_id?: string;
  /**
   * Human-readable description (from `Display`).
   */
  covenant_type: string;
  /**
   * Cure period end date (if applicable)
   */
  cure_deadline?: DateWire | null;
  /**
   * Whether the breach has been cured
   */
  is_cured: boolean;
  /**
   * Required threshold
   */
  threshold?: number | null;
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
   * Cash paid at par: the request limited by the cash the earlier
   * priorities left and by the eligible principal net of reserves.
   */
  paid: Money;
  /**
   * Amount the priority requested: the mandatory or voluntary amount, or
   * the sweep percentage of positive excess cash flow.
   */
  requested: Money;
  /**
   * `requested - paid`.
   */
  unpaid: Money;
}
/**
 * Closed-loop maintenance covenant package attached to a [`CapitalStructureSpec`](crate::types::CapitalStructureSpec).
 *
 * Each period is evaluated in two DAG-safe passes (pre-waterfall, waterfall,
 * post-waterfall); after Pass 2 completes and all statement and `cs.*` metrics
 * are final, the engine evaluates maintenance covenants at period close.
 * Uncured breaches past their cure deadline apply their contractual
 * consequences starting in the next period without creating
 * any same-period circularity.
 */
export interface CapitalStructureCovenantsSpec {
  /**
   * Explicit statement node bindings for every metric, denominator, and
   * springing condition referenced by `specs`.
   */
  bindings: {
    [k: string]: CovenantObservationBinding;
  };
  /**
   * Eligible facilities (term loans and/or revolvers) that receive
   * instrument-level consequences (`RateIncrease`, `DrawStop`,
   * `AccelerateMaturity`, `Default`).
   */
  consequence_targets: FacilitySelection;
  /**
   * Whether uncured breaches automatically enforce their consequences on
   * subsequent periods. Defaults to `true`.
   */
  enforce_consequences?: boolean;
  /**
   * Financial and operational covenant specifications tested each period.
   */
  specs: CovenantSpec[];
  /**
   * Optional lender waivers and threshold amendments.
   */
  waivers?: CovenantWaiver[];
}
/**
 * Bind one contractual covenant metric, denominator, or springing trigger to a named statement node.
 */
export interface CovenantObservationBinding {
  /**
   * Exact statement node identifier, with no name fallback.
   */
  node: string;
  /**
   * Expected monetary or ratio units.
   */
  unit: CovenantStatementUnit;
}
/**
 * Covenant evaluation specification.
 */
export interface CovenantSpec {
  /**
   * The covenant to evaluate
   */
  covenant: Covenant;
  /**
   * Earnings denominator used to validate a leverage ratio. Required for net
   * debt/EBITDA, where a negative ratio can mean net cash or negative earnings.
   * Values must be finite and in the same reporting-period convention as the
   * ratio. A non-positive denominator makes the test a breach with no headroom.
   */
  denominator_metric_id?: Id | null;
  /**
   * Metric ID to use for evaluation (for financial covenants), conventionally
   * a statements node ID such as `debt_to_ebitda`, `ebitda`,
   * `interest_coverage`, or `dscr`.
   */
  metric_id?: Id | null;
  /**
   * Time-varying threshold schedule that overrides the static threshold in
   * [`CovenantType`] when present. Enables leverage step-down schedules.
   */
  threshold_schedule?: ThresholdSchedule | null;
}
/**
 * Financial covenant specification with test frequency and consequences.
 */
export interface Covenant {
  /**
   * Actions taken if covenant is breached
   */
  consequences: CovenantConsequence[];
  /**
   * Type of covenant (leverage, coverage, etc.)
   */
  covenant_type: CovenantType;
  /**
   * Optional cure period in days before default
   */
  cure_period_days?: number | null;
  /**
   * Whether the covenant is currently active
   */
  is_active: boolean;
  /**
   * Required instance label disambiguating covenants of the same type.
   *
   * [`CovenantType::covenant_id`] is discriminant-only, so two covenants of
   * the same type (e.g. a senior and a total leverage test, or two baskets)
   * would collide in compliance reports and breach tracking without a
   * distinct label. Waivers and breaches key off it.
   */
  label: string;
  /**
   * Whether the covenant is maintenance or incurrence.
   */
  scope: CovenantScope;
  /**
   * Optional activation condition for springing covenants.
   */
  springing_condition?: SpringingCondition | null;
  /**
   * How frequently the covenant is tested.
   *
   * Descriptive metadata only: the engine does **not** enforce this
   * schedule. Callers control test dates by choosing when to invoke
   * [`super::CovenantEngine::evaluate`].
   */
  test_frequency: Tenor;
}
/**
 * Optional activation condition for springing covenants.
 */
export interface SpringingCondition {
  /**
   * Metric that controls activation (e.g., revolver utilization), named by
   * its statements node ID.
   */
  metric_id: Id;
  /**
   * Threshold test applied to the metric.
   */
  test: ThresholdTest;
}
/**
 * A covenant waiver or amendment granted by lenders.
 */
export interface CovenantWaiver {
  /**
   * Amended threshold (if this is an amendment rather than a full waiver).
   */
  amended_threshold?: number | null;
  /**
   * Stable instance identifier of the waived covenant
   * (from [`Covenant::label`]).
   */
  covenant_id: string;
  /**
   * Free-text description of the waiver terms.
   */
  description: string;
  /**
   * Start date of the waiver period.
   */
  effective_date: DateWire;
  /**
   * End date of the waiver period (None = permanent amendment).
   */
  expiry_date?: DateWire | null;
}
/**
 * Capital structure specification.
 */
export interface CapitalStructureSpec {
  /**
   * Optional closed-loop maintenance covenant package evaluated at period close
   */
  covenants?: CapitalStructureCovenantsSpec | null;
  /**
   * Debt instruments (bonds, loans, swaps)
   */
  debt_instruments?: DebtInstrumentSpec[];
  /**
   * Optional FX conversion policy override.
   *
   * Required to consolidate instruments of more than one currency: there
   * is no default. `period_end` converts each period's native-currency
   * totals on the inclusive period-close date.
   */
  fx_policy?: CapitalFxPolicy | null;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Optional reporting currency override for capital structure totals
   */
  reporting_currency?: Currency | null;
  /**
   * Optional waterfall specification for dynamic cash flow allocation
   */
  waterfall?: WaterfallSpec | null;
}
/**
 * Debt instrument specification.
 *
 * An identifier paired with a supported financial-statement instrument.
 */
export interface DebtInstrumentSpec {
  /**
   * Instrument identifier (key within the capital structure).
   */
  id: string;
  /**
   * Tagged instrument payload: `{"type": "...", "spec": {...}}`.
   */
  spec: FinancialStatementInstrument;
}
/**
 * Convertible bond instrument with embedded equity conversion option.
 *
 * This fixed income instrument combines debt characteristics (coupons, principal)
 * with equity optionality (conversion rights). Uses the `CashFlowBuilder` for
 * robust schedule generation and tree-based pricing for the hybrid valuation.
 */
export interface ConvertibleBond {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Optional call/put schedule (issuer/holder redemption before maturity).
   */
  call_put?: CallPutSchedule | null;
  /**
   * Coupon leg (fixed, floating, step-up or amortizing), the same type as
   * `Bond.cashflow_spec`. A zero-coupon convertible is a fixed spec with
   * rate `0`.
   */
  cashflow_spec: CashflowSpec;
  /**
   * Conversion terms for equity conversion.
   */
  conversion: ConversionSpec;
  /**
   * Issuer hazard curve identifier. Absence specifies no default risk.
   * All continuation claims are survival-weighted. Default pays the explicit
   * recovery fraction of outstanding principal and extinguishes equity;
   * conditional stock drift includes the hazard compensator.
   */
  credit_curve_id?: Id | null;
  /**
   * Discount curve identifier for the debt component (risk-free or funding).
   */
  discount_curve_id: Id;
  /**
   * Optional unitless continuous dividend-yield scalar id (decimal,
   * 0.02 = 2%). `None` means a zero dividend yield; a configured id must
   * resolve.
   */
  div_yield_id?: Id | null;
  /**
   * Unique identifier for the instrument.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Issue date.
   */
  issue_date: DateWire;
  /**
   * Maturity date.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Principal amount.
   */
  notional: Money;
  /**
   * Fraction of outstanding principal paid immediately on default, in
   * `[0, 1]`; includes capitalized PIK and excludes prior amortization.
   * Default extinguishes coupons and the conversion right. Required with a
   * credit curve; recovery is an explicit cashflow, not a discount blend.
   */
  recovery_rate?: number | null;
  /**
   * Recorded exercise awaiting delivery. At or after `exercise_date`, only
   * this claim remains; after delivery its value is zero. Mandatory exercise
   * without a record settles on its contractual conversion date.
   */
  resolved_settlement?: ConvertibleSettlement | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Number of business days from trade date to settlement date.
   *
   * When set, accrued interest and clean price are computed relative to the
   * settlement date (trade date + settlement_days business days) rather than
   * the valuation date. Standard values:
   * - **US corporate convertibles**: 2 (T+2)
   * - **US Treasury**: 1 (T+1)
   *
   * If `None`, settlement is assumed same-day (as_of = settlement date).
   */
  settlement_days?: number | null;
  /**
   * Optional soft-call trigger condition.
   *
   * When set, the issuer can only exercise call provisions if the underlying
   * stock price satisfies the trigger condition (e.g., above 130% of conversion
   * price for 20 of 30 trading days).
   *
   * **Modeling scope**: a single trigger gates the ENTIRE callable life —
   * every window in [`Self::call_put`] is subject to it. A soft-call period
   * followed by an unconditional hard-call period is not representable
   * (omit the trigger to model an unconditional call). In the tree the
   * trigger is evaluated on the instantaneous node spot with a
   * Broadie-Glasserman-Kou-style barrier adjustment approximating the
   * k-of-n-days observation window; the realized path is not tracked.
   */
  soft_call_trigger?: PriceTrigger | null;
  /**
   * Market-scalar id (`MarketContext::get_price`) of the underlying share
   * price, as a price in the bond's currency or a unitless level.
   */
  spot_id: Id;
  /**
   * Equity volatility id: a volatility surface read at the conversion strike
   * and maturity, or a unitless scalar holding a flat volatility.
   */
  vol_surface_id: Id;
}
/**
 * Conversion specification for the instrument.
 */
export interface ConversionSpec {
  /**
   * Anti-dilution protection policy.
   */
  anti_dilution: AntiDilutionPolicy;
  /**
   * Historical dilution events recorded in chronological order.
   */
  dilution_events?: DilutionEvent[];
  /**
   * Dividend adjustment mechanism.
   */
  dividend_adjustment: DividendAdjustment;
  /**
   * Policy governing conversion timing/conditions.
   */
  policy: ConversionPolicy;
  /**
   * Conversion price (price per share). If not provided, derive from ratio.
   */
  price?: number | null;
  /**
   * Conversion ratio (shares per bond). If not provided, derive from price.
   */
  ratio?: number | null;
}
/**
 * A dilutive event that triggers anti-dilution adjustment.
 */
export interface DilutionEvent {
  /**
   * Date of the dilutive event.
   */
  date: DateWire;
  /**
   * New issue price per share (for below-market issuances).
   */
  new_issue_price: number;
  /**
   * Number of new shares issued.
   */
  new_shares_issued: number;
  /**
   * Number of shares outstanding before the event.
   */
  shares_outstanding_before: number;
}
/**
 * Share-price trigger of a convertible bond: the last sale price must be at
 * least `threshold_pct` of the conversion price on `required_days_above` of
 * `observation_days` consecutive trading days.
 */
export interface PriceTrigger {
  /**
   * Number of trading days in the observation window (e.g., 30).
   */
  observation_days: number;
  /**
   * Minimum number of days within the window on which the share price
   * must be at or above the level (e.g., 20 of 30).
   */
  required_days_above: number;
  /**
   * Trigger level as a percent of the conversion price (`130.0` = 130%);
   * must exceed 100.
   */
  threshold_pct: number;
}
/**
 * Resolved exercise claim after debt has been converted, called, put, or redeemed.
 *
 * These contractual amounts replace the debt and its future coupons. Any
 * earned but unpaid coupon must be included in `cash`. Shares are delivered
 * ex-dividend on `delivery_date`. Same-day completed exercise needs no record;
 * use this state to retain a delayed delivery without replaying the option.
 */
export interface ConvertibleSettlement {
  /**
   * Fixed cash consideration including any retained coupon, in bond currency.
   */
  cash: Money;
  /**
   * Contractual delivery/payment date; not earlier than exercise.
   */
  delivery_date: DateWire;
  /**
   * Date the holder's exercise decision extinguished the debt.
   */
  exercise_date: DateWire;
  /**
   * Part of `cash` eligible for principal recovery on default; excludes
   * uncapitalized coupon accrual. Must be between zero and `cash`.
   */
  recovery_basis: Money;
  /**
   * Fixed number of shares to deliver, finite and nonnegative.
   */
  shares: number;
}
/**
 * Revolving credit facility instrument.
 *
 * Models a credit facility with draws/repayments, interest payments on drawn
 * amounts, and fees (commitment, usage, facility, upfront). Supports both
 * deterministic schedules and stochastic utilization via Monte Carlo.
 *
 * See unit tests and `examples/` for usage.
 */
export interface RevolvingCredit {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Optional corporate ABL borrowing-base cap (`Schedule` or `Collateral`).
   *
   * When present, borrowing availability, draw checks, overadvance cure,
   * `available_capacity`, and stochastic utilization caps use
   * `effective_limit = min(commitment, borrowing_base)`. Contractual
   * commitment and facility fees continue accruing on `commitment`.
   */
  borrowing_base?: CorporateBorrowingBaseSpec | null;
  /**
   * Business-day convention applied to payment dates (interest, fees and
   * principal) and to the fixing-date roll. Accrual boundaries stay
   * unadjusted. Defaults to `ModifiedFollowing`.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Holiday calendar identifier (for example `"usny"`) used to adjust
   * payment dates, roll fixing dates and count settlement days. `None`
   * adjusts for weekends only. Validation rejects an unknown identifier.
   * `FloatingRateSpec::fixing_calendar_id` overrides it for the fixing
   * date alone.
   */
  calendar_id?: Id | null;
  /**
   * Opening commitment of the facility, in force from `issue_date`
   * until the first entry of `commitment_steps`.
   */
  commitment: Money;
  /**
   * Scheduled commitment changes (amortizing commitments, availability
   * expiries, accordions), each in force from its date until the next.
   * Dates must be strictly increasing, after `issue_date` and on or
   * before `maturity`; the drawn balance plus outstanding letters of
   * credit must never exceed the commitment in force. A step down pays its
   * `reduction_fee_bp` on the reduced amount. Empty by default.
   */
  commitment_steps?: CommitmentStep[];
  /**
   * Optional credit curve identifier for credit risk modeling.
   *
   * When provided, survival probabilities from the hazard curve are applied
   * to discount cashflows, adjusting for default risk.
   */
  credit_curve_id?: Id | null;
  /**
   * Day count convention for interest accrual.
   */
  day_count: DayCount;
  /**
   * Discount curve identifier for pricing.
   */
  discount_curve_id: Id;
  /**
   * Draw and repayment schedule (deterministic or stochastic).
   */
  draw_repay_spec: DrawRepaySpec;
  /**
   * Drawn balance at the simulation anchor, the later of `issue_date`
   * and the valuation date, in both deterministic and stochastic mode.
   *
   * For a new facility this is the balance funded at commitment; for a
   * seasoned facility it is the balance observed on the valuation date.
   * Deterministic draw/repay events describe the future only: an event
   * dated on or before the valuation date is rejected by the cashflow
   * engine, because the position at the anchor is defined by this field
   * alone. The accrual period containing the valuation date accrues on
   * this balance from its accrual start.
   */
  drawn: Money;
  /**
   * Fee structure for the facility.
   */
  fees: RevolvingCreditFees;
  /**
   * Payment frequency for interest and fees.
   */
  frequency: Tenor;
  /**
   * Unique identifier for the facility.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Date when the facility becomes available.
   */
  issue_date: DateWire;
  /**
   * Letter-of-credit sub-facility. Outstanding letters of credit reduce
   * availability and the commitment-fee base, count as usage for fee
   * tiers, accrue the LC fee (the floating margin unless `fee_bp` is set)
   * plus the fronting fee, and are contingent exposure at default through
   * their own `leq`. `None` (the default) means no LC sublimit.
   */
  lc?: LetterOfCreditSpec | null;
  /**
   * Loan-equivalent exposure: the fraction of the undrawn commitment assumed
   * to be drawn at default (Basel credit conversion factor), as a decimal in
   * `[0, 1]`.
   *
   * Enters the default leg as additional exposure that the lender funds at
   * par and recovers at `recovery_rate`, so each unit of LEQ draw costs
   * `(1 − recovery_rate)` at default. Typical values are 0.3–0.75 depending
   * on rating and covenant protection. Defaults to `0.0` (no draw at
   * default), which reproduces the plain recovery leg.
   */
  leq?: number;
  /**
   * Dated margin changes, cumulative from their dates: a leverage or
   * ratings grid the analyst has forecast, a scheduled step-up or a
   * default-rate margin. `delta_bp` shifts the floating spread or the fixed
   * rate. Dates must be strictly increasing and strictly inside the
   * facility life. Empty by default.
   */
  margin_steps?: MarginStep[];
  /**
   * Date when the facility expires.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Effective-interest-rate reporting switch for the `oid_eir_rate` and
   * `oid_eir_amortization` metrics. `None` (the default) reports with fees
   * included, the same as `Some(OidEirSpec::default())`.
   */
  oid_eir?: OidEirSpec | null;
  /**
   * Policy applied when a commitment step-down, borrowing-base contraction,
   * or LC issuance causes `drawn + lc_outstanding > effective_limit`.
   * Defaults to [`OveradvancePolicy::Error`].
   */
  overadvance_policy?: OveradvancePolicy;
  /**
   * Business days between an accrual end and its payment date, on
   * `calendar_id`. `0` (the default) pays on the adjusted accrual end.
   */
  payment_lag_days?: number;
  /**
   * Quote compounding of the discount margin and z-spread (pricing,
   * quote inversion and CS01), stated independently of `frequency`
   * (record CORE-CONVENTIONS-007 #9, O6). Required: there is no default.
   */
  quote_compounding: Compounding;
  /**
   * Base rate specification (fixed or floating).
   */
  rate: RateSpec;
  /**
   * Recovery rate on default (used when credit_curve_id is present).
   *
   * Represents the fraction of exposure recovered in the event of default.
   * Typical values: 0.30-0.50 for senior secured facilities.
   * Callers must provide the value explicitly; zero recovery remains valid.
   */
  recovery_rate: number;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Dated fixed fees (amendment, waiver, extension, consent), each paid on
   * its date and emitted as a generic fee flow. Dates must lie after the
   * commitment date and on or before maturity. Empty by default.
   */
  scheduled_fees?: ScheduledFee[];
  /**
   * Business days from the valuation date to the settlement date used by
   * quote metrics (discount margin, yield, accrued interest). `0` (the
   * default) settles on the valuation date. The base present value is
   * always anchored at the valuation date.
   */
  settlement_days?: number;
  /**
   * Stub rule for schedule generation when dates don't align with frequency.
   *
   * Determines how to handle partial periods at the start or end of the schedule:
   * - `ShortFront`: Short stub at the beginning (most common for RCFs)
   * - `ShortBack`: Short stub at the end
   * - `LongFront`: Long stub at the beginning
   * - `LongBack`: Long stub at the end
   * - `None`: No stub allowed (dates must align exactly)
   *
   * Defaults to `ShortFront` for maximum flexibility with unaligned dates.
   */
  stub?: StubKind;
  /**
   * Optional term-out conversion turning the revolver into an amortizing
   * term loan on `conversion_date`.
   */
  term_out?: RevolverTermOutSpec | null;
  /**
   * Annual basis of this loan's yield quotes (yield to maturity, call and
   * worst) and of its effective-interest-rate accretion, separate from the
   * coupon accrual `day_count` (resolution O11, record
   * CORE-CONVENTIONS-017 #12). Required: there is no default basis.
   */
  yield_basis: YieldBasis;
}
/**
 * A scheduled change of a facility's commitment.
 *
 * The commitment equals `amount` from `date` forward until the next step.
 * Steps down are amortizing commitments, availability expiries and voluntary
 * reductions; steps up are accordion exercises. Utilization is always drawn
 * balance over the commitment in force, so a stochastic revolving facility
 * books the implied principal change at the step.
 *
 * A delayed-draw term loan (`DdtlSpec::commitment_steps`) accepts only
 * non-increasing steps inside its availability window and no reduction fee
 * (`reduction_fee_bp` must be zero).
 */
export interface CommitmentStep {
  /**
   * Commitment in force from `date`, in the facility currency (zero ends
   * availability, as at a term-out). The drawn balance plus outstanding
   * letters of credit must not exceed it.
   */
  amount: Money;
  /**
   * Date the new commitment takes effect (strictly after the commitment
   * date, on or before maturity).
   */
  date: DateWire;
  /**
   * One-off reduction or cancellation fee, in basis points of the reduced
   * amount (not per annum), paid by the borrower on `date` when the
   * commitment steps down. Ignored on a step up. Defaults to zero.
   */
  reduction_fee_bp?: DecimalWire;
}
/**
 * A single draw or repayment event.
 */
export interface DrawRepayEvent {
  /**
   * Amount being drawn or repaid (absolute value).
   */
  amount: Money;
  /**
   * Date of the draw or repayment.
   */
  date: DateWire;
  /**
   * True if this is a draw, false if it's a repayment.
   */
  is_draw: boolean;
}
/**
 * Specification for stochastic utilization modeling.
 *
 * Defines the stochastic process for Monte Carlo pricing with uncertain
 * draw/repayment patterns. Credit risk is incorporated via hazard-rate
 * survival weighting (no explicit default events). The estimator count,
 * antithetic flag and seed label are pricing settings, read from
 * `instrument_pricing_overrides.model_config` (`mc_paths`, `mc_antithetic`,
 * `mc_seed_scenario`); see [`RevolvingCreditMcRun::resolve`].
 */
export interface StochasticUtilizationSpec {
  /**
   * Advanced Monte Carlo configuration (optional).
   *
   * When present, enables multi-factor modeling with credit spread
   * and interest rate dynamics, correlation, and default modeling.
   */
  mc_config?: McConfig | null;
  /**
   * Utilization process specification.
   */
  utilization_process: UtilizationProcess;
}
/**
 * Advanced Monte Carlo configuration for revolving credit facilities.
 *
 * Enables multi-factor modeling with credit risk, interest rate dynamics,
 * correlation between factors, and default modeling.
 */
export interface McConfig {
  /**
   * Correlation matrix (3x3) between [utilization, rate, credit].
   *
   * Must be symmetric, positive definite, with ones on diagonal.
   * If None, factors are assumed independent.
   *
   * @minItems 3
   * @maxItems 3
   */
  correlation_matrix?: [[number, number, number], [number, number, number], [number, number, number]] | null;
  /**
   * Credit spread process specification. Recovery on default is the
   * facility's `recovery_rate`; the hazard-to-spread mapping reads it there.
   */
  credit_spread_process: CreditSpreadProcessSpec;
  /**
   * Interest rate process specification (for floating rates).
   *
   * If None, assumes fixed rate (no stochastic dynamics).
   */
  interest_rate_process?: InterestRateProcessSpec | null;
  /**
   * Optional utilization–credit correlation used when `correlation_matrix` is None.
   *
   * If provided, builds a 3×3 matrix with:
   *   [ [1, 0, rho], [0, 1, 0], [rho, 0, 1] ]
   * representing correlation between utilization and credit, with the rate
   * factor uncorrelated (kept fixed in 2‑factor mode).
   */
  util_credit_corr?: number | null;
}
/**
 * Interest rate process specification (for floating rates).
 */
export interface InterestRateProcessSpec {
  hull_white_1f: {
    /**
     * Hull-White 1F mean reversion speed κ, per year.
     */
    hw1f_mean_reversion: number;
    /**
     * Hull-White 1F short-rate volatility σ, absolute annual decimal
     * (`0.01` = 100 bp).
     */
    hw1f_sigma: number;
    /**
     * Initial short rate used only when `hw1f_sigma == 0`. For a stochastic
     * process, the pricer derives the initial rate from the facility's
     * discount curve at the valuation anchor.
     */
    initial: number;
    /**
     * Constant mean reversion level used only when `hw1f_sigma == 0`. For a
     * stochastic process, the pricer fits a time-dependent θ(t) to the
     * facility's discount curve.
     */
    theta: number;
    [k: string]: unknown;
  };
}
/**
 * Utilization process for stochastic draws/repayments.
 *
 * For the 80/20 implementation, we support a single mean-reverting process.
 * This can be extended in the future to support other processes (jump-diffusion,
 * regime-switching, etc.).
 */
export interface UtilizationProcess {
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
}
/**
 * Fee structure for a revolving credit facility.
 *
 * Contains the various fees charged on the facility:
 * - Upfront: one-time fee at commitment
 * - Commitment: annual fee on undrawn amount (can be tiered by utilization)
 * - Usage: annual fee on drawn amount (can be tiered by utilization)
 * - Facility: annual fee on total commitment
 *
 * Flat fees can be represented as single-tier vectors.
 */
export interface RevolvingCreditFees {
  /**
   * Commitment fee tiers (utilization-based). Empty vector means no commitment fee.
   * Tiers should be sorted by threshold ascending.
   */
  commitment_fee_tiers?: FeeTier[];
  /**
   * Annual facility fee rate on total commitment (basis points).
   * Facility fee is not tiered (applies to total commitment regardless of utilization).
   */
  facility_fee_bp: number;
  /**
   * Dated fee changes, cumulative from their dates, each shifting every
   * tier of the corresponding fee in basis points per annum. Dates must be
   * strictly increasing and strictly inside the facility life. Empty by
   * default.
   */
  steps?: FeeStep[];
  /**
   * One-time upfront (arrangement or OID) fee paid by the borrower to the
   * lender on the commitment date, as an absolute amount or a fraction of
   * the opening commitment. Enters the present value only while the
   * commitment date lies after the valuation date, and the effective-rate
   * metrics always.
   */
  upfront_fee?: UpfrontFee | null;
  /**
   * Usage fee tiers (utilization-based). Empty vector means no usage fee.
   * Tiers should be sorted by threshold ascending.
   */
  usage_fee_tiers?: FeeTier[];
}
/**
 * Fee tier for utilization-based fee structures.
 *
 * The tier with the highest threshold not exceeding utilization applies, so
 * a higher utilization moves into a higher tier; below the lowest threshold
 * no tier applies. Tiers must be sorted by threshold (strictly ascending);
 * [`evaluate_fee_tiers`] rejects unordered tiers.
 */
export interface FeeTier {
  /**
   * Fee rate in basis points for this tier.
   */
  bp: DecimalWire;
  /**
   * Utilization threshold (0.0 to 1.0). Fee applies when utilization >= this threshold.
   */
  threshold: DecimalWire;
}
/**
 * A dated change of a revolving facility's running fees.
 *
 * Each delta shifts every tier of the corresponding fee, in basis points per
 * annum, from `date` forward. A leverage or ratings grid the analyst has
 * forecast is entered as one step per grid change.
 */
export interface FeeStep {
  /**
   * Change to the commitment fee on the undrawn commitment, in basis
   * points per annum. Defaults to `0.0`.
   */
  commitment_delta_bp?: number;
  /**
   * Date the deltas take effect (strictly inside the facility life).
   */
  date: DateWire;
  /**
   * Change to the facility fee on the total commitment, in basis points
   * per annum. Defaults to `0.0`.
   */
  facility_delta_bp?: number;
  /**
   * Change to the usage fee on the drawn balance, in basis points per
   * annum. Defaults to `0.0`.
   */
  usage_delta_bp?: number;
}
/**
 * Letter-of-credit sub-facility of a revolving credit facility.
 *
 * Outstanding letters of credit reduce availability and the commitment-fee
 * base, count as usage for fee tiers, accrue an LC fee plus a fronting fee,
 * and are contingent exposure at default. LC usage is deterministic in both
 * pricing modes; a stochastic utilization process is capped at
 * `1 − LC(t) / C(t)`.
 */
export interface LetterOfCreditSpec {
  /**
   * Future issuances and expiries, replayed on top of `outstanding`.
   */
  events?: LcEvent[];
  /**
   * LC fee on the outstanding face, in basis points per annum. `None`
   * accrues the facility's floating margin (the market convention for
   * standby letters of credit); a fixed-rate facility must supply it.
   */
  fee_bp?: number | null;
  /**
   * Fronting fee paid to the issuing bank on the outstanding face, in
   * basis points per annum. Defaults to `0.0`.
   */
  fronting_fee_bp?: number;
  /**
   * Fraction of the outstanding face assumed drawn at default (credit
   * conversion factor), as a decimal in `[0, 1]`; funded at par and
   * recovered at the facility recovery rate. Defaults to `0.0`.
   */
  leq?: number;
  /**
   * LC face outstanding at the simulation anchor, in the facility currency.
   */
  outstanding: Money;
  /**
   * Maximum LC face outstanding at any time, in the facility currency.
   */
  sublimit: Money;
}
/**
 * Issuance or expiry of a letter of credit under a facility's LC sublimit.
 */
export interface LcEvent {
  /**
   * Face amount issued or expiring, in the facility currency (positive).
   */
  amount: Money;
  /**
   * Date the letter of credit is issued or expires (strictly after the
   * simulation anchor, on or before maturity).
   */
  date: DateWire;
  /**
   * `true` for an issuance (LC outstanding rises), `false` for an expiry
   * or cancellation.
   */
  is_issue: boolean;
}
/**
 * Dated margin step (covenant penalty, scheduled change or pricing-grid move).
 *
 * Shifts the interest margin by `delta_bp` from `date` onward (effective-from
 * date). Steps are cumulative. A negative `delta_bp` steps the margin down (a
 * leverage-grid improvement); term loans accept only non-negative steps.
 */
export interface MarginStep {
  /**
   * Effective-from date of the margin change.
   */
  date: DateWire;
  /**
   * Change in margin, in basis points (`100` = 1%); negative steps down.
   */
  delta_bp: DecimalWire;
}
/**
 * Optional configuration for effective interest rate (EIR) amortization schedules.
 *
 * When enabled, EIR amortization schedules are computed for reporting using
 * the loan's full cashflow schedule (including OID effects).
 */
export interface OidEirSpec {
  /**
   * Include fee cashflows (upfront, commitment, usage) in the EIR schedule.
   *
   * Defaults to true because these fees are typically part of the effective yield.
   */
  include_fees?: boolean;
}
/**
 * A dated fixed fee under a facility: amendment, waiver, extension or
 * consent fees the borrower pays on a known date.
 */
export interface ScheduledFee {
  /**
   * Fee amount in the facility currency (non-negative).
   */
  amount: Money;
  /**
   * Payment date (strictly after the commitment date, on or before
   * maturity).
   */
  date: DateWire;
}
/**
 * Term-out conversion specification turning a revolving credit facility into
 * an amortizing term loan on [`conversion_date`](Self::conversion_date).
 *
 * On `conversion_date`:
 * - Revolving availability terminates (no further draws; undrawn commitment
 *   and facility fees cease).
 * - A one-off conversion fee (`term_out_fee_bp` × converted balance) is
 *   emitted if positive.
 * - `term_out_margin_step_bp` is added cumulatively to the coupon margin for
 *   the post-conversion amortizing leg.
 * - Remaining drawn balance amortizes from `conversion_date` to `maturity`
 *   under [`amortization`](Self::amortization) through `CashFlowBuilder`.
 */
export interface RevolverTermOutSpec {
  /**
   * Amortization schedule applied to the converted balance over
   * `[conversion_date, maturity]`.
   */
  amortization: AmortizationSpec;
  /**
   * Date the revolving period ends and the drawn balance converts to an
   * amortizing term loan (strictly inside `(issue_date, maturity)`).
   */
  conversion_date: DateWire;
  /**
   * One-off term-out conversion fee in basis points of the converted drawn
   * balance (non-negative; `50` = 0.50%). Defaults to zero.
   */
  term_out_fee_bp?: DecimalWire;
  /**
   * Cumulative margin step in basis points applied from `conversion_date`
   * onward (`100` = +1.00%). Defaults to zero.
   */
  term_out_margin_step_bp?: DecimalWire;
}
/**
 * Term loan instrument with covenant and DDTL support.
 *
 * Represents a fully-validated institutional term loan with support for:
 * - Fixed or floating interest rates
 * - Delayed-draw term loan (DDTL) features
 * - Payment-in-kind (PIK) interest
 * - Flexible amortization schedules
 * - Covenant-driven events (margin step-ups, cash sweeps, PIK toggles)
 * - Original issue discount (OID) handling
 * - Borrower call schedules
 *
 * # Construction
 *
 * Build with [`TermLoan::builder()`]; `build()` validates the complete
 * contract (dates, currencies, DDTL draws against the commitment in force,
 * covenant and call schedules):
 *
 * # Cashflow Generation
 *
 * Uses the [`CashflowProvider`](finstack_quant_cashflows::CashflowProvider) trait:
 * - `dated_cashflows()` returns signed canonical schedule flows (coupons, amortization, redemptions)
 * - `cashflow_schedule()` returns the signed canonical schedule with `CFKind` metadata
 *
 * # Pricing
 *
 * Implements [`Instrument::value()`](finstack_quant_valuations_core::instruments::Instrument::value)
 * using deterministic cashflow discounting. PIK interest is capitalized and excluded from PV.
 *
 * # Invariants
 *
 * - `issue < maturity`
 * - `notional_limit.currency() == currency`
 * - All monetary amounts are in the same currency
 * - Amortization does not exceed outstanding principal
 *
 * # Thread Safety
 *
 * This type is `Send + Sync` as all fields are thread-safe.
 */
export interface TermLoan {
  /**
   * Scheduled principal amortization (the shared cashflows
   * `AmortizationSpec`). All variants are supported; original-balance rules
   * (`LinearTo`, `PercentOfOriginalPerPeriod`, `WeightedSchedule`) and
   * `LinearBetween` / `LevelPayment` apply per funded draw.
   */
  amortization: AmortizationSpec;
  /**
   * Attributes for tagging and scenarios
   */
  attributes: Attributes;
  /**
   * Business day convention
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional calendar id for adjustments
   */
  calendar_id?: Id | null;
  /**
   * Optional call schedule (borrower callability)
   */
  call_schedule?: LoanCallSchedule | null;
  /**
   * Coupon split type (Cash/PIK/Split)
   */
  coupon_type?: CouponType;
  /**
   * Optional covenant spec
   */
  covenants?: TermLoanCovenantEvents | null;
  /**
   * Optional credit curve identifier (defaults to discount_curve_id if None)
   */
  credit_curve_id?: Id | null;
  /**
   * Currency for all cashflows
   */
  currency: Currency;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Optional DDTL parameters; None => plain term loan
   */
  ddtl?: DdtlSpec | null;
  /**
   * Discount curve identifier
   */
  discount_curve_id: Id;
  /**
   * Payment frequency for coupons/fees
   */
  frequency: Tenor;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Issue (effective) date
   */
  issue_date: DateWire;
  /**
   * Maturity date
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Maximum commitment / notional limit
   */
  notional_limit: Money;
  /**
   * Optional EIR amortization settings for reporting schedules
   */
  oid_eir?: OidEirSpec | null;
  /**
   * Policy controlling how unscheduled prepayments (cash sweeps, proceeds
   * sweeps, or external waterfall postings) reduce future scheduled
   * amortization installments. Defaults to
   * [`PrepaymentApplicationOrder::InverseOrder`].
   */
  prepayment_application_order?: PrepaymentApplicationOrder;
  /**
   * Quote compounding of the discount margin and z-spread (pricing,
   * quote inversion and CS01), stated independently of `frequency`
   * (record CORE-CONVENTIONS-007 #9, O6). Required: there is no default.
   */
  quote_compounding: Compounding;
  /**
   * Rate specification (fixed or floating)
   */
  rate: RateSpec;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement days (T+n) used as the valuation/accrued anchor. Default is 2.
   *
   * Note: the LSTA target settlement for par/near-par secondary loan trades
   * is T+7 (with delayed compensation beyond T+7, and T+20 for distressed).
   * The T+2 default here is a pricing-anchor choice, not an LSTA
   * convention; set `settlement_days: 7` to anchor at the LSTA par-trade
   * target.
   */
  settlement_days?: number;
  /**
   * Stub rule
   */
  stub?: StubKind;
  /**
   * Upfront (arrangement or OID) fee paid on `issue_date`, as an amount or
   * a fraction of the commitment (the DDTL `commitment`, else
   * `notional_limit`).
   */
  upfront_fee?: UpfrontFee | null;
  /**
   * Annual basis of this loan's yield quotes (yield to maturity, call and
   * worst) and of its effective-interest-rate accretion, separate from the
   * coupon accrual `day_count` (resolution O11, record
   * CORE-CONVENTIONS-017 #12). Required: there is no default basis.
   */
  yield_basis: YieldBasis;
}
/**
 * Complete call schedule for callable term loans.
 *
 * Aggregates all borrower call provisions, typically with step-down
 * premiums as the loan ages (e.g., 103% in year 1, 102% in year 2, par thereafter).
 */
export interface LoanCallSchedule {
  /**
   * Ordered call provisions (typically sorted by date with descending premiums)
   */
  calls: LoanCall[];
}
/**
 * Borrower call option on term loan.
 *
 * Represents the borrower's right to prepay the loan at a specified
 * redemption price (typically at premium to par for early calls,
 * approaching par near maturity).
 *
 * # Call Types
 *
 * The `call_type` field determines how the call is exercised:
 * - `Hard`: Standard call at `price_pct_of_par` on or after `date`
 * - `Soft`: Premium call during protection period
 * - `MakeWhole`: PV-based redemption at the reference curve plus spread
 *
 * For `MakeWhole` calls, `price_pct_of_par` serves as the minimum
 * (floor) redemption price. The actual price is the greater of
 * `price_pct_of_par` and the make-whole amount.
 */
export interface LoanCall {
  /**
   * Type of call provision. Defaults to `Hard` when unspecified.
   */
  call_type?: LoanCallType;
  /**
   * Call date (earliest prepayment date for this call provision)
   */
  date: DateWire;
  /**
   * Redemption price as percentage of par (e.g., 102.0 = 102% of par).
   * For make-whole calls, this is the minimum (floor) price.
   */
  price_pct_of_par: number;
}
/**
 * Covenant-driven events for term loans.
 *
 * Aggregates all covenant-triggered or scheduled events that modify
 * loan terms, including margin increases, PIK toggles, cash sweeps,
 * and draw restrictions.
 */
export interface TermLoanCovenantEvents {
  /**
   * Cash sweep (mandatory prepayment) schedule
   */
  cash_sweeps: CashSweepEvent[];
  /**
   * Dates on which draws are prohibited (covenant breach or scheduled)
   */
  draw_stop_dates: DateWire[];
  /**
   * Margin steps, each a non-negative cumulative bp change effective from
   * the start of the first interest period on or after its date.
   */
  margin_steps: MarginStep[];
  /**
   * PIK toggle schedule
   */
  pik_toggles: PikToggle[];
  /**
   * Dated extraordinary proceeds events evaluated against `proceeds_rules`
   * to emit mandatory `CFKind::PrePayment` sweeps.
   */
  proceeds_events?: ProceedsEvent[];
  /**
   * Event-driven mandatory prepayment rules keyed by proceeds source
   * (asset sales, debt/equity issuances, insurance/condemnation recoveries,
   * extraordinary receipts). Each `ProceedsSource` may appear at most once.
   */
  proceeds_rules?: ProceedsSweepRule[];
}
/**
 * Cash sweep event (mandatory prepayment from excess cash flow).
 *
 * Represents scheduled or covenant-triggered prepayment from borrower's
 * excess cash flow, reducing outstanding principal.
 */
export interface CashSweepEvent {
  /**
   * Amount of mandatory prepayment
   */
  amount: Money;
  /**
   * Date of cash sweep prepayment
   */
  date: DateWire;
}
/**
 * Payment-in-kind (PIK) toggle event.
 *
 * Enables or disables PIK interest at a specified date. When enabled,
 * a portion of interest may be capitalized rather than paid in cash.
 */
export interface PikToggle {
  /**
   * Date PIK feature is toggled
   */
  date: DateWire;
  /**
   * True to enable PIK, false to disable
   */
  enable_pik: boolean;
}
/**
 * Dated realization of extraordinary proceeds subject to a
 * [`ProceedsSweepRule`] on a standalone [`TermLoan`](crate::term_loan::TermLoan).
 */
export interface ProceedsEvent {
  /**
   * Economic date on which net cash proceeds were received.
   */
  date: DateWire;
  /**
   * Net cash proceeds received after expenses and taxes, in the loan
   * currency (non-negative).
   */
  net_proceeds: Money;
  /**
   * Optional portion reinvested within the rule's reinvestment window, in
   * the loan currency (`0 <= reinvested_amount <= net_proceeds`).
   */
  reinvested_amount?: Money | null;
  /**
   * Proceeds source category matching a configured [`ProceedsSweepRule`].
   */
  source: ProceedsSource;
}
/**
 * Contractual rule sizing and timing an event-driven mandatory prepayment
 * sweep from extraordinary cash proceeds (asset sales, debt/equity issuance,
 * insurance/condemnation recoveries, extraordinary receipts).
 *
 * Eligible net proceeds are `(net_proceeds - reinvested_amount).max(0)`.
 * When `de_minimis_threshold` is configured, only the net excess strictly
 * above the basket is swept:
 * `sweep = (eligible - threshold).max(0) * sweep_percentage`.
 */
export interface ProceedsSweepRule {
  /**
   * Optional prepayment application order override (`InverseOrder`,
   * `ProRata`, or `ForwardOrder`) for this source; `None` inherits the
   * loan's `prepayment_application_order`.
   */
  application_order?: PrepaymentApplicationOrder | null;
  /**
   * Optional de-minimis threshold basket in the facility or waterfall
   * currency; only eligible proceeds strictly exceeding this threshold are
   * swept.
   */
  de_minimis_threshold?: Money | null;
  /**
   * Optional reinvestment window in calendar days. When set, un-reinvested
   * proceeds sweep on `event_date + reinvestment_window_days` (capped at
   * effective maturity on a standalone loan).
   */
  reinvestment_window_days?: number | null;
  /**
   * Triggering proceeds source category (unique per rule list).
   */
  source: ProceedsSource;
  /**
   * Fraction of eligible excess net proceeds swept to mandatory prepayment,
   * as a decimal in `[0, 1]` (for example `1.0` for 100%).
   */
  sweep_percentage: number;
}
/**
 * Delayed-draw term loan (DDTL) specification.
 *
 * Models a term loan with commitment period during which borrower may draw
 * down funds, subject to availability dates, step-downs, and fees.
 *
 * # Industry Practice
 *
 * DDTLs are common in:
 * - **Construction financing**: Funds released as construction milestones are met
 * - **Acquisition financing**: Delayed funding for earn-outs or contingent payments
 * - **Working capital facilities**: Drawn as needed within commitment period
 *
 * Typical features:
 * - Commitment period: 6-24 months
 * - Commitment fees: 25-50 bp on undrawn amounts
 * - Usage fees: 0-25 bp on drawn amounts
 * - Step-downs: Commitment reduces at milestones (e.g., construction completion)
 *
 * # Fee Conventions
 *
 * - **Commitment fee**: Paid on undrawn commitment (compensates lender for availability)
 * - **Usage fee**: Paid on drawn amounts (additive to interest margin)
 * - **OID**: May be withheld at each draw or tracked separately
 */
export interface DdtlSpec {
  /**
   * Last date draws are permitted (commitment expiry)
   */
  availability_end: DateWire;
  /**
   * First date draws are permitted
   */
  availability_start: DateWire;
  /**
   * Total commitment available for draws, in the loan currency.
   */
  commitment: Money;
  /**
   * Commitment fee on the undrawn commitment, in basis points per annum
   * (non-negative; `50` = 0.50%).
   */
  commitment_fee_bp: DecimalWire;
  /**
   * Commitment steps, each effective from its date: strictly increasing
   * dates inside the availability window, non-increasing `amount`s in the
   * loan currency, and a zero `reduction_fee_bp` (term loans carry no
   * reduction fee).
   */
  commitment_steps: CommitmentStep[];
  /**
   * Scheduled or actual draw events
   */
  draws: DrawEvent[];
  /**
   * Basis for commitment fee calculation
   */
  fee_base: CommitmentFeeBase;
  /**
   * Original issue discount policy, if applicable
   */
  oid_policy?: OidPolicy | null;
  /**
   * Usage fee on drawn amounts, in basis points per annum (non-negative;
   * `25` = 0.25%).
   */
  usage_fee_bp: DecimalWire;
}
/**
 * A scheduled draw `{date, amount}` on a committed facility.
 *
 * A delayed-draw term loan funds on `date` (inside its availability
 * window); an asset-backed facility funds on the first payment date on or
 * after `date`.
 */
export interface DrawEvent {
  /**
   * Amount drawn from the available commitment, in the facility currency
   * (positive).
   */
  amount: Money;
  /**
   * Date of the draw.
   */
  date: DateWire;
}
/**
 * Interest rate swap with fixed and floating legs.
 *
 * Represents a standard interest rate swap where one party pays
 * a fixed rate and the other pays a floating rate plus spread.
 *
 * # Market Standards & Citations
 *
 * ## ISDA Definitions
 *
 * Current RFR and term-rate contracts are represented under the **ISDA 2021
 * Interest Rate Derivatives Definitions**. Legacy transactions may retain
 * terms from the 2006 Definitions, including historical IBOR reset conventions.
 * Fixed/floating day counts, calendars, lags, compounding, and payment rules
 * are explicit leg terms or are resolved from the rate-index convention registry.
 *
 * ## USD Market Convention
 *
 * The canonical legacy USD term-index example uses:
 * - **Fixed Leg:** Semi-annual, 30/360, Modified Following
 * - **Floating Leg:** Quarterly, ACT/360, Modified Following
 * - **Reset Lag:** T-2 (2 business days before period start)
 * - **Discounting:** OIS curve under the collateral agreement
 *
 * ## Day-Count Convention Notes
 *
 * The USD standard uses different day-count conventions for different purposes:
 * - **Fixed leg accrual:** 30/360 (Bond Basis)
 * - **Floating leg accrual:** ACT/360 (Money Market)
 * - **Discount curve:** Typically ACT/365F or ACT/360 depending on construction
 *
 * This day-count mismatch between accrual and discounting is market-standard
 * and reflects the different conventions used in bond vs money markets.
 * The impact on par rates is typically < 0.5bp for USD swaps.
 *
 * ## Validation
 *
 * Use [`InterestRateSwap::validate()`] to check swaps constructed via
 * the builder pattern.
 *
 * ## References
 *
 * - ISDA 2021 Interest Rate Derivatives Definitions (current contract framework) `docs/REFERENCES.md#isda-2021-definitions`
 * - ISDA 2006 Definitions (legacy transactions) `docs/REFERENCES.md#isda-2006-definitions`
 * - Sadr, A. *Interest Rate Swaps and Their Derivatives*.
 *   `docs/REFERENCES.md#sadr-2009-irs`
 * - Bloomberg SWPM screen conventions.
 *   `docs/REFERENCES.md#bloomberg-swpm`
 */
export interface InterestRateSwap {
  /**
   * Adjust fixed coupon accrual boundaries using the fixed leg's calendar and
   * business-day convention. Defaults to false (contractual unadjusted accrual);
   * payment-date adjustment and payment lag are independent.
   */
  adjust_fixed_accrual_dates?: boolean;
  /**
   * Adjust floating coupon accrual boundaries using the floating leg's calendar
   * and business-day convention, for term and overnight coupons alike. Defaults
   * to false; reset lag is applied to the resulting accrual start.
   */
  adjust_float_accrual_dates?: boolean;
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Fixed leg specification.
   */
  fixed_leg: FixedLegSpec;
  /**
   * Floating leg specification.
   */
  float_leg: FloatLegSpec;
  /**
   * Unique identifier for the swap.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Optional OTC margin specification for VM/IM.
   *
   * When present, enables margin calculation using SIMM or schedule-based
   * methodologies. For cleared swaps, specify clearing house in
   * `OtcMarginSpec::cleared()`.
   */
  margin_spec?: OtcMarginSpec | null;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount for both legs.
   */
  notional: Money;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Direction of the swap (Pay or Receive).
   */
  side: PayReceive;
}
/**
 * Specification for fixed rate legs in interest rate swaps.
 */
export interface FixedLegSpec {
  /**
   * Business day convention for payment dates.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional calendar for business day adjustments.
   */
  calendar_id?: Id | null;
  /**
   * Day count convention for accrual.
   */
  day_count: DayCount;
  /**
   * Discount curve identifier for pricing.
   */
  discount_curve_id: Id;
  /**
   * End date of the fixed leg.
   */
  end: DateWire;
  /**
   * End-of-month roll convention (default: false).
   */
  end_of_month?: boolean;
  /**
   * Payment frequency.
   */
  frequency: Tenor;
  /**
   * Payment lag in business days after period end (default: 0).
   */
  payment_lag_days?: number;
  /**
   * Fixed rate (e.g., 0.05 for 5%).
   */
  rate: DecimalWire;
  /**
   * Start date of the fixed leg.
   */
  start: DateWire;
  /**
   * Stub period handling rule.
   */
  stub?: StubKind;
}
/**
 * Specification for floating rate legs in interest rate swaps.
 */
export interface FloatLegSpec {
  /**
   * Business day convention for payment dates.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional calendar for business day adjustments.
   */
  calendar_id?: Id | null;
  /**
   * Compounding method for floating coupons.
   */
  compounding?: FloatingLegCompounding;
  /**
   * Day count convention for accrual.
   */
  day_count: DayCount;
  /**
   * Discount curve identifier for pricing.
   */
  discount_curve_id: Id;
  /**
   * End date of the floating leg.
   */
  end: DateWire;
  /**
   * End-of-month roll convention (default: false).
   */
  end_of_month?: boolean;
  /**
   * Optional calendar for rate fixing (reset lag).
   */
  fixing_calendar_id?: Id | null;
  /**
   * Forward curve identifier for rate projections.
   */
  forward_curve_id: Id;
  /**
   * Payment frequency.
   */
  frequency: Tenor;
  /**
   * Contractual observed index identifying historical rate publications.
   */
  index_id: Id;
  /**
   * Payment lag in business days after period end (default: 0).
   */
  payment_lag_days?: number;
  /**
   * Reset lag in business days for floating rate fixing (default: 0).
   */
  reset_lag_days?: number;
  /**
   * Spread in basis points added to the forward rate.
   */
  spread_bp: DecimalWire;
  /**
   * Start date of the floating leg.
   */
  start: DateWire;
  /**
   * Stub period handling rule.
   */
  stub?: StubKind;
}
/**
 * OTC derivative margin specification (ISDA CSA compliant).
 *
 * This is the standard margin specification for bilateral and cleared
 * OTC derivatives. It combines CSA terms with clearing-specific parameters.
 *
 * # Usage
 *
 * Attach this to any OTC derivative instrument that requires margining:
 * - Interest Rate Swaps (IRS)
 * - Credit Default Swaps (CDS)
 * - CDS Indices
 * - Total Return Swaps (TRS)
 */
export interface OtcMarginSpec {
  /**
   * Clearing status: bilateral or cleared through CCP
   */
  clearing_status: ClearingStatus;
  /**
   * Full CSA specification (for bilateral trades)
   *
   * For cleared trades, this represents the terms with the CCP.
   */
  csa: CsaSpec;
  /**
   * Explicit SIMM credit classification for credit-sensitive instruments.
   *
   * Required when a credit product uses `ImMethodology::Simm`; leave `None`
   * for non-credit instruments and non-SIMM margin methodologies.
   */
  simm_credit_classification?: SimmCreditClassification | null;
}
/**
 * Credit Support Annex specification (ISDA standard).
 *
 * The CSA governs the exchange of collateral between counterparties
 * for OTC derivatives. This specification captures all key commercial
 * terms needed for margin calculation and management.
 *
 * # ISDA Documentation
 *
 * This type represents terms from:
 * - ISDA 2016 Credit Support Annex for Variation Margin (VM CSA)
 * - ISDA 2018 Credit Support Annex for Initial Margin (IM CSA)
 *
 * # References
 *
 * - ISDA 2016 VM CSA: `docs/REFERENCES.md#isda-vm-csa-2016`
 * - ISDA 2018 IM CSA: `docs/REFERENCES.md#isda-im-csa-2018`
 * - BCBS-IOSCO uncleared margin framework: `docs/REFERENCES.md#bcbs-iosco-uncleared-margin`
 */
export interface CsaSpec {
  /**
   * Base currency for margin calculations.
   *
   * All exposures and collateral values are converted to this currency
   * for netting and comparison with thresholds.
   */
  base_currency: Currency;
  /**
   * Contractual business-day calendar for calls and settlements.
   */
  calendar_id: string;
  /**
   * Margin call timing parameters.
   */
  call_timing: MarginCallTiming;
  /**
   * Discount curve ID for collateral valuation.
   *
   * Cash collateral is typically discounted at OIS/RFR rates.
   * This curve should match the CSA's collateral interest rate.
   */
  collateral_curve_id: Id;
  /**
   * Eligible collateral schedule.
   *
   * Defines what collateral types are acceptable and associated haircuts.
   */
  eligible_collateral: EligibleCollateralSchedule;
  /**
   * CSA identifier (e.g., "USD-CSA-STANDARD", "COUNTERPARTY-XYZ-CSA")
   */
  id: string;
  /**
   * Initial margin parameters (optional).
   *
   * If None, no IM is exchanged (either not in scope for regulations
   * or trade is cleared).
   */
  im_params?: ImParameters | null;
  /**
   * Variation margin parameters.
   *
   * Governs daily mark-to-market collateral exchange.
   */
  vm_params: VmParameters;
}
/**
 * Margin call timing parameters.
 *
 * Specifies the operational timing for margin calls including
 * notification and dispute resolution windows.
 */
export interface MarginCallTiming {
  /**
   * Grace period for collateral delivery (business days)
   */
  delivery_grace_days: number;
  /**
   * Dispute resolution window (business days)
   */
  dispute_resolution_days: number;
  /**
   * Notification deadline (hours after valuation, e.g., 13:00 local time)
   */
  notification_deadline_hours: number;
  /**
   * Response deadline (hours after notification)
   */
  response_deadline_hours: number;
}
/**
 * Eligible collateral schedule with haircuts.
 *
 * Defines the complete set of collateral types accepted under a CSA
 * or margin agreement, along with associated haircuts and constraints.
 */
export interface EligibleCollateralSchedule {
  /**
   * Default haircut for unlisted collateral (if accepted)
   *
   * If None, only explicitly listed collateral types are accepted.
   */
  default_haircut?: number | null;
  /**
   * List of eligible collateral types with haircuts
   */
  eligible: CollateralEligibility[];
  /**
   * Whether rehypothecation of posted collateral is permitted
   *
   * For IM under BCBS-IOSCO rules, rehypothecation is prohibited.
   * For VM, rehypothecation may be permitted by bilateral agreement.
   */
  rehypothecation_allowed?: boolean;
}
/**
 * Single collateral eligibility entry.
 *
 * Defines eligibility criteria and haircut for a specific type of collateral.
 */
export interface CollateralEligibility {
  /**
   * Asset class
   */
  asset_class: CollateralAssetClass;
  /**
   * Concentration limit as fraction of total collateral (optional)
   *
   * E.g., 0.30 means max 30% of collateral can be this type.
   */
  concentration_limit?: number | null;
  /**
   * Additional FX haircut for currency mismatch (decimal)
   *
   * Applied when collateral currency differs from settlement currency.
   */
  fx_haircut_addon?: number;
  /**
   * Haircut as decimal (e.g., 0.02 = 2%)
   */
  haircut: number;
  /**
   * Remaining maturity constraints
   */
  maturity_constraints?: MaturityConstraints | null;
  /**
   * Minimum credit rating requirement (e.g., "A-", "BBB")
   *
   * If None, no rating constraint applies.
   */
  min_rating?: string | null;
}
/**
 * Maturity constraints for eligible collateral.
 *
 * Some CSAs restrict collateral based on remaining maturity to limit
 * duration risk in the collateral portfolio.
 */
export interface MaturityConstraints {
  /**
   * Maximum remaining years to maturity (if any)
   */
  max_remaining_years?: number | null;
  /**
   * Minimum remaining years to maturity (if any)
   */
  min_remaining_years?: number | null;
}
/**
 * Initial margin parameters.
 *
 * Initial margin is collateral posted to cover potential future exposure (PFE)
 * during the close-out period following a default. IM is required for
 * non-centrally cleared derivatives under BCBS-IOSCO rules.
 *
 * # Margin Period of Risk (MPOR)
 *
 * The MPOR determines the horizon over which PFE is calculated:
 * - Standard: 10 business days for bilateral derivatives
 * - Reduced: 5 days for certain liquid products
 */
export interface ImParameters {
  /**
   * IM calculation methodology.
   *
   * Options include SIMM, regulatory schedule, or CCP methodology.
   */
  methodology: ImMethodology;
  /**
   * Margin Period of Risk in business days.
   *
   * Standard is 10 days under BCBS-IOSCO. CCPs may use shorter periods.
   */
  mpor_days: number;
  /**
   * Minimum Transfer Amount for IM.
   *
   * Combined IM+VM MTA must not exceed €500,000 under BCBS-IOSCO.
   */
  mta: Money;
  /**
   * Whether IM must be held in a segregated account.
   *
   * Under BCBS-IOSCO, IM must be segregated with a third-party custodian
   * to protect it in case of the collecting party's insolvency.
   */
  segregated: boolean;
  /**
   * Group-level IM threshold allocated to this CSA by the caller.
   *
   * BCBS-IOSCO permits €50M aggregate threshold at group level.
   * Many large dealers operate with zero threshold by agreement.
   */
  threshold: Money;
}
/**
 * Variation margin parameters.
 *
 * These parameters govern the daily (or periodic) exchange of variation margin
 * under a CSA agreement. VM is exchanged to eliminate mark-to-market exposure.
 *
 * # ISDA CSA Standard Terms
 *
 * The 2016 VM CSA introduced standardized terms for variation margin:
 * - Zero threshold for in-scope entities
 * - Daily exchange with T+1 settlement
 * - Cash or highly liquid securities as collateral
 */
export interface VmParameters {
  /**
   * Margin call frequency.
   *
   * Under BCBS-IOSCO, daily margin exchange is required.
   */
  frequency: MarginTenor;
  /**
   * Independent Amount (IA) / Additional Margin.
   *
   * Fixed collateral amount required regardless of exposure.
   * Often used for credit enhancement or as a buffer.
   */
  independent_amount: Money;
  /**
   * Minimum Transfer Amount (MTA).
   *
   * Margin calls below MTA are not made. BCBS-IOSCO permits combined
   * IM+VM MTA up to €500,000 equivalent.
   */
  mta: Money;
  /**
   * Rounding increment for margin amounts.
   *
   * Margin calls are typically rounded to the nearest multiple of this amount.
   */
  rounding: Money;
  /**
   * Settlement lag in business days (T+n).
   *
   * Standard is T+1 for VM under 2016 VM CSA.
   */
  settlement_lag: number;
  /**
   * Threshold amount below which no margin is exchanged.
   *
   * Under BCBS-IOSCO rules for covered entities, VM threshold must be zero.
   * Legacy bilateral CSAs may have non-zero thresholds.
   */
  threshold: Money;
}
/**
 * European swaption instrument
 *
 * # Exercise lifecycle boundary
 *
 * `Instrument::value` prices the option claim through expiry. At expiry it
 * returns model-free intrinsic value; after expiry it returns zero. For
 * physical settlement, trade lifecycle infrastructure must materialize the
 * delivered [`InterestRateSwap`] from `underlying_fixed_leg`,
 * `underlying_float_leg`, `notional`, and `option_type`. This instrument does
 * not retain an exercised swap position after expiry.
 */
export interface Swaption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Cash settlement annuity method (only used when settlement = Cash).
   *
   * - `CollateralizedCashPrice` (default): Actual collateral-discounted fixed-leg annuity
   * - `ParYield`: Legacy flat-yield cash annuity
   * - `IsdaParPar`: Legacy par-par annuity from the discount curve
   * - `ZeroCoupon`: Single discount to swap maturity
   */
  cash_settlement_method: CashSettlementMethod;
  /**
   * Option expiry date
   */
  expiry: DateWire;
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
   * Notional amount of underlying swap
   */
  notional: Money;
  /**
   * Option type (payer or receiver swaption)
   */
  option_type: OptionType;
  /**
   * Optional SABR volatility model parameters
   */
  sabr_params?: SabrParameters | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement method (physical or cash)
   */
  settlement: SettlementType;
  /**
   * Complete fixed leg of the underlying swap.
   */
  underlying_fixed_leg: FixedLegSpec;
  /**
   * Complete floating leg of the underlying swap.
   */
  underlying_float_leg: FloatLegSpec;
  /**
   * Volatility model (Black or Normal)
   */
  vol_model: VolatilityModel;
  /**
   * Volatility source ID for option pricing. A dated SABR cube needs an
   * ACT/365F expiry clock anchored at the valuation date.
   */
  vol_surface_id: Id;
}
/**
 * Parameters of a SABR backbone, with an optional signed rate displacement.
 */
export interface SabrParameters {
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
 * Waterfall specification for dynamic cash flow allocation.
 *
 * Defines the priority of payments and sweep mechanics for capital structure.
 *
 * Payment priorities and optional sweep / PIK controls model common leveraged
 * finance behavior where scheduled debt service, excess cash flow sweeps, and
 * equity leakage compete for the same cash pool.
 *
 * # Limitations
 *
 * - **Payment classes.** When `payment_classes` is empty, allocation within a
 *   category is single-class pro-rata (today's behavior). When classes are
 *   set, each category walks unique ranks and allocates pro-rata inside a
 *   class before the next class sees remaining cash.
 * - **Prepayment penalties, call premiums, and original issue discount (OID)
 *   are unsupported.** Prepayments (sweep, mandatory, voluntary) are applied
 *   at par with no penalty or premium, and no OID accretion is modeled.
 */
export interface WaterfallSpec {
  /**
   * Formula or node reference for the cash available to allocate.
   *
   * This is the cash pool **before debt service**: cash before the fees,
   * interest, amortization and prepayments this waterfall allocates. Point
   * it at a standalone cash or free-cash-flow node (`cash`,
   * `cash_available`, `free_cash_flow`). It may not depend on any
   * same-period `cs` component, directly or through the formulas and masks
   * of the nodes it names: every such component is an output of this
   * waterfall. A prior period read with `lag(...)` is allowed.
   *
   * A negative pool is a funding shortfall: it is reported and nothing is
   * allocated. The cash left after the payment stack is an equity
   * distribution when `Equity` is the terminal priority and retained cash
   * when `Equity` is absent.
   */
  available_cash_node: string;
  /**
   * Optional boolean gate controlling whether residual cash may be
   * distributed to equity. Requires `Equity` in `priority_of_payments`.
   */
  distribution_gate?: DistributionGateSpec | null;
  /**
   * Excess Cash Flow (ECF) sweep specification.
   * This specification and the `Sweep` payment priority must be supplied together.
   */
  ecf_sweep?: EcfSweepSpec | null;
  /**
   * The at-par mandatory prepayment: its amount and eligible facilities.
   *
   * Supplied together with `MandatoryPrepayment` in
   * `priority_of_payments`: neither is valid without the other.
   */
  mandatory_prepayment?: PrepaymentSpec | null;
  /**
   * Optional minimum cash reserve held before prepayments, sweeps, and
   * equity distributions: a node ID or inline formula in the waterfall
   * currency. Must be finite and non-negative and may not depend on a
   * same-period `cs` component.
   */
  minimum_cash_node?: string | null;
  /**
   * Payment classes for intra-category seniority (e.g. 1L then 2L).
   *
   * Empty means one implicit class: today's single-class pro-rata. When
   * non-empty, every contractual instrument must appear in exactly one
   * class, ranks and ids must be unique, and allocation walks rank order.
   */
  payment_classes?: PaymentClassSpec[];
  /**
   * PIK toggle specification for switching between cash and PIK interest
   */
  pik_toggle?: PikToggleSpec | null;
  /**
   * Priority order of payments (default: Fees > Interest > Amortization > Equity).
   * Include each prepayment priority explicitly alongside its sizing configuration.
   */
  priority_of_payments?: PaymentPriority[];
  /**
   * Event-driven mandatory proceeds sweeps (asset sales, debt/equity
   * issuance, insurance/condemnation recoveries, extraordinary receipts)
   * executed at [`PaymentPriority::MandatoryPrepayment`] alongside (or
   * instead of) [`mandatory_prepayment`](Self::mandatory_prepayment).
   */
  proceeds_sweeps?: StatementProceedsSweepSpec[];
  /**
   * Reserve accounts (e.g. DSRA, cash-trap accounts) funded, drawn, or
   * released at the `Reserve` priority rung.
   *
   * Supplied together with `PaymentPriority::Reserve` in
   * `priority_of_payments`: neither is valid without the other.
   */
  reserves?: ReserveSpec[];
  /**
   * Optional dynamic revolving-credit liquidity plug that auto-draws to
   * cover cash shortfalls / minimum-cash deficits and auto-repays drawn
   * revolvers from excess cash above `minimum_cash_node`.
   */
  revolver_liquidity?: RevolverLiquiditySpec | null;
  /**
   * The at-par voluntary prepayment: its amount and eligible facilities.
   *
   * Supplied together with `VoluntaryPrepayment` in
   * `priority_of_payments`: neither is valid without the other.
   */
  voluntary_prepayment?: PrepaymentSpec | null;
}
/**
 * Conditional gate controlling whether residual cash may be distributed to equity.
 *
 * In each period with residual cash after the payment stack, `condition` is
 * evaluated as a strict Boolean expression (truthiness is never inferred).
 * When `true`, residual cash flows to `Equity`; when `false`, distributions
 * are blocked and residual cash is either swept to `trap_sweep_facilities`
 * (if set) or retained on the balance sheet in `retained_cash`.
 */
export interface DistributionGateSpec {
  /**
   * Strict Boolean DSL expression (e.g., `"lag(dscr, 1) >= 1.25"`).
   * May not depend on a same-period `cs` component.
   */
  condition: string;
  /**
   * Optional facilities to sweep trapped cash into when the gate is closed.
   * When `None`, trapped cash stays in `retained_cash`.
   */
  trap_sweep_facilities?: FacilitySelection | null;
}
/**
 * Excess Cash Flow (ECF) sweep specification.
 *
 * The agreement's formula is elected in full: a cash measure, each
 * deduction and each credit. Nothing is deducted automatically.
 *
 * ```text
 * ECF     = cash_measure - Σ deductions + Σ credits
 * request = sweep_percentage × ECF   when ECF is positive, otherwise zero
 * ```
 *
 * The request is paid at par from the cash the earlier priorities left, up
 * to the eligible principal net of reserves. It is sized, paid and applied
 * to principal in the same reporting period.
 *
 * # References
 *
 * - Fixed-income and leverage context: `docs/REFERENCES.md#tuckman-serrat-fixed-income`
 */
export interface EcfSweepSpec {
  /**
   * Formula or node for the agreement's cash measure before deductions
   * (for example `ebitda`), in the waterfall currency. Signed and finite.
   * It may not depend on a same-period `cs` component.
   */
  cash_measure: string;
  /**
   * Amounts added to the cash measure, each elected explicitly.
   */
  credits?: EcfTerm[];
  /**
   * Amounts subtracted from the cash measure, each elected explicitly.
   */
  deductions?: EcfTerm[];
  /**
   * The facilities the sweep may repay.
   */
  facilities: FacilitySelection;
  /**
   * Days from the close of the measured period to the date the sweep is
   * due. When set, the amount measured in a period is a dated obligation:
   * it is paid in the period that contains its due date, and what cash or
   * eligible principal cannot pay is carried as arrears and paid first at
   * the next sweep. `0` is due at the close of the measured period. When
   * omitted the sweep is paid in the period it is measured and an unpaid
   * amount is reported, not carried.
   */
  payment_lag_days?: number | null;
  /**
   * Optional metric-driven step-down schedule (for example 50% sweep
   * stepping down to 25% at 4.0x leverage and 0% at 3.5x). When set, the
   * matching tier's percentage overrides `sweep_percentage`; values above
   * every tier keep `sweep_percentage`.
   */
  step_down?: EcfStepDownSpec | null;
  /**
   * Fraction of positive ECF to sweep: a decimal in `[0, 1]` (0.5 for 50%).
   */
  sweep_percentage: number;
}
/**
 * Metric-driven step-down schedule for an excess-cash-flow sweep.
 *
 * The step-down metric (either an explicit pre-waterfall `metric` expression
 * or the built-in DAG-safe `pre_sweep_leverage` ratio) is evaluated each
 * period and compared against `tiers` in ascending `max_threshold` order. The
 * first tier satisfying `metric <= tier.max_threshold` supplies the effective
 * sweep percentage; values strictly above the highest tier use
 * [`EcfSweepSpec::sweep_percentage`].
 */
export interface EcfStepDownSpec {
  /**
   * Node reference or formula (for example `"lag(first_lien_net_leverage, 1)"`).
   * Must evaluate to a finite number and may not depend on a same-period `cs`
   * component. Required unless `pre_sweep_leverage` is set; must be empty
   * when `pre_sweep_leverage` is set.
   */
  metric?: string;
  /**
   * Built-in DAG-safe pre-sweep leverage metric evaluated inline at the
   * `Sweep` rung. Mutually exclusive with `metric`.
   */
  pre_sweep_leverage?: PreSweepLeverageSpec | null;
  /**
   * Non-empty tiers ordered strictly ascending by `max_threshold`.
   *
   * @minItems 1
   */
  tiers: [EcfSweepTier, ...EcfSweepTier[]];
}
/**
 * Built-in DAG-safe pre-sweep leverage ratio (`pre_sweep_debt / eval(denominator)`).
 *
 * Evaluated inline at the `Sweep` rung from each selected facility's remaining
 * economic principal prior to the sweep divided by `denominator`, avoiding
 * same-period circularity in the statement graph.
 */
export interface PreSweepLeverageSpec {
  /**
   * Node reference or formula for the denominator (for example `"ebitda"` or
   * `"ltm_ebitda"`), in the waterfall currency. May not depend on a
   * same-period `cs` component.
   */
  denominator: string;
  /**
   * Facilities whose pre-sweep economic principal balance forms the numerator.
   */
  facilities: FacilitySelection;
}
/**
 * One threshold rung of an excess-cash-flow step-down schedule.
 */
export interface EcfSweepTier {
  /**
   * Inclusive upper bound on the step-down metric (e.g. `3.5` for 3.5x
   * leverage). Tiers must be strictly ascending.
   */
  max_threshold: number;
  /**
   * Fraction of positive ECF to sweep when this tier matches: a decimal
   * in `[0, 1]` (`0.25` for 25%).
   */
  sweep_percentage: number;
}
/**
 * An at-par mandatory or voluntary prepayment.
 */
export interface PrepaymentSpec {
  /**
   * Formula or node for the amount requested in the period, in the
   * waterfall currency. It must be finite and non-negative: a negative
   * request is an error, not zero. It may not depend on a same-period
   * `cs` component.
   */
  amount: string;
  /**
   * The facilities the prepayment may repay.
   */
  facilities: FacilitySelection;
}
/**
 * A seniority class for intra-category waterfall allocation.
 */
export interface PaymentClassSpec {
  /**
   * Class identifier (e.g. `"1L"`).
   */
  id: string;
  /**
   * Instrument ids that belong to this class. Each instrument may appear
   * in at most one class.
   */
  instrument_ids: string[];
  /**
   * Seniority rank; `0` is most senior. Ranks must be unique.
   */
  rank: number;
}
/**
 * PIK toggle: the modeled exercise of a borrower's PIK election.
 *
 * In each forecast period the liquidity metric is compared with the
 * threshold. A metric below the threshold requests PIK and a metric at or
 * above it requests the loan's base coupon terms. The request takes effect
 * at the start of each listed loan's next coupon period after the period
 * close, never on a coupon already running, and is applied through the
 * loan's own coupon terms: the elected share of each covered coupon is zero
 * cash and capitalizes once, on the coupon date. Overdue cash interest and
 * fees stay cash claims and are never capitalized by an election.
 *
 * Actual periods are not exercised: record a historical election on the
 * loan itself (`covenants.pik_toggles`).
 *
 * The threshold is in the units of `liquidity_metric`.
 */
export interface PikToggleSpec {
  /**
   * The loans authorized to elect PIK, one entry each. Must not be empty.
   *
   * @minItems 1
   */
  elections: [PikElectionSpec, ...PikElectionSpec[]];
  /**
   * Node reference or formula for the liquidity metric (for example
   * `"cash_balance"` or `"ebitda / interest_expense"`). It must evaluate to
   * a finite number in every forecast period.
   */
  liquidity_metric: string;
  /**
   * Finite threshold in the metric's units: a metric below it requests
   * PIK, a metric at or above it requests the base coupon terms.
   */
  threshold: number;
}
/**
 * One loan's PIK authorization under a [`PikToggleSpec`].
 */
export interface PikElectionSpec {
  /**
   * Term loan authorized to elect PIK.
   */
  instrument_id: string;
  /**
   * Minimum number of consecutive coupon periods a PIK election lasts,
   * counting the first elected period. With `0` a request for cash before
   * the election starts withdraws it; with `1` an election, once made,
   * covers its first coupon period.
   */
  min_coupon_periods?: number;
  /**
   * Days of notice an election needs: it takes effect at the first coupon
   * period that starts at least this many days after the close of the
   * period that observed the metric. `0` is the next coupon period.
   */
  notice_days?: number;
  /**
   * Share of each elected coupon that capitalizes, a decimal in `(0, 1]`
   * (`0.4` capitalizes 40% and pays 60% in cash; `1` is full PIK).
   */
  pik_fraction: DecimalWire;
  /**
   * Optional interest-rate margin step-up in basis points applied while the
   * PIK election is active (for example `75` for +75 bp during PIK, stepped
   * back down when reverting to cash). Defaults to `0`.
   */
  pik_margin_step_bp?: DecimalWire;
}
/**
 * Statement-level event-driven mandatory proceeds sweep specification.
 *
 * Evaluated at [`PaymentPriority::MandatoryPrepayment`] alongside (or instead
 * of) [`WaterfallSpec::mandatory_prepayment`]. Reads `proceeds_expression`
 * (and optional `reinvestment_expression`) per period and applies [`rule`](Self::rule)
 * (`de_minimis_threshold`, `sweep_percentage`, `reinvestment_window_days`).
 * When `rule.reinvestment_window_days` is set, un-reinvested proceeds become
 * dated obligations due `close + window_days`, paid in the period containing
 * their due date with unpaid arrears carried forward.
 */
export interface StatementProceedsSweepSpec {
  /**
   * Eligible borrowing facilities that receive the mandatory prepayment.
   */
  facilities: FacilitySelection;
  /**
   * Pre-waterfall node or formula yielding non-negative net proceeds for
   * the period in the waterfall currency (zero in periods with no event).
   */
  proceeds_expression: string;
  /**
   * Optional pre-waterfall node or formula yielding the reinvested portion
   * of proceeds in the waterfall currency (`0 <= reinvested <= proceeds`).
   */
  reinvestment_expression?: string | null;
  /**
   * Contractual proceeds sweep rule (source, sweep percentage, optional
   * de-minimis threshold, optional reinvestment window, optional order).
   */
  rule: ProceedsSweepRule;
}
/**
 * Multi-period waterfall reserve account (for example a DSRA or cash-trap account).
 */
export interface ReserveSpec {
  /**
   * Allow drawing this reserve to cover scheduled debt service (`Fees`,
   * `Interest`, `Amortization`) before shortfalls or revolver draws occur.
   * Defaults to `true`.
   */
  allow_debt_service_draw?: boolean;
  /**
   * Optional inline cash-trap trigger trapping excess cash into this account.
   */
  cash_trap?: CashTrapSpec | null;
  /**
   * Unique non-empty reserve account identifier (for example `"dsra"`).
   */
  id: string;
  /**
   * Opening balance carried into the first period of the model (non-negative).
   */
  opening_balance: Money;
  /**
   * Release balance above `target` back into waterfall cash when no cash
   * trap is active. Defaults to `true`.
   */
  release_excess?: boolean;
  /**
   * Optional facilities to sweep trapped cash into instead of retaining it
   * in the reserve balance.
   */
  sweep_trapped_to?: FacilitySelection | null;
  /**
   * Target balance rule evaluated each period at the `Reserve` rung.
   */
  target: ReserveTargetSpec;
}
/**
 * Cash-trap trigger attached to a waterfall reserve account.
 */
export interface CashTrapSpec {
  /**
   * Fraction of remaining excess cash to trap while triggered, in `(0, 1]`.
   * Defaults to `1.0`.
   */
  trap_percentage?: number;
  /**
   * Trigger condition that activates cash trapping.
   */
  trigger: CashTrapTrigger;
}
/**
 * Dynamic revolving-credit liquidity plug for the waterfall.
 *
 * In forecast periods, `auto_draw` draws listed revolvers (in order, up to
 * each facility's period-close undrawn commitment) whenever pre-debt-service
 * cash is below scheduled debt service plus `minimum_cash_node`. Excess cash
 * above `minimum_cash_node` automatically repays drawn balances on listed
 * revolvers ahead of other prepayments when `auto_repay` is enabled. Actual
 * periods are never modified.
 */
export interface RevolverLiquiditySpec {
  /**
   * Automatically draw available commitment to cover operating shortfalls,
   * scheduled debt service, and `minimum_cash_node`. Defaults to `true`.
   */
  auto_draw?: boolean;
  /**
   * Automatically repay drawn balances on `facility_ids` from excess cash
   * above `minimum_cash_node`. Defaults to `true`.
   */
  auto_repay?: boolean;
  /**
   * Non-empty, unique list of revolving-credit facility IDs in draw order.
   *
   * @minItems 1
   */
  facility_ids: [string, ...string[]];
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
 * Serializable check suite: built-in checks, formula checks and filtering configuration.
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
 * Parameters of [`ForecastSpec::CurvePct`].
 */
export interface CurvePctParams {
  /**
   * Growth rate per forecast period as decimals, one per period in order.
   */
  curve: number[];
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
}
/**
 * One period of a dated statement export: the anchor date, the period and its typed cell.
 */
export interface DatedCell {
  /**
   * The typed cell: an exact amount or scalar, or its missing, masked or
   * unavailable state.
   */
  cell: ResultCell;
  /**
   * Anchor date selected by the export's [`PeriodDateConvention`].
   */
  date: string;
  /**
   * Period the cell belongs to.
   */
  period_id: PeriodId;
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
 * Parameters of [`ForecastSpec::Normal`] and [`ForecastSpec::LogNormal`].
 */
export interface DistributionParams {
  /**
   * Correlation with `correlation_with`, in [-1, 1]; Monte Carlo evaluation only.
   */
  correlation?: number | null;
  /**
   * Node whose shocks this one correlates with; Monte Carlo evaluation only.
   */
  correlation_with?: string | null;
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Mean shock per period, as the method applies it.
   */
  mean: number;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Random seed; the same seed reproduces the same path.
   */
  seed: string;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
  /**
   * Standard deviation of the shock per period; non-negative.
   */
  std_dev: number;
}
/**
 * Parameters of [`ForecastSpec::FadeToTarget`].
 */
export interface FadeToTargetParams {
  /**
   * Periods to close half the gap; required for, and legal only with, the exponential shape.
   */
  half_life?: number | null;
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Path to the target; defaults to linear.
   */
  shape: ForecastFadeShape;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
  /**
   * Terminal level, in the line's base units.
   */
  target: number;
}
/**
 * Versioned financial statement model specification.
 */
export interface FinancialModelSpec {
  /**
   * Capital structure specification (optional)
   */
  capital_structure?: CapitalStructureSpec | null;
  /**
   * Unique model identifier
   */
  id: string;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Map of node_id → NodeSpec
   */
  nodes: {
    [k: string]: NodeSpec;
  };
  /**
   * Period plan: the ordered periods (quarters, months, etc.) with the
   * calendar context they belong to, retained once (record
   * CORE-CONVENTIONS-014 #4).
   *
   * Evaluation follows this order end-to-end (dependency resolution and time-series
   * helpers assume a single coherent timeline).
   */
  periods: PeriodPlan;
  /**
   * Required schema version. Only version `1` is accepted.
   */
  schema_version: SchemaVersion;
  /**
   * Identity of the source snapshot the explicit observations were taken
   * from, for example `"FY2025-10K-original"`.
   *
   * Required for an evaluation with an observation cutoff. Keep a revised
   * set of observations in a model with a different snapshot identity, so
   * a dated evaluation can replay the information set of its day.
   */
  source_snapshot?: string | null;
}
/**
 * Specification for a single node (metric/line item) in the financial model.
 *
 * A node can be:
 * - **Value**: Explicit values only
 * - **Calculated**: Formula-derived only
 * - **Mixed**: Value OR Forecast OR Formula (precedence: Value > Forecast > Formula)
 */
export interface NodeSpec {
  /**
   * Publication date of each explicit period value.
   *
   * An evaluation with an observation cutoff reads an observation only
   * when this date is on or before the cutoff, and needs a date for every
   * observation in an actual period. An explicit value in a forecast
   * period without a date is a forecast assumption, not a published
   * observation, and is always visible.
   */
  availability_dates?: {
    [k: string]: DateWire;
  };
  /**
   * Forecast specification (for Mixed nodes)
   */
  forecast?: ForecastSpec | null;
  /**
   * Formula text (for Calculated and Mixed nodes)
   */
  formula_text?: string | null;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Human-readable name (optional)
   */
  name?: string | null;
  /**
   * Unique identifier for this node
   */
  node_id: Id;
  /**
   * Node computation type
   */
  node_type: NodeType;
  /**
   * How this line rolls up to a coarser reporting frequency. A rollup uses
   * its own per-line method first, then this; a line with neither fails
   * the rollup. Tags never choose a method.
   */
  rollup?: RollupMethod | null;
  /**
   * Tags for grouping/filtering
   */
  tags?: string[];
  /**
   * Value type (monetary with currency or scalar)
   */
  value_type?: NodeValueType | null;
  /**
   * Explicit values per period (for Value and Mixed nodes)
   */
  values?: {
    [k: string]: AmountOrScalar;
  } | null;
  /**
   * Where clause for conditional evaluation (optional)
   */
  where_text?: string | null;
}
/**
 * Parameters of [`ForecastSpec::GrowthPct`].
 */
export interface GrowthPctParams {
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Growth per period as a decimal: 0.03 = 3%.
   */
  rate: number;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
}
/**
 * Parameters of [`ForecastSpec::Override`].
 */
export interface OverrideParams {
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Exact levels by period id, in the line's base units; other periods carry forward.
   */
  overrides: {
    [k: string]: number;
  };
}
/**
 * Parameters of [`ForecastSpec::TimeSeries`].
 */
export interface TimeSeriesParams {
  /**
   * Level smoothing in (0, 1); required for the exponential method.
   */
  alpha?: number | null;
  /**
   * Trend smoothing in (0, 1); required for the exponential method.
   */
  beta?: number | null;
  /**
   * At least two observations in the line's base units, oldest first,
   * from consecutive reporting slots of the model's frequency; the last
   * one is the slot that ends where the forecast opens.
   */
  historical: number[];
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Trend model; required.
   */
  method: ForecastTrendMethod;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Trend damping in (0, 1]; legal only with the exponential method.
   */
  phi?: number | null;
  /**
   * Averaging window in periods; required for the moving-average method.
   */
  window?: number | null;
}
/**
 * Parameters of [`ForecastSpec::Seasonal`].
 */
export interface SeasonalParams {
  /**
   * Trend growth per period as a decimal: 0.03 = 3%; defaults to none.
   */
  growth?: number | null;
  /**
   * Observations in the line's base units, oldest first; at least two full cycles.
   */
  historical: number[];
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * How the seasonal pattern combines with the trend.
   */
  mode: SeasonalMode;
  /**
   * Periods per seasonal cycle.
   */
  season_length: number;
}
/**
 * Parameters of [`ForecastSpec::MeanReverting`].
 */
export interface MeanRevertingParams {
  /**
   * Correlation with `correlation_with`, in [-1, 1]; Monte Carlo evaluation only.
   */
  correlation?: number | null;
  /**
   * Node whose shocks this one correlates with; Monte Carlo evaluation only.
   */
  correlation_with?: string | null;
  /**
   * Long-run level the process reverts to, in the line's base units.
   */
  long_run_mean: number;
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Fraction of the gap closed each period, a decimal in (0, 1].
   */
  reversion_speed: number;
  /**
   * Random seed; the same seed reproduces the same path.
   */
  seed: string;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
  /**
   * Standard deviation of the shock per period; non-negative.
   */
  std_dev: number;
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
  seed: string;
  /**
   * Effective PCG64 starting state.
   */
  state: string;
  /**
   * Effective PCG64 stream selector.
   */
  stream: string;
  /**
   * Version of the mapping from the key to the stream.
   */
  stream_version: number;
}
/**
 * Individual metric definition.
 *
 * Each definition maps directly to a JSON object in a registry file and is
 * converted into a [`NodeSpec`](crate::types::NodeSpec) when registered.
 */
export interface MetricDefinition {
  /**
   * Category for grouping (e.g., "margins", "returns", "leverage")
   */
  category?: string | null;
  /**
   * Description of what this metric represents
   */
  description?: string | null;
  /**
   * Formula text (in statements DSL)
   */
  formula: string;
  /**
   * Unique identifier within the namespace
   */
  id: string;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Human-readable name
   */
  name: string;
  /**
   * List of required node dependencies
   */
  requires?: string[];
  /**
   * How the metric combines over the source periods of a coarser period
   * when results are rolled up. A ratio or a multiple declares `formula`
   * so it is recomputed from the rolled-up inputs and a flow declares
   * `sum`; a metric that leaves this unset needs a method in the rollup
   * request.
   */
  rollup?: RollupMethod | null;
  /**
   * Tags for filtering/searching
   */
  tags?: string[];
  /**
   * Unit type (percentage, currency, ratio, count)
   */
  unit_type?: UnitType | null;
}
/**
 * Namespaced catalog of reusable metric definitions.
 */
export interface MetricRegistry {
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * List of metric definitions contained in the registry
   */
  metrics: MetricDefinition[];
  /**
   * Namespace for all metrics in this registry (e.g., "fin", "custom")
   */
  namespace: string;
  /**
   * Required schema version. Only numeric `1` is accepted.
   */
  schema_version: SchemaVersion;
}
/**
 * Overall and per-period breach probabilities, breached path counts, and undefined-base counts from Monte Carlo evaluation.
 */
export interface MonteCarloBreachResult {
  /**
   * Number of distinct paths that breached in at least one forecast period.
   */
  breached_paths: number;
  /**
   * Per-forecast-period breach probability in timeline order.
   */
  by_period: {
    [k: string]: number;
  };
  /**
   * Simulated metric / node identifier tested.
   */
  metric: string;
  /**
   * Total number of simulated paths.
   */
  n_paths: number;
  /**
   * Fraction of simulated paths breaching in at least one forecast period.
   */
  overall_probability: number;
  /**
   * Number of distinct paths that produced an `UndefinedBase` observation in
   * at least one forecast period.
   */
  undefined_base_paths: number;
}
/**
 * Directional breach test (above or below threshold, optional step-downs and distressed-tail counting) over Monte Carlo paths.
 */
export interface MonteCarloBreachSpec {
  /**
   * When `true`, treat `Unavailable(UndefinedBase)` samples (such as
   * leverage when EBITDA turns zero or negative) as breaches.
   */
  count_undefined_base_as_breach?: boolean;
  /**
   * Breach comparison direction (`above` or `below`).
   */
  direction: BreachDirection;
  /**
   * Simulated metric / node identifier to test.
   */
  metric: string;
  /**
   * Optional per-period step-down or step-up thresholds overriding
   * `threshold` for specific forecast periods.
   */
  period_thresholds?: {
    [k: string]: AmountOrScalar;
  };
  /**
   * Uniform threshold in the metric's units applied to every forecast period
   * not overridden in `period_thresholds`.
   */
  threshold: AmountOrScalar;
}
/**
 * Path count, seed and reported percentiles of a Monte Carlo statement-model evaluation.
 */
export interface MonteCarloConfig {
  /**
   * Whether to include the long-format path table in serialized results.
   */
  include_path_data?: boolean;
  /**
   * Node identifiers to report. Required: at least one, each a node of
   * the model, none repeated. Only these are sampled and stored.
   */
  metrics: string[];
  /**
   * Number of Monte Carlo paths to simulate: at least one, and at most
   * `u32::MAX`, the path-identifier domain.
   */
  n_paths: number;
  /**
   * Probability levels to compute, each finite in `[0, 1]` and distinct.
   * Omitted or empty selects `0.05`, `0.5` and `0.95`.
   */
  percentiles?: number[];
  /**
   * Base random seed used to derive per-path streams: an exact unsigned
   * 64-bit integer, a canonical decimal string in JSON (`"42"`, never the
   * number `42`) so every host carries it exactly.
   */
  seed: string;
  /**
   * Treat `Unavailable(UndefinedBase)` samples (for example `debt_to_ebitda`
   * when a severe recession path produces non-positive EBITDA) as distressed
   * tail observations rather than marking the entire run incomplete.
   *
   * Other unavailability reasons (`MissingInput`, `Masked`, etc.) still
   * produce `MonteCarloIncomplete`. Defaults to `false`.
   */
  undefined_base_as_tail?: boolean;
}
/**
 * Why a Monte Carlo run published no statistics.
 *
 * A run is complete only when every path has a value for every requested
 * metric in every forecast period.
 */
export interface MonteCarloIncomplete {
  /**
   * First metric, in the requested order, with a sample without a value.
   */
  metric: string;
  /**
   * Number of samples without a value across the run.
   */
  missing_samples: number;
  /**
   * Lowest path with such a sample for that metric and period.
   */
  path: number;
  /**
   * First forecast period of that metric with such a sample.
   */
  period: PeriodId;
  /**
   * Why that cell had no value: `missing`, `masked`, or the reason an
   * unavailable cell gives (for example `missing_peer_shock`).
   */
  reason: string;
}
/**
 * Percentile summaries of a Monte Carlo statement-model evaluation.
 */
export interface MonteCarloResults {
  /**
   * Forecast (non-actual) periods included in the simulation.
   */
  forecast_periods: PeriodId[];
  /**
   * Why no statistics were published, when a requested sample had no
   * value on some path. `None` for a complete run.
   */
  incomplete?: MonteCarloIncomplete | null;
  /**
   * The metrics requested, in order.
   */
  metrics: string[];
  /**
   * Number of Monte Carlo paths simulated.
   */
  n_paths: number;
  /**
   * Optional full path data in long-format table form.
   */
  path_data?: TableEnvelope | null;
  /**
   * Aggregated percentile results: `metric → PercentileSeries`, in the
   * requested metric order. Empty when the run is incomplete.
   */
  percentile_results: {
    [k: string]: PercentileSeries;
  };
  /**
   * Percentiles computed for each metric/period.
   */
  percentiles: number[];
  /**
   * Identified model, observation cut and valuation date for every retained path.
   */
  provenance: RunProvenance;
  /**
   * The run's exact base seed, a decimal string in JSON: an unsigned
   * 64-bit value does not fit a JavaScript number.
   */
  seed: string;
  /**
   * Version of the mapping from the seed, path and node to a random
   * stream. With the seed it replays any path from the result alone.
   */
  stream_version: number;
  /**
   * Distinct warnings raised in the simulated forecast periods, each
   * reported once however many paths raised it, in a canonical sorted
   * order. Warnings in actual periods are omitted: those periods are not
   * simulated and every path repeats the deterministic evaluation's.
   */
  warnings?: EvalWarning[];
  [k: string]: unknown;
}
/**
 * Serializable columnar table envelope.
 *
 * Tables preserve column order and validate that every column has the same row
 * count. Optional metadata can record domain-specific hints such as which
 * column is a metric, what a numeric field represents, or how a host-language
 * binding should interpret the data.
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
 * Per-metric percentile time series.
 */
export interface PercentileSeries {
  /**
   * Metric / node identifier.
   */
  metric: string;
  /**
   * Number of samples behind each quantile: the path count.
   */
  sample_count: number;
  /**
   * Count of `Unavailable(UndefinedBase)` tail observations per forecast
   * period when `undefined_base_as_tail` is enabled. Omitted for periods
   * with zero undefined-base samples.
   */
  undefined_base_counts?: {
    [k: string]: number;
  };
  /**
   * Units of every value: scalar, or money in one currency.
   */
  value_type: NodeValueType;
  /**
   * Period → `(probability, value)` pairs in ascending probability. The
   * value is the R-7 sample quantile, in `value_type` units. When
   * `undefined_base_as_tail` is enabled, quantiles are computed over finite
   * observations and periods where all paths were `UndefinedBase` hold an
   * empty vector.
   */
  values: {
    [k: string]: [number, number][];
  };
  [k: string]: unknown;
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
 * Financial statement normalization policy and adjustment catalog.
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
 * Per-period normalization outcome: base value, applied adjustments and final value.
 */
export interface NormalizationResult {
  /**
   * Share of the adjusted metric attributable to applied adjustments
   * (`total_applied_adjustments / final_value`) as a decimal fraction when
   * `final_value > 0`. `None` when unavailable or when `final_value <= 0`.
   */
  addbacks_pct_of_adjusted?: number | null;
  /**
   * The bridge rows in declaration order. Empty when the period is
   * unavailable.
   */
  adjustments?: AppliedAdjustment[];
  /**
   * The reported value of the target node. Absent when the period is
   * unavailable because the target itself has no value.
   */
  base_value?: AmountOrScalar | null;
  /**
   * Per-basket cap utilization and haircut summaries, in basket declaration
   * order. Empty when no baskets are configured or the period is unavailable.
   */
  baskets?: AppliedBasketCap[];
  /**
   * The adjusted value. Absent when the period is unavailable.
   */
  final_value?: AmountOrScalar | null;
  /**
   * The period this result applies to
   */
  period: PeriodId;
  /**
   * Signed sum of all applied adjustment amounts after individual and
   * basket caps (`final_value - base_value`). Absent when unavailable.
   */
  total_applied_adjustments?: AmountOrScalar | null;
  /**
   * Non-negative total magnitude removed by individual and shared basket
   * caps (`Σ (|raw_i| - |applied_i|)`). Absent when unavailable.
   */
  total_cap_haircut?: AmountOrScalar | null;
  /**
   * Signed sum of all raw adjustment amounts before individual or basket
   * caps. Absent when the period is unavailable.
   */
  total_raw_adjustments?: AmountOrScalar | null;
  /**
   * Why the period has no adjusted value: the target, a percentage
   * reference or a cap base is missing, masked or unavailable. Absent
   * when the period has a value.
   */
  unavailable?: UnavailableReason | null;
  /**
   * Unit and currency shared by the base, adjustments, and final value.
   */
  value_type: NodeValueType;
}
/**
 * The monetary node, expected currency, sign convention, required periods and anchor date a pricing caller reads.
 */
export interface PricingFlowSelection {
  /**
   * Currency every amount must carry. No FX is applied.
   */
  currency: Currency;
  /**
   * Anchor date of each period.
   */
  date_convention: PeriodDateConvention;
  /**
   * Monetary node to read.
   */
  node_id: string;
  /**
   * Periods the schedule requires, in any order. Each must hold an amount.
   */
  periods: PeriodId[];
  /**
   * Sign convention of the node's amounts.
   */
  sign: FlowSign;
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
 * Target frequency and per-node methods for rolling statement results up to coarser periods.
 */
export interface RollupSpec {
  /**
   * Target frequency: `quarterly`, `semi_annual` or `annual`. It must be
   * coarser than the model's periods and hold a whole number of them
   * (monthly into quarterly, semi-annual or annual; quarterly into
   * semi-annual or annual; semi-annual into annual).
   */
  frequency: PeriodKind;
  /**
   * Rollup method per node id, overriding the node's own declaration. A
   * node not listed uses its declared [`NodeSpec::rollup`]; a node with
   * neither fails the rollup.
   *
   * [`NodeSpec::rollup`]: crate::types::NodeSpec::rollup
   */
  methods?: {
    [k: string]: RollupMethod;
  };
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
   * Numeric mode used for evaluation
   */
  numeric_mode?: StatementNumericMode;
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
 * Versioned financial statement evaluation result.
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
