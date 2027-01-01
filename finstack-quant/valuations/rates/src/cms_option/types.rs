//! CMS option instrument definition.

use crate::cms_common::CmsReferenceSwap;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::IndexId;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

/// CMS option instrument (cap/floor on CMS rates).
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
pub struct CmsOption {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Strike (fixed rate for CMS option)
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub strike: Decimal,
    /// Tenor of the CMS reference swap (e.g. 10Y); must be month- or year-based.
    pub cms_tenor: Tenor,
    /// Observation/fixing dates for CMS rate
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    pub fixing_dates: Vec<Date>,
    /// Payment dates for each period (usually fixing date + lag or period end)
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    pub payment_dates: Vec<Date>,
    /// Finite nonnegative accrual fractions for each period; zero gives a zero coupon.
    pub accrual_fractions: Vec<f64>,
    /// Option type (call or put on CMS rate)
    pub option_type: OptionType,
    /// Notional amount
    pub notional: Money,
    /// Day count convention for the option accrual
    pub day_count: DayCount,

    /// Rate-index convention-registry key of the underlying swap (e.g. `USD-SOFR-OIS`).
    ///
    /// When set, provides default values for `swap_fixed_frequency`, `swap_float_frequency`,
    /// `swap_fixed_day_count`, and `swap_float_day_count`. Individual fields still
    /// override the convention when explicitly set. Required for USD CMS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_id: Option<IndexId>,
    /// Explicit CMS benchmark fixing identifier used for historical fixings
    /// (`FIXING:<cms_fixing_index_id>`), distinct from `forward_curve_id` and `index_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cms_fixing_index_id: Option<IndexId>,
    /// Fixed leg frequency of the underlying swap (overrides convention if set)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap_fixed_frequency: Option<Tenor>,
    /// Floating leg frequency of the underlying swap (overrides convention if set)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap_float_frequency: Option<Tenor>,
    /// Day count convention of the underlying swap fixed leg (overrides convention if set)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap_fixed_day_count: Option<DayCount>,
    /// Optional day count convention of the underlying swap floating leg
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap_float_day_count: Option<DayCount>,

    /// Discount curve ID for present value calculations
    pub discount_curve_id: CurveId,
    /// Forward/projection curve ID for CMS rate projection
    pub forward_curve_id: CurveId,
    /// Volatility surface ID for CMS rates
    pub vol_surface_id: CurveId,
    /// Optional authored finite support `[lower, upper]` for static replication
    /// (`0 < lower < F < upper`, enclosing all quoted strikes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replication_support: Option<crate::cms_option::replication_pricer::ReplicationSupport>,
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
    /// Attributes for scenario selection and grouping
    #[serde(default)]
    #[builder(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(CmsOption);

impl CmsOption {
    /// Reference swap observed by this instrument's CMS fixings.
    pub fn reference_swap(&self) -> CmsReferenceSwap<'_> {
        CmsReferenceSwap {
            label: "CMS option",
            currency: self.notional.currency(),
            index_id: self.index_id.as_ref(),
            swap_fixed_frequency: self.swap_fixed_frequency,
            swap_float_frequency: self.swap_float_frequency,
            swap_fixed_day_count: self.swap_fixed_day_count,
            swap_float_day_count: self.swap_float_day_count,
            discount_curve_id: &self.discount_curve_id,
            forward_curve_id: &self.forward_curve_id,
        }
    }

    /// Validate CMS option schedule vectors.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::validation::validate_money_gt(
            self.notional,
            0.into(),
            "CmsOption notional",
        )?;
        crate::cms_common::cms_tenor_months(self.cms_tenor, "CmsOption cms_tenor")?;
        if self.fixing_dates.len() != self.payment_dates.len()
            || self.fixing_dates.len() != self.accrual_fractions.len()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS option vectors must have equal length: fixing_dates={}, payment_dates={}, accrual_fractions={}",
                self.fixing_dates.len(),
                self.payment_dates.len(),
                self.accrual_fractions.len(),
            )));
        }
        for (index, accrual) in self.accrual_fractions.iter().enumerate() {
            if !accrual.is_finite() || *accrual < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CmsOption accrual_fractions[{index}] must be finite and nonnegative, got {accrual}"
                )));
            }
        }
        if let Some(fixing_id) = &self.cms_fixing_index_id {
            crate::cms_common::validate_cms_fixing_index_id(
                fixing_id,
                &self.forward_curve_id,
                self.index_id.as_ref(),
                "CmsOption cms_fixing_index_id",
            )?;
        }
        if let Some(support) = self.replication_support {
            let _ = crate::cms_option::replication_pricer::ReplicationSupport::new(
                support.lower,
                support.upper,
            )?;
        }
        Ok(())
    }

    pub(crate) fn strike_f64(&self) -> finstack_quant_core::Result<f64> {
        self.strike
            .to_f64()
            .ok_or(finstack_quant_core::InputError::ConversionOverflow.into())
    }

    /// Create a canonical example CMS option (10Y CMS caplet style).
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;

        let fixing_dates = vec![
            time::macros::date!(2025 - 03 - 20),
            time::macros::date!(2025 - 06 - 20),
            time::macros::date!(2025 - 09 - 22),
            time::macros::date!(2025 - 12 - 22),
        ];
        let payment_dates = vec![
            time::macros::date!(2025 - 06 - 20),
            time::macros::date!(2025 - 09 - 22),
            time::macros::date!(2025 - 12 - 22),
            time::macros::date!(2026 - 03 - 20),
        ];
        let accrual_fractions = vec![0.25, 0.25, 0.25, 0.25];

        CmsOption::builder()
            .id(InstrumentId::new("CMSOPT-10Y-USD"))
            .strike(Decimal::try_from(0.025).map_err(|e: rust_decimal::Error| {
                finstack_quant_core::Error::Validation(e.to_string())
            })?)
            .cms_tenor(Tenor::new(
                10,
                finstack_quant_core::dates::TenorUnit::Years,
            )?)
            .fixing_dates(fixing_dates)
            .payment_dates(payment_dates)
            .accrual_fractions(accrual_fractions)
            .option_type(finstack_quant_models::types::OptionType::Call)
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .day_count(DayCount::Act365F)
            .index_id_opt(Some(IndexId::new("USD-SOFR-OIS")))
            .cms_fixing_index_id_opt(Some(IndexId::new("USD-CMS-10Y")))
            .swap_float_day_count_opt(Some(DayCount::Act360))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .forward_curve_id(CurveId::new("USD-LIBOR-3M"))
            .vol_surface_id(CurveId::new("USD-CMS10Y-VOL"))
            .attributes(Attributes::new())
            .build()
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CmsOption {
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CmsOption,
        crate::RATES
    );
    fn last_payment_date(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Option<Date>> {
        self.validate()?;
        Ok(self.payment_dates.iter().copied().max())
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Black76
    }

    fn validate_cashflow_export(
        &self,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<()> {
        use finstack_quant_valuations_core::pricer::ModelKey;
        match model {
            ModelKey::Black76 | ModelKey::StaticReplication => Ok(()),
            _ => Err(finstack_quant_core::Error::Validation(format!(
                "CmsOption '{}' supports cashflow export only for Black76 or StaticReplication, got {model}",
                self.id
            ))),
        }
    }

    fn cashflow_discount_curve(&self) -> Option<&CurveId> {
        Some(&self.discount_curve_id)
    }

    fn cashflow_export_terms_for_model(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms,
    > {
        self.validate_cashflow_export(model)?;
        let schedule = self.raw_cashflow_schedule_for_model(market, as_of, model)?;
        Ok(
            finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms::from_schedule(
                schedule,
            ),
        )
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        self.validate()?;
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        if self.forward_curve_id != self.discount_curve_id {
            deps.add_forward_curve(self.forward_curve_id.clone());
        }
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                None,
                Some(self.strike_f64()?),
            ),
        );
        if let Some(fixing_id) = &self.cms_fixing_index_id {
            deps.add_series_id(finstack_quant_core::market_data::fixings::fixing_series_id(
                fixing_id.as_str(),
            ));
        }
        Ok(deps)
    }

    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        self.validate()?;
        // Present value using convexity-adjusted Black (full convexity).
        crate::cms_option::pricer::CmsOptionPricer
            .price_internal_with_convexity(self, market, as_of, 1.0)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        self.validate()?;
        let pv = crate::cms_option::pricer::CmsOptionPricer
            .price_internal_with_convexity_raw(self, market, as_of, 1.0)?;
        Ok((pv, self.notional.currency()))
    }

    fn projected_fixing_observations(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        horizon: Date,
    ) -> finstack_quant_core::Result<Vec<finstack_quant_cashflows::fixings::ProjectedFixing>> {
        self.validate()?;
        let mut projections = Vec::new();
        let closing = market.roll_fixing_publications(as_of, horizon);
        for (&date, &payment) in self.fixing_dates.iter().zip(&self.payment_dates) {
            if payment > as_of
                && crate::cms_common::cms_fixing_published(
                    &closing,
                    horizon,
                    date,
                    self.cms_fixing_index_id.as_ref(),
                )
                && let Some(row) = self.reference_swap().projected_fixing(
                    market,
                    as_of,
                    date,
                    self.cms_tenor,
                    self.cms_fixing_index_id.as_ref(),
                )?
            {
                projections.push(row);
            }
        }
        Ok(projections)
    }

    /// Coupons the option pays in `(start_date, end_date]`.
    ///
    /// A coupon pays its intrinsic value on the fixed CMS rate, or on the
    /// opening forward swap rate while the fixing is still to come.
    fn period_cash_override(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        start_date: Date,
        end_date: Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
    {
        use finstack_quant_valuations_core::metrics::PeriodCash;
        let strike = self.strike_f64()?;
        let mut cash = PeriodCash::zero(base_currency);
        let coupons = self.payment_dates.iter().zip(&self.fixing_dates);
        for ((&payment_date, &fixing_date), accrual) in coupons.zip(&self.accrual_fractions) {
            if payment_date <= start_date || payment_date > end_date {
                continue;
            }
            let rate = self.reference_swap().settled_rate(
                market,
                start_date,
                fixing_date,
                self.cms_tenor,
                self.cms_fixing_index_id.as_ref(),
            )?;
            let paid = finstack_quant_core::money::Money::from_model_value(
                self.option_type.intrinsic(rate, strike) * accrual * self.notional.amount(),
                self.notional.currency(),
            )?;
            cash = cash.checked_add(PeriodCash::paid_on(
                paid,
                false,
                market,
                payment_date,
                base_currency,
            )?)?;
        }
        Ok(Some(cash))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl CmsOption {
    /// Project the undiscounted forward-measure cashflow schedule under an
    /// explicit valuation `model` (`ModelKey::Black76` or `ModelKey::StaticReplication`).
    ///
    /// Prevents PV/cashflow method mixing when `replication_support` is
    /// populated on a contract valued under `Black76` (Rec 11 Cl. 10, Rec 12 Cl. 8).
    ///
    /// # Arguments
    ///
    /// * `curves` - Market context supplying discount, forward, volatility, and fixing data.
    /// * `as_of` - Effective valuation date.
    /// * `model` - Selected pricing model (`Black76` or `StaticReplication`).
    ///
    /// # Errors
    ///
    /// Returns a validation error for unsupported models or invalid market/contract inputs.
    pub fn raw_cashflow_schedule_for_model(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
        use finstack_quant_core::dates::{DayCount, DayCountContext};
        use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurfaceAxis};
        use finstack_quant_core::market_data::traits::Discounting;
        use finstack_quant_core::money::Money;
        use finstack_quant_models::closed_form::black76_price;
        use finstack_quant_valuations_core::pricer::ModelKey;

        self.validate()?;
        if model == ModelKey::StaticReplication {
            let discount_curve = curves.get_discount(self.discount_curve_id.as_ref())?;
            let exports =
                crate::cms_option::replication_pricer::CmsReplicationPricer::export_periods(
                    self,
                    curves,
                    as_of,
                    self.replication_support,
                )?;
            let mut flows = Vec::with_capacity(exports.len());
            for export in exports {
                let (projected_rate, expected_payoff) = if export.is_observed_fixing {
                    let rate = export.observed_rate.ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "observed CMS option export missing observed_rate".into(),
                        )
                    })?;
                    let payoff = self.option_type.intrinsic(rate, self.strike_f64()?)
                        * export.accrual_fraction
                        * self.notional.amount();
                    (Some(rate), payoff)
                } else {
                    let report = export.report.ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "live CMS replication export missing report".into(),
                        )
                    })?;
                    let df = discount_curve
                        .as_ref()
                        .df_between_dates(as_of, export.payment_date)?;
                    let payoff = if df > 0.0 {
                        export.present_value / df
                    } else {
                        0.0
                    };
                    (Some(report.payment_mean), payoff)
                };
                flows.push(
                    CashFlowParams::new(
                        export.payment_date,
                        Some(export.fixing_date),
                        Money::from_model_value(expected_payoff, self.notional.currency())?,
                        CFKind::Floating,
                        export.accrual_fraction,
                        projected_rate,
                    )
                    .build()?,
                );
            }
            return CashFlowSchedule::from_flows(
                flows,
                None,
                CashFlowMeta::new(CashflowRepresentation::Projected),
            );
        }
        if model != ModelKey::Black76 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CmsOption '{}' does not support cashflow schedule for model {model}",
                self.id
            )));
        }
        let strike = self.strike_f64()?;
        let reference = self.reference_swap();
        let swap_tenor_months =
            crate::cms_common::cms_tenor_months(self.cms_tenor, "CmsOption cms_tenor")?;
        let mut flows = Vec::with_capacity(self.fixing_dates.len());
        let mut vol_surface = None;

        for (i, &fixing_date) in self.fixing_dates.iter().enumerate() {
            let payment_date = self.payment_dates[i];
            let accrual_fraction = self.accrual_fractions[i];
            if payment_date <= as_of {
                continue;
            }
            let (projected_rate, expected_payoff) = if crate::cms_common::cms_fixing_published(
                curves,
                as_of,
                fixing_date,
                self.cms_fixing_index_id.as_ref(),
            ) {
                let observed = crate::cms_common::historical_cms_fixing(
                    curves,
                    self.cms_fixing_index_id.as_ref(),
                    &self.forward_curve_id,
                    self.index_id.as_ref(),
                    fixing_date,
                )?;
                let payoff = self.option_type.intrinsic(observed, strike)
                    * accrual_fraction
                    * self.notional.amount();
                (observed, payoff)
            } else {
                let surface = match vol_surface {
                    Some(ref s) => s,
                    None => {
                        let s = curves.get_surface(self.vol_surface_id.as_str())?;
                        s.require_secondary_axis(VolSurfaceAxis::Strike)?;
                        vol_surface.insert(s)
                    }
                };
                let (swap_start, forward_swap_rate) =
                    reference.forward_at_fixing(curves, as_of, fixing_date, swap_tenor_months)?;
                if forward_swap_rate <= 0.0 || strike <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "Black CMS option requires positive forward and strike; no normal-volatility conversion is inferred"
                            .to_owned(),
                    ));
                }
                surface.require_quote_type(VolQuoteType::BlackLognormal)?;
                let time_to_fixing = DayCount::Act365F.year_fraction(
                    as_of,
                    fixing_date,
                    DayCountContext::default(),
                )?;
                let strike_vol = finstack_quant_models::volatility::get_surface_vol(
                    surface,
                    time_to_fixing.max(0.0),
                    strike,
                )?;
                let atm_vol = finstack_quant_models::volatility::get_surface_vol(
                    surface,
                    time_to_fixing.max(0.0),
                    forward_swap_rate,
                )?;
                let convexity_adj = if time_to_fixing > 0.0 {
                    let (_, fixed_schedule) =
                        reference.fixed_schedule_times(fixing_date, swap_tenor_months)?;
                    let delay =
                        crate::cms_common::signed_act365f_year_fraction(swap_start, payment_date)?;
                    let dated = crate::cms_common::dated_flat_annuity(
                        forward_swap_rate,
                        reference.payments_per_year()?,
                        &fixed_schedule,
                        delay,
                    )?;
                    dated.log_deriv
                        * forward_swap_rate
                        * forward_swap_rate
                        * atm_vol
                        * atm_vol
                        * time_to_fixing
                } else {
                    0.0
                };
                let adjusted_rate = forward_swap_rate + convexity_adj;
                if !adjusted_rate.is_finite() || adjusted_rate <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Black CMS option requires positive convexity-adjusted rate, got {adjusted_rate}"
                    )));
                }
                let option_val = if time_to_fixing <= 0.0 {
                    self.option_type.intrinsic(forward_swap_rate, strike)
                } else {
                    black76_price(
                        adjusted_rate,
                        strike,
                        strike_vol,
                        time_to_fixing,
                        self.option_type,
                    )?
                };
                (
                    adjusted_rate,
                    option_val * accrual_fraction * self.notional.amount(),
                )
            };
            flows.push(
                CashFlowParams::new(
                    payment_date,
                    Some(fixing_date),
                    Money::from_model_value(expected_payoff, self.notional.currency())?,
                    CFKind::Floating,
                    accrual_fraction,
                    Some(projected_rate),
                )
                .build()?,
            );
        }

        CashFlowSchedule::from_flows(
            flows,
            None,
            CashFlowMeta::new(CashflowRepresentation::Projected),
        )
    }
}

impl finstack_quant_cashflows::CashflowScheduleSource for CmsOption {
    fn notional(&self) -> finstack_quant_core::Result<Option<finstack_quant_core::money::Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_valuations_core::instruments::Instrument;
        self.raw_cashflow_schedule_for_model(curves, as_of, self.default_model())
    }
}

#[cfg(test)]
mod validation_tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use time::Month;

    fn test_date(month: Month, day: u8) -> Date {
        Date::from_calendar_date(2026, month, day).expect("valid date")
    }

    #[test]
    fn builder_rejects_misaligned_schedule_vectors() {
        let result = CmsOption::builder()
            .id(InstrumentId::new("CMSOPT-BAD"))
            .strike(Decimal::try_from(0.025).expect("valid decimal"))
            .cms_tenor(
                Tenor::new(10, finstack_quant_core::dates::TenorUnit::Years).expect("10Y tenor"),
            )
            .fixing_dates(vec![
                test_date(Month::March, 20),
                test_date(Month::June, 20),
            ])
            .payment_dates(vec![test_date(Month::June, 20)])
            .accrual_fractions(vec![0.25, 0.25])
            .option_type(OptionType::Call)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .forward_curve_id(CurveId::new("USD-LIBOR-3M"))
            .vol_surface_id(CurveId::new("USD-CMS10Y-VOL"))
            .build();

        assert!(
            result.is_err(),
            "CMS option builder must reject schedule vector length mismatches"
        );
    }
    #[test]
    fn accruals_require_finite_nonnegative_values() {
        let mut inst = CmsOption::example().expect("example");
        for invalid in [-0.25, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            inst.accrual_fractions[0] = invalid;
            let error = inst.validate().expect_err("invalid accrual").to_string();
            assert!(error.contains("accrual_fractions[0]"));
        }
        for valid in [0.0, 0.25] {
            inst.accrual_fractions[0] = valid;
            inst.validate().expect("nonnegative accrual");
        }
    }

    #[test]
    fn serde_rejects_non_positive_notional_across_cms_instruments() {
        let opt = CmsOption::example().expect("example");
        let mut bad_opt = serde_json::to_value(&opt).expect("serialize");
        bad_opt["notional"]["amount"] = serde_json::json!(0.0);
        assert!(serde_json::from_value::<CmsOption>(bad_opt).is_err());
    }
}
