// Generated from the finstack-quant-cashflows JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  AmortizationSpec,
  BusinessDayConvention,
  CFKind,
  CashFlow,
  CashFlowAccrual,
  CashFlowMeta,
  CashFlowSchedule,
  CashflowRepresentation,
  CouponCalculation,
  CouponContribution,
  CouponDeferral,
  CouponType,
  Currency,
  DateWire,
  DayCount,
  DayCountContextState,
  DecimalWire,
  DefaultCurve,
  DefaultModelSpec,
  FiscalConfig,
  FixedCouponSpec,
  FloatingCouponSpec,
  FloatingLegCompounding,
  FloatingRateSpec,
  GridMode,
  Id,
  LevelPaymentResetPolicy,
  Money,
  Opening,
  OvernightCoupon,
  OvernightFixing,
  OvernightIndexConstraintApplication,
  Period,
  PeriodCalendar,
  PeriodId,
  PeriodPlan,
  PrepaymentApplicationOrder,
  PrepaymentCurve,
  PrepaymentModelSpec,
  ProjectedFixing,
  RateSpec,
  RecoveryCurve,
  RecoveryModelSpec,
  ScalarTimeSeries,
  ScheduleParams,
  SeriesAuthority,
  SeriesExtrapolation,
  SeriesInterpolation,
  SettlementSource,
  StepUpCouponSpec,
  StubKind,
  Tenor,
  TenorUnit,
  TermObservation,
} from '../_common.js';

/**
 * One canonical coupon-program instruction.
 */
export type CouponLegSpec =
  | {
      kind: "fixed";
      /**
       * Canonical fixed coupon specification.
       */
      spec: _common.FixedCouponSpec;
    }
  | {
      kind: "floating";
      /**
       * Canonical floating coupon specification.
       */
      spec: _common.FloatingCouponSpec;
    }
  | {
      kind: "step_up";
      /**
       * Canonical step-up coupon specification.
       */
      spec: _common.StepUpCouponSpec;
    }
  | {
      /**
       * Exclusive window end.
       */
      end: _common.DateWire;
      kind: "fixed_window";
      /**
       * Fixed coupon specification for the window.
       */
      spec: _common.FixedCouponSpec;
      /**
       * Inclusive window start.
       */
      start: _common.DateWire;
    }
  | {
      /**
       * Exclusive window end.
       */
      end: _common.DateWire;
      kind: "floating_window";
      /**
       * Floating coupon specification for the window.
       */
      spec: _common.FloatingCouponSpec;
      /**
       * Inclusive window start.
       */
      start: _common.DateWire;
    }
  | {
      /**
       * Fixed coupon rate, settlement type, and schedule before the switch.
       */
      fixed: _common.FixedCouponSpec;
      /**
       * Floating coupon specification after the switch.
       */
      floating: _common.FloatingCouponSpec;
      kind: "fixed_to_float";
      /**
       * Date on which the floating leg begins.
       */
      switch: _common.DateWire;
    }
  | {
      /**
       * Base floating specification; its `spread_bp` applies from issue
       * until the first step.
       */
      base: _common.FloatingCouponSpec;
      kind: "floating_margin_program";
      /**
       * Margin steps in strictly increasing date order; each spread applies
       * from its date until the next step (the last one to maturity).
       */
      steps: MarginStepSpec[];
    };
/**
 * Fee specification for fixed-fee and periodic-basis-point programs.
 *
 * Every fixed instruction and periodic parent emits a row, including zero. Negative fixed amounts and
 * negative `bp` quotes (rebates) flow through as negative fee cashflows for
 * both variants.
 */
export type FeeSpec =
  | {
      fixed: {
        /**
         * Fee amount in currency units.
         */
        amount: _common.Money;
        /**
         * Payment date of the fixed fee.
         */
        date: _common.DateWire;
      };
    }
  | {
      periodic_bp: {
        /**
         * How the outstanding balance is sampled for fee calculation.
         */
        accrual_basis: FeeAccrualBasis;
        /**
         * Economic balance used as the fee base.
         */
        base: FeeBase;
        /**
         * Fee quote in basis points per annum, stored as `Decimal` to preserve
         * the quoted value exactly.
         */
        bp: _common.DecimalWire;
        /**
         * Business-day convention applied to generated fee dates. Required:
         * there is no default convention.
         */
        business_day_convention: _common.BusinessDayConvention;
        /**
         * Holiday calendar identifier used with `business_day_convention`.
         *
         * Use `"weekends_only"` when only weekend adjustment is required.
         */
        calendar_id: string;
        /**
         * Day-count convention used to annualize the fee accrual.
         */
        day_count: _common.DayCount;
        /**
         * Accrual and payment frequency for the fee schedule.
         */
        frequency: _common.Tenor;
        /**
         * Required rule for irregular first or last fee periods.
         */
        stub: _common.StubKind;
      };
    };
/**
 * Controls how the outstanding balance is sampled during fee accrual.
 */
export type FeeAccrualBasis = "opening" | "integrated";
/**
 * Fee base for periodic bp fees.
 */
export type FeeBase =
  | "drawn"
  | {
      undrawn: {
        /**
         * Total facility commitment used to compute the undrawn amount.
         * A schedule build rejects a negative commitment.
         */
        commitment: _common.Money;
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
      end: _common.DateWire;
      kind: "window";
      /**
       * Settlement behavior active in the window.
       */
      split: _common.CouponType;
      /**
       * Inclusive window start.
       */
      start: _common.DateWire;
    }
  | {
      kind: "program";
      /**
       * Dated settlement steps in strictly increasing order.
       */
      steps: PaymentStepSpec[];
    };
/**
 * Automatic par exchanges. Both choices track the same opening stock and
 * retain all explicit events, scheduled installments and capitalized interest.
 */
export type PrincipalExchange = "none" | "initial_and_final";
/**
 * How caller-supplied CFADS observations align to coupon / debt-service periods.
 */
export type CfadsAlignment = "exact" | "aggregate_by_period";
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
      schedule: [_common.DateWire, number][];
      type: "stepped";
    };

/**
 * Cashflow schedule build specification.
 */
export interface CashflowScheduleBuildSpec {
  /**
   * Valuation date separating realized fixings from forward projections; a floating
   * coupon needs it here or as the `build` argument.
   */
  as_of?: _common.DateWire | null;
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
  issue_date: _common.DateWire;
  /**
   * Contract maturity date.
   */
  maturity: _common.DateWire;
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
  prepayment_application_order?: _common.PrepaymentApplicationOrder;
  /**
   * Explicit principal events to add after the base principal setup.
   */
  principal_events?: PrincipalEventSpec[];
  /**
   * Whether to emit issue funding and maturity redemption notionals.
   */
  principal_exchange: PrincipalExchange;
}
/**
 * A dated floating-margin step, effective from its date.
 */
export interface MarginStepSpec {
  /**
   * Effective-from date: the new spread applies to coupon periods from
   * this date until the next step.
   */
  from_date: _common.DateWire;
  /**
   * Floating margin over the index from `from_date`, in basis points
   * (`250` = 2.50%); replaces the base `spread_bp`.
   */
  spread_bp: _common.DecimalWire;
}
/**
 * Dated opening principal with an explicit amortization rule.
 *
 * Combines initial principal with amortization behavior for complete
 * notional lifecycle management.
 */
export interface Notional {
  /**
   * Amortisation rule applied after each period.
   */
  amort: _common.AmortizationSpec;
  /**
   * Initial principal amount outstanding at leg inception.
   */
  initial: _common.Money;
  /**
   * Economic date of the opening balance, before any movements on that date.
   */
  opening_date: _common.DateWire;
}
/**
 * A dated payment-split step.
 */
export interface PaymentStepSpec {
  /**
   * Settlement behavior active up to this exclusive date.
   */
  split: _common.CouponType;
  /**
   * Exclusive end of the interval receiving this split.
   */
  until: _common.DateWire;
}
/**
 * An explicit economic movement and its independently dated signed cash.
 * Both amounts are literal, including zero. The classification never
 * determines their signs or changes the cash to match the balance.
 */
export interface PrincipalEventSpec {
  /**
   * Override for a prepayment's effect on future installments.
   */
  application_order?: _common.PrepaymentApplicationOrder | null;
  /**
   * Cash received (positive) or paid (negative) in the opening currency.
   */
  cash: _common.Money;
  /**
   * Date the signed principal change takes effect.
   */
  date: _common.DateWire;
  /**
   * Signed principal change in the opening currency.
   */
  delta: _common.Money;
  /**
   * Principal classification, including zero-cash PIK and write-downs.
   */
  kind: _common.CFKind;
  /**
   * Actual cash settlement date. Noncash changes use the economic date.
   */
  payment_date: _common.DateWire;
}
/**
 * Currency-preserving cashflow totals by reporting period.
 */
export interface PeriodAggregation {
  plan: _common.PeriodPlan;
  totals: PeriodTotal[];
}
export interface PeriodTotal {
  amount: _common.Money;
  currency: _common.Currency;
  period: _common.PeriodId;
}
/**
 * DSCR-sculpted debt sizing result, amortization schedule, and coverage diagnostics.
 */
export interface SculptedDebtResult {
  /**
   * Dated repayments for rebuilding the schedule. [`AmortizationSpec::Sculpted`]
   * retains negative installments when unpaid interest was capitalized.
   */
  amortization: _common.AmortizationSpec;
  /**
   * Total CFADS divided by total scheduled debt service over the loan life.
   */
  average_dscr: number;
  /**
   * Constraint that determined `sized_principal`.
   */
  binding_constraint: SculptingBindingConstraint;
  /**
   * Uniform DSCR multiplier applied when `max_debt` or `min_llcr` bound. It is
   * the largest one that every period can meet, so interest on a balloon can
   * keep it low. `1.0` when DSCR binds or no debt service falls due.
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
  schedule: _common.CashFlowSchedule;
  /**
   * Final sized initial principal respecting all active constraints.
   */
  sized_principal: _common.Money;
  /**
   * Pure DSCR-sculpted capacity before `max_debt` and `min_llcr` caps.
   */
  unconstrained_principal: _common.Money;
}
/**
 * Per-period cashflow and coverage breakdown of a sculpted debt schedule.
 */
export interface SculptedPeriod {
  /**
   * Period accrual end date (economic balance date).
   */
  accrual_end: _common.DateWire;
  /**
   * Period accrual start date.
   */
  accrual_start: _common.DateWire;
  /**
   * Realized DSCR (`cfads / total_debt_service`), or `None` if `total_debt_service == 0`.
   */
  actual_dscr?: number | null;
  /**
   * Unpaid coupon interest added to principal as PIK, excluded from cash debt service.
   */
  capitalized_interest: _common.Money;
  /**
   * Period CFADS aligned to this debt-service period.
   */
  cfads: _common.Money;
  /**
   * Closing principal balance after capitalization and scheduled principal (before terminal balloon redemption).
   */
  closing_balance: _common.Money;
  /**
   * Effective annual coupon rate (decimal).
   */
  effective_rate: number;
  /**
   * Recurring balance-based fees for the period.
   */
  fees: _common.Money;
  /**
   * Cash coupon interest for the period.
   */
  interest: _common.Money;
  /**
   * Opening principal balance at period start.
   */
  opening_balance: _common.Money;
  /**
   * Adjusted cash payment date.
   */
  payment_date: _common.DateWire;
  /**
   * Sculpted scheduled principal repayment (`CFKind::Amortization`).
   */
  scheduled_principal: _common.Money;
  /**
   * Contractual target DSCR for this period.
   */
  target_dscr: number;
  /**
   * Total scheduled debt service (`interest + fees + scheduled_principal`).
   */
  total_debt_service: _common.Money;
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
  grace_end?: _common.DateWire | null;
  /**
   * Optional discount curve identifier for discounting CFADS in LLCR sizing.
   * When omitted, CFADS is discounted at the debt's own period interest+fee factors.
   */
  llcr_discount_curve_id?: _common.Id | null;
  /**
   * Optional maximum debt size (e.g., leverage or LTV cap). When binding,
   * target DSCR is scaled up uniformly so the smaller loan still amortizes
   * cleanly to `target_balloon`.
   */
  max_debt?: _common.Money | null;
  /**
   * Optional minimum Loan Life Coverage Ratio (`PV(CFADS) / sized_principal >= min_llcr`).
   */
  min_llcr?: number | null;
  /**
   * Enforce non-negative scheduled principal (`P_i >= 0`) in every period
   * (default `true`). When `true`, CFADS dips clamp debt capacity so neither
   * negative amortization nor a DSCR breach occurs. Set to `false` to capitalize
   * unpaid coupon interest as PIK during amortization. Fees, and interest in
   * the grace period, remain payable in cash and limit the debt size.
   */
  non_negative_principal?: boolean;
  /**
   * Optional target residual balloon principal at maturity (defaults to zero).
   * Capitalized interest keeps 12 decimal places, so when the last periods
   * pay no cash the closing balance can miss the target in the last places.
   */
  target_balloon?: _common.Money | null;
}
/**
 * DSCR / target-coverage debt sculpting request.
 */
export interface SculptingRequest {
  /**
   * Valuation date separating historical fixings from projected forwards; required
   * with a floating rate.
   */
  as_of?: _common.DateWire | null;
  /**
   * Forecast Cash Flow Available for Debt Service (`(date, amount)` pairs) in `currency`.
   */
  cfads: [_common.DateWire, _common.Money][];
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
  currency: _common.Currency;
  /**
   * Loan origination / issue date.
   */
  issue_date: _common.DateWire;
  /**
   * Loan maturity date.
   */
  maturity: _common.DateWire;
  /**
   * Optional recurring drawn-balance fee in annual basis points (`100` = 1% p.a.).
   */
  periodic_fee_bp?: _common.DecimalWire;
  /**
   * Debt coupon specification (fixed decimal rate or floating index + spread).
   */
  rate: _common.RateSpec;
  /**
   * Payment frequency, day count, calendar, BDC, stub, and payment lag conventions.
   */
  schedule: _common.ScheduleParams;
  /**
   * Target DSCR profile (constant or stepped by effective date).
   */
  target_dscr: TargetDscrSpec;
}
