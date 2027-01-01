//! Commodity spread option instrument definition.
//!
//! A spread option pays max(S1 - S2 - K, 0) for calls, where S1 and S2 are
//! two commodity prices (e.g., crack spread between crude oil and gasoline,
//! or spark spread between gas and electricity).
//!
//! # Pricing
//!
//! Uses Kirk's approximation (1995), which reduces the two-asset spread to a
//! single-asset Black-76 problem with adjusted volatility incorporating the
//! correlation between the two underlying commodities.
//!
//! # References
//!
//! - Kirk, E. (1995). "Correlation in the Energy Markets." Managing Energy
//!   Price Risk, Risk Publications. `docs/REFERENCES.md#kirk-1995`

use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::{Instrument, PaymentDisposition, Position};

/// Authorized expiry fixing pair for a commodity spread option, in each leg's
/// native price units before applying `leg1_conversion` / `leg2_conversion`.
#[derive(
    PartialEq, Clone, Copy, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct CommoditySpreadObservedFixing {
    /// Authorized fixing date (must equal contract `expiry`).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Realized leg 1 price in leg 1 native price units (finite).
    pub leg1_price: f64,
    /// Realized leg 2 price in leg 2 native price units (finite).
    pub leg2_price: f64,
}

/// Commodity spread option: option on the price difference between two commodities.
///
/// Pays max(S1 - S2 - K, 0) for calls, max(K - (S1 - S2), 0) for puts.
///
/// # Kirk's Approximation
///
/// The spread option is priced using Kirk's approximation, which maps the
/// two-asset problem into a single-asset Black-76 framework:
///
/// 1. Native forwards `F1_native, F2_native` from respective price curves, with
///    ATM Black-lognormal volatilities `sigma1, sigma2` sampled before price-unit
///    conversion and variance-bridged onto the fixing clock.
/// 2. Normalized forwards `F1 = F1_native * leg1_conversion`, `F2 = F2_native * leg2_conversion`
/// 3. Adjusted strike: `K_adj = F2 + K` (strictly positive)
/// 4. Weight: `w = F2 / K_adj`
/// 5. Cancellation-free Kirk volatility:
///    `sigma_kirk = hypot(sigma1 - rho * w * sigma2, w * sigma2 * sqrt((1 - rho)(1 + rho)))`
/// 6. Direct Black-76 call or put on `(F1, K_adj, sigma_kirk, T)`, discounted to `payment_date`
///
/// # Correlation
///
/// The `correlation` parameter captures the co-movement between the two
/// commodity prices. Higher correlation reduces the effective spread volatility
/// and hence the option price. The correlation must be in [-1, 1].
///
/// # Example
///
/// ```
/// use finstack_quant_valuations_exotics::commodity::commodity_spread_option::CommoditySpreadOption;
/// use finstack_quant_models::types::OptionType;
/// use finstack_quant_core::types::{CurveId, InstrumentId};
/// use time::macros::date;
///
/// let spread_opt = CommoditySpreadOption::builder()
///     .id(InstrumentId::new("WTI-RBOB-CRACK-SPREAD"))
///     .currency(finstack_quant_core::currency::Currency::USD)
///     .option_type(OptionType::Call)
///     .expiry(date!(2025-06-15))
///     .strike(10.0)           // $10/bbl crack spread strike
///     .quantity(1000.0)
///     .leg1_forward_curve_id(CurveId::new("RBOB-FORWARD"))
///     .leg2_forward_curve_id(CurveId::new("WTI-FORWARD"))
///     .leg1_vol_surface_id(CurveId::new("RBOB-VOL"))
///     .leg2_vol_surface_id(CurveId::new("WTI-VOL"))
///     .discount_curve_id(CurveId::new("USD-OIS"))
///     .correlation(0.85)
///     .day_count(finstack_quant_core::dates::DayCount::Act365F)
///     .position(finstack_quant_valuations_core::instruments::Position::Long)
///     .build()
///     .expect("Valid spread option");
/// ```
#[derive(
    PartialEq,
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[schemars(deny_unknown_fields)]
#[serde(remote = "Self")]
pub struct CommoditySpreadOption {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Settlement currency.
    pub currency: Currency,
    /// Option type (call or put on the spread S1 - S2).
    pub option_type: OptionType,
    /// Holder position direction (long or short); required on wire.
    pub position: Position,
    /// Option expiry/fixing date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Optional explicit cash payment date (on or after `expiry`).
    ///
    /// Defaults to `expiry` when omitted. Retained fixed claims remain valued
    /// and exportable through `payment_date` until discharged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub payment_date: Option<Date>,
    /// Optional authorized expiry fixing pair locking the cash claim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_fixing: Option<CommoditySpreadObservedFixing>,
    /// Recorded disposition of the fixed cash settlement claim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<PaymentDisposition>,
    /// Spread strike price K in the common spread price unit.
    pub strike: f64,
    /// Notional quantity (number of common spread units).
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    pub quantity: f64,
    /// Positive unit-conversion and leg-ratio multiplier converting leg 1's
    /// native price quote into common spread price units (defaults to `1.0`).
    #[serde(
        default = "default_unit_conversion",
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    #[builder(default = 1.0)]
    pub leg1_conversion: f64,
    /// Positive unit-conversion and leg-ratio multiplier converting leg 2's
    /// native price quote into common spread price units (defaults to `1.0`).
    #[serde(
        default = "default_unit_conversion",
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    #[builder(default = 1.0)]
    pub leg2_conversion: f64,
    /// Forward/price curve ID for leg 1 (the "long" commodity).
    pub leg1_forward_curve_id: CurveId,
    /// Forward/price curve ID for leg 2 (the "short" commodity).
    pub leg2_forward_curve_id: CurveId,
    /// Volatility surface ID for leg 1.
    pub leg1_vol_surface_id: CurveId,
    /// Volatility surface ID for leg 2.
    pub leg2_vol_surface_id: CurveId,
    /// Discount curve ID for present value.
    pub discount_curve_id: CurveId,
    /// Correlation between the two commodity prices, in [-1, 1].
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_correlation",
        deserialize_with = "finstack_quant_core::wire::deserialize_correlation"
    )]
    #[schemars(with = "finstack_quant_core::wire::CorrelationWire")]
    pub correlation: f64,
    /// Day count convention for time to expiry.
    pub day_count: DayCount,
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
    /// Attributes for scenario selection and tagging.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
    /// Rejects unknown JSON fields (restores `deny_unknown_fields` despite the
    /// `#[serde(flatten)]` on `underlying`).
    #[serde(flatten)]
    #[schemars(skip)]
    #[builder(default)]
    pub(crate) unknown_fields: finstack_quant_core::serde_guard::UnknownFieldGuard,
}

finstack_quant_valuations_core::validate_on_deserialize!(
    CommoditySpreadOption,
    CommoditySpreadOption::validate
);

fn default_unit_conversion() -> f64 {
    1.0
}

impl CommoditySpreadOption {
    /// Create a representative WTI-RBOB crack spread call option example.
    ///
    /// $5 strike, 10,000 bbl quantity, 0.85 correlation, European-style.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Self::builder()
            .id(InstrumentId::new("WTI-RBOB-CRACK-SPREAD"))
            .currency(Currency::USD)
            .option_type(OptionType::Call)
            .position(Position::Long)
            .expiry(time::macros::date!(2025 - 09 - 15))
            .strike(5.0)
            .quantity(10_000.0)
            .leg1_forward_curve_id(CurveId::new("RBOB-FORWARD"))
            .leg2_forward_curve_id(CurveId::new("WTI-FORWARD"))
            .leg1_vol_surface_id(CurveId::new("RBOB-VOL"))
            .leg2_vol_surface_id(CurveId::new("WTI-VOL"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .correlation(0.85)
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
    }

    /// Effective cash payment date (`payment_date` if set, otherwise `expiry`).
    pub fn effective_payment_date(&self) -> Date {
        self.payment_date.unwrap_or(self.expiry)
    }

    pub(crate) fn cash_is_payable(&self, as_of: Date) -> Result<bool> {
        let due = self.effective_payment_date();
        if self.payment_status.is_some() {
            PaymentDisposition::payable(self.payment_status, due, as_of)
        } else {
            Ok(as_of <= due)
        }
    }

    pub(crate) fn active_fixing(
        &self,
        known: Date,
        as_of: Date,
    ) -> Option<CommoditySpreadObservedFixing> {
        self.observed_fixing
            .filter(|fix| as_of >= fix.date || known >= fix.date)
    }

    pub(crate) fn spread_intrinsic(&self, leg1_native: f64, leg2_native: f64) -> f64 {
        let spread = leg1_native * self.leg1_conversion - leg2_native * self.leg2_conversion;
        match self.option_type {
            OptionType::Call => (spread - self.strike).max(0.0),
            OptionType::Put => (self.strike - spread).max(0.0),
        }
    }

    /// Time to expiry in year fractions.
    pub(crate) fn time_to_expiry(&self, as_of: Date) -> Result<f64> {
        self.day_count
            .year_fraction(as_of, self.expiry, DayCountContext::default())
            .map(|t| t.max(0.0))
    }

    /// Forward price at expiry read from the leg price curve `curve_id` in native units.
    pub(crate) fn leg_forward(&self, market: &MarketContext, curve_id: &CurveId) -> Result<f64> {
        market
            .get_price_curve(curve_id.as_str())?
            .price_on_date(self.expiry)
    }

    /// Validate correlation, strike, quantity, conversions, and settlement state.
    pub(crate) fn validate(&self) -> Result<()> {
        if !self.correlation.is_finite() || !(-1.0..=1.0).contains(&self.correlation) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySpreadOption correlation must be a finite value in [-1, 1], got {}",
                self.correlation
            )));
        }
        if !self.strike.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySpreadOption strike must be finite, got {}",
                self.strike
            )));
        }
        if !self.quantity.is_finite() || self.quantity <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySpreadOption quantity must be finite and positive, got {}",
                self.quantity
            )));
        }
        if !self.leg1_conversion.is_finite() || self.leg1_conversion <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySpreadOption leg1_conversion must be finite and positive, got {}",
                self.leg1_conversion
            )));
        }
        if !self.leg2_conversion.is_finite() || self.leg2_conversion <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySpreadOption leg2_conversion must be finite and positive, got {}",
                self.leg2_conversion
            )));
        }
        if let Some(pay_date) = self.payment_date
            && pay_date < self.expiry
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySpreadOption '{}' payment_date {pay_date} cannot precede expiry {}",
                self.id, self.expiry
            )));
        }
        if let Some(fix) = &self.observed_fixing {
            if fix.date != self.expiry {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySpreadOption '{}' observed_fixing date {} must equal expiry {}",
                    self.id, fix.date, self.expiry
                )));
            }
            if !fix.leg1_price.is_finite() || !fix.leg2_price.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySpreadOption '{}' observed_fixing prices must be finite",
                    self.id
                )));
            }
        }
        Ok(())
    }
}

impl Instrument for CommoditySpreadOption {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.payment_status != Some(PaymentDisposition::Discharged)
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CommoditySpreadOption,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Kirk
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_forward_curve(self.leg1_forward_curve_id.clone());
        deps.add_forward_curve(self.leg2_forward_curve_id.clone());
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.leg1_vol_surface_id.clone(),
                None,
                None,
            ),
        );
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.leg2_vol_surface_id.clone(),
                None,
                None,
            ),
        );
        Ok(deps)
    }

    #[tracing::instrument(
        name = "commodity_spread_option.base_value",
        level = "debug",
        skip(self, market),
        fields(inst_id = %self.id(), as_of = %as_of),
        err,
    )]
    fn base_value(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        crate::commodity::commodity_spread_option::pricer::compute_pv(self, market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((
            crate::commodity::commodity_spread_option::pricer::compute_pv_raw(self, market, as_of)?,
            self.currency,
        ))
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.expiry)
    }

    fn last_payment_date(&self, _market: &MarketContext, _as_of: Date) -> Result<Option<Date>> {
        Ok(Some(self.effective_payment_date()))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for CommoditySpreadOption {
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
        let known = market.get_information_date(as_of);
        if let Some(fix) = self.active_fixing(known, as_of) {
            if !self.cash_is_payable(as_of)? {
                return empty();
            }
            let signed_cash = self.position.sign()
                * self.spread_intrinsic(fix.leg1_price, fix.leg2_price)
                * self.quantity;
            if signed_cash == 0.0 {
                return empty();
            }
            return CashFlowSchedule::from_flows(
                vec![
                    CashFlowParams::new(
                        self.effective_payment_date(),
                        None,
                        Money::from_model_value(signed_cash, self.currency)?,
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
        if as_of > self.expiry {
            let due = self.effective_payment_date();
            if self.payment_status == Some(PaymentDisposition::Pending)
                || (self.payment_date.is_some() && due >= as_of)
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySpreadOption '{}' requires observed_fixing after expiry while payment remains open",
                    self.id
                )));
            }
            return empty();
        }
        Err(finstack_quant_core::Error::Validation(
            "CommoditySpreadOption complete contractual cashflow schedule is unavailable before expiry fixing"
                .into(),
        ))
    }
}
