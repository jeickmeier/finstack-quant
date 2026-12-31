//! Market convention definitions for indices, options, and credit.
//!
//! This module defines the data structures for all market convention types. Conventions capture
//! market-standard parameters such as day count conventions, business day adjustments, payment
//! frequencies, and settlement lags that are required for accurate instrument construction
//! and pricing.

use crate::market::conventions::ids::CdsDocClause;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::types::IndexId;
use serde::{Deserialize, Serialize};

/// Identifies one of the six embedded market convention registry families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConventionFamily {
    /// Rate index observation and swap-market conventions.
    RateIndex,
    /// CDS schedule and settlement conventions.
    Cds,
    /// Swaption market conventions.
    Swaption,
    /// Inflation swap market conventions.
    InflationSwap,
    /// Interest-rate future contract conventions.
    IrFuture,
    /// Cross-currency basis swap pair conventions.
    Xccy,
}

/// Source authority, version, and scope attached to a convention registry row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConventionProvenance {
    /// Governing authority or publisher (for example `"ISDA"`, `"NY Fed"`, `"CME Group"`).
    pub authority: String,
    /// Exact source rulebook, notice, or specification identifier.
    pub source_version: String,
    /// Applicable market, product, or historical qualification scope.
    pub scope: String,
}

/// Convention record bound to its data edition, half-open effective interval
/// `[effective_from, effective_to)`, and source provenance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatedConvention<T> {
    /// Positive data edition of the source registry (separate from schema version).
    pub edition: u32,
    /// Inclusive lower bound of the effective interval (`None` denotes an open lower bound).
    #[serde(
        default,
        deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_optional"
    )]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub effective_from: Option<Date>,
    /// Exclusive upper bound of the effective interval (`None` denotes an open upper bound).
    #[serde(
        default,
        deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_optional"
    )]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub effective_to: Option<Date>,
    /// Authority, source version, and applicability scope of this entry.
    pub provenance: ConventionProvenance,
    /// The convention payload.
    pub record: T,
}

impl<T> DatedConvention<T> {
    /// Returns `true` when `governing_date` lies inside the half-open interval
    /// `[effective_from, effective_to)`.
    ///
    /// # Arguments
    ///
    /// * `governing_date` - Owner-selected trade, issue, contract, or rule-application date.
    #[must_use]
    pub fn is_effective_on(&self, governing_date: Date) -> bool {
        self.effective_from
            .is_none_or(|from| governing_date >= from)
            && self.effective_to.is_none_or(|to| governing_date < to)
    }

    /// Returns `true` when neither bound is constrained.
    #[must_use]
    pub fn is_open_ended(&self) -> bool {
        self.effective_from.is_none() && self.effective_to.is_none()
    }
}

/// Type of rate index for convention determination.
///
/// Distinguishes between overnight risk-free rate (RFR) indices and term indices, which have
/// different conventions for compounding, payment frequencies, and reset lags.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_core::market::conventions::RateIndexKind;
///
/// let overnight = RateIndexKind::OvernightRfr;
/// let term = RateIndexKind::Term;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RateIndexKind {
    /// Overnight Risk-Free Rate index (e.g., SOFR, SONIA, ESTR).
    ///
    /// These indices require compounding conventions and typically use OIS-style swap conventions.
    OvernightRfr,
    /// Term index with a fixed period (e.g., 3M LIBOR, 6M EURIBOR).
    ///
    /// These indices have fixed reset periods and use standard swap conventions.
    Term,
}

/// Convention details for pricing instruments tied to a rate index.
///
/// This structure captures all market-standard parameters for instruments referencing a rate
/// index, including day count, business day conventions, payment frequencies, and settlement
/// lags. Used by builders to construct deposits, FRAs, swaps, and other rate instruments.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_core::market::conventions::{RateIndexConventions, RateIndexKind};
/// use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};
/// use finstack_quant_core::currency::Currency;
///
/// // In practice, conventions are loaded from the registry
/// // let conv = registry.require_rate_index(&IndexId::new("USD-SOFR-OIS"))?;
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RateIndexConventions {
    /// Operating currency of the index.
    pub currency: Currency,
    /// Index category (Overnight vs Term).
    pub kind: RateIndexKind,
    /// Index tenor (None for overnight indices).
    pub tenor: Option<Tenor>,
    /// Market standard day count convention.
    pub day_count: DayCount,
    /// Typical payment frequency for swaps referencing this index.
    pub default_payment_frequency: Tenor,
    /// Business days between accrual end and payment.
    pub default_payment_lag_days: i32,
    /// Business days between fixing and accrual start.
    pub default_reset_lag_days: i32,
    /// Methodology for compounding overnight rates (OIS only).
    pub ois_compounding: Option<FloatingLegCompounding>,
    /// Calendar governing benchmark publication dates (falls back to `market_calendar_id` in cashflows when omitted).
    pub publication_calendar_id: Option<String>,
    /// Business-day lag between observation value date and publication date.
    pub publication_lag_days: u32,

    // Swap market defaults
    /// Market-standard calendar identifier.
    pub market_calendar_id: String,
    /// Calendar of published benchmark observations and historical fixing lags.
    pub fixing_calendar_id: String,
    /// Market-standard spot settlement lag (business days).
    pub market_settlement_days: i32,
    /// Spot settlement lag of the underlying term benchmark deposit (business days).
    pub index_settlement_days: Option<i32>,
    /// Calendar of the underlying term benchmark deposit (falls back to `market_calendar_id` in cashflows when omitted).
    pub index_calendar_id: Option<String>,
    /// Whether the underlying term benchmark preserves business month-end rolls.
    pub index_business_eom: bool,
    /// Market-standard business day convention.
    pub market_business_day_convention: BusinessDayConvention,
    /// Market-standard fixed leg day count.
    pub default_fixed_leg_day_count: DayCount,
    /// Market-standard fixed leg frequency.
    pub default_fixed_leg_frequency: Tenor,
    /// Whether a spot-start month/year tenor preserves the last business day of the month.
    pub swap_end_of_month: bool,
    /// Stub rule for the fixed and floating coupon grids of a benchmark swap.
    pub swap_stub: finstack_quant_core::dates::StubKind,
}

impl RateIndexConventions {
    /// Whether this index's swap market rolls `date` at month end.
    ///
    /// True when [`Self::swap_end_of_month`] is set and no business day of the
    /// market calendar is left in the month after `date`.
    ///
    /// # Arguments
    ///
    /// * `date` - Swap start, already adjusted to a business day or not.
    ///
    /// # Errors
    ///
    /// Returns an error for an unknown market calendar or a date outside its range.
    pub fn rolls_at_month_end(&self, date: Date) -> Result<bool> {
        if !self.swap_end_of_month {
            return Ok(false);
        }
        let calendar = calendar_by_id_strict(&self.market_calendar_id)?;
        Ok(date.add_business_days(1, calendar)?.month() != date.month())
    }
}

/// Regional ISDA CDS schedule family.
///
/// Exact documentation clauses stay on the instrument or quote. This enum
/// identifies the regional schedule family used to resolve calendars,
/// day-count, frequency, stub, and settlement from the convention registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum CdsConvention {
    /// Standard North American convention (quarterly, Act/360).
    #[default]
    IsdaNa,
    /// Standard European convention (quarterly, Act/360).
    IsdaEu,
    /// Standard Asian convention (quarterly, Act/360).
    IsdaAs,
    /// Custom convention.
    Custom,
}

impl CdsConvention {
    /// Documentation-clause tag that identifies this regional family in the registry.
    #[must_use]
    pub fn as_doc_clause(self) -> CdsDocClause {
        match self {
            Self::IsdaNa => CdsDocClause::IsdaNa,
            Self::IsdaEu => CdsDocClause::IsdaEu,
            Self::IsdaAs => CdsDocClause::IsdaAs,
            Self::Custom => CdsDocClause::Custom,
        }
    }

    /// Map a documentation clause to its regional schedule family.
    ///
    /// Only exact family tags (`IsdaNa`, `IsdaEu`, `IsdaAs`, `Custom`) map to a
    /// family. Exact restructuring elections (`Cr14`/`Mr14`/`Mm14`/`Xr14`) and
    /// Australia/New Zealand clauses (`IsdaAu`/`IsdaNz`) return `None` so callers
    /// never silently remap them onto another region.
    ///
    /// # Arguments
    ///
    /// * `clause` - Quote or instrument documentation clause to classify
    #[must_use]
    pub fn family_from_doc_clause(clause: CdsDocClause) -> Option<Self> {
        match clause {
            CdsDocClause::IsdaNa => Some(Self::IsdaNa),
            CdsDocClause::IsdaEu => Some(Self::IsdaEu),
            CdsDocClause::IsdaAs => Some(Self::IsdaAs),
            CdsDocClause::Custom => Some(Self::Custom),
            CdsDocClause::IsdaAu
            | CdsDocClause::IsdaNz
            | CdsDocClause::Cr14
            | CdsDocClause::Mr14
            | CdsDocClause::Mm14
            | CdsDocClause::Xr14 => None,
        }
    }
}

impl std::fmt::Display for CdsConvention {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::IsdaNa => write!(f, "isda_na"),
            Self::IsdaEu => write!(f, "isda_eu"),
            Self::IsdaAs => write!(f, "isda_as"),
            Self::Custom => write!(f, "custom"),
        }
    }
}

impl std::str::FromStr for CdsConvention {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "isda_na" => Ok(Self::IsdaNa),
            "isda_eu" => Ok(Self::IsdaEu),
            "isda_as" => Ok(Self::IsdaAs),
            "custom" => Ok(Self::Custom),
            _ => Err(format!(
                "Unknown CDS convention: '{s}'. Expected one of: isda_na, isda_eu, isda_as, custom"
            )),
        }
    }
}

/// Resolved CDS schedule and settlement settings from the convention registry.
///
/// Exact documentation clauses remain on the instrument or quote. `family`
/// is the regional schedule family used to select these settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CdsConventionSpec {
    /// Regional schedule family represented by this registry row.
    pub family: CdsConvention,
    /// The calendar used for business day adjustments.
    pub calendar_id: String,
    /// The day count convention for the premium leg.
    pub day_count: DayCount,
    /// The business day convention.
    pub business_day_convention: BusinessDayConvention,
    /// Stub convention used when constructing the premium schedule.
    pub stub: StubKind,
    /// Regional registry settlement lag in business days. The standard CDS
    /// model prices protection at default and settles spot cash at T+3.
    pub settlement_days: u16,
    /// The payment frequency of the premium leg.
    pub frequency: Tenor,
}

/// Conventions for Swaptions (Volatility Surfaces).
///
/// Defines market-standard parameters for swaption instruments, including exercise calendars,
/// business day conventions, fixed leg conventions, and floating leg index references. Used
/// by swaption builders to construct instruments with correct market conventions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SwaptionConventions {
    /// Calendar for exercise and settlement.
    pub calendar_id: String,
    /// Settlement lag in business days.
    pub settlement_days: i32,
    /// Business day convention for dates.
    pub business_day_convention: BusinessDayConvention,
    /// Fixed leg payment frequency.
    pub fixed_leg_frequency: Tenor,
    /// Fixed leg day count.
    pub fixed_leg_day_count: DayCount,
    /// Floating leg index (implies float leg conventions).
    pub float_leg_index: String,
}

/// Conventions for Inflation Swaps (ZCIS).
///
/// Defines market-standard parameters for inflation swap instruments, including payment
/// calendars, business day conventions, day count conventions, and inflation lag periods.
/// Used by inflation swap builders to construct instruments with correct market conventions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InflationSwapConventions {
    /// Calendar for payment/fixing.
    pub calendar_id: String,
    /// Settlement lag in business days.
    pub settlement_days: i32,
    /// Business day convention.
    pub business_day_convention: BusinessDayConvention,
    /// Day count for the fixed leg.
    pub day_count: DayCount,
    /// Inflation lag (observation lag) in months/period.
    pub inflation_lag: Tenor,
    /// Monthly reference CPI rule: interpolated daily for USD, monthly step for EUR/UK.
    pub interpolation: finstack_quant_core::market_data::scalars::SeriesInterpolation,
}

/// Conventions for cross-currency basis swaps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct XccyConventions {
    /// Base (foreign) currency of the pair.
    pub base_currency: Currency,
    /// Quote (domestic) currency of the pair.
    pub quote_currency: Currency,
    /// Rate index identifier for the base-currency floating leg.
    pub base_index_id: IndexId,
    /// Rate index identifier for the quote-currency floating leg.
    pub quote_index_id: IndexId,
    /// Standard T+N spot settlement lag in business days.
    pub settlement_days: u32,
    /// Coupon payment frequency for both legs.
    pub payment_frequency: Tenor,
    /// Business days from each period end to the interest payment, for both
    /// legs. Counted on the joint calendar of `base_calendar_id` and
    /// `quote_calendar_id`, so both currencies pay interest on one date. It
    /// replaces the payment lag of each leg's own index.
    pub payment_lag_days: u32,
    /// Accrual day count convention.
    pub day_count: DayCount,
    /// Business day convention for schedule and settlement dates.
    pub business_day_convention: BusinessDayConvention,
    /// Base-currency calendar identifier for business day adjustments.
    pub base_calendar_id: String,
    /// Quote-currency calendar identifier for business day adjustments.
    pub quote_calendar_id: String,
    /// Notional-exchange behaviour for this currency pair.
    ///
    /// For G10 pairs quoted against USD (where `quote_currency = USD`, such as
    /// `EUR/USD`), the embedded registry uses `MtmResetting { resetting_side: Leg2 }`:
    /// the quote-currency leg (`Leg2`) has its notional re-marked each period against
    /// the base-currency leg (`Leg1`) in current FX. Pair conventions registered with
    /// USD as `base_currency` must invert this to `Leg1`. Registry entries must state
    /// this field explicitly.
    pub notional_exchange: crate::instruments::NotionalExchange,
}

/// Rule for deriving an interest-rate future's reference period from its expiry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IrFutureReferencePeriod {
    /// The quoted expiry precedes the term-rate period; the period starts after the
    /// configured business-day settlement lag.
    ForwardStarting,
    /// The quoted expiry is the business day before the ending IMM Wednesday; the
    /// reference period runs between IMM Wednesdays and settles in arrears.
    ImmQuarterInArrears,
    /// The reference period is the complete calendar month containing the quoted
    /// expiry and settles in arrears.
    CalendarMonthInArrears,
    /// The reference period runs from the first business day in the expiry month
    /// to the first business day of the following month and settles in arrears.
    BusinessMonthInArrears,
}

/// Conventions for Interest Rate Futures.
///
/// Defines market-standard parameters for interest rate future contracts, including contract
/// specifications, reference-period construction, settlement lags, and optional convexity
/// adjustments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IrFutureConventions {
    /// Underlying rate index identifier.
    pub index_id: IndexId,
    /// Exchange-defined averaging or fixing method for final settlement.
    pub compounding: finstack_quant_cashflows::builder::FloatingLegCompounding,
    /// Rule used to derive the rate reference period from the quoted expiry.
    pub reference_period: IrFutureReferencePeriod,
    /// Calendar for business day adjustments.
    pub calendar_id: String,
    /// Business-day lag from expiry to period start for forward-starting contracts.
    ///
    /// This must be zero for in-arrears reference-period rules.
    pub settlement_days: i32,
    /// Number of delivery months for the underlying rate period.
    pub delivery_months: u8,
    /// Face value of the contract.
    pub face_value: f64,
    /// Tick size in price points.
    pub tick_size: f64,
    /// Tick value in currency units.
    pub tick_value: f64,
    /// Optional convexity adjustment in rate terms.
    #[serde(default)]
    pub convexity_adjustment: Option<f64>,
}

/// Valuation presentation and pricing policy for CDS marks.
///
/// Each variant bundles a coherent set of choices (premium-leg accrual schedule,
/// Act/360 accrual day counting, accrual-on-default bias, clean/dirty NPV,
/// par-spread denominator). Mixing those choices via separate boolean
/// overrides is intentionally not supported — the variants here are the only
/// conventions traded in practice.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CdsValuationConvention {
    /// ISDA-style dirty model PV.
    ///
    /// Premium-leg cashflows accrue between unadjusted IMM dates, the final
    /// coupon excludes the maturity day, and the reported NPV is the dirty
    /// model PV (no add-back of accrued premium). Par spread uses the risky
    /// annuity denominator. Use only for direct reproduction of academic ISDA
    /// Standard Model literature.
    IsdaDirty,
    /// Bloomberg CDSW clean principal presentation and premium-leg policy.
    ///
    /// This is the industry-standard convention used by Bloomberg CDSW and
    /// the ISDA Standard Upfront Model. It is the default for new
    /// `CreditDefaultSwap` instances:
    ///
    /// - Intermediate premium cashflows accrue between business-day-adjusted
    ///   dates. Final accrual ends on unadjusted maturity; the final payment
    ///   follows the business-day convention independently.
    /// - The final coupon period is inclusive of the maturity date (extra
    ///   day) per CDSW convention.
    /// - NPV is the valuation-date PV of clean principal. Standard spot
    ///   cash includes the accrued rebate at T+3 business days. Protection
    ///   pays at default independently of that cash date.
    /// - Par spread uses the running annuity including accrual-on-default,
    ///   less the discounted accrued rebate.
    /// - Hazard rebootstrap inside risk metrics (CS01, recovery01, etc.)
    ///   inherits the same CDSW pricer convention so sensitivities are
    ///   self-consistent with the base PV.
    #[default]
    BloombergCdswClean,
    /// Bloomberg CDSW clean principal with full premium leg in the par-spread
    /// denominator (distressed-credit variant).
    ///
    /// Par spread uses the full running premium including accrual-on-default
    /// before deducting the accrued rebate. Clean NPV is unchanged.
    BloombergCdswCleanFullPremium,
    /// QuantLib `IsdaCdsEngine` parity convention.
    ///
    /// Reproduces QuantLib's CDS output: dirty PV (no clean add-back),
    /// business-day-adjusted premium accrual periods, full premium leg in
    /// the par-spread denominator, QuantLib `Actual360(true)` accrual (every
    /// Act/360 premium period includes its end date) and the `IsdaCdsEngine`
    /// `HalfDayBias` accrual-on-default adjustment.
    QuantLibIsdaParity,
}

impl CdsValuationConvention {
    /// Whether the convention reports clean principal (with accrued add-back).
    #[must_use]
    pub fn uses_clean_price(self) -> bool {
        matches!(
            self,
            Self::BloombergCdswClean | Self::BloombergCdswCleanFullPremium
        )
    }

    /// Whether the convention uses business-day-adjusted premium accrual periods.
    #[must_use]
    pub fn uses_adjusted_premium_accrual_dates(self) -> bool {
        matches!(
            self,
            Self::BloombergCdswClean
                | Self::BloombergCdswCleanFullPremium
                | Self::QuantLibIsdaParity
        )
    }

    /// Whether the displayed par spread uses the full running annuity.
    ///
    /// All conventions include accrual on default. Only the standard clean
    /// Bloomberg quote subtracts the accrued rebate from that annuity.
    #[must_use]
    pub fn par_spread_uses_full_premium(self) -> bool {
        self != Self::BloombergCdswClean
    }

    /// Whether every Act/360 premium accrual period includes its end date.
    ///
    /// Matches QuantLib's `Actual360(true)` day count, used only by
    /// [`Self::QuantLibIsdaParity`]. The Bloomberg CDSW conventions include
    /// the maturity day in the final period only.
    #[must_use]
    pub fn act360_includes_last_day(self) -> bool {
        matches!(self, Self::QuantLibIsdaParity)
    }

    /// Whether the accrual-on-default integral adds QuantLib's half-day bias.
    ///
    /// Matches `IsdaCdsEngine::HalfDayBias`, used only by
    /// [`Self::QuantLibIsdaParity`].
    #[must_use]
    pub fn aod_half_day_bias(self) -> bool {
        matches!(self, Self::QuantLibIsdaParity)
    }

    /// Lower bound of the protection-leg integral: the last date on which a
    /// default is *not* covered, so protection runs from the end of this day.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date; defaults on or before it are already known
    ///   and never covered.
    /// * `protection_start` - The contract's protection effective date
    ///   (`CreditDefaultSwap::protection_start`): the premium start for a spot
    ///   CDS, the forward protection date for a forward-starting CDS.
    ///
    /// - ISDA Standard Model / Markit step protection in at T+1: a default on
    ///   the valuation date itself is not covered (~$5/$10M/day on a 100bp
    ///   name), so the bound is `max(as_of + 1, protection_start)`.
    /// - QuantLib's `IsdaCdsEngine` covers the whole effective start day: it
    ///   integrates from `max(protection_start, as_of + 1) - 1`. For a spot
    ///   CDS that is the valuation date (the in-tree
    ///   `cds_quantlib_flat_hazard_decomposition` golden pins it); for a
    ///   forward-starting CDS it is the day before the protection start.
    /// - Bloomberg CDSW/CDSO integrate from the valuation date itself
    ///   ("Protection starts immediately", DOCS 2057273 §3), or from the
    ///   forward protection date; the in-tree Bloomberg parity goldens pin
    ///   this behaviour.
    #[must_use]
    pub fn protection_leg_start(
        self,
        as_of: finstack_quant_core::dates::Date,
        protection_start: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::dates::Date {
        let next_day = as_of + time::Duration::days(1);
        match self {
            Self::IsdaDirty => next_day.max(protection_start),
            Self::QuantLibIsdaParity => next_day.max(protection_start) - time::Duration::days(1),
            Self::BloombergCdswClean | Self::BloombergCdswCleanFullPremium => {
                as_of.max(protection_start)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_rejects_unknown<T: for<'de> serde::Deserialize<'de>>(value: serde_json::Value) {
        let mut obj = value;
        obj["unexpected"] = serde_json::json!(1);
        assert!(serde_json::from_value::<T>(obj).is_err());
    }

    #[test]
    fn protection_leg_start_matches_each_engine_for_spot_and_forward_cds() {
        use time::macros::date;
        let as_of = date!(2026 - 01 - 05);
        let spot = as_of;
        let forward = date!(2026 - 06 - 22);
        let cases = [
            (
                CdsValuationConvention::IsdaDirty,
                spot,
                date!(2026 - 01 - 06),
            ),
            (CdsValuationConvention::IsdaDirty, forward, forward),
            (CdsValuationConvention::BloombergCdswClean, spot, as_of),
            (CdsValuationConvention::BloombergCdswClean, forward, forward),
            // QuantLib IsdaCdsEngine: max(protectionStart, evalDate + 1) - 1.
            (CdsValuationConvention::QuantLibIsdaParity, spot, as_of),
            // A T+1 step-in covers the whole valuation day in QuantLib.
            (
                CdsValuationConvention::QuantLibIsdaParity,
                date!(2026 - 01 - 06),
                as_of,
            ),
            (
                CdsValuationConvention::IsdaDirty,
                date!(2026 - 01 - 06),
                date!(2026 - 01 - 06),
            ),
            (
                CdsValuationConvention::QuantLibIsdaParity,
                forward,
                date!(2026 - 06 - 21),
            ),
        ];
        for (convention, protection_start, expected) in cases {
            assert_eq!(
                convention.protection_leg_start(as_of, protection_start),
                expected,
                "{convention:?} with protection start {protection_start}"
            );
        }
    }

    #[test]
    // schema-rejection-test
    fn convention_structs_reject_unknown_fields() {
        assert_rejects_unknown::<RateIndexConventions>(
            serde_json::to_value(RateIndexConventions {
                swap_end_of_month: true,
                swap_stub: finstack_quant_core::dates::StubKind::ShortFront,
                currency: Currency::USD,
                kind: RateIndexKind::OvernightRfr,
                tenor: None,
                day_count: DayCount::Act360,
                default_payment_frequency: Tenor::annual(),
                default_payment_lag_days: 2,
                default_reset_lag_days: 0,
                ois_compounding: None,
                publication_calendar_id: Some("usny".to_string()),
                publication_lag_days: 1,
                market_calendar_id: "usny".to_string(),
                fixing_calendar_id: "usny".to_string(),
                market_settlement_days: 2,
                index_settlement_days: None,
                index_calendar_id: None,
                index_business_eom: false,
                market_business_day_convention: BusinessDayConvention::ModifiedFollowing,
                default_fixed_leg_day_count: DayCount::Act360,
                default_fixed_leg_frequency: Tenor::annual(),
            })
            .expect("serialize"),
        );

        assert_rejects_unknown::<CdsConventionSpec>(
            serde_json::to_value(CdsConventionSpec {
                family: CdsConvention::IsdaNa,
                calendar_id: "usny".to_string(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Following,
                stub: StubKind::ShortFront,
                settlement_days: 3,
                frequency: Tenor::quarterly(),
            })
            .expect("serialize"),
        );

        assert_rejects_unknown::<SwaptionConventions>(
            serde_json::to_value(SwaptionConventions {
                calendar_id: "usny".to_string(),
                settlement_days: 2,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                fixed_leg_frequency: Tenor::semi_annual(),
                fixed_leg_day_count: DayCount::Thirty360,
                float_leg_index: "USD-SOFR-3M".to_string(),
            })
            .expect("serialize"),
        );

        assert_rejects_unknown::<InflationSwapConventions>(
            serde_json::to_value(InflationSwapConventions {
                calendar_id: "usny".to_string(),
                settlement_days: 2,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                day_count: DayCount::Thirty360,
                inflation_lag: Tenor::quarterly(),
                interpolation:
                    finstack_quant_core::market_data::scalars::SeriesInterpolation::Linear,
            })
            .expect("serialize"),
        );

        assert_rejects_unknown::<XccyConventions>(
            serde_json::to_value(XccyConventions {
                base_currency: Currency::EUR,
                quote_currency: Currency::USD,
                base_index_id: IndexId::new("EUR-EURIBOR-3M"),
                quote_index_id: IndexId::new("USD-SOFR-3M"),
                settlement_days: 2,
                payment_frequency: Tenor::quarterly(),
                payment_lag_days: 2,
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                base_calendar_id: "target2".to_string(),
                quote_calendar_id: "usny".to_string(),
                notional_exchange: crate::instruments::NotionalExchange::InitialAndFinal,
            })
            .expect("serialize"),
        );
    }
}
