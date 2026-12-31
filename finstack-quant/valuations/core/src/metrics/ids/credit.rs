use super::MetricId;
use std::borrow::Cow;

#[allow(non_upper_case_globals)] // PascalCase names for metric ID constants
impl MetricId {
    // CDS Metrics

    /// CDS par spread under the instrument's premium-leg convention.
    ///
    /// The running spread that makes the CDS have zero PV under the current
    /// discount and survival curves.
    ///
    /// Units: basis points (`164.7` = 164.7 bp).
    pub const ParSpread: Self = Self(Cow::Borrowed("par_spread"));

    /// Risky PV01 for CDS premium-leg valuation.
    ///
    /// Present value of one basis point of running premium paid over the risky
    /// premium leg, including default-contingent survival weighting.
    ///
    /// Units: currency per 1bp running spread.
    pub const RiskyPv01: Self = Self(Cow::Borrowed("risky_pv01"));

    /// Scheduled coupon PV in currency per running basis point, excluding
    /// default accrual and settlement rebates.
    pub const ScheduledPv01: Self = Self(Cow::Borrowed("scheduled_pv01"));

    /// Scheduled premium annuity per unit notional and unit decimal spread.
    pub const RiskyAnnuity: Self = Self(Cow::Borrowed("risky_annuity"));

    /// Protection leg present value
    pub const ProtectionLegPv: Self = Self(Cow::Borrowed("protection_leg_pv"));

    /// Premium leg present value
    pub const PremiumLegPv: Self = Self(Cow::Borrowed("premium_leg_pv"));

    /// Jump-to-default: value to the holder right after an immediate default,
    /// less current value.
    ///
    /// Every family uses this one definition, signed for the holder's side and
    /// for the whole notional:
    ///
    /// - A hazard-priced bond, loan or convertible: the recovery claim less
    ///   current value. It is an error on one not hazard-priced.
    /// - A CDS: the default settlement (protection payment net of accrued
    ///   premium) less the dirty PV of the rights the default ends. A booked
    ///   upfront is unaffected and cancels.
    /// - A CDS index: the same for one name's slice, the other names
    ///   unchanged. The scalar is the average over the surviving names, exact
    ///   for each name of a single-curve index; an index priced on its
    ///   constituents also reports `jump_to_default::<reference entity>`.
    /// - A CDS tranche: the change in tranche value when one name defaults,
    ///   counting the tranche's share of `notional × (1 - R)` after
    ///   subordination and the new value of what remains. The scalar is the
    ///   average over the surviving names; a pool with issuer curves also
    ///   reports `jump_to_default::<issuer>`.
    /// - A CDS option: the value after one reference name defaults less
    ///   current value.
    ///
    /// Structured credit and the fixed-income index TRS do not register it:
    /// their pricers have no reference entity to default. This is an economic P&L,
    /// not the gross jump-to-default of the FRTB default risk charge, which
    /// takes its own notional and P&L inputs.
    ///
    /// Units: currency.
    pub const JumpToDefault: Self = Self(Cow::Borrowed("jump_to_default"));

    /// Gross protection payment on an immediate default.
    ///
    /// The signed cash a CDS, CDS index or CDS tranche settles for the loss
    /// itself: `(1 - R)` times the defaulted notional, on a tranche only the
    /// part that passes its remaining subordination. It excludes accrued
    /// premium and every change in PV, which `jump_to_default` includes.
    /// Scalar and per-name keys follow `jump_to_default`.
    ///
    /// Units: currency.
    pub const DefaultPayout: Self = Self(Cow::Borrowed("default_payout"));

    /// Bloomberg CDSW "Def Exposure" of a single-name CDS.
    ///
    /// The gross payment `default_payout` less the reported PV of the trade.
    /// It differs from `jump_to_default` in what it subtracts: the reported PV
    /// is clean under the default convention and includes any booked upfront
    /// and earned coupon still to be paid. Without those, the two differ only
    /// by discounting the accrued premium over the three days to upfront
    /// settlement.
    ///
    /// Units: currency.
    pub const DefaultExposure: Self = Self(Cow::Borrowed("default_exposure"));

    /// Expected loss under the current credit model.
    ///
    /// Expected discounted credit loss implied by default probabilities and
    /// recovery assumptions.
    ///
    /// In native currency, except for a Merton Monte Carlo bond, whose
    /// loss is a decimal fraction of the no-default benchmark PV.
    pub const ExpectedLoss: Self = Self(Cow::Borrowed("expected_loss"));

    /// PV change per +1% (0.01 absolute) recovery-rate move.
    ///
    /// Holds the credit spread quotes constant, shocks the recovery rate and
    /// re-bootstraps the hazard curve the instrument prices on. It is an error
    /// on a hazard curve with no calibration recipe (a hand-built curve has no
    /// quotes to hold) and on an instrument not hazard-priced. Structured
    /// credit has no hazard curve and bumps the pool recovery assumption.
    ///
    /// Units: currency.
    pub const Recovery01: Self = Self(Cow::Borrowed("recovery01"));

    // Structured Credit Metrics

    /// Weighted average life (WAL) of eligible repayments, in years.
    /// Bonds use scheduled payment dates and retired par on ACT/365F.
    /// Tranches apply ACT/365F to repaid par, with stochastic life averaged
    /// over paths with eligible repayments. Unavailable life is distinct from zero.
    ///
    /// Units: years.
    pub const WAL: Self = Self(Cow::Borrowed("wal"));

    /// Weighted Average Maturity (WAM) of the underlying pool.
    ///
    /// Units: years.
    pub const WAM: Self = Self(Cow::Borrowed("wam"));

    /// Constant Prepayment Rate (CPR), annualized.
    ///
    /// Units: decimal annual prepayment rate.
    pub const CPR: Self = Self(Cow::Borrowed("cpr"));

    /// Constant Default Rate (CDR), annualized.
    ///
    /// Units: decimal annual default rate.
    pub const CDR: Self = Self(Cow::Borrowed("cdr"));

    /// Spread duration, a time-weighted sensitivity to spread changes.
    ///
    /// Units: years.
    pub const SpreadDuration: Self = Self(Cow::Borrowed("spread_duration"));

    // ABS-specific Metrics

    /// Delinquency rate - Percentage of pool in delinquency
    pub const AbsDelinquency: Self = Self(Cow::Borrowed("abs_delinquency"));

    /// Charge-off rate - Percentage of pool charged off
    pub const AbsChargeOff: Self = Self(Cow::Borrowed("abs_charge_off"));

    /// Excess spread - Spread available to absorb losses
    pub const AbsExcessSpread: Self = Self(Cow::Borrowed("abs_excess_spread"));

    /// Senior credit enhancement in percent of collateral including funded
    /// accounts and outstanding recovery claims.
    pub const AbsCreditEnhancement: Self = Self(Cow::Borrowed("abs_ce_level"));

    /// Monthly principal payment rate of a card master trust, percent per month
    pub const AbsPaymentRate: Self = Self(Cow::Borrowed("abs_payment_rate"));

    // CLO-specific Metrics

    /// Weighted Average Rating Factor
    pub const CloWarf: Self = Self(Cow::Borrowed("clo_warf"));

    /// Weighted average spread of the performing collateral, in basis points.
    pub const CloWas: Self = Self(Cow::Borrowed("clo_was"));

    // CMBS-specific Metrics

    /// Debt Service Coverage Ratio
    pub const CmbsDscr: Self = Self(Cow::Borrowed("cmbs_dscr"));

    // Asset-backed facility metrics

    /// Borrowing base on the closing collateral, in currency units
    pub const AbfBorrowingBase: Self = Self(Cow::Borrowed("abf_borrowing_base"));

    /// Borrowing-base cushion, (base − drawn) / base in percent
    pub const AbfBorrowingBaseCushion: Self = Self(Cow::Borrowed("abf_borrowing_base_cushion"));

    /// Advance-rate utilization, drawn / borrowing base
    pub const AbfAdvanceRateUtilization: Self = Self(Cow::Borrowed("abf_advance_rate_utilization"));

    /// Lender IRR of the facility flows (annual decimal)
    pub const AbfFacilityIrr: Self = Self(Cow::Borrowed("abf_facility_irr"));

    /// Residual IRR of the synthetic deal (annual decimal)
    pub const AbfResidualIrr: Self = Self(Cow::Borrowed("abf_residual_irr"));
}
