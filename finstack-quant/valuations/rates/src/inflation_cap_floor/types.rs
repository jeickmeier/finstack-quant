//! Inflation cap/floor instrument and pricing logic.
//!
//! Prices YoY inflation caps/floors using Black-76 (lognormal) or
//! Bachelier (normal) on the forward YoY inflation rate.
//!
//! # Inflation Rate Convention
//!
//! This module computes **period inflation rates** based on the schedule's accrual periods:
//!
//! ```text
//! forward_rate = (CPI_end / CPI_start - 1) / accrual_fraction
//! ```
//!
//! For annual frequency, this equals the true Year-over-Year (YoY) rate. For other
//! frequencies (semi-annual, quarterly), the rate is annualized over the shorter period.
//!
//! **Important**: If you need true YoY rates regardless of payment frequency (i.e.,
//! `CPI(T) / CPI(T - 1 year) - 1`), ensure the schedule uses annual frequency or
//! adjust the CPI observation dates accordingly.
//!
//! # Volatility Convention
//!
//! The volatility surface must match the pricing model convention:
//! - **Black-76 (lognormal)**: Vol surface should contain lognormal vols (percentage of rate)
//! - **Bachelier (normal)**: Vol surface should contain normal vols (absolute rate terms)
//!
//! Both models take the CPI-curve ratio as their payment-measure forward input.
//! With a published denominator this is the matching linear CPI payoff forward.
//! With a future denominator it is an explicit deterministic-ratio approximation;
//! no joint stochastic CPI/rate convexity correction is inferred from option vols.
//! CPI forwards must be supplied consistently with the cash-payment measure;
//! this quote-based engine does not perform a stochastic change of measure.
//!
//! # Observation Lag
//!
//! Inflation indices typically have an observation lag (e.g., 3 months for US CPI).
//! The lag determines CPI reference months. Publication dates independently
//! determine when those values are known. The selected volatility-expiry convention
//! determines the ACT/365F clock on which annualized option volatility is quoted.

use crate::cap_floor::RateOptionType;
use crate::cap_floor::pricing::CapletFloorletInputs;
use crate::cap_floor::pricing::pricer::price_caplet_quote_raw;
use crate::{
    vol_resolution::ResolvedVolatility, vol_resolution::VolatilityRequest,
    vol_resolution::resolve_volatility,
};
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContext, StubKind, Tenor,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::InflationLag;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_core::validation;
use finstack_quant_models::volatility::VolatilityConvention;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::pricer::ModelKey;
use rust_decimal::Decimal;

/// Expiry convention of the annualized inflation-option volatility surface.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum InflationVolatilityExpiry {
    /// ACT/365F time to the lagged contractual end date. If CPI is still
    /// unpublished after this date, the quote clock is inconsistent and pricing
    /// fails instead of treating the unknown payoff as deterministic.
    #[default]
    ReferenceDate,
    /// ACT/365F time to publication of the final required CPI anchor. Requires
    /// explicit publication dates for every outstanding monthly anchor and
    /// a volatility surface quoted on this publication-expiry clock.
    PublicationDate,
}

/// YoY inflation cap/floor instrument.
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
pub struct InflationCapFloor {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Cap/floor type (cap, floor, caplet, floorlet). Caplet and floorlet price a
    /// single period.
    pub rate_option_type: RateOptionType,
    /// Notional amount in quote currency.
    pub notional: Money,
    /// Strike (annualized, decimal).
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub strike: Decimal,
    /// Start date of the first inflation period.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start_date: Date,
    /// End date of the final inflation period.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Payment frequency (ignored for caplet/floorlet).
    pub frequency: Tenor,
    /// Day count convention for accrual. Option quote time always uses ACT/365F.
    pub day_count: DayCount,
    /// Schedule stub convention.
    #[builder(default = StubKind::ShortFront)]
    #[serde(default = "finstack_quant_core::wire::stub_short_front")]
    pub stub: StubKind,
    /// Business day convention for schedule and payments.
    pub business_day_convention: BusinessDayConvention,
    /// Optional holiday calendar identifier.
    pub calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Inflation index/curve identifier (e.g., US-CPI-U).
    pub inflation_index_id: CurveId,
    /// Contractual monthly publication, index base, seasonal basis, currency and release version.
    pub inflation_series: finstack_quant_core::market_data::scalars::InflationSeries,
    /// Discount curve identifier.
    pub discount_curve_id: CurveId,
    /// Volatility surface identifier.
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
    /// Explicit contractual CPI observation lag; missing terms fail reference resolution.
    pub lag: Option<InflationLag>,
    /// Explicit contractual monthly CPI interpolation; no source default is used.
    /// Defaults to monthly step interpolation when neither source supplies it.
    pub interpolation: Option<finstack_quant_core::market_data::scalars::SeriesInterpolation>,
    /// Clock used by the volatility surface's annualized quotes. This is
    /// independent of CPI publication policy; changing it requires matching
    /// quotes, not merely relabelling the old surface.
    pub volatility_expiry: InflationVolatilityExpiry,

    /// Attributes for scenario selection and tagging.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(InflationCapFloor);

impl InflationCapFloor {
    /// Create a canonical example USD 5Y inflation cap (US-CPI, 3% strike, $1M notional).
    ///
    /// Returns a 5-year YoY inflation cap with annual frequency, 3-month CPI lag,
    /// and lognormal vol convention.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;

        InflationCapFloor::builder()
            .id(InstrumentId::new("INFLCAP-USD-5Y"))
            .rate_option_type(RateOptionType::Cap)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .strike(Decimal::try_from(0.03).map_err(|e: rust_decimal::Error| {
                finstack_quant_core::Error::Validation(e.to_string())
            })?)
            .start_date(time::macros::date!(2024 - 01 - 15))
            .maturity(time::macros::date!(2029 - 01 - 15))
            .frequency(Tenor::annual())
            .day_count(DayCount::Act365F)
            .stub(StubKind::ShortFront)
            .business_day_convention(BusinessDayConvention::ModifiedFollowing)
            .inflation_index_id(CurveId::new("US-CPI"))
            .inflation_series(
                finstack_quant_core::market_data::scalars::InflationSeries::new(
                    "US-CPI-U",
                    "fixture=100",
                    false,
                    finstack_quant_core::currency::Currency::USD,
                    "first",
                ),
            )
            .discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("USD-INFL-VOL"))
            .lag(InflationLag::months(3))
            .interpolation(finstack_quant_core::market_data::scalars::SeriesInterpolation::Linear)
            .volatility_expiry(InflationVolatilityExpiry::ReferenceDate)
            .attributes(Attributes::new())
            .build()
    }

    /// Validate structural invariants.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.inflation_series.validate()?;
        if self.inflation_series.currency != self.notional.currency() {
            return Err(finstack_quant_core::Error::Validation(
                "inflation series currency differs from the contract notional".into(),
            ));
        }
        validation::require_or(
            self.start_date < self.maturity,
            finstack_quant_core::InputError::InvalidDateRange,
        )?;
        validation::require_or(
            self.notional.amount() > 0.0,
            finstack_quant_core::InputError::NonPositiveValue,
        )?;
        validation::require_or(
            self.frequency.count() != 0,
            finstack_quant_core::Error::Validation(
                "frequency count must be greater than zero".to_string(),
            ),
        )?;
        Ok(())
    }

    pub(crate) fn strike_f64(&self) -> f64 {
        self.strike.as_f64()
    }

    fn effective_lag(&self) -> finstack_quant_core::Result<InflationLag> {
        self.lag.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "InflationCapFloor requires an explicit lag".into(),
            )
        })
    }

    fn lagged_fixing_date(
        &self,
        _curves: &MarketContext,
        date: Date,
    ) -> finstack_quant_core::Result<Date> {
        finstack_quant_valuations_core::instruments::pricing::inflation::apply_inflation_lag(
            date,
            self.effective_lag()?,
        )
    }

    fn cpi_value(
        &self,
        curves: &MarketContext,
        _as_of: Date,
        date: Date,
    ) -> finstack_quant_core::Result<
        finstack_quant_valuations_core::instruments::pricing::inflation::InflationReferenceValue,
    > {
        let interpolation = self.interpolation.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "InflationCapFloor requires explicit reference interpolation".into(),
            )
        })?;
        // Rec 17 Cl. 3: honor explicit caller/request knowledge cutoff when
        // supplied; otherwise stay on the immutable snapshot cutoff without
        // conflating valuation date with publication knowledge date.
        let index = curves.get_inflation_index(self.inflation_index_id.as_str())?;
        let knowledge_date = curves
            .get_fixings_known_through()
            .unwrap_or_else(|| index.knowledge_date());
        let resolved = finstack_quant_valuations_core::instruments::pricing::inflation::resolve_reference_inflation(
            curves,
            self.inflation_index_id.as_str(),
            &self.inflation_series,
            date,
            knowledge_date,
            self.effective_lag()?,
            interpolation,
        )?;
        Self::validate_cpi_value(resolved.value, date)?;
        Ok(resolved)
    }

    /// Annualized YoY rate of one period on published or projected CPI.
    fn yoy_rate(
        &self,
        market: &MarketContext,
        as_of: Date,
        start: Date,
        end: Date,
    ) -> finstack_quant_core::Result<YoyRate> {
        let accrual = self
            .day_count
            .year_fraction(start, end, DayCountContext::default())?;
        validation::validate_f64_positive(accrual, "YoY inflation accrual year fraction")?;

        // CPI values are validated inside cpi_value()
        let cpi_start = self.cpi_value(market, as_of, start)?;
        let cpi_end = self.cpi_value(market, as_of, end)?;

        // Deterministic forward YoY ratio from the CPI curve. The YoY
        // *rate* over the period is `ratio − 1`, and the rate the option is
        // written on (annualized) is `(ratio − 1) / accrual`.
        let ratio = cpi_end.value / cpi_start.value;
        validation::validate_f64_positive(ratio, "YoY forward CPI ratio")?;
        Ok(YoyRate {
            accrual,
            cpi_start,
            cpi_end,
            rate: (ratio - 1.0) / accrual,
        })
    }

    /// Validate that a CPI value is reasonable and won't cause numerical issues.
    fn validate_cpi_value(value: f64, date: Date) -> finstack_quant_core::Result<f64> {
        if !value.is_finite() || value <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CPI value must be positive; got {:.4} on {}",
                value, date
            )));
        }
        Ok(value)
    }

    fn schedule(&self) -> finstack_quant_core::Result<Vec<(Date, Date, Date)>> {
        if matches!(
            self.rate_option_type,
            RateOptionType::Caplet | RateOptionType::Floorlet
        ) {
            let cal = finstack_quant_core::dates::calendar_by_id_strict(
                self.calendar_id
                    .as_deref()
                    .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID),
            )?;
            let pay = finstack_quant_core::dates::adjust(
                self.maturity,
                self.business_day_convention,
                cal,
            )?;
            return Ok(vec![(self.start_date, self.maturity, pay)]);
        }

        let periods = finstack_quant_cashflows::builder::build_periods(
            finstack_quant_cashflows::builder::BuildPeriodsParams {
                start: self.start_date,
                end: self.maturity,
                frequency: self.frequency,
                stub: self.stub,
                business_day_convention: self.business_day_convention,
                calendar_id: Some(
                    self.calendar_id
                        .as_deref()
                        .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID),
                ),
                grid: finstack_quant_core::dates::GridMode::Natural,
                day_count: self.day_count,
                payment_lag_days: 0,
                end_is_termination_date: Some(true),
                fixing_calendar_id: None,
                reset_lag_days: None,
                adjust_accrual_dates: false,
            },
        )?;

        if periods.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "inflation cap/floor schedule produced no periods".to_string(),
            ));
        }

        Ok(periods
            .into_iter()
            .map(|period| {
                (
                    period.get_accrual_start(),
                    period.get_accrual_end(),
                    period.get_payment_date(),
                )
            })
            .collect())
    }

    /// Price using an explicit model key (Black-76 or Normal).
    ///
    /// # Model Selection
    ///
    /// - **Black-76**: Standard for positive inflation expectations. Requires `forward > 0` and `strike > 0`.
    /// - **Normal (Bachelier)**: Use when deflation is possible or strike is at/below zero.
    ///
    /// # Arguments
    ///
    /// * `market` - CPI forward curve, observed index history, discount curve,
    ///   and option quotes matching `model` and `volatility_expiry`.
    /// * `as_of` - Valuation date and inclusive observation-availability cutoff.
    /// * `model` - `Black76` for lognormal rate quotes or `Normal` for absolute
    ///   rate quotes. Other model keys are rejected.
    pub fn npv_with_model(
        &self,
        market: &MarketContext,
        as_of: Date,
        model: ModelKey,
    ) -> finstack_quant_core::Result<Money> {
        let pv = self.npv_raw_with_model(market, as_of, model)?;
        Money::from_model_value(pv, self.notional.currency())
    }

    /// Raw (unrounded `f64`) present value, used by finite-difference metrics
    /// (gamma) where Money quantization noise would be amplified by tiny bump
    /// sizes.
    ///
    /// # Arguments
    ///
    /// * `market` - CPI forward curve and history, discount curve, and volatility
    ///   quotes with the selected model and expiry convention.
    /// * `as_of` - Valuation date; cashflows on or before it have settled.
    /// * `model` - `Black76` or `Normal`, selecting the quote and payoff convention.
    pub fn npv_raw_with_model(
        &self,
        market: &MarketContext,
        as_of: Date,
        model: ModelKey,
    ) -> finstack_quant_core::Result<f64> {
        let convention = match model {
            ModelKey::Normal => VolatilityConvention::Normal,
            ModelKey::Black76 => VolatilityConvention::Lognormal,
            _ => {
                return Err(finstack_quant_core::Error::Validation(
                    "inflation cap/floor requires Normal or Black76 pricing".to_owned(),
                ));
            }
        };
        let strike = self.strike_f64();
        let disc = market.get_discount(self.discount_curve_id.as_str())?;

        let mut total_pv = 0.0_f64;

        for (start, end, pay) in self.schedule()? {
            if pay <= as_of {
                continue;
            }

            let YoyRate {
                accrual,
                cpi_start,
                cpi_end,
                rate: deterministic_rate,
            } = self.yoy_rate(market, as_of, start, end)?;

            // Enforce positive-CPI lower bound under Normal (Bachelier): 1 + A * K > 0 (Rec 14 Cl. 6).
            if model == ModelKey::Normal {
                let cpi_ratio_floor = 1.0 + accrual * strike;
                if !cpi_ratio_floor.is_finite() || cpi_ratio_floor <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "InflationCapFloor '{}' Normal strike {strike} violates positive-CPI domain (1 + A*K = {cpi_ratio_floor} <= 0)",
                        self.id
                    )));
                }
            }

            let all_known = cpi_start.is_known && cpi_end.is_known;
            let t_fix = if all_known {
                0.0
            } else {
                let expiry = match self.volatility_expiry {
                    InflationVolatilityExpiry::ReferenceDate => {
                        self.lagged_fixing_date(market, end)?
                    }
                    InflationVolatilityExpiry::PublicationDate => {
                        let mut last_publication = as_of;
                        for reference in [&cpi_start, &cpi_end] {
                            if !reference.is_known {
                                let publication = reference.publication_date.ok_or_else(|| {
                                    finstack_quant_core::Error::Validation(
                                        "publication-date inflation volatility requires explicit publication dates for every unpublished CPI anchor".into(),
                                    )
                                })?;
                                last_publication = last_publication.max(publication);
                            }
                        }
                        last_publication
                    }
                };
                let time = DayCount::Act365F.signed_year_fraction(
                    as_of,
                    expiry,
                    DayCountContext::default(),
                )?;
                if time <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "CPI is still unpublished after the configured volatility expiry; supply a publication-expiry quote surface and select publication_date".into(),
                    ));
                }
                time
            };

            // Date-based DF from as_of to payment: correct when the curve base
            // date differs from as_of.
            let df = disc.as_ref().df_between_dates(as_of, pay)?;

            // Volatility at the option strike (smile) prices the Black-76 /
            // Bachelier payoff.
            let resolve = |strike| {
                resolve_volatility(
                    &self.instrument_pricing_overrides.market_quotes,
                    market,
                    self.vol_surface_id.as_str(),
                    VolatilityRequest {
                        expiry: t_fix,
                        tenor: None,
                        strike,
                        convention: crate::vol_resolution::QuoteSelection::Exact(convention),
                        clamp: false,
                        required_cube_clock: None,
                    },
                )
            };
            let quote = if t_fix > 0.0 {
                resolve(strike)?
            } else {
                ResolvedVolatility {
                    sigma: 0.0,
                    convention: VolatilityConvention::Normal,
                }
            };

            let inputs = CapletFloorletInputs {
                is_cap: self.rate_option_type.is_cap(),
                notional: self.notional.amount(),
                strike,
                // A known denominator gives the matching linear CPI forward.
                // Future denominators use the documented ratio approximation;
                // option quote volatility never changes the forward itself.
                forward: deterministic_rate,
                discount_factor: df,
                sigma: quote.sigma,
                time_to_fixing: t_fix,
                accrual_year_fraction: accrual,
            };
            let leg_pv = price_caplet_quote_raw(inputs, quote)?;

            total_pv += leg_pv;
        }

        Ok(total_pv)
    }
}

/// CPI anchors of one period and the annualized rate the option is written on.
struct YoyRate {
    accrual: f64,
    cpi_start:
        finstack_quant_valuations_core::instruments::pricing::inflation::InflationReferenceValue,
    cpi_end:
        finstack_quant_valuations_core::instruments::pricing::inflation::InflationReferenceValue,
    rate: f64,
}

impl InflationCapFloorBuilder {}

impl finstack_quant_valuations_core::instruments::Instrument for InflationCapFloor {
    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::InflationCapFloor,
        crate::RATES
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn validate_for_pricing(&self) -> finstack_quant_core::Result<()> {
        self.validate()?;
        self.effective_lag()?;
        self.interpolation.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "InflationCapFloor requires explicit reference interpolation".into(),
            )
        })?;
        Ok(())
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Black76
    }

    fn validate_cashflow_export(
        &self,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<()> {
        match model {
            ModelKey::Black76 | ModelKey::Normal => Ok(()),
            _ => Err(finstack_quant_core::Error::Validation(format!(
                "InflationCapFloor '{}' supports cashflow export only for Black76 or Normal, got {model}",
                self.id
            ))),
        }
    }

    fn cashflow_discount_curve(&self) -> Option<&CurveId> {
        Some(&self.discount_curve_id)
    }

    fn cashflow_export_terms_for_model(
        &self,
        market: &MarketContext,
        as_of: Date,
        model: ModelKey,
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
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_inflation_curve(self.inflation_index_id.clone());
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                None,
                Some(self.strike_f64()),
            ),
        );
        Ok(deps)
    }

    fn base_value(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.npv_with_model(
            curves,
            as_of,
            finstack_quant_valuations_core::pricer::ModelKey::Black76,
        )
    }

    fn base_value_raw(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.npv_raw_with_model(
            curves,
            as_of,
            finstack_quant_valuations_core::pricer::ModelKey::Black76,
        )
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((
            self.npv_raw_with_model(
                curves,
                as_of,
                finstack_quant_valuations_core::pricer::ModelKey::Black76,
            )?,
            self.notional.currency(),
        ))
    }

    /// Coupons the option pays in `(start_date, end_date]`.
    ///
    /// Each pays its intrinsic value on published CPI, or on projected CPI while
    /// the market does not know the payment date yet.
    fn period_cash_override(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        start_date: Date,
        end_date: Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
    {
        use finstack_quant_valuations_core::metrics::PeriodCash;
        let strike = self.strike_f64();
        let direction =
            finstack_quant_models::types::OptionType::from(self.rate_option_type.is_cap());
        let mut cash = PeriodCash::zero(base_currency);
        for (start, end, pay) in self.schedule()? {
            if pay <= start_date || pay > end_date {
                continue;
            }
            let period = self.yoy_rate(market, start_date, start, end)?;
            let settled = market
                .get_fixings_known_through()
                .is_some_and(|known| known >= pay);
            if settled && !(period.cpi_start.is_known && period.cpi_end.is_known) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "InflationCapFloor '{}' settled a coupon on {pay} but the market holds no \
                     published CPI for its period {start} to {end}",
                    self.id
                )));
            }
            let paid = Money::from_model_value(
                self.notional.amount() * period.accrual * direction.intrinsic(period.rate, strike),
                self.notional.currency(),
            )?;
            cash = cash.checked_add(PeriodCash::paid_on(
                paid,
                false,
                market,
                pay,
                base_currency,
            )?)?;
        }
        Ok(Some(cash))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl InflationCapFloor {
    /// Project the undiscounted forward-measure cashflow schedule under an
    /// explicit valuation `model` (`ModelKey::Black76` or `ModelKey::Normal`).
    ///
    /// # Arguments
    ///
    /// * `curves` - Market context with discount curve, inflation index/curve, and vol surface.
    /// * `as_of` - Effective valuation date.
    /// * `model` - Selected pricing model (`Black76` for lognormal or `Normal` for Bachelier).
    ///
    /// # Errors
    ///
    /// Returns a validation error for unsupported models or invalid inputs.
    pub fn raw_cashflow_schedule_for_model(
        &self,
        curves: &MarketContext,
        as_of: Date,
        model: ModelKey,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
        use finstack_quant_valuations_core::instruments::Instrument;

        self.validate_for_pricing()?;
        let convention = match model {
            ModelKey::Black76 => VolatilityConvention::Lognormal,
            ModelKey::Normal => VolatilityConvention::Normal,
            _ => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "InflationCapFloor '{}' does not support cashflow schedule for model {model}",
                    self.id
                )));
            }
        };
        let disc = curves.get_discounting(self.discount_curve_id.as_str())?;
        let strike = self.strike_f64();
        let mut flows = Vec::new();
        for (start, end, pay) in self.schedule()? {
            if pay <= as_of {
                continue;
            }
            let period = self.yoy_rate(curves, as_of, start, end)?;
            let is_known = period.cpi_start.is_known && period.cpi_end.is_known;
            let lagged_end = self.lagged_fixing_date(curves, end)?;
            let t_fix = if is_known {
                0.0
            } else {
                let expiry = match self.volatility_expiry {
                    InflationVolatilityExpiry::ReferenceDate => lagged_end,
                    InflationVolatilityExpiry::PublicationDate => {
                        let mut last_pub = as_of;
                        for anchor in [&period.cpi_start, &period.cpi_end] {
                            if !anchor.is_known {
                                let pub_date = anchor.publication_date.ok_or_else(|| {
                                    finstack_quant_core::Error::Validation(
                                        "publication-date inflation volatility requires explicit publication dates for every unpublished CPI anchor".into(),
                                    )
                                })?;
                                last_pub = last_pub.max(pub_date);
                            }
                        }
                        last_pub
                    }
                };
                let time = DayCount::Act365F.signed_year_fraction(
                    as_of,
                    expiry,
                    DayCountContext::default(),
                )?;
                if time <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "CPI is still unpublished after the configured volatility expiry; supply a publication-expiry quote surface and select publication_date".into(),
                    ));
                }
                time
            };
            if model == ModelKey::Normal {
                let cpi_ratio_floor = 1.0 + period.accrual * strike;
                if !cpi_ratio_floor.is_finite() || cpi_ratio_floor <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "InflationCapFloor '{}' Normal model requires 1 + A*K > 0 (positive CPI bound), got A={}, K={strike}",
                        self.id, period.accrual
                    )));
                }
            }
            let quote = if t_fix > 0.0 {
                resolve_volatility(
                    &self.instrument_pricing_overrides.market_quotes,
                    curves,
                    self.vol_surface_id.as_str(),
                    VolatilityRequest {
                        expiry: t_fix,
                        tenor: None,
                        strike,
                        convention: crate::vol_resolution::QuoteSelection::Exact(convention),
                        clamp: false,
                        required_cube_clock: None,
                    },
                )?
            } else {
                ResolvedVolatility {
                    sigma: 0.0,
                    convention: VolatilityConvention::Normal,
                }
            };
            let df = disc.as_ref().df_between_dates(as_of, pay)?;
            let pv = price_caplet_quote_raw(
                CapletFloorletInputs {
                    is_cap: self.rate_option_type.is_cap(),
                    notional: self.notional.amount(),
                    strike,
                    forward: period.rate,
                    discount_factor: df,
                    sigma: quote.sigma,
                    time_to_fixing: t_fix,
                    accrual_year_fraction: period.accrual,
                },
                quote,
            )?;
            let expected_payoff = if df > 0.0 { pv / df } else { 0.0 };
            flows.push(
                CashFlowParams::new(
                    pay,
                    Some(lagged_end),
                    Money::from_model_value(expected_payoff, self.notional.currency())?,
                    CFKind::Floating,
                    period.accrual,
                    Some(period.rate),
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

impl finstack_quant_cashflows::CashflowScheduleSource for InflationCapFloor {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_valuations_core::instruments::Instrument;
        self.raw_cashflow_schedule_for_model(curves, as_of, self.default_model())
    }
}
