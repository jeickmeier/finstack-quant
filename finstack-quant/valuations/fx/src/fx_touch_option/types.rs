//! FX touch option (American binary option) instrument definition.

use super::pricer;
use crate::fx_barrier_option::FxBarrierObservation;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{BarrierDirection, PayoutTiming};
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::{
    AtHitPayment, Monitoring, PaymentDisposition, Position,
};

/// Touch type: one-touch (pays if barrier is hit) or no-touch (pays if not hit).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TouchType {
    /// Pays if the spot rate touches the barrier at any time before expiry.
    OneTouch,
    /// Pays if the spot rate does NOT touch the barrier before expiry.
    NoTouch,
}

/// FX touch option (American binary option).
///
/// Touch options pay a fixed quote-currency amount if the spot rate touches
/// (one-touch) or does not touch (no-touch) a barrier level during the
/// continuous monitoring window through `expiry`:
/// - `OneTouch` with `AtHit` pays immediately upon first passage.
/// - `OneTouch` / `NoTouch` with `AtExpiry` pays on the fixed `payment_date >= expiry`.
#[derive(
    PartialEq,
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct FxTouchOption {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Holder direction (`long` receives payout, `short` owes payout).
    pub position: Position,
    /// Value-date basis of the selected ordered FX spot quote.
    pub spot_basis: crate::market_inputs::FxSpotBasis,
    /// Base currency (foreign currency).
    pub base_currency: Currency,
    /// Quote currency (domestic / PV currency).
    pub quote_currency: Currency,
    /// Barrier level (exchange rate that triggers the touch).
    pub barrier: f64,
    /// Touch type (one-touch or no-touch).
    pub touch_type: TouchType,
    /// Barrier direction (up or down).
    pub barrier_direction: BarrierDirection,
    /// Fixed nonnegative quote-currency payout amount.
    pub payout_amount: Money,
    /// Payout timing (at hit or at expiry / fixed deferred payment date).
    pub payout_timing: PayoutTiming,
    /// Option expiry date (monitoring window close).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Fixed deferred payment date (`>= expiry`). Used for `AtExpiry` / `NoTouch` payouts.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub payment_date: Date,
    /// First date on which barrier monitoring is active.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub monitoring_start_date: Option<Date>,
    /// Day count convention.
    pub day_count: DayCount,
    /// Domestic currency discount curve ID.
    pub domestic_discount_curve_id: CurveId,
    /// Foreign currency discount curve ID.
    pub foreign_discount_curve_id: CurveId,
    /// FX volatility surface ID.
    pub vol_surface_id: CurveId,
    /// Provenance-backed touch observation state (first hit or certified no-hit coverage).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub barrier_observation: Option<FxBarrierObservation>,
    /// Settlement disposition of a deferred (`AtExpiry` / `NoTouch`) payout on and after `payment_date`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<PaymentDisposition>,
    /// Dated evidence for nonzero at-hit cash earned by an observed hit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_hit_payment: Option<AtHitPayment>,
    /// Instrument-owned pricing inputs.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::is_empty"
    )]
    pub instrument_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::is_empty"
    )]
    pub metric_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides::is_empty"
    )]
    pub scenario_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides,
    /// Attributes for scenario selection and grouping.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(FxTouchOption);

impl FxTouchOption {
    /// Validate FX touch option input invariants.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::validation::validate_distinct_currencies(
            self.base_currency,
            self.quote_currency,
            "FxTouchOption",
        )?;
        finstack_quant_core::validation::validate_f64_positive(
            self.barrier,
            "FxTouchOption barrier",
        )?;
        finstack_quant_core::validation::validate_f64_finite(
            self.barrier,
            "FxTouchOption barrier",
        )?;
        finstack_quant_core::validation::validate_f64_non_negative(
            self.payout_amount.amount(),
            "FxTouchOption payout_amount",
        )?;
        if self.payout_amount.currency() != self.quote_currency {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: self.quote_currency,
                actual: self.payout_amount.currency(),
            });
        }
        if self.touch_type == TouchType::NoTouch && self.payout_timing == PayoutTiming::AtHit {
            return Err(finstack_quant_core::Error::Validation(
                "FxTouchOption no-touch payout_timing must be at_expiry".to_string(),
            ));
        }
        if self.payment_date < self.expiry {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxTouchOption payment_date ({}) must not precede expiry ({})",
                self.payment_date, self.expiry
            )));
        }
        let is_breached = self
            .barrier_observation
            .as_ref()
            .is_some_and(FxBarrierObservation::is_breached);
        AtHitPayment::validate(
            self.at_hit_payment,
            is_breached
                && self.payout_timing == PayoutTiming::AtHit
                && self.payout_amount.amount() != 0.,
            &Monitoring::Continuous,
            self.monitoring_start_date,
            self.expiry,
        )?;
        let start = self.monitoring_start_date.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "FxTouchOption requires monitoring_start_date".to_string(),
            )
        })?;
        if start > self.expiry {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxTouchOption monitoring_start_date ({start}) must not be after expiry ({})",
                self.expiry
            )));
        }
        if let Some(obs) = &self.barrier_observation {
            obs.validate_static(
                self.barrier,
                self.barrier_direction,
                &Monitoring::Continuous,
                self.monitoring_start_date,
                self.expiry,
                self.at_hit_payment,
            )?;
        }
        Ok(())
    }

    /// Create a canonical example FX touch option expiring on the
    /// project-wide stable example epoch.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use time::macros::date;
        let expiry = crate::market_inputs::FAR_EXPIRY;
        Self::builder()
            .id(InstrumentId::new("FXTOUCH-EURUSD-OT"))
            .position(Position::Long)
            .spot_basis(crate::market_inputs::FxSpotBasis::Cash)
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .barrier(1.05)
            .touch_type(TouchType::OneTouch)
            .barrier_direction(BarrierDirection::Down)
            .payout_amount(Money::from((1_000_000_i64, Currency::USD)))
            .payout_timing(PayoutTiming::AtExpiry)
            .expiry(expiry)
            .payment_date(expiry)
            .monitoring_start_date_opt(Some(date!(2024 - 01 - 01)))
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for FxTouchOption {
    fn cashflow_discount_curve(&self) -> Option<&CurveId> {
        Some(&self.domestic_discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.at_hit_payment
            .is_some_and(|payment| matches!(payment, AtHitPayment::Unpaid { .. }))
            || self.payment_status == Some(PaymentDisposition::Pending)
    }

    fn has_only_terminal_payment(&self) -> bool {
        self.at_hit_payment.is_none()
    }

    fn last_payment_date(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Option<Date>> {
        self.validate()?;
        if let Some(payment) = self.at_hit_payment {
            return payment.outstanding_date(as_of);
        }
        if self.payment_status == Some(PaymentDisposition::Discharged) && as_of >= self.payment_date
        {
            return Ok(None);
        }
        Ok(Some(self.payment_date))
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::FxTouchOption,
        crate::FX
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Black76
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.domestic_discount_curve_id.clone());
        deps.add_discount_curve(self.foreign_discount_curve_id.clone());
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                None,
                Some(self.barrier),
            ),
        );
        deps.add_fx_pair(self.base_currency, self.quote_currency);
        Ok(deps)
    }

    #[tracing::instrument(
        name = "fx_touch_option.base_value",
        level = "debug",
        skip(self, curves),
        fields(inst_id = %self.id(), as_of = %as_of),
        err,
    )]
    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        pricer::compute_pv(self, curves, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((
            pricer::compute_pv_raw(self, curves, as_of)?,
            self.quote_currency,
        ))
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.expiry)
    }

    fn valuation_details(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        Some(crate::market_inputs::fx_valuation_details(
            market,
            self.base_currency,
            self.quote_currency,
            as_of,
            false,
        ))
    }

    /// Roll the observed touch state, payment disposition, and opening volatility
    /// at their `as_of` levels.
    ///
    /// # Arguments
    /// * `market` - Market at `as_of` supplying the FX spot held over the roll.
    /// * `as_of` - Valuation date the roll starts from.
    /// * `rolled_date` - Date theta reprices at.
    /// * `model` - Selected pricing model.
    fn theta_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        rolled_date: Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        self.horizon_observed_state(
            market,
            as_of,
            rolled_date,
            model,
            finstack_quant_valuations_core::instruments::HorizonHold {
                observations: true,
                volatility: true,
            },
        )
    }

    fn horizon_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
        hold: finstack_quant_valuations_core::instruments::HorizonHold,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        if self.payment_status == Some(PaymentDisposition::Discharged) && as_of >= self.payment_date
        {
            return Ok(None);
        }
        let mut held = self.clone();
        let mut changed = false;
        let monitored = rolled_date >= self.expiry
            || self
                .monitoring_start_date
                .is_some_and(|start| start < rolled_date);
        let already_breached = self
            .barrier_observation
            .as_ref()
            .is_some_and(FxBarrierObservation::is_breached);
        if hold.observations && monitored && !already_breached {
            let spot = pricer::fx_spot(self, market, as_of)?;
            let hit = match self.barrier_direction {
                BarrierDirection::Up => spot >= self.barrier,
                BarrierDirection::Down => spot <= self.barrier,
            };
            let cover_date = rolled_date.min(self.expiry);
            held.barrier_observation = Some(if hit {
                let hit_date = self
                    .monitoring_start_date
                    .map_or(as_of, |s| s.max(as_of))
                    .min(self.expiry);
                FxBarrierObservation::breached(hit_date, spot, "held_roll", "theta")
            } else {
                FxBarrierObservation::not_breached(cover_date, "held_roll", "theta")
            });
            changed = true;
        }
        if (rolled_date > self.payment_date
            || (rolled_date == self.payment_date && self.payment_status.is_none()))
            && held.at_hit_payment.is_none()
            && held.payment_status != Some(PaymentDisposition::Discharged)
        {
            held.payment_status = Some(PaymentDisposition::Discharged);
            changed = true;
        }
        if hold.volatility
            && rolled_date < self.expiry
            && let Some(sigma) = crate::market_inputs::held_volatility(
                pricer::input_request(self, market, as_of),
                rolled_date,
            )?
        {
            held.instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(sigma);
            changed = true;
        }
        Ok(changed.then(|| {
            Box::new(held) as Box<dyn finstack_quant_valuations_core::instruments::Instrument>
        }))
    }

    fn has_settlement_record(&self) -> bool {
        self.barrier_observation.is_some()
    }

    fn period_cash_override(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        start: Date,
        end: Date,
        currency: Currency,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
    {
        if self.at_hit_payment.is_some() {
            return Ok(None);
        }
        crate::market_inputs::terminal_period_cash_override(
            self,
            curves,
            (start, end),
            currency,
            self.payment_date,
            self.payment_status,
            |s| s.payment_status = Some(PaymentDisposition::Pending),
        )
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_valuations_core::instruments::OptionGreeksProvider for FxTouchOption {
    fn option_greeks(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        request: &finstack_quant_valuations_core::instruments::OptionGreeksRequest,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::OptionGreeks>
    {
        let mut greeks = finstack_quant_valuations_core::instruments::OptionGreeks::default();
        let cash_end = if let Some(payment) = self.at_hit_payment {
            payment.outstanding_date(as_of)?.unwrap_or(as_of)
        } else {
            self.payment_date
        };
        let is_fixed_cash = self.at_hit_payment.is_some()
            || self
                .barrier_observation
                .as_ref()
                .is_some_and(FxBarrierObservation::is_breached)
            || as_of >= self.expiry;
        match request.greek {
            finstack_quant_valuations_core::instruments::OptionGreekKind::Delta => {
                greeks.delta = if is_fixed_cash {
                    Some(0.0)
                } else {
                    crate::market_inputs::option_spot_delta(
                        self,
                        crate::market_inputs::FxSpotGreekSpec {
                            day_count: self.day_count,
                            expiry: self.expiry,
                            bump_fraction: request.bumps.spot_bump_decimal,
                        },
                        as_of,
                        || {
                            crate::market_inputs::resolve_fx_matrix_spot(
                                market,
                                self.base_currency,
                                self.quote_currency,
                                as_of,
                                None,
                                None,
                            )
                        },
                        |bump_fraction| {
                            crate::market_inputs::fx_matrix_bumped_market(
                                market,
                                self.base_currency,
                                self.quote_currency,
                                as_of,
                                bump_fraction,
                            )
                        },
                    )?
                }
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Gamma => {
                greeks.gamma = if is_fixed_cash {
                    Some(0.0)
                } else {
                    crate::market_inputs::option_spot_gamma(
                        self,
                        crate::market_inputs::FxSpotGreekSpec {
                            day_count: self.day_count,
                            expiry: self.expiry,
                            bump_fraction: request.bumps.spot_bump_decimal,
                        },
                        market,
                        as_of,
                        || {
                            crate::market_inputs::resolve_fx_matrix_spot(
                                market,
                                self.base_currency,
                                self.quote_currency,
                                as_of,
                                None,
                                None,
                            )
                        },
                        |bump_fraction| {
                            crate::market_inputs::fx_matrix_bumped_market(
                                market,
                                self.base_currency,
                                self.quote_currency,
                                as_of,
                                bump_fraction,
                            )
                        },
                    )?
                }
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Vega => {
                greeks.vega = if is_fixed_cash {
                    Some(0.0)
                } else {
                    crate::market_inputs::option_vega(
                        self,
                        crate::market_inputs::FxVolGreekSpec {
                            day_count: self.day_count,
                            expiry: self.expiry,
                            overrides: &self.instrument_pricing_overrides,
                            surface_id: self.vol_surface_id.as_str(),
                        },
                        market,
                        as_of,
                        request.bumps,
                    )?
                }
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Rho => {
                greeks.rho_bp = crate::market_inputs::discount_rho_greek(
                    self,
                    self.day_count,
                    cash_end,
                    market,
                    as_of,
                    &self.domestic_discount_curve_id,
                    request.bumps.rate_bump_bp,
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::ForeignRho => {
                greeks.foreign_rho_bp = if is_fixed_cash {
                    Some(0.0)
                } else {
                    crate::market_inputs::discount_rho_greek(
                        self,
                        self.day_count,
                        self.expiry,
                        market,
                        as_of,
                        &self.foreign_discount_curve_id,
                        request.bumps.rate_bump_bp,
                    )?
                }
            }
            _ => {}
        }
        Ok(greeks)
    }
}

impl finstack_quant_cashflows::CashflowScheduleSource for FxTouchOption {
    fn raw_cashflow_schedule(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.validate()?;
        let start = self.monitoring_start_date.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "FxTouchOption requires monitoring_start_date".to_string(),
            )
        })?;
        if let Some(obs) = &self.barrier_observation {
            obs.validate_at(as_of, &Monitoring::Continuous, start, self.expiry)?;
        }
        let sign = self.position.sign();
        if let Some(payment) = self.at_hit_payment {
            let signed =
                Money::from_model_value(sign * self.payout_amount.amount(), self.quote_currency)?;
            return payment.schedule(signed, as_of);
        }
        if self.payment_status == Some(PaymentDisposition::Discharged) && as_of >= self.payment_date
        {
            return crate::market_inputs::settled_schedule();
        }
        if let Some(obs) = &self.barrier_observation {
            let hit = obs.is_breached();
            if hit || as_of >= self.expiry {
                let pays = hit == (self.touch_type == TouchType::OneTouch);
                if !pays || self.payout_amount.amount() == 0.0 {
                    return crate::market_inputs::settled_schedule();
                }
                if self.payout_timing == PayoutTiming::AtExpiry {
                    if !PaymentDisposition::payable(self.payment_status, self.payment_date, as_of)?
                    {
                        return crate::market_inputs::settled_schedule();
                    }
                    let signed = Money::from_model_value(
                        sign * self.payout_amount.amount(),
                        self.quote_currency,
                    )?;
                    return finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
                        vec![
                            finstack_quant_core::cashflow::CashFlowParams::new(
                                self.payment_date,
                                None,
                                signed,
                                finstack_quant_core::cashflow::CFKind::DerivativeSettlement,
                                0.0,
                                None,
                            )
                            .build()?,
                        ],
                        None,
                        finstack_quant_cashflows::builder::CashFlowMeta::new(
                            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                        ),
                    );
                }
            }
        }
        Err(finstack_quant_core::Error::Validation(
            "FxTouchOption cashflow schedule requires a recorded at-hit or confirmed expiry settlement"
                .into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_type_serde_accepts_only_canonical_snake_case() {
        for (variant, canonical, rejected) in [
            (TouchType::OneTouch, "one_touch", "OneTouch"),
            (TouchType::NoTouch, "no_touch", "NoTouch"),
        ] {
            assert_eq!(
                serde_json::to_string(&variant).expect("serialize touch type"),
                format!("\"{canonical}\"")
            );
            assert!(serde_json::from_str::<TouchType>(&format!("\"{rejected}\"")).is_err());
        }
    }

    fn base_touch_builder() -> crate::fx_touch_option::types::FxTouchOptionBuilder {
        use finstack_quant_core::types::{CurveId, InstrumentId};
        let expiry = time::macros::date!(2027 - 01 - 15);
        FxTouchOption::builder()
            .id(InstrumentId::new("FXTOUCH-VALID"))
            .position(Position::Long)
            .spot_basis(crate::market_inputs::FxSpotBasis::Cash)
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .barrier(1.05)
            .touch_type(TouchType::OneTouch)
            .barrier_direction(BarrierDirection::Down)
            .payout_amount(Money::from((1_000_000_i64, Currency::USD)))
            .payout_timing(PayoutTiming::AtExpiry)
            .monitoring_start_date(time::macros::date!(2024 - 01 - 01))
            .expiry(expiry)
            .payment_date(expiry)
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(finstack_quant_core::types::Attributes::new())
    }

    #[test]
    fn validation_valid_touch_option_builds_ok() {
        assert!(base_touch_builder().build().is_ok());
    }

    #[test]
    fn validation_rejects_base_currency_payout() {
        let result = base_touch_builder()
            .payout_amount(Money::from((1_000_000_i64, Currency::EUR)))
            .build();
        assert!(result.is_err());
    }

    #[test]
    fn validation_rejects_same_currencies_and_invalid_fields() {
        assert!(
            base_touch_builder()
                .base_currency(Currency::USD)
                .quote_currency(Currency::USD)
                .build()
                .is_err()
        );
        assert!(base_touch_builder().barrier(0.0).build().is_err());
        assert!(base_touch_builder().barrier(-1.0).build().is_err());
        assert!(base_touch_builder().barrier(f64::NAN).build().is_err());
        assert!(base_touch_builder().barrier(f64::INFINITY).build().is_err());
        assert!(
            base_touch_builder()
                .payout_amount(Money::from((-1_i64, Currency::USD)))
                .build()
                .is_err()
        );
        assert!(
            base_touch_builder()
                .payment_date(time::macros::date!(2027 - 01 - 14))
                .build()
                .is_err()
        );
    }

    #[test]
    fn validation_accepts_zero_payout_amount() {
        let result = base_touch_builder()
            .payout_amount(Money::from((0_i64, Currency::USD)))
            .build();
        assert!(result.is_ok());
    }

    #[test]
    fn touch_fd_greeks_do_not_corrupt_base_market_fx_spot() {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::Date;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
        };
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::money::fx::{FxMatrix, FxQuery, SimpleFxProvider};
        use finstack_quant_valuations_core::instruments::{Instrument, OptionGreeksProvider};
        use std::sync::Arc;
        use time::Month;

        let as_of = Date::from_calendar_date(2025, Month::January, 2).expect("date");
        let expiry = Date::from_calendar_date(2026, Month::January, 2).expect("date");

        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.960_789_439_152_323_2)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd curve");
        let eur = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.980_198_673_306_755_3)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur curve");
        let surface = VolSurface::builder("EURUSD-VOL")
            .expiries(&[1.0])
            .secondary_values(&[1.05])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.11])
            .build()
            .expect("vol surface");
        let provider = Arc::new(SimpleFxProvider::new());
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
            .expect("valid rate");
        let market = MarketContext::new()
            .insert(usd)
            .expect("insert market curve")
            .insert(eur)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_fx(FxMatrix::new(provider, None));

        let touch = FxTouchOption::builder()
            .id(InstrumentId::new("FXTOUCH-CORRUPT-CHECK"))
            .position(Position::Long)
            .spot_basis(crate::market_inputs::FxSpotBasis::Cash)
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .barrier(1.05)
            .touch_type(TouchType::OneTouch)
            .barrier_direction(BarrierDirection::Down)
            .payout_amount(Money::from((1_000_000_i64, Currency::USD)))
            .payout_timing(PayoutTiming::AtExpiry)
            .monitoring_start_date(as_of)
            .expiry(expiry)
            .payment_date(expiry)
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
            .expect("touch option");

        let spot_before = market
            .fx()
            .expect("fx")
            .rate(FxQuery::new(
                Currency::EUR,
                Currency::USD,
                as_of,
                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            ))
            .expect("spot")
            .rate;

        let _gamma = OptionGreeksProvider::option_greeks(
            &touch,
            &market,
            as_of,
            &finstack_quant_valuations_core::instruments::OptionGreeksRequest {
                greek: finstack_quant_valuations_core::instruments::OptionGreekKind::Gamma,
                base_pv: None,
                bumps: finstack_quant_valuations_core::instruments::GreekBumps::default(),
            },
        )
        .map(|greeks| greeks.gamma)
        .expect("gamma");

        let spot_after = market
            .fx()
            .expect("fx")
            .rate(FxQuery::new(
                Currency::EUR,
                Currency::USD,
                as_of,
                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            ))
            .expect("spot")
            .rate;
        assert!((spot_before - spot_after).abs() < 1e-15);
        assert!(touch.value(&market, as_of).expect("value").amount() > 0.0);
    }

    #[test]
    fn cashflow_schedule_retains_post_expiry_deferred_payout_and_respects_position() {
        use finstack_quant_cashflows::CashflowScheduleSource;
        use finstack_quant_core::cashflow::CFKind;
        use finstack_quant_core::market_data::context::MarketContext;

        let pay = time::macros::date!(2027 - 01 - 19);
        let hit_date = time::macros::date!(2027 - 01 - 10);
        let mut opt = base_touch_builder()
            .position(Position::Short)
            .payment_date(pay)
            .barrier_observation_opt(Some(FxBarrierObservation::breached(
                hit_date, 1.04, "WMR-4PM", "london",
            )))
            .build()
            .expect("touch");

        // Retained post-expiry before payment_date.
        let post_expiry = time::macros::date!(2027 - 01 - 17);
        let sched = opt
            .raw_cashflow_schedule(&MarketContext::new(), post_expiry)
            .expect("post-expiry deferred touch schedule");
        assert_eq!(sched.get_flows().len(), 1);
        assert_eq!(
            sched.get_flows()[0].get_kind(),
            CFKind::DerivativeSettlement
        );
        assert_eq!(sched.get_flows()[0].get_date(), pay);
        assert_eq!(
            sched.get_flows()[0].get_amount(),
            Money::from((-1_000_000_i64, Currency::USD))
        );

        // On due date without payment_status -> rejected.
        assert!(
            opt.raw_cashflow_schedule(&MarketContext::new(), pay)
                .is_err()
        );
        opt.payment_status = Some(PaymentDisposition::Pending);
        let due_sched = opt
            .raw_cashflow_schedule(&MarketContext::new(), pay)
            .expect("pending due day");
        assert_eq!(due_sched.get_flows().len(), 1);

        opt.payment_status = Some(PaymentDisposition::Discharged);
        let discharged = opt
            .raw_cashflow_schedule(&MarketContext::new(), pay)
            .expect("discharged");
        assert!(discharged.get_flows().is_empty());
    }

    #[test]
    fn dated_theta_and_period_cash_preserve_settlement_across_payment() {
        use finstack_quant_core::dates::{DayCount, Tenor};
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
        };
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
        use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
        use finstack_quant_valuations_core::metrics::MetricId;
        use std::sync::Arc;

        let as_of = time::macros::date!(2027 - 01 - 14);
        let expiry = time::macros::date!(2027 - 01 - 15);
        let pay = time::macros::date!(2027 - 01 - 17);
        let build_mkt = |d: Date| {
            let provider = SimpleFxProvider::new();
            provider
                .set_quotes(&[(Currency::EUR, Currency::USD, 1.15)])
                .expect("quote");
            let usd = DiscountCurve::from_zero_rates(
                "USD-OIS",
                d,
                &[(5.0, 0.04)],
                finstack_quant_core::math::Compounding::Continuous,
                DayCount::Act365F,
                finstack_quant_core::math::interp::InterpStyle::Linear,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            )
            .expect("usd");
            let eur = DiscountCurve::from_zero_rates(
                "EUR-OIS",
                d,
                &[(5.0, 0.02)],
                finstack_quant_core::math::Compounding::Continuous,
                DayCount::Act365F,
                finstack_quant_core::math::interp::InterpStyle::Linear,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            )
            .expect("eur");
            let vol = VolSurface::builder("EURUSD-VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[0.001, 1.0])
                .secondary_values(&[0.8, 1.05, 1.5])
                .row(&[0.10, 0.10, 0.10])
                .row(&[0.10, 0.10, 0.10])
                .build()
                .expect("vol");
            MarketContext::new()
                .insert(usd)
                .expect("usd")
                .insert(eur)
                .expect("eur")
                .insert_surface(vol)
                .insert_fx(FxMatrix::new(Arc::new(provider), None))
        };

        // NoTouch down barrier at 1.05 with spot 1.15 pays 1,000,000 USD on payment_date.
        let mut opt = base_touch_builder()
            .touch_type(TouchType::NoTouch)
            .barrier(1.05)
            .barrier_direction(BarrierDirection::Down)
            .expiry(expiry)
            .payment_date(pay)
            .monitoring_start_date(as_of)
            .build()
            .expect("no touch");
        opt.metric_pricing_overrides.theta_period = Some(Tenor::weekly());

        let mkt = build_mkt(as_of);
        let cash = finstack_quant_valuations_core::metrics::collect_period_cash(
            &opt,
            &mkt,
            as_of,
            as_of + time::Duration::days(7),
            Currency::USD,
        )
        .expect("1W period cash");
        assert!((cash.total.amount() - 1_000_000.0).abs() < 1e-4);
        let res = opt
            .price_with_metrics(
                &mkt,
                as_of,
                &[MetricId::Theta, MetricId::ThetaCarry],
                PricingOptions::default(),
            )
            .expect("1W touch theta across payment");
        assert!((res.metric(MetricId::ThetaCarry).expect("carry") - 1_000_000.0).abs() < 1e-4);

        // Deferred roll post-expiry (as_of = Jan 16 -> Jan 17 = pay).
        opt.barrier_observation = Some(FxBarrierObservation::not_breached(
            expiry, "WMR-4PM", "london",
        ));
        opt.metric_pricing_overrides.theta_period = None;
        let post_as_of = time::macros::date!(2027 - 01 - 16);
        let post_res = opt
            .price_with_metrics(
                &build_mkt(post_as_of),
                post_as_of,
                &[MetricId::Theta, MetricId::ThetaCarry],
                PricingOptions::default(),
            )
            .expect("deferred roll");
        assert!((post_res.metric(MetricId::ThetaCarry).expect("carry") - 1_000_000.0).abs() < 1e-4);

        // Due-day Pending rolls past payment_date cleanly with 1,000,000 carry and theta = 0.
        opt.payment_status = Some(PaymentDisposition::Pending);
        let due_res = opt
            .price_with_metrics(
                &build_mkt(pay),
                pay,
                &[MetricId::Theta, MetricId::ThetaCarry],
                PricingOptions::default(),
            )
            .expect("due-day pending theta");
        assert!((due_res.metric(MetricId::ThetaCarry).expect("carry") - 1_000_000.0).abs() < 1e-4);
        assert!(due_res.metric(MetricId::Theta).expect("theta").abs() < 1e-4);
    }
}
