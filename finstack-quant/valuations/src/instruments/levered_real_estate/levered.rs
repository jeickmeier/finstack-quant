//! Levered real estate equity instrument.
//!
//! This instrument composes an unlevered [`RealEstateAsset`] with term-loan,
//! bond, revolving-credit, or repo financing to provide:
//! - Equity value as `Asset PV - Financing PV`
//! - Levered deal-style metrics (IRR, MOIC, DSCR, LTV)

use super::levered_pricer;
use crate::impl_instrument_base;
use crate::instruments::Instrument;
use crate::instruments::fixed_income::bond::Bond;
use crate::instruments::fixed_income::revolving_credit::RevolvingCredit;
use crate::instruments::fixed_income::term_loan::TermLoan;
use crate::instruments::rates::repo::Repo;
use crate::pricer::InstrumentType;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations_equity::real_estate::RealEstateAsset;

/// Financing instruments supported by levered real-estate valuation and metrics.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(
    rename_all = "snake_case",
    tag = "type",
    content = "spec",
    deny_unknown_fields
)]
pub enum RealEstateFinancing {
    /// Fixed- or floating-rate bond financing.
    Bond(Bond),
    /// Institutional term-loan financing.
    TermLoan(TermLoan),
    /// Revolving-credit financing.
    RevolvingCredit(RevolvingCredit),
    /// Repurchase-agreement financing.
    Repo(Repo),
}

impl RealEstateFinancing {
    pub(crate) fn as_instrument(&self) -> &dyn Instrument {
        match self {
            Self::Bond(instrument) => instrument,
            Self::TermLoan(instrument) => instrument,
            Self::RevolvingCredit(instrument) => instrument,
            Self::Repo(instrument) => instrument,
        }
    }

    pub(crate) fn currency(&self) -> Currency {
        match self {
            Self::Bond(instrument) => instrument.notional.currency(),
            Self::TermLoan(instrument) => instrument.currency,
            Self::RevolvingCredit(instrument) => instrument.commitment.currency(),
            Self::Repo(instrument) => instrument.cash_amount.currency(),
        }
    }
}

/// Levered real estate equity = unlevered asset + financing.
///
/// Value convention:
/// - `PV_equity = PV_asset - PV_financing` (financing valued from lender perspective).
///
/// Return/coverage metrics are computed from a simplified equity cashflow schedule:
/// - Initial outflow: `-(purchase_price + Σ acquisition_costs)` at `as_of`
/// - Financing funding legs on/after `as_of` are included as equity inflows
/// - Interim equity CFs: `(NOI - CapEx) - debt_service_cash`
/// - Exit: `(sale_proceeds - financing_payoff)` at the asset horizon (`asset.sale_date`, else the last NOI date)
///
/// Carry and theta on an existing holding follow the marked asset less its
/// financing. They exclude the hypothetical acquisition used to compute IRR
/// and respect each component's settlement dates.
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct LeveredRealEstateEquity {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Currency (must match asset currency; financing PV is validated at valuation time).
    pub currency: Currency,
    /// Underlying unlevered asset.
    pub asset: RealEstateAsset,
    /// Supported borrower liabilities, valued from the lender perspective and
    /// netted from asset PV.
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub financing: Vec<RealEstateFinancing>,
    /// Instrument-owned pricing inputs.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "crate::instruments::pricing_overrides::InstrumentPricingOverrides::is_empty"
    )]
    pub instrument_pricing_overrides:
        crate::instruments::pricing_overrides::InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "crate::instruments::pricing_overrides::MetricPricingOverrides::is_empty"
    )]
    pub metric_pricing_overrides: crate::instruments::pricing_overrides::MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "crate::instruments::pricing_overrides::ScenarioPricingOverrides::is_empty"
    )]
    pub scenario_pricing_overrides: crate::instruments::pricing_overrides::ScenarioPricingOverrides,

    /// Attributes for tagging and scenarios.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

impl LeveredRealEstateEquity {
    fn validate(&self) -> finstack_quant_core::Result<()> {
        self.asset.validate_for_pricing()?;
        if self.currency != self.asset.currency {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: self.asset.currency,
                actual: self.currency,
            });
        }
        for financing in &self.financing {
            financing.as_instrument().validate_for_pricing()?;
        }
        Ok(())
    }

    /// Create a representative levered office property example.
    ///
    /// Uses [`RealEstateAsset::example()`] as the underlying asset with no
    /// embedded financing for simplicity.
    pub fn example() -> finstack_quant_core::Result<Self> {
        let asset = RealEstateAsset::example()?;
        Self::builder()
            .id(InstrumentId::new("RE-LEVERED-OFFICE"))
            .currency(Currency::USD)
            .asset(asset)
            .attributes(Attributes::default())
            .build()
    }

    /// Convenience: compute financing payoff amount at exit (absolute amount).
    pub fn financing_payoff_at_exit(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.validate()?;
        levered_pricer::financing_payoff_at_exit(self, market, as_of)
    }

    pub(crate) fn irr_day_count(&self) -> DayCount {
        self.asset.day_count
    }
}

/// Terms for sizing and sculpting a [`TermLoan`] against a [`RealEstateAsset`]'s
/// forecast unlevered cashflows (`NOI - CapEx`).
#[derive(Clone, Debug)]
pub struct RealEstateDebtSculptParams {
    /// Identifier assigned to the sculpted [`TermLoan`].
    pub loan_id: InstrumentId,
    /// Loan origination date.
    pub issue_date: Date,
    /// Loan maturity date.
    pub maturity: Date,
    /// Target DSCR profile (constant or stepped by date).
    pub target_dscr: finstack_quant_cashflows::sculpting::TargetDscrSpec,
    /// Loan coupon specification (fixed or floating).
    pub rate: finstack_quant_cashflows::builder::RateSpec,
    /// Coupon payment schedule conventions.
    pub schedule: finstack_quant_cashflows::builder::ScheduleParams,
    /// Discount curve identifier for pricing the sculpted loan.
    pub discount_curve_id: finstack_quant_core::types::CurveId,
    /// Optional credit curve identifier for pricing the sculpted loan.
    pub credit_curve_id: Option<finstack_quant_core::types::CurveId>,
    /// Quote compounding basis for yield/DM reporting on the sculpted loan.
    pub quote_compounding: finstack_quant_core::math::Compounding,
    /// Annual yield basis (`Act360` or `Act365F`) on the sculpted loan.
    pub yield_basis: finstack_quant_valuations_core::metrics::returns::YieldBasis,
    /// Optional maximum loan-to-value cap (`max_ltv * asset.purchase_price`) applied
    /// as `max_debt` when `asset.purchase_price` is set.
    pub max_ltv: Option<f64>,
    /// Optional additional sculpting constraints (grace period, balloon, max debt, LLCR).
    pub constraints: finstack_quant_cashflows::sculpting::SculptingConstraints,
    /// Recurring balance-based fee in basis points per annum (defaults to 0).
    pub periodic_fee_bp: rust_decimal::Decimal,
}

/// Sculpt and construct a validated [`TermLoan`] sized against a
/// [`RealEstateAsset`]'s unlevered cashflows (`NOI - CapEx`).
///
/// Feeds the asset's projected unlevered cashflows over `(issue_date, maturity]`
/// into [`finstack_quant_cashflows::sculpting::sculpt_debt`] (using
/// [`CfadsAlignment::AggregateByPeriod`](finstack_quant_cashflows::sculpting::CfadsAlignment::AggregateByPeriod)
/// so annual or irregular NOI entries align cleanly with debt periods) and
/// returns both the constructed [`TermLoan`] and the full
/// [`SculptedDebtResult`](finstack_quant_cashflows::sculpting::SculptedDebtResult).
///
/// # Arguments
///
/// * `asset` - Unlevered real estate asset supplying `NOI - CapEx` cashflows and optional `purchase_price`.
/// * `params` - Loan rate, schedule, target DSCR, optional `max_ltv`, and sculpting constraints.
/// * `as_of` - Valuation / observation cutoff date for unlevered flows and floating-rate projection.
/// * `market` - Market context supplying forward and discount curves.
///
/// # Errors
///
/// Returns a validation error if the asset fails pricing validation, `max_ltv`
/// is non-positive or missing `purchase_price`, sculpting fails, or the
/// resulting [`TermLoan`] fails validation.
pub fn sculpt_term_loan_from_real_estate(
    asset: &RealEstateAsset,
    params: &RealEstateDebtSculptParams,
    as_of: Date,
    market: &MarketContext,
) -> finstack_quant_core::Result<(
    TermLoan,
    finstack_quant_cashflows::sculpting::SculptedDebtResult,
)> {
    asset.validate_for_pricing()?;
    let mut constraints = params.constraints.clone();
    if let Some(max_ltv) = params.max_ltv {
        if !max_ltv.is_finite() || max_ltv <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "sculpt_term_loan_from_real_estate: max_ltv must be finite and positive; got {max_ltv}"
            )));
        }
        let purchase_price = asset.purchase_price.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "sculpt_term_loan_from_real_estate: max_ltv requires asset.purchase_price".into(),
            )
        })?;
        let ltv_cap = Money::new(purchase_price.amount() * max_ltv, asset.currency)?;
        constraints.max_debt = Some(match constraints.max_debt {
            Some(existing) if existing.amount() < ltv_cap.amount() => existing,
            _ => ltv_cap,
        });
    }

    let raw_flows =
        finstack_quant_valuations_equity::real_estate::pricer::unlevered_flows(asset, as_of)?;
    let cfads: Vec<(Date, Money)> = raw_flows
        .into_iter()
        .filter(|(d, _)| *d > params.issue_date && *d <= params.maturity)
        .map(|(d, amt)| Money::from_model_value(amt, asset.currency).map(|m| (d, m)))
        .collect::<finstack_quant_core::Result<Vec<_>>>()?;

    let request = finstack_quant_cashflows::sculpting::SculptingRequest {
        issue_date: params.issue_date,
        maturity: params.maturity,
        currency: asset.currency,
        cfads,
        cfads_alignment: finstack_quant_cashflows::sculpting::CfadsAlignment::AggregateByPeriod,
        target_dscr: params.target_dscr.clone(),
        rate: params.rate.clone(),
        schedule: params.schedule.clone(),
        periodic_fee_bp: params.periodic_fee_bp,
        constraints,
        as_of: Some(as_of),
    };
    let sculpted = finstack_quant_cashflows::sculpting::sculpt_debt(&request, Some(market))?;

    let loan = TermLoan::builder()
        .id(params.loan_id.clone())
        .currency(asset.currency)
        .notional_limit(sculpted.sized_principal)
        .issue_date(params.issue_date)
        .maturity(params.maturity)
        .rate(params.rate.clone())
        .frequency(params.schedule.get_frequency())
        .quote_compounding(params.quote_compounding)
        .day_count(params.schedule.get_day_count())
        .yield_basis(params.yield_basis)
        .business_day_convention(params.schedule.get_business_day_convention())
        .calendar_id_opt(params.schedule.get_calendar_id().cloned())
        .stub(params.schedule.get_stub())
        .discount_curve_id(params.discount_curve_id.clone())
        .credit_curve_id_opt(params.credit_curve_id.clone())
        .amortization(sculpted.amortization.clone())
        .coupon_type(finstack_quant_cashflows::builder::CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .oid_eir_opt(None)
        .call_schedule_opt(None)
        .attributes(Attributes::new())
        .build()?;
    Ok((loan, sculpted))
}

impl Instrument for LeveredRealEstateEquity {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }

    fn period_cash_components(&self) -> Vec<(&dyn Instrument, f64)> {
        // The asset and debt can settle on different sides of the same date.
        // Keep each lender's principal and income classifications intact.
        std::iter::once((&self.asset as &dyn Instrument, 1.0))
            .chain(
                self.financing
                    .iter()
                    .map(|debt| (debt.as_instrument(), -1.0)),
            )
            .collect()
    }

    impl_instrument_base!(
        InstrumentType::LeveredRealEstateEquity,
        crate::pricer::STANDARD
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn default_model(&self) -> crate::pricer::ModelKey {
        crate::pricer::ModelKey::Discounting
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<crate::instruments::MarketDependencies> {
        let mut deps = self.asset.market_dependencies()?;
        for financing in &self.financing {
            deps.merge(financing.as_instrument().market_dependencies()?);
        }
        Ok(deps)
    }

    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        levered_pricer::compute_pv(self, market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        Ok((
            levered_pricer::compute_pv_raw(self, market, as_of)?,
            self.currency,
        ))
    }

    crate::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for LeveredRealEstateEquity {
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let flows = levered_pricer::equity_cashflows(self, market, as_of)?
            .into_iter()
            .map(|(date, amount)| {
                Money::from_model_value(amount, self.currency).map(|money| (date, money))
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;

        finstack_quant_cashflows::schedule_from_dated_flows(
            flows,
            finstack_quant_core::cashflow::CFKind::Fixed,
            None,
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_valuations_equity::real_estate::RealEstateValuationMethod;

    #[test]
    fn levered_real_estate_cashflow_schedule_emits_projected_equity_flows() {
        let as_of =
            Date::from_calendar_date(2025, time::Month::January, 1).expect("valid as_of date");
        let noi1 = Date::from_calendar_date(2026, time::Month::January, 1).expect("valid noi date");
        let noi2 = Date::from_calendar_date(2027, time::Month::January, 1).expect("valid noi date");

        let asset = RealEstateAsset::builder()
            .id(InstrumentId::new("RE-LEVERED-ASSET"))
            .currency(Currency::USD)
            .valuation_method(RealEstateValuationMethod::Dcf)
            .noi_schedule(vec![(noi1, 100.0), (noi2, 100.0)])
            .purchase_price_opt(Some(Money::from((1_000_i64, Currency::USD))))
            .sale_price_opt(Some(Money::from((1_100_i64, Currency::USD))))
            .discount_rate_opt(Some(0.10))
            .day_count(DayCount::Act365F)
            .attributes(Default::default())
            .build()
            .expect("asset should build");

        let equity = LeveredRealEstateEquity::builder()
            .id(InstrumentId::new("RE-LEVERED"))
            .currency(Currency::USD)
            .asset(asset)
            .attributes(Default::default())
            .build()
            .expect("levered equity should build");

        let schedule = equity
            .cashflow_schedule(&MarketContext::new(), as_of)
            .expect("levered schedule");

        assert_eq!(
            schedule.get_meta().representation,
            finstack_quant_cashflows::builder::CashflowRepresentation::Projected
        );
        assert_eq!(
            schedule
                .get_flows()
                .first()
                .expect("initial flow")
                .get_date(),
            as_of
        );
        assert!(
            schedule
                .get_flows()
                .first()
                .expect("initial flow")
                .get_amount()
                .amount()
                < 0.0
        );
        assert!(
            schedule
                .get_flows()
                .last()
                .expect("exit flow")
                .get_amount()
                .amount()
                > 0.0
        );
    }

    #[test]
    fn levered_real_estate_rejects_cross_currency_financing_in_schedules_payoff_and_metrics() {
        use crate::metrics::{MetricContext, MetricId};
        use finstack_quant_core::Error;
        use finstack_quant_core::dates::StubKind;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
        use finstack_quant_core::types::Rate;
        use std::sync::Arc;

        let as_of =
            Date::from_calendar_date(2025, time::Month::January, 1).expect("valid as_of date");
        let noi1 = Date::from_calendar_date(2026, time::Month::January, 1).expect("valid noi date");
        let noi2 = Date::from_calendar_date(2027, time::Month::January, 1).expect("valid noi date");

        let asset = RealEstateAsset::builder()
            .id(InstrumentId::new("RE-USD-ASSET"))
            .currency(Currency::USD)
            .valuation_method(RealEstateValuationMethod::Dcf)
            .noi_schedule(vec![(noi1, 120.0), (noi2, 120.0)])
            .purchase_price_opt(Some(Money::from((1_000_i64, Currency::USD))))
            .sale_price_opt(Some(Money::from((1_100_i64, Currency::USD))))
            .discount_rate_opt(Some(0.10))
            .day_count(DayCount::Act365F)
            .attributes(Default::default())
            .build()
            .expect("asset should build");

        let eur_bond = {
    let __issue = as_of;
    let __maturity = noi2;
    let __rate: finstack_quant_core::types::Rate = Rate::from_percent(5.0).expect("valid coupon rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::None,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::instruments::fixed_income::bond::Bond::builder()
            .id("EUR-FIN-BOND".into())
            .notional(Money::from((600_i64, Currency::EUR)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("EUR-OIS".into())
            .settlement_convention(crate::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("EUR bond should build");

        let equity = LeveredRealEstateEquity::builder()
            .id(InstrumentId::new("RE-USD-EQUITY"))
            .currency(Currency::USD)
            .asset(asset)
            .financing(vec![RealEstateFinancing::Bond(eur_bond)])
            .attributes(Default::default())
            .build()
            .expect("levered equity should build");

        let eur_curve = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.818_730_753_077_981_8)])
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::MonotoneConvex)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("EUR discount curve should build");
        let market = MarketContext::new()
            .insert(eur_curve)
            .expect("insert EUR curve");

        let assert_usd_eur_mismatch = |err: &Error, label: &str| {
            assert!(
                matches!(
                    err,
                    Error::CurrencyMismatch {
                        expected: Currency::USD,
                        actual: Currency::EUR,
                    }
                ),
                "{label}: expected CurrencyMismatch {{ expected: USD, actual: EUR }}, got {err:?}"
            );
        };

        let pv_err = equity
            .value(&market, as_of)
            .expect_err("PV must reject EUR financing on USD equity");
        assert_usd_eur_mismatch(&pv_err, "value");

        let eq_cf_err = levered_pricer::equity_cashflows(&equity, &market, as_of)
            .expect_err("equity_cashflows must reject EUR financing on USD equity");
        assert_usd_eur_mismatch(&eq_cf_err, "equity_cashflows");

        let sched_err = equity
            .cashflow_schedule(&market, as_of)
            .expect_err("cashflow_schedule must reject EUR financing on USD equity");
        assert_usd_eur_mismatch(&sched_err, "cashflow_schedule");

        let payoff_err = equity
            .financing_payoff_at_exit(&market, as_of)
            .expect_err("financing_payoff_at_exit must reject EUR financing on USD equity");
        assert_usd_eur_mismatch(&payoff_err, "financing_payoff_at_exit");

        let registry = crate::pricer::STANDARD.metrics();
        for metric_name in [
            "real_estate::dscr_min",
            "real_estate::ltv_at_origination",
            "real_estate::discount_rate01",
        ] {
            let mut ctx = MetricContext::new(
                Arc::new(equity.clone()),
                Arc::new(market.clone()),
                as_of,
                Money::from((0_i64, Currency::USD)),
                MetricContext::default_config(),
            );
            let err = registry
                .compute(&[MetricId::custom(metric_name)], &mut ctx)
                .expect_err("metric must reject EUR financing on USD equity");
            match err {
                Error::MetricCalculationFailed { cause, .. } => {
                    assert_usd_eur_mismatch(cause.as_ref(), metric_name);
                }
                other => panic!(
                    "{metric_name}: expected MetricCalculationFailed wrapping CurrencyMismatch, got {other:?}"
                ),
            }
        }

        let mut cap_rate_equity = equity;
        cap_rate_equity.asset.sale_price = None;
        cap_rate_equity.asset.terminal_cap_rate = Some(0.06);
        finstack_quant_valuations_equity::real_estate::metrics::ensure_cap_rate01_applicable(
            &cap_rate_equity.asset,
        )
        .expect("cap_rate01 fixture must be applicable");
        let mut ctx = MetricContext::new(
            Arc::new(cap_rate_equity),
            Arc::new(market),
            as_of,
            Money::from((0_i64, Currency::USD)),
            MetricContext::default_config(),
        );
        let err = registry
            .compute(&[MetricId::custom("real_estate::cap_rate01")], &mut ctx)
            .expect_err("cap_rate01 must reject EUR financing on USD equity");
        match err {
            Error::MetricCalculationFailed { cause, .. } => {
                assert_usd_eur_mismatch(cause.as_ref(), "real_estate::cap_rate01");
            }
            other => panic!(
                "real_estate::cap_rate01: expected MetricCalculationFailed wrapping CurrencyMismatch, got {other:?}"
            ),
        }
    }

    #[test]
    fn sculpt_term_loan_from_real_estate_satisfies_target_dscr_and_max_ltv() {
        use crate::metrics::MetricId;
        use finstack_quant_cashflows::builder::{RateSpec, ScheduleParams};
        use finstack_quant_cashflows::sculpting::{SculptingConstraints, TargetDscrSpec};
        use finstack_quant_core::dates::{BusinessDayConvention, StubKind, Tenor};
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::math::Compounding;
        use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
        use finstack_quant_core::types::CurveId;
        use finstack_quant_valuations_core::metrics::MetricContext;
        use finstack_quant_valuations_core::metrics::returns::YieldBasis;
        use std::sync::Arc;
        use time::macros::date;

        let as_of = date!(2025 - 01 - 01);
        let maturity = date!(2028 - 01 - 01);
        let mut asset = RealEstateAsset::example().expect("example asset");
        asset.purchase_price = Some(Money::from((10_000_000_i64, Currency::USD)));
        asset.sale_date = Some(maturity);
        asset.noi_schedule = vec![
            (date!(2026 - 01 - 01), 1_200_000.0),
            (date!(2027 - 01 - 01), 1_300_000.0),
            (date!(2028 - 01 - 01), 1_400_000.0),
        ];
        asset.capex_schedule = None;
        asset.valuation_method = RealEstateValuationMethod::Dcf;

        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.818_730_753_077_981_8)])
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::MonotoneConvex)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("disc");
        let market = MarketContext::new().insert(disc).expect("market");

        let params = RealEstateDebtSculptParams {
            loan_id: InstrumentId::new("RE-SCULPTED-TL"),
            issue_date: as_of,
            maturity,
            target_dscr: TargetDscrSpec::Constant { dscr: 1.35 },
            rate: RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(6, 2),
            },
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
            discount_curve_id: CurveId::new("USD-OIS"),
            credit_curve_id: None,
            quote_compounding: Compounding::Periodic(std::num::NonZeroU32::MIN),
            yield_basis: YieldBasis::Act365F,
            max_ltv: Some(0.65),
            constraints: SculptingConstraints::default(),
            periodic_fee_bp: rust_decimal::Decimal::ZERO,
        };

        let (loan, sculpted) = sculpt_term_loan_from_real_estate(&asset, &params, as_of, &market)
            .expect("sculpted RE loan");
        assert!(loan.notional_limit.amount() <= 6_500_000.0 + 1e-6);
        assert!(sculpted.min_dscr >= 1.35 - 1e-5);

        let equity = LeveredRealEstateEquity::builder()
            .id(InstrumentId::new("RE-SCULPTED-EQ"))
            .currency(Currency::USD)
            .asset(asset)
            .financing(vec![RealEstateFinancing::TermLoan(loan)])
            .attributes(Default::default())
            .build()
            .expect("levered equity");

        let registry = crate::pricer::STANDARD.metrics();
        let mut ctx = MetricContext::new(
            Arc::new(equity),
            Arc::new(market),
            as_of,
            Money::from((0_i64, Currency::USD)),
            MetricContext::default_config(),
        );
        let computed = registry
            .compute(&[MetricId::custom("real_estate::dscr_min")], &mut ctx)
            .expect("dscr_min");
        let dscr_min = *computed
            .get(&MetricId::custom("real_estate::dscr_min"))
            .expect("dscr_min value");
        assert!(dscr_min >= 1.35 - 1e-4, "expected >= 1.35x, got {dscr_min}");
    }
}
