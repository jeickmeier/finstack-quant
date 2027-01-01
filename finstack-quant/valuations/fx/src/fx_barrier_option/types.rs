//! FX barrier option instrument definition.
//!
//! Strike and barrier are plain `f64` exchange rates (quote-per-base), consistent
//! with all other FX option modules (`fx_option`, `fx_digital_option`,
//! `fx_touch_option`).

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{BarrierDirection, BarrierType, PayoutTiming};
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::{
    AtHitPayment, Monitoring, PaymentDisposition, Position, SettlementType,
};

fn default_settlement_type() -> SettlementType {
    SettlementType::Cash
}

/// Provenance-backed observation state for an FX barrier or touch monitoring window.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum FxBarrierObservation {
    /// Elapsed eligible observations through `as_of` have been checked with no touch.
    NotBreached {
        /// Information cutoff date through which elapsed observations are certified.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        as_of: Date,
        /// Authorized benchmark or market feed identifier (e.g. `"WMR-4PM"`, `"EBS"`).
        benchmark: String,
        /// Event phase or cut label (e.g. `"london_4pm"`, `"ny_10am"`, `"continuous"`).
        cut: String,
    },
    /// First eligible barrier hit has been latched with its qualifying fixing.
    Breached {
        /// First eligible date on which the barrier was touched (`S >= H` or `S <= H`).
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        hit_date: Date,
        /// Observed quote-per-base FX fixing that satisfied the barrier condition.
        fixing: f64,
        /// Authorized benchmark or market feed identifier.
        benchmark: String,
        /// Event phase or cut label.
        cut: String,
    },
}

impl FxBarrierObservation {
    /// Construct a certified no-breach observation through `as_of`.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Information cutoff date through which elapsed observations are checked.
    /// * `benchmark` - Non-blank benchmark or market feed identifier.
    /// * `cut` - Non-blank event phase or observation cut label.
    pub fn not_breached(as_of: Date, benchmark: impl Into<String>, cut: impl Into<String>) -> Self {
        Self::NotBreached {
            as_of,
            benchmark: benchmark.into(),
            cut: cut.into(),
        }
    }

    /// Construct a latched first-hit observation with its qualifying fixing.
    ///
    /// # Arguments
    ///
    /// * `hit_date` - First eligible date on which the barrier condition was met.
    /// * `fixing` - Observed quote-per-base FX level that touched or crossed the barrier.
    /// * `benchmark` - Non-blank benchmark or market feed identifier.
    /// * `cut` - Non-blank event phase or observation cut label.
    pub fn breached(
        hit_date: Date,
        fixing: f64,
        benchmark: impl Into<String>,
        cut: impl Into<String>,
    ) -> Self {
        Self::Breached {
            hit_date,
            fixing,
            benchmark: benchmark.into(),
            cut: cut.into(),
        }
    }

    /// Return `true` if this observation records a qualifying barrier touch.
    #[inline]
    pub fn is_breached(&self) -> bool {
        matches!(self, Self::Breached { .. })
    }

    /// Validate static provenance, barrier inequality, monitoring eligibility, and
    /// consistency with any `at_hit_payment` hit date.
    pub(crate) fn validate_static(
        &self,
        barrier: f64,
        direction: BarrierDirection,
        monitoring: &Monitoring,
        start: Option<Date>,
        expiry: Date,
        at_hit_payment: Option<AtHitPayment>,
    ) -> finstack_quant_core::Result<()> {
        match self {
            Self::NotBreached { benchmark, cut, .. } => {
                finstack_quant_core::validation::validate_non_blank(
                    benchmark,
                    "FxBarrierObservation benchmark",
                )?;
                finstack_quant_core::validation::validate_non_blank(
                    cut,
                    "FxBarrierObservation cut",
                )?;
            }
            Self::Breached {
                hit_date,
                fixing,
                benchmark,
                cut,
            } => {
                finstack_quant_core::validation::validate_non_blank(
                    benchmark,
                    "FxBarrierObservation benchmark",
                )?;
                finstack_quant_core::validation::validate_non_blank(
                    cut,
                    "FxBarrierObservation cut",
                )?;
                finstack_quant_core::validation::validate_f64_positive(
                    *fixing,
                    "FxBarrierObservation fixing",
                )?;
                let touched = match direction {
                    BarrierDirection::Up => *fixing >= barrier,
                    BarrierDirection::Down => *fixing <= barrier,
                };
                if !touched {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "FxBarrierObservation fixing ({fixing}) does not breach {direction:?} barrier ({barrier})"
                    )));
                }
                let eligible = match monitoring {
                    Monitoring::Continuous => start.is_none_or(|s| *hit_date >= s),
                    Monitoring::Discrete { observation_dates } => {
                        observation_dates.contains(hit_date)
                    }
                };
                if !eligible || *hit_date > expiry {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "FxBarrierObservation hit_date ({hit_date}) is outside the eligible monitoring schedule"
                    )));
                }
                if let Some(payment) = at_hit_payment {
                    let payment_hit = match payment {
                        AtHitPayment::Unpaid { hit_date, .. }
                        | AtHitPayment::Discharged { hit_date, .. } => hit_date,
                    };
                    if payment_hit != *hit_date {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "at_hit_payment hit_date ({payment_hit}) does not match barrier_observation hit_date ({hit_date})"
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    /// Validate observation coverage and chronology at valuation date `as_of`.
    pub(crate) fn validate_at(
        &self,
        as_of: Date,
        monitoring: &Monitoring,
        start: Date,
        expiry: Date,
    ) -> finstack_quant_core::Result<()> {
        match self {
            Self::Breached { hit_date, .. } => {
                if *hit_date > as_of {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "FX barrier hit_date ({hit_date}) cannot be after valuation date ({as_of})"
                    )));
                }
                if match monitoring {
                    Monitoring::Continuous => start > as_of,
                    Monitoring::Discrete { observation_dates } => {
                        !observation_dates.iter().any(|d| *d <= as_of)
                    }
                } {
                    return Err(finstack_quant_core::Error::Validation(
                        "FX barrier hit before monitoring start".into(),
                    ));
                }
            }
            Self::NotBreached {
                as_of: obs_as_of, ..
            } => match monitoring {
                Monitoring::Continuous => {
                    if as_of >= expiry {
                        if *obs_as_of < expiry {
                            return Err(finstack_quant_core::Error::Validation(format!(
                                "FX barrier not_breached coverage ({obs_as_of}) must reach expiry ({expiry})"
                            )));
                        }
                    } else if as_of > start {
                        let min_covered = as_of - time::Duration::days(1);
                        if *obs_as_of < min_covered {
                            return Err(finstack_quant_core::Error::Validation(format!(
                                "FX barrier not_breached coverage ({obs_as_of}) does not cover elapsed monitoring through {min_covered}"
                            )));
                        }
                    }
                }
                Monitoring::Discrete { observation_dates } => {
                    let required = if as_of >= expiry {
                        observation_dates.last().copied()
                    } else {
                        observation_dates.iter().copied().rfind(|&d| d < as_of)
                    };
                    if let Some(req) = required
                        && *obs_as_of < req
                    {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "FX barrier not_breached coverage ({obs_as_of}) does not reach elapsed discrete observation {req}"
                        )));
                    }
                }
            },
        }
        Ok(())
    }
}

/// FX barrier option instrument.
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
pub struct FxBarrierOption {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Holder direction (`long` receives option/rebate, `short` owes option/rebate).
    pub position: Position,
    /// Value-date basis of the selected ordered FX spot quote.
    pub spot_basis: crate::market_inputs::FxSpotBasis,
    /// Strike exchange rate (quote per base, dimensionless).
    pub strike: f64,
    /// Barrier level (exchange rate that triggers knock-in/out, dimensionless).
    pub barrier: f64,
    /// Total contractual trade rebate, paid in the quote (settlement)
    /// currency and independent of notional. Knock-outs pay on a hit according
    /// to `rebate_timing`; knock-ins pay on `payment_date` only if no hit occurred.
    pub rebate: Option<Money>,
    /// Payment timing of the rebate. Required exactly when `rebate` is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rebate_timing: Option<PayoutTiming>,
    /// Option type (call or put on foreign currency).
    pub option_type: OptionType,
    /// Barrier type (up/down, in/out).
    pub barrier_type: BarrierType,
    /// Settlement method for an active exercised option (`cash` or `physical`).
    #[builder(default = default_settlement_type())]
    #[serde(default = "default_settlement_type")]
    pub settlement_type: SettlementType,
    /// Option expiry observation date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Contractual delivery / deferred-rebate payment date (`>= expiry`).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub payment_date: Date,
    /// First date on which barrier monitoring is active.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub monitoring_start_date: Option<Date>,
    /// Provenance-backed barrier observation state (breach or certified no-breach coverage).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub barrier_observation: Option<FxBarrierObservation>,
    /// Authorized quote-per-base expiry fixing establishing an active option's earned claim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_fixing: Option<f64>,
    /// Settlement disposition for deferred rebate or earned option delivery at `payment_date`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<PaymentDisposition>,
    /// Dated evidence for nonzero at-hit cash earned by an observed hit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_hit_payment: Option<AtHitPayment>,
    /// Notional amount in base (foreign) currency.
    pub notional: Money,
    /// Base currency (foreign currency).
    pub base_currency: Currency,
    /// Quote currency (domestic / PV currency).
    pub quote_currency: Currency,
    /// Day count convention.
    pub day_count: finstack_quant_core::dates::DayCount,
    /// Contractual barrier-monitoring convention.
    pub monitoring: Monitoring,
    /// Domestic discount curve ID.
    pub domestic_discount_curve_id: CurveId,
    /// Foreign discount curve ID.
    pub foreign_discount_curve_id: CurveId,
    /// Optional FX spot scalar identifier.
    ///
    /// If omitted, pricing reads `FxMatrix(base_currency, quote_currency)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx_spot_id: Option<PriceId>,
    /// FX volatility surface ID.
    pub vol_surface_id: CurveId,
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

finstack_quant_valuations_core::validate_on_deserialize!(FxBarrierOption);

impl FxBarrierOption {
    /// Validate FX barrier option static invariants.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::validation::validate_distinct_currencies(
            self.base_currency,
            self.quote_currency,
            "FxBarrierOption",
        )?;
        finstack_quant_core::validation::validate_f64_positive(
            self.strike,
            "FxBarrierOption strike",
        )?;
        finstack_quant_core::validation::validate_f64_positive(
            self.barrier,
            "FxBarrierOption barrier",
        )?;
        if self.notional.amount() <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "FxBarrierOption notional must be positive".to_string(),
            ));
        }
        if self.notional.currency() != self.base_currency {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: self.base_currency,
                actual: self.notional.currency(),
            });
        }
        if self.payment_date < self.expiry {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxBarrierOption payment_date ({}) must not precede expiry ({})",
                self.payment_date, self.expiry
            )));
        }
        if let Some(fixing) = self.observed_fixing {
            finstack_quant_core::validation::validate_f64_positive(
                fixing,
                "FxBarrierOption observed_fixing",
            )?;
        }
        if let Some(rebate) = self.rebate {
            if rebate.currency() != self.quote_currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: self.quote_currency,
                    actual: rebate.currency(),
                });
            }
            finstack_quant_core::validation::validate_f64_non_negative(
                rebate.amount(),
                "FxBarrierOption rebate",
            )?;
        }
        finstack_quant_models::closed_form::validate_rebate_timing(
            "FxBarrierOption",
            self.barrier_type,
            self.rebate.is_some(),
            self.rebate_timing,
        )?;
        let is_breached = self
            .barrier_observation
            .as_ref()
            .is_some_and(FxBarrierObservation::is_breached);
        AtHitPayment::validate(
            self.at_hit_payment,
            is_breached
                && self.rebate_timing == Some(PayoutTiming::AtHit)
                && self.rebate.is_some_and(|m| m.amount() != 0.),
            &self.monitoring,
            self.monitoring_start_date,
            self.expiry,
        )?;
        let start = self.monitoring_start_date.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "FxBarrierOption requires monitoring_start_date".to_string(),
            )
        })?;
        if start > self.expiry {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxBarrierOption monitoring_start_date ({start}) must not be after expiry ({})",
                self.expiry
            )));
        }
        if let Monitoring::Discrete { observation_dates } = &self.monitoring {
            if observation_dates.is_empty() {
                return Err(finstack_quant_core::Error::Validation(
                    "FxBarrierOption discrete monitoring requires observation_dates".to_string(),
                ));
            }
            if observation_dates.first().copied() != Some(start) {
                return Err(finstack_quant_core::Error::Validation(
                    "FxBarrierOption monitoring_start_date must equal the first discrete observation date"
                        .to_string(),
                ));
            }
            if observation_dates.iter().any(|date| *date > self.expiry) {
                return Err(finstack_quant_core::Error::Validation(
                    "FxBarrierOption observation_dates must not be after expiry".to_string(),
                ));
            }
            if observation_dates
                .windows(2)
                .any(|dates| dates[0] >= dates[1])
            {
                return Err(finstack_quant_core::Error::Validation(
                    "FxBarrierOption observation_dates must be strictly increasing".to_string(),
                ));
            }
        }
        if let Some(obs) = &self.barrier_observation {
            obs.validate_static(
                self.barrier,
                self.barrier_type.direction(),
                &self.monitoring,
                self.monitoring_start_date,
                self.expiry,
                self.at_hit_payment,
            )?;
        }
        Ok(())
    }

    /// Create a canonical example FX barrier option (EUR/USD long up-and-out call).
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::dates::DayCount;
        let expiry = time::macros::date!(2024 - 12 - 20);
        FxBarrierOption::builder()
            .id(InstrumentId::new("FXBAR-EURUSD-UO-CALL"))
            .position(Position::Long)
            .spot_basis(crate::market_inputs::FxSpotBasis::Cash)
            .strike(1.10)
            .barrier(1.20)
            .option_type(OptionType::Call)
            .barrier_type(BarrierType::UpAndOut)
            .settlement_type(SettlementType::Cash)
            .expiry(expiry)
            .payment_date(expiry)
            .monitoring_start_date_opt(Some(time::macros::date!(2024 - 01 - 01)))
            .barrier_observation_opt(None)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .monitoring(Monitoring::Continuous)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .fx_spot_id_opt(Some("EURUSD-SPOT".into()))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
    }
}

impl finstack_quant_valuations_core::instruments::OptionGreeksProvider for FxBarrierOption {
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
        let spot_end = match self.settlement_type {
            SettlementType::Physical => cash_end,
            SettlementType::Cash => self.expiry,
        };
        match request.greek {
            finstack_quant_valuations_core::instruments::OptionGreekKind::Delta => {
                greeks.delta = crate::market_inputs::option_spot_delta(
                    self,
                    self.spot_greek_spec(spot_end, request.bumps.spot_bump_decimal),
                    as_of,
                    || crate::fx_barrier_option::pricer::resolve_fx_spot(self, market, as_of),
                    |bump_fraction| self.spot_bumped_market(market, as_of, bump_fraction),
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Gamma => {
                greeks.gamma = crate::market_inputs::option_spot_gamma(
                    self,
                    self.spot_greek_spec(self.expiry, request.bumps.spot_bump_decimal),
                    market,
                    as_of,
                    || crate::fx_barrier_option::pricer::resolve_fx_spot(self, market, as_of),
                    |bump_fraction| self.spot_bumped_market(market, as_of, bump_fraction),
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Vega => {
                greeks.vega = crate::market_inputs::option_vega(
                    self,
                    self.vol_greek_spec(),
                    market,
                    as_of,
                    request.bumps,
                )?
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
                greeks.foreign_rho_bp = crate::market_inputs::discount_rho_greek(
                    self,
                    self.day_count,
                    spot_end,
                    market,
                    as_of,
                    &self.foreign_discount_curve_id,
                    request.bumps.rate_bump_bp,
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Vanna => {
                greeks.vanna = crate::market_inputs::option_vanna(
                    self,
                    self.vol_greek_spec(),
                    market,
                    as_of,
                    request.bumps,
                    || crate::fx_barrier_option::pricer::resolve_fx_spot(self, market, as_of),
                    |inst, mkt, spot| {
                        crate::market_inputs::spot_delta(
                            inst,
                            as_of,
                            spot,
                            request.bumps.spot_bump_decimal,
                            |bump_fraction| inst.spot_bumped_market(mkt, as_of, bump_fraction),
                        )
                    },
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Volga => {
                greeks.volga = crate::market_inputs::option_volga(
                    self,
                    self.vol_greek_spec(),
                    market,
                    as_of,
                    request.require_base_pv()?,
                    request.bumps,
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Theta => {
                return Err(crate::market_inputs::theta_not_an_option_greek(
                    "FxBarrierOption",
                    self.id.as_str(),
                ));
            }
        }
        Ok(greeks)
    }
}

impl FxBarrierOption {
    fn spot_greek_spec(
        &self,
        end: Date,
        bump_fraction: f64,
    ) -> crate::market_inputs::FxSpotGreekSpec {
        crate::market_inputs::FxSpotGreekSpec {
            day_count: self.day_count,
            expiry: end,
            bump_fraction,
        }
    }

    fn vol_greek_spec(&self) -> crate::market_inputs::FxVolGreekSpec<'_> {
        crate::market_inputs::FxVolGreekSpec {
            day_count: self.day_count,
            expiry: self.expiry,
            overrides: &self.instrument_pricing_overrides,
            surface_id: self.vol_surface_id.as_str(),
        }
    }

    fn spot_bumped_market(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        bump_fraction: f64,
    ) -> finstack_quant_core::Result<finstack_quant_core::market_data::context::MarketContext> {
        match self.fx_spot_id.as_ref() {
            Some(spot_id) => finstack_quant_valuations_core::metrics::bump_scalar_price(
                market,
                spot_id,
                bump_fraction,
            ),
            None => crate::market_inputs::fx_matrix_bumped_market(
                market,
                self.base_currency,
                self.quote_currency,
                as_of,
                bump_fraction,
            ),
        }
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for FxBarrierOption {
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

    fn cashflow_export_terms(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<
        finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms,
    > {
        use finstack_quant_cashflows::CashflowProvider;
        use finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms;

        let schedule = self.cashflow_schedule(market, as_of)?;
        let mut terms = CashflowExportTerms::from_schedule(schedule);
        terms
            .currency_discount_curves
            .insert(self.quote_currency, self.domestic_discount_curve_id.clone());
        terms
            .currency_discount_curves
            .insert(self.base_currency, self.foreign_discount_curve_id.clone());
        terms.discount_curve_id = Some(self.domestic_discount_curve_id.clone());
        terms.reporting_currency = Some(self.quote_currency);
        if terms.schedule.get_flows().iter().any(|flow| {
            flow.get_amount().currency() == self.base_currency && flow.get_date() >= as_of
        }) {
            let cash_fx = super::pricer::cash_fx_rate(self, market, as_of)?;
            terms.reporting_fx_rates.insert(self.base_currency, cash_fx);
        }
        Ok(terms)
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::FxBarrierOption,
        crate::FX
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        match self.monitoring {
            Monitoring::Continuous => {
                finstack_quant_valuations_core::pricer::ModelKey::FxBarrierBSContinuous
            }
            Monitoring::Discrete { .. } => {
                finstack_quant_valuations_core::pricer::ModelKey::MonteCarloGBM
            }
        }
    }

    fn paired_mc_spot_greek(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
        bump_fraction: f64,
        unit: finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffUnit,
    ) -> finstack_quant_core::Result<
        Option<finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffEstimate>,
    > {
        if model != finstack_quant_valuations_core::pricer::ModelKey::MonteCarloGBM {
            return Ok(None);
        }
        crate::fx_barrier_option::pricer::FxBarrierOptionMcPricer::new().paired_spot_greek(
            self,
            market,
            as_of,
            bump_fraction,
            unit,
        )
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.domestic_discount_curve_id.clone());
        deps.add_discount_curve(self.foreign_discount_curve_id.clone());
        match self.fx_spot_id.as_ref() {
            Some(spot_id) => deps.add_market_scalar_id(spot_id.as_str()),
            None => deps.add_fx_pair(self.base_currency, self.quote_currency),
        };
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                self.fx_spot_id.clone(),
                Some(self.strike),
            ),
        );
        Ok(deps)
    }

    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        use crate::fx_barrier_option::pricer::{FxBarrierOptionAnalyticalPricer, compute_pv};
        use finstack_quant_valuations_core::pricer::Pricer;

        if matches!(self.monitoring, Monitoring::Discrete { .. }) {
            return compute_pv(self, market, as_of);
        }

        let pricer = FxBarrierOptionAnalyticalPricer;
        let result = pricer
            .price_dyn(self, market, as_of)
            .map_err(finstack_quant_core::Error::from)?;
        Ok(result.value)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        use crate::fx_barrier_option::pricer::{
            FxBarrierOptionAnalyticalPricer, FxBarrierOptionMcPricer,
        };
        use finstack_quant_valuations_core::pricer::Pricer;

        if matches!(self.monitoring, Monitoring::Discrete { .. }) {
            return FxBarrierOptionMcPricer::new()
                .price_raw_with_currency_dyn(self, market, as_of)
                .map_err(finstack_quant_core::Error::from);
        }

        FxBarrierOptionAnalyticalPricer
            .price_raw_with_currency_dyn(self, market, as_of)
            .map_err(finstack_quant_core::Error::from)
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.expiry)
    }

    fn valuation_details(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        Some(crate::market_inputs::fx_valuation_details(
            market,
            self.base_currency,
            self.quote_currency,
            as_of,
            self.fx_spot_id.is_some(),
        ))
    }

    /// Roll the observed barrier state, fixing, payment disposition, and opening
    /// volatility at their `as_of` levels.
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
        let monitored = match &self.monitoring {
            Monitoring::Continuous => self.monitoring_start_date.is_some_and(|start| {
                start < rolled_date || (rolled_date >= self.expiry && start == self.expiry)
            }),
            Monitoring::Discrete { observation_dates } => observation_dates.iter().any(|&d| {
                d >= as_of && (d < rolled_date || (rolled_date >= self.expiry && d == self.expiry))
            }),
        };
        let already_breached = self
            .barrier_observation
            .as_ref()
            .is_some_and(FxBarrierObservation::is_breached);
        if hold.observations && monitored && !already_breached {
            let spot = super::pricer::resolve_fx_spot(self, market, as_of)?;
            let hit = if self.barrier_type.is_up() {
                spot >= self.barrier
            } else {
                spot <= self.barrier
            };
            let cover_date = rolled_date.min(self.expiry);
            held.barrier_observation = Some(if hit {
                let hit_date = match &self.monitoring {
                    Monitoring::Continuous => self
                        .monitoring_start_date
                        .map_or(as_of, |s| s.max(as_of))
                        .min(self.expiry),
                    Monitoring::Discrete { observation_dates } => observation_dates
                        .iter()
                        .copied()
                        .find(|&d| d >= as_of && d <= cover_date)
                        .unwrap_or(cover_date),
                };
                FxBarrierObservation::breached(hit_date, spot, "held_roll", "theta")
            } else {
                FxBarrierObservation::not_breached(cover_date, "held_roll", "theta")
            });
            changed = true;
        }
        if hold.observations
            && as_of < self.expiry
            && rolled_date >= self.expiry
            && held.observed_fixing.is_none()
        {
            held.observed_fixing = Some(super::pricer::resolve_fx_spot(self, market, as_of)?);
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
                super::pricer::input_request(self, market, as_of),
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
        self.barrier_observation
            .as_ref()
            .is_some_and(|obs| obs.is_breached() == self.barrier_type.is_knock_out())
            || self.observed_fixing.is_some()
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

impl finstack_quant_cashflows::CashflowScheduleSource for FxBarrierOption {
    fn raw_cashflow_schedule(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.validate()?;
        let start = self.monitoring_start_date.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "FxBarrierOption requires monitoring_start_date".to_string(),
            )
        })?;
        if let Some(obs) = &self.barrier_observation {
            obs.validate_at(as_of, &self.monitoring, start, self.expiry)?;
        }
        let sign = self.position.sign();
        if let Some((payment, cash)) = self.at_hit_payment.zip(self.rebate) {
            let signed = Money::from_model_value(sign * cash.amount(), self.quote_currency)?;
            return payment.schedule(signed, as_of);
        }
        if self.payment_status == Some(PaymentDisposition::Discharged) && as_of >= self.payment_date
        {
            return crate::market_inputs::settled_schedule();
        }
        let is_breached = self
            .barrier_observation
            .as_ref()
            .map(FxBarrierObservation::is_breached);
        // Known deferred rebate from confirmed knockout or inactive knock-in
        // (including when discrete monitoring closed early with no hit).
        let known_knockout = is_breached == Some(true) && self.barrier_type.is_knock_out();
        let inactive_knockin = (as_of >= self.expiry || self.monitoring.closed_before(as_of))
            && is_breached == Some(false)
            && self.barrier_type.is_knock_in();
        if known_knockout || inactive_knockin {
            let Some(rebate) = self.rebate else {
                return crate::market_inputs::settled_schedule();
            };
            if rebate.amount() == 0.0 {
                return crate::market_inputs::settled_schedule();
            }
            if self.rebate_timing == Some(PayoutTiming::AtExpiry) {
                if !PaymentDisposition::payable(self.payment_status, self.payment_date, as_of)? {
                    return crate::market_inputs::settled_schedule();
                }
                let signed = Money::from_model_value(sign * rebate.amount(), self.quote_currency)?;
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
        // Earned delivery / intrinsic cash on an active option at or after expiry.
        if as_of >= self.expiry {
            let barrier_hit = is_breached.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "Expired FX barrier option requires barrier_observation to export cashflows"
                        .into(),
                )
            })?;
            if barrier_hit == self.barrier_type.is_knock_in() {
                let fixing = super::pricer::resolve_expiry_fixing(self, market, as_of)?;
                let intrinsic = self.option_type.intrinsic(fixing, self.strike);
                if intrinsic == 0.0 {
                    return crate::market_inputs::settled_schedule();
                }
                if !PaymentDisposition::payable(self.payment_status, self.payment_date, as_of)? {
                    return crate::market_inputs::settled_schedule();
                }
                return match self.settlement_type {
                    SettlementType::Cash => {
                        let signed = Money::from_model_value(
                            sign * intrinsic * self.notional.amount(),
                            self.quote_currency,
                        )?;
                        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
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
                        )
                    }
                    SettlementType::Physical => {
                        let call_sign = match self.option_type {
                            OptionType::Call => 1.0,
                            OptionType::Put => -1.0,
                        };
                        let base_amount = sign * call_sign * self.notional.amount();
                        let base_flow = Money::from_model_value(base_amount, self.base_currency)?;
                        let quote_flow = Money::from_model_value(
                            -base_amount * self.strike,
                            self.quote_currency,
                        )?;
                        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
                            [base_flow, quote_flow]
                                .into_iter()
                                .map(|cash| {
                                    finstack_quant_core::cashflow::CashFlowParams::new(
                                        self.payment_date,
                                        None,
                                        cash,
                                        finstack_quant_core::cashflow::CFKind::Notional,
                                        0.0,
                                        None,
                                    )
                                    .with_principal(cash.checked_neg(), self.payment_date)
                                    .build()
                                })
                                .collect::<finstack_quant_core::Result<Vec<_>>>()?,
                            None,
                            finstack_quant_cashflows::builder::CashFlowMeta::new(
                                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                            ),
                        )
                    }
                };
            }
        }
        Err(finstack_quant_core::Error::Validation(
            "FxBarrierOption cashflow schedule requires a recorded at-hit, confirmed deferred rebate, or earned expiry settlement"
                .into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_valuations_core::instruments::Instrument;

    #[test]
    fn test_fx_barrier_option_curve_dependencies_includes_both_curves() {
        let option = FxBarrierOption::example().expect("example");
        let deps = option
            .market_dependencies()
            .expect("market_dependencies")
            .curves;

        assert_eq!(deps.discount_curves.len(), 2);
        assert!(deps.discount_curves.iter().any(|c| c.as_str() == "USD-OIS"));
        assert!(deps.discount_curves.iter().any(|c| c.as_str() == "EUR-OIS"));
    }

    #[test]
    fn test_fx_barrier_option_example_has_correct_values() {
        let option = FxBarrierOption::example().expect("example");
        assert!((option.strike - 1.10).abs() < 1e-12);
        assert!((option.barrier - 1.20).abs() < 1e-12);
        assert_eq!(option.notional.currency(), option.base_currency);
        assert_eq!(option.position, Position::Long);
    }

    #[test]
    fn test_fx_barrier_option_creation_with_f64_strike_barrier() {
        use finstack_quant_core::dates::DayCount;
        use time::Month;

        let expiry = Date::from_calendar_date(2025, Month::June, 15).expect("valid date");
        let option = FxBarrierOption::builder()
            .id(InstrumentId::new("TEST-FXBAR"))
            .position(Position::Long)
            .spot_basis(crate::market_inputs::FxSpotBasis::Cash)
            .strike(1.10)
            .barrier(1.20)
            .option_type(OptionType::Call)
            .barrier_type(BarrierType::UpAndOut)
            .monitoring_start_date(
                Date::from_calendar_date(2024, Month::January, 1).expect("valid date"),
            )
            .expiry(expiry)
            .payment_date(expiry)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .monitoring(Monitoring::Continuous)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .fx_spot_id_opt(Some("EURUSD-SPOT".into()))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
            .expect("should build");

        assert!((option.strike - 1.10).abs() < 1e-12);
        assert!((option.barrier - 1.20).abs() < 1e-12);
        assert_eq!(option.notional.currency(), Currency::EUR);
    }

    #[test]
    fn test_fx_barrier_option_serde_requires_explicit_monitoring() {
        let mut value =
            serde_json::to_value(FxBarrierOption::example().expect("example")).expect("serialize");
        let obj = value
            .as_object_mut()
            .expect("FxBarrierOption should serialize to an object");
        obj.remove("monitoring");
        assert!(serde_json::from_value::<FxBarrierOption>(value).is_err());
    }

    #[test]
    fn discrete_monitoring_requires_strict_contractual_dates() {
        let mut option = FxBarrierOption::example().expect("example");
        let start = option.monitoring_start_date.expect("example start");
        option.monitoring = Monitoring::Discrete {
            observation_dates: vec![start, start],
        };
        let error = option
            .validate()
            .expect_err("duplicate observation dates must fail");
        assert!(error.to_string().contains("strictly increasing"));
    }

    #[test]
    fn test_fx_barrier_option_serde_allows_missing_fx_spot_id() {
        let mut value =
            serde_json::to_value(FxBarrierOption::example().expect("example")).expect("serialize");
        let obj = value
            .as_object_mut()
            .expect("FxBarrierOption should serialize to an object");
        obj.remove("fx_spot_id");
        let option: FxBarrierOption = serde_json::from_value(value).expect("deserialize");
        assert!(option.fx_spot_id.is_none());
    }

    #[test]
    fn rebate_and_timing_are_validated_together() {
        let base = FxBarrierOption::example().expect("example");
        let rebate = Money::from((10_000_i64, Currency::USD));

        let mut missing_timing = base.clone();
        missing_timing.rebate = Some(rebate);
        missing_timing.rebate_timing = None;
        assert!(missing_timing.validate().is_err());

        let mut timing_without_rebate = base.clone();
        timing_without_rebate.rebate = None;
        timing_without_rebate.rebate_timing = Some(PayoutTiming::AtExpiry);
        assert!(timing_without_rebate.validate().is_err());

        let mut knock_in_at_hit = base.clone();
        knock_in_at_hit.barrier_type = BarrierType::UpAndIn;
        knock_in_at_hit.rebate = Some(rebate);
        knock_in_at_hit.rebate_timing = Some(PayoutTiming::AtHit);
        assert!(knock_in_at_hit.validate().is_err());

        let mut knock_in_at_expiry = knock_in_at_hit;
        knock_in_at_expiry.rebate_timing = Some(PayoutTiming::AtExpiry);
        knock_in_at_expiry
            .validate()
            .expect("knock-in at-expiry rebate");

        let mut knock_out_at_hit = base;
        knock_out_at_hit.rebate = Some(rebate);
        knock_out_at_hit.rebate_timing = Some(PayoutTiming::AtHit);
        knock_out_at_hit
            .validate()
            .expect("knock-out at-hit rebate");
    }

    #[test]
    fn json_rebate_without_timing_is_rejected() {
        let mut value =
            serde_json::to_value(FxBarrierOption::example().expect("example")).expect("serialize");
        let obj = value.as_object_mut().expect("object");
        obj.insert(
            "rebate".to_string(),
            serde_json::json!({"amount": "10000", "currency": "USD"}),
        );
        obj.remove("rebate_timing");
        let err = serde_json::from_value::<FxBarrierOption>(value.clone())
            .expect_err("a rebate requires explicit timing");
        assert!(err.to_string().contains("rebate_timing"));

        value["rebate_timing"] = serde_json::json!("AtHit");
        assert!(serde_json::from_value::<FxBarrierOption>(value).is_err());
    }

    #[test]
    fn builder_rejects_same_base_and_quote_currency() {
        use finstack_quant_core::dates::DayCount;
        use time::Month;

        let expiry = Date::from_calendar_date(2025, Month::June, 15).expect("valid date");
        let result = FxBarrierOption::builder()
            .id(InstrumentId::new("FXBAR-USDUSD"))
            .position(Position::Long)
            .spot_basis(crate::market_inputs::FxSpotBasis::Cash)
            .strike(1.0)
            .barrier(1.1)
            .option_type(OptionType::Call)
            .barrier_type(BarrierType::UpAndOut)
            .expiry(expiry)
            .payment_date(expiry)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .base_currency(Currency::USD)
            .quote_currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .monitoring(Monitoring::Continuous)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("USDUSD-VOL"))
            .attributes(Attributes::new())
            .build();

        assert!(result.is_err());
    }

    #[test]
    fn barrier_observation_provenance_validates_fixing_and_eligibility() {
        let mut opt = FxBarrierOption::example().expect("example");
        let start = opt.monitoring_start_date.expect("start");
        // Up barrier at 1.20 rejects a breached fixing below 1.20.
        opt.barrier_observation = Some(FxBarrierObservation::breached(
            start, 1.19, "WMR-4PM", "london",
        ));
        assert!(opt.validate().is_err());

        // Blank benchmark or cut rejected.
        opt.barrier_observation = Some(FxBarrierObservation::breached(start, 1.20, "  ", "london"));
        assert!(opt.validate().is_err());

        // Equality (1.20 >= 1.20) is a valid up-barrier hit.
        opt.barrier_observation = Some(FxBarrierObservation::breached(
            start, 1.20, "WMR-4PM", "london",
        ));
        assert!(opt.validate().is_ok());

        // Discrete monitoring rejects a hit on a non-observation date.
        let obs1 = start;
        let obs2 = start + time::Duration::days(10);
        opt.monitoring = Monitoring::Discrete {
            observation_dates: vec![obs1, obs2],
        };
        opt.barrier_observation = Some(FxBarrierObservation::breached(
            start + time::Duration::days(5),
            1.25,
            "WMR-4PM",
            "london",
        ));
        assert!(opt.validate().is_err());
    }

    #[test]
    fn cashflow_schedule_covers_early_closed_discrete_ki_and_earned_expiry_claims() {
        use finstack_quant_cashflows::CashflowScheduleSource;
        use finstack_quant_core::cashflow::CFKind;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::scalars::MarketScalar;

        let market = MarketContext::new()
            .insert_price("EURUSD-SPOT", MarketScalar::unitless(1.25).expect("spot"));
        let mut opt = FxBarrierOption::example().expect("example");
        let start = opt.monitoring_start_date.expect("start");
        let pay = opt.expiry + time::Duration::days(2);
        opt.payment_date = pay;
        opt.barrier_type = BarrierType::UpAndOut;
        opt.rebate = Some(Money::from((5_000_i64, Currency::USD)));
        opt.rebate_timing = Some(PayoutTiming::AtExpiry);
        opt.barrier_observation = None;
        let live_date = opt.expiry - time::Duration::days(30);
        assert!(opt.raw_cashflow_schedule(&market, live_date).is_err());

        // Confirmed knockout with deferred AtExpiry rebate emits DerivativeSettlement on payment_date.
        opt.barrier_observation = Some(FxBarrierObservation::breached(
            live_date, 1.25, "WMR-4PM", "london",
        ));
        let sched = opt
            .raw_cashflow_schedule(&market, live_date)
            .expect("deferred rebate schedule");
        assert_eq!(sched.get_flows().len(), 1);
        assert_eq!(
            sched.get_flows()[0].get_kind(),
            CFKind::DerivativeSettlement
        );
        assert_eq!(sched.get_flows()[0].get_date(), pay);
        assert_eq!(
            sched.get_flows()[0].get_amount(),
            Money::from((5_000_i64, Currency::USD))
        );

        // Early-closed discrete knock-in before expiry with no hit emits deferred rebate
        // (matching barrier_state's closed_before(as_of) check).
        let last_obs = opt.expiry - time::Duration::days(10);
        opt.barrier_type = BarrierType::UpAndIn;
        opt.monitoring = Monitoring::Discrete {
            observation_dates: vec![start, last_obs],
        };
        opt.barrier_observation = Some(FxBarrierObservation::not_breached(
            last_obs, "WMR-4PM", "london",
        ));
        let pre_expiry_after_close = opt.expiry - time::Duration::days(5);
        let early_ki_sched = opt
            .raw_cashflow_schedule(&market, pre_expiry_after_close)
            .expect("early-closed discrete KI rebate schedule");
        assert_eq!(early_ki_sched.get_flows().len(), 1);
        assert_eq!(
            early_ki_sched.get_flows()[0].get_amount(),
            Money::from((5_000_i64, Currency::USD))
        );

        // Knocked-in cash option at/after expiry exports earned intrinsic cash on payment_date.
        opt.barrier_observation = Some(FxBarrierObservation::breached(
            last_obs, 1.22, "WMR-4PM", "london",
        ));
        opt.observed_fixing = Some(1.25);
        let post_expiry = opt.expiry + time::Duration::days(1);
        let earned = opt
            .raw_cashflow_schedule(&market, post_expiry)
            .expect("earned KI cash schedule");
        assert_eq!(earned.get_flows().len(), 1);
        assert_eq!(
            earned.get_flows()[0].get_kind(),
            CFKind::DerivativeSettlement
        );
        assert_eq!(earned.get_flows()[0].get_date(), pay);
        // (1.25 - 1.10) * 1_000_000 = 150_000 USD.
        assert!((earned.get_flows()[0].get_amount().amount() - 150_000.0).abs() < 1e-8);

        // Knocked-in physical option exports two native Notional flows.
        opt.settlement_type = SettlementType::Physical;
        let phys = opt
            .raw_cashflow_schedule(&market, post_expiry)
            .expect("earned KI physical delivery");
        assert_eq!(phys.get_flows().len(), 2);
        assert_eq!(phys.get_flows()[0].get_kind(), CFKind::Notional);
        assert_eq!(
            phys.get_flows()[0].get_amount(),
            Money::from((1_000_000_i64, Currency::EUR))
        );
        assert_eq!(
            phys.get_flows()[1].get_amount(),
            Money::from((-1_100_000_i64, Currency::USD))
        );

        // Discharged after payment_date gives NoResidual.
        opt.payment_status = Some(PaymentDisposition::Discharged);
        let settled = opt
            .raw_cashflow_schedule(&market, pay + time::Duration::days(1))
            .expect("discharged");
        assert!(settled.get_flows().is_empty());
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
                .secondary_values(&[0.8, 1.10, 1.5])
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

        let mut opt = FxBarrierOption::example().expect("example");
        opt.barrier_type = BarrierType::UpAndOut;
        opt.strike = 1.10;
        opt.barrier = 1.30;
        opt.expiry = expiry;
        opt.payment_date = pay;
        opt.monitoring_start_date = Some(as_of);
        opt.notional = Money::from((1_000_000_i64, Currency::EUR));
        opt.fx_spot_id = None;
        opt.metric_pricing_overrides.theta_period = Some(Tenor::weekly());

        // Multi-day 1W theta crossing both expiry and payment collects full 50,000 USD carry.
        let mkt = build_mkt(as_of);
        let cash = finstack_quant_valuations_core::metrics::collect_period_cash(
            &opt,
            &mkt,
            as_of,
            as_of + time::Duration::days(7),
            Currency::USD,
        )
        .expect("1W period cash");
        assert!((cash.total.amount() - 50_000.0).abs() < 1e-6);
        let res = opt
            .price_with_metrics(
                &mkt,
                as_of,
                &[MetricId::Theta, MetricId::ThetaCarry],
                PricingOptions::default(),
            )
            .expect("1W theta across expiry and payment");
        let carry = res.metric(MetricId::ThetaCarry).expect("carry");
        assert!((carry - 50_000.0).abs() < 1e-6, "carry={carry}");

        // Deferred-payment roll starting post-expiry (as_of = Jan 16 -> Jan 17 = pay).
        opt.barrier_observation = Some(FxBarrierObservation::not_breached(
            expiry, "WMR-4PM", "london",
        ));
        opt.observed_fixing = Some(1.15);
        opt.metric_pricing_overrides.theta_period = None;
        let post_as_of = time::macros::date!(2027 - 01 - 16);
        let post_res = opt
            .price_with_metrics(
                &build_mkt(post_as_of),
                post_as_of,
                &[MetricId::Theta, MetricId::ThetaCarry],
                PricingOptions::default(),
            )
            .expect("deferred roll to payment date");
        assert!((post_res.metric(MetricId::ThetaCarry).expect("carry") - 50_000.0).abs() < 1e-6);

        // Due-day Pending rolls past payment_date cleanly with 50,000 carry and theta = 0.
        opt.payment_status = Some(PaymentDisposition::Pending);
        let due_res = opt
            .price_with_metrics(
                &build_mkt(pay),
                pay,
                &[MetricId::Theta, MetricId::ThetaCarry],
                PricingOptions::default(),
            )
            .expect("due-day pending theta");
        assert!((due_res.metric(MetricId::ThetaCarry).expect("carry") - 50_000.0).abs() < 1e-6);
        assert!(due_res.metric(MetricId::Theta).expect("theta").abs() < 1e-6);
    }
}
