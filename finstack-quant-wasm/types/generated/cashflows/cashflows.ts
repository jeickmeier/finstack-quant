// Generated from the finstack-quant-cashflows JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as valuations from '../valuations/index.js';

/**
 * Generic accrual method usable across instruments.
 *
 * This mirrors the semantics of bond accrual methods but is defined at the
 * cashflow layer so it can be reused by any instrument that exposes a
 * `CashFlowSchedule`.
 */
export type AccrualMethod = "linear" | "compounded";
/**
 * Cashflow amortization specification.
 */
export type AmortizationSpec =
  | "none"
  | {
      linear_to: {
        /**
         * Target remaining principal at the end of the amortization schedule.
         */
        final_notional: valuations.Money;
      };
    }
  | {
      step_remaining: {
        /**
         * Ordered list of `(date, remaining_principal_after_date)`.
         */
        schedule: [valuations.DateWire, valuations.Money][];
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
        end: valuations.DateWire;
        /**
         * Economic amortization start, on or after issue; installments fall
         * on coupon accrual boundaries strictly after it.
         */
        start: valuations.DateWire;
      };
    }
  | {
      custom_principal: {
        /**
         * List of `(date, principal_amount)` exchanges; amounts are absolute cashflows.
         */
        items: [valuations.DateWire, valuations.Money][];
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
        end?: valuations.DateWire | null;
        /**
         * Optional target remaining balloon principal at `end`. Mutually
         * exclusive with `amortization_periods`. Defaults to zero when neither
         * is set.
         */
        final_notional?: valuations.Money | null;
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
        start?: valuations.DateWire | null;
      };
    }
  | {
      weighted_schedule: {
        /**
         * Optional economic end of weighted amortization (defaults to the
         * terminal coupon accrual boundary).
         */
        end?: valuations.DateWire | null;
        /**
         * Optional target remaining principal after the weighted schedule
         * completes. Defaults to zero.
         */
        final_notional?: valuations.Money | null;
        /**
         * Optional economic amortization start (grace/IO period ends on `start`;
         * weights apply to coupon boundaries strictly after it). Defaults to
         * the issue date.
         */
        start?: valuations.DateWire | null;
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
 * One canonical coupon-program instruction.
 */
export type CouponLegSpec =
  | {
      kind: "fixed";
      /**
       * Canonical fixed coupon specification.
       */
      spec: FixedCouponSpec;
    }
  | {
      kind: "floating";
      /**
       * Canonical floating coupon specification.
       */
      spec: FloatingCouponSpec;
    }
  | {
      kind: "step_up";
      /**
       * Canonical step-up coupon specification.
       */
      spec: StepUpCouponSpec;
    }
  | {
      /**
       * Exclusive window end.
       */
      end: valuations.DateWire;
      kind: "fixed_window";
      /**
       * Fixed coupon specification for the window.
       */
      spec: FixedCouponSpec;
      /**
       * Inclusive window start.
       */
      start: valuations.DateWire;
    }
  | {
      /**
       * Exclusive window end.
       */
      end: valuations.DateWire;
      kind: "floating_window";
      /**
       * Floating coupon specification for the window.
       */
      spec: FloatingCouponSpec;
      /**
       * Inclusive window start.
       */
      start: valuations.DateWire;
    }
  | {
      /**
       * Fixed coupon rate, settlement type, and schedule before the switch.
       */
      fixed: FixedCouponSpec;
      /**
       * Floating coupon specification after the switch.
       */
      floating: FloatingCouponSpec;
      kind: "fixed_to_float";
      /**
       * Date on which the floating leg begins.
       */
      switch: valuations.DateWire;
    }
  | {
      /**
       * Base floating specification; its `spread_bp` applies from issue
       * until the first step.
       */
      base: FloatingCouponSpec;
      kind: "floating_margin_program";
      /**
       * Margin steps in strictly increasing date order; each spread applies
       * from its date until the next step (the last one to maturity).
       */
      steps: MarginStepSpec[];
    };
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
        cash_fraction: valuations.DecimalWire;
        /**
         * Fraction of the coupon capitalized as PIK, expressed as a decimal
         * share in `[0, 1]`.
         */
        pik_fraction: valuations.DecimalWire;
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
      fixed_rate: valuations.DecimalWire;
    };
/**
 * Where overnight index floors/caps are applied for daily-compounded rates.
 */
export type OvernightIndexConstraintApplication = "daily" | "period";
/**
 * Fee specification for fixed-fee and periodic-basis-point programs.
 *
 * Sign policy: any non-zero fee amount is emitted. Negative fixed amounts and
 * negative `bp` quotes (rebates) flow through as negative fee cashflows for
 * both variants.
 */
export type FeeSpec =
  | {
      fixed: {
        /**
         * Fee amount in currency units.
         */
        amount: valuations.Money;
        /**
         * Payment date of the fixed fee.
         */
        date: valuations.DateWire;
      };
    }
  | {
      periodic_bp: {
        /**
         * How the outstanding balance is sampled for fee calculation.
         */
        accrual_basis?: FeeAccrualBasis;
        /**
         * Economic balance used as the fee base.
         */
        base: FeeBase;
        /**
         * Fee quote in basis points per annum, stored as `Decimal` to preserve
         * the quoted value exactly.
         */
        bp: valuations.DecimalWire;
        /**
         * Business-day convention applied to generated fee dates. Required:
         * there is no default convention.
         */
        business_day_convention: valuations.BusinessDayConvention;
        /**
         * Holiday calendar identifier used with `business_day_convention`.
         *
         * Use `"weekends_only"` when only weekend adjustment is required.
         */
        calendar_id: string;
        /**
         * Day-count convention used to annualize the fee accrual.
         */
        day_count: valuations.DayCount;
        /**
         * Accrual and payment frequency for the fee schedule.
         */
        frequency: valuations.Tenor;
        /**
         * Stub-handling rule for irregular first or last fee periods
         * (`ShortFront` when omitted from the wire form).
         */
        stub?: StubKind;
      };
    };
/**
 * Controls how the outstanding balance is sampled during fee accrual.
 */
export type FeeAccrualBasis = "point_in_time" | "time_weighted_average";
/**
 * Fee base for periodic bp fees.
 */
export type FeeBase =
  | "drawn"
  | {
      undrawn: {
        /**
         * Total facility commitment used to compute the undrawn amount.
         */
        commitment: valuations.Money;
      };
    };
/**
 * One canonical payment-split instruction.
 */
export type PaymentProgramSpec =
  | {
      /**
       * Exclusive window end.
       */
      end: valuations.DateWire;
      kind: "window";
      /**
       * Settlement behavior active in the window.
       */
      split: CouponType;
      /**
       * Inclusive window start.
       */
      start: valuations.DateWire;
    }
  | {
      kind: "program";
      /**
       * Dated settlement steps in strictly increasing order.
       */
      steps: PaymentStepSpec[];
    };
/**
 * Policy controlling how unscheduled prepayments (`CFKind::PrePayment`, such as
 * cash sweeps, proceeds sweeps, or external waterfall postings) reduce future
 * scheduled amortization installments.
 */
export type PrepaymentApplicationOrder = "inverse_order" | "pro_rata" | "forward_order";
/**
 * Whether the builder emits issue-funding and maturity-redemption notionals.
 *
 * Outstanding still starts at the configured initial principal for coupon
 * math. Scheduled [`AmortizationSpec`](super::AmortizationSpec) payments and
 * explicit principal events still emit. This is not the cross-currency
 * `NotionalExchange` policy (no final-only or MTM-resetting variants).
 *
 * # Variants
 *
 * - **`None`**: track outstanding only; no `CFKind::Notional` issue or
 *   redemption flows. Vanilla IRS and basis swaps use this.
 * - **`InitialAndFinal`** (default): emit issue funding and the maturity
 *   balloon on the lagged redemption date.
 */
export type PrincipalExchange = "none" | "initial_and_final";
/**
 * How caller-supplied CFADS observations align to coupon / debt-service periods.
 */
export type CfadsAlignment = "exact" | "aggregate_by_period";
/**
 * Cashflow default-model specification.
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
       * Share of lifetime defaults occurring in each year of seasoning, in
       * percent (e.g. `[15, 30, 30, 15, 10]`); must sum to 100.
       */
      annual_pct: number[];
      /**
       * Lifetime defaults as a decimal fraction of the original balance.
       */
      cumulative_default_rate: number;
      curve: "timing";
    };
/**
 * Cashflow prepayment-model specification.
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
 * Which sizing constraint determined [`SculptedDebtResult::sized_principal`].
 */
export type SculptingBindingConstraint = "dscr" | "max_debt" | "min_llcr";
/**
 * Target Debt Service Coverage Ratio (DSCR) profile over the loan life.
 *
 * Project finance structures commonly pair a lower target DSCR during
 * contracted off-take phases (e.g., 1.25x) with a higher target DSCR during
 * merchant phases (e.g., 1.40x).
 */
export type TargetDscrSpec =
  | {
      /**
       * Target coverage ratio (e.g., `1.30` for 1.30x DSCR).
       */
      dscr: number;
      type: "constant";
    }
  | {
      /**
       * Ordered `(effective_date, target_dscr)` step pairs.
       */
      schedule: [valuations.DateWire, number][];
      type: "stepped";
    };

/**
 * Schedule-driven accrued-interest configuration.
 */
export interface AccrualConfig {
  /**
   * Optional ex-coupon rule applied to coupon dates.
   */
  ex_coupon?: ExCouponRule | null;
  /**
   * Coupon frequency — required for ACT/ACT ISMA day count.
   *
   * When `None` and the schedule uses ACT/ACT ISMA, year-fraction
   * calculations return
   * [`InputError::MissingFrequencyForActActIsma`](finstack_quant_core::InputError::MissingFrequencyForActActIsma);
   * there is no fallback to ISDA semantics.
   */
  frequency?: valuations.Tenor | null;
  /**
   * Whether to include PIK interest in the accrued amount.
   */
  include_pik: boolean;
  /**
   * Accrual method (Linear or Compounded).
   */
  method: AccrualMethod;
}
/**
 * Ex-coupon rule applied to coupon flows.
 *
 * Settlement on or after the ex-coupon date and strictly before the coupon
 * payment date trades ex-coupon, as in the UK gilt convention.
 */
export interface ExCouponRule {
  /**
   * Optional calendar ID for business day calculation.
   *
   * - `Some(id)`: Subtract N business days from payment date.
   * - `None`: Subtract N calendar days from payment date.
   */
  calendar_id?: valuations.Id | null;
  /**
   * Number of days from the coupon record date to payment.
   *
   * Values greater than 366 are rejected by [`ExCouponRule::ex_date`].
   */
  days_before_coupon: number;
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
  amount: valuations.Money;
  /**
   * Payment date (or payment date for principal/fee, or reset date for `CFKind::Floating`).
   */
  date: valuations.DateWire;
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
  principal_date?: valuations.DateWire | null;
  /**
   * Explicit change in outstanding principal, in the cashflow currency.
   * Positive increases outstanding. Required on every principal-like row
   * (zero included) and absent on every other kind; nothing is inferred
   * from the amount or kind (record CORE-CONVENTIONS-015 #4, #5).
   */
  principal_delta?: valuations.Money | null;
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
  reset_date?: valuations.DateWire | null;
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
  day_count: valuations.DayCount;
  /**
   * Contractual accrual-period end date.
   */
  end: valuations.DateWire;
  /**
   * Consecutive nominal boundaries for a coupon spanning multiple ICMA reference periods.
   */
  nominal_dates?: valuations.DateWire[];
  /**
   * Projected index rate before spread, gearing, caps, or floors.
   * Serialization rejects non-finite rates instead of encoding them as absent.
   */
  projected_index_rate?: number | null;
  /**
   * Contractual accrual-period start date.
   */
  start: valuations.DateWire;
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
  coupon_period?: [valuations.DateWire, valuations.DateWire] | null;
  /**
   * Whether the later accrual endpoint is the contractual termination
   * date; `None` (omitted or `null` on the wire) means unspecified, which
   * 30E/360 ISDA rejects.
   */
  end_is_termination_date?: boolean | null;
  /**
   * Optional coupon frequency, required for ACT/ACT ISMA.
   */
  frequency?: valuations.Tenor | null;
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
  commitment?: valuations.Money | null;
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
  issue_date?: valuations.DateWire | null;
  /**
   * Contractual maturity date, distinct from an adjusted final payment date.
   */
  maturity?: valuations.DateWire | null;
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
  date: valuations.DateWire;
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
 * Canonical cashflow schedule.
 */
export interface CashFlowSchedule {
  /**
   * Day count convention for interest calculations
   */
  day_count: valuations.DayCount;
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
  initial: valuations.Money;
}
/**
 * Cashflow schedule build specification.
 */
export interface CashflowScheduleBuildSpec {
  /**
   * Optional valuation cutoff date separating realized fixings from forward projections.
   */
  as_of?: valuations.DateWire | null;
  /**
   * Coupon instructions, applied in order through the canonical builder.
   */
  coupon_program?: CouponLegSpec[];
  /**
   * Fee legs to add to the schedule.
   */
  fees?: FeeSpec[];
  /**
   * Contract issue date.
   */
  issue_date: valuations.DateWire;
  /**
   * Contract maturity date.
   */
  maturity: valuations.DateWire;
  /**
   * Principal amount and amortization behavior.
   */
  notional: Notional;
  /**
   * Payment-split instructions, applied after coupon instructions.
   */
  payment_program?: PaymentProgramSpec[];
  /**
   * Policy controlling how unscheduled prepayments reduce future scheduled
   * amortization installments. Defaults to [`PrepaymentApplicationOrder::InverseOrder`].
   */
  prepayment_application_order?: PrepaymentApplicationOrder;
  /**
   * Explicit principal events to add after the base principal setup.
   */
  principal_events?: PrincipalEventSpec[];
  /**
   * Whether to emit issue funding and maturity redemption notionals.
   *
   * Defaults to [`PrincipalExchange::InitialAndFinal`]. Set to
   * [`PrincipalExchange::None`] for coupon-only schedules (vanilla IRS).
   */
  principal_exchange?: PrincipalExchange;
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
  business_day_convention: valuations.BusinessDayConvention;
  /**
   * Holiday calendar identifier used together with `business_day_convention`.
   *
   * Use `"weekends_only"` when only Saturday/Sunday adjustment is needed.
   */
  calendar_id: valuations.Id;
  /**
   * Coupon settlement behavior: cash, PIK, or an explicit split of the
   * coupon amount.
   */
  coupon_type?: CouponType;
  /**
   * Day-count convention used to convert each generated accrual period into a
   * year fraction.
   */
  day_count: valuations.DayCount;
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
  frequency: valuations.Tenor;
  /**
   * Payment lag in business days after the adjusted accrual end date.
   */
  payment_lag_days?: number;
  /**
   * Coupon rate as a decimal (e.g., 0.05 for 5%). Uses Decimal for exact representation.
   */
  rate: valuations.DecimalWire;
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
  business_day_convention: valuations.BusinessDayConvention;
  /**
   * Holiday calendar identifier used together with `business_day_convention`.
   *
   * Use `"weekends_only"` when only Saturday/Sunday adjustment is needed.
   */
  calendar_id: valuations.Id;
  /**
   * Coupon type (Cash/PIK/Split).
   */
  coupon_type?: CouponType;
  /**
   * Day-count convention used to convert each generated accrual period into a
   * year fraction.
   */
  day_count: valuations.DayCount;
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
  frequency: valuations.Tenor;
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
  all_in_cap_bp?: valuations.DecimalWire | null;
  /**
   * Floor on all-in rate in basis points (Min Coupon).
   *
   * Applied to the final calculated rate after gearing and spread.
   */
  all_in_floor_bp?: valuations.DecimalWire | null;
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
  fixing_calendar_id?: valuations.Id | null;
  /**
   * Forward curve identifier (e.g., "USD-SOFR-3M", "EUR-EURIBOR-6M").
   */
  forward_curve_id: valuations.Id;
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
  gearing?: valuations.DecimalWire;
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
  index_cap_bp?: valuations.DecimalWire | null;
  /**
   * Floor on index rate in basis points (applied to index component).
   *
   * Example: index_floor_bp = Some(0.0) ensures index rate >= 0%.
   */
  index_floor_bp?: valuations.DecimalWire | null;
  /**
   * Contractual rate index used for historical observations in FIXING series.
   */
  index_id: valuations.Id;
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
  index_tenor?: valuations.Tenor | null;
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
  overnight_basis?: valuations.DayCount | null;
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
  reset_frequency: valuations.Tenor;
  /**
   * Reset lag in business days (e.g., 2 for T-2 SOFR convention).
   */
  reset_lag_days?: number;
  /**
   * Spread/margin over index in basis points. Uses Decimal for exact representation.
   */
  spread_bp: valuations.DecimalWire;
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
  business_day_convention: valuations.BusinessDayConvention;
  /**
   * Holiday calendar identifier used together with `business_day_convention`.
   *
   * Use `"weekends_only"` when only Saturday/Sunday adjustment is needed.
   */
  calendar_id: valuations.Id;
  /**
   * Coupon type (Cash/PIK/Split).
   */
  coupon_type?: CouponType;
  /**
   * Day-count convention used to convert each generated accrual period into a
   * year fraction.
   */
  day_count: valuations.DayCount;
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
  frequency: valuations.Tenor;
  /**
   * Initial coupon rate (annual, decimal). Used until the first step date.
   */
  initial_rate: valuations.DecimalWire;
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
  step_schedule: [valuations.DateWire, valuations.DecimalWire][];
  /**
   * Stub-handling rule used when the start/end dates do not fit an exact
   * whole number of periods.
   */
  stub?: StubKind;
}
/**
 * A dated floating-margin step, effective from its date.
 */
export interface MarginStepSpec {
  /**
   * Effective-from date: the new spread applies to coupon periods from
   * this date until the next step.
   */
  date: valuations.DateWire;
  /**
   * Floating margin over the index from `date`, in basis points
   * (`250` = 2.50%); replaces the base `spread_bp`.
   */
  spread_bp: valuations.DecimalWire;
}
/**
 * A dated payment-split step.
 */
export interface PaymentStepSpec {
  /**
   * Boundary date for the payment split.
   */
  date: valuations.DateWire;
  /**
   * Settlement behavior active for the step.
   */
  split: CouponType;
}
/**
 * JSON representation of an explicit principal event.
 */
export interface PrincipalEventSpec {
  /**
   * Optional per-event override for how a `CFKind::PrePayment` reduction
   * adjusts subsequent scheduled amortization (`InverseOrder`, `ProRata`, or
   * `ForwardOrder`). `None` inherits the builder's `prepayment_application_order`.
   */
  application_order?: PrepaymentApplicationOrder | null;
  /**
   * When `true` and `delta < 0`, cap the repayment and its cash leg at the
   * live outstanding balance instead of failing if prior amortization or
   * sweeps reduced the balance below `-delta`.
   */
  cap_to_outstanding?: boolean;
  /**
   * Optional settlement amount before classification-dependent sign handling.
   * When omitted, amortization and prepayment repayments use `-delta` and
   * draws use `delta`. Amortization and prepayment emit this amount as a
   * receipt; other kinds negate it.
   */
  cash?: valuations.Money | null;
  /**
   * Event date.
   */
  date: valuations.DateWire;
  /**
   * Outstanding balance delta. Positive increases outstanding, negative repays.
   */
  delta: valuations.Money;
  /**
   * Cashflow classification to emit.
   */
  kind: CFKind;
  /**
   * Cash settlement date, independently adjusted from the economic event date.
   */
  payment_date: valuations.DateWire;
}
/**
 * Currency-preserving cashflow totals by reporting period.
 */
export interface PeriodAggregation {
  [k: string]: {
    [k: string]: valuations.Money;
  };
}
/**
 * Cashflow recovery-model specification.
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
 * Schedule-level inputs for building a schedule from existing flows.
 */
export interface ScheduleBuildOpts {
  /**
   * Schedule-level metadata.
   */
  meta?: CashFlowMeta;
  /**
   * Optional notional amount to stamp on the resulting schedule. When
   * `None`, the constructor uses a zero notional in the currency of the
   * first supplied flow (or USD if the list is empty).
   */
  notional_hint?: valuations.Money | null;
}
/**
 * Cashflow schedule construction parameters.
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
  business_day_convention: valuations.BusinessDayConvention;
  /**
   * Holiday calendar identifier used together with `business_day_convention`.
   *
   * Use `"weekends_only"` when only Saturday/Sunday adjustment is needed.
   */
  calendar_id: valuations.Id;
  /**
   * Day-count convention used to convert each generated accrual period into a
   * year fraction.
   */
  day_count: valuations.DayCount;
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
  frequency: valuations.Tenor;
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
 * DSCR-sculpted debt sizing result, amortization schedule, and coverage diagnostics.
 */
export interface SculptedDebtResult {
  /**
   * Ready-to-use [`AmortizationSpec::CustomPrincipal`] pluggable into `TermLoan`, `Bond`, or `CashFlowBuilder`.
   */
  amortization: AmortizationSpec;
  /**
   * Total CFADS divided by total scheduled debt service over the loan life.
   */
  average_dscr: number;
  /**
   * Constraint that determined `sized_principal`.
   */
  binding_constraint: SculptingBindingConstraint;
  /**
   * Uniform DSCR multiplier applied when `max_debt` or `min_llcr` bound (`1.0` when DSCR binds).
   */
  dscr_uplift_factor: number;
  /**
   * Realized Loan Life Coverage Ratio (`PV(CFADS) / sized_principal`), if `sized_principal > 0`.
   */
  llcr?: number | null;
  /**
   * Minimum realized DSCR across all periods with positive debt service.
   */
  min_dscr: number;
  /**
   * Per-period sculpted balances, debt service, and realized coverage ratios.
   */
  periods: SculptedPeriod[];
  /**
   * Materialized and validated [`CashFlowSchedule`] matching `sized_principal` and `amortization`.
   */
  schedule: CashFlowSchedule;
  /**
   * Final sized initial principal respecting all active constraints.
   */
  sized_principal: valuations.Money;
  /**
   * Pure DSCR-sculpted capacity before `max_debt` and `min_llcr` caps.
   */
  unconstrained_principal: valuations.Money;
}
/**
 * Per-period cashflow and coverage breakdown of a sculpted debt schedule.
 */
export interface SculptedPeriod {
  /**
   * Period accrual end date (economic balance date).
   */
  accrual_end: valuations.DateWire;
  /**
   * Period accrual start date.
   */
  accrual_start: valuations.DateWire;
  /**
   * Realized DSCR (`cfads / total_debt_service`), or `None` if `total_debt_service == 0`.
   */
  actual_dscr?: number | null;
  /**
   * Period CFADS aligned to this debt-service period.
   */
  cfads: valuations.Money;
  /**
   * Closing principal balance after scheduled principal (before terminal balloon redemption).
   */
  closing_balance: valuations.Money;
  /**
   * Effective annual coupon rate (decimal).
   */
  effective_rate: number;
  /**
   * Recurring balance-based fees for the period.
   */
  fees: valuations.Money;
  /**
   * Cash coupon interest for the period.
   */
  interest: valuations.Money;
  /**
   * Opening principal balance at period start.
   */
  opening_balance: valuations.Money;
  /**
   * Adjusted cash payment date.
   */
  payment_date: valuations.DateWire;
  /**
   * Sculpted scheduled principal repayment (`CFKind::Amortization`).
   */
  scheduled_principal: valuations.Money;
  /**
   * Contractual target DSCR for this period.
   */
  target_dscr: number;
  /**
   * Total scheduled debt service (`interest + fees + scheduled_principal`).
   */
  total_debt_service: valuations.Money;
  /**
   * Accrual year fraction for the period.
   */
  year_fraction: number;
}
/**
 * Additional sizing and amortization constraints on DSCR debt sculpting.
 */
export interface SculptingConstraints {
  /**
   * Optional interest-only grace end date; periods with `accrual_end <= grace_end`
   * have zero scheduled principal repayment.
   */
  grace_end?: valuations.DateWire | null;
  /**
   * Optional discount curve identifier for discounting CFADS in LLCR sizing.
   * When omitted, CFADS is discounted at the debt's own period interest+fee factors.
   */
  llcr_discount_curve_id?: valuations.Id | null;
  /**
   * Optional maximum debt size (e.g., leverage or LTV cap). When binding,
   * target DSCR is scaled up uniformly so the smaller loan still amortizes
   * cleanly to `target_balloon`.
   */
  max_debt?: valuations.Money | null;
  /**
   * Optional minimum Loan Life Coverage Ratio (`PV(CFADS) / sized_principal >= min_llcr`).
   */
  min_llcr?: number | null;
  /**
   * Enforce non-negative scheduled principal (`P_i >= 0`) in every period
   * (default `true`). When `true`, CFADS dips clamp debt capacity so neither
   * negative amortization nor a DSCR breach occurs.
   */
  non_negative_principal?: boolean;
  /**
   * Optional target residual balloon principal at maturity (defaults to zero).
   */
  target_balloon?: valuations.Money | null;
}
/**
 * DSCR / target-coverage debt sculpting request.
 */
export interface SculptingRequest {
  /**
   * Optional valuation cutoff date separating historical fixings from projected forwards.
   */
  as_of?: valuations.DateWire | null;
  /**
   * Forecast Cash Flow Available for Debt Service (`(date, amount)` pairs) in `currency`.
   */
  cfads: [valuations.DateWire, valuations.Money][];
  /**
   * How `cfads` dates map onto debt-service coupon boundaries. Defaults to [`CfadsAlignment::Exact`].
   */
  cfads_alignment?: CfadsAlignment;
  /**
   * Optional grace period, balloon, max-debt cap, LLCR cap, and non-negative principal policy.
   */
  constraints?: SculptingConstraints;
  /**
   * Currency of CFADS, debt principal, and emitted cashflows.
   */
  currency: valuations.Currency;
  /**
   * Loan origination / issue date.
   */
  issue_date: valuations.DateWire;
  /**
   * Loan maturity date.
   */
  maturity: valuations.DateWire;
  /**
   * Optional recurring drawn-balance fee in annual basis points (`100` = 1% p.a.).
   */
  periodic_fee_bp?: valuations.DecimalWire;
  /**
   * Debt coupon specification (fixed decimal rate or floating index + spread).
   */
  rate: RateSpec;
  /**
   * Payment frequency, day count, calendar, BDC, stub, and payment lag conventions.
   */
  schedule: ScheduleParams;
  /**
   * Target DSCR profile (constant or stepped by effective date).
   */
  target_dscr: TargetDscrSpec;
}
