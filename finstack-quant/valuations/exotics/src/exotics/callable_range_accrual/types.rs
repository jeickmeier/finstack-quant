//! Callable Range Accrual instrument definition.

use crate::exotics::BermudanCallProvision;
use crate::exotics::hw1f_note::{build_principal_redemption_flow, signed_money};
use crate::exotics::range_accrual::{BoundsType, RangeAccrualTerms};
use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::dates::{Date, DayCount, DayCountContextState};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position};

/// Authoritative lifecycle outcome of elapsed issuer call dates.
///
/// Elapsed call dates are never silently ignored: once an eligible call date
/// falls on or before valuation, the contract must explicitly record either
/// non-exercise through that date or the exercised call date and settlement.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum IssuerCallState {
    /// Every eligible call date on or before `through_date` elapsed without issuer exercise.
    NotCalled {
        /// Latest date through which non-exercise of eligible call dates is certified.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        through_date: Date,
    },
    /// The issuer exercised its call right on `call_date`.
    Called {
        /// Eligible call date on which the issuer exercised.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        call_date: Date,
        /// Actual settlement date of the call redemption and accrued coupon.
        /// Defaults to `call_date` (same-node settlement) when omitted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
        settlement_date: Option<Date>,
    },
}

/// Callable Range Accrual.
///
/// Extends the existing range accrual concept with a Bermudan call provision
/// allowing the issuer to terminate early on specified call dates.
///
/// The call decision interacts with the range accrual feature: the issuer
/// will call when the expected future value of remaining range accrual
/// coupons exceeds the call price (par). Pricing requires backward
/// induction (LSMC or deterministic zero-vol rollback) combined with forward
/// range accrual coupon simulation.
///
/// # Pricing
///
/// - **LSMC**: Simulate paths with HW1F short rate model. At each call
///   date, compute continuation value via regression over `[1, x, x^2, h, x*h]`.
///   Exercise when immediate holder cash is strictly below fitted continuation.
///   Holder `position` sign is applied after issuer minimization.
#[derive(
    finstack_quant_valuations_macros::FinancialBuilder,
    Clone,
    Debug,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct CallableRangeAccrual {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Holder position direction (`long` receives coupon and principal; `short` pays).
    pub position: Position,
    /// Range accrual contract terms (no identity, attributes or overrides of their own).
    pub range_accrual: RangeAccrualTerms,
    /// Bermudan call provision.
    pub call_provision: BermudanCallProvision,
    /// Recorded outcome of elapsed issuer call decisions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_state: Option<IssuerCallState>,
    /// Recorded settlement disposition once the final or called cash is due.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<PaymentDisposition>,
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
    /// Attributes.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(CallableRangeAccrual);

impl CallableRangeAccrual {
    /// Contractual final payment date (explicit `payment_date` or last observation date).
    pub(crate) fn final_payment_date(&self) -> Result<Date> {
        self.range_accrual
            .payment_date
            .or_else(|| self.range_accrual.observation_dates.last().copied())
            .ok_or_else(|| {
                Error::Validation(format!(
                    "CallableRangeAccrual {} requires at least one observation date",
                    self.id.as_str()
                ))
            })
    }

    /// Validate recorded `call_state` against elapsed eligible call dates as of `as_of`.
    ///
    /// Returns `Ok(Some((call_date, due_date)))` if the issuer already exercised,
    /// `Ok(None)` if not called and every elapsed eligible call date is certified,
    /// or an error if an elapsed call date lacks authoritative state or a future call is recorded.
    pub(crate) fn validate_elapsed_call_state(&self, as_of: Date) -> Result<Option<(Date, Date)>> {
        match self.call_state {
            Some(IssuerCallState::Called {
                call_date,
                settlement_date,
            }) => {
                if call_date > as_of {
                    return Err(Error::Validation(format!(
                        "CallableRangeAccrual '{}' cannot record future call exercise on {call_date} at {as_of}",
                        self.id
                    )));
                }
                let due = settlement_date.unwrap_or(call_date);
                Ok(Some((call_date, due)))
            }
            Some(IssuerCallState::NotCalled { through_date }) => {
                for call_date in self.call_provision.eligible_call_dates() {
                    if call_date <= as_of && call_date > through_date {
                        return Err(Error::Validation(format!(
                            "CallableRangeAccrual '{}' has elapsed eligible call date {call_date} on or before {as_of} beyond call_state.through_date {through_date}",
                            self.id
                        )));
                    }
                }
                Ok(None)
            }
            None => {
                if let Some(elapsed) = self
                    .call_provision
                    .eligible_call_dates()
                    .into_iter()
                    .find(|&call_date| call_date <= as_of)
                {
                    return Err(Error::Validation(format!(
                        "CallableRangeAccrual '{}' has elapsed eligible call date {elapsed} on or before {as_of}; provide explicit call_state",
                        self.id
                    )));
                }
                Ok(None)
            }
        }
    }

    /// Compute the fixed holder-perspective accrued coupon and redemption cash for a called note.
    ///
    /// Keeps the full scheduled observation count as the accrual denominator per
    /// accepted `CALLABLE-RANGE-HW` Clause 1.
    pub(crate) fn fixed_call_coupon_and_redemption(
        &self,
        call_date: Date,
    ) -> Result<(Money, Money, f64, f64)> {
        let range = &self.range_accrual;
        let elapsed_at_call = range
            .observation_dates
            .iter()
            .filter(|&&d| d <= call_date)
            .count();
        let total_past = range.total_past_observations.ok_or_else(|| {
            Error::Validation(format!(
                "CallableRangeAccrual '{}' called on {call_date} requires total_past_observations ({elapsed_at_call})",
                self.id
            ))
        })?;
        if total_past != elapsed_at_call {
            return Err(Error::Validation(format!(
                "CallableRangeAccrual '{}' called on {call_date} has total_past_observations ({total_past}) != observations on or before call date ({elapsed_at_call})",
                self.id
            )));
        }
        let in_range = range.past_observations_in_range.ok_or_else(|| {
            Error::Validation(format!(
                "CallableRangeAccrual '{}' called on {call_date} requires past_observations_in_range",
                self.id
            ))
        })?;
        if in_range > total_past {
            return Err(Error::Validation(format!(
                "CallableRangeAccrual '{}' past_observations_in_range ({in_range}) exceeds total_past_observations ({total_past})",
                self.id
            )));
        }
        let total_obs = range.observation_dates.len();
        let accrual_yf = range.accrual_year_fraction()?;
        let effective_rate = range.coupon_rate * (in_range as f64 / total_obs as f64);
        let ccy = range.notional.currency();
        let coupon =
            Money::from_model_value(range.notional.amount() * effective_rate * accrual_yf, ccy)?;
        let redemption = Money::from_model_value(
            range.notional.amount() * (self.call_provision.price_pct_of_par / 100.0),
            ccy,
        )?;
        Ok((coupon, redemption, accrual_yf, effective_rate))
    }

    /// Compute the fixed holder-perspective maturity coupon, accrual fraction, and effective rate
    /// once all scheduled observations have elapsed and been recorded.
    pub(crate) fn fixed_maturity_coupon(&self) -> Result<(Money, f64, f64)> {
        let range = &self.range_accrual;
        let total_obs = range.observation_dates.len();
        let in_range = range.past_observations_in_range.ok_or_else(|| {
            Error::Validation(format!(
                "CallableRangeAccrual '{}' requires past_observations_in_range once all observations have elapsed",
                self.id
            ))
        })?;
        let accrual_yf = range.accrual_year_fraction()?;
        let effective_rate = range.coupon_rate * (in_range as f64 / total_obs as f64);
        let coupon = Money::from_model_value(
            range.notional.amount() * effective_rate * accrual_yf,
            range.notional.currency(),
        )?;
        Ok((coupon, accrual_yf, effective_rate))
    }

    /// Validate the callable range accrual parameters.
    ///
    /// Validates both the underlying range accrual spec, the call provision,
    /// and any recorded issuer call state.
    pub fn validate(&self) -> Result<()> {
        self.range_accrual.validate()?;
        self.call_provision.validate()?;
        if self.range_accrual.index_id.is_none() {
            return Err(Error::Validation(
                "CallableRangeAccrual requires explicit index_id, forward_curve_id, and index_tenor; asset-style spot/dividend inputs cannot be priced with Hull-White"
                    .to_string(),
            ));
        }
        if self.range_accrual.quanto.is_some() {
            return Err(Error::Validation(
                "CallableRangeAccrual does not support quanto adjustments; remove range_accrual.quanto"
                    .to_string(),
            ));
        }
        if self.range_accrual.div_yield_id.is_some() {
            return Err(Error::Validation(
                "CallableRangeAccrual does not support div_yield_id; remove range_accrual.div_yield_id"
                    .to_string(),
            ));
        }
        if self.range_accrual.forward_curve_id.as_ref()
            != Some(&self.range_accrual.discount_curve_id)
        {
            return Err(Error::Validation(format!(
                "CallableRangeAccrual '{}' HW1F implementation is currently single-curve; forward_curve_id must equal discount_curve_id until basis-adjusted projection is implemented",
                self.id
            )));
        }
        let final_payment_date = self.final_payment_date()?;
        let eligible_calls = self.call_provision.eligible_call_dates();
        for &call_date in &eligible_calls {
            if call_date <= self.range_accrual.start_date {
                return Err(Error::Validation(format!(
                    "CallableRangeAccrual '{}' call date {call_date} must be strictly after start_date {}",
                    self.id, self.range_accrual.start_date
                )));
            }
            if call_date > final_payment_date {
                return Err(Error::Validation(format!(
                    "CallableRangeAccrual '{}' call date {call_date} is after the final payment date {final_payment_date}; the note has already redeemed",
                    self.id
                )));
            }
        }
        if let Some(state) = self.call_state {
            match state {
                IssuerCallState::Called {
                    call_date,
                    settlement_date,
                } => {
                    if !eligible_calls.contains(&call_date) {
                        return Err(Error::Validation(format!(
                            "CallableRangeAccrual '{}' call_state.call_date ({call_date}) is not an eligible call date",
                            self.id
                        )));
                    }
                    if let Some(settle) = settlement_date
                        && settle < call_date
                    {
                        return Err(Error::Validation(format!(
                            "CallableRangeAccrual '{}' call_state.settlement_date ({settle}) precedes call_date ({call_date})",
                            self.id
                        )));
                    }
                }
                IssuerCallState::NotCalled { through_date } => {
                    if through_date < self.range_accrual.start_date {
                        return Err(Error::Validation(format!(
                            "CallableRangeAccrual '{}' call_state.through_date ({through_date}) precedes start_date ({})",
                            self.id, self.range_accrual.start_date
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    /// Create a canonical example callable range accrual for testing.
    pub fn example() -> Result<Self> {
        use finstack_quant_core::currency::Currency;
        use time::macros::date;

        let observation_dates = vec![
            time::macros::date!(2026 - 01 - 31),
            time::macros::date!(2026 - 02 - 28),
            time::macros::date!(2026 - 03 - 31),
            time::macros::date!(2026 - 04 - 30),
            time::macros::date!(2026 - 05 - 31),
            time::macros::date!(2026 - 06 - 30),
            time::macros::date!(2026 - 07 - 31),
            time::macros::date!(2026 - 08 - 31),
            time::macros::date!(2026 - 09 - 30),
            time::macros::date!(2026 - 10 - 31),
            time::macros::date!(2026 - 11 - 30),
            time::macros::date!(2026 - 12 - 31),
        ];

        let call_dates = vec![
            time::macros::date!(2026 - 06 - 30),
            time::macros::date!(2026 - 09 - 30),
            time::macros::date!(2026 - 12 - 31),
        ];

        let mut instrument_pricing_overrides =
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default();
        instrument_pricing_overrides
            .model_config
            .hw1f_training_groups = Some(10_000);

        Ok(CallableRangeAccrual {
            id: InstrumentId::new("CALLABLE-RA-SOFR-1Y"),
            position: Position::Long,
            range_accrual: RangeAccrualTerms::builder()
                .underlying_ticker("SOFR".to_string())
                .observation_dates(observation_dates)
                .lower_bound(0.04)
                .upper_bound(0.06)
                .bounds_type(BoundsType::Absolute)
                .coupon_rate(0.065)
                .notional(Money::from((1_000_000_i64, Currency::USD)))
                .day_count(DayCount::Act360)
                .start_date(date!(2025 - 12 - 31))
                .index_id(finstack_quant_core::types::IndexId::new("SOFR"))
                .forward_curve_id(CurveId::new("USD-OIS"))
                .index_tenor(finstack_quant_core::dates::Tenor::quarterly())
                .discount_curve_id(CurveId::new("USD-OIS"))
                .spot_id("SOFR-RATE".into())
                .vol_surface_id(CurveId::new("SOFR-VOL"))
                .div_yield_id_opt(None)
                .payment_date_opt(None)
                .past_observations_in_range_opt(None)
                .total_past_observations_opt(None)
                .build()?,
            call_provision: BermudanCallProvision::new(
                call_dates,
                100.0,
                Some(time::macros::date!(2026 - 01 - 31)),
            ),
            call_state: None,
            payment_status: None,
            instrument_pricing_overrides,
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        })
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CallableRangeAccrual {
    fn cashflow_discount_curve(&self) -> Option<&CurveId> {
        Some(&self.range_accrual.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.payment_status == Some(PaymentDisposition::Pending)
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CallableRangeAccrual,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> Result<()> {
        CallableRangeAccrual::validate(self)
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::MonteCarloHullWhite1F
    }

    fn market_dependencies(
        &self,
    ) -> Result<finstack_quant_valuations_core::instruments::MarketDependencies> {
        // Hull-White pricing reads the curves, and theta reads the observed rate
        // scalar for fixings it rolls across. The range-accrual volatility
        // surface is not a Hull-White input.
        let terms = &self.range_accrual;
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(terms.discount_curve_id.clone());
        if let Some(projection_curve) = &terms.forward_curve_id {
            deps.add_forward_curve(projection_curve.clone());
        }
        deps.add_market_scalar_id(terms.spot_id.as_str());
        Ok(deps)
    }

    fn base_value(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
    ) -> Result<Money> {
        self.validate()?;
        Err(Error::Validation(
            "Callable Range Accrual pricing requires LSMC or HW tree. \
             Use price_with_metrics with a MC pricer."
                .to_string(),
        ))
    }

    fn theta_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> Result<Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>> {
        let terms = self.range_accrual.rolled_for_theta(
            market,
            as_of,
            rolled_date,
            "CallableRangeAccrual",
            &self.id,
        )?;
        let paid_date = match self.call_state {
            Some(IssuerCallState::Called {
                call_date,
                settlement_date,
            }) => Some(settlement_date.unwrap_or(call_date)),
            _ => self.final_payment_date().ok(),
        };
        let include_start = self.includes_cashflows_on(as_of)?;
        let paid = paid_date.is_some_and(|due| {
            (due > as_of || (include_start && due == as_of)) && due <= rolled_date
        });
        if terms.is_none() && !paid {
            return Ok(None);
        }
        let mut observed = self.clone();
        if let Some(terms) = terms {
            observed.range_accrual = terms;
        }
        if paid {
            observed.payment_status = Some(PaymentDisposition::Discharged);
        }
        Ok(Some(Box::new(observed)))
    }

    /// Coupon and principal/call redemption the note pays across the period.
    fn period_cash_override(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        start_date: Date,
        end_date: Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>> {
        use finstack_quant_valuations_core::metrics::PeriodCash;

        if end_date <= start_date {
            return Ok(Some(PeriodCash::zero(base_currency)));
        }
        let include_start = self.includes_cashflows_on(start_date)?;

        if let Some(IssuerCallState::Called {
            call_date,
            settlement_date,
        }) = self.call_state
        {
            let due = settlement_date.unwrap_or(call_date);
            let in_window =
                (due > start_date || (include_start && due == start_date)) && due <= end_date;
            if !in_window {
                return Ok(Some(PeriodCash::zero(base_currency)));
            }
            let (coupon, redemption, _, _) = self.fixed_call_coupon_and_redemption(call_date)?;
            let coupon_cash = PeriodCash::paid_on(
                signed_money(coupon, self.position),
                true,
                market,
                due,
                base_currency,
            )?;
            let redemption_cash = PeriodCash::paid_on(
                signed_money(redemption, self.position),
                false,
                market,
                due,
                base_currency,
            )?;
            return coupon_cash.checked_add(redemption_cash).map(Some);
        }

        let due = self.final_payment_date()?;
        let in_window =
            (due > start_date || (include_start && due == start_date)) && due <= end_date;
        if !in_window {
            return Ok(Some(PeriodCash::zero(base_currency)));
        }
        let mut coupon_cash = self.range_accrual.paid_coupon(
            "CallableRangeAccrual",
            &self.id,
            market,
            (start_date, end_date),
            include_start,
            base_currency,
        )?;
        if self.position == Position::Short {
            coupon_cash.total = coupon_cash.total.checked_mul_f64(-1.0)?;
            coupon_cash.income = coupon_cash.income.checked_mul_f64(-1.0)?;
        }
        let redemption_cash = PeriodCash::paid_on(
            signed_money(self.range_accrual.notional, self.position),
            false,
            market,
            due,
            base_currency,
        )?;
        coupon_cash.checked_add(redemption_cash).map(Some)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for CallableRangeAccrual {
    fn raw_cashflow_schedule(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };

        self.validate()?;
        let final_date = self.final_payment_date()?;
        let last_obs = *self.range_accrual.observation_dates.last().ok_or_else(|| {
            Error::Validation(format!(
                "CallableRangeAccrual {} requires observation dates",
                self.id
            ))
        })?;

        if let Some((call_date, due)) = self.validate_elapsed_call_state(as_of)? {
            if !PaymentDisposition::payable(self.payment_status, due, as_of)? {
                return CashFlowSchedule::from_flows(
                    Vec::new(),
                    None,
                    CashFlowMeta::new(CashflowRepresentation::NoResidual),
                );
            }
            let (coupon, redemption, accrual_yf, effective_rate) =
                self.fixed_call_coupon_and_redemption(call_date)?;
            let mut flows = Vec::with_capacity(2);
            let accrual = CashFlowAccrual::new(
                self.range_accrual.start_date,
                last_obs,
                self.range_accrual.day_count,
                None,
                DayCountContextState::default(),
            )?;
            flows.push(
                CashFlowParams::new(
                    due,
                    None,
                    signed_money(coupon, self.position),
                    CFKind::Floating,
                    accrual_yf,
                    Some(effective_rate),
                )
                .with_accrual(accrual)
                .build()?,
            );
            let kind = if call_date == final_date {
                CFKind::Notional
            } else {
                CFKind::PrePayment
            };
            flows.push(build_principal_redemption_flow(
                due,
                call_date,
                signed_money(redemption, self.position),
                self.range_accrual.notional,
                kind,
            )?);
            return CashFlowSchedule::from_flows(
                flows,
                None,
                CashFlowMeta::new(CashflowRepresentation::Contractual),
            );
        }

        // Not called: contingent if any observation or eligible call date remains in the future.
        let has_future_obs = self
            .range_accrual
            .observation_dates
            .iter()
            .any(|&d| d > as_of);
        let has_future_call = self
            .call_provision
            .eligible_call_dates()
            .into_iter()
            .any(|d| d > as_of);
        if has_future_obs || has_future_call {
            return Err(Error::Validation(
                "CallableRangeAccrual complete contractual cashflow schedule is unavailable while coupons and call decisions are contingent"
                    .into(),
            ));
        }

        if !PaymentDisposition::payable(self.payment_status, final_date, as_of)? {
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }

        self.range_accrual.validate_historical_observations(
            "CallableRangeAccrual",
            &self.id,
            as_of,
        )?;
        let (coupon, accrual_yf, effective_rate) = self.fixed_maturity_coupon()?;
        let accrual = CashFlowAccrual::new(
            self.range_accrual.start_date,
            last_obs,
            self.range_accrual.day_count,
            None,
            DayCountContextState::default(),
        )?;
        let flows = vec![
            CashFlowParams::new(
                final_date,
                None,
                signed_money(coupon, self.position),
                CFKind::Floating,
                accrual_yf,
                Some(effective_rate),
            )
            .with_accrual(accrual)
            .build()?,
            build_principal_redemption_flow(
                final_date,
                final_date,
                signed_money(self.range_accrual.notional, self.position),
                self.range_accrual.notional,
                CFKind::Notional,
            )?,
        ];
        CashFlowSchedule::from_flows(
            flows,
            None,
            CashFlowMeta::new(CashflowRepresentation::Contractual),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_validates() {
        let cra = CallableRangeAccrual::example().expect("example");
        assert!(cra.validate().is_ok());
    }

    #[test]
    fn invalid_range_fails() {
        let mut cra = CallableRangeAccrual::example().expect("example");
        cra.range_accrual.lower_bound = 0.06;
        cra.range_accrual.upper_bound = 0.04;
        assert!(cra.validate().is_err());
    }

    #[test]
    fn invalid_call_provision_fails() {
        let mut cra = CallableRangeAccrual::example().expect("example");
        cra.call_provision.call_dates = vec![];
        assert!(cra.validate().is_err());
    }

    #[test]
    fn instrument_trait() {
        use finstack_quant_valuations_core::instruments::Instrument;
        let cra = CallableRangeAccrual::example().expect("example");
        assert_eq!(cra.id(), "CALLABLE-RA-SOFR-1Y");
        assert_eq!(
            cra.key(),
            finstack_quant_valuations_core::pricer::InstrumentType::CallableRangeAccrual
        );
    }

    #[test]
    fn serde_roundtrip() {
        let cra = CallableRangeAccrual::example().expect("example");
        let json = serde_json::to_string(&cra).expect("serialize");
        let deser: CallableRangeAccrual = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(deser.id, cra.id);
        assert_eq!(deser.position, Position::Long);
        assert!((deser.range_accrual.coupon_rate - cra.range_accrual.coupon_rate).abs() < 1e-12);
    }

    #[test]
    fn nested_range_accrual_rejects_retired_envelope_keys() {
        // `range_accrual` now carries RangeAccrualTerms only: the callable note has
        // one id, one attributes map and one override set, all at its top level.
        for (key, retired) in [
            ("id", serde_json::json!("CALLABLE-RA-SOFR-1Y-RANGE")),
            ("attributes", serde_json::json!({})),
            (
                // schema-rejection-test
                "instrument_pricing_overrides",
                serde_json::json!({"model_config": {"mc_paths": 8}}),
            ),
            (
                // schema-rejection-test
                "metric_pricing_overrides",
                serde_json::json!({"theta_period": {"count": 1, "unit": "weeks"}}),
            ),
            (
                // schema-rejection-test
                "scenario_pricing_overrides",
                serde_json::json!({"scenario_price_shock_decimal": 0.01}),
            ),
        ] {
            let mut value = serde_json::to_value(CallableRangeAccrual::example().expect("example"))
                .expect("serialize");
            value["range_accrual"][key] = retired;
            let error = serde_json::from_value::<CallableRangeAccrual>(value)
                .expect_err("retired range_accrual envelope key must be rejected");
            assert!(
                error
                    .to_string()
                    .contains(&format!("unknown field `{key}`")),
                "range_accrual.{key}: {error}"
            );
        }
    }

    #[test]
    fn value_requires_explicit_pricer() {
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_valuations_core::instruments::Instrument;
        use time::macros::date;

        let cra = CallableRangeAccrual::example().expect("example");
        let market = MarketContext::default();
        let as_of = date!(2025 - 01 - 01);
        let err = cra
            .value(&market, as_of)
            .expect_err("value must require LSMC or HW tree pricer");
        let msg = err.to_string();
        assert!(
            msg.contains("LSMC") && msg.contains("HW tree"),
            "expected LSMC/HW tree pricer in error message, got: {msg}"
        );
    }

    #[test]
    fn rejects_quanto_div_yield_and_out_of_window_call_dates() {
        let mut cra_div = CallableRangeAccrual::example().expect("example");
        cra_div.range_accrual.div_yield_id = Some(finstack_quant_core::types::PriceId::new("DIV"));
        assert!(cra_div.validate().is_err());

        let mut cra_quanto = CallableRangeAccrual::example().expect("example");
        cra_quanto.range_accrual.quanto = Some(
            finstack_quant_valuations_core::instruments::QuantoSpec::new(
                0.2,
                "FX-VOL",
                finstack_quant_core::currency::Currency::EUR,
                "EUR-OIS",
                "EURUSD",
            )
            .expect("quanto"),
        );
        assert!(cra_quanto.validate().is_err());

        let mut cra_early = CallableRangeAccrual::example().expect("example");
        cra_early.call_provision.lockout_end = None;
        cra_early.call_provision.call_dates = vec![cra_early.range_accrual.start_date];
        assert!(cra_early.validate().is_err());
    }
}
