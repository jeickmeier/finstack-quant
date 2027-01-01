//! CS01 calculator and implied hazard spread solver for convertible bonds.
//!
//! With an issuer hazard curve, parallel and bucketed CS01 delegate to the
//! canonical quote-recalibration service. Without `credit_curve_id`, CS01 is
//! unavailable rather than substituting a synthetic zero-hazard curve (Rec 03 §8).
//!
//! [`implied_hazard_spread`] solves for the signed parallel intensity shift on
//! the bond's active issuer hazard curve (preserving its native clock and knot
//! structure) that reproduces the bond's quoted clean price (Rec 03 §§5–6).

use crate::convertible::ConvertibleBond;
use crate::convertible::pricing::{ConvertibleModel, price_convertible_bond_with_model};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::{BumpMode, BumpSpec, BumpType, BumpUnits, Bumpable};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Explicit bracket, iteration, and native-currency residual controls for
/// [`implied_hazard_spread`] (Rec 03 §§5–6).
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct HazardSpreadControls {
    /// Lower bound of the signed annual intensity shift (decimal, on the hazard
    /// curve's native clock). Must keep all shifted intensities non-negative.
    pub lower_shift: f64,
    /// Upper bound of the signed annual intensity shift (decimal, on the hazard
    /// curve's native clock). Must exceed `lower_shift`.
    pub upper_shift: f64,
    /// Positive root-finder coordinate tolerance in decimal annual intensity.
    pub solver_tol: f64,
    /// Maximum Brent solver iterations.
    pub max_iters: usize,
    /// Positive dirty-price residual tolerance in native bond currency.
    pub residual_tol: f64,
}

impl HazardSpreadControls {
    /// Construct and validate explicit controls for [`implied_hazard_spread`].
    ///
    /// # Arguments
    ///
    /// * `lower_shift` - Finite lower bound of the signed annual intensity shift
    ///   (decimal, e.g., `-0.01` = -100 bp) on the active hazard curve's native clock.
    /// * `upper_shift` - Finite upper bound of the signed annual intensity shift
    ///   (decimal), strictly greater than `lower_shift`.
    /// * `solver_tol` - Finite positive coordinate tolerance in decimal annual
    ///   intensity units.
    /// * `max_iters` - Positive maximum number of Brent solver iterations.
    /// * `residual_tol` - Finite positive absolute dirty-price residual tolerance
    ///   in the bond's native currency.
    pub fn new(
        lower_shift: f64,
        upper_shift: f64,
        solver_tol: f64,
        max_iters: usize,
        residual_tol: f64,
    ) -> Result<Self> {
        let controls = Self {
            lower_shift,
            upper_shift,
            solver_tol,
            max_iters,
            residual_tol,
        };
        controls.validate()?;
        Ok(controls)
    }

    /// Validate that all numerical controls are finite, properly ordered, and
    /// positive where required.
    pub fn validate(&self) -> Result<()> {
        if !self.lower_shift.is_finite() || !self.upper_shift.is_finite() {
            return Err(Error::Validation(format!(
                "HazardSpreadControls bounds must be finite, got [{}, {}]",
                self.lower_shift, self.upper_shift
            )));
        }
        if self.lower_shift >= self.upper_shift {
            return Err(Error::Validation(format!(
                "HazardSpreadControls.lower_shift ({}) must be strictly less than upper_shift ({})",
                self.lower_shift, self.upper_shift
            )));
        }
        for (name, value) in [
            ("solver_tol", self.solver_tol),
            ("residual_tol", self.residual_tol),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(Error::Validation(format!(
                    "HazardSpreadControls.{name} must be finite and positive, got {value}"
                )));
            }
        }
        if self.max_iters == 0 {
            return Err(Error::Validation(
                "HazardSpreadControls.max_iters must be positive".into(),
            ));
        }
        Ok(())
    }
}

/// Solve the signed parallel annual intensity shift (decimal, on the active
/// issuer hazard curve's native clock) matching a convertible bond's quoted
/// clean price on `model` (Rec 03 §§5–6).
///
/// Requires an active `credit_curve_id` on `bond` resolved in `market`, an
/// explicit `recovery_rate` in `[0, 1]`, `quoted_clean_price_pct`, and an
/// explicit finite bracket in `controls` whose entire range keeps all shifted
/// curve intensities non-negative and inside the selected lattice's CRR support
/// domain. Recomputes survival, prompt recovery, and conditional equity drift
/// from the shifted curve at every trial without reconstructing a flat curve or
/// substituting the risk-free clock.
///
/// # Arguments
///
/// * `bond` - Convertible bond with `credit_curve_id`, `recovery_rate`, and
///   `quoted_clean_price_pct` populated.
/// * `market` - Market context supplying the active issuer `HazardCurve`,
///   discount curve, equity spot, volatility, and optional dividend yield.
/// * `as_of` - Valuation date strictly before maturity.
/// * `model` - Convertible pricing model (`DefaultableEquity` or
///   `TsiveriotisFernandes`).
/// * `controls` - Explicit signed shift bracket, iteration limit, coordinate
///   tolerance, and native-currency dirty-price residual tolerance.
pub fn implied_hazard_spread(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    model: ConvertibleModel,
    controls: HazardSpreadControls,
) -> Result<f64> {
    controls.validate()?;
    bond.validate_for_pricing()?;
    if matches!(model, ConvertibleModel::FlatSpread { .. }) {
        return Err(Error::Validation(format!(
            "Convertible '{}': implied_hazard_spread requires Tree or TsiveriotisFernandes model",
            bond.id
        )));
    }
    let Some(target_dirty) = super::quoted_dirty_target(bond, market, as_of)? else {
        return Err(Error::Validation(format!(
            "Convertible '{}': implied hazard spread is undefined on or after maturity ({})",
            bond.id, bond.maturity
        )));
    };
    let credit_curve_id = bond.credit_curve_id.as_ref().ok_or_else(|| {
        Error::Validation(format!(
            "Convertible '{}': active issuer credit_curve_id is required for implied_hazard_spread (Rec 03 §5)",
            bond.id
        ))
    })?;
    let base_hazard = market.get_hazard(credit_curve_id.as_str())?;

    let evaluate = |shift: f64| -> Result<f64> {
        let shifted_curve = base_hazard.apply_bump(BumpSpec {
            mode: BumpMode::Additive,
            units: BumpUnits::Fraction,
            value: shift,
            bump_type: BumpType::Parallel,
        })?;
        let trial_market = market.clone().insert(shifted_curve)?;
        let price = price_convertible_bond_with_model(bond, &trial_market, as_of, model)?;
        let dirty = crate::convertible::pricing::settlement_dirty_price(
            bond,
            &trial_market,
            as_of,
            price.amount(),
            model,
        )?;
        let residual = dirty - target_dirty;
        if !residual.is_finite() {
            return Err(Error::Validation(format!(
                "Convertible '{}': non-finite implied hazard spread residual at shift {shift}",
                bond.id
            )));
        }
        Ok(residual)
    };

    // Evaluate both endpoints in order: validates that the entire bracket keeps
    // shifted intensities finite/non-negative and inside the CRR support domain.
    let lo = controls.lower_shift;
    let hi = controls.upper_shift;
    let f_lo = evaluate(lo)?;
    let f_hi = evaluate(hi)?;
    let lo_matches = f_lo.abs() <= controls.residual_tol;
    let hi_matches = f_hi.abs() <= controls.residual_tol;
    if lo_matches && hi_matches {
        return Err(Error::Validation(format!(
            "Convertible '{}': implied hazard spread is unidentifiable on [{lo}, {hi}] because both endpoints match the target within tolerance {} (residuals {f_lo}, {f_hi})",
            bond.id, controls.residual_tol
        )));
    }
    if lo_matches {
        return Ok(lo);
    }
    if hi_matches {
        return Ok(hi);
    }
    if f_lo.signum() == f_hi.signum() {
        return Err(Error::Validation(format!(
            "Convertible '{}': clean-price quote is not bracketed for hazard intensity shift in [{lo}, {hi}]; native-currency dirty-price residuals are {f_lo} and {f_hi}",
            bond.id
        )));
    }
    let shift = BrentSolver::new(controls.solver_tol, controls.max_iters)?
        .solve_in_bracket(evaluate, lo, hi)?;
    let residual = evaluate(shift)?;
    if !residual.is_finite() || residual.abs() > controls.residual_tol {
        return Err(Error::Validation(format!(
            "Convertible '{}': implied hazard spread shift {shift} failed repricing residual check: {residual} (tolerance {})",
            bond.id, controls.residual_tol
        )));
    }
    Ok(shift)
}

/// Registered `MetricId::ImpliedHazardSpread` calculator for convertible bonds.
///
/// Solves the signed parallel annual intensity shift on the active issuer
/// hazard curve (native curve clock) that reproduces the quoted clean price
/// under the selected lattice model (Rec 03 §§5–6).
pub(crate) struct ImpliedHazardSpreadCalculator;

impl MetricCalculator for ImpliedHazardSpreadCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bond: &ConvertibleBond = context.instrument_as()?;
        let model = super::model::selected_model(context)?;
        if context.as_of >= bond.maturity {
            return Err(Error::Validation(format!(
                "Convertible '{}': implied hazard spread is undefined on or after maturity ({})",
                bond.id, bond.maturity
            )));
        }
        let credit_curve_id = bond.credit_curve_id.as_ref().ok_or_else(|| {
            Error::Validation(format!(
                "Convertible '{}': active issuer credit_curve_id is required for implied_hazard_spread (Rec 03 §5)",
                bond.id
            ))
        })?;
        let base_hazard = context.curves.get_hazard(credit_curve_id.as_str())?;
        let min_lambda = base_hazard
            .iter_knots()
            .map(|(_, lambda)| lambda)
            .fold(f64::INFINITY, f64::min);
        let lower_shift = if min_lambda.is_finite() {
            -min_lambda
        } else {
            0.0
        };
        let crr_max = crate::convertible::pricing::crr_max_hazard_shift(
            bond,
            &context.curves,
            context.as_of,
            model,
        )?;
        let upper_shift = if crr_max.is_finite() {
            (crr_max * 0.95).min(5.0)
        } else {
            5.0
        };
        if !upper_shift.is_finite() || !lower_shift.is_finite() || upper_shift <= lower_shift {
            return Err(Error::Validation(format!(
                "Convertible '{}': no admissible CRR hazard shift bracket [{lower_shift}, {upper_shift}]",
                bond.id
            )));
        }
        let controls = HazardSpreadControls::new(
            lower_shift,
            upper_shift,
            1e-12,
            100,
            1e-10 * bond.notional.amount(),
        )?;
        implied_hazard_spread(bond, &context.curves, context.as_of, model, controls)
    }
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
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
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

    /// Independent closed-form TF pin on a non-ACT/365F hazard clock (ACT/360)
    /// verifying Rec 03 §5: shifts canonical intensities on the active issuer
    /// hazard curve's native clock (both positive and negative shifts) instead
    /// of building a fresh curve on `rf_curve.day_count()`.
    ///
    /// 365-day zero-coupon deep-OTM convertible (spot=0.001, ratio=10 -> parity 0.01):
    /// - risk-free DF(365d) = 0.96 (ACT/365F)
    /// - active issuer hazard curve on ACT/360: base lambda_0 = 0.02, T_hzd = 365/360
    /// - recovery R = 0.40
    /// - target total intensity lambda = 0.035 (shift = +0.015 on ACT/360):
    ///   H = 0.035 * (365/360), TF cash factor = exp(-0.6 * H)
    ///   dirty = 1000 * 0.96 * exp(-0.6 * 0.035 * 365 / 360) = 939.776_064_657_489_1
    /// - target total intensity lambda = 0.010 (shift = -0.010 on ACT/360):
    ///   dirty = 1000 * 0.96 * exp(-0.6 * 0.010 * 365 / 360) = 954.177_727_367_954_7
    #[test]
    fn implied_hazard_spread_shifts_active_hazard_curve_on_native_clock() {
        let as_of = Date::from_calendar_date(2025, Month::June, 2).expect("valid date");
        let maturity = Date::from_calendar_date(2026, Month::June, 2).expect("valid date");
        let mut bond = make_bond_without_credit_curve();
        bond.issue_date = as_of;
        bond.maturity = maturity;
        bond.credit_curve_id = Some("ISSUER-ACT360".into());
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

        let discount_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.96)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .day_count(DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");
        let hazard_curve = HazardCurve::builder("ISSUER-ACT360")
            .base_date(as_of)
            .day_count(DayCount::Act360)
            .recovery_rate(0.40)
            .knots([(0.5, 0.02), (2.0, 0.02)])
            .build()
            .expect("active ACT/360 hazard curve");
        let market = finstack_quant_core::market_data::context::MarketContext::new()
            .insert(discount_curve)
            .expect("disc")
            .insert(hazard_curve)
            .expect("hazard")
            .insert_price("AAPL", MarketScalar::unitless(0.001).expect("spot"))
            .insert_price("AAPL-VOL", MarketScalar::unitless(0.25).expect("vol"))
            .insert_price("AAPL-DIVYIELD", MarketScalar::unitless(0.0).expect("div"));

        let controls =
            super::HazardSpreadControls::new(-0.02, 0.50, 1e-12, 100, 1e-6).expect("controls");

        // Positive shift (+150 bp on ACT/360) via both direct helper and registered MetricId:
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(93.977_606_465_748_9);
        let pos_shift = super::implied_hazard_spread(
            &bond,
            &market,
            as_of,
            ConvertibleModel::TsiveriotisFernandes,
            controls,
        )
        .expect("positive implied hazard shift");
        assert!(
            (pos_shift - 0.015).abs() < 1e-8,
            "pos_shift={pos_shift}, expected=0.015"
        );
        let registered_pos = crate::FIXED_INCOME
            .pricers()
            .price_with_metrics(
                &bond,
                finstack_quant_valuations_core::pricer::ModelKey::TsiveriotisFernandes,
                &market,
                as_of,
                &[finstack_quant_valuations_core::metrics::MetricId::ImpliedHazardSpread],
                Default::default(),
            )
            .expect("registered MetricId::ImpliedHazardSpread")
            .get_measures()
            [&finstack_quant_valuations_core::metrics::MetricId::ImpliedHazardSpread];
        assert!(
            (registered_pos - 0.015).abs() < 1e-8,
            "registered_pos={registered_pos}, expected=0.015"
        );

        // Negative shift (-100 bp on ACT/360):
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(95.417_772_736_795_47);
        let neg_shift = super::implied_hazard_spread(
            &bond,
            &market,
            as_of,
            ConvertibleModel::TsiveriotisFernandes,
            controls,
        )
        .expect("negative implied hazard shift");
        assert!(
            (neg_shift - (-0.010)).abs() < 1e-8,
            "neg_shift={neg_shift}, expected=-0.010"
        );

        // Lower bound pushing intensity negative (-0.03 on base 0.02) must fail!
        let neg_domain =
            super::HazardSpreadControls::new(-0.03, 0.50, 1e-12, 100, 1e-6).expect("controls");
        assert!(
            super::implied_hazard_spread(
                &bond,
                &market,
                as_of,
                ConvertibleModel::TsiveriotisFernandes,
                neg_domain,
            )
            .is_err(),
            "bracket producing negative hazard intensity must fail"
        );

        // Missing credit_curve_id must fail (never synthesize a flat curve).
        let mut no_credit = bond;
        no_credit.credit_curve_id = None;
        no_credit.recovery_rate = None;
        assert!(
            super::implied_hazard_spread(
                &no_credit,
                &market,
                as_of,
                ConvertibleModel::TsiveriotisFernandes,
                controls,
            )
            .is_err(),
            "missing credit_curve_id must fail"
        );
    }
}
