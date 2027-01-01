//! Implied volatility calculator for convertible bonds.
//!
//! Solves for the ACT/365F constant tree volatility that makes the selected
//! lattice's settlement dirty price equal the market-quoted clean price plus
//! accrued interest (Rec 03 §§4, 6).
//!
//! # Dependencies
//!
//! Requires `quoted_clean_price_pct` in `bond.instrument_pricing_overrides.market_quotes`.
//! Does **not** require a market volatility surface or scalar because the trial
//! volatility is supplied directly to the lattice.
//!
//! # Units
//!
//! Returned as an annualized ACT/365F lognormal decimal fraction (e.g., `0.25` = 25%).

use crate::convertible::ConvertibleBond;
use crate::convertible::pricing::{
    ConvertibleModel, crr_domain_lower_bound as engine_crr_domain_lower_bound,
    price_convertible_bond_with_model, settlement_dirty_price,
};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Explicit numerical controls for convertible implied-volatility inversion
/// (Rec 03 §§4, 6).
///
/// The caller supplies an explicit finite bracket `[lower, upper]` whose entire
/// interval lies strictly above the lattice's exact CRR domain lower bound
/// `max_i |b_i| / sqrt(h_i)` (see [`crr_domain_lower_bound`]), together with
/// explicit solver work limits and a positive native-currency dirty-price
/// residual tolerance.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ConvertibleIvControls")]
pub struct IvControls {
    /// Explicit lower volatility bound (annual ACT/365F decimal), strictly above
    /// `max_i |b_i| / sqrt(h_i)`.
    pub lower: f64,
    /// Explicit upper volatility bound (annual ACT/365F decimal), strictly
    /// greater than `lower`.
    pub upper: f64,
    /// Positive root-finder coordinate tolerance in decimal annual volatility.
    pub solver_tol: f64,
    /// Positive maximum Brent solver iterations.
    pub max_iters: usize,
    /// Positive absolute dirty-price residual tolerance in native bond currency.
    pub residual_tol: f64,
}

impl IvControls {
    /// Construct and validate explicit controls for [`implied_vol_with_controls`].
    ///
    /// # Arguments
    ///
    /// * `lower` - Finite positive lower volatility bound (annual ACT/365F
    ///   decimal), strictly exceeding [`crr_domain_lower_bound`].
    /// * `upper` - Finite positive upper volatility bound (annual ACT/365F
    ///   decimal), strictly exceeding `lower`.
    /// * `solver_tol` - Finite positive coordinate tolerance in decimal annual
    ///   volatility.
    /// * `max_iters` - Positive maximum Brent solver iterations.
    /// * `residual_tol` - Finite positive absolute dirty-price residual
    ///   tolerance in the bond's native currency.
    pub fn new(
        lower: f64,
        upper: f64,
        solver_tol: f64,
        max_iters: usize,
        residual_tol: f64,
    ) -> Result<Self> {
        let controls = Self {
            lower,
            upper,
            solver_tol,
            max_iters,
            residual_tol,
        };
        controls.validate()?;
        Ok(controls)
    }

    /// Validate that all numerical controls are finite, strictly positive, and
    /// properly ordered.
    pub fn validate(&self) -> Result<()> {
        for (name, value) in [
            ("lower", self.lower),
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
        if self.lower >= self.upper {
            return Err(Error::Validation(format!(
                "IvControls.lower ({}) must be strictly less than upper ({})",
                self.lower, self.upper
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

/// Compute the exact CRR domain lower volatility bound `max_i |b_i| / sqrt(h_i)`
/// on the bond's aligned lattice (Rec 03 §4).
///
/// Any positive-volatility trial must lie strictly above this value so every
/// CRR step satisfies `-σ sqrt(h_i) < b_i < σ sqrt(h_i)`.
///
/// # Arguments
///
/// * `bond` - Convertible bond whose aligned lattice and model terms define the
///   step lengths `h_i` and step drifts `b_i`.
/// * `market` - Market context supplying discount curve, spot, dividend yield,
///   and optional issuer hazard curve (no volatility quote required).
/// * `as_of` - Valuation date strictly before maturity.
/// * `model` - Selected convertible lattice (`DefaultableEquity` or
///   `TsiveriotisFernandes`).
pub fn crr_domain_lower_bound(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    model: ConvertibleModel,
) -> Result<f64> {
    engine_crr_domain_lower_bound(bond, market, as_of, model)
}

/// Solve implied equity volatility for a convertible bond with explicit controls
/// (Rec 03 §§4, 6).
///
/// Enforces `controls.lower > crr_domain_lower_bound(...)`, evaluates both
/// bracket endpoints in order, rejects flat/unidentifiable objectives where
/// both endpoints match the target, runs checked Brent root finding, and gates
/// the repriced dirty-price residual in native currency against
/// `controls.residual_tol`.
///
/// # Arguments
///
/// * `bond` - Convertible bond with `quoted_clean_price_pct` populated.
/// * `market` - Market context with spot, dividend yield, discount, and
///   optional credit curves (no market volatility quote required).
/// * `as_of` - Valuation date strictly before maturity.
/// * `model` - Selected convertible lattice (`DefaultableEquity` or
///   `TsiveriotisFernandes`).
/// * `controls` - Explicit bracket, solver, and native-currency residual
///   tolerances.
pub fn implied_vol_with_controls(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    model: ConvertibleModel,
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

    let min_vol = crr_domain_lower_bound(bond, market, as_of, model)?;
    if controls.lower <= min_vol {
        return Err(Error::Validation(format!(
            "Convertible '{}': IvControls.lower ({}) must lie strictly above the lattice CRR \
             domain lower bound max_i |b_i| / sqrt(h_i) = {min_vol} (Rec 03 §4)",
            bond.id, controls.lower
        )));
    }

    let evaluate = |volatility: f64| -> Result<f64> {
        let mut trial = bond.clone();
        trial
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(volatility);
        let price = price_convertible_bond_with_model(&trial, market, as_of, model)?;
        let residual =
            settlement_dirty_price(&trial, market, as_of, price.amount(), model)? - target_dirty;
        if !residual.is_finite() {
            return Err(Error::Validation(
                "non-finite convertible implied-volatility residual".into(),
            ));
        }
        Ok(residual)
    };

    let low_residual = evaluate(controls.lower)?;
    let high_residual = evaluate(controls.upper)?;
    let low_matches = low_residual.abs() <= controls.residual_tol;
    let high_matches = high_residual.abs() <= controls.residual_tol;
    if low_matches && high_matches {
        return Err(Error::Validation(format!(
            "Convertible '{}': implied volatility is unidentifiable on [{}, {}] because both \
             endpoints match the target within tolerance {} (residuals {low_residual}, {high_residual})",
            bond.id, controls.lower, controls.upper, controls.residual_tol
        )));
    }
    if low_matches {
        return Ok(controls.lower);
    }
    if high_matches {
        return Ok(controls.upper);
    }
    if low_residual.signum() == high_residual.signum() {
        return Err(Error::Validation(format!(
            "Convertible '{}': clean-price quote is not bracketed on the volatility interval \
             [{}, {}]; native-currency dirty-price residuals are {low_residual} and {high_residual}",
            bond.id, controls.lower, controls.upper
        )));
    }
    let volatility = BrentSolver::new(controls.solver_tol, controls.max_iters)?.solve_in_bracket(
        evaluate,
        controls.lower,
        controls.upper,
    )?;
    let residual = evaluate(volatility)?;
    if residual.abs() > controls.residual_tol {
        return Err(Error::Validation(format!(
            "Convertible '{}': implied volatility {volatility} failed repricing: native-currency \
             dirty-price residual {residual} exceeds tolerance {}",
            bond.id, controls.residual_tol
        )));
    }
    Ok(volatility)
}

pub(crate) struct ImpliedVolCalculator;

impl MetricCalculator for ImpliedVolCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bond: &ConvertibleBond = context.instrument_as()?;
        let model = super::model::selected_model(context)?;
        if context.as_of >= bond.maturity {
            return Err(Error::Validation(format!(
                "Convertible '{}': implied volatility is undefined on or after maturity ({})",
                bond.id, bond.maturity
            )));
        }
        let min_vol = crr_domain_lower_bound(bond, &context.curves, context.as_of, model)?;
        // Stay strictly above the exact CRR domain boundary max_i |b_i| / sqrt(h_i)
        // without hidden doubling or invalid-to-valid bisection.
        let lower = (min_vol * (1.0 + 1e-6)).max(min_vol + 1e-8).max(1e-8);
        let upper = 5.0_f64.max(lower * 2.0);
        let controls = IvControls::new(lower, upper, 1e-12, 100, 1e-10 * bond.notional.amount())?;
        implied_vol_with_controls(bond, &context.curves, context.as_of, model, controls)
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
        assert!(super::IvControls::new(1.0, 1.0, 1e-12, 100, 1e-6).is_err());
        assert!(super::IvControls::new(0.1, 2.0, 1e-12, 0, 1e-6).is_err());
        assert!(super::IvControls::new(0.1, 2.0, 1e-12, 100, 0.0).is_err());
        assert!(super::IvControls::new(0.0, 2.0, 1e-12, 100, 1e-6).is_err());
    }

    /// Rec 03 §4: exact CRR lower bound `max_i |b_i| / sqrt(h_i)` is computed
    /// directly without a market volatility quote, and any `IvControls.lower`
    /// at or below it is rejected loudly (no hidden doubling/bisection).
    #[test]
    fn implied_vol_enforces_exact_crr_domain_lower_bound_without_market_vol() {
        let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let mut bond = make_bond_with_quote(1_000.0, 180.0);
        bond.maturity = Date::from_calendar_date(2026, Month::January, 1).unwrap(); // 365 days = 1.0y
        bond.cashflow_spec =
            crate::bond::CashflowSpec::fixed(0.0, Tenor::annual(), DayCount::Act365F)
                .expect("zero coupon");
        bond.instrument_pricing_overrides.model_config.tree_steps = Some(1);

        // Flat continuous r = 0.05, q = 0.0, 1 step of h = 1.0 => |b| / sqrt(h) = 0.05 exact.
        let disc = DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("disc");
        let market_no_vol = finstack_quant_core::market_data::context::MarketContext::new()
            .insert(disc)
            .expect("disc")
            .insert_price("AAPL", MarketScalar::unitless(150.0).expect("spot"))
            .insert_price("AAPL-DIVYIELD", MarketScalar::unitless(0.0).expect("div"));

        let min_vol = super::crr_domain_lower_bound(
            &bond,
            &market_no_vol,
            as_of,
            ConvertibleModel::DefaultableEquity,
        )
        .expect("exact CRR lower bound");
        assert!(
            (min_vol - 0.05).abs() < 1e-12,
            "expected exact 0.05, got {min_vol}"
        );

        let too_low = super::IvControls::new(min_vol, 2.0, 1e-12, 100, 1e-6).expect("controls");
        let err = super::implied_vol_with_controls(
            &bond,
            &market_no_vol,
            as_of,
            ConvertibleModel::DefaultableEquity,
            too_low,
        )
        .expect_err("lower bound at CRR boundary must fail");
        assert!(err.to_string().contains("CRR domain lower bound"), "{err}");

        // Valid bracket strictly above 0.05 succeeds even with NO market vol quote!
        let valid = super::IvControls::new(0.06, 2.0, 1e-12, 100, 1e-6).expect("controls");
        let solved = super::implied_vol_with_controls(
            &bond,
            &market_no_vol,
            as_of,
            ConvertibleModel::DefaultableEquity,
            valid,
        )
        .expect("solve without market vol quote");
        assert!(solved > 0.06 && solved < 2.0, "solved={solved}");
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
