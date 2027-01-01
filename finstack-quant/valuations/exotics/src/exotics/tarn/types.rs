//! Target Redemption Note (TARN) instrument definition.

use crate::exotics::hw1f_note::{
    ObservedCouponFixing, PendingNoteCoupon, RateNotePeriod, build_floating_coupon_flow,
    build_principal_redemption_flow, checked_decimal_mul, period_accrual_fraction,
    resolve_rate_note_periods, signed_money, validate_rate_note_periods,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::decimal::{decimal_to_f64_nearest, f64_to_decimal};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_core::{Error, Result, validation};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position};
use rust_decimal::Decimal;
use std::collections::BTreeSet;

/// Authorized historical state for a seasoned TARN.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TarnState {
    /// Ordered prefix of authorized index fixings covering elapsed periods
    /// (stopping at any period that already triggered target redemption).
    FixingPrefix {
        /// Ordered fixings covering the exact elapsed prefix of the schedule.
        fixings: Vec<ObservedCouponFixing>,
    },
    /// Validated point-in-time snapshot summarizing the processed prefix.
    Snapshot {
        /// Number of leading coupon periods already fixed and processed.
        processed_periods: usize,
        /// Remaining cumulative coupon entitlement fraction (`0 <= remaining_target <= target_coupon`).
        #[serde(with = "finstack_quant_core::wire::decimal")]
        #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
        remaining_target: Decimal,
        /// Zero-based index of the period (`< processed_periods`) that triggered
        /// early redemption, if the target was reached in the processed prefix.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        triggered_period: Option<usize>,
        /// Fixed coupons from the processed prefix that remain unpaid as of valuation.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pending_coupons: Vec<PendingNoteCoupon>,
    },
}

/// Target Redemption Note (TARN).
///
/// Pays periodic coupons `max(fixed_rate - floating_rate, floor) * accrual_fraction`
/// until the cumulative coupon entitlement reaches `target_coupon`, at which
/// point the final coupon is truncated to the remaining target and the note
/// redeems at par on that period's payment date.
///
/// # Target Knockout
///
/// All contractual rate terms (`fixed_rate`, `coupon_floor`, `target_coupon`)
/// and cumulative entitlement accounting use exact [`Decimal`] arithmetic, and
/// coupon cash is computed via exact [`Money::checked_mul`]. A zero target
/// redeems par deterministically on the first payment date with zero interest
/// and zero Monte Carlo simulation.
///
/// # References
///
/// - Brigo, D., & Mercurio, F. (2006). *Interest Rate Models - Theory and
///   Practice* (2nd ed.). Springer. Chapter 14: Exotic Derivatives. `docs/REFERENCES.md#brigo-mercurio-2006-interest-rate-models`
#[derive(
    finstack_quant_valuations_macros::FinancialBuilder,
    PartialEq,
    Clone,
    Debug,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct Tarn {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Holder position direction (`long` receives coupons and par; `short` pays).
    pub position: Position,
    /// Fixed coupon rate (the "strike" rate) as a decimal annual rate (`0.05` = 5%).
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub fixed_rate: Decimal,
    /// Non-negative floor on each period's annual coupon rate (typically `0`).
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub coupon_floor: Decimal,
    /// Exact non-negative cumulative coupon entitlement target as a fraction of notional.
    ///
    /// A zero target schedules par redemption at the first contractual coupon
    /// payment date with zero interest and zero simulated work.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub target_coupon: Decimal,
    /// Notional face amount in the note currency.
    pub notional: Money,
    /// Accrual start of the first coupon period (and first fixing date when `periods` is omitted).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start_date: Date,
    /// Coupon payment dates, one per period, strictly ascending and after
    /// `start_date`. When `periods` is omitted, period `i` accrues from the
    /// previous payment date (or `start_date`) to `payment_dates[i]` and fixes
    /// in advance at its start.
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    pub payment_dates: Vec<Date>,
    /// Optional explicit per-period schedule separating fixing, index start/end,
    /// accrual start/end, and payment dates (including overlapping reset/payment dates).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub periods: Option<Vec<RateNotePeriod>>,
    /// Authorized historical fixing prefix or validated snapshot for seasoned notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seasoned_state: Option<TarnState>,
    /// Recorded settlement disposition of the par redemption once due.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal_status: Option<PaymentDisposition>,
    /// Contractual tenor of the observed floating index (e.g. 3M, 6M); must match the forward curve tenor.
    pub index_tenor: Tenor,
    /// Rates forward curve that projects the floating index (also the fixing-series key).
    pub forward_curve_id: CurveId,
    /// Discount curve ID for PV calculations.
    pub discount_curve_id: CurveId,
    /// Day count convention for coupon accrual (and default index day count).
    pub day_count: DayCount,
    /// Instrument-owned pricing inputs.
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::is_empty"
    )]
    #[builder(default)]
    pub instrument_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::is_empty"
    )]
    #[builder(default)]
    pub metric_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides::is_empty"
    )]
    #[builder(default)]
    pub scenario_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides,
    /// Attributes for scenario selection.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(Tarn);

/// Compute one TARN candidate coupon fraction in exact [`Decimal`] arithmetic:
/// `max(fixed_rate - floating_rate, coupon_floor) * accrual_fraction`.
pub(crate) fn tarn_candidate_coupon_decimal(
    fixed_rate: Decimal,
    coupon_floor: Decimal,
    floating_rate: Decimal,
    accrual_fraction: Decimal,
) -> Result<Decimal> {
    let raw = fixed_rate
        .checked_sub(floating_rate)
        .ok_or_else(|| Error::Validation("TARN candidate coupon subtraction overflowed".into()))?;
    let rate = raw.max(coupon_floor);
    checked_decimal_mul(rate, accrual_fraction)
}

/// Exact Decimal TARN coupon entitlement ledger (fractions of notional).
///
/// Tracks cumulative earned coupon entitlement against the target without
/// binary64 rounding drift (accepted `TARN-TARGET` Clauses 1–2).
#[derive(Debug, Clone)]
pub(crate) struct TargetTracker {
    initial_cumulative: Decimal,
    initial_knocked_out: bool,
    cumulative_coupon: Decimal,
    target: Decimal,
    knocked_out: bool,
}

impl TargetTracker {
    pub(crate) fn new(target: Decimal) -> Self {
        Self::with_initial(target, Decimal::ZERO, false)
    }

    pub(crate) fn with_initial(
        target: Decimal,
        initial_cumulative: Decimal,
        initial_knocked_out: bool,
    ) -> Self {
        Self {
            initial_cumulative,
            initial_knocked_out,
            cumulative_coupon: initial_cumulative,
            target,
            knocked_out: initial_knocked_out,
        }
    }

    pub(crate) fn add_coupon(&mut self, candidate: Decimal) -> Result<Decimal> {
        if self.knocked_out {
            return Ok(Decimal::ZERO);
        }
        let remaining = self
            .target
            .checked_sub(self.cumulative_coupon)
            .ok_or_else(|| {
                Error::Validation(
                    "TARN remaining target subtraction overflowed Decimal".to_string(),
                )
            })?;
        let actual = if candidate >= remaining {
            self.knocked_out = true;
            remaining.max(Decimal::ZERO)
        } else {
            candidate
        };
        self.cumulative_coupon = self.cumulative_coupon.checked_add(actual).ok_or_else(|| {
            Error::Validation("TARN cumulative coupon addition overflowed Decimal".to_string())
        })?;
        Ok(actual)
    }

    pub(crate) fn cumulative(&self) -> Decimal {
        self.cumulative_coupon
    }

    pub(crate) fn cumulative_f64(&self) -> f64 {
        decimal_to_f64_nearest(self.cumulative_coupon)
    }

    pub(crate) fn is_knocked_out(&self) -> bool {
        self.knocked_out
    }

    pub(crate) fn reset(&mut self) {
        self.cumulative_coupon = self.initial_cumulative;
        self.knocked_out = self.initial_knocked_out;
    }
}

/// One resolved fixed coupon from a seasoned TARN prefix or snapshot.
#[derive(Debug, Clone)]
pub(crate) struct ResolvedFixedTarnCoupon {
    pub(crate) period_index: usize,
    pub(crate) period: RateNotePeriod,
    pub(crate) accrual_fraction: f64,
    pub(crate) effective_rate: f64,
    pub(crate) observed_fixing: Option<Decimal>,
    pub(crate) amount: Money,
}

/// Output of validating and replaying `Tarn::seasoned_state` as of `as_of`.
#[derive(Debug, Clone)]
pub(crate) struct ResolvedTarnPrefix {
    pub(crate) processed_periods: usize,
    pub(crate) cumulative_coupon: Decimal,
    pub(crate) triggered_period: Option<usize>,
    pub(crate) payable_coupons: Vec<ResolvedFixedTarnCoupon>,
}

impl Tarn {
    /// Resolve the effective per-period schedule (explicit `periods` or consecutive boundaries).
    pub(crate) fn resolved_periods(&self) -> Result<Vec<RateNotePeriod>> {
        resolve_rate_note_periods(
            self.start_date,
            &self.payment_dates,
            self.index_tenor,
            self.periods.as_deref(),
        )
    }

    /// Validate the TARN parameters and any explicit schedule or seasoned state.
    pub fn validate(&self) -> Result<()> {
        validation::require_with(!self.payment_dates.is_empty(), || {
            "TARN requires at least one payment date".to_string()
        })?;

        if let Some(periods) = &self.periods {
            validate_rate_note_periods("TARN", self.start_date, &self.payment_dates, periods)?;
        } else {
            validation::validate_sorted_strict(
                &self.period_boundaries(),
                "TARN start_date followed by payment_dates",
            )?;
        }

        validation::validate_f64_positive(self.notional.amount(), "TARN notional")?;

        validation::require_with(self.target_coupon >= Decimal::ZERO, || {
            format!(
                "TARN target_coupon ({}) must be non-negative",
                self.target_coupon
            )
        })?;

        validation::require_with(self.coupon_floor >= Decimal::ZERO, || {
            format!(
                "TARN coupon_floor ({}) must be non-negative",
                self.coupon_floor
            )
        })?;

        if let Some(state) = &self.seasoned_state {
            let periods = self.resolved_periods()?;
            match state {
                TarnState::FixingPrefix { fixings } => {
                    validation::require_with(fixings.len() <= periods.len(), || {
                        format!(
                            "TARN '{}' seasoned fixing prefix length ({}) exceeds schedule length ({})",
                            self.id,
                            fixings.len(),
                            periods.len()
                        )
                    })?;
                    for (idx, (obs, period)) in fixings.iter().zip(&periods).enumerate() {
                        validation::require_with(obs.fixing_date == period.fixing_date, || {
                            format!(
                                "TARN '{}' fixing[{idx}] date ({}) does not match period fixing_date ({})",
                                self.id, obs.fixing_date, period.fixing_date
                            )
                        })?;
                    }
                }
                TarnState::Snapshot {
                    processed_periods,
                    remaining_target,
                    triggered_period,
                    pending_coupons,
                } => {
                    validation::require_with(*processed_periods <= periods.len(), || {
                        format!(
                            "TARN '{}' snapshot processed_periods ({processed_periods}) exceeds schedule length ({})",
                            self.id,
                            periods.len()
                        )
                    })?;
                    validation::require_with(
                        *remaining_target >= Decimal::ZERO
                            && *remaining_target <= self.target_coupon,
                        || {
                            format!(
                                "TARN '{}' snapshot remaining_target ({remaining_target}) must lie in [0, {}]",
                                self.id, self.target_coupon
                            )
                        },
                    )?;
                    if let Some(trig) = triggered_period {
                        validation::require_with(*trig < *processed_periods, || {
                            format!(
                                "TARN '{}' snapshot triggered_period ({trig}) must be < processed_periods ({processed_periods})",
                                self.id
                            )
                        })?;
                        validation::require_with(remaining_target.is_zero(), || {
                            format!(
                                "TARN '{}' snapshot triggered_period ({trig}) requires remaining_target == 0",
                                self.id
                            )
                        })?;
                    } else if remaining_target.is_zero() && *processed_periods > 0 {
                        return Err(Error::Validation(format!(
                            "TARN '{}' snapshot with remaining_target == 0 after {processed_periods} period(s) requires triggered_period",
                            self.id
                        )));
                    }
                    let mut seen = BTreeSet::new();
                    for pending in pending_coupons {
                        validation::require_with(
                            pending.period_index < *processed_periods,
                            || {
                                format!(
                                    "TARN '{}' pending coupon period_index ({}) must be < processed_periods ({processed_periods})",
                                    self.id, pending.period_index
                                )
                            },
                        )?;
                        if let Some(trig) = triggered_period {
                            validation::require_with(pending.period_index <= *trig, || {
                                format!(
                                    "TARN '{}' pending coupon period_index ({}) exceeds triggered_period ({trig})",
                                    self.id, pending.period_index
                                )
                            })?;
                        }
                        validation::require_with(seen.insert(pending.period_index), || {
                            format!(
                                "TARN '{}' duplicate pending coupon for period_index {}",
                                self.id, pending.period_index
                            )
                        })?;
                        let period = &periods[pending.period_index];
                        validation::require_with(
                            pending.payment_date == period.payment_date,
                            || {
                                format!(
                                    "TARN '{}' pending coupon payment_date ({}) does not match period {} payment_date ({})",
                                    self.id,
                                    pending.payment_date,
                                    pending.period_index,
                                    period.payment_date
                                )
                            },
                        )?;
                        validation::require_with(
                            pending.amount.currency() == self.notional.currency(),
                            || {
                                format!(
                                    "TARN '{}' pending coupon currency ({}) must match note currency ({})",
                                    self.id,
                                    pending.amount.currency(),
                                    self.notional.currency()
                                )
                            },
                        )?;
                        validation::require_with(
                            pending.amount.amount_decimal() >= Decimal::ZERO,
                            || {
                                format!(
                                    "TARN '{}' pending coupon amount must be non-negative",
                                    self.id
                                )
                            },
                        )?;
                        validation::require_with(pending.coupon_rate >= Decimal::ZERO, || {
                            format!(
                                "TARN '{}' pending coupon_rate must be non-negative",
                                self.id
                            )
                        })?;
                    }
                }
            }
        }

        Ok(())
    }

    /// Resolve and validate seasoned prefix state against `as_of` and `market.get_information_date`.
    pub(crate) fn resolve_seasoned_prefix(
        &self,
        periods: &[RateNotePeriod],
        market: &MarketContext,
        as_of: Date,
    ) -> Result<ResolvedTarnPrefix> {
        let known_date = market.get_information_date(as_of);
        let strictly_elapsed = periods.iter().take_while(|p| p.fixing_date < as_of).count();

        match &self.seasoned_state {
            None => {
                if strictly_elapsed > 0 {
                    return Err(Error::Validation(format!(
                        "Seasoned TARN '{}' has {strictly_elapsed} elapsed fixing(s) before {as_of} and requires seasoned_state (fixing_prefix or snapshot)",
                        self.id
                    )));
                }
                Ok(ResolvedTarnPrefix {
                    processed_periods: 0,
                    cumulative_coupon: Decimal::ZERO,
                    triggered_period: None,
                    payable_coupons: Vec::new(),
                })
            }
            Some(TarnState::FixingPrefix { fixings }) => {
                let mut tracker = TargetTracker::new(self.target_coupon);
                let mut triggered_period = None;
                let mut payable_coupons = Vec::new();
                for (idx, (obs, period)) in fixings.iter().zip(periods).enumerate() {
                    if tracker.is_knocked_out() {
                        return Err(Error::Validation(format!(
                            "TARN '{}' fixing prefix supplies period {idx} after target already triggered",
                            self.id
                        )));
                    }
                    if obs.fixing_date > known_date {
                        return Err(Error::Validation(format!(
                            "TARN '{}' cannot supply observed fixing for future fixing date {} (information date {known_date})",
                            self.id, obs.fixing_date
                        )));
                    }
                    let accrual_fraction =
                        period_accrual_fraction("TARN", &self.id, self.day_count, period)?;
                    let accrual_dec = f64_to_decimal(accrual_fraction)?;
                    let candidate = tarn_candidate_coupon_decimal(
                        self.fixed_rate,
                        self.coupon_floor,
                        obs.rate,
                        accrual_dec,
                    )?;
                    let actual = tracker.add_coupon(candidate)?;
                    let amount = self.notional.checked_mul(actual)?;
                    let effective_rate = decimal_to_f64_nearest(actual) / accrual_fraction;
                    if tracker.is_knocked_out() {
                        triggered_period = Some(idx);
                    }
                    if PaymentDisposition::payable(obs.coupon_status, period.payment_date, as_of)? {
                        payable_coupons.push(ResolvedFixedTarnCoupon {
                            period_index: idx,
                            period: *period,
                            accrual_fraction,
                            effective_rate,
                            observed_fixing: Some(obs.rate),
                            amount,
                        });
                    }
                }
                if triggered_period.is_none() && fixings.len() < strictly_elapsed {
                    return Err(Error::Validation(format!(
                        "Seasoned TARN '{}' fixing prefix covers {} period(s) but {strictly_elapsed} fixing(s) elapsed before {as_of}",
                        self.id,
                        fixings.len()
                    )));
                }
                Ok(ResolvedTarnPrefix {
                    processed_periods: fixings.len(),
                    cumulative_coupon: tracker.cumulative(),
                    triggered_period,
                    payable_coupons,
                })
            }
            Some(TarnState::Snapshot {
                processed_periods,
                remaining_target,
                triggered_period,
                pending_coupons,
            }) => {
                if triggered_period.is_none() && *processed_periods < strictly_elapsed {
                    return Err(Error::Validation(format!(
                        "Seasoned TARN '{}' snapshot covers {processed_periods} period(s) but {strictly_elapsed} fixing(s) elapsed before {as_of}",
                        self.id
                    )));
                }
                for (idx, period) in periods.iter().take(*processed_periods).enumerate() {
                    if period.fixing_date > known_date {
                        return Err(Error::Validation(format!(
                            "TARN '{}' snapshot covers future period {idx} fixing date {} (information date {known_date})",
                            self.id, period.fixing_date
                        )));
                    }
                }
                let cumulative_coupon = self
                    .target_coupon
                    .checked_sub(*remaining_target)
                    .ok_or_else(|| {
                        Error::Validation(
                            "TARN snapshot remaining_target subtraction overflow".into(),
                        )
                    })?;
                let mut payable_coupons = Vec::new();
                for pending in pending_coupons {
                    let period = periods[pending.period_index];
                    if PaymentDisposition::payable(
                        pending.coupon_status,
                        pending.payment_date,
                        as_of,
                    )? {
                        let accrual_fraction =
                            period_accrual_fraction("TARN", &self.id, self.day_count, &period)?;
                        payable_coupons.push(ResolvedFixedTarnCoupon {
                            period_index: pending.period_index,
                            period,
                            accrual_fraction,
                            effective_rate: decimal_to_f64_nearest(pending.coupon_rate),
                            observed_fixing: None,
                            amount: pending.amount,
                        });
                    }
                }
                payable_coupons.sort_by_key(|c| c.period_index);
                Ok(ResolvedTarnPrefix {
                    processed_periods: *processed_periods,
                    cumulative_coupon,
                    triggered_period: *triggered_period,
                    payable_coupons,
                })
            }
        }
    }

    /// Coupon period boundaries: `start_date` followed by every payment date.
    ///
    /// Period `i` accrues over `[boundaries[i], boundaries[i + 1]]`, fixes in
    /// advance at `boundaries[i]` and pays at `boundaries[i + 1]`.
    pub(crate) fn period_boundaries(&self) -> Vec<Date> {
        crate::exotics::hw1f_note::period_boundaries(self.start_date, &self.payment_dates)
    }

    /// Create a canonical example TARN for testing.
    pub fn example() -> Result<Self> {
        use finstack_quant_core::currency::Currency;

        let start_date = time::macros::date!(2026 - 06 - 30);
        let payment_dates = vec![
            time::macros::date!(2026 - 12 - 31),
            time::macros::date!(2027 - 06 - 30),
            time::macros::date!(2027 - 12 - 31),
            time::macros::date!(2028 - 06 - 30),
            time::macros::date!(2028 - 12 - 31),
            time::macros::date!(2029 - 06 - 30),
            time::macros::date!(2029 - 12 - 31),
            time::macros::date!(2030 - 06 - 30),
            time::macros::date!(2030 - 12 - 31),
        ];

        Ok(Tarn {
            id: InstrumentId::new("TARN-USD-5Y"),
            position: Position::Long,
            fixed_rate: Decimal::new(6, 2),
            coupon_floor: Decimal::ZERO,
            target_coupon: Decimal::new(15, 2),
            notional: Money::from((1_000_000_i64, Currency::USD)),
            start_date,
            payment_dates,
            periods: None,
            seasoned_state: None,
            principal_status: None,
            index_tenor: Tenor::semi_annual(),
            forward_curve_id: CurveId::new("USD-SOFR-6M"),
            discount_curve_id: CurveId::new("USD-OIS"),
            day_count: DayCount::Act360,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        })
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for Tarn {
    fn cashflow_discount_curve(&self) -> Option<&CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        if self.principal_status == Some(PaymentDisposition::Pending) {
            return true;
        }
        match &self.seasoned_state {
            Some(TarnState::FixingPrefix { fixings }) => fixings
                .iter()
                .any(|f| f.coupon_status == Some(PaymentDisposition::Pending)),
            Some(TarnState::Snapshot {
                pending_coupons, ..
            }) => pending_coupons
                .iter()
                .any(|c| c.coupon_status == Some(PaymentDisposition::Pending)),
            None => false,
        }
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::Tarn,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> Result<()> {
        Tarn::validate(self)
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::MonteCarloHullWhite1F
    }

    fn market_dependencies(
        &self,
    ) -> Result<finstack_quant_valuations_core::instruments::MarketDependencies> {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_forward_curve(self.forward_curve_id.clone());
        Ok(deps)
    }

    fn base_value(&self, _market: &MarketContext, _as_of: Date) -> Result<Money> {
        self.validate()?;
        Err(Error::Validation(
            "TARN pricing requires Monte Carlo simulation. \
             Use price_with_metrics with a MC pricer."
                .to_string(),
        ))
    }

    fn period_cash_override(
        &self,
        _market: &MarketContext,
        start_date: Date,
        end_date: Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>> {
        crate::exotics::hw1f_note::no_coupon_cash(
            &self.id,
            &self.payment_dates,
            (start_date, end_date),
            base_currency,
        )
        .map(Some)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for Tarn {
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };

        self.validate()?;
        let periods = self.resolved_periods()?;

        // Zero target: deterministic par redemption at first contractual coupon payment with zero interest.
        if self.target_coupon.is_zero() {
            let first_due = periods[0].payment_date;
            if !PaymentDisposition::payable(self.principal_status, first_due, as_of)? {
                return CashFlowSchedule::from_flows(
                    Vec::new(),
                    None,
                    CashFlowMeta::new(CashflowRepresentation::NoResidual),
                );
            }
            let kind = if periods.len() == 1 {
                CFKind::Notional
            } else {
                CFKind::PrePayment
            };
            let row = build_principal_redemption_flow(
                first_due,
                first_due,
                signed_money(self.notional, self.position),
                self.notional,
                kind,
            )?;
            return CashFlowSchedule::from_flows(
                vec![row],
                None,
                CashFlowMeta::new(CashflowRepresentation::Contractual),
            );
        }

        let prefix = self.resolve_seasoned_prefix(&periods, market, as_of)?;
        let fully_resolved =
            prefix.triggered_period.is_some() || prefix.processed_periods == periods.len();
        if !fully_resolved {
            return Err(Error::Validation(
                "TARN complete contractual cashflow schedule is unavailable while future coupons and redemption are contingent"
                    .into(),
            ));
        }

        let redemption_idx = prefix.triggered_period.unwrap_or(periods.len() - 1);
        let redemption_due = periods[redemption_idx].payment_date;
        let principal_payable =
            PaymentDisposition::payable(self.principal_status, redemption_due, as_of)?;

        let mut flows =
            Vec::with_capacity(prefix.payable_coupons.len() + usize::from(principal_payable));
        for coupon in &prefix.payable_coupons {
            flows.push(build_floating_coupon_flow(
                &coupon.period,
                self.day_count,
                coupon.accrual_fraction,
                coupon.effective_rate,
                coupon.observed_fixing.map(decimal_to_f64_nearest),
                signed_money(coupon.amount, self.position),
            )?);
        }
        if principal_payable {
            let kind = if redemption_idx + 1 < periods.len() {
                CFKind::PrePayment
            } else {
                CFKind::Notional
            };
            flows.push(build_principal_redemption_flow(
                redemption_due,
                redemption_due,
                signed_money(self.notional, self.position),
                self.notional,
                kind,
            )?);
        }
        let repr = if flows.is_empty() {
            CashflowRepresentation::NoResidual
        } else {
            CashflowRepresentation::Contractual
        };
        CashFlowSchedule::from_flows(flows, None, CashFlowMeta::new(repr))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_tarn_validates() {
        let tarn = Tarn::example().expect("example");
        assert!(tarn.validate().is_ok());
    }

    #[test]
    fn tarn_without_payment_dates_fails() {
        use finstack_quant_core::currency::Currency;
        use time::Month;

        let tarn = Tarn {
            id: InstrumentId::new("TARN-BAD"),
            position: Position::Long,
            fixed_rate: Decimal::new(5, 2),
            coupon_floor: Decimal::ZERO,
            target_coupon: Decimal::new(10, 2),
            notional: Money::from((100_000_i64, Currency::USD)),
            start_date: Date::from_calendar_date(2026, Month::June, 30).expect("valid"),
            payment_dates: Vec::new(),
            periods: None,
            seasoned_state: None,
            principal_status: None,
            index_tenor: Tenor::semi_annual(),
            forward_curve_id: CurveId::new("USD-SOFR-6M"),
            discount_curve_id: CurveId::new("USD-OIS"),
            day_count: DayCount::Act360,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        };
        assert!(tarn.validate().is_err());
    }

    #[test]
    fn tarn_negative_target_fails() {
        let mut tarn = Tarn::example().expect("example");
        tarn.target_coupon = Decimal::new(-1, 2);
        assert!(tarn.validate().is_err());
    }

    #[test]
    fn tarn_negative_floor_fails() {
        let mut tarn = Tarn::example().expect("example");
        tarn.coupon_floor = Decimal::new(-1, 2);
        assert!(tarn.validate().is_err());
    }

    #[test]
    fn tarn_instrument_trait() {
        use finstack_quant_valuations_core::instruments::Instrument;
        let tarn = Tarn::example().expect("example");
        assert_eq!(tarn.id(), "TARN-USD-5Y");
        assert_eq!(
            tarn.key(),
            finstack_quant_valuations_core::pricer::InstrumentType::Tarn
        );
    }

    #[test]
    fn tarn_serde_roundtrip() {
        let tarn = Tarn::example().expect("example");
        let json = serde_json::to_string(&tarn).expect("serialize");
        let deser: Tarn = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(deser, tarn);
    }

    #[test]
    fn value_requires_explicit_pricer() {
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_valuations_core::instruments::Instrument;
        use time::macros::date;

        let tarn = Tarn::example().expect("example");
        let market = MarketContext::default();
        let as_of = date!(2025 - 01 - 01);
        let err = tarn
            .value(&market, as_of)
            .expect_err("value must require MC pricer");
        let msg = err.to_string();
        assert!(
            msg.contains("MC pricer"),
            "expected MC pricer in error message, got: {msg}"
        );
    }
}
