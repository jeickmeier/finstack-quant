//! CS01 calculator and implied hazard spread solver for convertible bonds.
//!
//! With an issuer hazard curve, parallel and bucketed CS01 delegate to the
//! canonical quote-recalibration service. Without `credit_curve_id`, CS01 is
//! unavailable rather than substituting a synthetic zero-hazard curve (Rec 03).
//!
//! [`implied_hazard_spread`] solves for the constant flat hazard rate matching
//! the bond's quoted clean price.
//!
//! [canonical]: finstack_quant_valuations_core::metrics::sensitivities::cs01

use crate::convertible::ConvertibleBond;
use crate::convertible::pricing::{ConvertibleModel, price_convertible_bond_with_model};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Solve the constant flat hazard rate (decimal annual intensity) matching a
/// convertible bond's quoted clean price on `model` (Rec 03).
///
/// Requires `quoted_clean_price_pct` and an explicit `recovery_rate` in `[0, 1]`.
///
/// # Arguments
///
/// * `bond` - Convertible bond with `quoted_clean_price_pct` and `recovery_rate`.
/// * `market` - Market context with discount curve, spot, vol, and dividend inputs.
/// * `as_of` - Valuation date strictly before maturity.
/// * `model` - Convertible pricing model (`Tree` or `TsiveriotisFernandes`).
pub fn implied_hazard_spread(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    model: ConvertibleModel,
) -> Result<f64> {
    let Some(target_dirty) = super::quoted_dirty_target(bond, market, as_of)? else {
        return Err(Error::Validation(format!(
            "Convertible '{}': implied hazard spread is undefined on or after maturity ({})",
            bond.id, bond.maturity
        )));
    };
    let recovery = bond.recovery_rate.ok_or_else(|| {
        Error::Validation(format!(
            "Convertible '{}': explicit recovery_rate is required for implied_hazard_spread",
            bond.id
        ))
    })?;
    if !recovery.is_finite() || !(0.0..=1.0).contains(&recovery) {
        return Err(Error::Validation(format!(
            "Convertible '{}': recovery_rate must be in [0, 1], got {recovery}",
            bond.id
        )));
    }
    let rf_curve = market.get_discount(bond.discount_curve_id.as_str())?;
    let curve_id = CurveId::new(format!("{}::implied-hazard", bond.id.as_str()));
    let maturity_t = rf_curve.time_between_dates(as_of, bond.maturity)?.max(1.0);

    let evaluate = |hazard: f64| -> Result<f64> {
        let curve = HazardCurve::builder(curve_id.clone())
            .base_date(rf_curve.base_date())
            .day_count(rf_curve.day_count())
            .recovery_rate(recovery)
            .knots([(0.01, hazard), (maturity_t, hazard)])
            .build()?;
        let mut trial = bond.clone();
        trial.credit_curve_id = Some(curve_id.clone());
        trial.recovery_rate = Some(recovery);
        let trial_market = market.clone().insert(curve)?;
        let price = price_convertible_bond_with_model(&trial, &trial_market, as_of, model)?;
        let dirty = crate::convertible::pricing::settlement_dirty_price(
            &trial,
            &trial_market,
            as_of,
            price.amount(),
            model,
        )?;
        Ok((dirty - target_dirty) / bond.notional.amount())
    };

    let lo = 0.0;
    let hi = 2.0;
    let f_lo = evaluate(lo)?;
    if f_lo.abs() <= 1e-9 {
        return Ok(lo);
    }
    let f_hi = evaluate(hi)?;
    if f_hi.abs() <= 1e-9 {
        return Ok(hi);
    }
    if f_lo.signum() == f_hi.signum() {
        return Err(Error::Validation(format!(
            "Convertible '{}': clean-price quote is not bracketed for hazard intensity in [{lo}, {hi}]; residuals per unit notional are {f_lo} and {f_hi}",
            bond.id
        )));
    }
    let hazard = BrentSolver::new(1e-10, 100)?.solve_in_bracket(evaluate, lo, hi)?;
    let residual = evaluate(hazard)?;
    if !residual.is_finite() || residual.abs() > 1e-8 {
        return Err(Error::Validation(format!(
            "Convertible '{}': implied hazard spread {hazard} failed repricing residual check: {residual}",
            bond.id
        )));
    }
    Ok(hazard)
}

/// CS01 calculator for convertible bonds.
pub(crate) struct Cs01Calculator;

impl MetricCalculator for Cs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bond: &ConvertibleBond = context.instrument_as()?;
        if bond.credit_curve_id.is_none() {
            return Err(Error::Validation(format!(
                "Convertible '{}': explicit credit_curve_id is required for CS01 \
                 (no synthetic zero-hazard fallback; use implied_hazard_spread for quote inversion)",
                bond.id
            )));
        }
        finstack_quant_valuations_core::metrics::sensitivities::cs01::GenericParallelCs01
            .calculate(context)
    }
}

/// Key-rate (bucketed) CS01 calculator for convertible bonds.
pub(crate) struct BucketedCs01Calculator;

impl MetricCalculator for BucketedCs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bond: &ConvertibleBond = context.instrument_as()?;
        if bond.credit_curve_id.is_none() {
            return Err(Error::Validation(format!(
                "Convertible '{}': explicit credit_curve_id is required for bucketed CS01 \
                 (no synthetic zero-hazard fallback)",
                bond.id
            )));
        }
        finstack_quant_valuations_core::metrics::sensitivities::cs01::GenericBucketedCs01
            .calculate(context)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::convertible::ConvertibleBond;
    use crate::convertible::pricing::ConvertibleModel;
    use crate::{AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment};
    use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use time::Month;

    fn make_bond_without_credit_curve() -> ConvertibleBond {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");

        let fixed_coupon = FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::semi_annual(),
                    day_count: DayCount::Act365F,
                    business_day_convention: BusinessDayConvention::Following,
                    calendar_id: Some("weekends_only".into()),
                    stub: StubKind::None,
                    grid: finstack_quant_core::dates::GridMode::Natural,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )
            .expect("valid schedule conventions"),
        };

        ConvertibleBond {
            id: "TEST_CB_CS01".to_string().into(),
            notional: Money::from((1000_i64, Currency::USD)),
            issue_date: issue,
            maturity,
            quote_compounding: finstack_quant_core::math::Compounding::SEMI_ANNUAL,
            discount_curve_id: "USD-OIS".into(),
            credit_curve_id: None,
            settlement_days: None,
            recovery_rate: None,
            conversion: ConversionSpec {
                ratio: Some(10.0),
                price: None,
                policy: ConversionPolicy::Voluntary,
                anti_dilution: AntiDilutionPolicy::None,
                dividend_adjustment: DividendAdjustment::None,
                dilution_events: Vec::new(),
            },
            spot_id: "AAPL".into(),
            vol_surface_id: "AAPL-VOL".into(),
            div_yield_id: Some("AAPL-DIVYIELD".into()),
            call_put: None,
            soft_call_trigger: None,
            resolved_settlement: None,
            cashflow_spec: crate::bond::CashflowSpec::Fixed(fixed_coupon),
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
        }
    }

    fn make_context(bond: ConvertibleBond, as_of: Date) -> MetricContext {
        let discount_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (10.0, 0.90)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");

        let market = finstack_quant_core::market_data::context::MarketContext::new()
            .insert(discount_curve)
            .expect("insert market curve")
            .insert_price("AAPL", MarketScalar::unitless(50.0).expect("valid scalar"))
            .insert_price(
                "AAPL-VOL",
                MarketScalar::unitless(0.25).expect("valid scalar"),
            )
            .insert_price(
                "AAPL-DIVYIELD",
                MarketScalar::unitless(0.0).expect("valid scalar"),
            );

        let instrument: Arc<dyn Instrument> = Arc::new(bond);
        let base_value = instrument.value(&market, as_of).expect("base value");
        MetricContext::new(
            instrument,
            Arc::new(market),
            as_of,
            base_value,
            Arc::new(FinstackConfig::default()),
        )
    }

    #[test]
    fn cs01_and_bucketed_cs01_reject_missing_credit_curve() {
        let as_of = Date::from_calendar_date(2025, Month::June, 2).expect("valid date");
        let mut ctx = make_context(make_bond_without_credit_curve(), as_of);
        let err = super::Cs01Calculator
            .calculate(&mut ctx)
            .expect_err("missing credit_curve_id must error");
        assert!(err.to_string().contains("credit_curve_id"), "{err}");

        let err = super::BucketedCs01Calculator
            .calculate(&mut ctx)
            .expect_err("missing credit_curve_id must error");
        assert!(err.to_string().contains("credit_curve_id"), "{err}");
    }

    /// Independent closed-form TF pin (zero circularity, ADR 0039):
    /// 1-year zero-coupon deep-OTM convertible (spot=0.001, ratio=10 -> parity 0.01),
    /// flat continuous r = -ln(0.96) over 365/365 ACT/365F days, recovery R = 0.40,
    /// hazard h = 0.035 -> spread = h*(1-R) = 0.021.
    /// Closed-form TF dirty price = 1000 * exp(-(r + 0.021)*1.0) = 940.050205986681
    /// (clean = 94.005020598668%).
    #[test]
    fn implied_hazard_spread_recovers_closed_form_zero_coupon_hazard() {
        let as_of = Date::from_calendar_date(2025, Month::June, 2).expect("valid date");
        let maturity = Date::from_calendar_date(2026, Month::June, 2).expect("valid date");
        let mut bond = make_bond_without_credit_curve();
        bond.issue_date = as_of;
        bond.maturity = maturity;
        bond.recovery_rate = Some(0.40);
        bond.cashflow_spec = crate::bond::CashflowSpec::Fixed(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: rust_decimal::Decimal::ZERO,
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::annual(),
                    day_count: DayCount::Act365F,
                    business_day_convention: BusinessDayConvention::Unadjusted,
                    calendar_id: Some("weekends_only".into()),
                    stub: StubKind::None,
                    grid: finstack_quant_core::dates::GridMode::Natural,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )
            .expect("schedule"),
        });
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(94.005_020_598_668);

        let discount_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.96)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .day_count(DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");
        let market = finstack_quant_core::market_data::context::MarketContext::new()
            .insert(discount_curve)
            .expect("disc")
            .insert_price("AAPL", MarketScalar::unitless(0.001).expect("spot"))
            .insert_price("AAPL-VOL", MarketScalar::unitless(0.25).expect("vol"))
            .insert_price("AAPL-DIVYIELD", MarketScalar::unitless(0.0).expect("div"));

        let solved = super::implied_hazard_spread(
            &bond,
            &market,
            as_of,
            ConvertibleModel::TsiveriotisFernandes,
        )
        .expect("implied hazard spread");
        assert!(
            (solved - 0.035).abs() < 1e-6,
            "solved={solved}, expected=0.035"
        );
    }
}
