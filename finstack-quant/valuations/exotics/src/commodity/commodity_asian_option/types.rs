//! Commodity Asian option instrument definition.
//!
//! Asian options on commodity forward prices, the dominant option type in
//! commodity markets. The average is typically computed over commodity
//! forward/futures prices for specific delivery periods.
//!
//! # Key Differences from Equity Asian Options
//!
//! - Uses **forward prices** from a price curve for each fixing date, not spot
//! - No dividend yield parameter (cost of carry is embedded in the forward curve)
//! - Seasoned options combine realized fixings with projected forwards
//!
//! # References
//!
//! - Kemna, A. G. Z., & Vorst, A. C. F. (1990). "A Pricing Method for Options
//!   Based on Average Asset Values." `docs/REFERENCES.md#kemna-vorst-1990`
//! - Turnbull, S. M., & Wakeman, L. M. (1991). "A Quick Algorithm for Pricing
//!   European Average Options." `docs/REFERENCES.md#turnbull-wakeman-1991`

use crate::commodity::CommodityUnderlyingParams;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::pricing::observations::hold_observations;
use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position};

/// Commodity Asian option: option on the arithmetic or geometric average of
/// commodity prices.
///
/// This is the dominant option type in commodity markets. The average is
/// typically computed over commodity forward/futures prices for specific
/// delivery periods.
///
/// # Pricing model
///
/// Uses distinct model keys matching `averaging_method`:
/// `AsianTurnbullWakeman` for arithmetic (two-moment lognormal fit to the
/// projected contribution, with the realized contribution kept fixed) and
/// `AsianGeometricBS` for geometric (exact discrete Kemna–Vorst law). Both
/// assume a single Brownian factor with constant annual volatility and a
/// separate dated forward for each pending fixing.
///
/// The contractual average gives every scheduled date equal weight. Realized
/// arithmetic observations may be signed or zero. Geometric observations
/// and projected forward levels must be positive.
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[schemars(deny_unknown_fields)]
#[serde(remote = "Self")]
pub struct CommodityAsianOption {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Commodity underlying parameters (type, ticker, unit, currency).
    #[serde(flatten)]
    pub underlying: CommodityUnderlyingParams,
    /// Strike price per unit.
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    pub strike: f64,
    /// Option type (call or put).
    pub option_type: OptionType,
    /// Holder position direction (long or short); required on wire.
    pub position: Position,
    /// Averaging method (arithmetic or geometric).
    pub averaging_method: AveragingMethod,
    /// Dates on which the commodity price is observed for averaging.
    ///
    /// **Note**: These dates should be pre-adjusted for business day conventions.
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    pub fixing_dates: Vec<Date>,
    /// Observed (fixing date, price per unit) pairs, including the valuation
    /// date when scheduled. Arithmetic prices may be signed or zero.
    /// Geometric prices must be strictly positive.
    #[builder(default)]
    #[serde(default)]
    #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, f64)>")]
    pub past_fixings: Vec<(Date, f64)>,
    /// Contract quantity in commodity units.
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    pub quantity: f64,
    /// Option expiry/determination date for the payoff.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Optional explicit cash payment date (on or after `expiry`).
    ///
    /// Defaults to `expiry` when omitted. Retained fixed cash claims remain
    /// valued and exportable through `payment_date` until discharged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub payment_date: Option<Date>,
    /// Recorded disposition of the fixed cash settlement claim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<PaymentDisposition>,
    /// Forward/futures price curve ID.
    pub forward_curve_id: CurveId,
    /// Discount curve ID for present value calculations.
    pub discount_curve_id: CurveId,
    /// Volatility surface ID for implied vol.
    pub vol_surface_id: CurveId,
    /// Day count convention.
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
    /// Attributes for scenario selection and grouping.
    #[builder(default)]
    #[serde(default)]
    /// Attributes for scenario selection and tagging
    pub attributes: Attributes,
    /// Rejects unknown JSON fields (restores `deny_unknown_fields` despite the
    /// `#[serde(flatten)]` on `underlying`).
    #[serde(flatten)]
    #[schemars(skip)]
    #[builder(default)]
    pub(crate) unknown_fields: finstack_quant_core::serde_guard::UnknownFieldGuard,
}

finstack_quant_valuations_core::validate_on_deserialize!(
    CommodityAsianOption,
    CommodityAsianOption::validate_structure
);

impl CommodityAsianOption {
    pub(crate) fn validate_structure(&self) -> finstack_quant_core::Result<()> {
        self.underlying.validate("CommodityAsianOption")?;
        if let Some(pay_date) = self.payment_date
            && pay_date < self.expiry
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommodityAsianOption '{}' payment_date {pay_date} cannot precede expiry {}",
                self.id, self.expiry
            )));
        }
        crate::exotics::asian_option::pricer::schedule::validate_asian_fixing_schedule(
            &crate::exotics::asian_option::pricer::schedule::AsianScheduleSpec {
                label: "CommodityAsianOption",
                instrument_id: self.id.as_str(),
                strike: self.strike,
                quantity: self.quantity,
                expiry: self.expiry,
                fixing_dates: &self.fixing_dates,
                past_fixings: &self.past_fixings,
                averaging_method: self.averaging_method,
                require_positive_all: false,
            },
        )
    }

    /// Effective cash payment date (`payment_date` if set, otherwise `expiry`).
    pub fn effective_payment_date(&self) -> Date {
        self.payment_date.unwrap_or(self.expiry)
    }

    pub(crate) fn cash_is_payable(&self, as_of: Date) -> finstack_quant_core::Result<bool> {
        let pay_date = self.effective_payment_date();
        if self.payment_status.is_some() {
            PaymentDisposition::payable(self.payment_status, pay_date, as_of)
        } else {
            Ok(as_of <= pay_date)
        }
    }

    /// Create a canonical example commodity Asian option for testing.
    ///
    /// Returns a WTI arithmetic average call option with monthly fixings.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use time::macros::date;
        let fixing_dates = vec![
            date!(2025 - 01 - 31),
            date!(2025 - 02 - 28),
            date!(2025 - 03 - 31),
            date!(2025 - 04 - 30),
            date!(2025 - 05 - 31),
            date!(2025 - 06 - 30),
        ];
        Self::builder()
            .id(InstrumentId::new("WTI-ASIAN-6M"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .strike(75.0)
            .option_type(OptionType::Call)
            .position(Position::Long)
            .averaging_method(AveragingMethod::Arithmetic)
            .fixing_dates(fixing_dates)
            .quantity(1000.0)
            .expiry(date!(2025 - 07 - 02))
            .forward_curve_id(CurveId::new("CL-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("CL-VOL"))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
    }

    /// Validate the realized-fixing history against the fixing schedule.
    ///
    /// Each observation must be finite, unique and scheduled. Geometric
    /// fixings must be positive. Every date through valuation must be covered.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date; every scheduled fixing on or before it must
    ///   have a realized value in `past_fixings`.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid structure or a missing past
    /// fixing.
    pub fn validate_past_fixings(&self, as_of: Date) -> finstack_quant_core::Result<()> {
        self.validate_structure()?;
        for fixing_date in &self.fixing_dates {
            if *fixing_date <= as_of && !self.past_fixings.iter().any(|(d, _)| d == fixing_date) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CommodityAsianOption '{}' is missing a past fixing for past \
                     fixing date {fixing_date} (as_of {as_of}); every fixing date on or \
                     before the valuation date must have a realized value",
                    self.id
                )));
            }
        }
        Ok(())
    }

    /// Return the sum and count of pending fixing prices used by forward delta.
    ///
    /// Uses [`MarketContext::get_information_date`] as the fixing publication cut.
    ///
    /// # Arguments
    ///
    /// * `market` - Supplies `forward_curve_id` in contract currency per commodity unit
    ///   and the information-date fixing cut.
    /// * `as_of` - Valuation date. Only fixing dates strictly after the information date contribute.
    pub fn future_forwards(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, usize)> {
        self.validate_structure()?;
        let known = market.get_information_date(as_of);
        let price_curve = market.get_price_curve(self.forward_curve_id.as_str())?;
        let mut sum = 0.0;
        let mut count = 0;

        for &fixing_date in &self.fixing_dates {
            if fixing_date > known {
                let fwd = price_curve.price_on_date(fixing_date)?;
                sum += fwd;
                count += 1;
            }
        }
        Ok((sum, count))
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CommodityAsianOption {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.payment_status != Some(PaymentDisposition::Discharged)
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CommodityAsianOption,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate_structure()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        match self.averaging_method {
            AveragingMethod::Geometric => {
                finstack_quant_valuations_core::pricer::ModelKey::AsianGeometricBS
            }
            AveragingMethod::Arithmetic => {
                finstack_quant_valuations_core::pricer::ModelKey::AsianTurnbullWakeman
            }
        }
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_forward_curve(self.forward_curve_id.clone());
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                None,
                Some(self.strike),
            ),
        );
        Ok(deps)
    }

    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        use crate::commodity::commodity_asian_option::pricer;
        pricer::compute_pv(self, market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        use crate::commodity::commodity_asian_option::pricer;
        Ok((
            pricer::compute_pv_raw(self, market, as_of)?,
            self.underlying.currency,
        ))
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.expiry)
    }

    fn last_payment_date(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Option<Date>> {
        Ok(Some(self.effective_payment_date()))
    }

    /// Record the fixings a theta roll passes.
    ///
    /// Theta holds the market fixed and the price curve is dated, so a
    /// scheduled fixing in `(as_of, rolled_date]` with no recorded value fixes
    /// at the `as_of` curve's price for that date.
    ///
    /// # Arguments
    /// * `market` - Market at `as_of` supplying the `forward_curve_id` price curve.
    /// * `as_of` - Valuation date the roll starts from.
    /// * `rolled_date` - Date theta reprices at.
    /// * `_model` - Selected pricing model. This observation rule uses the instrument's lifecycle terms.
    fn theta_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        let crossed = self
            .fixing_dates
            .iter()
            .copied()
            .filter(|date| *date > as_of && *date <= rolled_date);
        let mut past_fixings = self.past_fixings.clone();
        let changed = hold_observations(&mut past_fixings, crossed, as_of, |date| {
            market
                .get_price_curve(self.forward_curve_id.as_str())?
                .price_on_date(date)
        })?;
        Ok(changed.then(|| {
            Box::new(Self {
                past_fixings,
                ..self.clone()
            }) as Box<dyn finstack_quant_valuations_core::instruments::Instrument>
        }))
    }

    fn has_settlement_record(&self) -> bool {
        self.fixing_dates
            .iter()
            .all(|date| self.past_fixings.iter().any(|(fixed, _)| fixed == date))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for CommodityAsianOption {
    fn raw_cashflow_schedule(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
        use finstack_quant_models::closed_form::{AsianPriceParams, asian_option_price};

        finstack_quant_valuations_core::instruments::Instrument::validate_invariants(self)?;
        let pay_date = self.effective_payment_date();
        if !self.cash_is_payable(as_of)? {
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }
        let known = market.get_information_date(as_of);
        self.validate_past_fixings(known)?;
        if self.fixing_dates.iter().any(|&date| date > known) {
            return Err(finstack_quant_core::Error::Validation(
                "CommodityAsianOption complete contractual cashflow schedule is unavailable while future fixings remain"
                    .into(),
            ));
        }
        let unit = asian_option_price(&AsianPriceParams {
            strike: self.strike,
            option_type: self.option_type,
            averaging: self.averaging_method,
            volatility: 0.0,
            payment_time: 0.0,
            payment_df: 1.0,
            observed_fixings: crate::exotics::asian_option::pricer::schedule::observed_fixings(
                &self.past_fixings,
                known,
            ),
            projected_fixings: Vec::new(),
        })?;
        let cash = Money::from_model_value(
            self.position.sign() * unit * self.quantity,
            self.underlying.currency,
        )?;
        if cash.amount() == 0.0 {
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_rejects_invalid_fixing_schedule_and_scalars() {
        use finstack_quant_valuations_core::instruments::Instrument;

        let mut option = CommodityAsianOption::example().expect("example");
        option.quantity = f64::NAN;
        assert!(option.validate_for_pricing().is_err());

        option.quantity = 1.0;
        option.fixing_dates.swap(0, 1);
        assert!(option.validate_for_pricing().is_err());

        option.fixing_dates.sort();
        option.expiry = option.fixing_dates[option.fixing_dates.len() - 2];
        assert!(option.validate_for_pricing().is_err());
    }

    #[test]
    fn test_example_construction() {
        let asian = CommodityAsianOption::example().expect("example");
        assert_eq!(asian.fixing_dates.len(), 6);
        assert_eq!(asian.strike, 75.0);
        assert_eq!(asian.quantity, 1000.0);
    }
}
