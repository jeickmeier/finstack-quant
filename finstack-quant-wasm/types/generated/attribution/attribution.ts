// Generated from the finstack-quant-attribution JSON schemas by scripts/generate-contract-types.mjs. Do not edit.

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
 * Source provenance of an issuer's idiosyncratic vol estimate.
 */
export type AdderVolSource =
  | "from_history"
  | {
      bucket_peer_proxy: {
        /**
         * Dotted bucket path used as proxy (e.g. `"IG.EU.FIN"`).
         */
        peer_bucket: string;
      };
    }
  | "caller_supplied"
  | "default";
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
 * Unit of a tenor period.
 */
export type TenorUnit = "days" | "weeks" | "months" | "years";
/**
 * Finite JSON number in the open interval `(0, 1)`.
 */
export type OpenUnitIntervalF64Wire = number;
/**
 * VaR calculation method.
 */
export type VarMethod = "full_revaluation" | "taylor_approximation";
/**
 * Pool type classification.
 *
 * Distinguishes between generic (TBA-eligible) pools and specified pools
 * with known characteristics.
 */
export type PoolType = "generic" | "specified";
/**
 * Prepayment curve shape.
 */
export type PrepaymentModelSpec =
  | {
      /**
       * Annual decimal CPR in `[0, 1]`.
       */
      cpr: number;
      curve: "constant";
    }
  | {
      curve: "psa";
      /**
       * Speed multiplier (1.0 = 100% PSA)
       */
      speed_multiplier: number;
    }
  | {
      curve: "cmbs_lockout";
      /**
       * Number of months with zero prepayment (e.g., 60 for 5-year lockout)
       */
      lockout_months: number;
      /**
       * Annual decimal CPR after lockout, in `[0, 1]`.
       */
      post_lockout_cpr: number;
    }
  | {
      curve: "abs";
      /**
       * Monthly prepayment as a decimal fraction of the original balance
       * (`0.015` = 1.5% ABS).
       */
      speed: number;
    }
  | {
      curve: "vector";
      /**
       * Annual CPR per month of seasoning as decimals, month 1 first.
       */
      monthly_cpr: number[];
    };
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
 * Barrier-crossing detection policy for first-passage default simulation.
 *
 * `Discrete` only checks the barrier at grid points (fast but biased for
 * coarse time steps). `BrownianBridge` uses a Brownian-bridge crossing
 * probability between grid points to approximate continuous monitoring.
 */
export type BarrierCrossing = "discrete" | "brownian_bridge";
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
      prepay_default_correlation: number;
      structure: "flat";
    }
  | {
      inter_sector: number;
      intra_sector: number;
      prepay_default: number;
      structure: "sectored";
    }
  | {
      correlations: number[];
      labels: string[];
      structure: "matrix";
    };
/**
 * Default curve shape.
 */
export type DefaultModelSpec =
  | {
      /**
       * Annual decimal CDR in `[0, 1]`.
       */
      cdr: number;
      curve: "constant";
    }
  | {
      curve: "sda";
      /**
       * Speed multiplier (1.0 = 100% SDA)
       */
      speed_multiplier: number;
    }
  | {
      curve: "vector";
      /**
       * Annual CDR per month of seasoning as decimals, month 1 first.
       */
      monthly_cdr: number[];
    }
  | {
      /**
       * Cumulative net loss in percent of the original balance per month
       * of seasoning (`1.5` = 1.5%), non-decreasing, month 1 first; the
       * last value is held.
       */
      cumulative_net_loss_pct: number[];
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
       */
      annual_weights: number[];
      /**
       * Lifetime defaults as a decimal fraction of the original balance.
       */
      cumulative_default_rate: number;
      curve: "timing";
    };
/**
 * Stochastic default model specification.
 *
 * Allows default model selection and configuration without
 * constructing the full model.
 */
export type StochasticDefaultSpec =
  | (
      | {
          model: "deterministic";
          /**
           * Annual decimal CDR in `[0, 1]`.
           */
          cdr: number;
          curve: "constant";
          [k: string]: unknown;
        }
      | {
          model: "deterministic";
          curve: "sda";
          /**
           * Speed multiplier (1.0 = 100% SDA)
           */
          speed_multiplier: number;
          [k: string]: unknown;
        }
      | {
          model: "deterministic";
          curve: "vector";
          /**
           * Annual CDR per month of seasoning as decimals, month 1 first.
           */
          monthly_cdr: number[];
          [k: string]: unknown;
        }
      | {
          model: "deterministic";
          /**
           * Cumulative net loss in percent of the original balance per month
           * of seasoning (`1.5` = 1.5%), non-decreasing, month 1 first; the
           * last value is held.
           */
          cumulative_net_loss_pct: number[];
          curve: "cumulative_loss";
          /**
           * Loss severity as a decimal fraction of defaulted par in `(0, 1]`.
           */
          severity: number;
          [k: string]: unknown;
        }
      | {
          model: "deterministic";
          /**
           * Nonnegative relative weights by seasoning year. At least one weight must
           * be positive. For instance, `[1, 3]` allocates 25% and 75%.
           */
          annual_weights: number[];
          /**
           * Lifetime defaults as a decimal fraction of the original balance.
           */
          cumulative_default_rate: number;
          curve: "timing";
          [k: string]: unknown;
        }
    )
  | {
      /**
       * Base annual CDR
       */
      base_cdr: number;
      /**
       * Copula specification
       */
      copula_spec: CopulaSpec;
      /**
       * Asset correlation
       */
      correlation: number;
      model: "copula";
    }
  | {
      /**
       * Finite nonnegative intensity per year, with no probability upper bound.
       */
      base_hazard: number;
      /**
       * Asset correlation
       */
      correlation?: number;
      /**
       * Loading (β) on the systematic factor, clamped to [-1, 1]
       */
      factor_loading: number;
      /**
       * Mean reversion speed
       */
      mean_reversion: number;
      model: "intensity_process";
      /**
       * Intensity volatility
       */
      volatility: number;
    }
  | {
      /**
       * Base deterministic default specification
       */
      base_spec: DefaultModelSpec;
      /**
       * CDR volatility
       */
      cdr_volatility: number;
      /**
       * Factor loading
       */
      factor_loading: number;
      model: "factor_correlated";
    };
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
       * Volatility of the factor loading (correlation vol proxy)
       */
      loading_volatility: number;
      type: "random_factor_loading";
    }
  | {
      type: "multi_factor";
    };
/**
 * Stochastic prepayment model specification.
 *
 * Allows prepayment model selection and configuration without
 * constructing the full model, enabling serialization and deferred construction.
 */
export type StochasticPrepaySpec =
  | (
      | {
          model: "deterministic";
          /**
           * Annual decimal CPR in `[0, 1]`.
           */
          cpr: number;
          curve: "constant";
          [k: string]: unknown;
        }
      | {
          model: "deterministic";
          curve: "psa";
          /**
           * Speed multiplier (1.0 = 100% PSA)
           */
          speed_multiplier: number;
          [k: string]: unknown;
        }
      | {
          model: "deterministic";
          curve: "cmbs_lockout";
          /**
           * Number of months with zero prepayment (e.g., 60 for 5-year lockout)
           */
          lockout_months: number;
          /**
           * Annual decimal CPR after lockout, in `[0, 1]`.
           */
          post_lockout_cpr: number;
          [k: string]: unknown;
        }
      | {
          model: "deterministic";
          curve: "abs";
          /**
           * Monthly prepayment as a decimal fraction of the original balance
           * (`0.015` = 1.5% ABS).
           */
          speed: number;
          [k: string]: unknown;
        }
      | {
          model: "deterministic";
          curve: "vector";
          /**
           * Annual CPR per month of seasoning as decimals, month 1 first.
           */
          monthly_cpr: number[];
          [k: string]: unknown;
        }
    )
  | {
      /**
       * Base deterministic prepayment specification
       */
      base_spec: PrepaymentModelSpec;
      /**
       * CPR volatility (typical: 0.15-0.30)
       */
      cpr_volatility: number;
      /**
       * Factor loading (typical: 0.3-0.5)
       */
      factor_loading: number;
      model: "factor_correlated";
    }
  | {
      /**
       * Base CPR at full seasoning
       */
      base_cpr: number;
      /**
       * Burnout decay rate
       */
      burnout_rate: number;
      /**
       * CPR volatility
       */
      cpr_volatility?: number;
      /**
       * Factor loading for correlation
       */
      factor_loading?: number;
      model: "richard_roll";
      /**
       * AssetPool weighted average coupon
       */
      pool_coupon: number;
      /**
       * Refinancing sensitivity (gamma)
       */
      refi_sensitivity: number;
    }
  | {
      /**
       * CPR volatility for systematic prepayment shocks.
       */
      cpr_volatility?: number;
      /**
       * Factor loading for systematic prepayment shocks.
       */
      factor_loading?: number;
      /**
       * CPR in high prepayment regime
       */
      high_cpr: number;
      /**
       * CPR in low prepayment regime
       */
      low_cpr: number;
      model: "regime_switching";
      /**
       * Transition probability: high -> low (per month)
       */
      transition_down: number;
      /**
       * Transition probability: low -> high (per month)
       */
      transition_up: number;
    };
/**
 * Recovery model specification for configuration and serialization.
 *
 * Allows recovery model selection without constructing the full model.
 */
export type RecoverySpec =
  | {
      rate: ClosedUnitIntervalF64Wire;
      type: "constant";
    }
  | {
      /**
       * Systematic standard-normal loading in [-1, 1]; positive means low recovery in stress.
       */
      factor_correlation: CorrelationWire;
      /**
       * Zero-total-shock recovery location in [0, 1], not the unconditional mean.
       */
      mean_recovery: ClosedUnitIntervalF64Wire;
      /**
       * Local shock scale in [0, 0.5], not realized recovery standard deviation.
       */
      recovery_volatility: number;
      type: "market_correlated";
    };
/**
 * Finite JSON number in the closed interval `[0, 1]`.
 */
export type ClosedUnitIntervalF64Wire = number;
/**
 * Finite correlation coefficient in the closed interval `[-1, 1]`.
 */
export type CorrelationWire = number;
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
         * Units used for the bump magnitude.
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
         * Units used for the bump magnitude.
         */
        units: BumpUnits;
        /**
         * Volatility surfaces moved by the factor.
         */
        vol_surface_ids: string[];
      };
    };
/**
 * Units for the bump magnitude. These control normalization to fraction or factor.
 */
export type BumpUnits = "rate_bp" | "percent" | "fraction" | "factor";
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
 * Sole supported credit-factor-model contract marker.
 */
export type CreditFactorModelSchema = "finstack_quant.credit_factor_model/1";
/**
 * Whether the calibrator works in price-difference (return) or raw-level space.
 *
 * `Returns` (the default) matches the spec's reference math: `r_i(t) =
 * S_i(t) - S_i(t-1)` and the generic factor is differenced the same way.
 */
export type PanelSpace = "returns" | "levels";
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
         * Smoothing parameter λ ∈ (0, 1) used at calibration time.
         */
        lambda: number;
        /**
         * Annualized one-step-ahead variance forecast.
         */
        variance: number;
      };
    };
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
export type IndexationMethod = "canadian" | "tips" | "uk" | "french" | "japanese";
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
 * Interpolation strategy for [`ScalarTimeSeries`].
 */
export type SeriesInterpolation = "step" | "linear";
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
 * Settlement type for options
 */
export type SettlementType = "physical" | "cash";
/**
 * Volatility convention (Black lognormal or Bachelier normal) used to price
 * a swaption. Wire values: `black`, `normal`.
 */
export type VolatilityModel = "black" | "normal";
/**
 * Co-terminal vs non-co-terminal Bermudan exercise.
 *
 * This distinction affects pricing methodology and calibration:
 * - Co-terminal: All exercise dates lead to the same swap end date
 * - Non-co-terminal: Each exercise date may have a different remaining swap tenor
 */
export type BermudanType = "co_terminal" | "non_co_terminal";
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
 * Repo margin type.
 *
 * Different margin mechanisms offer varying levels of protection
 * and operational complexity.
 */
export type RepoMarginType = "none" | "mark_to_market" | "net_exposure" | "triparty";
/**
 * Type of repurchase agreement.
 */
export type RepoType = "term" | "open" | "overnight";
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
 * Accrual-start convention for the synthetic underlying CDS used by CDSO.
 */
export type ProtectionStartConvention = "spot" | "forward";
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
 * Lookback option type.
 */
export type LookbackType = "fixed_strike" | "floating_strike";
/**
 * Corporate-action treatment of historical equity price observations.
 */
export type EquityPriceSeriesPolicy = "adjusted" | "raw";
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
 * Pair/venue FX delta quoting convention selected by the contract.
 */
export type FxDeltaConventionKind = "spot" | "forward" | "premium_adjusted_spot" | "premium_adjusted_forward";
/**
 * Payout type for digital (binary) options.
 */
export type DigitalPayoutType = "cash_or_nothing" | "asset_or_nothing";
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
 * Touch type: one-touch (pays if barrier is hit) or no-touch (pays if not hit).
 */
export type TouchType = "one_touch" | "no_touch";
/**
 * Finite JSON number that is strictly greater than zero.
 *
 * This type is used by serde field adapters so runtime deserialization and
 * generated schemas enforce the same positive-number contract.
 */
export type PositiveF64Wire = number;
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
 * Final payoff type for autocallable products.
 */
export type FinalPayoffType =
  | {
      capital_protection: {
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
         * Decimal multiplier on the capped upside (1.0 = 100% participation).
         */
        participation_rate: number;
      };
    }
  | {
      knock_in_put: {
        /**
         * Put strike as a ratio of the initial level (`1.0` = 100%, the same
         * units as `final_barrier`); the put loss is
         * `max(strike_ratio - S_T / S_0, 0)`.
         */
        strike_ratio: number;
      };
    };
/**
 * Explicit stochastic model policy for path-dependent equity structures.
 */
export type EquityPathModel = "atm_term_gbm";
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
  | "lead"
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
 * At-the-money strike convention on [`FxDeltaVolSurface`].
 */
export type FxAtmConvention = "delta_neutral_straddle";
/**
 * Butterfly quote convention on [`FxDeltaVolSurface`].
 */
export type FxButterflyConvention = "smile";
/**
 * Delta convention governing how [`FxDeltaVolSurface`] maps wing deltas onto strikes.
 */
export type FxSurfaceDeltaConvention = "forward_unadjusted";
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
 * Snapshot of extractable model parameters from an instrument.
 *
 * Different instrument types have different model parameters that affect
 * pricing. This enum captures the relevant parameters for each type.
 */
export type ModelParamsSnapshot =
  | {
      structured_credit: {
        /**
         * Default model specification.
         */
        default_spec: DefaultModelSpec;
        /**
         * Prepayment model specification.
         */
        prepayment_spec: PrepaymentModelSpec;
        /**
         * Recovery model specification.
         */
        recovery_spec: RecoveryModelSpec;
      };
    }
  | {
      convertible: {
        /**
         * Conversion specification for convertible bonds.
         */
        conversion_spec: ConversionSpec;
      };
    }
  | "none";
/**
 * Exact schema marker accepted by attribution envelopes.
 */
export type AttributionSchema = "finstack_quant.attribution/1";
/**
 * Rounding modes supported by the library (record CORE-CONVENTIONS-012 #8).
 *
 * There is no default mode: every financial rounding names one explicitly.
 */
export type RoundingMode = "bankers" | "midpoint_away_from_zero" | "toward_zero" | "floor" | "ceil";
/**
 * Unit of a [`SensitivityStep`] market move; the sensitivity is a currency
 * amount per one such unit.
 */
export type MoveUnit = "basis_point" | "vol_point" | "percent" | "price_unit";
/**
 * A money bucket of an attribution result, named by the result field holding
 * it; the instrument and portfolio results use the same fields.
 */
export type PnlBucket =
  | "carry"
  | "rates_curves_pnl"
  | "credit_curves_pnl"
  | "inflation_curves_pnl"
  | "correlations_pnl"
  | "fx_pnl"
  | "fx_translation_pnl"
  | "vol_pnl"
  | "cross_factor_pnl"
  | "model_params_pnl"
  | "market_scalars_pnl"
  | "residual";
/**
 * Input weighting mode for market-value positions.
 */
export type ReturnContributionWeighting = "net_market_value" | "gross";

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
   * Pool type (generic or specified).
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
   * date (current WAM, not the original term). Pool age (WALA) for
   * seasoning ramps is derived separately from `issue_date`.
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
 * | Arithmetic | Turnbull-Wakeman (1991) | ~1% vs Monte Carlo |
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
   * Default model specification.
   */
  default_spec?: DefaultModelSpec;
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
   * first payment date at or after its date.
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
   * Prepayment model specification.
   */
  prepayment_spec?: PrepaymentModelSpec;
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
   * and the borrowing base.
   */
  readvance_to_borrowing_base?: boolean;
  /**
   * Recovery model specification.
   */
  recovery_spec?: RecoveryModelSpec;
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
   * `MarketCorrelated` recoveries move with the systematic factor (and
   * disperse per name), so a path with heavy defaults also recovers
   * less. `None` keeps recoveries constant at `recovery_spec.rate`.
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
   * tallies are incomplete. Must be at least the current total balance.
   */
  original_balance?: Money | null;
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
   * index fixes (positive T-minus on a weekends-only calendar; `2` for
   * term-SOFR loans, `0` fixes on the period start). Required when
   * `forward_curve_id` is set; must be absent on fixed-rate rows.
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
 * specially serviced balances.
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
 * Published observations must be supplied exactly. Only pending observations
 * use a projection curve; missing dependencies are reported as errors.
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
   * Annualization convention for a custom term benchmark. Registered indices
   * require the registered day count if this is supplied. When the custom
   * index value period differs from the coupon period this field is required.
   */
  index_day_count?: DayCount | null;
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
   * Contractual term-index tenor. Registered indices derive this from the
   * benchmark conventions. An explicit tenor must match both the registry
   * and any tenor on the resolved curve. A custom index without a specified
   * tenor uses the contractual accrual interval. Ignored for overnight rates.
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
   * Contractual reset frequency. A simple coupon uses one observation per
   * reset component. A payment containing multiple resets requires its
   * instrument owner to supply the component dates. Overnight coupons
   * observe every fixing business day.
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
   * Original payment-period accrual when this row represents only a component.
   */
  coupon_period?: CashFlowAccrual | null;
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
   * Used to validate that interest-bearing payments fall on or after issue.
   * Merging schedules retains the date only when every input agrees. Each
   * cash coupon carries its own accrual dates for quotation.
   */
  issue_date?: DateWire | null;
  /**
   * Contractual maturity date, distinct from an adjusted final payment date.
   */
  maturity?: DateWire | null;
  /**
   * Original overnight parents used to replay earned interest at an exercise cutoff.
   */
  overnight_coupons?: OvernightCoupon[];
  /**
   * Raw index observations used by projected floating coupons, before spread,
   * gearing, caps and floors; retained for deterministic time-roll fixings.
   */
  projected_fixings?: ProjectedFixing[];
  /**
   * Meaning of the schedule relative to waterfall policy.
   */
  representation?: CashflowRepresentation;
  /**
   * Whether this collection contains native cash/events without a tracked principal
   * account. Its representative notional supplies display currency only.
   */
  untracked_principal?: boolean;
}
/**
 * An original overnight coupon retained for cutoff-specific exercise claims.
 */
export interface OvernightCoupon {
  /**
   * Original accrual period with its complete contractual day-count context.
   */
  accrual: CashFlowAccrual;
  /**
   * Currency of the funded balance to which the overnight rate applies.
   */
  currency: Currency;
  /**
   * Cash settlement date for this parent; PIK capitalizes on its accrual end.
   */
  payment_date: DateWire;
  /**
   * Effective contractual rate, observation conventions and cash/PIK split.
   */
  spec: FloatingCouponSpec;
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
   * A missing projection requires an existing fixing when a scenario roll
   * crosses publication. Serialization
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
 * Per-instrument override of the deal-level exercise policies.
 */
export interface InstrumentExerciseOverride {
  /**
   * Call policy for this instrument; `None` keeps the deal-level policy.
   */
  call?: CallExercisePolicy | null;
  /**
   * Identifier of the bond or term loan the override applies to.
   */
  id: Id;
  /**
   * Put policy for this instrument; `None` keeps the deal-level policy.
   */
  put?: PutExercisePolicy | null;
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
   * Payment frequency for coupons and fees. Simple term resets may be more
   * frequent, with their interest settling together on the payment date.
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
 * Deal-level reinvestment period and rules.
 *
 * While the period is active (`is_active` and the payment date is on or
 * before `end_date`), principal proceeds are recycled into collateral
 * instead of repaying the notes. Every note is held flat except those listed
 * in `amortizing_tranches`, which are paid down first; only the principal
 * left after their paydown is reinvested.
 */
export interface ReinvestmentPeriod {
  /**
   * Notes paid down from principal proceeds during the period, in the
   * principal waterfall's order; every other note is held flat. Must name
   * non-equity tranches of the deal.
   */
  amortizing_tranches?: string[];
  /**
   * Terms of the replacement collateral. `None` clones the surviving pool
   * pro rata; `Some` books each period's purchases as a synthetic
   * `REINVEST-{n}` first-lien row with these terms.
   */
  assumptions?: ReinvestmentAssumptions | null;
  /**
   * Eligibility criteria for purchases.
   */
  criteria: ReinvestmentCriteria;
  /**
   * Inclusive end date of the reinvestment period.
   */
  end: DateWire;
  /**
   * Whether reinvestment is currently active.
   */
  is_active: boolean;
}
/**
 * Terms of the collateral bought with reinvested principal.
 *
 * Each purchase creates a bullet first-lien row maturing `maturity_months`
 * after the purchase date, accruing ACT/360 at `forward_curve_id` plus `spread_bp`
 * (or at `spread_bp` as a fixed coupon when no index is given), bought at
 * `price_pct` percent of par. A discount price builds par.
 */
export interface ReinvestmentAssumptions {
  /**
   * Minimum all-in annual coupon in basis points (a floor on the resolved
   * index plus spread, 100 = 1%), if any.
   */
  all_in_floor_bp?: number | null;
  /**
   * Floating-rate index id (a forward curve in the market context), or
   * `None` for a fixed coupon.
   */
  forward_curve_id?: string | null;
  /**
   * Months from the purchase date to the bullet maturity.
   */
  maturity_months: number;
  /**
   * Purchase price as percent of par (`99.0` buys `100/99` of par per unit
   * of cash); must not exceed `ReinvestmentCriteria::max_price_pct`.
   */
  price_pct: number;
  /**
   * Business-day fixing lag of the purchased rows (see
   * `PoolAsset::reset_lag_days`); required when `forward_curve_id` is set.
   */
  reset_lag_days?: number | null;
  /**
   * Spread over the index in basis points (the whole coupon in basis
   * points when `forward_curve_id` is `None`).
   */
  spread_bp: number;
}
/**
 * Criteria for reinvestment during revolving period
 */
export interface ReinvestmentCriteria {
  /**
   * Maximum purchase price in percent of par (`100.0` = par).
   */
  max_price_pct: number;
  /**
   * Minimum annual decimal current yield: replacement coupon divided by
   * purchase-price fraction. Surviving assets below it are skipped when
   * the pool is replicated pro rata; a synthetic purchase below it is not
   * made.
   */
  min_yield: number;
}
/**
 * Representative line for aggregated pool modeling
 */
export interface RepLine {
  /**
   * Amortization schedule length in months from origination (see
   * `PoolAsset::amortization_term_months`); with `seasoning_months` the
   * line amortizes over `term − seasoning`.
   */
  amortization_term_months?: number | null;
  /**
   * Contractual asset classification; determines level-pay amortization.
   */
  asset_type: AssetType;
  /**
   * Aggregated balance
   */
  balance: Money;
  /**
   * Optional CDR override for this line
   */
  cdr?: number | null;
  /**
   * Contractual periodic payment for level-pay lines (see
   * `PoolAsset::contractual_payment`).
   */
  contractual_payment?: Money | null;
  /**
   * Optional CPR override for this line
   */
  cpr?: number | null;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Rates forward-curve identifier (if floating)
   */
  forward_curve_id?: string | null;
  /**
   * Unique identifier for the rep line
   */
  id: string;
  /**
   * Floor on the floating index in basis points (100 = 1%), applied before
   * `spread_bp`; `None` for no floor.
   */
  index_floor_bp?: number | null;
  /**
   * Interest-only months from origination (see `PoolAsset::io_months`).
   */
  io_months?: number | null;
  /**
   * Weighted average maturity date
   */
  maturity: DateWire;
  /**
   * Weighted average coupon
   */
  rate: number;
  /**
   * Optional recovery rate override
   */
  recovery_rate?: number | null;
  /**
   * Business-day fixing lag before each coupon period start (see
   * `PoolAsset::reset_lag_days`); required when `forward_curve_id` is set.
   */
  reset_lag_days?: number | null;
  /**
   * Weighted average seasoning in months
   */
  seasoning_months: number;
  /**
   * Weighted average spread (for floating rate)
   */
  spread_bp?: number | null;
}
/**
 * Roll-rate delinquency model with optional servicer advancing and loan
 * modification.
 *
 * `roll_rates[b]` and `cure_rates[b]` are monthly transition probabilities
 * for the balance in bucket `b` (bucket 0 = 30 days past due). The balance
 * that neither rolls nor cures stays in its bucket. The roll out of the last
 * bucket is the charge-off, so a 30/60/90 model with charge-off at 120 days
 * has three entries.
 */
export interface DelinquencyModel {
  /**
   * Servicer advancing of the interest and scheduled principal that
   * delinquent balances miss. Defaults to no advancing.
   */
  advancing?: AdvancingPolicy;
  /**
   * Monthly probability, per bucket, that the bucket's balance returns to
   * current. Decimals in `[0, 1]`, same length as `roll_rates`, with
   * `roll + cure ≤ 1` for every bucket.
   */
  cure_rates: number[];
  /**
   * Loan modification program applied to delinquent balances every
   * month; `None` for no modifications.
   */
  modification?: ModificationSpec | null;
  /**
   * Monthly probability, per bucket, that the bucket's balance rolls to
   * the next bucket; the last entry rolls to charge-off. Decimals in
   * `[0, 1]`; the length is the number of buckets.
   */
  roll_rates: number[];
}
/**
 * Loan modification program: every month a share of each delinquency
 * bucket is modified back to current with a lower coupon and, for
 * level-pay collateral, a recast payment over an extended term.
 *
 * On a rep line the modified share blends into the line's coupon and level
 * payment; the line's maturity is unchanged, so principal the extended term
 * pushes past it is paid as a balloon on that date.
 */
export interface ModificationSpec {
  /**
   * Coupon reduction granted to modified balances, in basis points.
   */
  rate_reduction_bp: number;
  /**
   * Share of each bucket's balance modified per month, as a decimal in
   * `[0, 1]`.
   */
  share_of_delinquent: number;
  /**
   * Term extension granted to modified level-pay balances, in months.
   */
  term_extension_months: number;
}
/**
 * Fee structure for structured credit deals
 */
export interface DealFees {
  /**
   * Manager incentive fee paid from the residual once equity has earned
   * its hurdle IRR; `None` for deals without one.
   */
  incentive_fee?: IncentiveFeeSpec | null;
  /**
   * Special servicer liquidation fee as a percent of the liquidation
   * proceeds of defaulted loans (`1.0` = 1%), taken before the recovery
   * reaches the waterfall; `None` for no liquidation fee.
   */
  liquidation_fee_pct?: number | null;
  /**
   * Master servicer fee (for CMBS/RMBS, basis points)
   */
  master_servicer_fee_bp?: number | null;
  /**
   * Senior management fee (basis points per annum on collateral)
   */
  senior_mgmt_fee_bp: number;
  /**
   * Servicing fee (basis points per annum)
   */
  servicing_fee_bp: number;
  /**
   * Special servicer fee (for CMBS, basis points per annum on the
   * specially serviced balance: loans flagged at closing plus every loan
   * that has since defaulted or taken a balloon loss).
   */
  special_servicer_fee_bp?: number | null;
  /**
   * Subordinated management fee (basis points per annum), paid after every
   * note coupon.
   */
  subordinated_mgmt_fee_bp: number;
  /**
   * Fixed trustee fee per annum; the waterfall divides it by the payment
   * periods per year.
   */
  trustee_fee: Money;
  /**
   * Special servicer workout fee as a percent of the principal and
   * interest collected on specially serviced loans (`1.0` = 1%), taken
   * off the top of those collections; `None` for no workout fee.
   */
  workout_fee_pct?: number | null;
}
/**
 * Manager incentive fee: once the equity IRR to date (invested capital at
 * closing against every distribution to date, including the residual on the
 * current payment date) reaches `hurdle_irr`, the manager takes `share`
 * of the residual interest proceeds ahead of equity.
 */
export interface IncentiveFeeSpec {
  /**
   * Equity IRR hurdle as an annual decimal (`0.12` = 12%).
   */
  hurdle_irr: number;
  /**
   * Share of the residual paid to the manager once the hurdle is met, as
   * a decimal fraction in `[0, 1]`.
   */
  share: number;
}
/**
 * Recovery model specification.
 */
export interface RecoveryModelSpec {
  /**
   * Recovery rate as fraction (0.0 to 1.0, e.g., 0.40 for 40%)
   */
  rate: number;
  /**
   * Recovery lag in months
   */
  recovery_lag: number;
  /**
   * Loss severity (`1 − recovery`) by month of default as decimals in
   * `[0, 1]`, month 1 first; the last value is held. When present it
   * replaces `rate` for defaults in that month.
   */
  severity_vector?: number[] | null;
}
/**
 * Term-out after revolving: collateral principal repays the facility
 * sequentially for `months` after the (possibly accelerated) revolving end,
 * and whatever collateral is left is then liquidated at the facility's
 * `liquidation_price_pct` to repay the balance (the residual takes the
 * rest).
 */
export interface TermOutSpec {
  /**
   * Months from the revolving end to the facility's final repayment date.
   */
  months: number;
}
/**
 * Filters on instrument metadata.
 *
 * All configured conditions are combined with logical AND.
 */
export interface AttributeFilter {
  /**
   * Metadata key/value pairs that must all match exactly.
   */
  meta?: [string, string][];
  /**
   * Tags that must all be present on the instrument.
   */
  tags?: string[];
}
/**
 * Complete specification for P&L attribution runs with instrument and market snapshots
 */
export interface AttributionEnvelope {
  /**
   * The attribution specification
   */
  attribution: AttributionSpec;
  /**
   * Schema version identifier (currently "finstack_quant.attribution/1")
   */
  schema: AttributionSchema;
}
/**
 * Attribution specification for a single P&L attribution run.
 *
 * Contains all data needed to perform attribution: instrument, market snapshots,
 * dates, and methodology.
 */
export interface AttributionSpec {
  /**
   * Valuation date at T₀
   */
  as_of_t0: DateWire;
  /**
   * Valuation date at T₁
   */
  as_of_t1: DateWire;
  /**
   * Detail/payload options for `credit_factor_detail`. Inert when
   * `credit_factor_model` is `None`.
   */
  credit_factor_detail_options?: CreditFactorDetailOptions;
  /**
   * Optional calibrated credit factor model. When present (and the
   * instrument has a recognizable issuer + credit-curve exposure), the
   * returned `PnlAttribution` carries a `credit_factor_detail` field with
   * generic / per-level / adder P&L additively decomposing
   * `credit_curves_pnl`. Parallel and waterfall populate the detail via
   * the reprice cascade; metrics-based and Taylor back-solve it after
   * the linear decomposition.
   */
  credit_factor_model?: CreditFactorModel | null;
  /**
   * Controls whether attribution's per-factor repricings run in parallel.
   *
   * Defaults to [`ExecutionPolicy::Serial`] when omitted. Opt into
   * [`ExecutionPolicy::Parallel`] only when the caller is not already
   * parallelizing an outer portfolio or batch loop.
   */
  execution_policy?: ExecutionPolicy | null;
  /**
   * Option to compute all 36 cross-factor pairs when enabled
   */
  full_cross_attribution?: boolean;
  /**
   * Instrument payload to attribute, without its instrument envelope.
   */
  instrument: InstrumentJson;
  /**
   * Market context at T₀
   */
  market_t0: MarketContextState;
  /**
   * Market context at T₁
   */
  market_t1: MarketContextState;
  /**
   * Attribution methodology
   */
  method: AttributionMethod;
  /**
   * Metrics to compute for metrics-based attribution (optional).
   * If not provided, a default set will be used.
   */
  metrics?: string[] | null;
  /**
   * Optional model parameters at T₀ (for attributing parameter changes)
   */
  model_params_t0?: ModelParamsSnapshot | null;
  /**
   * Rate bump size in basis points for sensitivities
   */
  rate_bump_bp?: number | null;
  /**
   * Rounding scale override (number of decimal places) for the pricing
   * currency and, when set, `target_currency`.
   */
  rounding_scale?: number | null;
  /**
   * Strict validation mode, for every method. When omitted, official
   * spec/execution reports default to `true`: an attribution flagged
   * invalid (a factor that could not be priced or measured) is returned as
   * an error instead of a result whose residual absorbed the failure. Set
   * to `false` only for diagnostic runs that must complete with a
   * soft-failed factor.
   */
  strict_validation?: boolean | null;
  /**
   * Optional reporting currency for the attribution output.
   *
   * When supplied and different from the instrument's native pricing
   * currency, the per-instrument attribution is computed in native
   * currency and then translated to `target_currency` via
   * [`crate::translate_to_target_currency`]. The translation:
   *
   * - converts every aggregate factor amount at `market_t1`'s FX,
   * - emits a new `fx_translation_pnl` field that captures the FX move
   *   applied to the opening position (`val_t0 × ΔFX`),
   * - stamps `meta.fx_policy.target_currency` so downstream consumers know the
   *   report is in a non-native currency.
   *
   * When `None` (the default), the attribution stays in
   * `val_t1.currency()`.
   */
  target_currency?: Currency | null;
  /**
   * Absolute tolerance for residual validation (optional)
   */
  tolerance_abs?: number | null;
  /**
   * Percentage tolerance for residual validation (optional)
   */
  tolerance_pct?: number | null;
}
/**
 * Options controlling the credit-factor detail emitted by attribution.
 *
 * Defaults: per-issuer adder breakdown OFF (large-portfolio payload control);
 * per-bucket breakdown ON.
 */
export interface CreditFactorDetailOptions {
  /**
   * When true, populate `LevelPnl.by_bucket` for every level. When false,
   * only `LevelPnl.total` is populated. Defaults to `true`.
   */
  include_per_bucket_breakdown?: boolean;
  /**
   * When true, populate `CreditFactorAttribution.adder_pnl_by_issuer`.
   * Defaults to `false` to keep payload small for big portfolios.
   */
  include_per_issuer_adder?: boolean;
}
/**
 * Fully self-contained credit factor model artifact.
 *
 * Produced by offline monthly calibration and loaded at startup by attribution,
 * risk, and vol-forecast consumers. JSON serialization is deterministic:
 * `serde_json::to_string` followed by `serde_json::from_str` must produce a
 * byte-identical round-trip.
 *
 * # Schema version
 *
 * [`schema`][Self::schema] is deserialized as an exact v1 marker.
 *
 * # Determinism
 *
 * Two `CreditFactorModel` values constructed from identical inputs serialize
 * to byte-identical JSON. This relies on:
 * - [`issuer_betas`][Self::issuer_betas] sorted by `issuer_id`.
 * - All maps using `BTreeMap`.
 * - [`crate::FactorModelConfig`] respecting its own factor ordering.
 */
export interface CreditFactorModel {
  /**
   * Factor level values at the calibration anchor date.
   */
  anchor_state: LevelsAtAnchor;
  /**
   * Calibration anchor date (`as_of`).
   */
  as_of: DateWire;
  /**
   * Bucket-mean weighting used at calibration and required at decompose.
   *
   * [`BucketWeighting::Equal`] artifacts must not be DTS-weighted at
   * decompose; [`BucketWeighting::Dts`] artifacts rebuild weights from
   * persisted [`IssuerBetaRow::spread_duration`] × current spread (bp).
   */
  bucket_weighting: BucketWeighting;
  /**
   * History window consumed by calibration.
   */
  calibration_window: DateRange;
  /**
   * Existing factor-model config (factors, covariance, matching).
   */
  config: FactorModelConfig;
  /**
   * Structured calibration diagnostics for programmatic coverage checks.
   */
  diagnostics: CreditCalibrationDiagnostics;
  /**
   * Embedded factor histories (recommended for self-contained artifacts).
   *
   * `None` indicates an externally-referenced history store.
   */
  factor_histories?: FactorHistories | null;
  /**
   * Reference to the generic PC factor series.
   */
  generic_factor: GenericFactorSpec;
  /**
   * Ordered hierarchy specification (broadest → narrowest).
   */
  hierarchy: CreditHierarchySpec;
  /**
   * Per-issuer beta rows, sorted by `issuer_id` for wire stability.
   */
  issuer_betas: IssuerBetaRow[];
  /**
   * Regular observation frequency used to annualize variance (`252`/`12`/`4`).
   */
  panel_frequency: PanelFrequency;
  /**
   * Beta regression policy used during calibration.
   */
  policy: IssuerBetaPolicy;
  /**
   * Exact namespaced v1 schema marker.
   */
  schema: CreditFactorModelSchema;
  /**
   * Correlation estimate retained from covariance calibration.
   *
   * `config.covariance` is authoritative for both point-in-time risk and
   * horizon forecasts. Under ridge this correlation precedes the diagonal
   * ridge addition; under Ledoit-Wolf it is derived from the shrunk
   * covariance. Combining it with the unregularized `vol_state.factors`
   * does not generally reconstruct the selected covariance estimator.
   */
  static_correlation: FactorCorrelationMatrix;
  /**
   * Whether calibration peeled a return panel or a raw level panel.
   */
  use_returns_or_levels: PanelSpace;
  /**
   * EWMA or sample vol state at the anchor date.
   */
  vol_state: VolState;
}
/**
 * Snapshot of all factor levels at the calibration anchor date.
 *
 * Used as the carry term in attribution: `L(t) = L_anchor + ΔL(t)`.
 */
export interface LevelsAtAnchor {
  /**
   * Per-level anchor values in hierarchy spec order.
   */
  by_level: LevelAnchor[];
  /**
   * Value of the generic PC factor at `as_of`.
   */
  pc: number;
}
/**
 * Factor level values for a single hierarchy level at the calibration anchor date.
 */
export interface LevelAnchor {
  /**
   * Dimension identifier for this level.
   */
  dimension: HierarchyDimension;
  /**
   * Zero-based index of this level in [`CreditHierarchySpec::levels`].
   */
  level_index: number;
  /**
   * Factor level values keyed by dotted bucket path (e.g. `"IG.EU.FIN"`).
   *
   * `BTreeMap` for deterministic serialization order.
   */
  values: {
    [k: string]: number;
  };
}
/**
 * A closed calendar-date interval `[start, end]`.
 *
 * Used to record the history window consumed by calibration.
 */
export interface DateRange {
  /**
   * Last date of the window (inclusive).
   */
  end: DateWire;
  /**
   * First date of the window (inclusive).
   */
  start: DateWire;
}
/**
 * Serializable configuration bundle for constructing a factor-model workflow.
 *
 * The `factors` vector defines the canonical factor ordering. The covariance
 * matrix must use the same factor IDs and ordering, and the matching
 * configuration is expected to emit exposures against that same universe.
 */
export interface FactorModelConfig {
  /**
   * Optional finite-difference bump overrides for sensitivity engines;
   * `None` uses [`BumpSizeConfig::default`] (1 bp rates/credit, 1 %
   * equity/FX, one vol point).
   */
  bump_config?: BumpSizeConfig | null;
  /**
   * Covariance matrix aligned to `factors`.
   */
  covariance: FactorCovarianceMatrix;
  /**
   * Factor definitions spanning the model universe.
   */
  factors: FactorDefinition[];
  /**
   * Declarative dependency-to-factor matching configuration.
   */
  matching: MatchingConfig;
  /**
   * Risk measure used when aggregating factor sensitivities.
   */
  risk_measure?: RiskMeasure;
  /**
   * Policy used when a dependency does not map to a configured factor.
   * `None` selects `Strict`, which fails the run. Select `Warn` explicitly
   * to continue with unmatched dependencies reported to the caller.
   */
  unmatched_policy?: UnmatchedPolicy | null;
}
/**
 * Per-factor-type bump magnitudes for finite-difference sensitivity engines.
 *
 * Unknown fields are rejected on deserialization: every field here has a
 * serde default, so a typo'd key (e.g. `"credit_bp"`) would otherwise be
 * silently dropped and the bump would silently revert to 1.0.
 */
export interface BumpSizeConfig {
  /**
   * Default credit bump in CDS par-spread basis points: the issuer's stored
   * par spreads move by this amount and the hazard curve is re-solved, for
   * curve-mapped and hierarchy credit factors alike (never a
   * hazard-intensity bp, which is about `(1 − R)` of a spread bp).
   */
  credit_bp?: number;
  /**
   * Default equity spot bump in percent.
   */
  equity_pct?: number;
  /**
   * Default FX spot bump in percent.
   */
  fx_pct?: number;
  /**
   * Per-factor overrides that take precedence over factor-type defaults.
   */
  overrides?: {
    [k: string]: number;
  };
  /**
   * Default rates bump in basis points.
   */
  rates_bp?: number;
  /**
   * Default volatility bump in vol points (`1.0` = one vol point =
   * `0.01` absolute vol).
   */
  vol_points?: number;
}
/**
 * User-supplied factor covariance matrix with row-major storage.
 *
 * The factor ID order is part of the contract: row `i`, column `j`
 * corresponds to `factor_ids[i]` and `factor_ids[j]`.
 *
 * # Units contract
 *
 * Entries are **annualized (co)variances of factor moves expressed in each
 * factor's canonical bump unit** — the same unit the sensitivity engines use
 * for deltas (see [`crate::BumpSizeConfig`] / [`crate::FactorType::bump_units`]):
 * basis points for rates/credit/inflation, percent for equity/commodity/FX,
 * vol points for volatility. With sensitivities `s` in P&L-per-canonical-unit
 * and `Σ` in canonical-unit², `sᵀΣs` is directly an annual P&L variance.
 * Mixing conventions — e.g. a covariance in decimal² (`0.0001²` per bp²)
 * against per-bp sensitivities — mis-scales portfolio variance by `1e8`.
 * The credit calibrator produces matrices in this convention from the spread
 * panel's native units; hand-built matrices must match it.
 */
export interface FactorCovarianceMatrix {
  /**
   * Annualized (co)variances in row-major order, `n * n` entries, each in
   * its factors' canonical bump units squared. The matrix is symmetric, so
   * `data[i * n + j]` equals `data[j * n + i]`.
   */
  data: number[];
  /**
   * Factor identifiers, in the row and column order of `data`.
   */
  factor_ids: Id[];
  /**
   * Matrix dimension. Equals `factor_ids.len()`.
   */
  n: number;
}
/**
 * Complete definition of a risk factor.
 */
export interface FactorDefinition {
  /**
   * Optional free-form description.
   */
  description?: string | null;
  /**
   * Broad factor classification.
   */
  factor_type: FactorType;
  /**
   * Unique factor identifier.
   */
  id: Id;
  /**
   * Mapping from factor move to market-data perturbation.
   */
  market_mapping: MarketMapping;
}
/**
 * A single matching rule from dependency and attribute filters to a factor.
 */
export interface MappingRule {
  /**
   * Instrument metadata filter.
   */
  attribute_filter: AttributeFilter;
  /**
   * Dependency-side filter.
   */
  dependency_filter: DependencyFilter;
  /**
   * Factor assigned when both filters match.
   */
  factor_id: Id;
}
/**
 * Filters on an individual market dependency.
 */
export interface DependencyFilter {
  /**
   * Specific curve role that the dependency must match, when present.
   *
   * This is only evaluated for curve-like dependencies.
   */
  curve_type?: CurveType | null;
  /**
   * Dependency classification that the dependency must match, when present.
   */
  dependency_type?: DependencyType | null;
  /**
   * Exact dependency identifier that must match, when present.
   *
   * FX pairs use the canonical `BASE/QUOTE` form, for example `USD/EUR`.
   */
  id?: string | null;
}
/**
 * Declarative configuration for a dependency-scoped hierarchical matcher.
 */
export interface HierarchicalConfig {
  /**
   * Dependency filter applied before any tree traversal.
   */
  dependency_filter?: DependencyFilter;
  /**
   * Root of the attribute classification tree.
   */
  root: FactorNode;
}
/**
 * A node in a hierarchical factor classification tree.
 */
export interface FactorNode {
  /**
   * Child nodes representing more specific classifications.
   */
  children?: FactorNode[];
  /**
   * Factor assigned at this node when it is a valid classification level.
   */
  factor_id?: Id | null;
  /**
   * Filter that must match for this node to participate in traversal.
   */
  filter: AttributeFilter;
}
/**
 * Declarative configuration for a calibrated credit-hierarchy matcher.
 *
 * The matcher emits PC + per-level credit factors with calibrated betas
 * looked up from `issuer_betas`. `issuer_betas` must be sorted by
 * `issuer_id` (binary search is used). `hierarchy` defines the level
 * ordering and dimension keys used to build factor IDs.
 */
export interface CreditHierarchicalConfig {
  /**
   * Dependency filter; defaults to "any credit-curve dependency".
   */
  dependency_filter?: DependencyFilter;
  /**
   * Hierarchy specification (level ordering and dimension keys).
   */
  hierarchy: CreditHierarchySpec;
  /**
   * Issuer beta rows, sorted by `issuer_id`.
   */
  issuer_betas?: IssuerBetaRow[];
  /**
   * Require the [`ISSUER_ID_META_KEY`] meta key on every credit dependency.
   *
   * When `true`, a credit dependency whose attributes omit the issuer id
   * is rejected with [`FactorMatchError::MissingRequiredTag`] instead of
   * being silently downgraded to the PC-only proxy — an absent key is
   * usually a data-plumbing failure, and the proxy fallback drops both
   * hierarchy exposure and idiosyncratic risk. Calibrated artifacts set
   * this to `true`; hand-built configs default to `false` (`serde`
   * default) so index-proxy workflows without issuer identities keep
   * working.
   */
  require_issuer_id?: boolean;
}
/**
 * Ordered list of hierarchy dimensions, broadest → narrowest.
 *
 * The ordering is significant: factor IDs and beta vectors are indexed
 * positionally from level 0 (broadest) to `levels.len()-1` (narrowest).
 */
export interface CreditHierarchySpec {
  /**
   * Ordered hierarchy levels, broadest first.
   */
  levels: HierarchyDimension[];
}
/**
 * Per-issuer beta row in the calibrated artifact.
 *
 * Rows are stored sorted by `issuer_id` for wire stability: two calibrations
 * on identical inputs serialize to byte-identical JSON regardless of
 * iteration order inside the calibration loop.
 */
export interface IssuerBetaRow {
  /**
   * Value of the issuer's idiosyncratic adder at `as_of` (carry component).
   */
  adder_at_anchor: number;
  /**
   * Annualized idiosyncratic adder volatility (for vol forecasting).
   */
  adder_vol_annualized: number;
  /**
   * Provenance of `adder_vol_annualized`.
   */
  adder_vol_source: AdderVolSource;
  /**
   * Factor beta loadings (all `1.0` for `BucketOnly` issuers).
   *
   * For `IssuerBeta` mode, each level loading is the with-intercept OLS
   * slope of the issuer residual on the **leave-one-out** bucket mean.
   * Peel and stored factor histories use the **full-bucket** mean, so
   * the level identity `S_i = β g + Σ β_k L_k + adder` has no drift term.
   */
  betas: IssuerBetas;
  /**
   * PC-regression fit statistics; `None` when `mode == BucketOnly`.
   */
  fit_quality?: FitQuality | null;
  /**
   * Unique issuer identifier (e.g. LEI or internal code).
   */
  issuer_id: Id;
  /**
   * Per-level regression fit statistics, aligned with `betas.levels`.
   *
   * `Some` where a per-level OLS fit ran (`IssuerBeta` mode, level not
   * folded, regressor not degenerate); `None` otherwise. Empty for
   * `BucketOnly` rows.
   */
  level_fit_quality: (FitQuality | null)[];
  /**
   * Resolved regression mode for this issuer.
   */
  mode: IssuerBetaMode;
  /**
   * Option-adjusted spread duration in **years** used for DTS weights.
   *
   * Calibration persists the caller-supplied duration. Decompose rebuilds
   * `DTS = spread_duration × current_spread_bp` when the artifact was
   * calibrated with [`BucketWeighting::Dts`].
   * Equal-weighted artifacts still store the supplied duration (or `1.0`
   * when none was given); it is not used at peel time.
   */
  spread_duration: number;
  /**
   * Taxonomy tags used to assign the issuer to hierarchy buckets.
   */
  tags: IssuerTags;
}
/**
 * Factor beta loadings for a single issuer.
 *
 * `pc` is the loading on the generic (PC) factor.
 * `levels[i]` is the loading on the bucket factor at hierarchy level `i`.
 *
 * For `BucketOnly` issuers every component is `1.0` by convention.
 *
 * # The `0.0` level-beta sentinel
 *
 * `levels[i] == 0.0` marks a level that was **folded** during calibration
 * (the issuer's bucket was below the size threshold). The matcher and
 * `enumerate_factor_ids` skip such levels. A *fitted* beta of exactly `0.0`
 * is indistinguishable from the sentinel, and that is deliberate: every
 * consumer scales by the beta (exposure `= β·CS01`, stress shift `= β·shock`,
 * attribution `= β·ΔL`), so skipping the level and emitting a zero-beta
 * entry produce identical numbers. The degenerate-regressor guard in
 * calibration additionally maps near-zero-information fits to the unit-beta
 * fallback rather than to `0.0`.
 */
export interface IssuerBetas {
  /**
   * Betas on each hierarchy-level factor, in spec order.
   */
  levels: number[];
  /**
   * Beta on the generic credit PC factor.
   */
  pc: number;
}
/**
 * Regression quality statistics for a single issuer.
 *
 * Only present for `IssuerBeta` mode; `None` for `BucketOnly`.
 */
export interface FitQuality {
  /**
   * Number of monthly observations used in the regression.
   */
  n_obs: number;
  /**
   * In-sample coefficient of determination (R²).
   */
  r_squared: number;
  /**
   * Residual standard deviation of the through-origin peel residual
   * `y − β x` in basis points of spread move.
   */
  residual_std: number;
}
/**
 * Flat key-value taxonomy tags for an issuer.
 *
 * Uses `BTreeMap` so that serialization is deterministic and two artifacts
 * built from identical inputs produce byte-identical JSON.
 */
export interface IssuerTags {
  [k: string]: string;
}
/**
 * Structured diagnostics attached to every calibrated artifact.
 *
 * Consumers can programmatically check coverage (e.g. "≥ 95 % of buckets
 * had ≥ 5 issuers") without parsing free-form log messages.
 *
 * This struct omits `#[serde(deny_unknown_fields)]` to allow additive
 * diagnostic fields in future calibration versions.
 */
export interface CreditCalibrationDiagnostics {
  /**
   * One entry per hierarchy level: `BTreeMap<bucket_path, member_count>`.
   * Counts every issuer assigned to the bucket regardless of
   * [`IssuerBetaMode`]; the same full-membership count gates fold-up.
   */
  bucket_sizes_per_level: {
    [k: string]: number;
  }[];
  /**
   * Log of all fold-up events triggered by insufficient bucket coverage.
   *
   * **Load-bearing, not purely diagnostic:**
   * [`decompose_levels`][crate::credit::decomposition::decompose_levels]
   * reads these records to reconstruct which `(issuer, level)` pairs were
   * folded during calibration. Stripping or editing them changes
   * decomposition results.
   */
  fold_ups: FoldUpRecord[];
  /**
   * Count of resolved [`IssuerBetaMode`] values.
   *
   * Keys are `"issuer_beta"` and `"bucket_only"`.
   */
  mode_counts: {
    [k: string]: number;
  };
  /**
   * Optional histogram of per-issuer R² values (bucketed as string ranges).
   */
  r_squared_histogram?: {
    [k: string]: number;
  } | null;
  /**
   * Canonical tag taxonomy observed during calibration.
   *
   * Keys are dimension names (e.g. `"rating"`, `"region"`, `"sector"`);
   * values are the set of distinct observed tag values.
   */
  tag_taxonomy: {
    [k: string]: string[];
  };
  [k: string]: unknown;
}
/**
 * Record of a single fold-up event during calibration.
 *
 * Fold-up means **omit the sparse child factor** and set `β_k = 0` at that
 * level. The issuer already sits in the parent bucket, so its residual
 * continues to contribute to the parent mean. This is not a re-tagging of
 * the issuer into a different leaf.
 *
 * # Where the folded risk lands
 *
 * No factor is re-assigned: the variation the sparse bucket's factor would
 * have carried stays in each member's residual and flows into the
 * per-issuer **adder** (idiosyncratic) vol. Members of the same folded
 * bucket therefore share a common component that Σ represents as
 * *uncorrelated* idiosyncratic risk — holding several names from one folded
 * bucket overstates diversification for that component. Lower the level's
 * [`BucketSizeThresholds`][crate::credit::calibration::BucketSizeThresholds]
 * entry if that correlation materially matters for a thin bucket.
 */
export interface FoldUpRecord {
  /**
   * Deepest surviving ancestor bucket path (e.g. `"IG.EU"`), recorded for
   * diagnostics only. The member's risk is **not** re-assigned to this
   * bucket's factor — the parent level was already peeled at `k − 1`; the
   * sparse bucket's own variation moves into the issuer adder instead.
   */
  folded_to: string;
  /**
   * Issuer that was folded up.
   */
  issuer_id: Id;
  /**
   * Hierarchy level at which the fold-up occurred.
   */
  level_index: number;
  /**
   * Bucket path before the fold-up (e.g. `"IG.EU.FIN"`).
   */
  original_bucket: string;
  /**
   * Human-readable reason for the fold-up (e.g. `"fewer than 5 issuers"`).
   */
  reason: string;
}
/**
 * Embedded time-series of factor **moves in bp**.
 *
 * These are the official series for rebuilding vol/correlation and for
 * historical-simulation factor P&L. Every date is a real observation
 * (no `None → 0.0` holes). Under [`PanelSpace::Returns`]
 * the stored values are already period moves; under
 * [`PanelSpace::Levels`]
 * they are peeled levels and must be first-differenced before vol or P&L.
 *
 * `BTreeMap<FactorId, Vec<f64>>` for deterministic serialization. All value
 * vectors must have the same length as `dates`.
 */
export interface FactorHistories {
  /**
   * Ordered sequence of observation dates (aligned with value vectors).
   */
  dates: DateWire[];
  /**
   * Factor return series keyed by factor ID.
   *
   * Each vector must have `dates.len()` entries.
   */
  values: {
    [k: string]: number[];
  };
}
/**
 * Reference to the generic (PC) time series used as the first factor.
 *
 * Values are not stored here; they live in
 * [`FactorHistories`] under the key `"credit::generic"`.
 */
export interface GenericFactorSpec {
  /**
   * Human-readable name for the generic factor (e.g. `"CDX IG 5Y"`).
   */
  name: string;
  /**
   * Caller's time-series identifier, used to look up the input data.
   */
  series_id: string;
}
/**
 * Static factor correlation matrix `ρ` for the covariance decomposition
 * `Σ(t) = D(t) · ρ · D(t)` where `D(t)` is the diagonal vol matrix.
 *
 * `factor_ids` defines the row/column ordering; `data[i][j]` is
 * `ρ_{factor_ids[i], factor_ids[j]}`. The matrix must be square, symmetric,
 * and have unit diagonal.
 */
export interface FactorCorrelationMatrix {
  /**
   * Row-major correlation data. `data[i]` is row `i`.
   */
  data: number[][];
  /**
   * Factor IDs in row/column order.
   */
  factor_ids: Id[];
}
/**
 * Complete vol state for all factors and all issuers at the calibration date.
 *
 * Records unregularized per-factor variance estimates and drives per-issuer
 * idiosyncratic volatility forecasts. Systematic covariance forecasts scale
 * the calibrated covariance, preserving the selected covariance estimator.
 */
export interface VolState {
  /**
   * EWMA or sample vol model for each systematic factor.
   *
   * Keys are factor IDs from [`crate::FactorModelConfig`].
   * `BTreeMap` for deterministic serialization order.
   */
  factors: {
    [k: string]: VolModel;
  };
  /**
   * Idiosyncratic vol model for each issuer.
   *
   * `BTreeMap` for deterministic serialization order.
   */
  idiosyncratic: {
    [k: string]: VolModel;
  };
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
 * Inflation-Linked Bond instrument
 */
export interface InflationLinkedBond {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Base CPI/index value at issue
   */
  base_cpi: number;
  /**
   * Base date for index (may differ from issue date)
   */
  base_date: DateWire;
  /**
   * Business day convention
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Holiday calendar identifier
   */
  calendar_id?: Id | null;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Deflation protection
   */
  deflation_protection: DeflationProtection;
  /**
   * Discount curve identifier. This **must** be a NOMINAL curve (e.g.
   * "USD-OIS"): the cashflow schedule contains inflation-projected nominal
   * amounts (real amount × projected index ratio), so discounting on a real
   * curve would double-count inflation. The real curve is never used for PV;
   * it enters only through real-yield style metrics computed from real flows.
   */
  discount_curve_id: Id;
  /**
   * Black lognormal volatility of the contractual reference-CPI/base-CPI ratio.
   * The surface uses expiry in Act/365F years to the last required publication
   * and a Strike axis in ratio units (the par floor strikes at 1.0). The
   * supplied forward ratio and volatility are under the payment-date measure.
   * Required for a protected payment whose reference CPI is not yet known;
   * an explicitly supplied zero-volatility surface selects deterministic pricing.
   */
  floor_vol_surface_id?: Id | null;
  /**
   * Coupon frequency
   */
  frequency: Tenor;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Indexation method
   */
  indexation_method: IndexationMethod;
  /**
   * Inflation index identifier
   */
  inflation_index_id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Issue date
   */
  issue_date: DateWire;
  /**
   * Inflation lag
   */
  lag: InflationLag;
  /**
   * Maturity date
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount (in real terms)
   */
  notional: Money;
  /**
   * Real coupon rate (as decimal)
   */
  real_coupon: DecimalWire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Stub convention
   */
  stub?: StubKind;
}
/**
 * Dollar roll - simultaneous sale and purchase of TBAs for different months.
 *
 * A dollar roll involves:
 * 1. Selling TBA for near-month settlement
 * 2. Buying TBA for far-month settlement
 *
 * The price difference between the two legs represents the "drop" and
 * implies a financing rate.
 *
 * # Financing and Carry
 *
 * Dollar rolls are used for:
 * - **Financing**: Implied repo rate is often cheaper than repo
 * - **Carry trades**: Profit from drop vs. expected prepayment
 * - **Roll specialness**: When roll drops exceed fair value
 */
export interface DollarRoll {
  /**
   * Agency program.
   */
  agency: AgencyProgram;
  /**
   * Attributes for tagging and selection.
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Back-month price (buy price).
   */
  back_price: number;
  /**
   * Explicit back-month settlement date override.
   *
   * When set, bypasses the SIFMA calendar lookup for the back leg.
   */
  back_settlement_date?: DateWire | null;
  /**
   * Back-month settlement month (1-12).
   */
  back_settlement_month: number;
  /**
   * Back-month settlement year.
   */
  back_settlement_year: number;
  /**
   * Pass-through coupon rate.
   */
  coupon: number;
  /**
   * Discount curve identifier.
   */
  discount_curve_id: Id;
  /**
   * Front-month price (sell price).
   */
  front_price: number;
  /**
   * Explicit front-month settlement date override.
   *
   * When set, bypasses the SIFMA calendar lookup for the front leg.
   */
  front_settlement_date?: DateWire | null;
  /**
   * Front-month settlement month (1-12).
   */
  front_settlement_month: number;
  /**
   * Front-month settlement year.
   */
  front_settlement_year: number;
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
   * Trade notional (par amount).
   */
  notional: Money;
  /**
   * Prepayment model of the generic pool both legs deliver.
   *
   * `None` uses the embedded generic PSA assumption of the TBA legs.
   */
  prepayment_spec?: PrepaymentModelSpec | null;
  /**
   * Optional repo/financing curve identifier (carry-only).
   *
   * Discount curve used by roll specialness to calculate the simple
   * financing rate `(DF(front)/DF(back) − 1)/τ` over the front/back
   * settlement interval, with `τ` on ACT/360.
   * The implied financing rate itself is determined by prices and carry.
   * See the carry calculations (see [`crate::dollar_roll::carry`]
   * module). Does **not** affect
   * the mark-to-market PV, which always discounts both legs at
   * `discount_curve_id`.
   *
   * When `None`, the discount curve rate is used as the reference
   * financing rate for carry analytics.
   */
  repo_curve_id?: Id | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * SIFMA settlement class of the deliverable pools (A/B/C/D), used for
   * both legs. Required: never inferred from agency or term.
   */
  settlement_class: SifmaSettlementClass;
  /**
   * Original loan term.
   */
  term: TbaTerm;
  /**
   * Trade date.
   */
  trade_date?: DateWire | null;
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
 * Basis swap instrument that exchanges two floating rate payments with different tenors.
 *
 * A basis swap allows parties to exchange floating rate payments based on different
 * reference rates (e.g., 3M SOFR vs 6M SOFR) plus an optional spread on one leg.
 * The primary leg typically receives the spread, while the reference leg pays flat.
 *
 * Each leg owns its own dates, discount curve, calendar, and stub conventions,
 * following the IRS leg-centric pattern.
 *
 * # Cross-Currency (XCCY) Basis Swaps
 *
 * **Important**: This implementation supports **single-currency** basis swaps only.
 * For cross-currency basis swaps, use `XccySwap` instead.
 */
export interface BasisSwap {
  /**
   * Allow calendar-day fallback when the calendar cannot be resolved.
   *
   * When `false` (default), missing calendars are treated as an input error to
   * avoid silently misaligning schedule and payment-lag conventions.
   */
  allow_calendar_fallback?: boolean;
  /**
   * Allow both legs to reference the same forward curve.
   *
   * When `false` (default), having identical forward curves on both legs produces
   * a validation error, as this is almost always a configuration mistake (NPV would
   * equal spread × annuity by construction). Set to `true` only for testing or
   * deliberate same-index spread trades.
   */
  allow_same_curve?: boolean;
  /**
   * Attributes for instrument selection and tagging.
   */
  attributes: Attributes;
  /**
   * Unique identifier for this instrument.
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
   * Notional amount for both legs.
   */
  notional: Money;
  /**
   * Primary leg that typically receives the spread.
   */
  primary_leg: FloatLegSpec;
  /**
   * Reference leg that typically pays flat.
   */
  reference_leg: FloatLegSpec;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
}
/**
 * Cross-currency floating-for-floating swap.
 *
 * Each leg owns its own dates, stub conventions, and calendar. The parent struct
 * only holds the instrument identity, notional exchange mode, and reporting currency.
 */
export interface XccySwap {
  /**
   * Allow a weekends-only calendar when either leg's `leg.calendar_id` is
   * missing or cannot be resolved.
   *
   * When `false` (default), missing calendars are treated as input errors.
   */
  allow_calendar_fallback?: boolean;
  /**
   * Attributes for instrument selection and tagging.
   */
  attributes: Attributes;
  /**
   * Unique identifier for this instrument.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * First leg.
   */
  leg1: XccySwapLeg;
  /**
   * Second leg.
   */
  leg2: XccySwapLeg;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Whether and when principal is exchanged.
   */
  notional_exchange?: NotionalExchange;
  /**
   * PV reporting currency (output currency of `value`/`npv`).
   */
  reporting_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
}
/**
 * One floating leg of an XCCY swap.
 *
 * The leg's schedule, curves, spread, lags and compounding are a canonical
 * [`FloatLegSpec`]; the leg currency is `notional`'s currency. A reset lag of
 * `0` fixes on the business-day-adjusted accrual start; negative reset lags are rejected.
 */
export interface XccySwapLeg {
  /**
   * Floating-leg terms (curves, dates, frequency, spread in bp, lags,
   * calendars, compounding).
   */
  leg: FloatLegSpec;
  /**
   * Leg notional in the leg currency.
   */
  notional: Money;
  /**
   * Pay/receive direction for this leg.
   */
  side: PayReceive;
}
/**
 * Zero-coupon Inflation Swap instrument.
 *
 * Represents a zero-coupon inflation swap where one party pays a fixed real rate
 * and the other receives the cumulative inflation over the swap's life. At maturity:
 *
 * ```text
 * Inflation leg = Notional × [CPI(T_mat - Lag) / CPI(T_start - Lag) - 1]
 * Fixed leg     = Notional × [(1 + fixed_rate)^τ - 1]
 * ```
 *
 * # Market Conventions
 *
 * - **Lag**: Standard 3-month lag for US CPI/EUR HICP; 2-month for UK RPI
 * - **Day Count**: Standard fixed legs compound annually with 1/1 accrual per period
 * - **Business Day**: Payment dates adjusted per calendar; index observation typically unadjusted
 *
 * # Validation
 *
 * Call [`validate()`](Self::validate) to check structural invariants before pricing.
 */
export interface InflationSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Explicit Base CPI (reference index level at start with lag applied).
   * If not provided, it will be looked up/calculated from start date.
   */
  base_cpi?: number | null;
  /**
   * Business day convention for payment date adjustment.
   * Defaults to `Following` if not specified.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Holiday calendar identifier for payment date adjustment.
   * If not specified, payment dates are used unadjusted.
   */
  calendar_id?: Id | null;
  /**
   * Day count for accrual calculation (fixed leg compounding)
   */
  day_count: DayCount;
  /**
   * Discount curve identifier (quote currency)
   */
  discount_curve_id: Id;
  /**
   * Fixed real rate (as decimal)
   */
  fixed_rate: DecimalWire;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Inflation index identifier (e.g., US-CPI-U)
   */
  inflation_index_id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Explicit contractual monthly reference-index interpolation; no source default is used.
   */
  interpolation?: SeriesInterpolation | null;
  /**
   * Explicit contractual CPI observation lag; missing terms fail reference resolution.
   */
  lag?: InflationLag | null;
  /**
   * Maturity date
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional in quote currency
   */
  notional: Money;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Trade side
   */
  side: PayReceive;
  /**
   * Start date of indexation
   */
  start_date: DateWire;
}
/**
 * Year-on-year (YoY) Inflation Swap instrument.
 *
 * Pays periodic inflation rates (CPI ratios over each period) versus a fixed rate.
 */
export interface YoYInflationSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Observed contractual reference CPI at start, with lag and interpolation
   * already applied. If absent, start CPI must resolve from market observations.
   */
  base_cpi?: number | null;
  /**
   * Business day convention for payment date adjustment.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Holiday calendar identifier for payment date adjustment.
   */
  calendar_id?: Id | null;
  /**
   * Day count for fixed leg accrual calculation
   */
  day_count: DayCount;
  /**
   * Discount curve identifier (quote currency)
   */
  discount_curve_id: Id;
  /**
   * Fixed rate (decimal)
   */
  fixed_rate: DecimalWire;
  /**
   * Payment frequency
   */
  frequency: Tenor;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Inflation index identifier (e.g., US-CPI-U)
   */
  inflation_index_id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Explicit contractual monthly reference-index interpolation; no source default is used.
   */
  interpolation?: SeriesInterpolation | null;
  /**
   * Explicit contractual CPI observation lag; missing terms fail reference resolution.
   */
  lag?: InflationLag | null;
  /**
   * Maturity date
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional in quote currency
   */
  notional: Money;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Trade side
   */
  side: PayReceive;
  /**
   * Start date of the first accrual period
   */
  start_date: DateWire;
}
/**
 * YoY inflation cap/floor instrument.
 */
export interface InflationCapFloor {
  /**
   * Attributes for scenario selection and tagging.
   */
  attributes: Attributes;
  /**
   * Business day convention for schedule and payments.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional holiday calendar identifier.
   */
  calendar_id?: Id | null;
  /**
   * Day count convention for accrual. Option quote time always uses ACT/365F.
   */
  day_count: DayCount;
  /**
   * Discount curve identifier.
   */
  discount_curve_id: Id;
  /**
   * Payment frequency (ignored for caplet/floorlet).
   */
  frequency: Tenor;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Inflation index/curve identifier (e.g., US-CPI-U).
   */
  inflation_index_id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Explicit contractual monthly CPI interpolation; no source default is used.
   * Defaults to monthly step interpolation when neither source supplies it.
   */
  interpolation?: SeriesInterpolation | null;
  /**
   * Explicit contractual CPI observation lag; missing terms fail reference resolution.
   */
  lag?: InflationLag | null;
  /**
   * End date of the final inflation period.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount in quote currency.
   */
  notional: Money;
  /**
   * Cap/floor type (cap, floor, caplet, floorlet). Caplet and floorlet price a
   * single period.
   */
  rate_option_type: RateOptionType;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Start date of the first inflation period.
   */
  start_date: DateWire;
  /**
   * Strike (annualized, decimal).
   */
  strike: DecimalWire;
  /**
   * Schedule stub convention.
   */
  stub?: StubKind;
  /**
   * Volatility surface identifier.
   */
  vol_surface_id: Id;
  /**
   * Clock used by the volatility surface's annualized quotes. This is
   * independent of CPI publication policy; changing it requires matching
   * quotes, not merely relabelling the old surface.
   */
  volatility_expiry?: InflationVolatilityExpiry;
}
/**
 * Forward Rate Agreement instrument.
 *
 * A FRA is a forward contract on an interest rate. The holder receives
 * the difference between the realized rate and the fixed rate, paid at
 * the start of the interest period (FRA convention).
 *
 * # Direction Convention
 *
 * - `side = PayReceive::Receive`: Receive fixed rate, pay floating rate.
 *   When forward rate > fixed rate, PV is negative (you're paying more than receiving).
 * - `side = PayReceive::Pay`: Pay fixed rate, receive floating rate.
 *   When forward rate > fixed rate, PV is positive (you're receiving more than paying).
 *
 * # Side field
 *
 * Use `side` to indicate the fixed leg direction. If omitted in JSON,
 * deserialization defaults to `Pay`.
 */
export interface ForwardRateAgreement {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Day count convention for interest accrual
   */
  day_count: DayCount;
  /**
   * Discount curve identifier
   */
  discount_curve_id: Id;
  /**
   * Fixed rate (decimal, e.g., 0.05 for 5%)
   */
  fixed_rate: DecimalWire;
  /**
   * Optional business day convention for fixing date adjustment (default: ModifiedFollowing)
   */
  fixing_business_day_convention?: BusinessDayConvention | null;
  /**
   * Optional fixing calendar identifier for business day adjustment
   */
  fixing_calendar_id?: Id | null;
  /**
   * Rate fixing date. If `None`, inferred from `start_date - reset_lag_days` business days.
   */
  fixing_date?: DateWire | null;
  /**
   * Forward curve identifier
   */
  forward_curve_id: Id;
  /**
   * Unique identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Interest period end date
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
   * Optional observed fixing (locked rate) when known
   */
  observed_fixing?: number | null;
  /**
   * Reset lag in business days (fixing to value date)
   */
  reset_lag_days: number;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Direction of the FRA: Pay means paying the fixed rate (receiving floating),
   * Receive means receiving the fixed rate (paying floating).
   */
  side?: PayReceive;
  /**
   * Interest period start date
   */
  start_date: DateWire;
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
 * Bermudan swaption with multiple exercise dates.
 *
 * A Bermudan swaption gives the holder the right to enter into an interest rate
 * swap at any of a set of predetermined exercise dates. This is the most common
 * type of exotic swaption in the market, used extensively for:
 *
 * - Callable bond hedging
 * - Mortgage prepayment risk management
 * - Structured product hedging
 *
 * # Pricing Methods
 *
 * Bermudan swaptions require numerical methods for pricing:
 * - **Hull-White Tree** (default): Industry standard, calibrated to swaption
 *   volatility. Official PV and risk use this path unless a caller selects
 *   [`finstack_quant_valuations_core::pricer::ModelKey::MonteCarloHullWhite1F`].
 * - **LSMC**: Longstaff-Schwartz Monte Carlo, opt-in for path-dependent
 *   validation and model comparison.
 */
export interface BermudanSwaption {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Co-terminal or non-co-terminal exercise
   */
  bermudan_type: BermudanType;
  /**
   * Bermudan exercise schedule
   */
  exercise_schedule: BermudanSchedule;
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
   * Option type (payer = Call, receiver = Put)
   */
  option_type: OptionType;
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
   * Volatility surface ID for calibration
   */
  vol_surface_id: Id;
}
/**
 * Bermudan exercise schedule specification.
 *
 * Defines the exercise dates and constraints for a Bermudan swaption.
 * Exercise dates are typically aligned with swap coupon dates.
 *
 * Each exercise date is the notification (decision) date on which the holder
 * elects to exercise, as in QuantLib's `BermudanExercise`; any contractual
 * notice period is already reflected in where the dates sit, so the schedule
 * carries no separate notice lag.
 */
export interface BermudanSchedule {
  /**
   * Exercise notification (decision) dates, sorted; typically one notice
   * period before the swap coupon dates they enter on.
   */
  exercise_dates: DateWire[];
  /**
   * Lockout period end (no exercise before this date)
   */
  lockout_end?: DateWire | null;
}
/**
 * Interest Rate Future instrument.
 *
 * Position size, multiplier, entry price and lifecycle dates live in the
 * shared [`ListedFutureTerms`]. `terms.multiplier` is the settlement-currency
 * value of one full price point per contract (`tick_value / tick_size`, e.g.
 * $2,500 for CME SR3), `terms.last_trading_date` is the last trading day and
 * `terms.settlement_date` is the date after which the position carries no
 * value (the last trading day for term-rate contracts, the reference-period
 * end for in-arrears overnight contracts).
 */
export interface InterestRateFuture {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Reference-rate method defined by the exchange contract: `simple` (one
   * term fixing, e.g. EURIBOR / 3M Term), `simple_average` (calendar-day
   * weighted arithmetic average of overnight fixings, e.g. CME 1M SOFR /
   * Fed Funds) or `compounded_in_arrears` with zero lookback (daily
   * compounded overnight fixings, e.g. CME 3M SOFR). Other variants are
   * rejected by validation.
   */
  compounding: FloatingLegCompounding;
  /**
   * Contract specifications
   */
  contract_specs: FutureContractSpecs;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Discount curve identifier
   */
  discount_curve_id: Id;
  /**
   * Optional overnight fixing calendar identifier.
   *
   * Required only when the contract currency has no registered standard
   * overnight calendar. Otherwise the currency standard is used.
   */
  fixing_calendar_id?: Id | null;
  /**
   * Underlying rate fixing date.
   *
   * Defaults to `terms.last_trading_date` when omitted.
   */
  fixing_date?: DateWire | null;
  /**
   * Forward curve identifier
   */
  forward_curve_id: Id;
  /**
   * Unique identifier
   */
  id: Id;
  /**
   * Optional rate-index identity keying the historical fixing series.
   *
   * When omitted, historical fixings use `forward_curve_id`. Fixing series
   * are looked up strictly as `FIXING:{id}` without alias fallback.
   */
  index_id?: Id | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Rate period end date.
   *
   * Defaults to `period_start + contract_specs.delivery_months` months when omitted.
   */
  period_end?: DateWire | null;
  /**
   * Rate period start date.
   *
   * Defaults to 2 calendar days after fixing date when omitted.
   */
  period_start?: DateWire | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Standard listed position, multiplier, price and lifecycle terms.
   */
  terms: ListedFutureTerms;
  /**
   * Normal-rate volatility surface for automatic term-rate convexity only.
   * Overnight automatic convexity instead requires explicit Hull-White
   * mean reversion and short-rate sigma in `instrument_pricing_overrides.model_config`.
   */
  vol_surface_id?: Id | null;
}
/**
 * Contract specifications for interest rate futures.
 *
 * Encapsulates exchange-defined contract parameters and optional convexity
 * adjustment for pricing.
 */
export interface FutureContractSpecs {
  /**
   * Optional pre-computed convexity adjustment (in rate terms).
   *
   * # Usage
   *
   * - `Some(0.0)`: Explicitly disable model-based adjustment (strict mode)
   * - `Some(x)`: Use fixed adjustment of `x` (e.g., from broker quote)
   * - `None`: Term futures use `vol_surface_id`; overnight futures use explicit
   *   `hw1f_mean_reversion` and `hw1f_sigma` in instrument model configuration.
   *
   * # Market Practice
   *
   * For calibration, use `Some(0.0)` and let the curve fitting process
   * implicitly absorb the convexity. For pricing with a pre-built curve,
   * either:
   * - Use a fixed adjustment from broker/vendor data
   * - Provide a volatility surface for model-based calculation
   */
  convexity_adjustment?: number | null;
  /**
   * Number of delivery months (e.g., 3 for quarterly contracts)
   */
  delivery_months: number;
  /**
   * Face value of one contract in currency units (e.g., $1,000,000 for
   * Eurodollar/SOFR futures)
   */
  face_value: number;
  /**
   * Tick size in price points (e.g., 0.0025 = 0.25bp for SOFR futures)
   */
  tick_size: number;
}
/**
 * Standardized position, multiplier, and lifecycle terms for a listed future.
 */
export interface ListedFutureTerms {
  /**
   * Number of exchange contracts. Fractional values are permitted for
   * portfolio aggregation but must be finite and strictly positive.
   */
  contracts: number;
  /**
   * Currency in which variation margin is paid.
   */
  currency: Currency;
  /**
   * Trade fill price in the same price-point units as the market mark.
   */
  entry_price: number;
  /**
   * Final date on which the contract trades.
   */
  last_trading_date: DateWire;
  /**
   * Settlement-currency value of one full price point per contract.
   */
  multiplier: number;
  /**
   * Long or short position direction.
   */
  position: Position;
  /**
   * Optional live exchange mark, in price points.
   */
  quoted_price?: number | null;
  /**
   * Cash or physical final settlement convention.
   */
  settlement?: ListedFutureSettlement;
  /**
   * Date on which final cash settlement is completed.
   */
  settlement_date: DateWire;
  /**
   * Optional official final settlement price, in price points.
   */
  settlement_price?: number | null;
}
/**
 * Option on an arbitrary interest-rate futures price.
 *
 * One instrument covers exchange-listed contracts and bilateral/OTC trades.
 * All economics are caller-supplied; no exchange symbol or contract definition
 * is embedded in the type.
 */
export interface InterestRateFutureOption {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs: the flat option volatility in
   * `market_quotes.implied_volatility` (required while live) and optional
   * tree-step overrides.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Complete listed or bilateral option-on-future terms.
   */
  terms: FutureOptionTerms;
}
/**
 * Shared contractual and pricing terms for an asset-owned option on a future.
 */
export interface FutureOptionTerms {
  /**
   * Number of option contracts.
   */
  contracts: number;
  /**
   * Premium, variation-margin, and settlement currency.
   */
  currency: Currency;
  /**
   * Day-count convention for option time and discount-rate inference.
   */
  day_count: DayCount;
  /**
   * Settlement-currency discount curve.
   */
  discount_curve_id: Id;
  /**
   * Recorded early-exercise or expiry observation. Required from expiry onward.
   */
  exercise?: FutureOptionExercise | null;
  /**
   * European or American exercise convention.
   */
  exercise_style: ExerciseStyle;
  /**
   * Contractual option expiry.
   */
  expiry: DateWire;
  /**
   * Current futures mark in the contract's price units.
   */
  futures_price: number;
  /**
   * Black-76 or normal quotation model.
   */
  model: FutureOptionModel;
  /**
   * Settlement-currency value of one underlying futures price point per contract.
   */
  multiplier: number;
  /**
   * Option trade or settlement reference price in option price points.
   *
   * Required for [`FutureOptionPremiumStyle::FuturesStyle`]. Set this to the
   * trade price for cumulative P&L since inception or to the preceding
   * official settlement price for one-day variation margin.
   */
  option_reference_price?: number | null;
  /**
   * Call or put payoff.
   */
  option_type: OptionType;
  /**
   * Long-holder or short-writer position.
   */
  position?: Position;
  /**
   * Up-front premium or futures-style variation-margin convention.
   */
  premium_style: FutureOptionPremiumStyle;
  /**
   * Cash payment or delivery of an underlying future.
   */
  settlement: FutureOptionSettlement;
  /**
   * Option strike in the same futures-price points.
   */
  strike: number;
  /**
   * Underlying futures identifier or descriptive label.
   */
  underlying: string;
  /**
   * Optional change in the underlying futures price, in price points, for
   * a one-basis-point increase in its mapped rate or yield risk factor.
   *
   * Rate-futures-option wrappers use this caller-supplied transform to
   * report DV01 without inferring economics from an exchange symbol.
   */
  underlying_price_change_per_bp?: number | null;
}
/**
 * Exercise or assignment observation for an option on a future.
 */
export interface FutureOptionExercise {
  /**
   * Exercise date. European options require this to equal contractual expiry.
   */
  date: DateWire;
  /**
   * Official underlying futures price used to determine exercise.
   */
  futures_price: number;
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
   * Contractual index for coupon conventions, fixings and calibrated Hull-White parameters.
   * When omitted the projection curve identifier is also the contractual index.
   */
  index_id?: Id | null;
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
 * CMS (Constant Maturity Swap) swap instrument.
 *
 * One leg pays a CMS rate (the par swap rate for a reference tenor, e.g., 10Y)
 * observed on each fixing date, and the other leg pays a fixed or floating rate.
 *
 * The CMS rate requires a convexity adjustment because the CMS rate is not a
 * martingale under the payment measure. The adjustment depends on the correlation
 * between the CMS rate and the numeraire (annuity).
 *
 * # Reference
 *
 * Hagan, P. S. (2003). "Convexity Conundrums: Pricing CMS Swaps, Caps, and Floors."
 * *Wilmott Magazine*, March, 38-44. `docs/REFERENCES.md#hagan-2003-cms-convexity`
 */
export interface CmsSwap {
  /**
   * Accrual fractions for each CMS period.
   */
  accrual_fractions: number[];
  /**
   * Attributes for scenario selection and grouping.
   */
  attributes?: Attributes;
  /**
   * Optional cap on the CMS rate (decimal).
   */
  cms_cap?: number | null;
  /**
   * Explicit CMS benchmark fixing identifier used for historical fixings
   * (`FIXING:<cms_fixing_index_id>`), distinct from `forward_curve_id` and `index_id`.
   */
  cms_fixing_index_id?: Id | null;
  /**
   * Optional floor on the CMS rate (decimal).
   */
  cms_floor?: number | null;
  /**
   * Additive spread over the CMS rate in basis points (10 = 10bp).
   */
  cms_spread_bp?: DecimalWire;
  /**
   * Tenor of the CMS reference swap (e.g. 10Y); must be month- or year-based.
   */
  cms_tenor: Tenor;
  /**
   * Day count convention for CMS leg accrual.
   */
  day_count: DayCount;
  /**
   * Discount curve ID for present value calculations.
   */
  discount_curve_id: Id;
  /**
   * Fixing dates for CMS rate observations.
   */
  fixing_dates: DateWire[];
  /**
   * Forward/projection curve ID for CMS rate projection.
   */
  forward_curve_id: Id;
  /**
   * Funding leg definition (fixed or floating).
   */
  funding_leg: FundingLeg;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Rate-index convention-registry key of the underlying swap (e.g. `USD-SOFR-OIS`).
   * Required for USD CMS; legacy contracts must name their legacy index explicitly.
   */
  index_id?: Id | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount.
   */
  notional: Money;
  /**
   * Payment dates for the CMS leg.
   */
  payment_dates: DateWire[];
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Pay direction: `Pay` means pay CMS leg, receive funding leg.
   */
  side: PayReceive;
  /**
   * Day count of the underlying swap fixed leg (overrides convention).
   */
  swap_fixed_day_count?: DayCount | null;
  /**
   * Fixed leg frequency of the underlying swap (overrides convention).
   */
  swap_fixed_frequency?: Tenor | null;
  /**
   * Day count of the underlying swap floating leg (overrides convention).
   */
  swap_float_day_count?: DayCount | null;
  /**
   * Floating leg frequency of the underlying swap (overrides convention).
   */
  swap_float_frequency?: Tenor | null;
  /**
   * Volatility surface ID for CMS convexity adjustment.
   */
  vol_surface_id: Id;
}
/**
 * Contractual dates and accrual fraction of one CMS funding coupon.
 */
export interface FundingPeriod {
  /**
   * Exclusive accrual end, independent of payment-date adjustment.
   */
  accrual_end: DateWire;
  /**
   * Inclusive accrual start, independent of the CMS observation date.
   */
  accrual_start: DateWire;
  /**
   * Positive year fraction measured using the funding leg day count.
   */
  accrual_year_fraction: number;
  /**
   * Contractual payment date after business-day adjustment.
   */
  payment_date: DateWire;
  /**
   * Floating index observation date; ignored for fixed funding.
   */
  reset_date: DateWire;
}
/**
 * CMS option instrument (cap/floor on CMS rates).
 */
export interface CmsOption {
  /**
   * Finite nonnegative accrual fractions for each period; zero gives a zero coupon.
   */
  accrual_fractions: number[];
  /**
   * Attributes for scenario selection and grouping
   */
  attributes?: Attributes;
  /**
   * Explicit CMS benchmark fixing identifier used for historical fixings
   * (`FIXING:<cms_fixing_index_id>`), distinct from `forward_curve_id` and `index_id`.
   */
  cms_fixing_index_id?: Id | null;
  /**
   * Tenor of the CMS reference swap (e.g. 10Y); must be month- or year-based.
   */
  cms_tenor: Tenor;
  /**
   * Day count convention for the option accrual
   */
  day_count: DayCount;
  /**
   * Discount curve ID for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Observation/fixing dates for CMS rate
   */
  fixing_dates: DateWire[];
  /**
   * Forward/projection curve ID for CMS rate projection
   */
  forward_curve_id: Id;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Rate-index convention-registry key of the underlying swap (e.g. `USD-SOFR-OIS`).
   *
   * When set, provides default values for `swap_fixed_frequency`, `swap_float_frequency`,
   * `swap_fixed_day_count`, and `swap_float_day_count`. Individual fields still
   * override the convention when explicitly set. Required for USD CMS.
   */
  index_id?: Id | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Option type (call or put on CMS rate)
   */
  option_type: OptionType;
  /**
   * Payment dates for each period (usually fixing date + lag or period end)
   */
  payment_dates: DateWire[];
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Strike (fixed rate for CMS option)
   */
  strike: DecimalWire;
  /**
   * Day count convention of the underlying swap fixed leg (overrides convention if set)
   */
  swap_fixed_day_count?: DayCount | null;
  /**
   * Fixed leg frequency of the underlying swap (overrides convention if set)
   */
  swap_fixed_frequency?: Tenor | null;
  /**
   * Optional day count convention of the underlying swap floating leg
   */
  swap_float_day_count?: DayCount | null;
  /**
   * Floating leg frequency of the underlying swap (overrides convention if set)
   */
  swap_float_frequency?: Tenor | null;
  /**
   * Volatility surface ID for CMS rates
   */
  vol_surface_id: Id;
}
/**
 * Simple deposit instrument with optional quoted rate.
 *
 * Represents a single-period deposit where principal is exchanged
 * at start and principal plus interest at maturity.
 *
 * # Market Convention Fields
 *
 * The instrument supports optional settlement convention fields for proper
 * business-day adjusted cashflow generation:
 *
 * - `business_day_convention`: Business day convention for date adjustment (default: ModifiedFollowing)
 * - `calendar_id`: Holiday calendar identifier for business day logic (e.g., "nyse", "target")
 *
 * `start_date` is always the accrual start (spot) date. Callers holding a
 * trade date compute the spot date before building. When `calendar_id` is
 * set, `start_date` and `maturity` are adjusted by the business day
 * convention.
 */
export interface Deposit {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Business day convention for date adjustments.
   *
   * Used to adjust the effective start/end dates to valid business days.
   * Default: `ModifiedFollowing` (standard money market convention).
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional holiday calendar identifier for business day logic.
   *
   * Examples: "nyse", "target", "london", "tokyo".
   * When set, enables calendar-aware spot date and accrual date adjustments.
   */
  calendar_id?: Id | null;
  /**
   * Day count convention for interest accrual.
   */
  day_count: DayCount;
  /**
   * Discount curve id used for valuation and par extraction.
   */
  discount_curve_id: Id;
  /**
   * Optional contractual simple rate r (annualised decimal, 0.045 = 4.5%) for the deposit.
   *
   * Note: `cashflow_schedule()` requires `fixed_rate` to be set. Leaving it as `None`
   * is only appropriate if the caller never requests cashflow generation/PV from
   * this instrument (e.g., constructing placeholders).
   */
  fixed_rate?: DecimalWire | null;
  /**
   * Unique identifier for the deposit.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Maturity date of the deposit period.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Principal amount of the deposit.
   */
  notional: Money;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Start date of the deposit period.
   */
  start_date: DateWire;
}
/**
 * Repurchase Agreement instrument.
 */
export interface Repo {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Business day convention
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional calendar for business day adjustments
   */
  calendar_id?: Id | null;
  /**
   * Cash amount being lent/borrowed
   */
  cash_amount: Money;
  /**
   * Collateral specification
   */
  collateral: CollateralSpec;
  /**
   * Day count convention for interest calculations
   */
  day_count: DayCount;
  /**
   * Discount curve identifier for valuation
   */
  discount_curve_id: Id;
  /**
   * Haircut percentage (as decimal, e.g., 0.02 = 2%)
   */
  haircut: number;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Optional margin specification for mark-to-market margining.
   *
   * When present, enables margin call generation, collateral valuation,
   * and margin interest calculations. See [`RepoMarginSpec`] for details.
   */
  margin_spec?: RepoMarginSpec | null;
  /**
   * Maturity date of the repo
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Repo rate (annual, as decimal)
   */
  repo_rate: DecimalWire;
  /**
   * Type of repo
   */
  repo_type: RepoType;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Start date of the repo
   */
  start_date: DateWire;
  /**
   * Whether this is a tri-party repo
   */
  triparty: boolean;
}
/**
 * Specification of collateral backing a repo.
 */
export interface CollateralSpec {
  /**
   * Type of collateral (general vs special)
   */
  collateral_type: CollateralType;
  /**
   * Identifier of the collateral security (for special collateral, the
   * special security itself).
   */
  instrument_id: Id;
  /**
   * Market value identifier in MarketContext (e.g., "BOND_ABC_PRICE")
   */
  market_value_id: Id;
  /**
   * Quantity/face value of collateral
   */
  quantity: number;
}
/**
 * GMRA 2011 compliant repo margin specification.
 *
 * Defines margin maintenance parameters for repurchase agreements
 * following GMRA 2011 standards.
 *
 * # GMRA 2011 References
 *
 * - Paragraph 4: Margin Maintenance
 * - Paragraph 5: Income Payments
 * - Paragraph 8: Substitution
 * - Annex I: Margin Ratio and Haircut
 */
export interface RepoMarginSpec {
  /**
   * Tenor of margin valuation and calls.
   */
  call_frequency: MarginTenor;
  /**
   * Eligible collateral for substitution (if allowed).
   */
  eligible_substitutes?: EligibleCollateralSchedule | null;
  /**
   * Percentage deviation that triggers a margin call.
   *
   * E.g., 0.01 = 1% deviation from margin ratio triggers a call.
   * If the current ratio falls below `margin_ratio * (1 - threshold)`,
   * a margin call is generated.
   */
  margin_call_threshold: number;
  /**
   * Margin interest rate (if applicable).
   *
   * Typically tied to overnight rates (Fed Funds, SONIA, ESTR).
   */
  margin_interest_rate?: number | null;
  /**
   * Margin ratio (e.g., 1.02 = 102% collateralization required).
   *
   * GMRA typically expresses this as the ratio of Market Value
   * of Securities to Purchase Price.
   */
  margin_ratio: number;
  /**
   * Type of margin mechanism.
   */
  margin_type: RepoMarginType;
  /**
   * Whether margin interest is paid on cash margin transfers.
   *
   * Under GMRA, the parties may agree to pay interest on
   * cash margin transfers.
   */
  pays_margin_interest: boolean;
  /**
   * Settlement lag for margin transfers (business days).
   *
   * GMRA standard is typically same-day (0) or next-day (1).
   */
  settlement_lag: number;
  /**
   * Whether collateral substitution is permitted.
   *
   * GMRA Paragraph 8 governs substitution rights.
   */
  substitution_allowed: boolean;
}
/**
 * Credit Default Swap instrument.
 *
 * # Market Standards & Citations (Week 5)
 *
 * ## ISDA Standards
 *
 * This implementation follows the **ISDA 2014 Credit Derivatives Definitions**:
 * - **Section 1.1:** General Terms and Credit Events
 * - **Section 3.2:** Fixed Payments (Premium Leg)
 * - **Section 3.3:** Floating Payments (Protection Leg)
 * - **Section 7.1:** Settlement Terms
 *
 * ## ISDA CDS Standard Model
 *
 * The pricing engine implements the **ISDA CDS Standard Model (2009)**:
 * - Quarterly premium payments (20th of Mar/Jun/Sep/Dec - IMM dates)
 * - ACT/360 day count
 * - Business-day rule and payment calendar from the region's record in the
 *   CDS convention registry (North America: Following on `usny`)
 * - Accrual-on-default included in premium leg
 * - Settlement: T+3 (North America), T+1 (Europe post-2009)
 *
 * ## Integration Method
 *
 * Protection and accrual-on-default legs use one piecewise-analytical
 * integration engine. Hazard- and discount-curve knots are mandatory
 * boundaries; configurable intra-knot substeps control the additional
 * resolution between those boundaries.
 *
 * ## References
 *
 * - ISDA 2014 Credit Derivatives Definitions `docs/REFERENCES.md#isda-2014-credit-definitions`
 * - "Modelling Single-name and Multi-name Credit Derivatives" by O'Kane (2008) `docs/REFERENCES.md#o-kane-2008`
 * - ISDA CDS Standard Model Implementation (Markit, 2009) `docs/REFERENCES.md#isda-cds-standard-model`
 * - Bloomberg CDSW / *The Bloomberg CDS Model* (DOCS 2057273)
 *   `docs/REFERENCES.md#bloomberg-cds-model`
 *
 * See unit tests and `examples/` for usage.
 */
export interface CreditDefaultSwap {
  /**
   * Additional attributes
   */
  attributes?: Attributes;
  /**
   * ISDA convention
   */
  convention: CdsConvention;
  /**
   * ISDA documentation clause for restructuring credit events.
   *
   * Controls which restructuring events trigger protection payments and
   * the maximum deliverable obligation maturity upon restructuring:
   *
   * - **Cr14** (Full Restructuring): All restructuring events trigger; no maturity cap.
   * - **Mr14** (Modified Restructuring): Restructuring triggers with 30-month maturity cap.
   * - **Mm14** (Modified-Modified Restructuring): Restructuring triggers with 60-month cap.
   * - **Xr14** (No Restructuring): Restructuring does not trigger protection.
   *
   * If `None`, the effective clause is derived from the CDS convention:
   * - `IsdaNa` / `IsdaAs` -> `Xr14` (no restructuring, North American / Asian standard)
   * - `IsdaEu` -> `Mm14` (modified-modified restructuring, European standard)
   *
   * See [`doc_clause_effective`](Self::doc_clause_effective) for resolution logic.
   */
  doc_clause?: CdsDocClause | null;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Whether scheduled premium and actual upfront payable on the valuation date
   * are still due. A booked trade must explicitly elect this boundary.
   */
  include_valuation_date_cashflows: boolean;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Optional OTC margin specification for VM/IM.
   *
   * For cleared CDS (e.g., via ICE Clear Credit), use
   * `OtcMarginSpec::cleared("ICE", Currency::USD)`. For bilateral
   * CDS, use `OtcMarginSpec::bilateral_simm(...)`; an explicit
   * `SimmCreditClassification` is required so CS01 is routed to the correct CQ sector
   * bucket or the credit non-qualifying risk class.
   */
  margin_spec?: OtcMarginSpec | null;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Premium leg specification
   */
  premium_leg: PremiumLegSpec;
  /**
   * Optional protection effective date for forward-starting CDS.
   *
   * When `Some(date)`, protection begins on the specified date rather than
   * the premium leg start date. This allows a CDS where premium accrues
   * from the original start date but credit protection only kicks in later.
   *
   * Must satisfy: `premium.start <= protection_effective_date <= premium.end`.
   *
   * When `None`, protection starts on the premium leg start date (standard CDS).
   */
  protection_effective_date?: DateWire | null;
  /**
   * Protection leg specification
   */
  protection_leg: ProtectionLegSpec;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Buyer/seller perspective
   */
  side: PayReceive;
  /**
   * Upfront payment (Date, Money).
   *
   * The amount is defined as a payment from Protection Buyer to Protection Seller.
   * - If positive: Buyer pays Seller.
   * - If negative: Seller pays Buyer.
   *
   * @minItems 2
   * @maxItems 2
   */
  upfront?: [DateWire, Money] | null;
  /**
   * Valuation presentation convention.
   *
   * Defaults to Bloomberg CDSW clean. Set `IsdaDirty` only when
   * reproducing academic ISDA Standard Model literature.
   */
  valuation_convention?: CdsValuationConvention;
}
/**
 * Specification for CDS premium legs.
 */
export interface PremiumLegSpec {
  /**
   * Business day convention.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Holiday calendar identifier.
   */
  calendar_id?: Id | null;
  /**
   * Contractual running coupon in basis points (e.g., `100` = 1% per
   * annum, the standard CDX.NA.IG coupon; `500` for high yield).
   */
  coupon_bp: DecimalWire;
  /**
   * Contractual date regime of the premium schedule: `standard` CDS roll
   * dates or a `bespoke` schedule from `frequency` and `stub`.
   */
  date_regime: CdsDateRegime;
  /**
   * Day count convention.
   */
  day_count: DayCount;
  /**
   * Discount curve identifier.
   */
  discount_curve_id: Id;
  /**
   * End date of protection.
   */
  end: DateWire;
  /**
   * Payment frequency.
   */
  frequency: Tenor;
  /**
   * Start date of protection.
   */
  start: DateWire;
  /**
   * Stub convention of a bespoke schedule; the standard regime owns its
   * own stub.
   */
  stub?: StubKind;
}
/**
 * Specification for CDS protection legs.
 */
export interface ProtectionLegSpec {
  /**
   * Hazard curve identifier for default probabilities.
   */
  credit_curve_id: Id;
  /**
   * Recovery rate as a decimal fraction in `[0.0, 1.0)`.
   */
  recovery_rate: number;
  /**
   * Settlement delay in business days.
   */
  settlement_delay: number;
}
/**
 * CDS Index instrument definition
 */
export interface CdsIndex {
  /**
   * Attributes for tagging and selection
   */
  attributes?: Attributes;
  /**
   * Optional list of constituents when using `IndexPricing::Constituents`
   */
  constituents?: CdsIndexConstituent[];
  /**
   * Regional ISDA convention
   */
  convention: CdsConvention;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Whether scheduled premium and actual upfront payable on the valuation date
   * are still due. A booked trade must explicitly elect this boundary.
   */
  include_valuation_date_cashflows: boolean;
  /**
   * Index factor (fraction of surviving notional since series inception)
   */
  index_factor: number;
  /**
   * Index name, e.g., "CDX.NA.IG", "CDX.NA.HY", "iTraxx Europe"
   */
  index_name: string;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Optional OTC margin specification for VM/IM.
   *
   * CDS indices are typically cleared through ICE Clear Credit. Use
   * `OtcMarginSpec::cleared("ICE", Currency::USD)` for standard cleared
   * indices. Bilateral SIMM indices must attach an explicit
   * `SimmCreditClassification` rather than infer qualifying status from the
   * index name.
   */
  margin_spec?: OtcMarginSpec | null;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount of the index
   */
  notional: Money;
  /**
   * Number of reference entities in the index pool.
   *
   * Required for portfolio-level analytics (e.g. jump-to-default) when
   * `constituents` is empty (`SingleCurve` mode), since the per-name
   * risk number is `notional / N · LGD`. Index pool sizes drift with
   * series — iTraxx Crossover has been 75 names only since Series 9,
   * and CDX.NA.HY membership varies — so this is supplied explicitly
   * rather than inferred from `index_name`. Standard presets populate
   * it via `CdsIndex::from_preset`; set it directly with
   * `with_num_constituents` for custom indices.
   */
  num_constituents?: number | null;
  /**
   * Premium leg specification (coupon schedule and discounting)
   */
  premium_leg: PremiumLegSpec;
  /**
   * Pricing aggregation mode
   */
  pricing: IndexPricing;
  /**
   * Protection leg specification (credit curve and settlement)
   */
  protection_leg: ProtectionLegSpec;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Series number (e.g., 42)
   */
  series: number;
  /**
   * Protection buyer/seller perspective
   */
  side: PayReceive;
  /**
   * Contractual upfront payment `(payment date, amount)` on the index
   * notional. A positive amount is paid by the protection buyer to the
   * seller; a negative amount by the seller to the buyer. It is
   * discounted from its payment date and dropped once that date is before
   * the valuation date.
   *
   * @minItems 2
   * @maxItems 2
   */
  upfront?: [DateWire, Money] | null;
  /**
   * Valuation presentation convention.
   *
   * Defaults to Bloomberg CDSW clean. Set `IsdaDirty` only when
   * reproducing academic ISDA Standard Model literature or dirty cash conservation.
   */
  valuation_convention?: CdsValuationConvention;
  /**
   * Version number within series
   */
  version: number;
}
/**
 * Constituent in a CDS index with weight and credit parameters.
 */
export interface CdsIndexConstituent {
  /**
   * Credit configuration for the issuer (includes hazard curve id and recovery)
   */
  credit: CreditParams;
  /**
   * Whether the constituent has defaulted. Defaulted names are excluded from the
   * premium leg but their settled protection payment is already reflected in `index_factor`.
   * Per O'Kane (2008) Ch. 7: "On default, the protection payment is settled and the
   * name is removed from the index. The index factor adjusts to reflect the reduced notional."
   */
  defaulted?: boolean;
  /**
   * Weight of the issuer in the index notional (e.g., 1/125.0 for CDX IG)
   */
  weight: number;
}
/**
 * Issuer/reference entity credit parameters.
 */
export interface CreditParams {
  /**
   * Credit curve identifier.
   */
  credit_curve_id: Id;
  /**
   * Recovery rate (`0.0` to `1.0`).
   */
  recovery_rate: number;
  /**
   * Reference entity (issuer being protected).
   */
  reference_entity: string;
}
/**
 * CDS Tranche instrument definition (boilerplate)
 */
export interface CdsTranche {
  /**
   * Attachment point in percent (e.g., 0.0 for equity)
   */
  attach_pct: number;
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Business day convention
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional holiday calendar id
   */
  calendar_id?: Id | null;
  /**
   * Contract's selected dependence law, used across valuation and risk.
   */
  copula: TrancheCopula;
  /**
   * Running coupon in basis points (e.g., 100 = 1.00%)
   */
  coupon_bp: number;
  /**
   * Original-pool loss and recovery increments by recognition date. An empty history is pristine.
   */
  credit_events: TrancheCreditEvent[];
  /**
   * Credit index identifier for survival/loss modeling (placeholder)
   */
  credit_index_id: Id;
  /**
   * Contractual date regime of the coupon schedule (record
   * CALIBRATION-FRAMEWORK-007, O7): `standard` CDS roll dates (20th of Mar,
   * Jun, Sep, Dec) from an on-roll accrual start, or a `bespoke` schedule
   * from `frequency` and `stub`. Required; there is no default regime.
   */
  date_regime: CdsDateRegime;
  /**
   * Day count (typically Act/360)
   */
  day_count: DayCount;
  /**
   * Detachment point in percent (e.g., 3.0 for 0-3% tranche)
   */
  detach_pct: number;
  /**
   * Discount curve identifier (by quote currency)
   */
  discount_curve_id: Id;
  /**
   * Payment frequency (typically quarterly)
   */
  frequency: Tenor;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Index name (e.g., "CDX.NA.IG", "CDX.NA.HY", "iTraxx EUR")
   */
  index_name: string;
  /**
   * Published version of this index series, starting at one.
   */
  index_version: number;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Maturity date of the tranche
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount of the tranche
   */
  notional: Money;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Series number (e.g., 37)
   */
  series: number;
  /**
   * Tranche side, as on CDS and CdsIndex: `pay` buys protection (pays the
   * running premium), `receive` sells protection (receives the premium).
   */
  side: PayReceive;
  /**
   * Optional effective date for schedule anchoring (if None, uses as_of date)
   */
  start_date?: DateWire | null;
  /**
   * Stub convention of a bespoke coupon schedule; the standard regime owns
   * its own stub. Defaults to `short_front`.
   */
  stub?: StubKind;
  /**
   * Optional upfront payment (date, amount). Positive means paid by protection buyer.
   *
   * @minItems 2
   * @maxItems 2
   */
  upfront?: [DateWire, Money] | null;
}
/**
 * Recognized principal loss and recovery at the close of one credit event date.
 */
export interface TrancheCreditEvent {
  /**
   * Recognition date. The change affects opening outstanding the following day.
   */
  date: DateWire;
  /**
   * Original-roster issuer IDs exiting a named pool on this date. Empty for a homogeneous pool.
   */
  exited_issuers: string[];
  /**
   * Incremental recognized loss as a fraction of original pool principal.
   */
  loss: number;
  /**
   * Incremental recovered principal as a fraction of original pool principal.
   */
  recovered: number;
}
/**
 * Credit option instrument (option on CDS spread or clean index price)
 *
 * The public pricing surface supports European options with cash or
 * physical settlement. Before expiry, cash- and physical-settled options
 * carry the same cash-equivalent model NPV and route through the same
 * quadrature; the clean payoff excludes accrued because the same underlying
 * accrued appears on both sides before exercise and cancels. A physical
 * exercise cashflow at settlement is dirty (includes accrued at exercise
 * settlement), and this pricer does not create or deliver a live underlying
 * CDS position — valuation at or after a physical exercise boundary fails
 * explicitly. Non-European exercise is rejected at pricing time so
 * deserialized instruments cannot silently fall through to an unsupported
 * engine.
 */
export interface CdsOption {
  /**
   * Additional attributes
   */
  attributes?: Attributes;
  /**
   * Contractual running coupon `c` of the underlying CDS, in basis points
   * (e.g., `100` for the standard CDX.NA.IG coupon, `500` for the
   * standard CDX.NA.HY coupon). When `None`, the synthetic underlying
   * CDS uses `strike` as its running coupon — the appropriate single-name
   * SNAC default where the trade is struck at the par spread. For CDS
   * index options where the index has a fixed standard coupon different
   * from the option strike, set this explicitly so the strike-adjustment
   * term `H(K) = ξN(c − K)A(K)` (DOCS 2055833 Eq. 2.4) is populated.
   */
  coupon_bp?: DecimalWire | null;
  /**
   * Credit curve identifier
   */
  credit_curve_id: Id;
  /**
   * Discount curve identifier
   */
  discount_curve_id: Id;
  /**
   * Payment date of the exercise proceeds, defaulting to legal expiry.
   * Must be on or after expiry and before CDS maturity. Discounting uses
   * this date; spread variance ends at legal expiry.
   */
  exercise_settlement_date?: DateWire | null;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Current index factor `f` at valuation: the surviving fraction of the
   * original index notional, in `(0, 1]`. Defaults to `1.0` (no settled
   * defaults) and scales the notional only when `underlying_is_index`.
   * See [`Self::strike_index_factor`] for the original factor `f0`
   * attached to a clean-price strike.
   */
  index_factor?: number;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Whether the option knocks out if the underlying defaults before
   * exercise. This is contract-specific; new instruments default to
   * no-knockout and legacy single-name books can opt in explicitly.
   */
  knockout?: boolean;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Option type (Call = right to buy protection, Put = right to sell protection)
   */
  option_type: OptionType;
  /**
   * Convention used to select the synthetic underlying CDS accrual start
   * when `underlying_start_date` is not explicitly supplied.
   */
  protection_start_convention?: ProtectionStartConvention;
  /**
   * Realized (settled) cumulative index loss from option inception to
   * valuation date, as a decimal fraction of the original index notional
   * in `[0, 1]`. Defaults to `0.0`.
   *
   * Bloomberg CDSO treats index options as no-knockout. Settled losses
   * after option inception are therefore deterministic payoff adjustments
   * at exercise (DOCS 2055833 Eq. 2.5 and DOCS 2151513). Single-name
   * options knock out instead and must leave this at `0.0`.
   */
  realized_loss?: number;
  /**
   * Recovery rate assumption
   */
  recovery_rate: number;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement type
   */
  settlement: SettlementType;
  /**
   * Typed option strike: a decimal forward spread (`{"spread": "0.0325"}`)
   * or a clean price in percentage points (`{"clean_price_pct": "107.0"}`).
   */
  strike: CdsOptionStrike;
  /**
   * Original index factor `f0` attached to the option strike.
   *
   * Distinct from [`Self::index_factor`], which is the current factor
   * `f` at valuation: defaults settled between option strike and
   * valuation reduce `f` below `f0`. A clean-price strike quotes the
   * price on `f0` notional, so its deterministic payoff term scales by
   * `f0 / f`; the strike factor is therefore required for clean-price
   * strikes (`CdsOptionStrike::CleanPricePct`) and must not be inferred
   * from the current factor after a default. Rejected for spread
   * strikes, whose payoff does not reference it.
   */
  strike_index_factor?: number | null;
  /**
   * Convention used by the underlying CDS contract.
   *
   * This controls the CDS schedule, settlement lag, business day convention,
   * and other market-standard mechanics used when deriving forward spread and
   * risky annuity for the option's underlying.
   */
  underlying_convention?: CdsConvention;
  /**
   * If true, the underlying is a CDS index; else single-name CDS.
   *
   * The Bloomberg CDSO model treats the two cases differently in the
   * no-knockout calibration `F_0 = E[V_te]` (DOCS 2055833 §1.2): index
   * options trade no-knockout and the calibration target includes the
   * `(1−R)·(1−q_te)` FEP-equivalent contribution; single-name options
   * knock out on default and skip it.
   */
  underlying_is_index?: boolean;
  /**
   * Underlying CDS maturity date
   */
  underlying_maturity: DateWire;
  /**
   * Underlying CDS accrual-effective date used for forward spread and risky
   * annuity. Bloomberg CDSO can quote a standard CDS effective date before
   * option expiry; in that case premium accrues from this date while
   * protection starts at expiry.
   */
  underlying_start_date?: DateWire | null;
  /**
   * Volatility surface identifier
   */
  vol_surface_id: Id;
}
/**
 * Simple equity (spot) instrument.
 *
 * Represents a spot equity position that can be priced using market data.
 * The price can come from direct market quotes or be computed from
 * underlying fundamentals.
 */
export interface Equity {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Currency in which the equity is quoted
   */
  currency: Currency;
  /**
   * Discount curve ID for pricing
   */
  discount_curve_id: Id;
  /**
   * Optional discrete cash dividends `(ex_date, amount)` for single-name forwards.
   */
  discrete_dividends?: [DateWire, number][];
  /**
   * Market-scalar id of the unitless continuous dividend yield (decimal,
   * 0.02 = 2%). `None` means a zero dividend yield.
   */
  div_yield_id?: Id | null;
  /**
   * Unique identifier for the equity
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
   * Optional number of shares held (defaults to 1 if not specified).
   */
  quantity?: number | null;
  /**
   * Optional quoted spot price per share in `currency`. When set it wins
   * over the `spot_id` market lookup.
   */
  quoted_spot?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Market-scalar id (`MarketContext::get_price`) of the spot price per
   * share. Required unless `quoted_spot` is set; no id is ever derived from
   * the ticker or instrument id.
   */
  spot_id?: Id | null;
  /**
   * Ticker symbol (e.g., "AAPL", "MSFT")
   */
  ticker: string;
}
/**
 * Equity option instrument
 */
export interface EquityOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Currency of the strike, premium and present value.
   */
  currency: Currency;
  /**
   * Model year fraction for volatility, dividend carry and exercise times; defaults to ACT/365F. Discount factors retain the curve's own date convention.
   */
  day_count?: DayCount;
  /**
   * Discount curve ID for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Optional discrete dividend schedule for more accurate pricing.
   *
   * Each entry is (ex-date, dividend_amount). When provided, the escrowed
   * dividend model is used: the spot price is adjusted by subtracting the
   * PV of future dividends before option pricing.
   *
   * # Escrowed Dividend Model
   *
   * The adjusted spot is:
   * ```text
   * S* = S - Σ D_i × DF(t_i)
   * ```
   * where D_i is each dividend amount and DF(t_i) is the discount factor
   * to the ex-date. The adjusted spot S* is then used in Black-Scholes
   * with zero dividend yield.
   *
   * # Reference
   *
   * - Haug, Haug, Lewis (2003). "Back to Basics: a new approach to the
   *   discrete dividend problem"
   */
  discrete_dividends?: [DateWire, number][];
  /**
   * Optional continuous dividend yield identifier.
   *
   * The dividend yield should be a unitless scalar representing the annualized
   * continuous dividend yield (e.g., 0.02 for 2%). This is used in the BSM model
   * as the `q` parameter: `d1 = (ln(S/K) + (r - q + σ²/2)T) / (σ√T)`.
   *
   * # Semantics by value
   *
   * - **`Some(id)`** — the lookup MUST succeed. A missing market scalar
   *   (or a non-unitless type) returns a hard error rather than silently
   *   defaulting to zero, preventing market-data configuration errors
   *   from quietly distorting P&L.
   * - **`None`** — there is *no implicit default curve*. The pricer treats
   *   the underlying as having **zero continuous dividend yield**. This is
   *   correct for non-dividend-paying single stocks; for index options
   *   (typically ~2% yield) callers should set `div_yield_id` explicitly.
   *
   * If `discrete_dividends` is non-empty, an escrowed-dividend adjustment
   * is applied to spot and `q` is set to 0 internally regardless of
   * `div_yield_id`.
   */
  div_yield_id?: Id | null;
  /**
   * Observed exercise or expiry state.
   *
   * Required from expiry onward. It fixes cash-settled intrinsic value or
   * identifies a physical-delivery obligation through its settlement date.
   */
  exercise?: EquityOptionExercise | null;
  /**
   * Exercise schedule for Bermudan options.
   *
   * Required when `exercise_style` is `Bermudan`. Each date represents a time
   * at which early exercise is permitted. Dates before as_of or after expiry
   * are filtered out automatically.
   * A date-only Bermudan opportunity is exercised on the ex-dividend stock when dates coincide.
   */
  exercise_dates?: DateWire[] | null;
  /**
   * Exercise style. American exercise includes both sides of an interior cash-dividend transfer.
   */
  exercise_style?: ExerciseStyle;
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
   * Option type (call or put)
   */
  option_type: OptionType;
  /**
   * Number of underlying units the option is written on; PV and Greeks scale linearly with it.
   */
  quantity: number;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement type (physical or cash)
   */
  settlement?: SettlementType;
  /**
   * Equity spot price identifier
   */
  spot_id: Id;
  /**
   * Strike price
   */
  strike: number;
  /**
   * Underlying equity ticker symbol
   */
  underlying_ticker: string;
  /**
   * Strike-indexed Black volatility surface with an expiry clock anchored on the valuation date.
   */
  vol_surface_id: Id;
}
/**
 * Observed exercise or expiry state for an equity option.
 *
 * From `date` onward the option pricer uses this fixed lifecycle state rather
 * than re-running the live option model. Cash settlement fixes the intrinsic
 * payoff from `spot`; physical settlement retains the marked delivery
 * obligation until `settlement_date`.
 */
export interface EquityOptionExercise {
  /**
   * Exercise date, or the expiry observation date for an unexercised option.
   */
  date: DateWire;
  /**
   * Whether the option was exercised or automatically assigned.
   */
  exercised: boolean;
  /**
   * Contractual cash-payment or physical-delivery date.
   */
  settlement_date: DateWire;
  /**
   * Observed underlying level used to determine the fixed cash payoff.
   */
  spot: number;
}
/**
 * Barrier option with a total trade rebate and explicit contractual monitoring.
 * Continuous monitoring uses closed-form pricing by default. Discrete monitoring
 * observes only the supplied dates and uses Monte Carlo by default.
 */
export interface BarrierOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Barrier level: the absolute underlying price that triggers the
   * knock-in/out, in the same quote units as `strike`.
   */
  barrier: number;
  /**
   * Barrier type (up/down, in/out)
   */
  barrier_type: BarrierType;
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
   * Terminal underlying fixing observed at expiry, in the same quote units
   * as `strike`.
   *
   * Required when valuing after expiry so the realized intrinsic value is
   * invariant to later market spot updates. At expiry, the current market
   * spot is used when this field is absent.
   */
  expiry_fixing?: number | null;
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
   * Contractual monitoring: continuous or an explicit, strictly increasing
   * set of observation dates no later than expiry. Discrete pricing does not
   * interpolate hits between those dates.
   */
  monitoring?: Monitoring;
  /**
   * Observed barrier state for expired options.
   *
   * Historical barrier monitoring must be supplied explicitly for expired
   * options because terminal spot alone does not reveal whether the barrier
   * was breached intralife and then reversed.
   */
  observed_barrier_breached?: boolean | null;
  /**
   * Option type (call or put)
   */
  option_type: OptionType;
  /**
   * Number of underlying units the option is written on; PV and Greeks scale linearly with it.
   */
  quantity: number;
  /**
   * Total contractual trade rebate in the payoff currency, independent of
   * notional. Knock-outs pay on a hit according to `rebate_timing`;
   * knock-ins pay at expiry only if no hit occurred.
   */
  rebate?: Money | null;
  /**
   * Payment timing of the rebate. Required exactly when `rebate` is set.
   *
   * For a knock-out, `at_hit` pays the rebate at the first qualifying hit
   * and `at_expiry` defers it to expiry. A knock-in (no-hit) rebate is
   * only determined at expiry, so it must be `at_expiry`; `at_hit` is
   * rejected. The analytical pricer values at-hit knock-out rebates via
   * the discounted first-passage closed form; Monte Carlo applies at-hit
   * timing via `with_rebate_at_hit`.
   */
  rebate_timing?: PayoutTiming | null;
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
 * Lookback option instrument.
 *
 * # Monitoring Convention
 *
 * This instrument uses **continuous monitoring** for analytical pricing. Real-world
 * lookback options are typically monitored discretely (daily closes). The continuous
 * formulas provide an upper bound; for accurate discrete pricing, use Monte Carlo.
 *
 * See module-level documentation for details on discrete monitoring adjustments.
 *
 * # Observed Extrema
 *
 * For seasoned options (where some monitoring has already occurred), provide:
 * - `observed_min`: Minimum spot observed so far (for floating calls / fixed puts)
 * - `observed_max`: Maximum spot observed so far (for floating puts / fixed calls)
 *
 * If not provided, the current spot is used as the starting extremum.
 */
export interface LookbackOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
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
   * Terminal underlying fixing observed at expiry, in the same quote units
   * as `strike`.
   *
   * Required when valuing after expiry so the realized payoff cannot move
   * with a later market spot snapshot. At expiry itself, the current market
   * spot is treated as the terminal fixing when this field is absent.
   */
  expiry_fixing?: number | null;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Lookback type (fixed or floating strike)
   */
  lookback_type: LookbackType;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Contractual monitoring of the path extremum.
   *
   * `continuous` (default) prices with the Goldman-Sosin-Gatto closed form.
   * `discrete` observes the extremum only on the strictly increasing
   * `observation_dates` (no later than expiry) and prices by Monte Carlo.
   */
  monitoring?: Monitoring;
  /**
   * Observed maximum underlying level since inception, in the same quote
   * units as `strike` (required for Floating Put / Fixed Call once seasoned).
   */
  observed_max?: number | null;
  /**
   * Observed minimum underlying level since inception, in the same quote
   * units as `strike` (required for Floating Call / Fixed Put once seasoned).
   */
  observed_min?: number | null;
  /**
   * Option type (call or put)
   */
  option_type: OptionType;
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
   * Strike price (None for floating strike lookbacks)
   */
  strike?: number | null;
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
 * Variance swap instrument.
 *
 * A variance swap is a forward contract on realized variance with payoff:
 * ```text
 * Payoff = Notional_variance × (σ²_realized - K²_variance)
 * ```
 *
 * # Notional Conventions
 *
 * Variance swaps use **variance notional** (in variance units), not vega notional.
 * The notional scales variance expressed in decimal-squared units.
 *
 * ## Variance Notional vs Vega Notional
 *
 * Traders often quote positions in **vega notional** (sensitivity to 1% vol change).
 * The conversion between notional types is:
 *
 * ```text
 * Notional_variance = Notional_vega / (2 × σ_strike × 0.01)
 * ```
 *
 * where `σ_strike` is the strike volatility (square root of strike variance).
 *
 * ### Example
 *
 * For a variance swap with strike vol of 20% (strike variance = 0.04):
 * - Vega notional of $100,000 → Variance notional = $100,000 / (2 × 0.20 × 0.01) = $25,000,000
 * - If realized variance is 0.05 (22.4% vol) vs strike 0.04:
 *   - Payoff = $25,000,000 × (0.05 - 0.04) = $250,000
 *
 * # Realized Variance Calculation
 *
 * Uses **log returns** (not simple returns) per market standard:
 * ```text
 * σ²_realized = (252/N) × Σ [ln(S_i / S_{i-1})]²
 * ```
 *
 * where 252 is the standard trading days per year for equity markets.
 *
 * # References
 *
 * - Demeterfi, K. et al. (1999). "More Than You Ever Wanted to Know About Volatility Swaps." `docs/REFERENCES.md#demeterfi-1999-volatility-swaps`
 * - Carr, P. & Madan, D. (1998). "Towards a Theory of Volatility Trading."
 */
export interface VarianceSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Series ID for close prices. Defaults to `spot_id` when absent.
   */
  close_series_id?: string | null;
  /**
   * Day count convention for time calculations
   */
  day_count: DayCount;
  /**
   * Discount curve identifier
   */
  discount_curve_id: Id;
  /**
   * Optional unitless continuous dividend-yield scalar id (decimal,
   * 0.02 = 2%). `None` means a zero dividend yield.
   */
  div_yield_id?: Id | null;
  /**
   * Series ID for high prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
   */
  high_series_id?: string | null;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Series ID for low prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
   */
  low_series_id?: string | null;
  /**
   * Contractual end of the observation period.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Variance notional (in variance units)
   */
  notional: Money;
  /**
   * Business-day convention applied to observation dates.
   */
  observation_business_day_convention?: BusinessDayConvention;
  /**
   * Exchange/fixing calendar used for every realized-variance observation.
   */
  observation_calendar_id: Id;
  /**
   * Preserve month-end rolls for month/year observation frequencies.
   */
  observation_end_of_month?: boolean;
  /**
   * Observation frequency
   */
  observation_frequency: Tenor;
  /**
   * Series ID for open prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
   */
  open_series_id?: string | null;
  /**
   * Contractual closing fixing immediately before the first Yang–Zhang target bar.
   * Resolved exactly in the same close series as the target bars.
   */
  previous_close_date?: DateWire | null;
  /**
   * Corporate-action policy applied to all historical price series.
   *
   * The selected policy is declarative: input series must already conform to
   * it. `Adjusted` is appropriate for single-stock variance where splits
   * must not create artificial returns; `Raw` is explicit for official index
   * levels or contracts whose calculation agent retains raw observations.
   */
  price_series_policy: EquityPriceSeriesPolicy;
  /**
   * Method for calculating realized variance (defaults to CloseToClose)
   */
  realized_var_method?: RealizedVarMethod;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Optional cash-settlement date. Defaults to the adjusted final observation date.
   */
  settlement_date?: DateWire | null;
  /**
   * Pay/receive variance
   */
  side: PayReceive;
  /**
   * Market-scalar id (`MarketContext::get_price`) of the underlying spot
   * level. It is also the default close-price series id.
   */
  spot_id: Id;
  /**
   * Start date of observation period
   */
  start_date: DateWire;
  /**
   * Strike variance (annualized)
   */
  strike_variance: number;
  /**
   * Trading days per year used to annualise daily realized variance.
   *
   * A contract term of the variance-swap confirmation: daily observations
   * are annualised by `trading_days_per_year / observation_frequency.count()`.
   * Must be finite and positive. Defaults to
   * [`finstack_quant_valuations_core::constants::TRADING_DAYS_PER_YEAR`] (252).
   */
  trading_days_per_year?: number;
  /**
   * Underlying symbol (equity/index). A label only; market data is read
   * through `spot_id`, `vol_surface_id` and `div_yield_id`.
   */
  underlying_ticker: string;
  /**
   * Volatility surface used to replicate the unobserved variance.
   */
  vol_surface_id: Id;
}
/**
 * Volatility Index Future instrument.
 *
 * Represents a futures contract on a volatility index such as VIX, VXN,
 * or VSTOXX. These contracts provide exposure to expected future volatility.
 * Position size, multiplier, entry price and lifecycle dates live in the
 * shared [`ListedFutureTerms`]; `terms.settlement_price` is the official
 * Special Opening Quotation (SOQ) in index points.
 */
export interface VolatilityIndexFuture {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Unique identifier.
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
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Standard listed position and lifecycle terms. `terms.multiplier` is the
   * settlement-currency value of one index point ($1,000 for CBOE VIX),
   * `terms.entry_price` is the trade price in index points and
   * `terms.settlement_date` is the SOQ date on which the final settlement
   * price is fixed.
   */
  terms: ListedFutureTerms;
  /**
   * Volatility index forward curve identifier.
   */
  vol_index_curve_id: Id;
}
/**
 * Exchange-listed option on a volatility-index futures contract.
 */
export interface VolatilityIndexFutureOption {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs: the flat option volatility in
   * `market_quotes.implied_volatility` (required while live) and optional
   * tree-step overrides.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Complete listed or bilateral option-on-future terms.
   */
  terms: FutureOptionTerms;
}
/**
 * FX Spot instrument (1 unit of `base` priced in `quote`).
 *
 * Represents the spot exchange rate between two currencies following
 * standard market quoting conventions (base/quote or CCY1/CCY2).
 *
 * # Quote Convention
 *
 * The rate is interpreted as: **1 unit of base = rate units of quote**
 *
 * For example, if `base = EUR`, `quote = USD`, and `quoted_spot = 1.10`:
 * - 1 EUR = 1.10 USD
 * - This is the "EUR/USD" rate
 *
 * # Settlement
 *
 * An explicit `settlement_date` is the actual value date, used as given.
 * Otherwise the settlement date is `as_of` plus `settlement_days` business
 * days on the joint base/quote calendar, and both the lag and both
 * calendars are required: there is no pair lag table, implicit `usny` or
 * weekends-only fallback (record CORE-CONVENTIONS-011 #5, #6).
 *
 * See module-level documentation for comprehensive FX quoting conventions.
 */
export interface FxSpot {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Optional base currency calendar for joint calendar settlement adjustment.
   *
   * Per market convention, FX settlement uses the joint calendar of both currencies.
   * A date is a good business day only if it's valid in both calendars.
   */
  base_calendar_id?: Id | null;
  /**
   * Base currency (the currency being priced)
   */
  base_currency: Currency;
  /**
   * Optional quote-currency discount curve for PV-ing the settlement
   * cashflow. When absent the settlement amount is reported undiscounted
   * (a 1–2 day effect for standard spot lags).
   */
  domestic_discount_curve_id?: Id | null;
  /**
   * Unique identifier for the FX pair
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
   * Notional amount in base currency.
   */
  notional: Money;
  /**
   * Optional quote currency calendar for joint calendar settlement adjustment.
   *
   * Per market convention, FX settlement uses the joint calendar of both currencies.
   * A date is a good business day only if it's valid in both calendars.
   */
  quote_calendar_id?: Id | null;
  /**
   * Quote currency (the currency used for pricing)
   */
  quote_currency: Currency;
  /**
   * Optional quoted FX spot rate (quote per base); `None` reads the FxMatrix.
   */
  quoted_spot?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Actual settlement (value) date, used as given; when set,
   * `settlement_days` is ignored.
   */
  settlement_date?: DateWire | null;
  /**
   * Contractual spot lag in business days on the joint calendar, required
   * when `settlement_date` is not provided.
   */
  settlement_days?: number | null;
}
/**
 * FX Swap instrument definition
 */
export interface FxSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Optional base currency calendar for spot/settlement adjustment metadata.
   */
  base_calendar_id?: Id | null;
  /**
   * Base currency (foreign)
   */
  base_currency: Currency;
  /**
   * Domestic discount curve id (quote currency)
   */
  domestic_discount_curve_id: Id;
  /**
   * Far leg settlement date (forward leg)
   */
  far_date: DateWire;
  /**
   * Optional far leg FX rate (quote per base). If absent, use the market
   * outright forward from the valuation date to far settlement.
   */
  far_rate?: number | null;
  /**
   * Foreign discount curve id (base currency)
   */
  foreign_discount_curve_id: Id;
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
   * Near leg settlement date (spot leg)
   */
  near_date: DateWire;
  /**
   * Optional near leg FX rate (quote per base). If absent, use the market
   * outright forward from the valuation date to near settlement.
   */
  near_rate?: number | null;
  /**
   * Notional amount in base currency (exchanged on near, reversed on far)
   */
  notional: Money;
  /**
   * Optional quote currency calendar for spot/settlement adjustment metadata.
   */
  quote_calendar_id?: Id | null;
  /**
   * Quote currency (domestic)
   */
  quote_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
}
/**
 * FX forward (outright forward) instrument.
 *
 * Represents a commitment to exchange one currency for another at a specified
 * future date at a predetermined rate. The position is long base currency
 * (foreign) and short quote currency (domestic).
 *
 * # Pricing
 *
 * Forward value is calculated using covered interest rate parity:
 * ```text
 * F_market = S × DF_foreign(T) / DF_domestic(T)
 * PV = notional × (F_market - F_contract) × DF_domestic(T)
 * ```
 * where:
 * - S = spot FX rate (from FxMatrix or quoted_spot)
 * - DF_foreign(T) = discount factor in base currency to maturity
 * - DF_domestic(T) = discount factor in quote currency to maturity
 * - F_contract = contract_rate (if provided, else F_market for at-market forward)
 */
export interface FxForward {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Optional base currency calendar for business day adjustment.
   */
  base_calendar_id?: Id | null;
  /**
   * Base currency (foreign currency, numerator of the pair).
   */
  base_currency: Currency;
  /**
   * Contract forward rate (quote per base). If None, valued at-market.
   */
  contract_rate?: number | null;
  /**
   * Domestic (quote currency) discount curve ID.
   */
  domestic_discount_curve_id: Id;
  /**
   * Foreign (base currency) discount curve ID.
   */
  foreign_discount_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Maturity/settlement date.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount in base currency.
   */
  notional: Money;
  /**
   * Optional quote currency calendar for business day adjustment.
   */
  quote_calendar_id?: Id | null;
  /**
   * Quote currency (domestic currency, denominator of the pair, PV currency).
   */
  quote_currency: Currency;
  /**
   * Optional spot rate override (quote per base). If None, source from FxMatrix.
   */
  quoted_spot?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Basis of the selected spot quote, held fixed across reprices.
   */
  spot_basis: FxSpotBasis;
}
/**
 * Non-Deliverable Forward (NDF) instrument.
 *
 * Represents a cash-settled forward contract on a restricted currency pair.
 * The position is long base currency (restricted) and short settlement currency.
 *
 * # Quote Convention
 *
 * NDFs support two quote conventions via the `quote_convention` field:
 *
 * - **BasePerSettlement** (default): Rate quoted as base per settlement (e.g., 7.25 CNY/USD)
 * - **SettlementPerBase**: Rate quoted as settlement per base (e.g., 0.138 USD/CNY)
 *
 * See [`NdfQuoteConvention`] for details on the settlement formulas.
 *
 * # Pricing
 *
 * ## Pre-Fixing (observed_fixing = None)
 * Forward rate uses the explicit override or covered interest rate parity
 * with both currency curves.
 *
 * ## Post-Fixing (observed_fixing = Some)
 * Uses the observed fixing rate for settlement calculation.
 *
 * The settlement formula depends on `quote_convention`:
 *
 * **BasePerSettlement:**
 * ```text
 * Settlement = Notional_base × (1/F_fixing - 1/F_contract)
 * PV = Settlement × DF_settlement(T)
 * ```
 *
 * **SettlementPerBase:**
 * ```text
 * Settlement = Notional_base × (F_fixing - F_contract)
 * PV = Settlement × DF_settlement(T)
 * ```
 */
export interface Ndf {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Optional base currency calendar.
   */
  base_calendar_id?: Id | null;
  /**
   * Base currency (restricted/non-deliverable currency, numerator).
   */
  base_currency: Currency;
  /**
   * Contract forward rate. Interpretation depends on `quote_convention`:
   * - BasePerSettlement: base per settlement (e.g., 7.25 CNY per USD)
   * - SettlementPerBase: settlement per base (e.g., 0.138 USD per CNY)
   *
   * `None` values the NDF at-market: the contract rate equals the market
   * forward, so the settlement amount and PV are zero.
   */
  contract_rate?: number | null;
  /**
   * Settlement currency discount curve ID.
   */
  domestic_discount_curve_id: Id;
  /**
   * Fixing date (rate observation date, typically T-2 before maturity).
   */
  fixing_date: DateWire;
  /**
   * Official fixing source/benchmark enum for type-safe specification.
   *
   * Use this field for validated fixing sources.
   * See [`NdfFixingSource`] for supported benchmarks and their typical currencies.
   */
  fixing_source?: NdfFixingSource | null;
  /**
   * Optional foreign (base) currency discount curve ID.
   * Required for pre-fixing forward estimation unless `quoted_forward`
   * is supplied.
   */
  foreign_discount_curve_id?: Id | null;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Maturity/settlement date.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount in base currency.
   */
  notional: Money;
  /**
   * Observed fixing rate. Interpretation depends on `quote_convention`.
   * If Some, NDF is post-fixing.
   */
  observed_fixing?: number | null;
  /**
   * Quote convention for contract_rate and observed_fixing.
   */
  quote_convention: NdfQuoteConvention;
  /**
   * Explicit pre-fixing forward rate in `quote_convention` units.
   *
   * Use this for NDF market quotes or basis-adjusted forwards when a base
   * currency discount curve is unavailable.
   */
  quoted_forward?: number | null;
  /**
   * Optional spot rate override for forward rate calculation.
   * Interpretation depends on `quote_convention`.
   */
  quoted_spot?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Optional settlement currency calendar.
   */
  settlement_calendar_id?: Id | null;
  /**
   * Settlement currency (freely convertible, typically USD, denominator and PV currency).
   */
  settlement_currency: Currency;
}
/**
 * European FX option with an explicit cash or physical settlement profile.
 */
export interface FxOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Base currency (foreign currency)
   */
  base_currency: Currency;
  /**
   * Day count convention
   */
  day_count?: DayCount;
  /**
   * Booked payoff and settlement profile.
   */
  delivery: FxOptionDelivery;
  /**
   * Pair/venue delta convention and premium currency.
   */
  delta_convention: FxDeltaConvention;
  /**
   * Domestic currency discount curve ID
   */
  domestic_discount_curve_id: Id;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Foreign currency discount curve ID
   */
  foreign_discount_curve_id: Id;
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
   * Notional amount in base currency
   */
  notional: Money;
  /**
   * Option type (call or put on base currency)
   */
  option_type: OptionType;
  /**
   * Quote currency (domestic currency)
   */
  quote_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Selected spot quote's fixed value-date basis.
   */
  spot_basis: FxSpotBasis;
  /**
   * Strike exchange rate (quote per base).
   *
   * **Note on ATM convention**: Professional FX markets define ATM as the
   * Delta-Neutral Straddle (DNS) strike, not the forward rate. See module
   * documentation for details. If constructing an "ATM" option, compute
   * the forward rate or DNS strike externally.
   */
  strike: number;
  /**
   * FX volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * Explicit venue and premium-currency convention for FX delta reporting.
 */
export interface FxDeltaConvention {
  /**
   * Delta convention quoted by the venue.
   */
  kind: FxDeltaConventionKind;
  /**
   * Currency in which the option premium is paid.
   */
  premium_currency: Currency;
  /**
   * Non-empty market venue or quoting-source identifier.
   */
  venue: string;
}
/**
 * FX digital (binary) option instrument.
 *
 * Pays a fixed cash amount if the option expires in-the-money.
 * Two payout types:
 * - Cash-or-nothing: pays a fixed amount in the payout currency
 * - Asset-or-nothing: pays the spot rate (one unit of foreign currency)
 *
 * # Pricing
 *
 * Uses Garman-Kohlhagen adapted formulas:
 *
 * **Cash-or-nothing call**: `PV = e^{-r_d T} × N(d2) × payout_amount`
 * **Cash-or-nothing put**: `PV = e^{-r_d T} × N(-d2) × payout_amount`
 * **Asset-or-nothing call**: `PV = S × e^{-r_f T} × N(d1) × notional`
 * **Asset-or-nothing put**: `PV = S × e^{-r_f T} × N(-d1) × notional`
 *
 * # References
 *
 * - Reiner, E., & Rubinstein, M. (1991). "Unscrambling the Binary Code."
 *   *Risk Magazine*, 4(9), 75-83. `docs/REFERENCES.md#reiner-rubinstein-1991`
 * - Wystup, U. (2006). *FX Options and Structured Products*. Wiley. `docs/REFERENCES.md#wystup-fx-options`
 */
export interface FxDigitalOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Base currency (foreign currency)
   */
  base_currency: Currency;
  /**
   * Day count convention (defaults to ACT/365F).
   */
  day_count?: DayCount;
  /**
   * Domestic currency discount curve ID
   */
  domestic_discount_curve_id: Id;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Foreign currency discount curve ID
   */
  foreign_discount_curve_id: Id;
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
   * Notional amount in base currency
   */
  notional: Money;
  /**
   * Option type (call or put on base currency)
   */
  option_type: OptionType;
  /**
   * Fixed payout amount (used for cash-or-nothing; for asset-or-nothing this
   * is the notional of foreign currency delivered)
   */
  payout_amount: Money;
  /**
   * Payout type (cash-or-nothing or asset-or-nothing)
   */
  payout_type: DigitalPayoutType;
  /**
   * Quote currency (domestic currency)
   */
  quote_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Strike exchange rate (quote per base)
   */
  strike: number;
  /**
   * FX volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * FX touch option (American binary option).
 *
 * Touch options pay a fixed amount if the spot rate touches a barrier
 * level at any time before expiry:
 * - One-touch: pays if barrier is touched
 * - No-touch: pays if barrier is NOT touched
 *
 * # Pricing
 *
 * Uses closed-form pricing for continuous monitoring (Rubinstein & Reiner 1991):
 *
 * **Down-and-in one-touch (S > H, pay at expiry)**:
 * ```text
 * P = e^{-r_d T} × [(S/H)^{-(μ+λ)} × N(η·z) + (S/H)^{-(μ-λ)} × N(η·z')]
 * ```
 *
 * where:
 * - μ = (r_d - r_f - σ²/2) / σ²
 * - λ = sqrt(μ² + 2r_d/σ²)
 * - z = ln(H/S)/(σ√T) + λσ√T
 * - z' = ln(H/S)/(σ√T) - λσ√T
 * - η = +1 for down barrier, -1 for up barrier
 *
 * **No-touch**: P_no_touch = e^{-r_d T} × payout - P_one_touch
 *
 * # References
 *
 * - Rubinstein, M., & Reiner, E. (1991). "Unscrambling the Binary Code."
 *   *Risk Magazine*, 4(9), 75-83. `docs/REFERENCES.md#reiner-rubinstein-1991`
 * - Wystup, U. (2006). *FX Options and Structured Products*. Wiley. `docs/REFERENCES.md#wystup-fx-options`
 */
export interface FxTouchOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Barrier level (exchange rate that triggers the touch)
   */
  barrier: number;
  /**
   * Barrier direction (up or down)
   */
  barrier_direction: BarrierDirection;
  /**
   * Base currency (foreign currency)
   */
  base_currency: Currency;
  /**
   * Day count convention (defaults to ACT/365F).
   */
  day_count?: DayCount;
  /**
   * Domestic currency discount curve ID
   */
  domestic_discount_curve_id: Id;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Foreign currency discount curve ID
   */
  foreign_discount_curve_id: Id;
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
   * First date on which barrier monitoring is active. When set, a live
   * valuation after this date requires `observed_barrier_breached`.
   */
  monitoring_start_date?: DateWire | null;
  /**
   * Observed barrier event state for expired valuations.
   *
   * `Some(true)` means the barrier was touched during the option life,
   * `Some(false)` means it was observed not to have touched, and `None`
   * means the historical touch state is unavailable.
   *
   * This is only required once the option has expired. Without it, a
   * touched-and-reverted path cannot be distinguished from an untouched path
   * using the terminal spot alone.
   */
  observed_barrier_breached?: boolean | null;
  /**
   * Fixed payout amount
   */
  payout_amount: Money;
  /**
   * Payout timing (at hit or at expiry)
   */
  payout_timing: PayoutTiming;
  /**
   * Quote currency (domestic currency)
   */
  quote_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Touch type (one-touch or no-touch)
   */
  touch_type: TouchType;
  /**
   * FX volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * FX barrier option instrument.
 */
export interface FxBarrierOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Barrier level (exchange rate that triggers knock-in/out, dimensionless)
   */
  barrier: number;
  /**
   * Barrier type (up/down, in/out)
   */
  barrier_type: BarrierType;
  /**
   * Base currency (the currency being priced, formerly foreign_currency)
   */
  base_currency: Currency;
  /**
   * Day count convention (defaults to ACT/365F, consistent with FxOption)
   */
  day_count?: DayCount;
  /**
   * Domestic discount curve ID
   */
  domestic_discount_curve_id: Id;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Foreign discount curve ID
   */
  foreign_discount_curve_id: Id;
  /**
   * Optional FX spot scalar identifier.
   *
   * If omitted, pricing falls back to `FxMatrix(base_currency, quote_currency)`.
   */
  fx_spot_id?: Id | null;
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
   * Contractual barrier-monitoring convention.
   *
   * Continuous monitoring uses the analytical Reiner-Rubinstein pricer by
   * default. Discrete monitoring requires explicit observation dates and
   * uses Monte Carlo without interpolating barrier hits between those dates.
   */
  monitoring?: Monitoring;
  /**
   * First date on which barrier monitoring is active. When set, a live
   * valuation after this date requires `observed_barrier_breached`.
   */
  monitoring_start_date?: DateWire | null;
  /**
   * Notional amount in foreign currency
   */
  notional: Money;
  /**
   * Processed barrier-monitoring state through the valuation date.
   *
   * `Some(true)` records a breach whose at-hit rebate has already settled,
   * including a hit processed on the valuation date. That rebate is not a
   * remaining claim at expiry. An at-expiry rebate remains due on expiry.
   * `Some(false)` records no breach in the processed monitoring history.
   * Historical monitoring must be supplied explicitly for seasoned and
   * expired contracts. Same-day unpaid at-hit claims require a separate
   * cash receivable; this boolean does not represent pending settlement.
   */
  observed_barrier_breached?: boolean | null;
  /**
   * Option type (call or put on foreign currency)
   */
  option_type: OptionType;
  /**
   * Quote currency (the pricing/settlement currency, formerly domestic_currency)
   */
  quote_currency: Currency;
  /**
   * Total contractual trade rebate, paid in the quote (settlement)
   * currency and independent of notional. Knock-outs pay on a hit according
   * to `rebate_timing`; knock-ins pay at expiry only if no hit occurred.
   */
  rebate?: Money | null;
  /**
   * Payment timing of the rebate. Required exactly when `rebate` is set.
   *
   * For a knock-out, `at_hit` pays the rebate at the first qualifying hit
   * and `at_expiry` defers it to expiry. A knock-in (no-hit) rebate is
   * only determined at expiry, so it must be `at_expiry`; `at_hit` is
   * rejected. The analytical pricer values at-hit knock-out rebates via
   * the discounted first-passage closed form; Monte Carlo applies at-hit
   * timing via `with_rebate_at_hit`.
   */
  rebate_timing?: PayoutTiming | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Strike exchange rate (quote per base, dimensionless)
   */
  strike: number;
  /**
   * FX volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * FX variance swap instrument.
 *
 * Payoff: Notional * (Realized Variance - Strike Variance).
 *
 * Before the final observation, close-to-close pricing projects Gaussian
 * independent log-return increments using deterministic domestic/foreign
 * rates and smile-replicated cumulative quadratic variation. It includes
 * each return's conditional-mean square and applies the contractual
 * annualization factor divided by the full scheduled return count. This
 * projection is exact for deterministic instantaneous variance in the
 * limit of exact smile integration; it does not model general stochastic
 * volatility/rate joint dynamics. OHLC estimators support fully observed
 * settlement only, because their future path statistics need a separate
 * estimator-specific forecast model.
 */
export interface FxVarianceSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Base-currency calendar used in the joint observation calendar.
   */
  base_calendar_id: Id;
  /**
   * Base currency (foreign)
   */
  base_currency: Currency;
  /**
   * Series ID for close prices. Defaults to `spot_id` (or currency-pair string) when absent.
   */
  close_series_id?: string | null;
  /**
   * Day count convention for time calculations (defaults to ACT/365F).
   */
  day_count?: DayCount;
  /**
   * Domestic currency discount curve ID
   */
  domestic_discount_curve_id: Id;
  /**
   * Foreign currency discount curve ID
   */
  foreign_discount_curve_id: Id;
  /**
   * Series ID for high prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
   * Defaults to `spot_id` (or currency-pair string) when absent.
   */
  high_series_id?: string | null;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Series ID for low prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
   * Defaults to `spot_id` (or currency-pair string) when absent.
   */
  low_series_id?: string | null;
  /**
   * Contractual end of the observation period.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Variance notional (in quote currency units)
   */
  notional: Money;
  /**
   * Business-day convention applied to observation dates.
   */
  observation_business_day_convention?: BusinessDayConvention;
  /**
   * Preserve month-end rolls for month/year observation frequencies.
   */
  observation_end_of_month?: boolean;
  /**
   * Observation frequency
   */
  observation_frequency: Tenor;
  /**
   * Series ID for open prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
   * Defaults to `spot_id` (or currency-pair string) when absent.
   */
  open_series_id?: string | null;
  /**
   * Contractual closing fixing immediately before the first Yang–Zhang target bar.
   * Resolved exactly in the same close series as the target bars.
   */
  previous_close_date?: DateWire | null;
  /**
   * Quote-currency calendar used in the joint observation calendar.
   */
  quote_calendar_id: Id;
  /**
   * Quote currency (domestic)
   */
  quote_currency: Currency;
  /**
   * Method for calculating realized variance (defaults to CloseToClose)
   */
  realized_var_method?: RealizedVarMethod;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Optional cash-settlement date. Defaults to the adjusted final observation date.
   */
  settlement_date?: DateWire | null;
  /**
   * Pay/receive variance
   */
  side: PayReceive;
  /**
   * Optional spot identifier used to look up historical series.
   */
  spot_id?: Id | null;
  /**
   * Start date of observation period
   */
  start_date: DateWire;
  /**
   * Strike variance (annualized)
   */
  strike_variance: number;
  /**
   * Trading days per year used to annualise daily realized variance.
   *
   * A contract term of the variance-swap confirmation: daily observations
   * are annualised by `trading_days_per_year / observation_frequency.count()`.
   * Must be finite and positive. Defaults to
   * [`finstack_quant_valuations_core::constants::TRADING_DAYS_PER_YEAR`] (252).
   */
  trading_days_per_year?: number;
  /**
   * FX volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * Quanto option instrument.
 *
 * Quanto options have payoffs that depend on an underlying asset in one currency
 * but are settled in another currency, creating FX exposure.
 */
export interface QuantoOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Base currency (equity denomination)
   */
  base_currency: Currency;
  /**
   * Correlation between equity price and FX rate
   */
  correlation: number;
  /**
   * Day count convention (defaults to ACT/365F).
   */
  day_count?: DayCount;
  /**
   * Optional dividend-yield scalar ID
   */
  div_yield_id?: Id | null;
  /**
   * Discount curve ID (domestic currency)
   */
  domestic_discount_curve_id: Id;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Discount curve ID (foreign currency)
   */
  foreign_discount_curve_id: Id;
  /**
   * Optional FX rate identifier.
   *
   * The referenced scalar must be quoted as **quote currency per unit of
   * base currency** (e.g. for base JPY / quote USD, USD-per-JPY ≈ 0.0071,
   * conventionally named `JPYUSD`). The pricer compounds it with
   * `exp((r_quote − r_base)·t)` to obtain the ATM forward for the FX vol
   * lookup, so an inverted quote (JPY-per-USD) silently mislocates the
   * smile. `validate()` rejects ids whose embedded pair name contradicts
   * this direction.
   */
  fx_spot_id?: Id | null;
  /**
   * Optional FX volatility surface ID.
   *
   * Must be calibrated in the same **quote-per-base** direction as
   * `fx_spot_id` so absolute-strike lookups at the CIRP forward land on
   * the correct smile. `validate()` rejects ids whose embedded pair name
   * contradicts this direction.
   */
  fx_vol_surface_id?: Id | null;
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
   * Strike-equivalent domestic reference notional.
   *
   * When `quantity` and `payoff_fx_rate` are supplied, this must
   * equal `quantity * payoff_fx_rate * strike`.
   */
  notional: Money;
  /**
   * Option type (call or put)
   */
  option_type: OptionType;
  /**
   * Fixed payoff FX conversion rate from base-currency payoff into quote currency.
   *
   * Example: for a JPY-underlying option settled in USD at a fixed 140 JPY/USD
   * conversion, `payoff_fx_rate` is `1.0 / 140.0` USD per JPY.
   */
  payoff_fx_rate?: number | null;
  /**
   * Number of underlying units covered by the option payoff.
   *
   * Quanto pricing is performed per unit of the underlying in the base currency.
   * This quantity converts the per-unit price into contract-level exposure.
   */
  quantity?: number | null;
  /**
   * Quote currency (payment/settlement currency)
   */
  quote_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Equity spot price identifier
   */
  spot_id: Id;
  /**
   * Per-unit strike of the equity underlying, in `base_currency` price units.
   */
  strike: number;
  /**
   * Underlying equity ticker symbol
   */
  underlying_ticker: string;
  /**
   * Equity volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * Option on spot commodity. Options on a specified futures contract use
 * [`crate::commodity::commodity_future_option::CommodityFutureOption`], including futures delivery.
 *
 * # Pricing
 *
 * - **European options**: Black-76 model using the forward price from the `PriceCurve`
 * - **American options**: Binomial tree (Leisen-Reimer) with cost-of-carry derived from
 *   the forward/spot relationship
 *
 * Analytical delta measures currency per unit change in the resolved forward,
 * holding discount factors and volatility fixed. The live Black-76 Greek
 * bundle is unavailable at zero volatility or zero time to expiry. The price
 * still reflects discounted intrinsic value. After an exercise or fixing is
 * observed, exposure follows the resulting cash or physical settlement.
 *
 * # American Option Assumptions
 *
 * For American exercise, the model requires a spot price to build the binomial tree.
 * `spot_id` must identify an observed spot for early exercise and Monte Carlo.
 * A numeric scalar is in the underlying currency; a Money scalar must carry
 * that same currency.
 * The commodity forward is never substituted for the spot underlying.
 * The convenience yield (cost-of-carry) is implied from the forward/spot ratio:
 * `q = r - ln(F/S)/T`
 *
 * Bermudan exercise uses the configured exercise schedule and a binomial
 * tree. The schedule must contain at least one strictly future date when the
 * option is priced before expiry.
 *
 * # Forward Price Retrieval
 *
 * Forward prices are retrieved from a `PriceCurve` (not a `ForwardCurve`).
 * The curve must be added via `MarketContext::insert_price_curve()`.
 * If `quoted_forward` is provided, it overrides the curve lookup.
 */
export interface CommoditySpotOption {
  /**
   * Attributes for tagging and selection.
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Commodity type (e.g., "Energy", "Metal", "Agricultural")
   */
  commodity_type: string;
  /**
   * Base currency for pricing
   */
  currency: Currency;
  /**
   * Day count convention for time to expiry.
   */
  day_count?: DayCount;
  /**
   * Discount curve ID for present value.
   */
  discount_curve_id: Id;
  /**
   * Recorded exercise or expiry; required after expiry while settlement remains unpaid.
   */
  exercise?: CommoditySpotOptionExercise | null;
  /**
   * Optional Bermudan exercise schedule.
   *
   * Required when `exercise_style == ExerciseStyle::Bermudan`.
   */
  exercise_dates?: DateWire[] | null;
  /**
   * Exercise style (European or American).
   */
  exercise_style?: ExerciseStyle;
  /**
   * Option expiry date.
   */
  expiry: DateWire;
  /**
   * Forward/futures curve ID for price interpolation.
   */
  forward_curve_id: Id;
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
   * Contract multiplier (typically 1.0 for OTC options).
   */
  multiplier: PositiveF64Wire;
  /**
   * Option type (call or put).
   */
  option_type: OptionType;
  /**
   * Contract quantity in units.
   */
  quantity: PositiveF64Wire;
  /**
   * Optional quoted forward price (overrides curve lookup).
   */
  quoted_forward?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement type (physical or cash).
   *
   * Cash fixes the payoff on exercise; physical retains the marked delivery
   * claim until its recorded settlement date.
   */
  settlement: SettlementType;
  /**
   * Optional spot price ID (for spot-based pricing and American options).
   * Numeric prices use the underlying currency; Money prices must match it.
   */
  spot_id?: Id | null;
  /**
   * Strike price per unit.
   */
  strike: PositiveF64Wire;
  /**
   * Commodity symbol label (e.g., "CL", "GC", "NG"); never a market-data key.
   */
  underlying_ticker: string;
  /**
   * Unit of measurement (e.g., "BBL", "OZ", "MT", "MMBTU")
   */
  unit: string;
  /**
   * Volatility surface ID for implied vol.
   */
  vol_surface_id: Id;
}
/**
 * Recorded exercise or expiry of a spot commodity option.
 */
export interface CommoditySpotOptionExercise {
  /**
   * Exercise date, or expiry observation date for an unexercised option.
   */
  date: DateWire;
  /**
   * True for exercise/assignment; false records expiration without exercise.
   */
  exercised: boolean;
  /**
   * Actual cash-payment or physical-delivery date, on or after exercise.
   */
  settlement_date: DateWire;
  /**
   * Positive observed commodity spot price in strike units.
   */
  spot: number;
}
/**
 * Commodity Asian option: option on the arithmetic or geometric average of
 * commodity prices.
 *
 * This is the dominant option type in commodity markets. The average is
 * typically computed over commodity forward/futures prices for specific
 * delivery periods.
 *
 * # Pricing Models
 *
 * | Averaging | Model | Accuracy |
 * |-----------|-------|----------|
 * | Geometric | Kemna-Vorst (1990) with forwards | Exact closed-form |
 * | Arithmetic | Turnbull-Wakeman (1991) with forwards | ~1% vs Monte Carlo |
 *
 * # Forward-Based Averaging
 *
 * For each future fixing date `t_i`, the forward price `F(t_i)` is read from
 * the price curve. The average forward is:
 * ```text
 * F_avg = (Σ_realized + Σ F(t_i)) / n
 * ```
 * where the sum includes both realized fixings and projected forwards.
 */
export interface CommodityAsianOption {
  /**
   * Attributes for scenario selection and grouping.
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Averaging method (arithmetic or geometric).
   */
  averaging_method: AveragingMethod;
  /**
   * Commodity type (e.g., "Energy", "Metal", "Agricultural")
   */
  commodity_type: string;
  /**
   * Base currency for pricing
   */
  currency: Currency;
  /**
   * Day count convention.
   */
  day_count?: DayCount;
  /**
   * Discount curve ID for present value calculations.
   */
  discount_curve_id: Id;
  /**
   * Option expiry/settlement date for the payoff.
   */
  expiry: DateWire;
  /**
   * Dates on which the commodity price is observed for averaging.
   *
   * **Note**: These dates should be pre-adjusted for business day conventions.
   */
  fixing_dates: DateWire[];
  /**
   * Forward/futures price curve ID.
   */
  forward_curve_id: Id;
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
   * Option type (call or put).
   */
  option_type: OptionType;
  /**
   * Already observed fixings for seasoned options (ex-date, price pairs).
   */
  past_fixings?: [DateWire, number][];
  /**
   * Contract quantity in commodity units.
   */
  quantity: PositiveF64Wire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Strike price per unit.
   */
  strike: PositiveF64Wire;
  /**
   * Commodity symbol label (e.g., "CL", "GC", "NG"); never a market-data key.
   */
  underlying_ticker: string;
  /**
   * Unit of measurement (e.g., "BBL", "OZ", "MT", "MMBTU")
   */
  unit: string;
  /**
   * Volatility surface ID for implied vol.
   */
  vol_surface_id: Id;
}
/**
 * Commodity forward or futures contract.
 *
 * Represents a commitment to buy or sell a commodity at a specified future
 * date at a predetermined price. Can be physically settled (delivery) or
 * cash settled (price difference).
 *
 * # Pricing
 *
 * Forward value is calculated as:
 * ```text
 * NPV = sign(position) × (F - K) × Q × M × DF(T)
 * ```
 * where:
 * - sign = +1.0 for Long, -1.0 for Short
 * - F = Forward price from price curve (or quoted_forward if provided)
 * - K = Contract price (entry price). If None, treated as at-market (K = F)
 * - Q = Quantity
 * - M = Contract multiplier
 * - DF(T_pay) = Discount factor to the payment date (see below)
 *
 * # Settlement
 *
 * The forward fixes on `maturity` (the last pricing date) and pays
 * [`CommodityForward::payment_date`]: `maturity` plus the effective settlement
 * lag in business days on the effective settlement calendar, adjusted by the
 * effective business-day convention (for example T+2 on the CME calendar for
 * WTI). The value is zero once the payment date is before `as_of`.
 *
 * # At-Market vs Off-Market
 *
 * - **At-market**: `contract_price = None` → NPV ≈ 0 (like entering a new futures position)
 * - **Off-market**: `contract_price = Some(K)` → NPV reflects mark-to-market vs K
 */
export interface CommodityForward {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Commodity type (e.g., "Energy", "Metal", "Agricultural")
   */
  commodity_type: string;
  /**
   * Optional contract month (e.g., "2025M03" for March 2025).
   */
  contract_month?: string | null;
  /**
   * Contract price (entry/trade price K).
   *
   * If `None`, the forward is treated as **at-market** (K = F), meaning
   * NPV ≈ 0 at inception (like a newly opened futures position).
   *
   * If `Some(K)`, the forward is **off-market** and NPV reflects the
   * mark-to-market difference: sign × (F - K) × Q × M × DF.
   */
  contract_price?: number | null;
  /**
   * Optional market convention for this commodity.
   *
   * When set, provides default settlement days and calendar if not
   * explicitly specified. See `CommodityConvention` for available options.
   */
  convention?: CommodityConvention | null;
  /**
   * Base currency for pricing
   */
  currency: Currency;
  /**
   * Discount curve ID.
   */
  discount_curve_id: Id;
  /**
   * Optional exchange identifier (e.g., "NYMEX", "ICE").
   */
  exchange?: string | null;
  /**
   * Forward/futures price curve ID for price interpolation.
   *
   * Should reference a `PriceCurve` in the `MarketContext`.
   */
  forward_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Settlement/delivery date.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Contract multiplier (typically 1.0 for OTC forwards, defaults to 1.0).
   */
  multiplier?: PositiveF64Wire;
  /**
   * Position direction (long or short).
   *
   * - Long: buyer of the commodity at settlement
   * - Short: seller of the commodity at settlement
   */
  position?: Position;
  /**
   * Contract quantity in units.
   */
  quantity: PositiveF64Wire;
  /**
   * Optional quoted forward price (overrides curve lookup for F).
   *
   * This is a market price override, not the contract entry price.
   * Use `contract_price` for the trade entry price K.
   */
  quoted_forward?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement type (physical or cash).
   *
   * Defaults to cash settlement when omitted in serialized payloads.
   */
  settlement?: SettlementType;
  /**
   * Business day convention for settlement date adjustment.
   *
   * Defaults to `Following` for energy commodities, `ModifiedFollowing`
   * for precious metals.
   */
  settlement_business_day_convention?: BusinessDayConvention | null;
  /**
   * The contract's settlement calendar ID.
   *
   * Required whenever the settlement (payment) date is calculated: no
   * calendar is inferred from `convention` or defaulted to weekends only.
   * `nerc` is a power-market label calendar, not a settlement calendar,
   * and is rejected.
   */
  settlement_calendar_id?: Id | null;
  /**
   * Settlement lag in business days (T+N).
   *
   * Defaults to 2 for most commodity markets (T+2). If `convention` is set,
   * uses the convention's default unless explicitly overridden here.
   *
   * # Market Standards
   *
   * | Market | Settlement |
   * |--------|------------|
   * | Energy (WTI, Brent, NG) | T+2 |
   * | Precious metals | T+2 |
   * | Base metals (LME) | T+2 |
   * | Power | T+1 |
   */
  settlement_days?: number | null;
  /**
   * Optional observed spot identifier. At maturity the scalar is the delivery
   * observation. After maturity use the exact delivery observation in the
   * corresponding `FIXING:{spot_id}` series. Before maturity an explicitly
   * identified spot can supply the cost-of-carry input if the forward curve is absent.
   */
  spot_id?: Id | null;
  /**
   * Commodity symbol label (e.g., "CL", "GC", "NG"); never a market-data key.
   */
  underlying_ticker: string;
  /**
   * Unit of measurement (e.g., "BBL", "OZ", "MT", "MMBTU")
   */
  unit: string;
}
/**
 * Commodity swap (fixed-for-floating commodity price exchange).
 *
 * One party pays a fixed price per unit, the other pays a floating price
 * determined by an index or average of spot prices over the period.
 *
 * # Pricing
 *
 * Fixed leg: ∑ Q × P_fixed × DF(t_i)
 * Floating leg: ∑ Q × E[P_float(t_i)] × DF(t_i)
 *
 * For a payer of fixed:
 * NPV = Floating leg PV - Fixed leg PV
 */
export interface CommoditySwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Business day convention for payment-schedule date adjustments.
   *
   * Only applied when `calendar_id` is set and resolves to a registered
   * holiday calendar; without a calendar the schedule dates are left
   * unadjusted.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional calendar ID for date adjustments.
   */
  calendar_id?: Id | null;
  /**
   * Commodity type (e.g., "Energy", "Metal", "Agricultural")
   */
  commodity_type: string;
  /**
   * Base currency for pricing
   */
  currency: Currency;
  /**
   * Discount curve ID.
   */
  discount_curve_id: Id;
  /**
   * Fixed price per commodity unit, in the notional currency (finite).
   */
  fixed_price: number;
  /**
   * Commodity forward `PriceCurve` that projects the floating-leg price observations.
   */
  forward_curve_id: Id;
  /**
   * Payment frequency as a Tenor.
   */
  frequency: Tenor;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Optional index lag in **calendar days**: the floating-leg averaging
   * window is shifted back by exactly this many calendar days (no
   * business-day adjustment of the shifted window endpoints).
   */
  index_lag_days?: number | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * End date of the swap.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Realized floating-index fixings as `(date, price)` pairs.
   *
   * Floating-leg observations with date strictly before the valuation date
   * read from this store; a missing past fixing is an error — no silent
   * substitution of today's spot . Observations on or
   * after the valuation date project from the price curve.
   */
  past_fixings?: [DateWire, number][];
  /**
   * Notional quantity per period.
   */
  quantity: PositiveF64Wire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Direction of the swap: Pay means paying the fixed price leg,
   * Receive means receiving the fixed price leg.
   */
  side?: PayReceive;
  /**
   * Start date of the swap.
   */
  start_date: DateWire;
  /**
   * Commodity symbol label (e.g., "CL", "GC", "NG"); never a market-data key.
   */
  underlying_ticker: string;
  /**
   * Unit of measurement (e.g., "BBL", "OZ", "MT", "MMBTU")
   */
  unit: string;
}
/**
 * Commodity swaption (option on a fixed-for-floating commodity swap).
 *
 * The holder has the right to enter a commodity swap at expiry, paying
 * (or receiving) a fixed price in exchange for floating commodity prices.
 *
 * # Pricing
 *
 * Black-76 model on the forward swap rate:
 * - Forward swap rate is the weighted average of forward commodity prices
 *   over the swap period
 * - Annuity factor captures the present value of a unit payment stream
 *
 * Analytical delta measures currency per unit change in the annuity-weighted
 * forward price, holding rates and volatility fixed. The live Black-76 Greek
 * bundle is unavailable at zero volatility or zero time to expiry. The price
 * still reflects the intrinsic payoff scaled by the swap annuity.
 */
export interface CommoditySwaption {
  /**
   * Attributes for scenario selection and tagging.
   */
  attributes?: Attributes;
  /**
   * Business day convention for date adjustments.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional calendar ID for date adjustments.
   */
  calendar_id?: Id | null;
  /**
   * Commodity type (e.g., "Energy", "Metal", "Agricultural")
   */
  commodity_type: string;
  /**
   * Base currency for pricing
   */
  currency: Currency;
  /**
   * Day count convention for time to expiry.
   */
  day_count?: DayCount;
  /**
   * Discount curve ID for present value.
   */
  discount_curve_id: Id;
  /**
   * Option expiry date.
   */
  expiry: DateWire;
  /**
   * Fixed price (strike) of the underlying swap.
   */
  fixed_price: PositiveF64Wire;
  /**
   * Forward/futures curve ID for commodity price interpolation.
   */
  forward_curve_id: Id;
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
   * Option type (call = right to enter pay-fixed swap, put = right to enter receive-fixed swap).
   */
  option_type: OptionType;
  /**
   * Notional quantity per period.
   */
  quantity: PositiveF64Wire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Underlying swap payment frequency.
   */
  swap_frequency: Tenor;
  /**
   * Underlying swap end date.
   */
  underlying_maturity: DateWire;
  /**
   * Underlying swap start date.
   */
  underlying_start_date: DateWire;
  /**
   * Commodity symbol label (e.g., "CL", "GC", "NG"); never a market-data key.
   */
  underlying_ticker: string;
  /**
   * Unit of measurement (e.g., "BBL", "OZ", "MT", "MMBTU")
   */
  unit: string;
  /**
   * Volatility surface ID for implied vol.
   */
  vol_surface_id: Id;
}
/**
 * Commodity spread option: option on the price difference between two commodities.
 *
 * Pays max(S1 - S2 - K, 0) for calls, max(K - (S1 - S2), 0) for puts.
 *
 * # Kirk's Approximation
 *
 * The spread option is priced using Kirk's approximation, which maps the
 * two-asset problem into a single-asset Black-76 framework:
 *
 * 1. Forward prices F1, F2 from respective price curves
 * 2. Adjusted strike: K_adj = F2 + K
 * 3. Kirk's volatility:
 *    sigma_kirk = sqrt(sigma1^2 - 2*rho*sigma1*sigma2*F2/(F2+K) + (sigma2*F2/(F2+K))^2)
 * 4. Price via Black-76 on F1 vs K_adj with sigma_kirk
 *
 * For puts, put-call parity is used: P = C - DF * (F1 - F2 - K)
 *
 * # Correlation
 *
 * The `correlation` parameter captures the co-movement between the two
 * commodity prices. Higher correlation reduces the effective spread volatility
 * and hence the option price. The correlation must be in [-1, 1].
 */
export interface CommoditySpreadOption {
  /**
   * Attributes for scenario selection and tagging.
   */
  attributes?: Attributes;
  /**
   * Correlation between the two commodity prices, in [-1, 1].
   */
  correlation: CorrelationWire;
  /**
   * Settlement currency.
   */
  currency: Currency;
  /**
   * Day count convention for time to expiry.
   */
  day_count?: DayCount;
  /**
   * Discount curve ID for present value.
   */
  discount_curve_id: Id;
  /**
   * Option expiry date.
   */
  expiry: DateWire;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Forward/price curve ID for leg 1 (the "long" commodity).
   */
  leg1_forward_curve_id: Id;
  /**
   * Volatility surface ID for leg 1.
   */
  leg1_vol_surface_id: Id;
  /**
   * Forward/price curve ID for leg 2 (the "short" commodity).
   */
  leg2_forward_curve_id: Id;
  /**
   * Volatility surface ID for leg 2.
   */
  leg2_vol_surface_id: Id;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Option type (call or put on the spread S1 - S2).
   */
  option_type: OptionType;
  /**
   * Notional quantity (number of units).
   */
  quantity: PositiveF64Wire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Spread strike price K in the payoff max(S1 - S2 - K, 0).
   */
  strike: number;
}
/**
 * Exchange-listed future whose settlement is one price or an average of prices.
 *
 * This covers linear commodity and price-index futures, including monthly
 * average-settled contracts such as iron ore, energy, and freight futures.
 */
export interface CommodityFuture {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Final-settlement price fixing rule (single observation or average).
   */
  fixing: CommodityFutureFixing;
  /**
   * Commodity forward `PriceCurve` used for projected observations.
   */
  forward_curve_id: Id;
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
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Standard listed position and lifecycle terms.
   */
  terms: ListedFutureTerms;
  /**
   * Exchange symbol or underlying label.
   */
  underlying_ticker: string;
}
/**
 * Exchange-listed option on an arbitrary commodity futures contract.
 */
export interface CommodityFutureOption {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs: the flat option volatility in
   * `market_quotes.implied_volatility` (required while live) and optional
   * tree-step overrides.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Complete listed or bilateral option-on-future terms.
   */
  terms: FutureOptionTerms;
}
/**
 * Exchange-listed future on a deliverable currency pair.
 *
 * Prices are quote-currency units per one base-currency unit. The listed
 * multiplier is the base-currency contract size, so a one-unit price move is
 * worth `multiplier` units of the quote currency per contract.
 *
 * # Model limitation
 *
 * [`Self::fair_price`] is a deterministic-rate approximation: it equals the
 * covered-interest-parity forward. Use it only when forward/futures convexity
 * is immaterial or handled outside this instrument.
 */
export interface FxFuture {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Base currency, the numerator of the quoted pair.
   */
  base_currency: Currency;
  /**
   * Quote-currency discount curve.
   */
  domestic_discount_curve_id: Id;
  /**
   * Base-currency discount curve.
   */
  foreign_discount_curve_id: Id;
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
   * Optional spot override in quote currency per base currency.
   */
  quoted_spot?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Standard listed position and lifecycle terms. `terms.currency` is the
   * quote currency of the pair and the variation-margin currency.
   */
  terms: ListedFutureTerms;
}
/**
 * Exchange-listed option on an arbitrary FX futures contract.
 */
export interface FxFutureOption {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs: the flat option volatility in
   * `market_quotes.implied_volatility` (required while live) and optional
   * tree-step overrides.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Complete listed or bilateral option-on-future terms.
   */
  terms: FutureOptionTerms;
}
/**
 * Exchange-listed future on an equity, equity index, or fixed-currency quanto index.
 */
export interface EquityFuture {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Settlement-currency discount curve. Without `quanto` the settlement and
   * underlying currencies match, so this curve also carries the equity.
   */
  discount_curve_id: Id;
  /**
   * Optional discrete dividends `(ex_date, amount)` in index points.
   */
  discrete_dividends?: [DateWire, number][];
  /**
   * Optional continuous dividend-yield scalar in decimal annual units.
   */
  div_yield_id?: Id | null;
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
   * Required quanto adjustment when settlement and underlying currencies
   * differ. `quanto.asset_discount_curve_id` is the underlying-currency
   * carry curve and `quanto.asset_currency` must equal `underlying_currency`.
   */
  quanto?: QuantoSpec | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Current equity or index level.
   */
  spot_id: Id;
  /**
   * Standard listed position and lifecycle terms.
   */
  terms: ListedFutureTerms;
  /**
   * Currency in which the underlying spot and dividends are quoted.
   */
  underlying_currency: Currency;
  /**
   * Equity or index ticker.
   */
  underlying_ticker: string;
  /**
   * Equity volatility surface (decimal vol per square-root year). Required
   * with `quanto`, where it drives the quanto drift.
   */
  vol_surface_id?: Id | null;
}
/**
 * Quanto adjustment parameters for instruments where payoff currency differs from
 * underlying currency.
 */
export interface QuantoSpec {
  /**
   * Currency in which the underlying asset is quoted and financed.
   */
  asset_currency: Currency;
  /**
   * Discount curve for financing the underlying in its asset currency.
   */
  asset_discount_curve_id: Id;
  /**
   * Correlation between the asset price and payoff-currency units per asset-currency unit.
   * Must be in [-1, 1].
   */
  correlation: CorrelationWire;
  /**
   * Required positive FX spot scalar in payoff-currency units per asset-currency unit.
   * A monetary scalar must use the payoff currency. The FX surface is queried
   * at the forward FX rate implied by the asset and payoff discount curves.
   */
  fx_spot_id: Id;
  /**
   * FX volatility surface ID (required for quanto vol lookup).
   */
  fx_vol_surface_id: Id;
}
/**
 * Exchange-listed option on an arbitrary equity or equity-index futures contract.
 */
export interface EquityFutureOption {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs: the flat option volatility in
   * `market_quotes.implied_volatility` (required while live) and optional
   * tree-step overrides.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Complete listed or bilateral option-on-future terms.
   */
  terms: FutureOptionTerms;
}
/**
 * Exchange-listed equity or index total-return future.
 *
 * The clearing price follows the Eurex-style decomposition
 * `TRF = spot + accrued_distributions - accrued_funding + basis`, where
 * `basis = spot × spread_basis_points × 1e-4 × year_fraction(as_of, settlement)`.
 */
export interface EquityTotalReturnFuture {
  /**
   * Cumulative distribution points published by the exchange.
   */
  accrued_distributions_id: Id;
  /**
   * Cumulative funding points published by the exchange.
   */
  accrued_funding_id: Id;
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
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
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Current underlying close or exchange-prescribed reference level.
   */
  spot_id: Id;
  /**
   * Current annualized TRF spread scalar expressed in basis points.
   */
  spread_bp_id: Id;
  /**
   * Day-count basis used to convert the annualized spread into index points.
   */
  spread_day_count: DayCount;
  /**
   * Standard listed position and lifecycle terms.
   */
  terms: ListedFutureTerms;
  /**
   * Equity or equity-index ticker.
   */
  underlying_ticker: string;
}
/**
 * Autocallable structured product instrument.
 */
export interface Autocallable {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Autocall barrier levels (as ratios of initial spot, e.g., 1.0 = 100%).
   *
   * Each barrier corresponds to the observation date at the same index.
   * If spot ≥ barrier × initial_spot on the observation date, the product autocalls.
   */
  autocall_barriers: number[];
  /**
   * Cap level for final payoff (maximum return)
   */
  cap_level: number;
  /**
   * Coupon barriers as ratios of initial spot.
   *
   * Coupon eligibility is independent of the autocall barrier. Each entry
   * corresponds to the observation date at the same index.
   */
  coupon_barriers: number[];
  /**
   * Coupon return amounts for each observation date.
   */
  coupons: number[];
  /**
   * Day count convention for interest calculations
   */
  day_count: DayCount;
  /**
   * Discount curve ID for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Optional dividend-yield scalar ID.
   *
   * `Some(id)`: lookup MUST succeed (a missing or non-unitless scalar
   * returns an error). `None`: no implicit default; treated as zero
   * continuous dividend yield. Set explicitly for index underlyings.
   */
  div_yield_id?: Id | null;
  /**
   * Explicit terminal expiry date for the structure.
   */
  expiry: DateWire;
  /**
   * Final barrier level for final payoff determination
   */
  final_barrier: number;
  /**
   * Type of final payoff (capital protection, participation, knock-in put)
   */
  final_payoff_type: FinalPayoffType;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Initial (strike-set) underlying level S_0 used as the reference for
   * barrier and payoff ratios.
   *
   * `None` (the default) uses the spot at the valuation date, which is only
   * correct for a new trade priced on its strike-set date. **Required for
   * seasoned trades** (any observation date on or before `as_of`): pricing
   * errors if past observation dates exist without it.
   */
  initial_level?: number | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Memory ("Phoenix") coupon feature.
   *
   * When enabled, a coupon whose coupon barrier is missed accrues until a
   * later observation meets its coupon barrier. The current and all accrued
   * coupons are then paid on that observation's payment date. Coupon
   * eligibility remains independent of autocall eligibility.
   */
  memory_coupons?: boolean;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Observation dates for autocall and coupon checks.
   *
   * Barriers are monitored **discretely** at these exact dates only.
   * The Monte Carlo time grid is constructed to include these dates precisely.
   */
  observation_dates: DateWire[];
  /**
   * Observed underlying fixings for seasoned trades (date, level pairs).
   *
   * For a mid-life autocallable, every observation date on or before the
   * valuation date must have a matching fixing here; pricing errors
   * otherwise. Past fixings are evaluated deterministically (autocall,
   * missed memory coupons, discrete knock-in monitoring) and only the
   * remaining future observation dates are simulated.
   */
  past_fixings?: [DateWire, number][];
  /**
   * Explicit path model selection.
   *
   * `AtmTermGbm` is an ATM-term-structure approximation and does not model
   * equity strike skew; callers must opt into that limitation.
   */
  path_model: EquityPathModel;
  /**
   * Contractual payment dates for coupons and early redemption.
   *
   * Each entry corresponds to `observation_dates` at the same index.
   */
  payment_dates: DateWire[];
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Spot price identifier for underlying asset
   */
  spot_id: Id;
  /**
   * Underlying asset ticker symbol
   */
  underlying_ticker: string;
  /**
   * Volatility surface ID for option pricing
   */
  vol_surface_id: Id;
}
/**
 * Cliquet option instrument.
 */
export interface CliquetOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Discount curve ID for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Optional dividend-yield scalar ID.
   *
   * `Some(id)`: lookup MUST succeed (a missing or non-unitless scalar
   * returns an error). `None`: no implicit default; treated as zero
   * continuous dividend yield. Set explicitly for index underlyings.
   */
  div_yield_id?: Id | null;
  /**
   * Explicit terminal expiry date for the structure.
   */
  expiry: DateWire;
  /**
   * Global cap on sum of all period returns
   */
  global_cap: number;
  /**
   * Global floor on sum of all period returns (default 0.0)
   */
  global_floor: number;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Strike-set underlying level anchoring the first period's return.
   *
   * `None` (the default) uses the spot at the valuation date, which is only
   * correct for a new trade priced on its strike-set date. **Required for
   * seasoned trades** (any reset date strictly before `as_of`): pricing
   * errors otherwise. Do not duplicate the strike-set date inside
   * `reset_dates` when providing this — reset dates are period-end
   * observations.
   */
  initial_level?: number | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Local cap on individual period returns
   */
  local_cap: number;
  /**
   * Local floor on individual period returns (default 0.0)
   */
  local_floor: number;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Observed underlying fixings for seasoned trades (date, level pairs).
   *
   * Every reset date strictly before the valuation date must have a
   * matching fixing here; pricing errors otherwise. Locked-in period
   * returns are computed deterministically from these fixings (with local
   * cap/floor applied) and only the remaining future periods are simulated.
   */
  past_fixings?: [DateWire, number][];
  /**
   * Explicit path model selection.
   *
   * `AtmTermGbm` is an ATM-term-structure approximation and does not model
   * equity strike skew; callers must opt into that limitation.
   */
  path_model: EquityPathModel;
  /**
   * Payoff aggregation type (default: Additive)
   */
  payoff_type?: CliquetPayoffType;
  /**
   * Reset dates for periodic return locking
   */
  reset_dates: DateWire[];
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Spot price identifier
   */
  spot_id: Id;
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
 * Range accrual instrument.
 *
 * Range accrual notes pay coupons that accrue only when a reference rate or asset
 * stays within a specified range. The accrual is proportional to the number of
 * observation dates where the underlying is within [lower_bound, upper_bound].
 *
 * # Bounds Interpretation
 *
 * The `bounds_type` field controls how `lower_bound` and `upper_bound` are interpreted:
 * - `Absolute`: Bounds are absolute price levels (e.g., 4500.0 for SPX at 4700)
 * - `RelativeToInitialSpot`: Bounds are multipliers of the initial spot (e.g., 0.95 = 95%)
 *
 * # Historical Fixings
 *
 * For mid-life valuations, use `past_observations_in_range` to specify how many past
 * observations were in range. The pricer will add this to expected future fixings.
 *
 * # Rate-Linked Underlyings: Pricing Routing
 *
 * The rate-linked fields (`index_id`, `forward_curve_id`,
 * `index_tenor`) describe the contract but are **not priceable by the
 * standalone `RangeAccrual` pricers**, which support equity/FX (GBM)
 * underlyings only and return a validation error when these fields are set.
 * Price rate-linked range accrual notes through
 * [`CallableRangeAccrual`](crate::exotics::callable_range_accrual)
 * (whose `range_accrual` field carries these [`RangeAccrualTerms`]), which
 * models the reference rate under HW1F and reconstructs the term rate per
 * observation.
 */
export interface RangeAccrual {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * How to interpret the range bounds (default: Absolute)
   */
  bounds_type?: BoundsType;
  /**
   * Coupon rate earned when in range (must be >= 0)
   */
  coupon_rate: number;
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
   * Rates forward curve that projects the observed index of a rate-linked range accrual.
   */
  forward_curve_id?: Id | null;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Rate-index identity (e.g. `USD-SOFR`) of a rate-linked range accrual.
   */
  index_id?: Id | null;
  /**
   * Contractual tenor of the observed rate index.
   */
  index_tenor?: Tenor | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Lower bound of accrual range (interpretation depends on bounds_type)
   */
  lower_bound: number;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Observation dates for range checking (must be sorted ascending)
   */
  observation_dates: DateWire[];
  /**
   * Number of past observations that were in range (for mid-life valuations).
   * If None, past observations are not included in the accrual calculation.
   */
  past_observations_in_range?: number | null;
  /**
   * Optional payment date (defaults to last observation date)
   */
  payment_date?: DateWire | null;
  /**
   * Optional quanto adjustment parameters. When provided, applies a drift
   * correction for instruments whose payoff currency differs from the
   * underlying asset currency.
   */
  quanto?: QuantoSpec | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Spot price identifier
   */
  spot_id: Id;
  /**
   * Contractual accrual-period start date.
   */
  start_date: DateWire;
  /**
   * Total number of past observations (for mid-life valuations).
   * Must be provided if `past_observations_in_range` is set.
   */
  total_past_observations?: number | null;
  /**
   * Underlying asset ticker symbol
   */
  underlying_ticker: string;
  /**
   * Upper bound of accrual range (must be > lower_bound)
   */
  upper_bound: number;
  /**
   * Volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * Target Redemption Note (TARN).
 *
 * Pays periodic coupons = max(fixed_rate - floating_rate, floor) until the
 * cumulative coupon reaches a target level, at which point the note redeems
 * at par. Path-dependent due to the knockout on cumulative coupon.
 *
 * # Coupon Formula
 *
 * ```text
 * c_i = max(fixed_rate - L_i, floor)
 * ```
 *
 * where L_i is the floating rate (e.g., SOFR) for period i.
 *
 * # Target Knockout
 *
 * ```text
 * If sum(c_1, ..., c_i) >= target => redeem at par, stop paying coupons
 * ```
 *
 * The final coupon is reduced so the cumulative equals the target exactly.
 *
 * # References
 *
 * - Brigo, D., & Mercurio, F. (2006). *Interest Rate Models - Theory and
 *   Practice* (2nd ed.). Springer. Chapter 14: Exotic Derivatives. `docs/REFERENCES.md#brigo-mercurio-2006-interest-rate-models`
 */
export interface Tarn {
  /**
   * Attributes for scenario selection.
   */
  attributes: Attributes;
  /**
   * Floor on each period's coupon (typically 0.0).
   */
  coupon_floor: number;
  /**
   * Day count convention for coupon accrual.
   */
  day_count: DayCount;
  /**
   * Discount curve ID for PV calculations.
   */
  discount_curve_id: Id;
  /**
   * Fixed coupon rate (the "strike" rate) as a decimal annual rate (0.05 = 5%).
   */
  fixed_rate: DecimalWire;
  /**
   * Rates forward curve that projects the floating index (also the fixing-series key).
   */
  forward_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Contractual tenor of the observed floating index (e.g. 3M, 6M); must match the forward curve tenor.
   */
  index_tenor: Tenor;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount.
   */
  notional: Money;
  /**
   * Coupon payment dates, one per period, strictly ascending and after
   * `start_date`. Period `i` accrues from the previous payment date (or
   * `start_date`) to `payment_dates[i]` and fixes in advance at its start.
   */
  payment_dates: DateWire[];
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Accrual start of the first coupon period; also the first in-advance
   * fixing date.
   */
  start_date: DateWire;
  /**
   * Target cumulative coupon level (triggers early redemption).
   *
   * A zero target is allowed and represents redemption at the first
   * future coupon date without coupon accrual.
   */
  target_coupon: number;
  /**
   * Optional normal-vol surface used to infer HW1F short-rate σ for stress scenarios.
   */
  vol_surface_id?: Id | null;
}
/**
 * Snowball structured note.
 *
 * The coupon in each period depends on the previous period's coupon,
 * creating a path-dependent "snowball" accumulation:
 *
 * ```text
 * c_i = max(c_{i-1} + fixed_rate - gearing * L_i, coupon_floor)
 * ```
 *
 * where L_i is the floating rate and c_0 = initial_coupon.
 *
 * If the floating rate stays low, coupons ratchet up over time.
 * If rates spike, the coupon floors at zero and must rebuild.
 *
 * # Variants
 *
 * - **Snowball**: Coupon depends on previous coupon (path-dependent)
 * - **Inverse Floater**: Coupon = fixed_rate - gearing * floating_rate
 *   (simpler, not path-dependent, but often combined with callability)
 *
 * # References
 *
 * - Brigo, D., & Mercurio, F. (2006). *Interest Rate Models*. Chapter 14. `docs/REFERENCES.md#brigo-mercurio-2006-interest-rate-models`
 */
export interface Snowball {
  /**
   * Attributes.
   */
  attributes: Attributes;
  /**
   * Optional Bermudan call provision.
   */
  call_provision?: BermudanCallProvision | null;
  /**
   * Optional cap on each period coupon.
   */
  coupon_cap?: number | null;
  /**
   * Floor on each period coupon (typically 0.0).
   */
  coupon_floor: number;
  /**
   * Day count convention.
   */
  day_count: DayCount;
  /**
   * Discount curve ID.
   */
  discount_curve_id: Id;
  /**
   * Fixed rate component as a decimal annual rate (0.05 = 5%).
   */
  fixed_rate: DecimalWire;
  /**
   * Rates forward curve that projects the floating index (also the fixing-series key).
   */
  forward_curve_id: Id;
  /**
   * Multiplier on the floating fixing applied in both `Snowball` and `InverseFloater` variants.
   */
  gearing: number;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Contractual tenor of the observed floating index (must match the forward curve tenor).
   */
  index_tenor: Tenor;
  /**
   * Initial coupon for snowball (c_0); ignored for inverse floater.
   */
  initial_coupon: number;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount.
   */
  notional: Money;
  /**
   * Coupon payment dates, one per period, strictly ascending and after
   * `start_date`. Period `i` accrues from the previous payment date (or
   * `start_date`) to `payment_dates[i]` and fixes in advance at its start.
   */
  payment_dates: DateWire[];
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Accrual start of the first coupon period; also the first in-advance
   * fixing date.
   */
  start_date: DateWire;
  /**
   * Snowball or inverse floater variant.
   */
  variant: SnowballVariant;
  /**
   * Optional normal-vol surface used to infer HW1F short-rate σ for stress scenarios.
   */
  vol_surface_id?: Id | null;
}
/**
 * Bermudan call provision for callable exotics.
 *
 * Allows the issuer to terminate the note on specified call dates
 * at a specified call price (typically par).
 */
export interface BermudanCallProvision {
  /**
   * Dates on which the issuer can call (must be sorted ascending).
   */
  call_dates: DateWire[];
  /**
   * End of the no-call (lockout) period. Call dates on or before this
   * date are dropped (exclusive bound); `None` means no lockout.
   */
  lockout_end?: DateWire | null;
  /**
   * Redemption price in percent of par (`100.0` = par). The pricer pays
   * `notional * price_pct_of_par / 100` at exercise.
   */
  price_pct_of_par: number;
}
/**
 * CMS Spread Option.
 *
 * Option on the spread between two CMS rates of different tenors.
 *
 * ```text
 * Payoff = max(CMS_long - CMS_short - strike, 0) * notional    [for a call]
 * Payoff = max(strike - (CMS_long - CMS_short), 0) * notional   [for a put]
 * ```
 *
 * Typically: long tenor = 10Y or 30Y CMS, short tenor = 2Y CMS.
 *
 * # Pricing Approach
 *
 * 1. Each CMS rate has a lognormal payment-measure marginal from a flat-strike
 *    Black volatility surface (or a tenor-axis ATM surface).
 * 2. A Gaussian copula couples the two rates.
 * 3. The shared first-order CMS convexity approximation sets each marginal mean.
 *
 * Nonflat smiles and SABR cubes are unsupported and return a validation error.
 * The registered `StaticReplication` model key selects this approximation;
 * it does not implement SABR smile replication.
 *
 * # References
 *
 * - Hagan, P. S. (2003). "Convexity Conundrums." *Wilmott Magazine*. `docs/REFERENCES.md#hagan-2003-cms-convexity`
 * - Antonov, A., Konikov, M., & Spector, M. (2013). "SABR Spreads." *Risk*. `docs/REFERENCES.md#hagan-2002-sabr`
 */
export interface CmsSpreadOption {
  /**
   * Attributes.
   */
  attributes: Attributes;
  /**
   * Gaussian-copula correlation between the two CMS rates, a decimal in `[-1, 1]`.
   */
  correlation: CorrelationWire;
  /**
   * Day count convention.
   */
  day_count: DayCount;
  /**
   * Discount curve ID.
   */
  discount_curve_id: Id;
  /**
   * Option expiry date.
   */
  expiry: DateWire;
  /**
   * Forward curve ID (for swap rate projection).
   */
  forward_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Rate-index convention-registry key of the underlying CMS swaps (e.g. `EUR-ESTR-OIS`).
   *
   * Required for USD CMS; other supported currencies use their registered
   * overnight-index default when omitted. Supplies calendar, settlement lag
   * and default leg conventions. Individual leg fields override the index.
   */
  index_id?: Id | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Explicit CMS benchmark fixing identifier for the long-tenor leg
   * (`FIXING:<long_cms_fixing_index_id>`), distinct from `forward_curve_id`,
   * `index_id`, and `short_cms_fixing_index_id`.
   */
  long_cms_fixing_index_id?: Id | null;
  /**
   * Long CMS tenor (e.g., 10Y).
   */
  long_cms_tenor: Tenor;
  /**
   * Black swaption volatility surface for the long tenor. The selected
   * expiry slice must be flat across strikes; tenor-axis ATM surfaces are valid.
   */
  long_vol_surface_id: Id;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount.
   */
  notional: Money;
  /**
   * Call or put on the spread `CMS_long - CMS_short`: a call pays
   * `max(spread - strike, 0)`, a put pays `max(strike - spread, 0)`.
   */
  option_type: OptionType;
  /**
   * Payment date (may differ from expiry).
   */
  payment_date: DateWire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Explicit CMS benchmark fixing identifier for the short-tenor leg
   * (`FIXING:<short_cms_fixing_index_id>`), distinct from `forward_curve_id`,
   * `index_id`, and `long_cms_fixing_index_id`.
   */
  short_cms_fixing_index_id?: Id | null;
  /**
   * Short CMS tenor (e.g., 2Y).
   */
  short_cms_tenor: Tenor;
  /**
   * Black swaption volatility surface for the short tenor, subject to the
   * same flat-strike restriction as the long-tenor surface.
   */
  short_vol_surface_id: Id;
  /**
   * Strike on the CMS spread as a decimal rate (0.005 = 50bp).
   */
  strike: DecimalWire;
  /**
   * Fixed leg day count of the underlying CMS swaps (overrides convention).
   */
  swap_fixed_day_count?: DayCount | null;
  /**
   * Fixed leg frequency of the underlying CMS swaps (overrides convention).
   */
  swap_fixed_frequency?: Tenor | null;
  /**
   * Floating leg day count of the underlying CMS swaps (overrides convention).
   */
  swap_float_day_count?: DayCount | null;
  /**
   * Floating leg frequency of the underlying CMS swaps (overrides convention).
   */
  swap_float_frequency?: Tenor | null;
}
/**
 * Equity total-return swap exchanging price and net dividend return against
 * floating-rate financing plus a contractual spread.
 *
 * Seasoned trades require the observed level at the current period start in
 * `past_fixings`, except that `initial_level` may anchor the first period.
 *
 * # Construction
 */
export interface EquityTotalReturnSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Optional discrete cash dividends `(ex_date, amount)` for the underlying.
   *
   * When non-empty, pricing uses explicit period dividend pass-through and does
   * not add continuous-yield dividend return to avoid double counting.
   */
  discrete_dividends?: [DateWire, number][];
  /**
   * Settlement timing for explicit manufactured dividends.
   *
   * This field is mandatory because dividend-date and period-end settlement
   * differ by the funding carry between the two dates.
   */
  dividend_settlement: TrsDividendSettlement;
  /**
   * Dividend withholding tax rate for net return calculation.
   *
   * Specifies the fraction of dividends withheld for tax (e.g., 0.15 for 15% withholding).
   * When set to 0.0 (default), the TRS passes through 100% of dividends (gross return).
   * When set to a positive value, the dividend return component is reduced:
   * ```text
   * net_dividend_return = gross_dividend_return × (1 - dividend_tax_rate)
   * ```
   *
   * # Market Context
   *
   * Withholding tax varies by jurisdiction and investor domicile:
   * - US qualified dividends: typically 0% for domestic investors
   * - US non-qualified: up to 30% for foreign investors (varies by treaty)
   * - European: varies by country (15-30% typical)
   */
  dividend_tax_rate?: number;
  /**
   * Financing leg specification (curves, spread, day count).
   */
  financing_leg: FinancingLegSpec;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Optional first-period start level.
   *
   * Pricing uses this only when the first period is in progress and no
   * matching entry exists in `past_fixings`. Future periods use live spot.
   */
  initial_level?: number | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Optional OTC margin specification for VM/IM.
   *
   * Equity TRS use SIMM equity bucket for margin calculation.
   */
  margin_spec?: OtcMarginSpec | null;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount for the swap.
   */
  notional: Money;
  /**
   * Observed underlying levels at contractual reset boundaries.
   *
   * Provide `(reset_date, level)` for each boundary on or before the
   * valuation date that is needed by an unpaid return period. This includes
   * the final period end when payment lag leaves its cashflow outstanding.
   * The first boundary may use `initial_level`; a boundary equal to `as_of`
   * may use live spot. Pricing errors when any other required fixing is
   * unavailable.
   */
  past_fixings?: [DateWire, number][];
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Schedule specification (payment dates and frequency).
   */
  schedule: TrsScheduleSpec;
  /**
   * Trade side: `receive` receives the total-return leg and pays financing;
   * `pay` pays the total return and receives financing.
   */
  side: PayReceive;
  /**
   * Underlying equity parameters (spot ID, dividend yield, contract size).
   */
  underlying: EquityUnderlyingParams;
}
/**
 * Specification for TRS financing legs
 */
export interface FinancingLegSpec {
  /**
   * Rate-compounding convention of the financing rate.
   *
   * Defaults to `simple` (one term forward per period, e.g. 3M Term SOFR or
   * EURIBOR). Use a `compounded_*` variant for SOFR/SONIA/€STR
   * overnight-funded TRS so the financing rate captures the daily
   * compounding convexity (typically 12–15 bp of rate on an upward curve).
   * `simple_average` is rejected.
   */
  compounding?: FloatingLegCompounding;
  /**
   * Day count convention for accrual calculations
   */
  day_count: DayCount;
  /**
   * Discount curve identifier for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Forward curve identifier (e.g., USD-SOFR-3M)
   */
  forward_curve_id: Id;
  /**
   * Spread in basis points over the floating rate (e.g., 50 = 50bp = 0.5%)
   */
  spread_bp: DecimalWire;
}
/**
 * Schedule specification for TRS payment periods.
 *
 * Defines the payment schedule and frequency for both legs of the TRS.
 * This is shared between equity and fixed income TRS instruments.
 */
export interface TrsScheduleSpec {
  /**
   * End date for the TRS leg.
   */
  end: DateWire;
  /**
   * Schedule parameters (frequency, day count, business_day_convention, calendar, stub).
   */
  params: ScheduleParams;
  /**
   * Start date for the TRS leg.
   */
  start: DateWire;
}
/**
 * Canonical schedule-generation parameters for coupons and periodic fees.
 *
 * This type controls how accrual boundaries and payment dates are generated.
 * The fields describe schedule construction conventions, not discounting or
 * valuation conventions.
 */
export interface ScheduleParams {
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
 * Equity underlying parameters for options and equity-linked swaps.
 */
export interface EquityUnderlyingParams {
  /**
   * Base currency for pricing.
   */
  currency: Currency;
  /**
   * Optional dividend yield identifier.
   */
  div_yield_id?: Id | null;
  /**
   * Spot price identifier in market data.
   */
  spot_id: Id;
  /**
   * Underlying ticker/identifier.
   */
  ticker: string;
}
/**
 * Fixed-income index total-return swap priced with a carry analytic.
 *
 * For each wholly future scheduled period, the total-return leg uses
 * `exp(y × accrual_fraction) - 1`, where `y` is an annual continuously
 * compounded decimal yield and the accrual fraction uses the schedule day
 * count. Both legs are discounted with `financing.discount_curve_id`; the
 * financing leg projects `financing.forward_curve_id` plus `spread_bp`.
 * Receive-total-return value is `PV(total return) - PV(financing)`;
 * pay-total-return value reverses that sign.
 *
 * # Model limitations
 *
 * This deterministic carry analytic omits roll-down, underlying rate/spread
 * mark-to-market, stochastic credit, constituent decomposition, early
 * termination, and bespoke fees. The period in progress on the valuation
 * date is valued from the live index level (`underlying.index_id`) against
 * its historical reset level, then carried at the index yield to period end; a period
 * that has ended but is not yet paid uses the exact historical start and end
 * levels from `fixing_series_id`. Missing historical endpoints are errors.
 * Cashflow-schedule APIs
 * return projected or fixed net payments using the same calculations as
 * [`Self::pv_total_return_leg`] and [`Self::pv_financing_leg`] for projected
 * leg values.
 *
 * # Construction
 */
export interface FiIndexTotalReturnSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Financing leg specification (curves, spread, day count).
   */
  financing_leg: FinancingLegSpec;
  /**
   * Market time-series identifier containing positive total-return index levels
   * on contractual reset dates, including the final accrual boundary. Historical
   * endpoints require exact observations; no yield-based history is inferred.
   */
  fixing_series_id?: string | null;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Index level at the first contractual reset, in the
   * index's own units.
   *
   * Used only at inception when no fixing series is supplied; the
   * realized return to date is `index_level / initial_level`. Subsequent resets require `fixing_series_id`. Must be positive and finite when set.
   */
  initial_level?: number | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Optional OTC margin specification for VM/IM.
   *
   * Fixed income index TRS use duration-based margin calculations.
   */
  margin_spec?: OtcMarginSpec | null;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount for the swap.
   */
  notional: Money;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Schedule specification (payment dates and frequency).
   */
  schedule: TrsScheduleSpec;
  /**
   * Trade side: `receive` receives the total-return leg and pays financing;
   * `pay` pays the total return and receives financing.
   */
  side: PayReceive;
  /**
   * Underlying index parameters (index ID, yield, duration, base currency).
   */
  underlying: IndexUnderlyingParams;
}
/**
 * Index underlying parameters for total return swaps and index-linked instruments.
 */
export interface IndexUnderlyingParams {
  /**
   * Currency the index (and so the swap notional) is denominated in.
   */
  currency: Currency;
  /**
   * Market scalar identifier for signed index duration in years. Required when
   * requesting FI TRS duration risk; the scalar must be unitless and finite.
   */
  duration_id?: Id | null;
  /**
   * Index identifier (e.g., "CDX.IG", "HY.BOND.INDEX")
   */
  index_id: Id;
  /**
   * Optional yield curve/scalar identifier for carry calculation
   */
  yield_id?: Id | null;
}
/**
 * Simplified basket instrument focused on pricing essentials.
 *
 * This basket represents a collection of financial instruments or market data references
 * that can be valued as a portfolio. It focuses purely on pricing functionality without
 * ETF-specific operational features like creation/redemption mechanics.
 */
export interface Basket {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Basket constituents (the actual holdings)
   */
  constituents: BasketConstituent[];
  /**
   * Discount curve identifier for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Explicit accrued expense election at the valuation cut.
   */
  expense: BasketExpense;
  /**
   * Annual expense-ratio disclosure in decimal units (0.0025 is 0.25%).
   */
  expense_ratio: number;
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
   * Position notional used to scale basket NAV to portfolio PV.
   */
  notional: Money;
  /**
   * Pricing configuration
   */
  pricing_config: BasketPricingConfig;
  /**
   * Reporting currency of the basket: NAV and PV are stated in it and every
   * constituent in another currency is FX-converted into it.
   */
  reporting_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
}
/**
 * Individual constituent in a basket
 */
export interface BasketConstituent {
  /**
   * Unique identifier for the constituent
   */
  id: string;
  /**
   * Reference to the underlying asset
   */
  reference: ConstituentReference;
  /**
   * Optional ticker symbol for reporting
   */
  ticker?: string | null;
  /**
   * Number of units for physical replication (optional)
   */
  units?: number | null;
  /**
   * Weight in the basket (as a fraction, e.g., 0.05 = 5%)
   */
  weight: number;
}
/**
 * Configuration for basket pricing behaviour.
 */
export interface BasketPricingConfig {
  /**
   * FX policy hint for conversions when constituent currency != basket currency.
   */
  fx_policy: FxConversionPolicy;
}
/**
 * Private markets fund investment instrument.
 *
 * Models a private equity, private credit, or alternative fund with a
 * cashflow waterfall that determines LP/GP allocation. Future LP cashflows
 * are selected relative to the caller's valuation date and optionally
 * discounted with `discount_curve_id`.
 */
export interface PrivateMarketsFund {
  /**
   * Attributes for scenario selection and tagging.
   */
  attributes?: Attributes;
  /**
   * Functional currency of the fund.
   */
  currency: Currency;
  /**
   * Optional discount curve for future LP cashflows.
   *
   * When `None`, future cashflows are included undiscounted relative to the
   * caller's valuation date.
   */
  discount_curve_id?: Id | null;
  /**
   * Time-ordered list of fund events (contributions, proceeds, distributions).
   */
  events: FundEvent[];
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
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Unrealized net asset value attributable to the LP, stated as of the
   * fund's valuation date.
   *
   * Holder-view residual value : the fund's present
   * value is the PV of LP cashflows strictly after the valuation date plus
   * this NAV. When `None`, the residual value is zero — a fully realized
   * fund prices to ~0.
   *
   * **Do not combine a NAV mark with forecast distribution events after
   * the valuation date.** The NAV mark already embeds the value of the
   * fund's future realizations, so supplying both double counts them:
   * model either realized history + NAV mark (marked fund), or realized
   * history + projected future events with no NAV (cashflow projection).
   * The NAV is added undiscounted, taken as stated at the valuation date.
   */
  unrealized_nav?: Money | null;
  /**
   * Waterfall specification defining LP/GP allocation tiers.
   */
  waterfall_spec: PeFundWaterfallSpec;
}
/**
 * Single fund cash flow event.
 */
export interface FundEvent {
  /**
   * Amount (positive for all event types, sign determined by kind)
   */
  amount: Money;
  /**
   * Date of the event
   */
  date: DateWire;
  /**
   * Deal identifier. Required for every event in an American-style
   * deal-by-deal waterfall.
   */
  deal_id?: string | null;
  /**
   * Type of event
   */
  kind: FundEventKind;
}
/**
 * Complete waterfall specification.
 */
export interface PeFundWaterfallSpec {
  /**
   * Catch-up mode
   */
  catch_up_mode?: CatchUpMode;
  /**
   * Clawback specification; `None` means no clawback (presence is the switch)
   */
  clawback?: ClawbackSpec | null;
  /**
   * Day count for LP/fund IRR year fractions and hurdle compounding
   * `(1 + hurdle_irr)^years` (default Act/365F)
   */
  day_count?: DayCount;
  /**
   * Allocation style (European vs American)
   */
  style: WaterfallStyle;
  /**
   * Ordered sequence of waterfall tranches
   */
  tranches: PeFundWaterfallTranche[];
}
/**
 * Clawback specification for GP carry reconciliation, settled at fund end
 * (the date of the last fund event).
 */
export interface ClawbackSpec {
  /**
   * Optional share of GP carry held back until settlement, as a decimal
   * fraction in `[0, 1]` (`0.2` = 20%)
   */
  holdback_decimal?: number | null;
}
/**
 * Real estate asset valuation instrument.
 *
 * Supports DCF (explicit NOI schedule) and direct capitalization valuation.
 */
export interface RealEstateAsset {
  /**
   * Acquisition (closing) cost line items in instrument currency, as
   * positive outflow magnitudes deducted at `as_of` in DCF valuation.
   */
  acquisition_costs?: Money[];
  /**
   * Optional appraisal override value.
   */
  appraisal_value?: Money | null;
  /**
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Capitalization rate for direct cap (annualized).
   */
  cap_rate?: number | null;
  /**
   * Capital expenditure schedule (date, amount). Values are treated as **positive outflows**.
   *
   * When present, cashflows are valued as `NOI - CapEx` (unlevered net cash flow).
   */
  capex_schedule?: [DateWire, number][] | null;
  /**
   * Currency for valuation.
   */
  currency: Currency;
  /**
   * Day count convention for year fractions.
   */
  day_count: DayCount;
  /**
   * Discount rate for DCF (annualized).
   */
  discount_rate?: number | null;
  /**
   * Optional disposition cost percentage applied to terminal value.
   *
   * A value of `0.02` represents 2% selling costs. Must be in \([0, 1)\).
   */
  disposition_cost_decimal?: number | null;
  /**
   * Optional detailed disposition cost line items (positive outflows) deducted from terminal proceeds.
   */
  disposition_costs?: Money[];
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
   * Net operating income schedule (date, amount).
   *
   * Entries must be **annual** NOI amounts: cap-rate formulas (direct cap,
   * exit-cap terminal value, going-in cap rate) apply a quoted annual cap
   * rate to a single schedule entry, so a monthly or quarterly schedule
   * would understate those values by 12x/4x. Flows dated exactly on the
   * valuation `as_of` are included in PV undiscounted (t = 0).
   */
  noi_schedule: [DateWire, number][];
  /**
   * Optional property type classification (for reporting).
   */
  property_type?: RealEstatePropertyType | null;
  /**
   * Optional purchase price (useful for IRR / cap rate metrics).
   */
  purchase_price?: Money | null;
  /**
   * Optional sale/exit date that truncates the DCF horizon.
   *
   * When set, DCF only values unlevered flows up to and including `sale_date`.
   * Terminal proceeds (if configured) are realized on `sale_date`.
   */
  sale_date?: DateWire | null;
  /**
   * Optional explicit gross sale price (terminal proceeds), before disposition costs.
   *
   * When set, this takes precedence over `terminal_cap_rate` for terminal proceeds.
   */
  sale_price?: Money | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Optional stabilized NOI override for direct cap.
   */
  stabilized_noi?: number | null;
  /**
   * Optional terminal cap rate for DCF (uses last NOI).
   */
  terminal_cap_rate?: number | null;
  /**
   * Optional terminal growth rate used to project `NOI_{N+1}` for exit valuation.
   *
   * Market convention for exit-cap terminal value is \(TV = NOI_{N+1} / cap\_rate\_exit\).
   * When not provided, defaults to 0 (uses last NOI as-is, i.e. a trailing-NOI
   * terminal value). Exactly **one** period of growth is applied to the last
   * NOI on/before the exit date — it is not compounded over any gap between
   * the last scheduled NOI and a later `sale_date`.
   * Validation range is \([-100\%, 20\%]\) to guard against configuration errors.
   */
  terminal_growth_rate?: number | null;
  /**
   * Valuation method (DCF or DirectCap).
   */
  valuation_method: RealEstateValuationMethod;
}
/**
 * Discounted Cash Flow instrument for corporate valuation.
 *
 * DCF values a company by discounting projected free cash flows and terminal value.
 * The equity value is calculated as: Enterprise Value - Net Debt (or structured bridge).
 *
 * # Equity Bridge
 *
 * [`equity_bridge`](Self::equity_bridge) is the single EV-to-equity channel; a
 * flat net-debt deduction sets only its `total_debt` and `cash`.
 *
 * # Discounting dates
 * Forecast receipts use their authored dates or exact period midpoints.
 * Terminal value uses its own date on the same ACT/365.25 clock.
 *
 * # Valuation Discounts
 *
 * Private company valuations can apply DLOM, DLOC, and other discounts via
 * [`valuation_discounts`](Self::valuation_discounts). These discounts apply
 * after the EV-to-equity bridge, so the reported enterprise value remains a
 * pre-discount enterprise value and does not equal discounted equity value
 * plus net debt.
 */
export interface DiscountedCashFlow {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Currency for all cashflows.
   */
  currency: Currency;
  /**
   * Dilutive securities (options, warrants, RSUs, convertibles) for treasury stock method.
   */
  dilution_securities?: DilutionSecurity[];
  /**
   * Equity bridge from enterprise value to equity value (debt, cash,
   * preferred equity, minority interest, non-operating assets and other
   * adjustments), in instrument currency.
   */
  equity_bridge: EquityBridge;
  /**
   * Explicit period free cash flows (date, amount pairs).
   */
  flows: [DateWire, Money][];
  /**
   * Authored receipt or actual midpoint timing for the explicit projection.
   */
  forecast_timing: ForecastTiming;
  /**
   * Unique identifier for the DCF.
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
   * Normalized signed annual FCFF at the terminal date, in instrument currency.
   * Required for Gordon and H-model, and absent for exit-multiple valuation.
   */
  normalized_annual_fcff?: Money | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Basic shares outstanding for per-share value calculation.
   */
  shares_outstanding?: number | null;
  /**
   * Terminal horizon on or after the final forecast end, independently discounted.
   */
  terminal_date: DateWire;
  /**
   * Terminal value specification.
   */
  terminal_value: TerminalValueSpec;
  /**
   * Valuation date (as-of date for the DCF).
   */
  valuation_date: DateWire;
  /**
   * Private company valuation discounts (DLOM, DLOC).
   */
  valuation_discounts?: ValuationDiscounts | null;
  /**
   * Weighted Average Cost of Capital (discount rate).
   */
  wacc: number;
}
/**
 * A dilutive security for the treasury stock method.
 *
 * Used to compute diluted shares outstanding from options, warrants,
 * RSUs, or convertible instruments.
 */
export interface DilutionSecurity {
  /**
   * Exercise or strike price per share (0.0 for RSUs/convertibles with no cost).
   */
  exercise_price: number;
  /**
   * Descriptive name (e.g., "Employee Stock Options").
   */
  name: string;
  /**
   * Number of shares issuable upon exercise/conversion.
   */
  quantity: number;
}
/**
 * Structured equity bridge for converting Enterprise Value to Equity Value.
 *
 * Standard professional bridge:
 * ```text
 * Equity = EV - Total Debt + Cash - Preferred Equity - Minority Interest
 *          + Non-Operating Assets + Σ(other adjustments)
 * ```
 *
 * Every [`DiscountedCashFlow`] carries one; a flat net-debt deduction is
 * written as `EquityBridge { total_debt, cash, ..Default::default() }`.
 */
export interface EquityBridge {
  /**
   * Cash and cash equivalents.
   */
  cash?: number;
  /**
   * Non-controlling (minority) interests.
   */
  minority_interest?: number;
  /**
   * Non-operating assets (excess cash, investments, real estate, etc.).
   */
  non_operating_assets?: number;
  /**
   * Named adjustments (e.g., unfunded pension, contingent liabilities).
   * Positive values increase equity; negative values decrease it.
   */
  other_adjustments?: [string, number][];
  /**
   * Preferred stock at liquidation preference.
   */
  preferred_equity?: number;
  /**
   * Total interest-bearing debt.
   */
  total_debt?: number;
}
/**
 * Valuation discounts for private company equity.
 *
 * Applied multiplicatively after the equity bridge:
 * ```text
 * FMV = Equity Value × (1 - DLOC) × (1 - DLOM) × (1 - other_discount)
 * ```
 *
 * The enterprise value reported by a DCF remains pre-discount. When discounts
 * are present, `enterprise_value - net_debt` reconciles to pre-discount
 * equity value, not to the discounted fair-market equity value.
 */
export interface ValuationDiscounts {
  /**
   * Discount for Lack of Control (0.0–1.0, e.g., 0.20 for 20%).
   */
  dloc?: number | null;
  /**
   * Discount for Lack of Marketability (0.0–1.0, e.g., 0.25 for 25%).
   */
  dlom?: number | null;
  /**
   * Additional discount (0.0–1.0).
   */
  other_discount?: number | null;
}
/**
 * Callable Range Accrual.
 *
 * Extends the existing range accrual concept with a Bermudan call provision
 * allowing the issuer to terminate early on specified call dates.
 *
 * The call decision interacts with the range accrual feature: the issuer
 * will call when the expected future value of remaining range accrual
 * coupons exceeds the call price (par). Pricing requires backward
 * induction (LSMC or HW tree) combined with forward range accrual
 * coupon simulation.
 *
 * # Pricing
 *
 * - **LSMC**: Simulate paths with HW1F short rate model. At each call
 *   date, compute continuation value via regression. Exercise if
 *   the call amount `notional * price_pct_of_par / 100` is below the
 *   continuation value.
 * - **HW Tree**: Build trinomial tree, attach range accrual cashflows
 *   at each node, apply backward induction with call decision.
 */
export interface CallableRangeAccrual {
  /**
   * Attributes.
   */
  attributes: Attributes;
  /**
   * Bermudan call provision.
   */
  call_provision: BermudanCallProvision;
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
   * Range accrual contract terms (no identity, attributes or overrides of their own).
   */
  range_accrual: RangeAccrualTerms;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
}
/**
 * Contract terms of a range accrual note, without identity or pricing overrides.
 *
 * [`RangeAccrual`] flattens these terms into its own payload, and
 * [`CallableRangeAccrual`](crate::exotics::callable_range_accrual::CallableRangeAccrual)
 * nests them under `range_accrual`, so the callable note has exactly one
 * `id`, one `attributes` map and one set of pricing overrides.
 */
export interface RangeAccrualTerms {
  /**
   * How to interpret the range bounds (default: Absolute)
   */
  bounds_type?: BoundsType;
  /**
   * Coupon rate earned when in range (must be >= 0)
   */
  coupon_rate: number;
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
   * Rates forward curve that projects the observed index of a rate-linked range accrual.
   */
  forward_curve_id?: Id | null;
  /**
   * Rate-index identity (e.g. `USD-SOFR`) of a rate-linked range accrual.
   */
  index_id?: Id | null;
  /**
   * Contractual tenor of the observed rate index.
   */
  index_tenor?: Tenor | null;
  /**
   * Lower bound of accrual range (interpretation depends on bounds_type)
   */
  lower_bound: number;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Observation dates for range checking (must be sorted ascending)
   */
  observation_dates: DateWire[];
  /**
   * Number of past observations that were in range (for mid-life valuations).
   * If None, past observations are not included in the accrual calculation.
   */
  past_observations_in_range?: number | null;
  /**
   * Optional payment date (defaults to last observation date)
   */
  payment_date?: DateWire | null;
  /**
   * Optional quanto adjustment parameters. When provided, applies a drift
   * correction for instruments whose payoff currency differs from the
   * underlying asset currency.
   */
  quanto?: QuantoSpec | null;
  /**
   * Spot price identifier
   */
  spot_id: Id;
  /**
   * Contractual accrual-period start date.
   */
  start_date: DateWire;
  /**
   * Total number of past observations (for mid-life valuations).
   * Must be provided if `past_observations_in_range` is set.
   */
  total_past_observations?: number | null;
  /**
   * Underlying asset ticker symbol
   */
  underlying_ticker: string;
  /**
   * Upper bound of accrual range (must be > lower_bound)
   */
  upper_bound: number;
  /**
   * Volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * Bond future instrument.
 *
 * A standardized contract with a basket of eligible deliverables. The short
 * chooses the bond to deliver, commonly the cheapest-to-deliver (CTD) bond.
 *
 * # Contract Mechanics
 *
 * - **Conversion factors**: Supplied per deliverable, preferably from the exchange.
 * - **CTD resolution**: Explicit `ctd_bond_id`, then embedded `ctd_bond.id`,
 *   then the sole basket member. A larger basket requires an explicit or embedded CTD.
 * - **CTD analysis**: [`finstack_quant_valuations_core::instruments::Instrument::value`] marks the
 *   caller-supplied CTD only; it does not rank the basket. Refresh the CTD
 *   selection daily when the basket can switch.
 */
export interface BondFuture {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Contract specifications (standard coupon, standard maturity, repo day count)
   */
  contract_specs: BondFutureSpecs;
  /**
   * Optional embedded CTD bond definition.
   *
   * Model-price and NPV paths require this definition because
   * `MarketContext` contains market data, not an instrument registry.
   * Identifier-only CTD analysis and conversion-factor lookup do not require it.
   */
  ctd_bond?: Bond | null;
  /**
   * Selected cheapest-to-deliver (CTD) bond identifier.
   *
   * Resolution is deterministic: this explicit identifier takes precedence,
   * followed by `ctd_bond.id`, then the sole basket member. A larger basket
   * with neither form of selection fails validation. The resolved identifier
   * must be in `deliverable_basket`; an embedded bond must have the same ID.
   */
  ctd_bond_id?: Id | null;
  /**
   * Basket of deliverable bonds with conversion factors
   *
   * @minItems 1
   */
  deliverable_basket: [DeliverableBond, ...DeliverableBond[]];
  /**
   * First delivery date
   */
  delivery_start: DateWire;
  /**
   * Financing/discount curve identifier.
   *
   * Used to carry the CTD bond forward to the delivery date (the cost of
   * financing the position) whenever no explicit [`repo_curve_id`](Self::repo_curve_id)
   * is set. Must be provisionable as a discount curve in the market context.
   */
  discount_curve_id: Id;
  /**
   * Unique identifier for the contract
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
   * Optional repo/financing curve identifier.
   *
   * When set, this curve is used for financing/carry calculations instead
   * of `discount_curve_id`. This allows capturing repo specials, where
   * specific collateral (e.g., on-the-run Treasuries) trades at rates
   * different from the general funding curve.
   *
   * If `None`, the `discount_curve_id` is used for financing calculations.
   */
  repo_curve_id?: Id | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Standard listed position and lifecycle terms. `terms.multiplier` is the
   * currency value of one full price point (per-contract face / 100),
   * `terms.entry_price` the trade price per 100 face, `terms.last_trading_date`
   * the last trading day and `terms.settlement_date` the last delivery date.
   */
  terms: ListedFutureTerms;
}
/**
 * Contract specifications for bond futures.
 *
 * Defines the notional bond parameters used for conversion factor
 * calculations and the implied-repo day count. Contract size lives on the
 * future's `terms`: `terms.multiplier` is the currency value of one full
 * price point, i.e. one hundredth of the per-contract face (1,000 for a
 * $100,000 UST 10Y contract).
 *
 * Delivery timing is carried by the future's explicit `delivery_start` /
 * `terms.settlement_date`, so the spec holds no settlement lag or holiday
 * calendar.
 */
export interface BondFutureSpecs {
  /**
   * Day-count convention for implied repo rate annualization (`act_360` or `act_365f`).
   */
  repo_day_count?: RepoDayCountWire;
  /**
   * Standard coupon rate for conversion factor calculation (e.g., 0.06 for 6%).
   */
  standard_coupon: number;
  /**
   * Standard maturity in years for conversion factor calculation.
   */
  standard_maturity_years: number;
}
/**
 * An eligible deliverable and the conversion factor used by pricing.
 *
 * Pricing and CTD helpers consume the supplied positive factor; they do not
 * recalculate it. Prefer the exchange-published value for the security and
 * delivery month. For CME/CBOT contracts, callers can use
 * [`super::BondFuturePricer::calculate_conversion_factor`] to calculate a
 * factor and store the result here.
 */
export interface DeliverableBond {
  /**
   * Identifier of the deliverable bond
   */
  bond_id: Id;
  /**
   * Positive conversion factor consumed by the model-price calculation.
   */
  conversion_factor: PositiveF64Wire;
}
/**
 * Unified structured credit instrument representation.
 *
 * This single type handles CLO, ABS, CMBS, and RMBS instruments using
 * composition for deal-specific differences.
 */
export interface StructuredCredit {
  /**
   * Attributes for scenario selection.
   */
  attributes: Attributes;
  /**
   * Business day convention for tranche payments (defaults to
   * ModifiedFollowing).
   */
  business_day_convention?: BusinessDayConvention | null;
  /**
   * Optional payment calendar identifier for schedule adjustments.
   */
  calendar_id?: Id | null;
  /**
   * Assumed optional redemption for price-to-call analytics. A deal-scope
   * call liquidates the collateral at [`Self::liquidation_price_pct`] on
   * the first payment date at or after the call date and redeems every
   * note at the call price, ending the projection; a tranche-scope call
   * leaves the deal's cashflows unchanged and only truncates that class's
   * `*_to_call` metrics. `TrancheMetrics` always reports the to-maturity
   * figures (projected without the call) next to the twins.
   */
  call_assumption?: CallAssumption | null;
  /**
   * Optional credit-card master-trust portfolio model. Asset and rep-line
   * pools only: the pool is the investor interest in the receivables, the
   * spec's payment rate, portfolio yield and charge-off rate replace the
   * prepayment, coupon and default assumptions. See [`CardPortfolioSpec`].
   */
  card?: CardPortfolioSpec | null;
  /**
   * Clean-up call pool factor threshold as a decimal fraction of the
   * original balance (`0.10` = 10%).
   *
   * When the pool factor (current balance / original balance) drops below
   * this threshold, the deal is optionally redeemed and all outstanding
   * tranche balances are returned. Industry standard: typically 10%.
   *
   * Set to `None` to disable clean-up call (default).
   */
  cleanup_call_decimal?: number | null;
  /**
   * Key dates.
   * Deal closing date (issuance).
   */
  closing_date: DateWire;
  /**
   * Optional correlation structure for stochastic modeling.
   */
  correlation_structure?: CorrelationStructure | null;
  /**
   * Collateral valuation rules for the OC tests: rating haircuts, the
   * value carried for defaulted collateral, the excess-CCC bucket and
   * discount obligations. `None` values performing collateral at par with
   * defaulted collateral at its modeled recovery. Attached to the template
   * waterfall by [`Self::create_waterfall`], and to a custom
   * [`Self::waterfall`] that carries no rules of its own.
   */
  coverage_rules?: CoverageRules | null;
  /**
   * Overcollateralization / interest-coverage tests evaluated each period.
   *
   * Each test names the tested class, its kind and level, and what a
   * failure does with the diverted interest. The synthesized template
   * places each test as a [`PaymentType::CoverageTest`] tier right after
   * the interest tier of its [`CoverageTestSpec::placement_tranche`]
   * (CLO/CBO: per-class interest tiers; ABS/RMBS/CMBS: after the single
   * interest tier, so only residual cash turbos). A custom
   * [`Self::waterfall`] receives them the same way. Only cash ranked below
   * the test position can be diverted. Empty (the default) means no
   * coverage tests run.
   */
  coverage_triggers?: CoverageTestSpec[];
  /**
   * Deal metadata (counterparties, identifiers).
   */
  deal_metadata?: Metadata;
  /**
   * Deal classification (ABS/CLO/CMBS/RMBS).
   */
  deal_type: DealType;
  /**
   * Default model specification.
   */
  default_spec?: DefaultModelSpec;
  /**
   * Optional roll-rate delinquency model with servicer advancing and loan
   * modification. Asset and rep-line pools only: the default model then
   * feeds the first delinquency bucket and only the roll out of the last
   * bucket charges off. See [`DelinquencyModel`].
   */
  delinquency?: DelinquencyModel | null;
  /**
   * Discount curve for valuation.
   */
  discount_curve_id: Id;
  /**
   * Senior transaction fees paid ahead of every note.
   *
   * `None` (the default) skips the fee tier. Use [`Self::with_standard_fees`]
   * to apply the deal-type calibration from `types/constants.rs`.
   */
  fees?: DealFees | null;
  /**
   * First payment date to tranches.
   */
  first_payment_date: DateWire;
  /**
   * Payment frequency for the structure.
   */
  frequency: Tenor;
  /**
   * Interest rate swaps settled through the waterfall: net receipts join
   * interest proceeds, net payments rank as senior or junior fees. See
   * [`HedgeSwap`].
   */
  hedge_swaps?: HedgeSwap[];
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Price at which the collateral is realized when the deal is called or
   * cleaned up, as a percent of par (`None` = par). The clean-up call is
   * only exercised when the liquidation proceeds, pending recoveries and
   * every cash account together cover the notes' claims.
   */
  liquidation_price_pct?: number | null;
  /**
   * How collateral losses reach the note balances.
   *
   * `None` (the default) selects the market convention for the deal type
   * via [`LossAllocationPolicy::default_for`]: realized-loss write-downs
   * for RMBS and CMBS, par-preserving balances for CLO/CBO/ABS/cards. Set
   * explicitly to override; see [`Self::effective_loss_allocation`].
   */
  loss_allocation?: LossAllocationPolicy | null;
  /**
   * When a collateral loss is booked: at default or when the defaulted
   * loan liquidates after the recovery lag.
   *
   * `None` (the default) selects the market convention for the deal type
   * via [`LossRecognition::default_for`]: at liquidation for RMBS and
   * CMBS, at default for CLO/CBO/ABS/cards. Set explicitly to override;
   * see [`Self::effective_loss_recognition`].
   */
  loss_recognition?: LossRecognition | null;
  /**
   * Market conditions impacting behavior.
   */
  market_conditions: MarketConditions;
  /**
   * Legal final maturity date.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Asset pool definition.
   */
  pool: AssetPool;
  /**
   * Prepayment model specification.
   */
  prepayment_spec?: PrepaymentModelSpec;
  /**
   * Whether the template waterfall pays senior fees and senior note
   * interest shortfalls from principal proceeds before any note is
   * redeemed (the CLO principal-waterfall convention).
   *
   * `None` (the default) follows the deal type: `true` for CLO/CBO,
   * `false` otherwise. Ignored by a custom [`Self::waterfall`], whose tiers
   * carry their own [`FundingSource`]; see
   * [`Waterfall::fund_senior_interest_from_principal`] and
   * [`Self::effective_principal_covers_senior_interest`].
   */
  principal_covers_senior_interest?: boolean | null;
  /**
   * Buyer settlement date for clean/dirty price and spread metrics.
   * `None` uses the valuation date. Cashflows payable on or before settlement
   * belong to the seller; model PV remains measured on the valuation date.
   */
  quote_settlement_date?: DateWire | null;
  /**
   * Recovery model specification.
   */
  recovery_spec?: RecoveryModelSpec;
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
   * `MarketCorrelated` recoveries move with the systematic factor (and
   * disperse per name), so a path with heavy defaults also recovers
   * less. `None` keeps recoveries constant at `recovery_spec.rate`.
   */
  stochastic_recovery_spec?: RecoverySpec | null;
  /**
   * Scheduled lender draws on notes after closing, ascending by date
   * ([`TrancheDraw`]); empty for a fully funded structure.
   */
  tranche_draws?: TrancheDraw[];
  /**
   * Re-advance one note each revolving period up to its commitment and the
   * borrowing base ([`TrancheReadvance`]); `None` for no re-advances.
   */
  tranche_readvance?: TrancheReadvance | null;
  /**
   * Tranche structure.
   */
  tranches: TrancheStructure;
  /**
   * Custom payment waterfall used verbatim for pricing.
   *
   * `None` (the default) synthesizes the canonical sequential template from
   * the tranche structure ([`Waterfall::standard_sequential`]) plus any
   * [`Self::fees`]. When set, this waterfall is authoritative:
   * [`Self::create_waterfall`] returns it (with deal-level
   * [`Self::coverage_triggers`] appended) and no template is synthesized.
   * [`Self::waterfall_rules`] overlays (AFC, step-down, shifting interest,
   * controlled accumulation) still apply — they rewrite tiers generically by
   * `payment_type`, so they compose with custom structures.
   *
   * The waterfall also **defines each tranche's interest claim** (not just
   * cash allocation): an uncapped `TrancheInterest` recipient owes the full
   * coupon accrual, a `CappedTrancheInterest` recipient owes the capped
   * coupon (the capped-off portion is never owed and never defers), and a
   * debt tranche with **no** interest recipient owes nothing (a
   * principal-only class). Equity is exempt: its interest/principal split
   * is a reporting convention driven by the tranche's metadata coupon.
   *
   * Constraints, enforced by `validate_invariants` and at pricing time so
   * every construction path gets identical errors:
   * - every tranche referenced by a tier recipient or coverage trigger must
   *   exist in `tranches`, and tranche-keyed recipients must not target an
   *   equity tranche (the engine records equity flows under
   *   [`RecipientType::Equity`], paid via `ResidualCash`);
   * - at most one interest-type recipient may name a given tranche (the
   *   claim definition must be unambiguous);
   * - `fees` must be `None` — senior fees are expressed as *leading*
   *   [`PaymentType::Fee`] tiers of the custom waterfall, which then feed
   *   the IC numerator and excess-spread/reserve sizing exactly like
   *   template fees (fee tiers ranked below note interest are junior fees
   *   and are deliberately not netted as senior claims);
   * - the waterfall's `currency` must match the pool currency.
   */
  waterfall?: Waterfall | null;
  /**
   * Declarative waterfall rules (available-funds caps, etc.) layered onto the
   * base waterfall each period by the simulation engine. `None` reproduces the base
   * waterfall exactly.
   */
  waterfall_rules?: WaterfallRules | null;
}
/**
 * Assumed optional redemption on a date at a price.
 */
export interface CallAssumption {
  /**
   * For a deal-scope call: also redeem on the first payment date at or
   * after this many months past an early-amortization event, when that
   * comes before `date` (a facility's term-out clock starting at the
   * trigger). `None` keeps the scheduled date only.
   */
  after_early_amortization_months?: number | null;
  /**
   * Earliest redemption date; the call settles on the first payment date
   * at or after it.
   */
  date: DateWire;
  /**
   * Redemption price as a percent of the notes' current balance
   * (`100.0` = par; above par the premium is paid as interest, below par
   * the shortfall is a principal write-down).
   */
  price_pct: number;
  /**
   * Whole deal or a single class.
   */
  scope: CallScope;
}
/**
 * Collateral valuation rules for the OC tests: rating haircuts, the value
 * carried for defaulted collateral, the excess-CCC bucket and discount
 * obligations (CLO indenture conventions). Percentages are percent values
 * (`7.5` = 7.5%); haircuts are decimal fractions.
 */
export interface CoverageRules {
  /**
   * Advance rates and concentration limits evaluated by
   * `CoverageTestType::BorrowingBase` tests; `None` makes such a test a
   * validation error.
   */
  borrowing_base?: BorrowingBaseRules | null;
  /**
   * Excess-CCC bucket: collateral rated CCC+ and below beyond
   * `threshold_pct` of the performing pool is carried at market value or
   * excluded.
   */
  ccc_bucket?: CccBucketRule | null;
  /**
   * Value carried for defaulted collateral whose recovery cash has not yet
   * arrived.
   */
  defaulted_valuation?: DefaultedValuation;
  /**
   * Discount obligations: collateral bought below `price_threshold_pct` of
   * par is carried at its purchase price.
   */
  discount_obligation?: DiscountObligationRule | null;
  /**
   * Haircut applied to the par of performing collateral by rating bucket,
   * as a decimal fraction (`0.5` carries the asset at half par). Ratings
   * are looked up by their letter bucket (`B+`, `B` and `B-` all read the
   * `B` entry, see `CreditRating::bucket`). An `NR` entry applies to
   * unrated asset rows supplied by the caller; reinvestment purchases and
   * materialized instrument collateral are unrated by construction and
   * stay at par. Empty (the indenture par-value convention) by default.
   */
  rating_haircuts?: {
    [k: string]: number;
  };
}
/**
 * Excess-CCC bucket rule.
 */
export interface CccBucketRule {
  /**
   * `true` carries the excess at the assets' `market_price_pct` (assets
   * without a price stay at par); `false` excludes the excess entirely.
   */
  carry_at_market_value: boolean;
  /**
   * Share of the performing pool, in percent, that CCC+ and lower rated
   * collateral may occupy at par (`7.5` = 7.5%).
   */
  threshold_pct: number;
}
/**
 * Discount-obligation rule.
 */
export interface DiscountObligationRule {
  /**
   * Purchase price, in percent of par, below which an asset is a discount
   * obligation carried at its purchase price (`80.0` = 80% of par).
   */
  price_threshold_pct: number;
}
/**
 * One coverage test at a position in the waterfall.
 *
 * The ratio is computed on the period's collateral and note balances
 * (overcollateralization: collateral value over the tested class and every
 * class senior to it; interest coverage: interest collections net of senior
 * fees over the interest due to the same classes); the *position* of the
 * tier that carries the test decides which cash a failure can divert.
 */
export interface CoverageTestSpec {
  /**
   * What a failure does with the diverted interest.
   */
  action?: CoverageTestAction;
  /**
   * Cap on what a failure diverts, as a percent of the interest remaining
   * at the test tier (`50.0` diverts at most half); `None` diverts up to
   * the cure amount.
   */
  divert_pct?: number | null;
  /**
   * Unique test identifier, reported in `WaterfallDistribution::coverage_tests`
   * (`OC_<tranche>` / `IC_<tranche>` by convention).
   */
  id: string;
  /**
   * Overcollateralization or interest coverage.
   */
  kind: CoverageTestType;
  /**
   * Template placement of the test tier; `None` places it after the
   * tested tranche's own interest tier. Used only when the deal
   * synthesizes its waterfall; a custom waterfall places test tiers
   * explicitly.
   */
  placement?: CoveragePlacement | null;
  /**
   * Tested class; the ratio covers this class and every class senior to it.
   */
  tranche_id: string;
  /**
   * Minimum ratio that passes (1.20 means 120%).
   */
  trigger_level: number;
}
/**
 * Deal metadata (counterparties and identifiers).
 */
export interface Metadata {
  /**
   * Manager identifier (for CLO).
   */
  manager_id?: string | null;
  /**
   * Master servicer identifier (for CMBS/RMBS).
   */
  master_servicer_id?: string | null;
  /**
   * Servicer identifier (for ABS/RMBS/CMBS).
   */
  servicer_id?: string | null;
  /**
   * Special servicer identifier (for CMBS).
   */
  special_servicer_id?: string | null;
  /**
   * Trustee identifier (for ABS).
   */
  trustee_id?: string | null;
}
/**
 * An interest rate swap the deal pays and receives through its waterfall.
 */
export interface HedgeSwap {
  /**
   * Notional the flows track each period.
   */
  notional: SwapNotional;
  /**
   * Fee tier the net payments rank in.
   */
  priority: SwapPriority;
  /**
   * The swap; its `side` is the deal's side (`Pay` pays fixed and
   * receives floating), and its notional currency must be the deal's.
   */
  swap: InterestRateSwap;
}
/**
 * Market conditions that affect prepayment behavior.
 */
export interface MarketConditions {
  /**
   * Finite annual decimal refinancing rate for Richard-Roll incentives; may be negative.
   */
  refi_rate: number;
}
/**
 * A scheduled increase of one note's balance: the lender advances `amount`
 * into the deal on the first payment date at or after `date`; the cash
 * joins principal proceeds (recycled while the deal revolves).
 */
export interface TrancheDraw {
  /**
   * Amount advanced, in the deal currency.
   */
  amount: Money;
  /**
   * Earliest draw date; applied on the first payment date at or after it.
   */
  date: DateWire;
  /**
   * Id of the note drawn.
   */
  tranche_id: string;
}
/**
 * Re-advance one note each revolving period up to its commitment and the
 * borrowing base (`coverage_rules.borrowing_base` on the live collateral):
 * the draw is `max(0, min(commitment, borrowing base) − balance)`.
 */
export interface TrancheReadvance {
  /**
   * Commitment the note's balance may be drawn up to, in the deal currency.
   */
  commitment: Money;
  /**
   * Id of the note re-advanced.
   */
  tranche_id: string;
}
/**
 * Collection of tranches forming the capital structure
 */
export interface TrancheStructure {
  /**
   * Ordered tranches (typically sorted by payment priority)
   */
  tranches: Tranche[];
}
/**
 * Structured credit tranche with attachment/detachment points
 */
export interface Tranche {
  /**
   * Lower structural boundary as a percent of the capital structure
   * (`0.0` for the first-loss class). `None` until
   * [`TrancheStructure::new`] derives it from the balance shares in
   * payment-priority order; a declared value must match that share
   * within the structure's thickness tolerance.
   */
  attach_pct?: number | null;
  /**
   * Attributes for scenario selection
   */
  attributes: Attributes;
  /**
   * Interest specification
   */
  coupon: RateSpec;
  /**
   * Current outstanding balance (after amortization and losses)
   */
  current_balance: Money;
  /**
   * Day count convention for interest accrual
   */
  day_count: DayCount;
  /**
   * Accumulated deferred interest (if payment has been deferred)
   */
  deferred_interest: Money;
  /**
   * Upper structural boundary as a percent of the capital structure
   * (`100.0` for the most senior class); derived like
   * [`Self::attach_pct`](field@Self::attach_pct) when `None`.
   */
  detach_pct?: number | null;
  /**
   * Payment characteristics
   */
  frequency: Tenor;
  /**
   * Interest coverage trigger specification
   */
  ic_trigger?: CoverageTrigger | null;
  /**
   * Unique tranche identifier
   */
  id: Id;
  /**
   * Legal final maturity date
   */
  maturity: DateWire;
  /**
   * Whether the coupon is a non-deferrable claim the template pays from
   * principal proceeds when interest proceeds fall short (and the deal's
   * `principal_covers_senior_interest` allows it). `None` follows the
   * seniority convention: senior notes are non-deferrable, every other
   * class defers.
   */
  non_deferrable?: boolean | null;
  /**
   * Coverage test triggers
   */
  oc_trigger?: CoverageTrigger | null;
  /**
   * Size and balances
   */
  original_balance: Money;
  /**
   * Whether interest shortfalls capitalize into tranche balance (PIK accretion).
   *
   * When `true`, unpaid interest is added to the outstanding tranche balance
   * and accrues interest in subsequent periods (payment-in-kind).
   * When `false` (default for debt tranches), shortfalls are tracked but do
   * NOT increase the balance, matching standard CLO/ABS indenture treatment
   * where shortfalls are paid from future interest collections.
   */
  pik_enabled?: boolean;
  /**
   * Credit rating (if rated by agencies)
   */
  rating?: CreditRating | null;
  /**
   * Tranche characteristics
   */
  seniority: TrancheSeniority;
}
/**
 * Coverage-test trigger specification for a tranche or deal.
 */
export interface CoverageTrigger {
  /**
   * Date on which the breach was recorded, if one has occurred.
   */
  breach_date?: DateWire | null;
  /**
   * Consequence applied while the trigger is breached.
   */
  consequence: TriggerConsequence;
  /**
   * Optional higher coverage ratio required to cure a breach.
   */
  cure_level?: number | null;
  /**
   * Breach threshold, expressed as a coverage ratio (1.20 means 120%).
   */
  trigger_level: number;
}
/**
 * Main waterfall engine with tier-based distribution
 */
export interface Waterfall {
  /**
   * Collateral valuation rules for the OC tests; `None` values collateral
   * at par with defaulted assets at recovery.
   */
  coverage_rules?: CoverageRules | null;
  /**
   * Base currency
   */
  currency: Currency;
  /**
   * Ordered payment tiers, including [`PaymentType::CoverageTest`] positions
   */
  tiers: WaterfallTier[];
}
/**
 * Waterfall tier: a payment step with recipients, or a coverage-test
 * position ([`PaymentType::CoverageTest`]) carrying `tests` and no recipients.
 */
export interface WaterfallTier {
  /**
   * How to allocate within tier
   */
  allocation_mode: AllocationMode;
  /**
   * Collection account(s) this tier draws on; `None` uses
   * [`FundingSource::default_for`] the tier's `payment_type`. See
   * [`Self::effective_funding`].
   */
  funding?: FundingSource | null;
  /**
   * Unique tier identifier
   */
  id: string;
  /**
   * Payment type classification
   */
  payment_type: PaymentType;
  /**
   * Priority order (lower = higher priority)
   */
  priority: number;
  /**
   * Recipients in this tier (empty for a coverage-test tier)
   */
  recipients: Recipient[];
  /**
   * Coverage tests evaluated at this position (only for
   * [`PaymentType::CoverageTest`] tiers; empty otherwise). Every test in
   * one tier shares the same [`CoverageTestAction`].
   */
  tests?: CoverageTestSpec[];
}
/**
 * Individual payment recipient within a tier
 */
export interface Recipient {
  /**
   * How to calculate payment amount
   */
  calculation: PaymentCalculation;
  /**
   * Unique identifier
   */
  id: string;
  /**
   * Recipient type
   */
  recipient_type: RecipientType;
  /**
   * Weight for pro-rata distribution (None = equal weight)
   */
  weight?: number | null;
}
/**
 * Declarative, additively-applied waterfall rules layered onto a deal's base
 * waterfall.
 *
 * Each sub-spec is optional; when none are present the resolved waterfall is
 * identical to the base waterfall. The simulation engine applies them to
 * each period's copy of the waterfall.
 */
export interface WaterfallRules {
  /**
   * Available-funds / net-WAC cap on named tranches' interest.
   */
  afc?: AfcSpec | null;
  /**
   * Controlled accumulation: accumulate principal into a funding account and
   * repay the investor as a bullet at the accumulation end.
   */
  controlled_accumulation?: ControlledAccumulationSpec | null;
  /**
   * Early amortization: end a revolving period early on a performance breach
   * (master-trust style), switching the deal into amortization.
   */
  early_amortization?: EarlyAmortizationSpec | null;
  /**
   * Excess-spread (spread-account) capture and draw.
   */
  excess_spread?: ExcessSpreadSpec | null;
  /**
   * Reserve account target, replenishment, excess release and final
   * principal cover.
   */
  reserve?: ReserveAccountSpec | null;
  /**
   * Shifting interest: senior receives a scheduled (declining) share of
   * principal. Mutually exclusive with `step_down` (both govern principal
   * allocation); `shifting_interest` takes precedence when both are set.
   */
  shifting_interest?: ShiftingInterestSpec | null;
  /**
   * Step-down: switch principal allocation to pro-rata after a date when the
   * step-down trigger passes.
   */
  step_down?: StepDownSpec | null;
  /**
   * Targeted-overcollateralization amortization: notes are paid down each
   * period to the amount that holds the pool's overcollateralization at
   * the target, with the excess released to the residual holder.
   */
  target_oc?: TargetOcSpec | null;
}
/**
 * Controlled-accumulation specification for revolving (master-trust) deals.
 *
 * Between `start_date` and `bullet_date` the deal is in its controlled-
 * accumulation period: collected pool principal is held in a principal funding
 * account (investor balances stay flat, no pass-through paydown) rather than
 * recycled or distributed. At the first payment date on or after `bullet_date`
 * the entire account is released into the waterfall as a single bullet
 * principal payment. Accumulation is suspended while a revolving/reinvestment
 * period is still active (which recycles principal) and on early amortization
 * (which pays principal down immediately).
 *
 * `start_date` is typically the revolving-period end and `bullet_date` the
 * note's expected maturity (and at/before the legal final maturity, so the
 * release occurs before the deal winds down). If the deal terminates before
 * the bullet date (cleanup call, pool exhaustion, or a bullet date beyond the
 * last payment), any residual funding-account balance is swept to the
 * outstanding tranches senior-first at deal end, so accumulated principal is
 * never stranded.
 */
export interface ControlledAccumulationSpec {
  /**
   * Date the accumulated funding account is released as a bullet payment.
   */
  bullet_date: DateWire;
  /**
   * First date principal is accumulated into the funding account.
   */
  start: DateWire;
}
/**
 * Early-amortization specification for revolving (master-trust) deals.
 *
 * While a deal's reinvestment/revolving period is active, principal is recycled
 * and the investor (tranche) balances are held flat. If cumulative losses reach
 * `max_cumulative_loss` or the trailing excess spread falls below
 * `min_excess_spread_3m`, an early-amortization event is triggered: the
 * revolving period ends immediately and the deal begins paying principal down
 * (amortizing) even before its scheduled revolving-period end.
 */
export interface EarlyAmortizationSpec {
  /**
   * Cumulative-loss fraction (decimal, of the original pool balance) at or
   * above which the revolving period ends early and amortization begins.
   * `None` disables the loss test.
   */
  max_cumulative_loss?: number | null;
  /**
   * Annualized excess spread (decimal of the opening pool balance: pool
   * interest less debt coupons due, fees paid and net charge-offs) whose
   * three-period trailing average, once it falls below this floor, ends the
   * revolving period for good. `None` disables the excess-spread test.
   */
  min_excess_spread_3m?: number | null;
}
/**
 * Excess-spread / spread-account specification.
 *
 * Each period the account captures residual interest (that would otherwise be
 * distributed to equity) up to `target_balance`, and draws down to cover debt
 * tranche interest shortfalls — providing credit enhancement from excess
 * spread. At termination it pays deferred debt coupons; a breached loss trap
 * then applies remaining interest to debt principal before releasing the
 * surplus to the residual holder.
 */
export interface ExcessSpreadSpec {
  /**
   * Target funded balance of the spread account (currency units).
   */
  target_balance: Money;
  /**
   * Optional cumulative-loss fraction (decimal, e.g. `0.05` = 5% of the
   * original pool) at or above which terminal spread-account cash repays
   * debt principal after deferred coupons. Any surplus reaches the residual
   * holder. `None` releases surplus after deferred coupons without this
   * interest-to-principal transfer.
   */
  trap_loss_decimal?: number | null;
}
/**
 * Deal reserve account rules for the template waterfall.
 *
 * The account starts at `AssetPool::reserve_account`. Every period the
 * target is resolved from the live pool; a `ReserveReplenishment` recipient
 * after the last note coupon and the junior fees tops the account up from
 * interest proceeds (`replenish`), the balance above the target is released
 * into the waterfall's interest proceeds (`release_excess`), and the account
 * covers senior fees and note coupons whenever interest proceeds fall short.
 * At legal final the balance retires note principal by priority
 * (`covers_principal_at_final`) or goes straight to the residual holder.
 */
export interface ReserveAccountSpec {
  /**
   * At legal final, apply the balance to unpaid note principal by
   * priority before the residual holder. Defaults to `true`; `false`
   * releases it to the residual holder.
   */
  covers_principal_at_final?: boolean;
  /**
   * Release any balance above the target into the period's interest
   * proceeds. Defaults to `true`.
   */
  release_excess?: boolean;
  /**
   * Top the account up from interest proceeds after the note coupons and
   * junior fees. Defaults to `true`.
   */
  replenish?: boolean;
  /**
   * Required balance, re-evaluated every period.
   */
  target: ReserveTarget;
}
/**
 * Shifting-interest principal allocation (non-agency senior/sub RMBS).
 *
 * Scheduled principal is always paid pro-rata by current balance; the
 * schedule governs *unscheduled* principal (prepayments and recoveries).
 * Under [`ShiftMode::ShiftOfSubordinate`] (the default) each step is the
 * fraction of the subordinates' pro-rata share that shifts to the senior:
 * `1.0` is the full lockout, later steps (`0.7`, `0.6`, ...) release the
 * subordinates' share progressively, `0.0` is pro-rata. Under
 * [`ShiftMode::SeniorShare`] each step is the senior's share of unscheduled
 * principal directly. While any of `triggers` fails the shift reverts to the
 * full lockout regardless of the schedule.
 */
export interface ShiftingInterestSpec {
  /**
   * How the schedule values are read; `ShiftOfSubordinate` by default.
   */
  mode?: ShiftMode;
  /**
   * Schedule ascending by `months_from_closing`; each step's `senior_decimal`
   * is read per `mode`.
   */
  schedule: ShiftingInterestStep[];
  /**
   * Id of the senior tranche that receives the shifted principal.
   */
  senior_id: string;
  /**
   * Performance tests that must all pass for the schedule to apply; while
   * any fails the senior takes every unscheduled dollar (lockout).
   */
  triggers?: StepDownTrigger[];
}
/**
 * One step of a shifting-interest schedule: the senior's share of principal
 * from `months_from_closing` onward (until the next step).
 */
export interface ShiftingInterestStep {
  /**
   * Months from closing at which this senior share takes effect.
   */
  months_from_closing: number;
  /**
   * Senior share of principal (decimal, `1.0` = 100% lockout) from this step.
   */
  senior_decimal: number;
}
/**
 * Step-down specification for senior/subordinate principal allocation.
 *
 * Principal is paid sequentially (senior first) until the deal seasons past
 * `step_down_date`; from then on, *if* every configured [`StepDownTrigger`]
 * passes, principal switches to pro-rata across the debt tranches, releasing
 * subordination to the juniors. While any trigger is breached the deal reverts
 * to sequential, so the switch is re-evaluated every period (non-sticky). An
 * empty `triggers` list steps down purely on the date.
 */
export interface StepDownSpec {
  /**
   * Earliest date principal may switch to pro-rata.
   */
  step_down_date: DateWire;
  /**
   * Performance triggers; all must pass for the step-down to take effect.
   */
  triggers: StepDownTrigger[];
}
/**
 * Targeted overcollateralization amortization (auto and consumer ABS).
 *
 * Each period the notes are paid down to the amount that leaves the pool's
 * overcollateralization (`pool − notes`) at the target: the larger of
 * `fraction_of_current` of the pool balance after the period's collections and
 * `floor_fraction_of_original` of the cut-off balance. The required principal
 * distribution is `max(0, notes − max(pool − target, 0))`, paid to the
 * notes by priority from interest proceeds first and principal proceeds
 * for the rest; the collections above it are released to the residual
 * holder.
 */
export interface TargetOcSpec {
  /**
   * Floor on the target as a decimal fraction of the original (cut-off)
   * pool balance; `0.0` for no floor.
   */
  floor_fraction_of_original?: number;
  /**
   * Target overcollateralization as a decimal fraction of the current
   * pool balance (after the period's collections).
   */
  fraction_of_current: number;
}
/**
 * An independently held note priced through its originating deal's waterfall.
 */
export interface StructuredCreditTranche {
  deal: StructuredCredit;
  id: Id;
  tranche_id: string;
}
/**
 * Levered real estate equity = unlevered asset + financing.
 *
 * Value convention:
 * - `PV_equity = PV_asset - PV_financing` (financing valued from lender perspective).
 *
 * Return/coverage metrics are computed from a simplified equity cashflow schedule:
 * - Initial outflow: `-(purchase_price + Σ acquisition_costs)` at `as_of`
 * - Financing funding legs on/after `as_of` are included as equity inflows
 * - Interim equity CFs: `(NOI - CapEx) - debt_service_cash`
 * - Exit: `(sale_proceeds - financing_payoff)` at the asset horizon (`asset.sale_date`, else the last NOI date)
 */
export interface LeveredRealEstateEquity {
  /**
   * Underlying unlevered asset.
   */
  asset: RealEstateAsset;
  /**
   * Attributes for tagging and scenarios.
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Currency (must match asset currency; financing PV is validated at valuation time).
   */
  currency: Currency;
  /**
   * Supported borrower liabilities, valued from the lender perspective and
   * netted from asset PV.
   */
  financing?: RealEstateFinancing[];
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
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
}
/**
 * Priceable composite instrument containing an unresolved policy and resolved state.
 *
 * Valuation and risk use the current `spec` and `state` exactly as stored.
 * Call [`Self::rebalance`] to obtain a distinct instrument with newly resolved
 * quantities. Direct field edits must preserve the specification/state invariants.
 */
export interface CompositeInstrument {
  /**
   * Instrument-owned pricing inputs.
   *
   * A composite has no pricing model of its own, so this must stay empty;
   * set quotes and model inputs on each leg instead.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   *
   * Also applied to every leg as defaults: a leg's own setting wins, and
   * `bump_config.adaptive_bumps` is enabled on a leg when either sets it.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   *
   * Applied to the composite value after leg aggregation.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Economic definition and future rebalance policy.
   */
  spec: CompositeSpec;
  /**
   * Frozen quantities used for every valuation until explicit rebalance.
   */
  state: CompositeState;
}
/**
 * Unresolved composite definition and rebalance policy.
 */
export interface CompositeSpec {
  /**
   * Scenario-selection and reporting metadata.
   */
  attributes: Attributes;
  /**
   * Positive return denominator per composite unit.
   */
  capital: Money;
  /**
   * Ordered market FX direction for whole-composite FX01.
   */
  fx01_pair?: FxPair | null;
  /**
   * Stable composite instrument identifier.
   */
  id: Id;
  /**
   * Self-contained underlying instrument definitions.
   */
  legs: CompositeLegSpec[];
  /**
   * Dates on which explicit dynamic resolution becomes eligible.
   */
  rebalance_rule: RebalanceRule;
  /**
   * Currency in which value, P&L, additive risk, and capital are reported.
   */
  reporting_currency: Currency;
  /**
   * Rule used to resolve quantities at initialization and rebalance.
   */
  weighting_method: WeightingMethod;
}
/**
 * FX pair identifier using base/quote currency ordering.
 */
export interface FxPair {
  /**
   * Base currency (numerator).
   */
  base: Currency;
  /**
   * Quote currency (denominator).
   */
  quote: Currency;
}
/**
 * One self-contained leg in a composite specification.
 */
export interface CompositeLegSpec {
  /**
   * Canonical typed definition of the underlying instrument.
   */
  instrument: InstrumentJson;
  /**
   * Stable identifier of the embedded instrument; must equal `instrument.id()`.
   */
  instrument_id: Id;
  /**
   * Signed leg score: the resolved unit quantity under
   * [`WeightingMethod::FixedQuantity`] and a scale-free signed target score
   * that every dynamic method normalizes.
   */
  score: number;
}
/**
 * Expression AST for structural DAG planning.
 *
 * Deserialization is strict (`deny_unknown_fields`): unknown fields on
 * inbound payloads are rejected rather than silently ignored.
 */
export interface Expr {
  /**
   * The actual expression node.
   */
  node: ExprNode;
}
/**
 * Immutable holdings state used by pricing, risk, scenarios, and history.
 */
export interface CompositeState {
  /**
   * Date from which the resolved quantities are effective.
   */
  effective_date: DateWire;
  /**
   * Resolved top-level quantities in specification order.
   */
  resolved_legs: ResolvedCompositeLeg[];
  /**
   * Finite scalar inputs retained for rebalance audit and reproducibility.
   */
  weighting_inputs: {
    [k: string]: number;
  };
}
/**
 * Immutable resolved quantity for one top-level composite leg.
 */
export interface ResolvedCompositeLeg {
  /**
   * Identifier of the corresponding leg specification.
   */
  instrument_id: Id;
  /**
   * Signed quantity held from the state's effective date until the next rebalance.
   */
  quantity: number;
}
/**
 * Complete serializable state of a MarketContext.
 *
 * Provides a stable, versioned snapshot of all market data that can be
 * persisted to JSON and reconstructed deterministically.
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
 * One gross cash distribution per entitled share on its schedule's share basis.
 */
export interface DividendEvent {
  amount: Money;
  event_id: string;
  ex_date: DateWire;
  pay_date: DateWire;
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
 * Configuration for Taylor-based P&L attribution.
 */
export interface TaylorAttributionConfig {
  /**
   * Credit spread bump size for CS01 computation (basis points).
   */
  credit_spread_bump_bp?: number;
  /**
   * Include second-order (gamma/convexity) terms.
   */
  include_gamma?: boolean;
  /**
   * Rate bump size for DV01 computation (basis points).
   */
  rate_bump_bp?: number;
  /**
   * Vol bump size for vega computation (absolute vol points, e.g. 0.01 = 1%).
   */
  vol_bump?: number;
}
/**
 * Shared market snapshots, dates, method and options for a batch of instruments
 */
export interface AttributionInputs {
  /**
   * Valuation date at T₀
   */
  as_of_t0: DateWire;
  /**
   * Valuation date at T₁
   */
  as_of_t1: DateWire;
  /**
   * Detail/payload options for `credit_factor_detail`. Inert when
   * `credit_factor_model` is `None`.
   */
  credit_factor_detail_options?: CreditFactorDetailOptions;
  /**
   * Optional calibrated credit factor model. When present (and the
   * instrument has a recognizable issuer + credit-curve exposure), the
   * returned `PnlAttribution` carries a `credit_factor_detail` field with
   * generic / per-level / adder P&L additively decomposing
   * `credit_curves_pnl`. Parallel and waterfall populate the detail via
   * the reprice cascade; metrics-based and Taylor back-solve it after
   * the linear decomposition.
   */
  credit_factor_model?: CreditFactorModel | null;
  /**
   * Controls whether attribution's per-factor repricings run in parallel.
   *
   * Defaults to [`ExecutionPolicy::Serial`] when omitted. Opt into
   * [`ExecutionPolicy::Parallel`] only when the caller is not already
   * parallelizing an outer portfolio or batch loop.
   */
  execution_policy?: ExecutionPolicy | null;
  /**
   * Option to compute all 36 cross-factor pairs when enabled
   */
  full_cross_attribution?: boolean;
  /**
   * Market context at T₀
   */
  market_t0: MarketContextState;
  /**
   * Market context at T₁
   */
  market_t1: MarketContextState;
  /**
   * Attribution methodology
   */
  method: AttributionMethod;
  /**
   * Metrics to compute for metrics-based attribution (optional).
   * If not provided, a default set will be used.
   */
  metrics?: string[] | null;
  /**
   * Optional model parameters at T₀ (for attributing parameter changes)
   */
  model_params_t0?: ModelParamsSnapshot | null;
  /**
   * Rate bump size in basis points for sensitivities
   */
  rate_bump_bp?: number | null;
  /**
   * Rounding scale override (number of decimal places) for the pricing
   * currency and, when set, `target_currency`.
   */
  rounding_scale?: number | null;
  /**
   * Strict validation mode, for every method. When omitted, official
   * spec/execution reports default to `true`: an attribution flagged
   * invalid (a factor that could not be priced or measured) is returned as
   * an error instead of a result whose residual absorbed the failure. Set
   * to `false` only for diagnostic runs that must complete with a
   * soft-failed factor.
   */
  strict_validation?: boolean | null;
  /**
   * Optional reporting currency for the attribution output.
   *
   * When supplied and different from the instrument's native pricing
   * currency, the per-instrument attribution is computed in native
   * currency and then translated to `target_currency` via
   * [`crate::translate_to_target_currency`]. The translation:
   *
   * - converts every aggregate factor amount at `market_t1`'s FX,
   * - emits a new `fx_translation_pnl` field that captures the FX move
   *   applied to the opening position (`val_t0 × ΔFX`),
   * - stamps `meta.fx_policy.target_currency` so downstream consumers know the
   *   report is in a non-native currency.
   *
   * When `None` (the default), the attribution stays in
   * `val_t1.currency()`.
   */
  target_currency?: Currency | null;
  /**
   * Absolute tolerance for residual validation (optional)
   */
  tolerance_abs?: number | null;
  /**
   * Percentage tolerance for residual validation (optional)
   */
  tolerance_pct?: number | null;
}
/**
 * Attribution metadata.
 *
 * Records methodology, dates, repricing count, and residual statistics.
 */
export interface AttributionMeta {
  /**
   * Execution policy the attribution ran under (workspace
   * policy-visibility invariant: results stamp the parallel flag).
   * `None` for methods without a policy knob (metrics-based).
   */
  execution_policy?: ExecutionPolicy | null;
  /**
   * FX policy metadata (if FX conversions were applied).
   */
  fx_policy?: FxPolicyMeta | null;
  /**
   * Instrument identifier.
   */
  instrument_id: string;
  /**
   * Attribution method used.
   */
  method: AttributionMethod;
  /**
   * Diagnostic notes and warnings.
   */
  notes: string[];
  /**
   * Number of top-level valuation calls, including attempted carry-helper
   * metric, flat-yield and funding valuations. Internal risk-metric bump
   * valuations are not counted separately.
   */
  num_repricings: number;
  /**
   * Residual as a percentage of total P&L (`25.0` = 25%). `None` when
   * total P&L is effectively zero under the rounding context, so the
   * share is undefined (the absolute residual still applies), or when the
   * residual could not be computed.
   */
  residual_pct?: number | null;
  /**
   * Rounding context used for calculations.
   */
  rounding: RoundingContext;
  /**
   * Start date (T₀).
   */
  t0: DateWire;
  /**
   * End date (T₁).
   */
  t1: DateWire;
  /**
   * Absolute tolerance for residual validation, in the currency of
   * `total_pnl`; finite and non-negative.
   */
  tolerance_abs: number;
  /**
   * Relative tolerance for residual validation in **percent** of
   * `|total_pnl|` (`0.1` means 0.1%); finite and non-negative.
   */
  tolerance_pct: number;
}
/**
 * Metadata describing the policy applied by the provider.
 *
 * Attach [`FxPolicyMeta`] to valuation results so auditors can understand how
 * FX conversions were sourced.
 */
export interface FxPolicyMeta {
  /**
   * Free-form provenance or audit notes supplied by the provider.
   */
  notes: string;
  /**
   * Strategy the provider actually applied or was instructed to apply.
   */
  strategy: FxConversionPolicy;
  /**
   * Optional target currency stamped onto the resulting valuation.
   */
  target_currency?: Currency | null;
}
/**
 * Snapshot of active rounding settings used for result stamping.
 *
 * Instances are produced from a [`FinstackConfig`] via `RoundingContext::from` and persisted
 * alongside valuation results.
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
  /**
   * Tolerance settings snapshot for floating-point comparisons.
   */
  tolerances?: ToleranceConfig;
  /**
   * Schema version for forward compatibility.
   */
  version: number;
  [k: string]: unknown;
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
 * Shared valuation dates, attribution method and options when native markets are supplied separately
 */
export interface AttributionOptions {
  /**
   * Valuation date at T₀
   */
  as_of_t0: DateWire;
  /**
   * Valuation date at T₁
   */
  as_of_t1: DateWire;
  /**
   * Detail/payload options for `credit_factor_detail`. Inert when
   * `credit_factor_model` is `None`.
   */
  credit_factor_detail_options?: CreditFactorDetailOptions;
  /**
   * Optional calibrated credit factor model. When present (and the
   * instrument has a recognizable issuer + credit-curve exposure), the
   * returned `PnlAttribution` carries a `credit_factor_detail` field with
   * generic / per-level / adder P&L additively decomposing
   * `credit_curves_pnl`. Parallel and waterfall populate the detail via
   * the reprice cascade; metrics-based and Taylor back-solve it after
   * the linear decomposition.
   */
  credit_factor_model?: CreditFactorModel | null;
  /**
   * Controls whether attribution's per-factor repricings run in parallel.
   *
   * Defaults to [`ExecutionPolicy::Serial`] when omitted. Opt into
   * [`ExecutionPolicy::Parallel`] only when the caller is not already
   * parallelizing an outer portfolio or batch loop.
   */
  execution_policy?: ExecutionPolicy | null;
  /**
   * Option to compute all 36 cross-factor pairs when enabled
   */
  full_cross_attribution?: boolean;
  /**
   * Attribution methodology
   */
  method: AttributionMethod;
  /**
   * Metrics to compute for metrics-based attribution (optional).
   * If not provided, a default set will be used.
   */
  metrics?: string[] | null;
  /**
   * Optional model parameters at T₀ (for attributing parameter changes)
   */
  model_params_t0?: ModelParamsSnapshot | null;
  /**
   * Rate bump size in basis points for sensitivities
   */
  rate_bump_bp?: number | null;
  /**
   * Rounding scale override (number of decimal places) for the pricing
   * currency and, when set, `target_currency`.
   */
  rounding_scale?: number | null;
  /**
   * Strict validation mode, for every method. When omitted, official
   * spec/execution reports default to `true`: an attribution flagged
   * invalid (a factor that could not be priced or measured) is returned as
   * an error instead of a result whose residual absorbed the failure. Set
   * to `false` only for diagnostic runs that must complete with a
   * soft-failed factor.
   */
  strict_validation?: boolean | null;
  /**
   * Optional reporting currency for the attribution output.
   *
   * When supplied and different from the instrument's native pricing
   * currency, the per-instrument attribution is computed in native
   * currency and then translated to `target_currency` via
   * [`crate::translate_to_target_currency`]. The translation:
   *
   * - converts every aggregate factor amount at `market_t1`'s FX,
   * - emits a new `fx_translation_pnl` field that captures the FX move
   *   applied to the opening position (`val_t0 × ΔFX`),
   * - stamps `meta.fx_policy.target_currency` so downstream consumers know the
   *   report is in a non-native currency.
   *
   * When `None` (the default), the attribution stays in
   * `val_t1.currency()`.
   */
  target_currency?: Currency | null;
  /**
   * Absolute tolerance for residual validation (optional)
   */
  tolerance_abs?: number | null;
  /**
   * Percentage tolerance for residual validation (optional)
   */
  tolerance_pct?: number | null;
}
/**
 * Complete attribution result with P&L attribution and metadata.
 */
export interface AttributionResult {
  /**
   * P&L attribution with factor decomposition
   */
  attribution: PnlAttribution;
  /**
   * Results metadata (timestamp, version, rounding context, etc.)
   */
  results_meta: ResultsMeta;
}
/**
 * Complete P&L attribution result for a single instrument.
 *
 * Decomposes total P&L into constituent factors with optional detailed
 * breakdowns by curve, tenor, FX pair, etc.
 */
export interface PnlAttribution {
  /**
   * Carry P&L (theta + accruals).
   */
  carry: Money;
  /**
   * Detailed carry decomposition (theta + roll-down).
   */
  carry_detail?: CarryDetail | null;
  /**
   * Detailed correlations attribution (by curve).
   */
  correlations_detail?: CorrelationsAttribution | null;
  /**
   * Base correlation curves P&L.
   */
  correlations_pnl: Money;
  /**
   * Optional credit-factor-hierarchy decomposition of carry.
   *
   * Populated only when an `AttributionSpec.credit_factor_model` was
   * supplied.
   */
  credit_carry_decomposition?: CreditCarryDecomposition | null;
  /**
   * Credit hazard curves P&L.
   */
  credit_curves_pnl: Money;
  /**
   * Detailed credit curves attribution (by curve and tenor).
   */
  credit_detail?: CreditCurvesAttribution | null;
  /**
   * Optional credit-factor-hierarchy decomposition of `credit_curves_pnl`.
   *
   * Populated only when an `AttributionSpec.credit_factor_model` was supplied
   * to the attribution call. When present, this is purely additive detail —
   * `credit_curves_pnl` itself is unchanged.
   */
  credit_factor_detail?: CreditFactorAttribution | null;
  /**
   * Detailed cross-factor attribution (by factor-pair label).
   */
  cross_factor_detail?: CrossFactorDetail | null;
  /**
   * Cross-factor interaction P&L (rates×credit, spot×vol, FX×rates, etc.).
   *
   * Stored as the **additive contribution to the attributed sum**: for the
   * parallel method this is the negated mixed second difference
   * `V(a@T₀) + V(b@T₀) − V(all-T₁) − V(ab@T₀)` summed over factor pairs,
   * so that extracting cross terms drives the residual toward zero; for
   * the metrics-based method it is the Taylor cross-gamma term, which is
   * additive by construction. A positive value means factor co-movement
   * added P&L beyond the sum of the isolated factor effects.
   */
  cross_factor_pnl: Money;
  /**
   * Detailed FX attribution (by currency pair).
   */
  fx_detail?: FxAttribution | null;
  /**
   * FX rate changes P&L — the **pricing-impact** component of FX moves on
   * cross-currency instruments (the FX matrix feeding into the instrument's
   * own pricer). For pure single-currency instruments this is zero.
   */
  fx_pnl: Money;
  /**
   * FX translation P&L — the **reporting-currency** component of FX moves.
   *
   * Populated only when the attribution call passed an explicit
   * `target_currency` that differs from the instrument's native pricing currency
   * (`val_t1.currency()`). In that case the native-currency P&L is
   * translated into `target_currency` using `market_t0`'s FX at T₀ and
   * `market_t1`'s FX at T₁; the difference between those two translated
   * totals lands here.
   *
   * For attribution calls that report in native currency (the default —
   * `target_currency = None`), this is always zero in the `total_pnl` currency.
   *
   * The field is always constructed in the same currency as `total_pnl`.
   */
  fx_translation_pnl: Money;
  /**
   * Inflation curves P&L.
   */
  inflation_curves_pnl: Money;
  /**
   * Detailed inflation curves attribution (by curve, optional tenor).
   */
  inflation_detail?: InflationCurvesAttribution | null;
  /**
   * Pure mark-to-market change: `val_t1 − val_t0` with **no** intra-period
   * cashflow adjustment.
   *
   * Separates the raw user-input price change from
   * the total-return view stamped on `total_pnl`. When the attribution path
   * added period economic cash to `total_pnl` (the standard total-return convention
   * in parallel / waterfall / taylor attribution), this field still reports
   * the raw `val_t1 − val_t0` so a downstream consumer that computed their
   * own total from the underlying valuations can reconcile cleanly.
   *
   * Attribution paths that cannot provide the raw mark-to-market change use
   * `None`.
   */
  mark_to_market_pnl?: Money | null;
  /**
   * Market scalars P&L.
   */
  market_scalars_pnl: Money;
  /**
   * Attribution metadata.
   */
  meta: AttributionMeta;
  /**
   * Detailed model parameters attribution.
   */
  model_params_detail?: ModelParamsAttribution | null;
  /**
   * Model parameters P&L.
   */
  model_params_pnl: Money;
  /**
   * Present value at T₀ on the T₀ market: the opening endpoint of the
   * attribution, in the `total_pnl` currency.
   *
   * `mark_to_market_pnl == pv_t1 − pv_t0`, and `total_pnl` adds the period
   * cash receipts the method documents. After a target-currency
   * translation this is the opening value converted at T₀ FX.
   *
   * Absent when the result was not produced from two endpoint valuations in
   * the `total_pnl` currency: a bare [`Self::new`] result, a payload
   * written before this field existed, or an opening value quoted in a
   * different currency from the closing value.
   */
  pv_t0?: Money | null;
  /**
   * Present value at T₁ on the T₁ market: the closing endpoint of the
   * attribution, in the `total_pnl` currency.
   *
   * After a target-currency translation this is the closing value
   * converted at T₁ FX. Absent under the same conditions as
   * [`Self::pv_t0`].
   */
  pv_t1?: Money | null;
  /**
   * Interest rate curves P&L.
   */
  rates_curves_pnl: Money;
  /**
   * Detailed rates curves attribution (by curve and tenor).
   */
  rates_detail?: RatesCurvesAttribution | null;
  /**
   * Residual P&L (total - sum of attributed factors).
   */
  residual: Money;
  /**
   * True if residual computation encountered non-finite (NaN/Inf) inputs,
   * or if any factor P&L value is non-finite. When `true`, `residual` and
   * `meta.residual_pct` are not meaningful and downstream callers should
   * treat the attribution as invalid.
   */
  result_invalid: boolean;
  /**
   * Detailed market scalars attribution.
   */
  scalars_detail?: ScalarsAttribution | null;
  /**
   * The working behind each factor of a sensitivity-based attribution, in
   * the order computed: sensitivity, observed market move, first-order
   * P&L and second-order P&L (or the repriced value for factors isolated
   * by a reprice).
   *
   * Populated by the Taylor and metrics-based methods. Each factor bucket
   * equals the sum of `explained_pnl + gamma_pnl` over its rows, with two
   * metrics-based exceptions that have no rows: `carry` is read directly
   * from the T₀ carry metrics (see `carry_detail`), and `cross_factor_pnl`
   * is itemized by pair in `cross_factor_detail`. Empty for
   * the parallel and waterfall methods, for a composite aggregate, and for
   * payloads written before this field existed.
   */
  sensitivity_steps?: SensitivityStep[];
  /**
   * Total P&L *as reported by this attribution*.
   *
   * In the standard total-return convention (the default carry path uses
   * the internal total-return carry helper), this is
   * `(val_t1 − val_t0) + economic_cash_between(T0, T1)`. Cashflows received
   * during the period are added back so that
   * `total_pnl == carry + factor_sum + residual` holds: the `carry` field
   * includes income and principal receipts, and reconciliation against the user's
   * observed val_t1 − val_t0 must subtract the economic cash out of
   * `total_pnl` to recover the pure mark-to-market move.
   *
   * **For a raw mark-to-market view that excludes intra-period cashflows,
   * read [`Self::mark_to_market_pnl`].** That field, when present, is the
   * untouched `val_t1 − val_t0` and never absorbs cash receipts.
   */
  total_pnl: Money;
  /**
   * Detailed volatility attribution (by surface).
   */
  vol_detail?: VolAttribution | null;
  /**
   * Implied volatility changes P&L.
   */
  vol_pnl: Money;
  /**
   * Ordered repricing steps of a waterfall attribution: the running
   * present value before and after each factor, in the order applied.
   *
   * The step P&Ls chain from [`Self::pv_t0`] to the fully rolled value and
   * sum to `mark_to_market_pnl − residual`. After a target-currency
   * translation every step value is converted at T₁ FX, so the first
   * `pv_before` equals `pv_t0 + fx_translation_pnl`.
   *
   * Empty for every other method, for a composite aggregate, and for
   * payloads written before this field existed.
   */
  waterfall_steps?: WaterfallStep[];
}
/**
 * Detailed carry decomposition.
 *
 * When available, breaks carry into sub-components:
 * - **coupon_income**: Net cashflows (coupons, interest) received during the period
 * - **pull_to_par**: PV convergence toward par (time effect at flat yield)
 * - **roll_down**: Curve shape benefit from aging along a sloped curve
 * - **funding_cost**: Cost of financing the position
 *
 * Carry and endpoint P&L are both gross of financing:
 * `coupon_income + pull_to_par + roll_down = total`. Funding remains a
 * separately identified overlay; net financed carry is `total - funding_cost`.
 * Metrics-based attribution adds FundingCost back to the net CarryTotal metric.
 *
 * In metrics-based attribution, these fields are populated from pre-computed
 * carry decomposition metrics when available. In repricing-based attribution
 * methods, pull-to-par uses a flat curve that inverts the instrument's YTM
 * compounding convention, and `funding_cost` is isolated when a funding/repo
 * curve is configured and present on the carry market.
 *
 * `coupon_income` and `roll_down` are typed as [`SourceLine`] so that
 * callers with a `CreditFactorModel` may further split them into rates and
 * credit components.
 *
 * # Reference
 *
 * Bloomberg PORT decomposes carry into Carry (coupon/funding), Curve Roll-Down,
 * and Shift as distinct P&L components. `docs/REFERENCES.md#campisi-2000`
 */
export interface CarryDetail {
  /**
   * Coupon/interest income received during the period (with optional
   * rates / credit split).
   */
  coupon_income?: SourceLine | null;
  /**
   * Cost of financing the position. Pure rates, never split.
   */
  funding_cost?: Money | null;
  /**
   * PV convergence toward par (time effect at flat yield).
   *
   * The wire field is a single unsplit `Money` (v1 schema). When a
   * `CreditFactorModel` drives the carry split, its rates / credit shares
   * (same `s / (r + s)` ratio as `coupon_income`) enter
   * [`CreditCarryDecomposition::rates_carry_total`] and
   * [`CreditCarryDecomposition::credit_carry_total`], so those two totals
   * partition [`CarryDetail::total`] exactly.
   */
  pull_to_par?: Money | null;
  /**
   * Curve shape benefit from aging along a sloped curve, with optional
   * rates / credit split.
   *
   * This field includes slide/rolldown effects separate from pure pull-to-par.
   * On repricing paths where the full split is unavailable, the price-carry
   * residual is folded here so the partition invariant always holds.
   */
  roll_down?: SourceLine | null;
  /**
   * Gross carry P&L. Equals `CarryTotal + FundingCost` on the metrics-based
   * path, or the repricing-based time drift plus coupons paid on the
   * reprice paths. The populated sub-lines always partition this total.
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * One source-line of carry, optionally split into rates / credit components.
 *
 * Used for `CarryDetail.coupon_income` and `CarryDetail.roll_down`. When no
 * `CreditFactorModel` is supplied to attribution, `rates_part` and
 * `credit_part` are both `None` and `total` carries the canonical scalar
 * value. When a model is supplied, the two parts sum to `total` at
 * 1e-8 absolute tolerance.
 */
export interface SourceLine {
  /**
   * Credit-only contribution (populated only when a credit factor model
   * drove the split).
   */
  credit_part?: Money | null;
  /**
   * Rates-only contribution (populated only when a credit factor model
   * drove the split).
   */
  rates_part?: Money | null;
  /**
   * Total signed amount for this line (always populated).
   */
  total: Money;
}
/**
 * Detailed attribution for base correlation curves.
 *
 * Used for structured credit products (CDO tranches, synthetic credit).
 */
export interface CorrelationsAttribution {
  /**
   * P&L by correlation curve ID.
   */
  by_curve: {
    [k: string]: Money;
  };
  [k: string]: unknown;
}
/**
 * Factor-cut decomposition of carry under a calibrated `CreditFactorModel`.
 * Populated only when an `AttributionSpec.credit_factor_model` was supplied.
 * Purely additive — does not modify any existing field.
 *
 * # Reconciliation invariants (§7.4, all at 1e-8 absolute tolerance)
 *
 * With `w = s / (r + s)` the credit share used for the coupon split
 * (see `compute_carry_credit_split_and_decomposition`):
 *
 * - `rates_carry_total + credit_carry_total ≡ carry_detail.total` — the two
 *   legs partition the full carry, **including `pull_to_par`**, which is
 *   split on the same `w` (its wire field stays a single unsplit `Money`)
 * - `credit_carry_total ≡ Σ_lines SourceLine.credit_part + w × pull_to_par`
 *   (lines = coupon + roll)
 * - `credit_carry_total ≡ generic + Σ_levels(level.total) + adder_total`
 * - `rates_carry_total ≡ Σ_lines SourceLine.rates_part
 *   + (1 − w) × pull_to_par`
 * - `funding_cost` is a separate financing overlay outside both gross totals.
 *
 * # Attribution method coverage
 *
 * All four methods populate `carry_detail`: Parallel, Waterfall and Taylor
 * via `apply_total_return_carry` (theta + period economic cash, with financing
 * identified separately when configured), MetricsBased from the carry
 * decomposition metrics. `credit_carry_decomposition` is therefore emitted
 * on any path whose `carry_detail.coupon_income` is populated when a
 * `CreditFactorModel` is supplied — the decomposition logic is
 * method-agnostic.
 */
export interface CreditCarryDecomposition {
  /**
   * Per-factor breakdown of `credit_carry_total`.
   */
  credit_by_level: CreditCarryByLevel;
  /**
   * Sum of credit components across split source lines.
   */
  credit_carry_total: Money;
  /**
   * Deterministic traceability id of the model used (matches
   * `CreditFactorAttribution.model_id`).
   */
  model_id: string;
  /**
   * Sum of rates components across split source lines, minus funding cost.
   */
  rates_carry_total: Money;
  [k: string]: unknown;
}
/**
 * Per-factor breakdown of credit carry.
 */
export interface CreditCarryByLevel {
  /**
   * Optional per-issuer adder breakdown (gated by
   * `CreditFactorDetailOptions.include_per_issuer_adder`).
   */
  adder_by_issuer?: {
    [k: string]: Money;
  } | null;
  /**
   * Sum of issuer-specific adder carry contributions.
   */
  adder_total: Money;
  /**
   * Generic (PC) factor contribution to credit carry.
   */
  generic: Money;
  /**
   * One entry per hierarchy level, in spec order.
   */
  levels: LevelCarry[];
  [k: string]: unknown;
}
/**
 * Carry contribution from a single hierarchy level.
 */
export interface LevelCarry {
  /**
   * Optional per-bucket breakdown keyed by dotted bucket path.
   */
  by_bucket?: {
    [k: string]: Money;
  };
  /**
   * Human-readable level name (e.g. `"rating"`, `"region"`).
   */
  level_name: string;
  /**
   * Aggregate carry for this level across all buckets.
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * Detailed attribution for credit hazard curves.
 *
 * Provides per-curve and per-tenor breakdown for credit spread risk.
 */
export interface CreditCurvesAttribution {
  /**
   * P&L by curve ID.
   */
  by_curve: {
    [k: string]: Money;
  };
  /**
   * P&L by (curve_id, tenor), serialized with `"{curve_id}|{tenor}"` keys.
   */
  by_tenor?: {
    [k: string]: Money;
  };
  [k: string]: unknown;
}
/**
 * Hierarchy-level decomposition of credit P&L, opt-in via
 * `AttributionSpec.credit_factor_model`.
 *
 * The reconciliation invariant
 *
 * ```text
 * generic_pnl + Σ_levels(level.total) + adder_pnl_total + curve_shape_pnl ≡ credit_curves_pnl
 * ```
 *
 * holds at absolute tolerance `1e-8` for both metrics-based and Taylor methods.
 * `curve_shape_pnl` is the non-parallel hazard-curve residual;
 * for a purely parallel credit move it is zero and the invariant reduces to
 * the historical `generic + Σ levels + adder` form.
 *
 * **Single-instrument scope**: when produced via the valuations-layer
 * per-instrument attribution wire (`metrics_based`, `taylor`), each call
 * processes a single instrument. Therefore `LevelPnl.by_bucket` will contain
 * at most one entry per call (the issuer's bucket at that level).
 * Portfolio-level multi-bucket aggregation is provided at the portfolio layer.
 */
export interface CreditFactorAttribution {
  /**
   * Diagnostic: absolute magnitude of the per-issuer adder step P&L
   * (`|adder_pnl_total|`). Surfaced so downstream consumers can detect
   * when the adder is absorbing significant non-parallel curve moves.
   * A `tracing::warn!` is also emitted by the cascade builder when the
   * adder magnitude exceeds `credit_cascade::ADDER_MAGNITUDE_WARN_RATIO`
   * of total credit P&L.
   */
  adder_magnitude?: Money | null;
  /**
   * Optional per-issuer adder breakdown (gated by
   * `CreditFactorDetailOptions.include_per_issuer_adder`, default off).
   */
  adder_pnl_by_issuer?: {
    [k: string]: Money;
  } | null;
  /**
   * Total adder P&L: `Σ_i CS01_i × Δadder_i` (canonical signed CS01).
   * This is the **parallel** issuer-idiosyncratic move only; non-parallel
   * curve-shape risk is reported separately in [`Self::curve_shape_pnl`].
   *
   * **Degenerate (no factor observations) semantics**: when the market
   * carries no scalar series for any credit factor, nothing about the
   * issuer's spread move is identifiably systematic, so the entire
   * parallel ΔS is routed here (generic and level components are zero).
   */
  adder_pnl_total: Money;
  /**
   * P&L attributed to the **non-parallel** part of the hazard-curve move
   * (steepening / twist / term-structure roll) — the curve-shape residual.
   *
   * On the linear (MetricsBased / Taylor) wire the parallel steps are
   * single-CS01 × Δbp products, so this closing residual also absorbs
   * **spread convexity** of large parallel moves — read it as
   * "non-parallel + higher-order", not pure curve shape, on that path.
   * The reprice-based parallel/waterfall cascades distribute convexity
   * into the steps via cumulative bumps.
   *
   * The reconciliation invariant is:
   * `generic + Σ levels + adder + curve_shape ≡ credit_curves_pnl`.
   */
  curve_shape_pnl: Money;
  /**
   * P&L attributed to the generic (PC) credit factor:
   * `Σ_i CS01_i × β_i^PC × ΔF_PC` (canonical signed CS01 = ∂PV/∂s,
   * negative for long credit — no extra negation).
   */
  generic_pnl: Money;
  /**
   * One entry per [`finstack_quant_factor::credit::hierarchy::HierarchyDimension`]
   * in the spec order recorded by the model's hierarchy.
   */
  levels: LevelPnl[];
  /**
   * Deterministic traceability ID for the calibrated model. Format:
   * `format!("{}/{:016x}", model.as_of, fnv1a64(serde_json::to_string(model)))`.
   */
  model_id: string;
  [k: string]: unknown;
}
/**
 * P&L contribution from a single hierarchy level.
 */
export interface LevelPnl {
  /**
   * Optional per-bucket breakdown keyed by dotted bucket path
   * (e.g. `"IG.EU.FIN"`). Empty when
   * `CreditFactorDetailOptions.include_per_bucket_breakdown == false`.
   */
  by_bucket?: {
    [k: string]: Money;
  };
  /**
   * Human-readable level name (e.g. `"rating"`, `"region"`, `"sector"`,
   * or a custom dimension key).
   */
  level_name: string;
  /**
   * Aggregate P&L for this level across all buckets.
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * Detailed attribution for cross-factor interaction terms.
 */
export interface CrossFactorDetail {
  /**
   * P&L by human-readable factor-pair label.
   */
  by_pair?: {
    [k: string]: Money;
  };
  /**
   * Total cross-factor P&L across all populated pairs.
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * Detailed attribution for FX rate changes.
 *
 * Provides per-currency-pair breakdown.
 */
export interface FxAttribution {
  /**
   * P&L by (from_currency, to_currency) pair, serialized with
   * `"{FROM}/{TO}"` keys (e.g. `"EUR/USD"`).
   */
  by_pair?: {
    [k: string]: Money;
  };
  [k: string]: unknown;
}
/**
 * Detailed attribution for inflation curves.
 *
 * Provides per-curve breakdown with optional tenor detail for
 * term-structured inflation curves.
 */
export interface InflationCurvesAttribution {
  /**
   * P&L by curve ID.
   */
  by_curve: {
    [k: string]: Money;
  };
  /**
   * P&L by (curve_id, tenor) for term-structured inflation curves,
   * serialized with `"{curve_id}|{tenor}"` keys.
   */
  by_tenor?: {
    [k: string]: Money;
  } | null;
  [k: string]: unknown;
}
/**
 * Detailed attribution for model-specific parameters.
 *
 * Extensible structure for instrument-specific model parameters
 * (prepayment speeds, default rates, recovery rates, etc.).
 */
export interface ModelParamsAttribution {
  /**
   * Conversion ratio changes (for convertible bonds).
   */
  conversion_ratio?: Money | null;
  /**
   * Default rate changes (for structured credit).
   */
  default_rate?: Money | null;
  /**
   * Other model-specific parameters.
   */
  other?: {
    [k: string]: Money;
  };
  /**
   * Prepayment speed changes (for MBS/ABS).
   */
  prepayment?: Money | null;
  /**
   * Recovery rate changes (for credit instruments).
   */
  recovery_rate?: Money | null;
  [k: string]: unknown;
}
/**
 * Detailed attribution for interest rate curves.
 *
 * Provides aggregate and per-curve/per-tenor breakdown for discount
 * and forward curves.
 */
export interface RatesCurvesAttribution {
  /**
   * P&L by curve ID.
   */
  by_curve: {
    [k: string]: Money;
  };
  /**
   * P&L by (curve_id, tenor), serialized with `"{curve_id}|{tenor}"` keys.
   */
  by_tenor?: {
    [k: string]: Money;
  };
  /**
   * Total discount curves P&L.
   */
  discount_total: Money;
  /**
   * Total forward curves P&L.
   */
  forward_total: Money;
  [k: string]: unknown;
}
/**
 * Detailed attribution for market scalars.
 *
 * Includes dividends, equity/commodity prices, inflation indices, etc.
 */
export interface ScalarsAttribution {
  /**
   * Commodity price changes.
   */
  commodity_prices?: {
    [k: string]: Money;
  };
  /**
   * Dividend changes by equity ID.
   */
  dividends?: {
    [k: string]: Money;
  };
  /**
   * Equity price changes.
   */
  equity_prices?: {
    [k: string]: Money;
  };
  /**
   * Inflation index changes.
   */
  inflation?: {
    [k: string]: Money;
  };
  [k: string]: unknown;
}
/**
 * The working behind one factor of a sensitivity-based (Taylor or
 * metrics-based) attribution.
 *
 * Rows are stored on [`crate::PnlAttribution::sensitivity_steps`] in the
 * order the method computed them. A row's contribution to its factor bucket
 * is `explained_pnl + gamma_pnl`. Exactly one of four shapes applies:
 *
 * - **Scalar** (`sensitivity` and `market_move` present, `buckets` empty):
 *   `explained_pnl = sensitivity × market_move`.
 * - **Key-rate** (`buckets` non-empty): `explained_pnl = Σ bucket
 *   sensitivity × bucket market_move`.
 * - **Second-order only** (`market_move` present, no `sensitivity`, no
 *   `buckets`): `explained_pnl` is zero and `gamma_pnl` is the second-order
 *   term the metrics-based method computed from the T₀ convexity / gamma
 *   metric of the supplied valuation and this `market_move`.
 * - **Repriced** (`repriced_pv` present): the factor was isolated by a full
 *   reprice instead of a sensitivity. For the Taylor `Theta` row
 *   `repriced_pv` is the value at the T₁ date on the T₀ market and
 *   `explained_pnl = (repriced_pv − pv_t0) + period cash receipts`. For every
 *   other repriced row `repriced_pv` is the T₁ value with that factor
 *   restored to its T₀ state and `explained_pnl = pv_t1 − repriced_pv`.
 *
 * When a sensitivity or move is not finite the working is omitted (the row
 * keeps only `factor`, `explained_pnl` and `gamma_pnl`), a note records it
 * and the attribution is flagged invalid.
 *
 * After a target-currency translation every amount on a row is converted at
 * T₁ FX, so these identities still hold with one substitution: in the
 * `Theta` identity `pv_t0 + fx_translation_pnl` stands in for `pv_t0`
 * (which is converted at T₀ FX).
 *
 * # Factor labels
 *
 * | Method | Labels | Bucket |
 * |---|---|---|
 * | Taylor | `Rates:{curve}`, `Forward:{curve}` | `rates_curves_pnl` |
 * | Taylor | `Credit:{curve}` | `credit_curves_pnl` |
 * | Taylor | `Vol:{surface}`, `Vol:scalars` | `vol_pnl` |
 * | Taylor | `Fx`, `Inflation`, `Correlations`, `MarketScalars`, `ModelParameters` | the bucket of the same name |
 * | Taylor | `Theta` | `carry` |
 * | Metrics-based | `Rates:{curve}`, `Rates`, `RatesConvexity` | `rates_curves_pnl` |
 * | Metrics-based | `Credit:{curve}`, `Credit`, `CreditGamma` | `credit_curves_pnl` |
 * | Metrics-based | `Vol`, `Volga` | `vol_pnl` |
 * | Metrics-based | `Fx`, `FxGamma` | `fx_pnl` |
 * | Metrics-based | `Spot`, `SpotGamma` | `market_scalars_pnl` |
 * | Metrics-based | `Inflation`, `InflationConvexity` | `inflation_curves_pnl` |
 * | Metrics-based | `ModelParameters` | `model_params_pnl` |
 *
 * A label without a curve id (`Rates`, `Credit`) is the aggregate fallback:
 * one parallel sensitivity times the average move across the instrument's
 * curves.
 */
export interface SensitivityStep {
  /**
   * Per-tenor sensitivities and moves for key-rate factors; empty
   * otherwise.
   */
  buckets?: SensitivityBucket[];
  /**
   * First-order (or fully repriced) P&L of this factor, in the attribution
   * currency.
   */
  explained_pnl: Money;
  /**
   * Factor label, including its market-data id where one applies
   * (`"Rates:USD-OIS"`, `"Credit:ACME-HZD"`, `"Vol:SPX"`, `"Fx"`,
   * `"Theta"`).
   */
  factor: string;
  /**
   * Second-order (gamma / convexity / volga) P&L of this factor, in the
   * attribution currency. Absent when no second-order term was computed.
   */
  gamma_pnl?: Money | null;
  /**
   * Observed T₀ → T₁ market move in `move_unit`. For a second-order-only
   * row this is the (averaged) move the convexity term was applied to.
   * Absent for key-rate and repriced rows.
   */
  market_move?: number | null;
  /**
   * Unit of `market_move` and of the sensitivity denominator: basis points
   * for rates, credit and inflation rows, volatility points
   * for volatility rows, percent for the metrics-based `Fx` row and price
   * units for `Spot` rows. Absent for repriced rows.
   */
  move_unit?: MoveUnit | null;
  /**
   * Repriced present value used to isolate this factor, in the attribution
   * currency. Absent for sensitivity rows.
   */
  repriced_pv?: Money | null;
  /**
   * Scalar sensitivity: currency amount per one `move_unit`. Absent for
   * key-rate and repriced rows.
   */
  sensitivity?: Money | null;
  [k: string]: unknown;
}
/**
 * One tenor bucket of a key-rate [`SensitivityStep`].
 *
 * The bucket's first-order P&L is `sensitivity × market_move`; the bucket
 * products of one step sum to that step's `explained_pnl`.
 */
export interface SensitivityBucket {
  /**
   * Observed T₀ → T₁ market move at this tenor, in the step's `move_unit`.
   */
  market_move: number;
  /**
   * Bucket sensitivity: currency amount per one unit of the step's
   * `move_unit` (per basis point for key-rate DV01 / CS01).
   */
  sensitivity: Money;
  /**
   * Bucket tenor in years from the T₀ curve base date.
   */
  tenor_years: number;
  [k: string]: unknown;
}
/**
 * Detailed attribution for implied volatility changes.
 *
 * Provides per-surface breakdown.
 */
export interface VolAttribution {
  /**
   * P&L by volatility surface ID.
   */
  by_surface: {
    [k: string]: Money;
  };
  [k: string]: unknown;
}
/**
 * One sequential repricing step of a waterfall attribution.
 *
 * Rows are stored on [`crate::PnlAttribution::waterfall_steps`] in the order
 * the waterfall applied them, so the present values chain:
 * `steps[0].pv_before` is the opening value, each `pv_after` is the next
 * row's `pv_before`, and the last `pv_after` is the value with every listed
 * factor moved to T₁.
 *
 * `step_pnl == pv_after − pv_before` for every row. The factor bucket on
 * [`crate::PnlAttribution`] equals `step_pnl`, except
 * [`AttributionFactor::Carry`]: the `carry` bucket is the carry row's
 * `step_pnl` plus the period cash receipts (`total_pnl −
 * mark_to_market_pnl`).
 *
 * A factor the instrument does not use is not repriced and appears with
 * `pv_after == pv_before`. When a credit-factor model replaces the single
 * credit step with a hierarchy cascade, the cascade is one
 * [`AttributionFactor::CreditCurves`] row spanning all of its sub-steps; the
 * per-level amounts are in `credit_factor_detail`.
 */
export interface WaterfallStep {
  /**
   * Factor moved from its T₀ state to its T₁ state in this step.
   */
  factor: AttributionFactor;
  /**
   * Running present value after this step, in the attribution currency.
   */
  pv_after: Money;
  /**
   * Running present value before this step, in the attribution currency.
   */
  pv_before: Money;
  /**
   * Zero-based position of this step in the applied factor order.
   */
  step_index: number;
  /**
   * P&L of this step, `pv_after − pv_before`, in the attribution currency.
   */
  step_pnl: Money;
  [k: string]: unknown;
}
/**
 * Metadata bundle that accompanies valuation outputs.
 *
 * The metadata is intentionally small so it can be attached to reports and
 * downstream data stores for reproducibility and audit trails.
 */
export interface ResultsMeta {
  /**
   * Optional FX policy applied by the computing layer (human-readable key).
   */
  fx_policy_applied?: string | null;
  /**
   * Numeric engine mode used to produce the results.
   *
   * Always [`NUMERIC_MODE_F64`] today; a plain string so result
   * envelopes stay wire-compatible across host languages.
   */
  numeric_mode: string;
  /**
   * Whether the producing computation ran in parallel.
   *
   * Serial results omit the field entirely so existing payloads and golden
   * files stay byte-identical.
   */
  parallel?: boolean;
  /**
   * Rounding context snapshot applied to IO boundaries.
   */
  rounding: RoundingContext;
  /**
   * Timestamp when result was computed (ISO 8601 format).
   * Useful for audit trails and reproducibility.
   */
  timestamp?: string | null;
  /**
   * Finstack Quant library version used to produce the result.
   */
  version?: string | null;
  [k: string]: unknown;
}
/**
 * Complete result of a P&L attribution run including factor decomposition and metadata
 */
export interface AttributionResultEnvelope {
  /**
   * The attribution result
   */
  result: AttributionResult;
  /**
   * Schema version identifier.
   *
   * Deserialization rejects unknown versions instead of silently
   * re-interpreting them as the current result contract.
   */
  schema: AttributionSchema;
}
/**
 * Benchmark-relative return attribution.
 */
export interface BenchmarkRelativeContribution {
  /**
   * Portfolio return minus benchmark return.
   */
  active_return: number;
  /**
   * Brinson-Fachler allocation effect.
   */
  allocation_effect: number;
  /**
   * Benchmark total return.
   */
  benchmark_return: number;
  /**
   * Group dimension the Brinson decomposition collapsed to.
   *
   * Multi-dimensional inputs pick one dimension (`sector` when present,
   * else the first dimension name alphabetically); `None` when positions
   * carry no groups at all (a single `all` bucket).
   */
  group_dimension?: string | null;
  /**
   * Brinson-Fachler interaction effect.
   */
  interaction_effect: number;
  /**
   * Difference between active return and reconstructed Brinson effects.
   */
  residual: number;
  /**
   * Brinson-Fachler selection effect.
   */
  selection_effect: number;
  [k: string]: unknown;
}
/**
 * Factor contribution output row.
 */
export interface FactorReturnContribution {
  /**
   * Exposure times factor return.
   */
  contribution: number;
  /**
   * Portfolio exposure to the factor.
   */
  exposure: number;
  /**
   * Factor identifier.
   */
  factor: string;
  /**
   * Factor return over the attribution period.
   */
  factor_return: number;
  [k: string]: unknown;
}
/**
 * Group-level contribution row.
 */
export interface GroupContribution {
  /**
   * Sum of instrument contributions in the bucket.
   */
  contribution: number;
  /**
   * Group bucket key.
   */
  key: string;
  [k: string]: unknown;
}
/**
 * Per-instrument contribution output row.
 */
export interface InstrumentContribution {
  /**
   * Active contribution versus benchmark contribution, when benchmark is supplied.
   */
  active_contribution?: number | null;
  /**
   * Weight times return.
   */
  contribution: number;
  /**
   * Stable instrument identifier.
   */
  id: string;
  /**
   * Period arithmetic return.
   */
  return: number;
  /**
   * Portfolio weight used for contribution.
   */
  weight: number;
  [k: string]: unknown;
}
/**
 * One money bucket of a P&L attribution with its share of total P&L
 */
export interface PnlBucketShare {
  /**
   * The bucket's P&L as attributed, in the `total_pnl` currency.
   */
  amount: Money;
  /**
   * Result field holding this bucket (`carry`, `rates_curves_pnl`, ...,
   * `residual`); the instrument and portfolio results use the same names.
   */
  field: PnlBucket;
  /**
   * Signed share of total P&L in percentage points (`25.0` = 25%); `None`
   * when `total_pnl` is effectively zero and the share is undefined.
   */
  pct_of_total?: number | null;
}
/**
 * Factor exposure input row.
 */
export interface ReturnContributionFactor {
  /**
   * Portfolio exposure to the factor.
   */
  exposure: number;
  /**
   * Factor identifier.
   */
  factor: string;
  /**
   * Factor return over the attribution period.
   */
  factor_return: number;
}
/**
 * Position input row for return contribution attribution.
 */
export interface ReturnContributionPosition {
  /**
   * Optional benchmark return for Brinson-Fachler output.
   */
  benchmark_return?: number | null;
  /**
   * Optional benchmark weight for Brinson-Fachler output.
   */
  benchmark_weight?: number | null;
  /**
   * Arbitrary grouping labels.
   */
  groups?: {
    [k: string]: string;
  };
  /**
   * Stable instrument identifier.
   */
  id: string;
  /**
   * Position market value. Mutually exclusive with `weight`.
   */
  market_value?: number | null;
  /**
   * Period arithmetic return.
   */
  return: number;
  /**
   * Position weight. Mutually exclusive with `market_value`.
   */
  weight?: number | null;
}
/**
 * Return contribution by instrument, group and factor, with the benchmark-relative Brinson split when a benchmark is supplied
 */
export interface ReturnContributionResult {
  /**
   * Benchmark-relative attribution, when benchmark fields are supplied.
   */
  benchmark_relative?: BenchmarkRelativeContribution | null;
  /**
   * Factor contribution rows.
   */
  factor_contribution: FactorReturnContribution[];
  /**
   * Contributions by arbitrary group dimension.
   */
  group_contribution: {
    [k: string]: GroupContribution[];
  };
  /**
   * Per-instrument contribution rows.
   */
  instrument_contribution: InstrumentContribution[];
  /**
   * Total portfolio return, equal to summed instrument contribution.
   */
  portfolio_return: number;
  /**
   * Idiosyncratic residual when factor rows are supplied:
   * `portfolio_return − Σ factor contributions`. `None` (and omitted from
   * JSON — additive schema) when the spec carries no factors.
   */
  specific_return?: number | null;
  /**
   * Diagnostic warnings (e.g. leveraged weights from a near-flat net-MV
   * book, explicit weights not summing to 1, or Brinson degenerate-group
   * return substitutions). Omitted from JSON when empty (additive schema).
   */
  warnings?: string[];
  [k: string]: unknown;
}
/**
 * Single-period return contribution: positions with weights or market values, groups, factors and an optional benchmark
 */
export interface ReturnContributionSpec {
  /**
   * Optional factor exposure rows.
   */
  factors?: ReturnContributionFactor[];
  /**
   * Position rows to attribute.
   */
  positions: ReturnContributionPosition[];
  /**
   * Weighting mode for positions that carry market values; `None` is
   * gross weighting. Positions that carry explicit weights take no
   * weighting mode: supplying one with them is an error, since it would
   * have no effect.
   */
  weighting?: ReturnContributionWeighting | null;
}
