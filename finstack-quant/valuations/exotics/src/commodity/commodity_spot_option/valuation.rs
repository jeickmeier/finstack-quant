//! Pricing, Greeks, and [`Instrument`] trait implementations for [`CommoditySpotOption`].

use super::types::*;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::trees::binomial_tree::{BinomialTree, LatticeExercise};
use finstack_quant_models::types::OptionMarketParams;
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::SettlementType;
use finstack_quant_valuations_core::instruments::pricing::equity_lattice::aligned_lattice_nodes;

pub(super) struct CommoditySpotOptionInputs {
    pub(super) forward: f64,
    pub(super) spot: f64,
    pub(super) r: f64,
    pub(super) q: f64,
    pub(super) sigma: f64,
    pub(super) t: f64,
    pub(super) df: f64,
}

pub(super) fn implied_carry(spot: f64, forward: f64, r: f64, t: f64) -> Result<f64> {
    use finstack_quant_core::math::{scaled::ScaledFloat, stable_positive_log_ratio};
    if !r.is_finite() || !t.is_finite() || t <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "commodity carry requires a finite rate and positive expiry".into(),
        ));
    }
    let log_ratio = stable_positive_log_ratio(spot, forward)?;
    ScaledFloat::new(r)
        .add_scaled(ScaledFloat::new(log_ratio).div_scaled(ScaledFloat::new(t)))
        .checked_value()
}

impl Instrument for CommoditySpotOption {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.payment_status
            != Some(finstack_quant_valuations_core::instruments::PaymentDisposition::Discharged)
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CommoditySpotOption,
        crate::EXOTICS
    );

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Black76
    }

    fn validate_invariants(&self) -> Result<()> {
        self.validate()
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_forward_curve(self.forward_curve_id.clone());
        let underlying_id = self
            .spot_id
            .as_deref()
            .map(finstack_quant_core::types::PriceId::new);
        if let Some(spot_id) = self.spot_id.as_deref() {
            deps.add_market_scalar_id(spot_id);
        }
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                underlying_id,
                Some(self.strike),
            ),
        );
        Ok(deps)
    }

    #[tracing::instrument(
        name = "commodity_spot_option.base_value",
        level = "debug",
        skip(self, market),
        fields(inst_id = %self.id(), as_of = %as_of),
        err,
    )]
    fn base_value(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        let (pv, ccy) = self.base_value_raw_with_currency(market, as_of)?;
        Money::from_model_value(pv, ccy)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, finstack_quant_core::currency::Currency)> {
        self.validate()?;
        if let Some(claim) = self.resolved_claim(market, as_of)? {
            return Ok((claim.amount(), claim.currency()));
        }

        let inputs = self.collect_inputs(market, as_of)?;

        let unit_price = match self.exercise_style {
            ExerciseStyle::European => {
                if !inputs.forward.is_finite() || inputs.forward <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CommoditySpotOption '{}' Black-76 forward must be finite and positive, got {}",
                        self.id, inputs.forward
                    )));
                }
                inputs.df
                    * finstack_quant_models::closed_form::black76_price(
                        inputs.forward,
                        self.strike,
                        inputs.sigma,
                        inputs.t,
                        self.option_type,
                    )?
            }
            ExerciseStyle::American | ExerciseStyle::Bermudan => {
                let dates: Vec<_> = match self.exercise_style {
                    ExerciseStyle::Bermudan => self
                        .exercise_dates
                        .as_ref()
                        .ok_or_else(|| {
                            finstack_quant_core::Error::Validation(
                                "commodity Bermudan option requires exercise_dates".into(),
                            )
                        })?
                        .iter()
                        .copied()
                        .filter(|d| *d >= as_of)
                        .collect(),
                    _ => Vec::new(),
                };
                let lattice = aligned_lattice_nodes(
                    &self.instrument_pricing_overrides.model_config,
                    201,
                    as_of,
                    self.expiry,
                    self.day_count,
                    &dates,
                    inputs.sigma == 0.0,
                )?;
                let params = OptionMarketParams {
                    spot: inputs.spot,
                    strike: self.strike,
                    rate: inputs.r,
                    dividend_yield: inputs.q,
                    volatility: inputs.sigma,
                    time_to_expiry: inputs.t,
                    option_type: self.option_type,
                };
                let rights: Vec<_> = lattice.nodes.into_iter().collect();
                let exercise = if self.exercise_style == ExerciseStyle::American {
                    LatticeExercise::American
                } else {
                    LatticeExercise::Bermudan(&rights)
                };
                let premium = BinomialTree::new(lattice.steps, lattice.budget)?.price_at_nodes(
                    &params,
                    exercise,
                    &[],
                )?;
                finstack_quant_models::capture::update_tree(|tree| {
                    tree.quantity = Some(self.quantity * self.multiplier);
                    tree.currency = Some(self.underlying.currency.to_string());
                    tree.basis = Some("commodity_unit_premium".into());
                });
                premium
            }
        };

        Ok((
            unit_price * self.position.sign() * self.quantity * self.multiplier,
            self.underlying.currency,
        ))
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.expiry)
    }

    fn last_payment_date(&self, _market: &MarketContext, _as_of: Date) -> Result<Option<Date>> {
        let default_date = match self.settlement {
            SettlementType::Cash => self.effective_payment_date(),
            SettlementType::Physical => self
                .invoice_date
                .into_iter()
                .chain(self.delivery_date)
                .max()
                .unwrap_or(self.expiry),
        };
        Ok(Some(self.exercise.map_or(default_date, |exercise| {
            exercise.settlement_date.max(default_date)
        })))
    }

    /// The recorded spot fixes a cash payoff. A physical exercise also needs
    /// the commodity price on delivery, which the contract does not record.
    fn has_settlement_record(&self) -> bool {
        self.exercise
            .is_some_and(|exercise| !exercise.exercised || self.settlement == SettlementType::Cash)
    }

    /// Exercise or expire the option at the opening price when a roll reaches expiry.
    ///
    /// The option exercises at the held `spot_id` price, or without one at the
    /// opening forward for expiry, and settles on the recorded settlement date
    /// or at expiry. An exercise recorded after `as_of` is unknown to the
    /// opening valuation, so the roll ignores it.
    ///
    /// # Arguments
    ///
    /// * `market` - Opening market supplying the held spot or forward price.
    /// * `as_of` - Valuation date the roll starts from.
    /// * `rolled_date` - Date the prepared copy will be priced at.
    /// * `_model` - Selected pricing model. Every model settles alike.
    fn theta_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> Result<Option<Box<dyn Instrument>>> {
        if as_of >= self.expiry || self.exercise.is_some_and(|exercise| exercise.date <= as_of) {
            return Ok(None);
        }
        let mut held = self.clone();
        if rolled_date < self.expiry {
            return Ok(held.exercise.take().map(|_| {
                let held: Box<dyn Instrument> = Box::new(held);
                held
            }));
        }
        let spot = self.expiry_price(market, as_of)?;
        held.exercise = Some(CommoditySpotOptionExercise {
            date: self.expiry,
            spot,
            settlement_date: self.exercise.map_or(self.expiry, |exercise| {
                exercise.settlement_date.max(self.expiry)
            }),
            exercised: self.intrinsic_value(spot) > 0.0,
        });
        Ok(Some(Box::new(held)))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_valuations_core::instruments::OptionGreeksProvider for CommoditySpotOption {
    fn selected_model_greek(
        &self,
        kind: finstack_quant_valuations_core::instruments::OptionGreekKind,
        context: &mut finstack_quant_valuations_core::metrics::MetricContext,
    ) -> finstack_quant_core::Result<Option<f64>> {
        // Once exercise resolves the spot option, every pricing model owns the
        // same remaining delivery claim and its contractual forward exposure.
        if context.as_of >= self.expiry
            || self
                .exercise
                .is_some_and(|event| event.date <= context.as_of)
        {
            return Ok(None);
        }
        super::metrics::selected_model::selected_commodity_greek(kind, context).map(Some)
    }

    fn option_greeks(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        _request: &finstack_quant_valuations_core::instruments::OptionGreeksRequest,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::OptionGreeks>
    {
        if self.resolved_claim(market, as_of)?.is_some() {
            let delta = if let Some(exercise) = self.exercise.filter(|event| event.date <= as_of) {
                let deliv_date = self.delivery_date.unwrap_or(exercise.settlement_date);
                if exercise.exercised
                    && !self.delivery_fulfilled
                    && as_of <= deliv_date
                    && self.settlement == SettlementType::Physical
                {
                    let df = if as_of == deliv_date {
                        1.0
                    } else {
                        market
                            .get_discount(&self.discount_curve_id)?
                            .df_between_dates(as_of, deliv_date)?
                    };
                    self.physical_direction() * df * self.quantity * self.multiplier
                } else {
                    0.0
                }
            } else {
                let spot = if self.spot_id.is_some() {
                    self.required_spot(market)?
                } else {
                    self.forward_price(market, as_of)?
                };
                let opt_sign = if self.option_type == OptionType::Call {
                    1.0
                } else {
                    -1.0
                };
                let pay_date = self.effective_payment_date();
                let df = if as_of == pay_date {
                    1.0
                } else {
                    market
                        .get_discount(&self.discount_curve_id)?
                        .df_between_dates(as_of, pay_date)?
                };
                if opt_sign * (spot - self.strike) > 0.0 {
                    self.position.sign() * opt_sign * df * self.quantity * self.multiplier
                } else {
                    0.0
                }
            };
            return Ok(finstack_quant_valuations_core::instruments::OptionGreeks {
                delta: Some(delta),
                gamma: Some(0.0),
                vega: Some(0.0),
                theta: None,
                rho_bp: None,
                foreign_rho_bp: None,
                vanna: Some(0.0),
                volga: Some(0.0),
            });
        }
        if as_of > self.expiry {
            return Ok(finstack_quant_valuations_core::instruments::OptionGreeks {
                delta: Some(0.0),
                gamma: Some(0.0),
                vega: Some(0.0),
                theta: None,
                rho_bp: None,
                foreign_rho_bp: None,
                vanna: Some(0.0),
                volga: Some(0.0),
            });
        }
        if !matches!(self.exercise_style, ExerciseStyle::European) {
            return Err(finstack_quant_core::Error::Validation(
                "CommoditySpotOption analytical Greeks support European exercise only".to_string(),
            ));
        }

        let t = self
            .day_count
            .year_fraction(as_of, self.expiry, DayCountContext::default())?
            .max(0.0);
        let forward = self.forward_price(market, as_of)?;
        if t <= 0.0 {
            let sign = if self.option_type == OptionType::Call {
                1.0
            } else {
                -1.0
            };
            let delta = if sign * (forward - self.strike) > 0.0 {
                sign * self.quantity * self.multiplier
            } else {
                0.0
            };
            return Ok(finstack_quant_valuations_core::instruments::OptionGreeks {
                delta: Some(delta),
                gamma: Some(0.0),
                vega: Some(0.0),
                theta: None,
                rho_bp: None,
                foreign_rho_bp: None,
                vanna: Some(0.0),
                volga: Some(0.0),
            });
        }

        let sigma =
            finstack_quant_valuations_core::instruments::pricing::volatility::resolve_sigma_at(
                &self.instrument_pricing_overrides.market_quotes,
                market,
                self.vol_surface_id.as_str(),
                t,
                self.strike,
                self.instrument_pricing_overrides
                    .model_config
                    .vol_surface_extrapolation,
                Some((as_of, self.expiry)),
            )?;
        let df = market
            .get_discount(self.discount_curve_id.as_str())?
            .df_between_dates(as_of, self.effective_payment_date())?;
        crate::commodity::black76_greeks::black76_option_greeks(
            forward,
            self.strike,
            df,
            sigma,
            t,
            self.option_type,
            self.position.sign() * self.quantity * self.multiplier,
        )
    }
}

impl finstack_quant_cashflows::CashflowScheduleSource for CommoditySpotOption {
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};

        self.validate()?;
        let empty = || {
            CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            )
        };
        if let Some(exercise) = self.exercise.filter(|event| event.date <= as_of) {
            if !exercise.exercised {
                return empty();
            }
            if self.settlement == SettlementType::Physical {
                let inv_date = self.invoice_date.unwrap_or(exercise.settlement_date);
                let deliv_date = self.delivery_date.unwrap_or(exercise.settlement_date);
                let inv_payable = self.cash_is_payable(inv_date, as_of)?;
                if !self.delivery_fulfilled {
                    if as_of > deliv_date && !inv_payable {
                        return empty();
                    }
                    return Err(finstack_quant_core::Error::Validation(
                        "CommoditySpotOption physical exercise cannot be represented as a cash-only schedule"
                            .into(),
                    ));
                }
                if !inv_payable {
                    return empty();
                }
                let invoice = Money::from_model_value(
                    -self.physical_direction() * self.strike * self.quantity * self.multiplier,
                    self.underlying.currency,
                )?;
                return CashFlowSchedule::from_flows(
                    vec![
                        CashFlowParams::new(
                            inv_date,
                            None,
                            invoice,
                            CFKind::DerivativeSettlement,
                            0.0,
                            None,
                        )
                        .build()?,
                    ],
                    None,
                    CashFlowMeta::new(CashflowRepresentation::Contractual),
                );
            }
            let due = self.payment_date.unwrap_or(exercise.settlement_date);
            if !self.cash_is_payable(due, as_of)? {
                return empty();
            }
            let cash = Money::from_model_value(
                self.position.sign()
                    * self.intrinsic_value(exercise.spot)
                    * self.quantity
                    * self.multiplier,
                self.underlying.currency,
            )?;
            if cash.amount() == 0.0 {
                return empty();
            }
            return CashFlowSchedule::from_flows(
                vec![
                    CashFlowParams::new(due, None, cash, CFKind::DerivativeSettlement, 0.0, None)
                        .build()?,
                ],
                None,
                CashFlowMeta::new(CashflowRepresentation::Contractual),
            );
        }
        if as_of > self.expiry {
            return Err(finstack_quant_core::Error::Validation(
                "CommoditySpotOption requires recorded expiry observation after expiry".into(),
            ));
        }
        if as_of < self.expiry {
            return Err(finstack_quant_core::Error::Validation(
                "CommoditySpotOption complete contractual cashflow schedule is unavailable before expiry exercise"
                    .into(),
            ));
        }
        let pay_date = self.effective_payment_date();
        if !self.cash_is_payable(pay_date, as_of)? {
            return empty();
        }
        let spot = self.expiry_price(market, as_of)?;
        let cash = Money::from_model_value(
            self.position.sign() * self.intrinsic_value(spot) * self.quantity * self.multiplier,
            self.underlying.currency,
        )?;
        if cash.amount() == 0.0 {
            return empty();
        }
        if self.settlement == SettlementType::Physical {
            return Err(finstack_quant_core::Error::Validation(
                "CommoditySpotOption physical exercise cannot be represented as a cash-only schedule"
                    .into(),
            ));
        }
        CashFlowSchedule::from_flows(
            vec![
                CashFlowParams::new(
                    pay_date,
                    None,
                    cash,
                    CFKind::DerivativeSettlement,
                    0.0,
                    None,
                )
                .build()?,
            ],
            None,
            CashFlowMeta::new(CashflowRepresentation::Contractual),
        )
    }
}
