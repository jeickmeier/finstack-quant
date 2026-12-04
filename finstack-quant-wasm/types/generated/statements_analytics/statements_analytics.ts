// Generated from the finstack-quant-statements-analytics JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as statements from '../statements/index.js';

/**
 * Type of balance sheet account.
 */
export type AccountType = "asset" | "liability" | "equity";
/**
 * The explicit selection of every modeled node (`"all"`).
 */
export type AllNodes = "all";
/**
 * Value that can be currency-aware or unitless.
 *
 * Used for node values that can represent:
 * - **Amount**: Currency-aware monetary values (e.g., USD 1,000,000)
 * - **Scalar**: Unitless values (e.g., ratios, percentages, counts)
 */
export type AmountOrScalar = Money | number;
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
 * What a bootstrap resamples from its historical series.
 */
export type ForecastBootstrapMode = "growth" | "diff";
/**
 * Identifier for a Gregorian period like `2025Q1` or a fiscal period like
 * `FY2025W53`.
 */
export type PeriodId = string;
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
 * ISO 8601 calendar date encoded as a `YYYY-MM-DD` JSON string.
 */
export type DateWire = string;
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
         * Reversion period in years (e.g., 1.0 = 1-year linear fade).
         */
        reversion_years: number;
        [k: string]: unknown;
      };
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
 * Opaque company identifier within a peer set.
 */
export type CompanyId = string;
/**
 * Why a [`RelativeValueReport`] has no composite score.
 */
export type CompositeExclusion = "no_dimensions" | "no_usable_dimension" | "non_finite_score";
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
      denominator: Money;
      /**
       * Signed numerator in reporting currency.
       */
      numerator: Money;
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
/**
 * Explicit source of normalized annual FCFF for a perpetual-growth terminal.
 */
export type TerminalFcffBasis =
  | {
      /**
       * Signed FCFF per year, measured on a nominal currency basis.
       */
      amount: Money;
      kind: "authored";
    }
  | {
      kind: "trailing_additive";
    };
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
 * Unit of a tenor period.
 */
export type TenorUnit = "days" | "weeks" | "months" | "years";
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
 * Availability and contractual applicability of an individual test.
 */
export type CovenantAssessmentState = "inactive" | "waived" | "untriggered" | "assessed" | "incomplete";
/**
 * Piecewise-constant threshold schedule for covenants.
 *
 * Entries are stored sorted by date ascending. The effective threshold for a
 * test date is the last entry with date <= test_date. If no entry applies,
 * [`ThresholdSchedule::threshold_for`] returns `None`.
 */
export type ThresholdSchedule = [DateWire, number][];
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
 * Elected statistical credit model and any matching market-equity observation.
 */
export type CreditScoringModel =
  | {
      /**
       * Date of market capitalization, matching the selected financial close.
       */
      as_of: DateWire;
      /**
       * Dated equity market capitalization in the statement currency.
       */
      market_equity: Money;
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
 * Explicit low and high directions for an enterprise exit multiple.
 */
export type DcfMultipleShocks =
  | {
      /**
       * Difference from baseline to the higher multiple in turns.
       */
      high: DecimalWire;
      kind: "absolute";
      /**
       * Difference from baseline to the lower multiple in turns.
       */
      low: DecimalWire;
    }
  | {
      /**
       * Proportion of baseline added to it.
       */
      high: DecimalWire;
      kind: "relative";
      /**
       * Proportion of baseline subtracted from it.
       */
      low: DecimalWire;
    };
/**
 * An explicitly requested corporate DCF sensitivity endpoint.
 */
export type DcfSensitivityEndpoint =
  | {
      /**
       * Signed difference from baseline enterprise value in the same currency.
       */
      change: Money;
      /**
       * Repriced enterprise value in the baseline model currency.
       */
      enterprise_value: Money;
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
 * Method for computing downturn LGD from base (through-the-cycle) LGD.
 */
export type DownturnMethod =
  | {
      stressed_approximation: {
        /**
         * Asset correlation (rho). Typical: 0.10-0.24 per Basel.
         */
        asset_correlation: number;
        /**
         * LGD sensitivity to systematic factor. Typical: 0.3-0.5.
         */
        lgd_sensitivity: number;
        /**
         * Stress quantile for downturn scenario. Typical: 0.999 (99.9th percentile).
         */
        stress_quantile: number;
      };
    }
  | {
      regulatory_floor: {
        /**
         * Flat add-on over base LGD. Typical: 0.05-0.10 (5-10pp).
         */
        add_on: number;
        /**
         * Absolute LGD floor. Typical: 0.10 for secured, 0.25 for unsecured.
         */
        floor: number;
      };
    };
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
 *   error (see [`compute_ecl_weighted_from_curves`]).
 * - [`LgdType::Downturn`]: `LGD_eff = EclConfig::downturn_lgd.adjust(base)`,
 *   applied via [`DownturnLgd::adjust`] on top of `base` (so a scenario
 *   `lgd_override` sets the base and the downturn stress is layered on top
 *   of it):
 *   - Stressed (`DownturnMethod::StressedApproximation`):
 *     `LGD_eff = clamp(base + s·√ρ·Φ⁻¹(q)·√(base·(1−base)), 0, 1)`, core's
 *     documented mean-plus-Bernoulli-stdev approximation (see
 *     `core/src/credit/lgd/downturn.rs` Methodology Note; Frye & Jacobs
 *     (2012) is related literature only, not the formula implemented here).
 *   - Regulatory floor (`DownturnMethod::RegulatoryFloor`):
 *     `LGD_eff = clamp(max(base + add_on, floor), 0, 1)`.
 *
 * # References
 *
 * - Basel Framework CRE36.85-36.90 -- downturn LGD requirement and
 *   regulatory floors.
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
 * Path of a fade to target.
 */
export type ForecastFadeShape = "linear" | "geometric" | "exponential";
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
 * Direction of an extreme over a multi-period horizon target.
 */
export type ExtremeKind = "min" | "max";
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
      period: PeriodId;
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
      period: PeriodId;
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
      periods: PeriodId[];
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
      weight: DecimalWire;
      /**
       * Sourced result before scenario weighting.
       */
      result: ImpairedEclResult;
      status: "measured";
      /**
       * Nonnegative same-currency contribution at the exact scenario weight.
       */
      weighted_allowance: Money;
    }
  | {
      /**
       * Scenario identity, preserved in caller order.
       */
      id: string;
      /**
       * Exact elected scenario probability.
       */
      weight: DecimalWire;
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
      weight: DecimalWire;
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
      closing_reserves: Money;
      kind: "seller_and_refinancing";
      /**
       * Cash required at close to refinance resolved obligations.
       */
      refinancing: Money;
      /**
       * Agreed nonnegative purchase consideration paid to the seller.
       */
      seller_consideration: Money;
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
      spec: CheckSuiteSpec;
    }
  | {
      kind: "lbo";
      /**
       * Node mappings the two merged suites read.
       */
      mappings: LboCheckMappings;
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
      period_id: PeriodId;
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
      amount: Money;
      kind: "enterprise_value";
    }
  | {
      kind: "ebitda_multiple";
      /**
       * Non-negative finite EV / LTM EBITDA multiple (`5.0` means 5.0x).
       */
      multiple: number;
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
 * Status of a scorecard run.
 */
export type ScorecardStatus = "success" | "failed";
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
 * Direction in which a metric should ideally move.
 */
export type TrendDirection = "increasing_is_good" | "decreasing_is_good";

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
  period: PeriodId;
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
 * Verifies that cash-flow-statement capex equals the sum of PP&E additions and intangible additions.
 */
export interface CapexReconciliation {
  /**
   * Capex from the cash flow statement (investing section).
   */
  capex_cf_node: Id;
  /**
   * Optional intangible-asset additions node.
   */
  intangible_additions_node?: Id | null;
  /**
   * Optional PP&E additions node.
   */
  ppe_additions_node?: Id | null;
  /**
   * Sign convention applied to `capex_cf_node`, `ppe_additions_node`,
   * and `intangible_additions_node`. Defaults to
   * [`SignConventionPolicy::MagnitudePositive`].
   */
  sign_convention?: SignConventionPolicy;
  /**
   * Tolerance override; falls back to
   * [`finstack_quant_statements::checks::CheckConfig::default_tolerance`].
   */
  tolerance?: number | null;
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
  maturity?: DateWire | null;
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
  as_of: PeriodId;
  /**
   * Cash balance at the reporting period; `None` without a `cash_node`.
   */
  cash?: Money | null;
  /**
   * Reporting currency every consolidated figure is expressed in.
   */
  currency: Currency;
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
  fx_conversions?: FxConversionRecord[];
  /**
   * EBITDA summed over the LTM window; `None` when the window is short. It
   * is reported when zero or negative, though the ratios are then `None`.
   */
  ltm_ebitda?: Money | null;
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
  near_term_maturities_12m: Money;
  /**
   * Scheduled principal (amortization plus bullet maturities) falling due
   * within 24 calendar months of the reporting period close (including any
   * past-due balances).
   */
  near_term_maturities_24m: Money;
  /**
   * `total_debt` less `cash`; `None` without a `cash_node`. Negative when
   * cash exceeds debt.
   */
  net_debt?: Money | null;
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
  total_commitment: Money;
  /**
   * LTM EBITDA over the LTM total (cash plus PIK) interest of every tranche,
   * in turns; `None` when LTM EBITDA is partial or not positive, or that
   * interest is unavailable or not positive.
   */
  total_coverage?: number | null;
  /**
   * Sum of reporting-currency tranche balances at the reporting period.
   */
  total_debt: Money;
  /**
   * `total_debt` over LTM EBITDA, in turns; `None` when LTM EBITDA is
   * partial or not positive.
   */
  total_leverage?: number | null;
  /**
   * `cash + total_undrawn_capacity` at the reporting period; `None` without
   * a `cash_node`.
   */
  total_liquidity?: Money | null;
  /**
   * Sum of revolving-credit undrawn availability at the reporting period
   * (zero when no revolver availability is present).
   */
  total_undrawn_capacity: Money;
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
 * Outstanding or scheduled principal falling due in one calendar year.
 */
export interface MaturityWallBucket {
  /**
   * Reporting-currency principal amount falling due in `year`.
   */
  amount: Money;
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
  fixed_debt: Money;
  /**
   * Total reporting-currency balance of floating-rate debt tranches.
   */
  floating_debt: Money;
  /**
   * Active pay-fixed swap and interest-rate cap notional in the reporting
   * currency as of the reporting period close.
   */
  hedged_notional: Money;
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
  balance: Money;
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
  commitment?: Money | null;
  /**
   * Total reporting-currency balance of this payment class and every class
   * senior to it.
   */
  cumulative_debt: Money;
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
  lc_outstanding?: Money | null;
  /**
   * `cumulative_debt` over LTM EBITDA, in turns (`3.5` means 3.5x); `None`
   * when LTM EBITDA is partial or not positive.
   */
  leverage?: number | null;
  /**
   * This tranche's cash interest expense summed over the LTM window in the
   * reporting currency; `None` when `ltm_interest` is unavailable.
   */
  ltm_cash_interest?: Money | null;
  /**
   * This tranche's cash plus PIK interest expense summed over the LTM window
   * in the reporting currency; `None` when the window is short or the
   * instrument has no cashflows in one of its periods.
   */
  ltm_interest?: Money | null;
  /**
   * This tranche's PIK interest expense summed over the LTM window in the
   * reporting currency; `None` when `ltm_interest` is unavailable.
   */
  ltm_pik_interest?: Money | null;
  /**
   * Final contractual maturity of the instrument (`None` for perpetual
   * preferred equity or unscheduled claims).
   */
  maturity?: DateWire | null;
  /**
   * Debt balance at the end of the reporting period in the tranche's native
   * currency. For a revolver this is the drawn balance, not the commitment.
   */
  native_balance: Money;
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
  undrawn_capacity?: Money | null;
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
  period: PeriodId;
  /**
   * Optional reporting currency for consolidating multi-currency tranches
   * using the evaluated run's `cs_cashflows.fx_conversions`. Defaults to
   * `cs_cashflows.reporting_currency` when set, or the single shared tranche
   * currency when all tranches match.
   */
  reporting_currency?: Currency | null;
}
/**
 * Configuration for CECL (US GAAP ASC 326) calculation.
 */
export interface CeclConfig {
  /**
   * Time bucket width in years (same as IFRS 9). Default: 0.25.
   * Must be finite and at least 0.0001 years (at most one million buckets
   * for the maximum supported 100-year maturity).
   */
  bucket_width_years: number;
  /**
   * Whether expected losses are discounted at the exposure EIR. Default:
   * true for continuity with the existing PD-LGD-EAD implementation.
   */
  discount_expected_losses?: boolean;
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
   * credit-impaired under CECL. Default: 90.
   */
  impaired_dpd_threshold?: number;
  /**
   * Whether objective qualitative default evidence triggers the
   * credit-impaired CECL shortcut. Default: true.
   */
  impaired_qualitative_triggers_enabled?: boolean;
  /**
   * Expected time to recovery / resolution for credit-impaired exposures,
   * in years. Impaired allowance is current EAD less expected recovery
   * `(1 - LGD) * EAD`, discounted to this horizon when discounting is enabled.
   * Default: 1.0.
   */
  impaired_time_to_recovery_years?: number;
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
  attributes?: Attributes;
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
   * Yield to worst / yield to maturity.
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
   * Optional: Node ID for beginning balance override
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
  statement: statements.StatementResult;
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
  currency: Currency;
  /**
   * All elected period and measure pairs, including unavailable rows.
   */
  rows: CreditMeasureRow[];
  /**
   * Verified statement run that produced both cash flows and period metadata.
   */
  run: RunProvenance;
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
  date: DateWire;
  /**
   * Elected measure for this row.
   */
  measure: CreditMeasure;
  /**
   * Elected reporting period.
   */
  period: PeriodId;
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
  enterprise_value: Money;
  /**
   * Gross debt, cash, preferred equity, minority interest, non-operating
   * assets and named adjustments, in model currency.
   * An authored flat net debt amount is recorded as debt with zero cash.
   */
  equity_bridge?: EquityBridge | null;
  /**
   * Equity value (EV - Net Debt, after discounts)
   */
  equity_value: Money;
  /**
   * Equity value per diluted share (if shares_outstanding was provided)
   */
  equity_value_per_share?: number | null;
  /**
   * Interest-bearing debt less cash in model currency.
   */
  net_debt: Money;
  /**
   * Net non-debt claims to deduct from enterprise value in model currency.
   * A negative balance increases common equity.
   */
  other_equity_claims: Money;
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
  pv_explicit?: Money | null;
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
  terminal_value?: Money | null;
  /**
   * Terminal value (present value)
   */
  terminal_value_pv: Money;
  /**
   * Total valuation discount (DLOM, DLOC, other) deducted after the
   * EV-to-equity bridge; zero when `DcfOptions::valuation_discounts` is unset.
   *
   * `enterprise_value - net_debt - other_equity_claims - valuation_discount` equals
   * `equity_value`, so a bridge built from these three steps reconciles to
   * the reported equity value.
   */
  valuation_discount: Money;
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
 * One explicit forecast period of a DCF: the flow and how it was discounted.
 *
 * Amounts are unrounded `f64` values in the model currency of the owning
 * [`CorporateValuationResult`].
 */
export interface DcfPeriodRow {
  /**
   * Date the flow is discounted from: the last day of the period.
   */
  date: DateWire;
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
  period_id: PeriodId;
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
  check_suite?: CheckSuiteSpec | null;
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
  periods: PeriodId[];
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
  amount: Money;
  /**
   * Reported calendar close matched to an exact model period.
   */
  date: DateWire;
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
  as_of: DateWire;
  /**
   * Single reporting currency shared by authored cashflows, bridges and the model.
   */
  currency: Currency;
  /**
   * Latest publication date eligible for the statement run, inclusive.
   */
  observed_through: DateWire;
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
  terminal_value: TerminalValueSpec;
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
  equity_bridge?: EquityBridge | null;
  /**
   * Statement flow node whose complete trailing calendar year supplies the
   * [`TerminalValueSpec::ExitMultiple`] metric (default: `None`).
   *
   * When `Some`, sum contiguous actual and forecast periods over the year ending
   * at the last forecast boundary. Values must be finite and monetary. Missing
   * history or a partial boundary requires an explicit annual metric. When `None`, the
   * spec's explicit `terminal_metric` is used. Ignored for Gordon
   * Growth and H-Model terminals.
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
  valuation_discounts?: ValuationDiscounts | null;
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
  terminal_date: DateWire;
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
 * Evidence for an explicitly selected covenant on one observation date.
 */
export interface CovenantAssessment {
  /**
   * Stable covenant instance key.
   */
  covenant_id: string;
  /**
   * Threshold after the active schedule and lender amendments, when applicable.
   */
  effective_threshold?: number | null;
  /**
   * Missing metric identifier when the assessment could not complete.
   */
  missing_metric?: string | null;
  /**
   * Report produced by the engine for an assessed test.
   */
  report?: CovenantReport | null;
  /**
   * Applicability and evidence state of the test.
   */
  state: CovenantAssessmentState;
  /**
   * Effective terms selected on the observation date when applicable.
   */
  terms?: CovenantSpec | null;
}
/**
 * Covenant check result.
 */
export interface CovenantReport {
  /**
   * Actual value of the metric
   */
  actual_value?: number | null;
  /**
   * Stable machine-readable covenant instance identifier.
   */
  covenant_id?: string | null;
  /**
   * Type of covenant being checked
   */
  covenant_type: string;
  /**
   * Details or explanation
   */
  details?: string | null;
  /**
   * Cushion relative to threshold (positive => passing buffer)
   */
  headroom?: number | null;
  /**
   * Signed cushion in the covenant metric's own units when numerically meaningful.
   */
  headroom_raw?: number | null;
  /**
   * Audit stamp: numeric mode, rounding context, and FX policy in force.
   */
  meta?: ResultsMeta;
  /**
   * Whether the covenant passed
   */
  passed: boolean;
  /**
   * Required threshold
   */
  threshold?: number | null;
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
  date: DateWire;
  /**
   * Non-negative monetary debt paydown required to satisfy a max-leverage
   * test (`0` when passing; `debt - threshold * ebitda` when breaching;
   * `None` for non-leverage covenants or when debt/EBITDA bindings are absent).
   */
  debt_paydown_required?: Money | null;
  /**
   * Signed monetary EBITDA cushion before breach (negative when in breach),
   * derived from the bound component nodes in their currency.
   */
  denominator_cushion_amount?: Money | null;
  /**
   * Percentage drop in EBITDA before breaching as a decimal (`0.25` means
   * EBITDA can fall 25% before breach; negative means EBITDA must rise to
   * cure). Computed as `1 - actual / threshold` for max-leverage tests and
   * `1 - threshold / actual` for min-coverage/DSCR tests.
   */
  ebitda_cushion_pct?: number | null;
  /**
   * Non-negative monetary EBITDA equity cure required to satisfy the test
   * (`0` when passing; `debt / threshold - ebitda` for max-leverage breaches
   * and `threshold * service - ebitda` for min-coverage breaches).
   */
  equity_cure_required?: Money | null;
  /**
   * Whether the covenant passed (`None` if unassessed/waived/inactive).
   */
  passed?: boolean | null;
  /**
   * Assessment period identifier.
   */
  period: PeriodId;
  /**
   * Effective covenant threshold after schedules and waivers (`None` if unassessed).
   */
  threshold?: number | null;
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
 * Flags periods where a coverage ratio (e.g.
 */
export interface CoverageFloorCheck {
  /**
   * Denominator node (e.g. interest expense, total debt service).
   */
  denominator_node: Id;
  /**
   * Minimum ratio before an error is issued.
   */
  min_error: number;
  /**
   * Minimum ratio before a warning is issued.
   */
  min_warning: number;
  /**
   * Numerator node (e.g. EBITDA, cash flow available for debt service).
   */
  numerator_node: Id;
  [k: string]: unknown;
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
  currency?: Currency | null;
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
   * `(TTM EBITDA - TTM CapEx) / TTM interest` using `cash_interest_node` when
   * configured or `interest_expense_node` otherwise.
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
 * Explicit statement node bindings for credit assessment ratios and liquidity.
 */
export interface CreditAssessmentConfig {
  /**
   * Optional statement node holding single-period capital expenditures (positive).
   */
  capex_node?: string | null;
  /**
   * Optional statement node holding single-period cash interest (excluding PIK)
   * for cash interest coverage.
   */
  cash_interest_node?: string | null;
  /**
   * Optional statement node holding period-end cash for net leverage.
   */
  cash_node?: string | null;
  /**
   * Statement node holding period-end gross debt (e.g., `"total_debt"`).
   */
  debt_node: string;
  /**
   * Statement node holding single-period EBITDA (summed over TTM).
   */
  ebitda_node: string;
  /**
   * Optional statement node holding single-period free cash flow.
   */
  fcf_node?: string | null;
  /**
   * Statement node holding single-period statement interest expense (summed over TTM).
   */
  interest_expense_node: string;
  /**
   * Optional statement node holding period-end total liquidity (cash + undrawn revolver).
   */
  liquidity_node?: string | null;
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
  currency: Currency;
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
  periods: PeriodId[];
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
 * Maps node IDs for credit underwriting analysis.
 *
 * Used by [`super::suites::credit_underwriting_checks`] to build leverage,
 * coverage, cash-flow, and trend checks. Unknown JSON keys are rejected, so
 * a misspelled optional key fails instead of silently disabling its check.
 */
export interface CreditMapping {
  /**
   * Monthly cash burn node (for liquidity runway).
   */
  cash_burn_node?: Id | null;
  /**
   * Cash / liquidity node.
   */
  cash_node?: Id | null;
  /**
   * Comparison and reporting policy of the suite. Identities are compared
   * exactly unless a tolerance is stated here.
   */
  config?: CheckConfig;
  /**
   * Minimum coverage ratio that triggers a warning; defaults to `1.5`.
   */
  coverage_min_warn?: number | null;
  /**
   * Total debt node.
   */
  debt_node: Id;
  /**
   * EBITDA node.
   */
  ebitda_node: Id;
  /**
   * Free cash flow node.
   */
  fcf_node?: Id | null;
  /**
   * Interest expense node.
   */
  interest_expense_node: Id;
  /**
   * `(min, max)` leverage warning range; defaults to `(0.0, 6.0)`.
   *
   * @minItems 2
   * @maxItems 2
   */
  leverage_warn?: [number, number] | null;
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
  provenance: RunProvenance;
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
  enterprise_value: Money;
  /**
   * Common equity value after bridge and discounts.
   */
  equity_value: Money;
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
  enterprise_value: Money;
  /**
   * R-7 common-equity sample quantile.
   */
  equity_value: Money;
  /**
   * Requested probability as a fraction between zero and one.
   */
  probability: number;
}
/**
 * Decimal-rate distances in the low and high directions from an admitted rate.
 */
export interface DcfRateShocks {
  /**
   * Positive difference from the baseline to the requested higher rate.
   */
  high: DecimalWire;
  /**
   * Positive difference from the baseline to the requested lower rate.
   */
  low: DecimalWire;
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
  baseline_enterprise_value: Money;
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
  baseline_enterprise_value: Money;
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
 * Verifies PP&E(t) = PP&E(t−1) + Capex(t) − D&A(t) − Disposals(t).
 */
export interface DepreciationReconciliation {
  /**
   * Capital expenditures node (cash flow statement / investing).
   */
  capex_node: Id;
  /**
   * D&A expense node (income statement).
   */
  depreciation_expense_node: Id;
  /**
   * Optional asset disposals node.
   */
  disposals_node?: Id | null;
  /**
   * PP&E balance node (balance sheet).
   */
  ppe_node: Id;
  /**
   * Sign convention applied to `capex_node`,
   * `depreciation_expense_node`, and `disposals_node`. Defaults to
   * [`SignConventionPolicy::MagnitudePositive`].
   */
  sign_convention?: SignConventionPolicy;
  /**
   * Tolerance override; falls back to
   * [`finstack_quant_statements::checks::CheckConfig::default_tolerance`].
   */
  tolerance?: number | null;
  [k: string]: unknown;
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
 * Verifies that dividends on the cash flow statement equal the dividends charged against equity.
 */
export interface DividendReconciliation {
  /**
   * Dividends paid node (cash flow statement, financing).
   */
  dividends_cf_node: Id;
  /**
   * Dividends node (equity / retained earnings schedule).
   */
  dividends_equity_node: Id;
  /**
   * Sign convention applied to both dividend inputs. Defaults to
   * [`SignConventionPolicy::MagnitudePositive`].
   */
  sign_convention?: SignConventionPolicy;
  /**
   * Tolerance override; falls back to
   * [`finstack_quant_statements::checks::CheckConfig::default_tolerance`].
   */
  tolerance?: number | null;
  [k: string]: unknown;
}
/**
 * Downturn LGD adjuster.
 *
 * Wraps a base LGD estimate and applies a downturn adjustment method
 * to produce a stressed LGD for capital calculations.
 */
export interface DownturnLgd {
  /**
   * Downturn adjustment method.
   */
  method: DownturnMethod;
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
  downturn_lgd?: DownturnLgd | null;
  /**
   * LGD methodology label; see [`LgdType`] for the formulas each variant
   * applies and the companion field it requires.
   */
  lgd_type: LgdType;
  /**
   * Staging configuration for IFRS 9.
   */
  staging: StagingConfig;
  /**
   * Cycle-average LGD used when `lgd_type == `[`LgdType::ThroughTheCycle`].
   */
  ttc_lgd?: number | null;
}
/**
 * Configuration for IFRS 9 stage classification.
 *
 * Controls the quantitative and qualitative thresholds used in the staging
 * waterfall, plus curing rules for step-down from higher stages.
 *
 * Every field may be omitted from the serde document: an omitted field takes
 * its value from [`StagingConfig::default`] (the embedded default IFRS 9
 * policy). An explicit `null` `pd_delta_relative` disables the relative
 * trigger. Unknown keys are rejected.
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
  cure_periods_stage2_to_1?: number;
  /**
   * Curing configuration: minimum consecutive performing periods
   * required to move from Stage 3 to Stage 2. Default: 12.
   *
   * The default matches the EBA GL on default probation window of
   * 12 months for cure out of default (EBA/GL/2016/07 §71–§72). If
   * your internal policy uses a shorter probation, override this
   * field explicitly.
   */
  cure_periods_stage3_to_2?: number;
  /**
   * DPD threshold for Stage 2 backstop (IFRS 9 B5.5.19 rebuttable
   * presumption). Default: 30.
   */
  dpd_stage2_threshold?: number;
  /**
   * DPD threshold for Stage 3 (absolute backstop). Default: 90.
   */
  dpd_stage3_threshold?: number;
  /**
   * Absolute PD increase threshold for SICR (e.g., 0.01 = 1 pp).
   * If the lifetime PD has increased by more than this amount since
   * origination, the exposure is classified as Stage 2.
   */
  pd_delta_absolute?: number;
  /**
   * Relative PD increase threshold for SICR (e.g., 2.0 = PD doubled).
   * `Some(threshold)` applies current_pd / origination_pd > threshold;
   * the threshold must be finite and non-negative. `None` disables this
   * trigger. Positive current PD against zero origination PD is undefined
   * and errors when this trigger is enabled; both PDs zero mean no increase.
   * Default: `Some(2.0)`.
   */
  pd_delta_relative?: number | null;
  /**
   * Whether any qualitative SICR flag triggers Stage 2.
   */
  qualitative_triggers_enabled?: boolean;
  /**
   * Rating downgrade notches that trigger Stage 2 (IFRS 9 B5.5.17(f):
   * external credit rating downgrade as a SICR indicator).
   *
   * [`classify_stage_from_curves`] fires [`StagingTrigger::RatingDowngrade`] when
   * `position(current) - position(origination) >= rating_downgrade_notches`
   * on the configured scale (see [`Self::rating_scale_labels`]). Example:
   * 3 means a 3-notch downgrade from origination triggers SICR. A `0`
   * threshold disables the trigger entirely.
   */
  rating_downgrade_notches?: number;
  /**
   * Ordered rating-scale labels (best -> worst) used to count downgrade
   * notches for the `rating_downgrade_notches` trigger. When `None`, the
   * core 10-state S&P/Fitch scale (AAA, AA, A, BBB, BB, B, CCC, CC, C, D)
   * is used. Ratings not present on the scale never fire the trigger.
   */
  rating_scale_labels?: string[] | null;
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
  stage3_qualitative_triggers_enabled?: boolean;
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
  meta?: ResultsMeta;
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
  weight: DecimalWire;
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
  weight: DecimalWire;
}
/**
 * Verifies that the effective tax rate (tax expense / pretax income) falls within an expected range.
 */
export interface EffectiveTaxRateCheck {
  /**
   * Expected (min, max) for the effective tax rate (decimals, e.g. 0.15..0.40).
   *
   * @minItems 2
   * @maxItems 2
   */
  expected_range: [number, number];
  /**
   * Pretax income node.
   */
  pretax_income_node: Id;
  /**
   * Tax expense node.
   */
  tax_expense_node: Id;
  [k: string]: unknown;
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
   * component is listed once with `operation` unset.
   */
  breakdown: ExplanationStep[];
  /**
   * Final calculated value; non-finite values serialize as `"nan"`,
   * `"inf"` or `"-inf"`.
   */
  final_value: NonFiniteF64Wire;
  /**
   * The node's forecast specification (method and parameters) when
   * `source` is `forecast`; `None` for every other source.
   */
  forecast?: ForecastSpec | null;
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
  node_type: NodeType;
  /**
   * Period being explained
   */
  period_id: PeriodId;
  /**
   * Value source selected for the cell under the
   * `Value > Forecast > Formula` precedence: `value` (the explicit value
   * stored on the node), `forecast` or `formula`.
   *
   * Read from the result cell; `None` when no source was selected (a
   * masked or missing cell, or one left unavailable before a source was
   * chosen) and for hand-built results.
   */
  source?: CellSource | null;
  [k: string]: unknown;
}
/**
 * Step in a calculation breakdown.
 */
export interface ExplanationStep {
  /**
   * Component identifier (e.g., "revenue")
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
  value: NonFiniteF64Wire;
  [k: string]: unknown;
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
 * A single credit exposure for ECL computation.
 */
export interface Exposure {
  /**
   * Credit-conversion factor applied to [`Self::undrawn`], as a decimal
   * in `[0, 1]`. Default [`DEFAULT_REVOLVER_CCF`] (0.75, Basel IRB
   * revolver). Unused when `undrawn` is zero.
   */
  ccf?: number;
  /**
   * Number of consecutive performing periods since last Stage 2/3
   * classification. Used for curing logic. Default `0` (no cure history).
   */
  consecutive_performing_periods?: number;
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
   * Segment keys for portfolio aggregation (product type, geography, rating
   * bucket, etc.). Empty vec means "unclassified". Default empty.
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
 * Tracks consecutive periods of negative free cash flow and flags at configurable thresholds.
 */
export interface FcfSignCheck {
  /**
   * Number of consecutive negative periods before an error.
   */
  consecutive_negative_error: number;
  /**
   * Number of consecutive negative periods before a warning.
   */
  consecutive_negative_warning: number;
  /**
   * Free cash flow node.
   */
  fcf_node: Id;
  [k: string]: unknown;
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
  mae: NonFiniteF64Wire;
  /**
   * Mean Absolute Percentage Error: average of |actual - forecast| / |actual| × 100
   *
   * Interpretation: Average error as a percentage. Scale-independent.
   * Be cautious when actual values are near zero (can produce extreme values).
   * The implementation treats `|actual| < ZERO_TOLERANCE` as a zero-weight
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
   * `|actual| >= ZERO_TOLERANCE`). Always `<= n`.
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
  rmse: NonFiniteF64Wire;
  /**
   * Symmetric Mean Absolute Percentage Error:
   * `mean( |a - f| / ((|a| + |f|) / 2) ) × 100`.
   *
   * Bounded in `[0, 200]` for available observations. Preferred over MAPE
   * when the actual series contains zeros or near-zeros. Terms whose
   * denominator is below `ZERO_TOLERANCE` are skipped. Returns `None` when
   * every denominator is below that threshold.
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
  start: PeriodId;
}
/**
 * A projected covenant breach.
 */
export interface FutureBreach {
  /**
   * Date of the breach
   */
  breach_date: DateWire;
  /**
   * Probability of breach (if stochastic)
   */
  breach_probability: number;
  /**
   * Human-readable covenant description.
   */
  covenant_description: string;
  /**
   * Stable covenant instance identifier.
   */
  covenant_id: string;
  /**
   * Headroom (negative means breach), if meaningful and finite.
   */
  headroom?: number | null;
  /**
   * Signed cushion in the metric's own units when numerically meaningful.
   */
  headroom_raw?: number | null;
  /**
   * Projected value, if finite.
   */
  projected_value?: number | null;
  /**
   * Threshold value
   */
  threshold: number;
}
/**
 * Outcome of a `goal_seek` solve.
 */
export interface GoalSeekResult {
  /**
   * Target observed in a fresh run at the returned driver.
   */
  achieved_value: AmountOrScalar;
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
  model?: statements.FinancialModelSpec | null;
  /**
   * Provenance for the input statement run.
   */
  original_run: RunProvenance;
  /**
   * Achieved target less requested target, in target units.
   */
  residual: AmountOrScalar;
  /**
   * Provenance for the fresh run at the reported typed driver.
   */
  solved_run: RunProvenance;
  /**
   * Exact reported driver in its native units (node units for `Cell` and
   * `Absolute`/`Additive` paths; scalar percentage for `MultiplicativePct`;
   * scalar basis points for `CurveParallelBp`).
   */
  solved_value: AmountOrScalar;
  /**
   * Elected absolute tolerance in target units.
   */
  target_tolerance: AmountOrScalar;
  /**
   * Requested amount or scalar in target units.
   */
  target_value: AmountOrScalar;
}
/**
 * Driver (single cell, forecast path, or parallel rate curve shift), target (cell or horizon min/max), tolerances, and search bounds of a `goal_seek` solve.
 */
export interface GoalSeekSpec {
  /**
   * Market pricing day for all trial and final statement evaluations.
   */
  as_of: DateWire;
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
  observed_through: DateWire;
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
  target_tolerance: AmountOrScalar;
  /**
   * Desired amount or scalar, in the target's native units.
   */
  target_value: AmountOrScalar;
  /**
   * Return the validated trial model with the verified driver installed.
   */
  update_model: boolean;
}
/**
 * Flags line items whose period-over-period growth exceeds configurable upper / lower bounds.
 */
export interface GrowthRateConsistency {
  /**
   * Maximum negative growth rate as a decimal (e.g. −0.30 = −30 %).
   */
  max_decline_pct: number;
  /**
   * Maximum positive growth rate as a decimal (e.g. 0.50 = 50 %).
   */
  max_period_growth_pct: number;
  /**
   * Nodes to monitor for growth-rate plausibility.
   */
  nodes: Id[];
  /**
   * Which periods to check.
   */
  scope: PeriodScope;
  [k: string]: unknown;
}
/**
 * Signed recovery shortfall and nonnegative credit-impaired allowance.
 */
export interface ImpairedEclResult {
  /**
   * Nonnegative reported allowance on the same currency basis.
   */
  allowance: Money;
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
  present_value_recovery: Money;
  /**
   * Approved estimated cash recovery and its receipt date.
   */
  recovery: RecoveryEvidence;
  /**
   * Carrying amount less discounted recovery before the nonnegative allowance floor.
   */
  signed_shortfall: Money;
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
  carrying_amount: Money;
  /**
   * Approved source observation or subledger position.
   */
  carrying_amount_source: string;
  /**
   * Elected annual effective original EIR as an exact decimal rate, above -100%.
   */
  effective_interest_rate: DecimalWire;
  /**
   * Exposure identity from the approved reporting population.
   */
  exposure_id: string;
  /**
   * Year-fraction convention used to discount dated recovery cash.
   */
  recovery_day_count: DayCount;
  /**
   * Effective reporting date for the carrying amount and discounting.
   */
  reporting_date: DateWire;
}
/**
 * Dated expected recovery assessed on the same exposure and currency basis.
 */
export interface RecoveryEvidence {
  /**
   * Nonnegative expected cash recovery in the exposure currency.
   */
  amount: Money;
  /**
   * Date when the recovery cash is expected to be received.
   */
  date: DateWire;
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
  weight: DecimalWire;
}
/**
 * Reconciles interest expense against debt balances or the capital-structure interest schedule.
 */
export interface InterestExpenseReconciliation {
  /**
   * Optional capital-structure interest node for direct comparison.
   */
  cs_interest_node?: Id | null;
  /**
   * Debt-balance / rate pairs: `(balance_node, optional_rate_node)`.
   */
  debt_balance_nodes: [Id, Id | null][];
  /**
   * Interest expense node (income statement).
   */
  interest_expense_node: Id;
  /**
   * Tolerance expressed as a fraction (default 0.05 = 5 %).
   */
  tolerance_pct?: number | null;
  [k: string]: unknown;
}
/**
 * Node-id mappings from which the LBO model check suite is built.
 *
 * The suite runs against the same evaluated statement results used for the
 * transaction arithmetic, so the report and the returns describe one
 * evaluation.
 */
export interface LboCheckMappings {
  /**
   * Credit node mapping used for the leverage and coverage checks.
   */
  credit: CreditMapping;
  /**
   * Three-statement node mapping (balance sheet, income statement, cash flow).
   */
  three_statement: ThreeStatementMapping;
}
/**
 * Maps node IDs for a three-statement financial model (income statement,
 * balance sheet, cash flow statement).
 *
 * Required nodes must always be populated. Optional nodes (`Option<NodeId>`)
 * enable additional checks when present; the suite factory will skip the
 * corresponding check when the node is `None`. Unknown JSON keys are
 * rejected, so a misspelled optional key fails instead of silently
 * disabling its check.
 */
export interface ThreeStatementMapping {
  /**
   * Total-assets nodes (balance sheet).
   */
  assets_nodes: Id[];
  /**
   * Capital expenditures node (cash flow statement).
   */
  capex_node?: Id | null;
  /**
   * Cash / cash-equivalents node (balance sheet).
   */
  cash_node: Id;
  /**
   * Cash from financing node (cash flow statement).
   */
  cff_node?: Id | null;
  /**
   * Cash from investing node (cash flow statement).
   */
  cfi_node?: Id | null;
  /**
   * Cash from operations node (cash flow statement).
   */
  cfo_node?: Id | null;
  /**
   * Comparison and reporting policy of the suite. Identities are compared
   * exactly unless a tolerance is stated here.
   */
  config?: CheckConfig;
  /**
   * Capital-structure interest node; when present the interest
   * reconciliation compares against it directly instead of testing an
   * implied rate.
   */
  cs_interest_node?: Id | null;
  /**
   * Current-asset nodes summed into net working capital.
   */
  current_assets_nodes?: Id[];
  /**
   * Current-liability nodes summed into net working capital.
   */
  current_liabilities_nodes?: Id[];
  /**
   * Debt-balance / optional-rate pairs used to test the implied interest
   * rate against `interest_expense_node`.
   */
  debt_balance_nodes?: [Id, Id | null][];
  /**
   * Depreciation / amortization expense node (income statement).
   */
  depreciation_node?: Id | null;
  /**
   * Dividends charged against equity (balance sheet / equity roll-forward);
   * enables the dividend reconciliation together with `dividends_node`.
   */
  dividends_equity_node?: Id | null;
  /**
   * Dividends paid node (cash flow statement / financing).
   */
  dividends_node?: Id | null;
  /**
   * Total-equity nodes (balance sheet).
   */
  equity_nodes: Id[];
  /**
   * Intangible-asset additions node; enables the capex reconciliation
   * together with `capex_node`.
   */
  intangible_additions_node?: Id | null;
  /**
   * Interest expense node (income statement).
   */
  interest_expense_node?: Id | null;
  /**
   * Total-liabilities nodes (balance sheet).
   */
  liabilities_nodes: Id[];
  /**
   * Net income node (income statement).
   */
  net_income_node: Id;
  /**
   * Opening cash at the start of the model's first period. The cash
   * roll-forward runs only when it and `total_cf_node` are both given.
   */
  opening_cash?: DatedOpening | null;
  /**
   * Opening retained earnings at the start of the model's first period.
   * The retained-earnings reconciliation runs only when it is given.
   */
  opening_retained_earnings?: DatedOpening | null;
  /**
   * PP&E additions node; enables the capex reconciliation together with
   * `capex_node`.
   */
  ppe_additions_node?: Id | null;
  /**
   * PP&E balance node (balance sheet).
   */
  ppe_node?: Id | null;
  /**
   * Pre-tax income node (income statement).
   */
  pretax_income_node?: Id | null;
  /**
   * Retained earnings node (balance sheet).
   */
  retained_earnings_node: Id;
  /**
   * Income tax expense node (income statement).
   */
  tax_expense_node?: Id | null;
  /**
   * Total cash flow node (cash flow statement).
   */
  total_cf_node?: Id | null;
  /**
   * Change-in-working-capital node (cash flow statement, operating).
   */
  wc_change_cf_node?: Id | null;
}
/**
 * Actual closing proceeds and contractual opening face.
 */
export interface LboDebtFunding {
  /**
   * Actual cash proceeds credited at closing, in transaction currency.
   */
  cash_proceeds: Money;
  /**
   * Unique identity matching the source debt instrument.
   */
  name: string;
  /**
   * Contractual face outstanding immediately after closing.
   */
  opening_face: Money;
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
  multiple: DecimalWire;
  /**
   * Exact node name supplying the elected earnings amount in transaction currency.
   */
  node: string;
  /**
   * Existing statement period containing the closing observation.
   */
  period: PeriodId;
}
/**
 * Signed exit equity and available sized and funded returns.
 */
export interface LboExitBridge {
  /**
   * Enterprise value less debt and claims, before the equity option floor.
   */
  common_equity_residual: Money;
  /**
   * Enterprise value at the elected exit date.
   */
  enterprise_value: Money;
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
  net_debt: Money;
  /**
   * Other signed claims deducted ahead of common equity.
   */
  other_claims: Money;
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
  sponsor_proceeds: Money;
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
  closing_credits: Money;
  /**
   * Effective investment and refinancing date.
   */
  date: DateWire;
  /**
   * Admitted cash debt sources and their separately identified opening face.
   */
  debt: LboDebtFunding[];
  /**
   * Actual sponsor cash committed at entry, or absent for a sizing case.
   */
  sponsor_commitment?: Money | null;
  /**
   * Nonnegative adviser, financing, and transaction expenses paid at close.
   */
  transaction_fees: Money;
}
/**
 * Reconciled funding gap and identified debt proportions.
 */
export interface LboFundingResult {
  /**
   * Total transaction cash uses after separately authored credits.
   */
  cash_uses: Money;
  /**
   * Total explicitly committed cash sources when a sponsor commitment is supplied.
   */
  committed_cash_sources?: Money | null;
  /**
   * Cash proceeds from all admitted debt sources.
   */
  debt_cash_proceeds: Money;
  /**
   * Uses less committed cash sources. A positive amount is a shortage.
   */
  funding_gap?: Money | null;
  /**
   * Contractual face outstanding at entry, separate from proceeds.
   */
  opening_debt_face: Money;
  /**
   * Uses less debt cash proceeds, before applying sponsor cash.
   */
  required_sponsor_cash: Money;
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
   * Earnings basis and matching purchase multiple on the entry date.
   */
  entry: LboEarnings;
  /**
   * Projected earnings basis and exit multiple at the elected exit date.
   */
  exit: LboEarnings;
  /**
   * Exact projected cash node eligible in the exit equity bridge.
   */
  exit_cash_node: string;
  /**
   * Exact projected non-debt claims or selling costs payable ahead of equity.
   */
  exit_claims_node?: string | null;
  /**
   * Exact projected closing debt node, measured as financing face.
   */
  exit_debt_node: string;
  /**
   * Exit date in the verified projected statement.
   */
  exit_valuation_date: DateWire;
  /**
   * Date, actual closing uses and named admissible cash sources.
   */
  funding: LboFunding;
  /**
   * When `true`, read dated interim sponsor equity distributions from the
   * evaluated capital-structure waterfall (`cs_cashflows.equity_distribution`).
   * Mutually exclusive with `interim_distributions_node`.
   */
  include_waterfall_equity_distributions?: boolean;
  /**
   * Optional statement node holding dated interim sponsor equity distributions
   * (nonnegative monetary inflows between `entry_date` and `exit_valuation_date`).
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
  checks?: CheckReport | null;
  /**
   * Effective closing date used for the initial funding bridge.
   */
  entry_date: DateWire;
  /**
   * Resolved reported entry earnings in the transaction currency.
   */
  entry_earnings: Money;
  /**
   * Entry enterprise value from the elected purchase multiple.
   */
  entry_enterprise_value: Money;
  /**
   * Signed exit residual and applicable sponsor returns.
   */
  exit: LboExitBridge;
  /**
   * Projected earnings in the same currency.
   */
  exit_earnings: Money;
  /**
   * Projected exit date used for the common-equity bridge.
   */
  exit_valuation_date: DateWire;
  /**
   * Reconciled initial uses, cash proceeds, opening face and funding gap.
   */
  funding: LboFundingResult;
  /**
   * Accepted statement run for all financial inputs and checks.
   */
  run: RunProvenance;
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
  end?: PeriodId | null;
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
  start: PeriodId;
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
  start: PeriodId;
}
/**
 * Flags periods where Debt / TTM EBITDA falls outside configurable warning and error ranges.
 */
export interface LeverageRangeCheck {
  /**
   * Total debt node.
   */
  debt_node: Id;
  /**
   * EBITDA node.
   */
  ebitda_node: Id;
  /**
   * `(min, max)` range that triggers an error when exceeded.
   *
   * @minItems 2
   * @maxItems 2
   */
  error_range: [number, number];
  /**
   * `(min, max)` range that triggers a warning when exceeded.
   *
   * @minItems 2
   * @maxItems 2
   */
  warn_range: [number, number];
  [k: string]: unknown;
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
   * Period §163(j) interest deductibility ceiling (`max(ati, 0) * interest_limit_pct`).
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
   * `nol_utilization_cap_pct`.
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
  interest_limit_pct?: number;
  /**
   * Maximum decimal share of positive pre-NOL taxable income offsettable by
   * NOL carryforwards (e.g., `0.80` for 80% under post-TCJA US IRC §172;
   * must lie in `[0.0, 1.0]`).
   */
  nol_utilization_cap_pct?: number;
  /**
   * Optional opening disallowed-interest carryforward entering the first
   * model period, in the same currency or scalar unit as `interest_expense_node`.
   * Defaults to zero when `None`.
   */
  opening_disallowed_interest?: AmountOrScalar | null;
  /**
   * Optional opening NOL carryforward entering the first model period, in
   * the same currency or scalar unit as `ebit_node`. Defaults to zero when `None`.
   */
  opening_nol?: AmountOrScalar | null;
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
 * Estimates the liquidity runway in months and flags periods that fall below configurable warning and error thresholds.
 */
export interface LiquidityRunwayCheck {
  /**
   * Cash burn rate node (positive = burning cash).
   */
  cash_burn_node: Id;
  /**
   * Cash balance node.
   */
  cash_node: Id;
  /**
   * Minimum runway (in months) before an error.
   */
  min_months_error: number;
  /**
   * Minimum runway (in months) before a warning.
   */
  min_months_warning: number;
  [k: string]: unknown;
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
 * Parameter to vary in sensitivity analysis.
 *
 * The wire form carries `target` plus exactly one of `perturbations` (direct
 * shock values in the target's units) or `pct_range` (percentage moves of
 * `base_value`, converted on deserialization as by [`Self::with_percentages`]);
 * it always serializes `perturbations`.
 */
export interface ParameterSpec {
  /**
   * Base value in target units (`0.0` default for relative shifts and curve bumps).
   */
  base_value?: number;
  /**
   * Percentage moves of `base_value` (`10.0` is a 10% increase), each
   * converted as `base_value * (1 + pct / 100)`; give exactly one of
   * `perturbations` and `pct_range`.
   */
  pct_range?: number[] | null;
  /**
   * Direct shock values applied to `target`; give exactly one of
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
 * Rating-keyed map of cumulative PD curves.
 */
export interface RatingPdMap {
  /**
   * Cumulative PD curves keyed by the rating label
   * [`PdTermStructure::cumulative_pd`] looks up. Lookup uses the map
   * key; the curve's own rating label need not match the key.
   */
  curves: {
    [k: string]: RawPdCurve;
  };
}
/**
 * Raw user-supplied PD term structure with linear interpolation.
 *
 * Use this when you have a discrete set of cumulative PD observations
 * (e.g., from internal rating model output) rather than a parametric
 * hazard curve or transition matrix.
 *
 * # Interpolation
 *
 * - Knots must be sorted by time and monotonically increasing in PD.
 * - For `t` before the first knot, cumulative PD is 0.
 * - For `t` after the last knot, cumulative PD is flat-extrapolated.
 * - Between knots, linear interpolation is applied.
 *
 * # Deserialization
 *
 * Deserialization is validating: JSON inputs go through the same invariant
 * checks as [`RawPdCurve::new`] (first knot at `(0.0, 0.0)`, strictly
 * increasing times, monotone PDs in `[0, 1]`) and unknown fields are
 * rejected.
 */
export interface RawPdCurve {
  knots: [number, number][];
  rating: string;
}
/**
 * Recovery allocation results for a single valuation case.
 */
export interface RecoveryCaseResult {
  /**
   * Restructuring and professional fees deducted (`enterprise_value * admin_cost_pct`).
   */
  admin_costs: Money;
  /**
   * Valuation case label.
   */
  case_name: string;
  /**
   * Net value distributed down the waterfall (`max(0, enterprise_value - admin_costs + eligible_cash)`).
   */
  distributable_value: Money;
  /**
   * Estate cash added to distributable value (including retained revolver
   * draws under `FullDrawCashRetained`).
   */
  eligible_cash: Money;
  /**
   * Reorganization enterprise value before fees and cash.
   */
  enterprise_value: Money;
  /**
   * Identifiers of all fulcrum tranches (`0 < recovered < claim`).
   */
  fulcrum_tranche_ids: string[];
  /**
   * Residual value left for common equity (`distributable_value - total_recovered`).
   */
  residual_equity_value: Money;
  /**
   * Sum of default claims across all tranches.
   */
  total_claims: Money;
  /**
   * Sum of recoveries across all tranches.
   */
  total_recovered: Money;
  /**
   * Aggregate debt recovery fraction (`total_recovered / total_claims`);
   * `None` when `total_claims == 0`.
   */
  total_recovery_pct?: number | null;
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
  claim: Money;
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
  equity_cushion_before_impairment: Money;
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
  recovered: Money;
  /**
   * `recovered / claim` as a decimal in `[0, 1]` (`None` when `claim == 0`).
   */
  recovery_pct?: number | null;
  /**
   * Unrecovered deficiency (`claim - recovered`).
   */
  shortfall: Money;
}
/**
 * Default claim sizing, attachment/detachment points, and optional market
 * creation metrics for one tranche in a [`RecoveryWaterfallReport`].
 */
export interface RecoveryTrancheClaim {
  /**
   * Accrued interest plus interest arrears added to the claim (zero when
   * `include_accrued_interest` is `false` or for off-instrument claims).
   */
  accrued_claim: Money;
  /**
   * Sum of `total_claim` across all ranks strictly senior to `rank`.
   */
  attachment_amount: Money;
  /**
   * `attachment_amount / ltm_ebitda` in turns (`None` if LTM EBITDA is
   * unavailable or not positive).
   */
  attachment_multiple?: number | null;
  /**
   * Reporting-currency principal balance from [`capital_structure_summary`].
   */
  balance: Money;
  /**
   * Sum of `total_claim` across `rank` and all ranks senior to it.
   */
  detachment_amount: Money;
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
  market_value?: Money | null;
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
  revolver_draw_claim: Money;
  /**
   * Total default claim (`balance + accrued_claim + revolver_draw_claim`).
   */
  total_claim: Money;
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
  as_of: PeriodId;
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
  currency: Currency;
  /**
   * LTM EBITDA from the underlying capital-structure summary.
   */
  ltm_ebitda?: Money | null;
}
/**
 * Enterprise-value and EBITDA-multiple recovery waterfall specification with revolver draw, admin cost, and market price assumptions.
 */
export interface RecoveryWaterfallSpec {
  /**
   * Restructuring and professional fees as a decimal fraction of enterprise
   * value in `[0.0, 1.0)` (default `0.0`, e.g., `0.05` = 5% admin costs).
   */
  admin_cost_pct?: number;
  /**
   * Non-empty list of reorganization enterprise valuation cases to evaluate.
   */
  cases: RecoveryValuationCase[];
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
    [k: string]: ForecastSpec;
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
    [k: string]: AmountOrScalar;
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
   * in that period. Across a parent chain the child's per-period value wins
   * for that (node, period), but a child's model-wide override does not
   * clear a parent's per-period overrides for other periods.
   */
  period_overrides?: {
    [k: string]: {
      [k: string]: AmountOrScalar;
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
   * Percentage variance (fraction): `abs_var / baseline`.
   *
   * When the baseline is effectively zero this is `None` (Options
   * serialize as JSON `null`) rather than a spurious `0.0`, which
   * previously hid meaningful absolute deltas whenever the
   * denominator was small. Reporting layers should interpret a
   * `None` as "undefined / not meaningful" and fall back to the
   * absolute variance.
   */
  pct_var?: number | null;
  /**
   * Period identifier (e.g. `"2025Q1"`).
   */
  period: PeriodId;
  [k: string]: unknown;
}
/**
 * Evaluated results for all scenarios in a `ScenarioSet`.
 */
export interface ScenarioResults {
  [k: string]: statements.StatementResult;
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
 * Configuration for credit scorecard analysis.
 */
export interface ScorecardConfig {
  /**
   * List of metrics to evaluate
   */
  metrics?: ScorecardMetric[];
  /**
   * Minimum acceptable rating (optional)
   */
  min_rating?: string | null;
  /**
   * Period to rate, as a parseable `PeriodId` string (e.g. `"2025Q4"`).
   *
   * When `None`, the scorecard rates the last *actual* period in the model
   * if any exists, otherwise the last model period. Metric formulas see
   * only periods up to (and including) the rated period as history.
   */
  period?: string | null;
  /**
   * Id of the scale in the supplied registry; lookup ignores outer
   * whitespace and ASCII case. Required: there is no default scale.
   */
  rating_scale: string;
}
/**
 * Definition of a scorecard metric.
 */
export interface ScorecardMetric {
  /**
   * Description
   */
  description?: string | null;
  /**
   * Formula to calculate the metric (DSL syntax)
   */
  formula: string;
  /**
   * Metric name
   */
  name: string;
  /**
   * Rating thresholds: rating → [min, max]
   */
  thresholds?: {
    /**
     * @minItems 2
     * @maxItems 2
     */
    [k: string]: [number, number];
  };
  /**
   * Weight in overall score (0.0 to 1.0)
   */
  weight?: number;
}
/**
 * Report produced by `CreditScorecardExtension::execute`.
 */
export interface ScorecardReport {
  /**
   * Structured output (rating, total_score, metric_scores, rating_scale).
   * With no usable positive-weight evidence, rating and total_score are
   * null, partial is true, and status is Failed.
   */
  data?: {
    [k: string]: unknown;
  };
  /**
   * Errors (per-metric failures)
   */
  errors?: string[];
  /**
   * Human-readable summary
   */
  message: string;
  /**
   * Overall execution status
   */
  status: ScorecardStatus;
  /**
   * Warnings (non-fatal)
   */
  warnings?: string[];
  [k: string]: unknown;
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
  baseline?: statements.StatementResult | null;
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
  results: statements.StatementResult;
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
 * Effective covenant terms and available evidence by dated period.
 */
export interface StatementCovenantAssessment {
  /**
   * Historical and projected observations in request order.
   */
  periods: StatementCovenantPeriod[];
  /**
   * Run identity of the admitted statement.
   */
  provenance: RunProvenance;
  /**
   * Maintenance or incurrence selection.
   */
  scope: CovenantScope;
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
  date: DateWire;
  /**
   * Whether observations in this period are historical actuals.
   */
  is_actual: boolean;
  /**
   * Available typed observations by contractual metric identity.
   */
  observations: {
    [k: string]: AmountOrScalar;
  };
  /**
   * Stored reporting period selected by the caller.
   */
  period: PeriodId;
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
   * Native breach probabilities or deterministic breaches from assessed dates.
   */
  breaches: FutureBreach[];
  /**
   * Elected stochastic reference date.
   */
  reference_date: DateWire;
}
/**
 * Named covenants, result periods, publication cutoff and units.
 */
export interface StatementCovenantSpec {
  /**
   * Named metric aliases and their admitted native units.
   */
  bindings: {
    [k: string]: CovenantObservationBinding;
  };
  /**
   * Existing covenant instance IDs, unique and in presentation order.
   */
  covenant_ids: string[];
  /**
   * Inclusive publication cutoff agreed with the evaluated statement run.
   */
  observed_through: DateWire;
  /**
   * Existing period IDs, unique and in model timeline order.
   */
  periods: PeriodId[];
  /**
   * Analysis scope applied to all selected contracts.
   */
  scope: CovenantScope;
}
/**
 * Monetary statement stock and LTM flow sources for a canonical credit score.
 */
export interface StatementScoringMapping {
  /**
   * Closing book equity for the book-value Altman models.
   */
  book_equity?: string | null;
  /**
   * Closing current assets for Zmijewski.
   */
  current_assets?: string | null;
  /**
   * Closing current liabilities for Zmijewski.
   */
  current_liabilities?: string | null;
  /**
   * Full-year EBIT used by the Altman models.
   */
  ebit?: string | null;
  /**
   * Full-year net income for Zmijewski.
   */
  net_income?: string | null;
  /**
   * Closing retained earnings used by the Altman models.
   */
  retained_earnings?: string | null;
  /**
   * Full-year sales used by the manufacturing Altman models.
   */
  sales?: string | null;
  /**
   * Closing total assets, a positive same-currency monetary observation.
   */
  total_assets: string;
  /**
   * Closing total liabilities in statement currency.
   */
  total_liabilities: string;
  /**
   * Closing net working capital used by the Altman models.
   */
  working_capital?: string | null;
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
 * Flags a metric that has been deteriorating for `lookback_periods` consecutive periods.
 */
export interface TrendCheck {
  /**
   * Which direction is "good".
   */
  direction: TrendDirection;
  /**
   * Identifier of this check, unique within its suite (a suite may watch
   * several nodes, one trend check each).
   */
  id: string;
  /**
   * Number of consecutive deteriorating periods before flagging.
   */
  lookback_periods: number;
  /**
   * Node to monitor.
   */
  node: Id;
  /**
   * Severity to assign to the finding.
   */
  severity: CheckSeverity;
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
  periods: PeriodId[];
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
  debt_weight: DecimalWire;
  /**
   * Equity share of total capital as a decimal fraction (`0.6` means 60%
   * equity-funded); non-negative.
   */
  equity_weight: DecimalWire;
  /**
   * Marginal corporate tax rate as a decimal fraction in `[0, 1]` (`0.25`
   * means `25%`).
   */
  tax_rate: number;
}
/**
 * Probability-weighted ECL across macro scenarios with the per-scenario audit trail.
 */
export interface WeightedEclResult {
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
  meta?: ResultsMeta;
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
  allowance?: Money | null;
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
 * Verifies that the change in working capital on the cash flow statement equals the negative delta of net working capital on the balance sheet.
 */
export interface WorkingCapitalConsistency {
  /**
   * Current-asset nodes from the balance sheet.
   */
  current_assets_nodes: Id[];
  /**
   * Current-liability nodes from the balance sheet.
   */
  current_liabilities_nodes: Id[];
  /**
   * Tolerance override; falls back to
   * [`finstack_quant_statements::checks::CheckConfig::default_tolerance`].
   */
  tolerance?: number | null;
  /**
   * Working-capital change node from the cash flow statement.
   */
  wc_change_cf_node: Id;
  [k: string]: unknown;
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
  opening_nwc?: AmountOrScalar | null;
  /**
   * Statement node ID holding per-period revenue (positive flow).
   */
  revenue_node: string;
}
