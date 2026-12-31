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

/// Explicit numerical controls for convertible implied-volatility inversion (Rec 03).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IvControls {
    /// Initial lower volatility probe when searching for the CRR admissible domain.
    pub lower_init: f64,
    /// Upper volatility bound for bracketing (annual decimal).
    pub upper: f64,
    /// Number of bisection steps used to refine the lower admissible boundary.
    pub bracket_bisection_steps: usize,
    /// Root solver coordinate tolerance.
    pub solver_tol: f64,
    /// Maximum Brent iterations.
    pub max_iters: usize,
    /// Absolute dirty-price residual tolerance per unit notional.
    pub residual_tol: f64,
}

impl Default for IvControls {
    fn default() -> Self {
        Self {
            lower_init: 1e-8,
            upper: 3.0,
            bracket_bisection_steps: 32,
            solver_tol: 1e-12,
            max_iters: 100,
            residual_tol: 1e-10,
        }
    }
}

impl IvControls {
    /// Validate that all numerical controls are finite and strictly positive.
    pub fn validate(&self) -> Result<()> {
        for (name, value) in [
            ("lower_init", self.lower_init),
            ("upper", self.upper),
            ("solver_tol", self.solver_tol),
            ("residual_tol", self.residual_tol),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(Error::Validation(format!(
                    "IvControls.{name} must be finite and positive, got {value}"
                )));
            }
        }
        if self.lower_init >= self.upper {
            return Err(Error::Validation(format!(
                "IvControls.lower_init ({}) must be less than upper ({})",
                self.lower_init, self.upper
            )));
        }
        if self.max_iters == 0 {
            return Err(Error::Validation(
                "IvControls.max_iters must be positive".into(),
            ));
        }
        Ok(())
    }
}

/// Solve implied equity volatility for a convertible bond with explicit controls.
///
/// # Arguments
///
/// * `bond` - Convertible bond with `quoted_clean_price_pct` populated.
/// * `market` - Market context with spot, dividend yield, discount, and optional credit curves.
/// * `as_of` - Valuation date strictly before maturity.
/// * `model` - Selected convertible lattice (`Tree` or `TsiveriotisFernandes`).
/// * `controls` - Explicit bracket, solver, and residual tolerances.
pub fn implied_vol_with_controls(
    bond: &ConvertibleBond,
    market: &finstack_quant_core::market_data::context::MarketContext,
    as_of: finstack_quant_core::dates::Date,
    model: crate::convertible::pricing::ConvertibleModel,
    controls: IvControls,
) -> Result<f64> {
    controls.validate()?;
    let Some(target_dirty) = super::quoted_dirty_target(bond, market, as_of)? else {
        return Err(Error::Validation(format!(
            "Convertible '{}': implied volatility is undefined on or after maturity ({})",
            bond.id, bond.maturity
        )));
    };
    if !target_dirty.is_finite() || target_dirty <= 0.0 {
        return Err(Error::Validation(
            "convertible implied volatility requires a finite positive dirty-price target".into(),
        ));
    }
    crate::convertible::pricing::price_convertible_bond_with_model(bond, market, as_of, model)?;
    let evaluate = |volatility: f64| -> Result<f64> {
        let mut trial = bond.clone();
        trial
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(volatility);
        let price = crate::convertible::pricing::price_convertible_bond_with_model(
            &trial, market, as_of, model,
        )?;
        let residual = (settlement_dirty_price(&trial, market, as_of, price.amount(), model)?
            - target_dirty)
            / bond.notional.amount();
        if !residual.is_finite() {
            return Err(Error::Validation(
                "non-finite convertible implied-volatility residual".into(),
            ));
        }
        Ok(residual)
    };

    let lower = admissible_lower_volatility(&evaluate, controls)?;
    let low_residual = evaluate(lower)?;
    let high_residual = evaluate(controls.upper)?;
    if low_residual.abs() <= controls.residual_tol {
        return Ok(lower);
    }
    if high_residual.abs() <= controls.residual_tol {
        return Ok(controls.upper);
    }
    if low_residual.signum() == high_residual.signum() {
        return Err(Error::Validation(format!(
            "convertible clean-price quote is not bracketed on the selected lattice's admissible volatility interval [{lower}, {}]; dirty-price residuals per unit notional are {low_residual} and {high_residual}",
            controls.upper
        )));
    }
    let volatility = BrentSolver::new(controls.solver_tol, controls.max_iters)?.solve_in_bracket(
        evaluate,
        lower,
        controls.upper,
    )?;
    let residual = evaluate(volatility)?;
    if residual.abs() > controls.residual_tol {
        return Err(Error::Validation(format!(
            "convertible implied volatility failed repricing: dirty-price residual per unit notional {residual}"
        )));
    }
    Ok(volatility)
}

pub(crate) struct ImpliedVolCalculator;

impl MetricCalculator for ImpliedVolCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bond: &ConvertibleBond = context.instrument_as()?;
        let model = super::model::selected_model(context)?;
        implied_vol_with_controls(
            bond,
            &context.curves,
            context.as_of,
            model,
            IvControls::default(),
        )
    }
}

/// Locate the selected lattice's lower numerical boundary; the base pricing
/// path has already validated all non-volatility inputs. Invalid probes remain
/// outside the root solver's bracket and are never converted into prices.
fn admissible_lower_volatility(
    evaluate: &impl Fn(f64) -> Result<f64>,
    controls: IvControls,
) -> Result<f64> {
    let mut lower = controls.lower_init;
    let mut invalid = 0.0;
    loop {
        match evaluate(lower) {
            Ok(_) => break,
            Err(error) => {
                if lower >= controls.upper {
                    return Err(error);
                }
                invalid = lower;
                lower = (lower * 2.0).min(controls.upper);
            }
        }
    }
    if invalid > 0.0 {
        for _ in 0..controls.bracket_bisection_steps {
            let middle = 0.5 * (invalid + lower);
            if evaluate(middle).is_ok() {
                lower = middle;
            } else {
                invalid = middle;
            }
        }
        // Stay strictly inside the admissible interval to avoid rounding at p=0/1.
        lower *= 1.0 + controls.lower_init;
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

    #[test]
    fn iv_controls_validate_rejects_bad_bounds() {
        let mut bad = super::IvControls::default();
        bad.lower_init = bad.upper;
        assert!(bad.validate().is_err());

        bad = super::IvControls::default();
        bad.max_iters = 0;
        assert!(bad.validate().is_err());

        bad = super::IvControls::default();
        bad.residual_tol = 0.0;
        assert!(bad.validate().is_err());
    }

    #[test]
    fn resolved_settlement_emits_derivative_settlement_not_notional() {
        let mut bond = make_bond_with_quote(1_000.0, 100.0);
        let exercise = Date::from_calendar_date(2025, Month::June, 2).expect("date");
        let delivery = Date::from_calendar_date(2025, Month::June, 5).expect("date");
        bond.resolved_settlement = Some(crate::convertible::ConvertibleSettlement {
            exercise_date: exercise,
            delivery_date: delivery,
            shares: 0.0,
            cash: Money::from((1_025_i64, Currency::USD)),
            recovery_basis: Money::from((1_000_i64, Currency::USD)),
        });
        let sched = finstack_quant_cashflows::CashflowScheduleSource::raw_cashflow_schedule(
            &bond,
            &make_market(exercise),
            exercise,
        )
        .expect("settlement schedule");
        assert_eq!(sched.get_flows().len(), 1);
        assert_eq!(
            sched.get_flows()[0].get_kind(),
            finstack_quant_core::cashflow::CFKind::DerivativeSettlement
        );
    }
}
