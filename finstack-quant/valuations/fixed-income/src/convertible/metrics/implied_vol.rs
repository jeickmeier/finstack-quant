//! Implied volatility calculator for convertible bonds.
//!
//! Solves for the equity volatility that makes the tree-based model price
//! equal the market-quoted clean price. This is the convertible bond analog
//! of implied volatility for equity options.
//!
//! # Dependencies
//!
//! Requires `quoted_clean_price_pct` in `bond.instrument_pricing_overrides.market_quotes`.
//!
//! # Units
//!
//! Returned as a decimal fraction (e.g., 0.25 = 25% volatility).

use crate::convertible::ConvertibleBond;
use crate::convertible::pricing::settlement_dirty_price;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

pub(crate) struct ImpliedVolCalculator;

impl MetricCalculator for ImpliedVolCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bond: &ConvertibleBond = context.instrument_as()?;
        let as_of = context.as_of;
        let Some(target_dirty) = super::quoted_dirty_target(bond, &context.curves, as_of)? else {
            return Err(Error::Validation(format!(
                "Convertible '{}': implied volatility is undefined on or after maturity ({})",
                bond.id, bond.maturity
            )));
        };
        if !target_dirty.is_finite() || target_dirty <= 0.0 {
            return Err(Error::Validation(
                "convertible implied volatility requires a finite positive dirty-price target"
                    .into(),
            ));
        }
        // Validate the selected pricing path before probing its numerical domain.
        // Inversion changes only the effective equity-volatility quote; every
        // evaluation retains the caller's engine, curves and contractual fixings.
        context.reprice_money(&context.curves, as_of)?;
        let evaluate = |volatility: f64| -> Result<f64> {
            let mut trial = bond.clone();
            trial
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(volatility);
            let price = context.reprice_instrument_money(&trial, &context.curves, as_of)?;
            // Price error per unit notional keeps the stopping rule independent
            // of trade scale while preserving the settlement-date quote basis.
            let residual = (settlement_dirty_price(
                &trial,
                &context.curves,
                as_of,
                price.amount(),
                super::model::selected_model(context)?,
            )? - target_dirty)
                / bond.notional.amount();
            if !residual.is_finite() {
                return Err(Error::Validation(
                    "non-finite convertible implied-volatility residual".into(),
                ));
            }
            Ok(residual)
        };

        // The CRR grid has a positive minimum admissible volatility
        // when drift is nonzero. Find that boundary before invoking Brent, so
        // its entire bracket consists of valid lattice evaluations.
        let upper = 3.0;
        let lower = admissible_lower_volatility(&evaluate, upper)?;
        let low_residual = evaluate(lower)?;
        let high_residual = evaluate(upper)?;
        if low_residual.abs() <= 1e-10 {
            return Ok(lower);
        }
        if high_residual.abs() <= 1e-10 {
            return Ok(upper);
        }
        if low_residual.signum() == high_residual.signum() {
            return Err(Error::Validation(format!(
                "convertible clean-price quote is not bracketed on the selected lattice's admissible volatility interval [{lower}, {upper}]; dirty-price residuals per unit notional are {low_residual} and {high_residual}"
            )));
        }
        let volatility = BrentSolver::new(1e-12, 100)?.solve_in_bracket(evaluate, lower, upper)?;
        let residual = evaluate(volatility)?;
        if residual.abs() > 1e-10 {
            return Err(Error::Validation(format!(
                "convertible implied volatility failed repricing: dirty-price residual per unit notional {residual}"
            )));
        }
        Ok(volatility)
    }
}

/// Locate the selected lattice's lower numerical boundary; the base pricing
/// path has already validated all non-volatility inputs. Invalid probes remain
/// outside the root solver's bracket and are never converted into prices.
fn admissible_lower_volatility(evaluate: &impl Fn(f64) -> Result<f64>, upper: f64) -> Result<f64> {
    let mut lower = 1e-8;
    let mut invalid = 0.0;
    loop {
        match evaluate(lower) {
            Ok(_) => break,
            Err(error) => {
                if lower >= upper {
                    return Err(error);
                }
                invalid = lower;
                lower = (lower * 2.0).min(upper);
            }
        }
    }
    if invalid > 0.0 {
        for _ in 0..32 {
            let middle = 0.5 * (invalid + lower);
            if evaluate(middle).is_ok() {
                lower = middle;
            } else {
                invalid = middle;
            }
        }
        // Stay strictly inside the admissible interval to avoid rounding at p=0/1.
        lower *= 1.0 + 1e-8;
        evaluate(lower)?;
    }
    Ok(lower)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::convertible::ConvertibleBond;
    use crate::{AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment};
    use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use time::Month;

    fn make_bond_with_quote(notional_usd: f64, quoted_clean_pct: f64) -> ConvertibleBond {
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

        let mut overrides = InstrumentPricingOverrides::default();
        overrides.market_quotes.quoted_clean_price_pct = Some(quoted_clean_pct);

        ConvertibleBond {
            id: "TEST_CB_IVOL".to_string().into(),
            notional: Money::new(notional_usd, Currency::USD).expect("valid money fixture"),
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
            instrument_pricing_overrides: overrides,
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
        }
    }

    fn make_market(base_date: Date) -> finstack_quant_core::market_data::context::MarketContext {
        // Identical market to the standard convertible pricer tests (notional=1000,
        // spot=150, ratio=10 → conversion value = 1500 > notional, deep ITM).
        // r ≈ 1% from knots [(0,1),(10,0.90)].  Setting div yield = r keeps
        // CRR risk-neutral probability p ≈ 0.5 at any vol (stable at vol=0.001).
        let dividend_yield = 0.010536051565782628;
        let discount_curve = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots([(0.0, 1.0), (10.0, 0.90)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("should succeed");

        finstack_quant_core::market_data::context::MarketContext::new()
            .insert(discount_curve)
            .expect("insert market curve")
            .insert_price("AAPL", MarketScalar::unitless(150.0).expect("valid scalar"))
            .insert_price(
                "AAPL-VOL",
                MarketScalar::unitless(0.25).expect("valid scalar"),
            )
            .insert_price(
                "AAPL-DIVYIELD",
                MarketScalar::unitless(dividend_yield).expect("valid scalar"),
            )
    }

    // Offline bisection on a daily NumPy CRR tree with linear DFs and
    // ACT/365F coupons, clean quote 180 per 100. The June cut has 154 days'
    // accrued at settlement and advances the PV by the two-day financing.
    #[test]
    fn implied_vol_quoted_clean_price_pct_scaled_to_notional() {
        let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let bond = make_bond_with_quote(1_000.0, 180.0);
        let vol = implied_vol(&bond, as_of);
        assert!((vol - 0.3075958731466357).abs() < 1e-9, "{vol}");
    }

    #[test]
    fn implied_vol_forward_values_to_settlement_date() {
        let mut bond = make_bond_with_quote(1_000.0, 180.0);
        bond.settlement_days = Some(2);
        let as_of = Date::from_calendar_date(2025, Month::June, 2).unwrap();
        let settle = crate::convertible::pricing::settlement_date(&bond, as_of).unwrap();
        assert_eq!(
            settle,
            Date::from_calendar_date(2025, Month::June, 4).unwrap()
        );
        let vol = implied_vol(&bond, as_of);
        assert!((vol - 0.337_657_557_897_398_26).abs() < 1e-9, "{vol}");
    }

    fn implied_vol(bond: &ConvertibleBond, as_of: Date) -> f64 {
        let market = make_market(as_of);
        let instrument: Arc<dyn Instrument> = Arc::new(bond.clone());
        let base_value = instrument.value(&market, as_of).expect("base value");
        let mut ctx = MetricContext::new(
            instrument,
            Arc::new(market),
            as_of,
            base_value,
            Arc::new(FinstackConfig::default()),
        );
        super::ImpliedVolCalculator
            .calculate(&mut ctx)
            .expect("implied vol from market quote")
    }

    #[test]
    fn implied_vol_and_oas_reject_matured_bond() {
        let bond = make_bond_with_quote(1_000.0, 100.0);
        let as_of = bond.maturity;
        let market = make_market(as_of);
        let instrument: Arc<dyn Instrument> = Arc::new(bond.clone());
        let base_value = Money::from((1_000_i64, bond.notional.currency()));
        let mut ctx = MetricContext::new(
            instrument,
            Arc::new(market),
            as_of,
            base_value,
            Arc::new(FinstackConfig::default()),
        );
        let iv_err = super::ImpliedVolCalculator
            .calculate(&mut ctx)
            .expect_err("implied vol must error at maturity");
        assert!(iv_err.to_string().contains("maturity"), "{iv_err}");
        let oas_err = super::super::oas::OasCalculator
            .calculate(&mut ctx)
            .expect_err("oas must error at maturity");
        assert!(oas_err.to_string().contains("maturity"), "{oas_err}");
    }
}
