//! Unified pricing engine for revolving credit facilities.
//!
//! Provides a single pricer that handles both deterministic and stochastic modes:
//! - **Deterministic**: Prices using pre-defined draw/repay events
//! - **Stochastic**: Generates 3-factor MC paths and prices each path deterministically
//!
//! # Architecture
//!
//! Stochastic pricing is implemented as averaging many deterministic path pricings,
//! ensuring consistency between modes and enabling full path capture for distribution analysis.

use crate::revolving_credit::types::{DrawRepaySpec, RevolvingCredit};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricSeed};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext,
};
use finstack_quant_valuations_core::results::{ValuationDetails, ValuationResult};
use std::sync::Arc;

/// Reuse the draw cost estimated by the base valuation in the same metric request.
#[derive(Debug, Clone, Copy)]
pub(in crate::revolving_credit) struct DrawCost(pub f64);

impl MetricSeed for DrawCost {
    fn seed(&self, context: &mut MetricContext) {
        context.set_ext(*self);
    }
}

/// Default utilization–credit correlation for the auto-synthesized `McConfig`.
///
/// When a stochastic facility carries a hazard curve but no explicit
/// `mc_config`, the pricer synthesizes one with this moderate positive
/// correlation between the utilization and credit-spread factors. This is the
/// default adverse-selection ("run on the bank") assumption: as a borrower's
/// credit deteriorates, drawn exposure rises, so exposure-at-default exceeds
/// the unconditional expected drawn balance. Simulating utilization
/// independently of the credit state (the previous default) understates EAD
/// and overstates lender PV for risky borrowers.
///
/// The empirical EAD/LEQ literature consistently finds materially higher
/// drawdown as borrowers approach default:
///
/// - Asarnow, E., & Marker, J. (1995). "Historical Performance of the U.S.
///   Corporate Loan Market: 1988–1993." *Journal of Commercial Lending*,
///   77(7), 13–32 — loan-equivalent usage of revolving commitments rises
///   sharply with deteriorating ratings.
/// - Jiménez, G., Lopez, J. A., & Saurina, J. (2009). "Empirical Analysis of
///   Corporate Credit Lines." *Review of Financial Studies*, 22(12),
///   5069–5098 — defaulting firms draw down their credit lines materially
///   more than non-defaulting firms in the years leading up to default.
///
/// Override by supplying an explicit `McConfig` (any `util_credit_corr` or a
/// full `correlation_matrix`); pass `util_credit_corr: Some(0.0)` to disable
/// adverse selection entirely.
pub const DEFAULT_UTIL_CREDIT_CORR: f64 = 0.3;

/// Default fractional implied volatility for the auto-synthesized
/// market-anchored credit-spread process.
///
/// Utilization–credit dependence enters the model **only** through the factor
/// correlation of the Brownian shocks (see `finstack_quant_models::monte_carlo::process::credit_line`), so
/// [`DEFAULT_UTIL_CREDIT_CORR`] has a pricing effect only when the credit
/// factor genuinely diffuses. The previously synthesized `implied_vol = 1e-10`
/// froze the credit factor, which would leave a default correlation silently
/// inert. 30% is at the low end of typical single-name credit-spread implied
/// volatilities and keeps the mean-anchored CIR comfortably inside the Feller
/// region (2κθ > σ²) for the synthesized `kappa = 0.1`.
///
/// Override by supplying an explicit `McConfig` with a custom
/// `credit_spread_process` (e.g. `implied_vol` near zero for deterministic
/// credit).
pub const DEFAULT_CREDIT_SPREAD_IMPLIED_VOL: f64 = 0.3;
/// Unified pricer for revolving credit facilities.
///
/// Handles both deterministic and stochastic pricing using a single implementation.
/// Stochastic pricing generates paths and applies deterministic pricing to each path.
pub struct RevolvingCreditPricer {
    model: ModelKey,
}

impl RevolvingCreditPricer {
    /// A positive `leq` (or LC `leq`) is contingent exposure at default: with
    /// no default model it is silently inert, so a standalone valuation
    /// requires a hazard curve or a stochastic credit-spread process that
    /// actually moves. Inside a structured-credit pool the deal model supplies
    /// default probabilities, so this guard applies to the standalone pricer
    /// only.
    pub(crate) fn require_default_model_for_contingent_exposure(
        facility: &RevolvingCredit,
    ) -> Result<()> {
        use crate::revolving_credit::types::CreditSpreadProcessSpec;
        let contingent = facility.leq > 0.0 || facility.lc.as_ref().is_some_and(|lc| lc.leq > 0.0);
        if !contingent || facility.credit_curve_id.is_some() {
            return Ok(());
        }
        if let DrawRepaySpec::Stochastic(spec) = &facility.draw_repay_spec {
            let has_default_model =
                spec.mc_config
                    .as_ref()
                    .is_some_and(|config| match &config.credit_spread_process {
                        CreditSpreadProcessSpec::Cir { .. }
                        | CreditSpreadProcessSpec::MarketAnchored { .. } => true,
                        CreditSpreadProcessSpec::Constant(spread) => *spread > 0.0,
                    });
            if has_default_model {
                return Ok(());
            }
        }
        Err(finstack_quant_core::Error::Validation(format!(
            "RevolvingCredit {}: leq or lc.leq is positive but the facility has no default \
             model (no credit_curve_id and no stochastic credit-spread process); the draw at \
             default would be silently inert. Add a credit_curve_id or set leq to 0",
            facility.id
        )))
    }

    /// Create a pricer for the given registered model key.
    ///
    /// # Arguments
    ///
    /// * `model` - `Discounting` for deterministic facilities or
    ///   `MonteCarloThreeFactor` for stochastic utilization paths.
    pub fn new(model: ModelKey) -> Self {
        Self { model }
    }
    /// Main pricing entry point.
    ///
    /// Automatically dispatches to deterministic or stochastic pricing based on
    /// the facility's `draw_repay_spec`.
    ///
    /// # Arguments
    ///
    /// * `facility` - The revolving credit facility
    /// * `market` - Market context with curves
    /// * `as_of` - Valuation date
    ///
    /// # Returns
    ///
    /// Present value as `Money`
    pub(crate) fn price(
        facility: &RevolvingCredit,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        Self::require_default_model_for_contingent_exposure(facility)?;
        match &facility.draw_repay_spec {
            DrawRepaySpec::Deterministic(_) => Self::price_deterministic(facility, market, as_of),
            DrawRepaySpec::Stochastic(_) => {
                Ok(Self::price_monte_carlo(facility, market, as_of)?.pv.mean)
            }
        }
    }
}

impl Pricer for RevolvingCreditPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::RevolvingCredit, self.model)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        use finstack_quant_valuations_core::pricer::expect_inst;

        let facility: &RevolvingCredit = expect_inst(instrument, InstrumentType::RevolvingCredit)?;

        let ctx = PricingErrorContext::new()
            .instrument_id(facility.id.as_str())
            .instrument_type(InstrumentType::RevolvingCredit)
            .model(self.model);

        match self.model {
            ModelKey::Discounting if facility.is_deterministic() => {
                let pv = Self::price(facility, market, as_of)
                    .map_err(|e| PricingError::from_core(e, ctx))?;
                Ok(ValuationResult::stamped(facility.id.as_str(), as_of, pv))
            }
            ModelKey::Discounting | ModelKey::MonteCarloThreeFactor => {
                let details = facility
                    .validate()
                    .and_then(|()| Self::require_default_model_for_contingent_exposure(facility))
                    .and_then(|()| Self::price_monte_carlo(facility, market, as_of))
                    .map_err(|e| PricingError::from_core(e, ctx))?;
                Ok(
                    ValuationResult::stamped(facility.id.as_str(), as_of, details.pv.mean)
                        .with_metric_seed(Arc::new(DrawCost(
                            details.draw_option_cost.mean.amount(),
                        )))
                        .with_details(ValuationDetails::RevolvingCredit(details)),
                )
            }
            _ => Err(PricingError::model_failure_with_context(
                format!("Unsupported model for RevolvingCredit: {}", self.model),
                ctx,
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::captured;
    use super::*;
    use crate::revolving_credit::cashflow_engine::ThreeFactorPathData;

    use crate::revolving_credit::{
        CreditSpreadProcessSpec, DrawRepaySpec, McConfig, RevolvingCredit, RevolvingCreditFees,
        StochasticUtilizationSpec, UtilizationProcess,
    };
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_core::dates::DayCount;

    use finstack_quant_core::market_data::context::MarketContext;

    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    use finstack_quant_core::money::Money;

    use finstack_quant_core::{currency::Currency, dates::Tenor};
    use time::Month;

    /// Item 6 verification: the contractual leg (survival-weighted no-default
    /// cashflows) plus the recovery leg must NOT double-count LGD on
    /// principal.
    ///
    /// The audit flagged a suspected double-count (PV overstated ≈ R·drawn·PD).
    /// This test pins the exact decomposition: for a zero-coupon facility
    /// (principal only) with flat DF = 1, flat hazard, and recovery R, the
    /// correct risky PV of principal is `D·SP + R·D·(1-SP)` — full repayment
    /// if the borrower survives, recovery if it defaults. The priced PV must
    /// equal that exactly, NOT the double-counted `D·SP + 2·R·D·(1-SP)`.
    ///
    /// Conclusion (recorded as a regression guard): the current implementation
    /// is correct — the survival-weighted contractual leg represents the
    /// no-default state and the recovery leg adds the disjoint default-state
    /// value, exactly as a risky-cashflow decomposition should.
    #[test]
    fn recovery_leg_does_not_double_count_lgd_on_principal() {
        use crate::revolving_credit::RevolvingCreditFees;
        use finstack_quant_core::market_data::term_structures::HazardCurve;

        let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let end = Date::from_calendar_date(2026, Month::January, 1).expect("date");

        let facility = RevolvingCredit::builder()
            .id("RC-RECOVERY-NODBL".into())
            .commitment(Money::from((1_000_000_i64, Currency::USD)))
            .drawn(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(start)
            .maturity(end)
            // Zero coupon isolates the principal leg.
            .rate(RateSpec::Fixed { rate: 0.0 })
            .day_count(DayCount::Act365F)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
            .frequency(Tenor::annual())
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                std::num::NonZeroU32::MIN,
            ))
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id("USD-HZ".into())
            .recovery_rate(0.4)
            .build()
            .expect("facility");

        // Flat DF = 1 everywhere → arithmetic is exact (no discounting noise).
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(start)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 1.0), (5.0, 1.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        // Flat hazard 20% → SP(1y) = exp(-0.2).
        let hz = HazardCurve::builder("USD-HZ")
            .base_date(start)
            .knots([(1.0, 0.20), (5.0, 0.20)])
            .recovery_rate(0.40)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard");
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(hz)
            .expect("insert market curve");

        let pv = RevolvingCreditPricer::price(&facility, &market, start)
            .expect("price")
            .amount();

        let d = 1_000_000.0_f64;
        let sp = (-0.20_f64).exp();
        let r = 0.4_f64;
        // Correct: full repayment on survival + recovery on default.
        let correct = d * sp + r * d * (1.0 - sp);
        // Double-counted: an extra R·D·(1-SP) on top.
        let double_counted = correct + r * d * (1.0 - sp);

        assert!(
            (pv - correct).abs() < 1.0,
            "risky PV {pv} should equal D·SP + R·D·(1-SP) = {correct}, not the \
             double-counted {double_counted}"
        );
        assert!(
            (pv - double_counted).abs() > 1.0,
            "risky PV {pv} must NOT equal the double-counted value {double_counted}"
        );
    }

    /// M2.10: survival weighting must be conditioned on survival to `as_of`.
    ///
    /// A seasoned zero-coupon facility (flat DF = 1, flat hazard λ = 20%)
    /// priced one year into a two-year life must be worth
    /// `D·SP(as_of→T) + R·D·(1−SP(as_of→T))` with `SP(as_of→T) = e^{-0.2}`,
    /// NOT the unconditional `D·SP(0→T)/1 + …` which understates PV by the
    /// factor S(0→as_of) = e^{-0.2}.
    #[test]
    fn seasoned_facility_survival_is_conditioned_on_as_of() {
        use finstack_quant_core::market_data::term_structures::HazardCurve;

        let start = Date::from_calendar_date(2024, Month::January, 1).expect("date");
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let end = Date::from_calendar_date(2026, Month::January, 1).expect("date");

        let facility = RevolvingCredit::builder()
            .id("RC-SEASONED".into())
            .commitment(Money::from((1_000_000_i64, Currency::USD)))
            .drawn(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: 0.0 })
            .day_count(DayCount::Act365F)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
            .frequency(Tenor::annual())
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                std::num::NonZeroU32::MIN,
            ))
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id("USD-HZ".into())
            .recovery_rate(0.4)
            .build()
            .expect("facility");

        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(start)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 1.0), (5.0, 1.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let hz = HazardCurve::builder("USD-HZ")
            .base_date(start)
            .knots([(1.0, 0.20), (5.0, 0.20)])
            .recovery_rate(0.40)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard");
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(hz)
            .expect("insert market curve");

        let pv = RevolvingCreditPricer::price(&facility, &market, as_of)
            .expect("price")
            .amount();

        let d = 1_000_000.0_f64;
        let r = 0.4_f64;
        // One year remains at λ = 20%, conditional on survival to as_of.
        let sp_cond = (-0.20_f64).exp();
        let correct = d * sp_cond + r * d * (1.0 - sp_cond);
        // Unconditional weighting multiplies the survival leg by an extra
        // S(0→as_of) = e^{-0.2} and scales the default leg the same way.
        let sp_uncond_t = (-0.40_f64).exp();
        let unconditional = d * sp_uncond_t + r * d * ((-0.20_f64).exp() - sp_uncond_t);

        assert!(
            (pv - correct).abs() < 1.0,
            "seasoned PV {pv} should equal conditional value {correct} \
             (unconditional would be {unconditional})"
        );
        assert!(
            (pv - unconditional).abs() > 1.0,
            "seasoned PV {pv} must NOT equal the unconditional value {unconditional}"
        );
    }

    /// M2.8: a deterministic draw/repay event dated on the commitment date is
    /// rejected — the position at commitment is defined by `drawn`
    /// and a commitment-date event double-counted principal (interest on 2X,
    /// 2X terminal repayment).
    #[test]
    fn commitment_date_event_is_rejected() {
        use crate::revolving_credit::DrawRepayEvent;

        let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let end = Date::from_calendar_date(2026, Month::January, 1).expect("date");

        let result = RevolvingCredit::builder()
            .id("RC-COMMIT-EVENT".into())
            .commitment(Money::from((1_000_000_i64, Currency::USD)))
            .drawn(Money::from((400_000_i64, Currency::USD)))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: 0.05 })
            .day_count(DayCount::Act365F)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
                date: start,
                amount: Money::from((400_000_i64, Currency::USD)),
                is_draw: true,
            }]))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.4)
            .build();

        assert!(
            result.is_err(),
            "construction must reject a commitment-date event"
        );
    }

    #[test]
    fn test_compute_dynamic_survival() {
        let spreads = vec![0.01, 0.02, 0.015, 0.018];
        let times = vec![0.0, 0.25, 0.5, 0.75];
        let recovery = 0.4;
        let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let cashflow_dates = vec![
            start,
            Date::from_calendar_date(2025, Month::April, 1).expect("valid date"),
            Date::from_calendar_date(2025, Month::July, 1).expect("valid date"),
            Date::from_calendar_date(2025, Month::October, 1).expect("valid date"),
        ];

        let survivals = RevolvingCreditPricer::compute_dynamic_survival_at_dates(
            &spreads,
            &times,
            &cashflow_dates,
            recovery,
            start,
            DayCount::Act365F,
        )
        .expect("should succeed");

        assert_eq!(survivals.len(), 4);
        // Survival at t=0 should be 1.0
        assert!((survivals[0] - 1.0).abs() < 1e-10);
        // Survival should generally decrease over time (with positive spreads)
        // All survivals should be in (0, 1]
        for &s in &survivals {
            assert!(s > 0.0 && s <= 1.0);
        }
    }

    #[test]
    fn dynamic_survival_uses_trapezoidal_hazard_integration() {
        // A rising spread path distinguishes trapezoidal integration from the
        // left-Riemann sum (which would understate cumulative hazard and
        // overstate survival). Pin the exact trapezoid value.
        let day_count = DayCount::Act365F;
        let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let mid = Date::from_calendar_date(2025, Month::July, 1).expect("valid date");
        let end = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
        let t_mid = day_count
            .year_fraction(start, mid, Default::default())
            .expect("year fraction");
        let t_end = day_count
            .year_fraction(start, end, Default::default())
            .expect("year fraction");

        let times = vec![0.0, t_mid, t_end];
        let spreads = vec![0.01, 0.03, 0.05];
        let recovery = 0.0; // hazard = spread

        let survivals = RevolvingCreditPricer::compute_dynamic_survival_at_dates(
            &spreads,
            &times,
            &[end],
            recovery,
            start,
            day_count,
        )
        .expect("should succeed");

        let expected_hazard = 0.5 * (0.01 + 0.03) * t_mid + 0.5 * (0.03 + 0.05) * (t_end - t_mid);
        let expected = (-expected_hazard).exp();
        assert!(
            (survivals[0] - expected).abs() < 1e-12,
            "trapezoidal survival mismatch: got {}, expected {expected}",
            survivals[0]
        );
    }

    #[test]
    fn test_day_count_consistency() {
        let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let end = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
        let dc_act360 = DayCount::Act360;

        // Create time points using Act360 (approx 1.0139 for 1 year)
        let t_end_act360 = dc_act360
            .year_fraction(start, end, Default::default())
            .expect("valid date range for year fraction");
        let time_points = vec![0.0, t_end_act360];

        // Spread path: 100bps constant
        let spreads = vec![0.01, 0.01];
        let recovery = 0.0; // Simple hazard = spread

        // We want to look up survival at 'end' date
        let cashflow_dates = vec![end];

        // 1. Correct: Pass Act360
        let survivals_correct = RevolvingCreditPricer::compute_dynamic_survival_at_dates(
            &spreads,
            &time_points,
            &cashflow_dates,
            recovery,
            start,
            dc_act360,
        )
        .expect("should succeed");

        // Should match exact calculation: exp(-hazard * t)
        // hazard = 0.01
        // t = t_end_act360
        let expected = (-0.01 * t_end_act360).exp();
        assert!(
            (survivals_correct[0] - expected).abs() < 1e-10,
            "Correct day count should yield exact match. Got {}, expected {}",
            survivals_correct[0],
            expected
        );

        // 2. Incorrect: Pass Act365F (simulating the bug)
        let survivals_mismatch = RevolvingCreditPricer::compute_dynamic_survival_at_dates(
            &spreads,
            &time_points,
            &cashflow_dates,
            recovery,
            start,
            DayCount::Act365F,
        )
        .expect("should succeed");

        assert!(
            (survivals_mismatch[0] - survivals_correct[0]).abs() > 1e-5,
            "Mismatching day counts should yield different results"
        );
    }

    #[test]
    fn captured_distribution_keeps_full_run_estimator() {
        let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let end = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

        let facility = RevolvingCredit::builder()
            .id("RC-UNIFIED-PATHS".into())
            .commitment(Money::from((1_000_000_i64, Currency::USD)))
            .drawn(Money::from((400_000_i64, Currency::USD)))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: 0.05 })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
                StochasticUtilizationSpec {
                    utilization_process: UtilizationProcess::MeanReverting {
                        theta: 0.5,
                        kappa: 0.75,
                        sigma: 0.05,
                        spread_sensitivity: 0.0,
                    },
                    mc_config: Some(McConfig {
                        credit_spread_process: CreditSpreadProcessSpec::Constant(0.0),
                        interest_rate_process: None,
                        correlation_matrix: None,
                        util_credit_corr: None,
                    }),
                },
            )))
            .instrument_pricing_overrides(
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                    .with_mc_paths(8),
            )
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.4)
            .build()
            .expect("facility should build");

        let disc_curve = DiscountCurve::builder("USD-OIS")
            .base_date(start)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (1.0, (-0.03f64).exp()),
                (5.0, (-0.03f64 * 5.0).exp()),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve should build");
        let market = MarketContext::new()
            .insert(disc_curve)
            .expect("insert market curve");

        let (details, paths) = captured(&facility, &market, start);
        assert_eq!(details.pv.num_paths, 8);
        assert_eq!(paths.paths.len(), 8);
        assert!(details.pv.std_dev.is_some());
        let summary = paths.distribution.expect("captured distribution");
        assert!(summary.min <= summary.median && summary.median <= summary.max);
        let plain = RevolvingCreditPricer::price_monte_carlo(&facility, &market, start)
            .expect("ordinary price");
        assert_eq!(plain.pv.mean, details.pv.mean);
        assert_eq!(plain.pv.stderr, details.pv.stderr);
        assert_eq!(plain.draw_option_cost.mean, details.draw_option_cost.mean);
        assert_eq!(
            plain.draw_option_cost.stderr,
            details.draw_option_cost.stderr
        );
    }

    /// Fewer than 2 estimators must be rejected: a single estimator has no
    /// variance estimate (previously produced NaN std error downstream).
    #[test]
    fn single_path_mc_is_rejected() {
        let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let end = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

        let result = RevolvingCredit::builder()
            .id("RC-ONE-PATH".into())
            .commitment(Money::from((1_000_000_i64, Currency::USD)))
            .drawn(Money::from((400_000_i64, Currency::USD)))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: 0.05 })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
                StochasticUtilizationSpec {
                    utilization_process: UtilizationProcess::MeanReverting {
                        theta: 0.5,
                        kappa: 0.75,
                        sigma: 0.05,
                        spread_sensitivity: 0.0,
                    },
                    mc_config: None,
                },
            )))
            .instrument_pricing_overrides(
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                    .with_mc_paths(1),
            )
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.4)
            .build();

        let err = result.expect_err("mc_paths = 1 must be rejected at construction");
        assert!(
            err.to_string().contains("mc_paths"),
            "error should mention mc_paths, got: {err}"
        );
    }

    /// Zero utilization volatility must freeze ONLY the utilization factor:
    /// the credit-spread (and rate) factors keep their own dynamics. The
    /// previous behavior skipped the discretization step entirely, silently
    /// freezing all three factors.
    #[test]
    fn zero_util_vol_freezes_only_the_utilization_factor() {
        let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let end = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

        let facility = RevolvingCredit::builder()
            .id("RC-ZEROVOL".into())
            .commitment(Money::from((1_000_000_i64, Currency::USD)))
            .drawn(Money::from((400_000_i64, Currency::USD)))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: 0.05 })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
                StochasticUtilizationSpec {
                    utilization_process: UtilizationProcess::MeanReverting {
                        theta: 0.5,
                        kappa: 0.75,
                        sigma: 0.0, // zero utilization vol
                        spread_sensitivity: 0.0,
                    },
                    mc_config: Some(McConfig {
                        // Genuinely stochastic credit spread.
                        credit_spread_process: CreditSpreadProcessSpec::Cir {
                            kappa: 0.5,
                            theta: 0.02,
                            sigma: 0.05,
                            initial: 0.02,
                        },
                        interest_rate_process: None,
                        correlation_matrix: None,
                        util_credit_corr: None,
                    }),
                },
            )))
            .instrument_pricing_overrides(
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                    .with_mc_paths(4),
            )
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.4)
            .build()
            .expect("facility");

        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(start)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (5.0, 1.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");

        let (_, paths) = captured(&facility, &market, start);
        let path = &paths.paths[0];
        let utilization: Vec<_> = path.states.chunks_exact(3).map(|s| s[0]).collect();
        let spreads: Vec<_> = path.states.chunks_exact(3).map(|s| s[2]).collect();

        // Utilization frozen at its initial value across the whole path…
        let u0 = utilization[0];
        assert!(
            utilization.iter().all(|&u| (u - u0).abs() < 1e-12),
            "utilization must be frozen with zero vol: {:?}",
            utilization
        );
        // …while the credit spread still diffuses.
        let s0 = spreads[0];
        assert!(
            spreads.iter().any(|&s| (s - s0).abs() > 1e-6),
            "credit spread must keep stepping with zero util vol: {:?}",
            spreads
        );
    }

    /// `ThreeFactorPathData::validate` must reject length mismatches with an
    /// error instead of letting downstream indexing panic.
    #[test]
    fn path_data_validation_rejects_mismatched_lengths() {
        let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let d2 = Date::from_calendar_date(2025, Month::July, 1).expect("valid date");

        let bad = ThreeFactorPathData {
            utilization_path: vec![0.4, 0.5],
            short_rate_path: vec![0.03], // wrong length
            credit_spread_path: vec![0.01, 0.01],
            time_points: vec![0.0, 0.5],
            payment_dates: vec![start, d2],
            bank_discounts: None,
        };
        let err = bad.validate().expect_err("length mismatch must error");
        assert!(err.to_string().contains("short_rate_path"), "got: {err}");

        let non_monotone = ThreeFactorPathData {
            utilization_path: vec![0.4, 0.5],
            short_rate_path: vec![0.03, 0.03],
            credit_spread_path: vec![0.01, 0.01],
            time_points: vec![0.5, 0.0],
            payment_dates: vec![start, d2],
            bank_discounts: None,
        };
        assert!(
            non_monotone.validate().is_err(),
            "non-increasing time_points must error"
        );
    }

    /// Regression test for parallel MC determinism.
    ///
    /// After parallelizing the Philox path loop with rayon, two runs with the
    /// same seed must produce bit-identical PVs and per-path values regardless
    /// of how many cores rayon uses to execute. This guards against any RNG
    /// substream initialization regressions or accidental order-dependence in
    /// the parallel `collect()` pipeline.
    #[test]
    fn parallel_mc_is_deterministic_across_runs() {
        let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let end = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

        let make_facility = || {
            RevolvingCredit::builder()
                .id("RC-DETERMINISM".into())
                .commitment(Money::from((1_000_000_i64, Currency::USD)))
                .drawn(Money::from((400_000_i64, Currency::USD)))
                .issue_date(start)
                .maturity(end)
                .rate(RateSpec::Fixed { rate: 0.05 })
                .day_count(DayCount::Act360)
                .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
                .frequency(Tenor::quarterly())
                .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
                .fees(RevolvingCreditFees::default())
                .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
                    StochasticUtilizationSpec {
                        utilization_process: UtilizationProcess::MeanReverting {
                            theta: 0.5,
                            kappa: 0.75,
                            // Exercise the utilization limits so antithetic averages
                            // retain measurable variation across independent groups.
                            sigma: 0.5,
                            spread_sensitivity: 0.0,
                        },
                        mc_config: Some(McConfig {
                            credit_spread_process: CreditSpreadProcessSpec::Constant(0.0),
                            interest_rate_process: None,
                            correlation_matrix: None,
                            util_credit_corr: None,
                        }),
                    },
                )))
                .instrument_pricing_overrides(
                    finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                        .with_mc_paths(32)
                        .with_mc_antithetic(true),
                )
                .discount_curve_id("USD-OIS".into())
                .recovery_rate(0.4)
                .build()
                .expect("facility should build")
        };

        let disc_curve = DiscountCurve::builder("USD-OIS")
            .base_date(start)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (1.0, (-0.03f64).exp()),
                (5.0, (-0.03f64 * 5.0).exp()),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve should build");
        let market = MarketContext::new()
            .insert(disc_curve)
            .expect("insert market curve");

        let (r1, paths1) = captured(&make_facility(), &market, start);
        let (r2, paths2) = captured(&make_facility(), &market, start);
        assert_eq!(paths1.paths.len(), paths2.paths.len());
        assert!(r1.pv.stderr.is_some_and(|se| se > 0.0));
        assert_eq!(r1.pv.stderr, r2.pv.stderr);
        // Mean PV must be bit-identical (same seed → same paths → same PVs).
        let m1 = r1.pv.mean.amount();
        let m2 = r2.pv.mean.amount();
        assert_eq!(
            m1.to_bits(),
            m2.to_bits(),
            "parallel MC must be deterministic for fixed seed; got mean1={m1} mean2={m2}"
        );
        for (i, (p1, p2)) in paths1.paths.iter().zip(paths2.paths.iter()).enumerate() {
            let v1 = p1.pv;
            let v2 = p2.pv;
            assert_eq!(
                v1.to_bits(),
                v2.to_bits(),
                "path {i} PV diverges between runs: {v1} vs {v2}"
            );
        }
    }

    /// The auto-synthesized default `McConfig` must embed adverse selection.
    ///
    /// For a risky borrower (hazard curve present) with no explicit
    /// `mc_config`, the synthesized config defaults to
    /// `util_credit_corr = DEFAULT_UTIL_CREDIT_CORR > 0`: paths where the
    /// credit spread widens also draw more, so exposure-at-default is higher
    /// than under independence and the lender PV must be LOWER than an
    /// otherwise-identical explicit config with `util_credit_corr = 0.0`
    /// (same seed, same synthesized credit process).
    #[test]
    fn default_config_embeds_adverse_selection_vs_explicit_zero_corr() {
        use finstack_quant_core::market_data::term_structures::HazardCurve;

        let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let end = Date::from_calendar_date(2027, Month::January, 1).expect("date");

        // Both facilities share one id, so they share the derived seed and the
        // comparison runs on common random numbers.
        let make_facility = |mc_config: Option<McConfig>| {
            RevolvingCredit::builder()
                .id("RC-ADVSEL".into())
                .commitment(Money::from((10_000_000_i64, Currency::USD)))
                .drawn(Money::from((5_000_000_i64, Currency::USD)))
                .issue_date(start)
                .maturity(end)
                .rate(RateSpec::Fixed { rate: 0.06 })
                .day_count(DayCount::Act360)
                .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
                .frequency(Tenor::quarterly())
                .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
                .fees(RevolvingCreditFees::default())
                .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
                    StochasticUtilizationSpec {
                        utilization_process: UtilizationProcess::MeanReverting {
                            theta: 0.6,
                            kappa: 0.5,
                            sigma: 0.25,
                            spread_sensitivity: 0.0,
                        },
                        mc_config,
                    },
                )))
                .instrument_pricing_overrides(
                    finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                        .with_mc_paths(2_000)
                        .with_mc_antithetic(true),
                )
                .discount_curve_id("USD-OIS".into())
                .credit_curve_id("BORROWER-HZ".into())
                .recovery_rate(0.4)
                .build()
                .expect("facility")
        };

        // Explicit config replicating the auto-synthesized default exactly,
        // except adverse selection is disabled (util_credit_corr = 0.0).
        let zero_corr_config = McConfig {
            correlation_matrix: None,
            credit_spread_process: CreditSpreadProcessSpec::MarketAnchored {
                credit_curve_id: "BORROWER-HZ".into(),
                kappa: 0.1,
                implied_vol: DEFAULT_CREDIT_SPREAD_IMPLIED_VOL,
                tenor_years: None,
            },
            interest_rate_process: None,
            util_credit_corr: Some(0.0),
        };

        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(start)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, (-0.03f64).exp()), (5.0, (-0.15f64).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        // Risky borrower: flat 5% hazard.
        let hz = HazardCurve::builder("BORROWER-HZ")
            .base_date(start)
            .recovery_rate(0.4)
            .day_count(DayCount::Act365F)
            .knots([(1.0, 0.05), (5.0, 0.05)])
            .build()
            .expect("hazard");
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(hz)
            .expect("insert market curve");

        let pv_default =
            RevolvingCreditPricer::price_monte_carlo(&make_facility(None), &market, start)
                .expect("default-config pricing")
                .pv
                .mean
                .amount();
        let pv_zero_corr = RevolvingCreditPricer::price_monte_carlo(
            &make_facility(Some(zero_corr_config)),
            &market,
            start,
        )
        .expect("zero-corr pricing")
        .pv
        .mean
        .amount();

        // Adverse selection increases expected drawn exposure at default, so
        // the lender's PV must be strictly lower under the default config.
        assert!(
            pv_default < pv_zero_corr,
            "default config (util_credit_corr = {DEFAULT_UTIL_CREDIT_CORR}) must \
             embed adverse selection and price BELOW the zero-correlation config: \
             default = {pv_default}, zero-corr = {pv_zero_corr}"
        );
    }

    fn seed_test_facility(
        model_config: finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
    ) -> finstack_quant_core::Result<RevolvingCredit> {
        let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let end = Date::from_calendar_date(2026, Month::January, 1).expect("date");
        RevolvingCredit::builder()
            .id("RC-SEED-LABEL".into())
            .commitment(Money::from((1_000_000_i64, Currency::USD)))
            .drawn(Money::from((400_000_i64, Currency::USD)))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: 0.05 })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
                StochasticUtilizationSpec {
                    utilization_process: UtilizationProcess::MeanReverting {
                        theta: 0.5,
                        kappa: 0.75,
                        sigma: 0.25,
                        spread_sensitivity: 0.0,
                    },
                    mc_config: Some(McConfig {
                        credit_spread_process: CreditSpreadProcessSpec::Constant(0.02),
                        interest_rate_process: None,
                        correlation_matrix: None,
                        util_credit_corr: None,
                    }),
                },
            )))
            .instrument_pricing_overrides(model_config)
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.4)
            .build()
    }

    fn seed_test_market() -> MarketContext {
        let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(start)
                    .day_count(DayCount::Act365F)
                    .knots([(0.0, 1.0), (5.0, (-0.15f64).exp())])
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve")
    }

    /// The revolver seeds from `model_config.mc_seed_scenario` through
    /// `derive_seed(facility_id, label)` instead of the former fixed seed 42.
    /// Reference: the same estimator run with the former fixed seed (42) must
    /// agree within four combined standard errors, and a different label must
    /// select different random streams.
    #[test]
    fn revolver_seed_comes_from_model_config_scenario() {
        use crate::revolving_credit::RevolvingCreditMcRun;
        use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

        let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let market = seed_test_market();
        let overrides = InstrumentPricingOverrides::default().with_mc_paths(2_000);
        let base_facility = seed_test_facility(overrides.clone()).expect("facility");
        let alt_facility = seed_test_facility(overrides.with_mc_seed_scenario("alt"))
            .expect("relabelled facility");

        let base = RevolvingCreditPricer::price_monte_carlo(&base_facility, &market, start)
            .expect("base")
            .pv;
        let alt = RevolvingCreditPricer::price_monte_carlo(&alt_facility, &market, start)
            .expect("relabelled")
            .pv;
        assert_ne!(
            base.mean.amount().to_bits(),
            alt.mean.amount().to_bits(),
            "mc_seed_scenario must select the random streams"
        );

        let fixed_seed = RevolvingCreditPricer::price_monte_carlo_with_run(
            &base_facility,
            &market,
            start,
            &RevolvingCreditMcRun {
                num_paths: 2_000,
                seed: 42,
                antithetic: false,
            },
        )
        .expect("fixed seed")
        .pv;
        assert_eq!(base.num_paths, 2_000);
        let tol = 4.0
            * base
                .stderr
                .expect("standard error")
                .hypot(fixed_seed.stderr.expect("standard error"));
        assert!(
            tol > 0.0,
            "the utilization process must be stochastic for this reference"
        );
        assert!(
            (base.mean.amount() - fixed_seed.mean.amount()).abs() <= tol,
            "derived-seed PV {} vs fixed-seed PV {} exceeds 4 standard errors {tol}",
            base.mean.amount(),
            fixed_seed.mean.amount()
        );
    }

    /// `mc_paths` counts independent estimators: an antithetic run simulates
    /// two mirrored paths per estimator and reports the estimator count.
    #[test]
    fn revolver_mc_paths_counts_independent_estimators() {
        use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

        let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let facility = seed_test_facility(
            InstrumentPricingOverrides::default()
                .with_mc_paths(16)
                .with_mc_antithetic(true),
        )
        .expect("facility");
        let (details, paths) = captured(&facility, &seed_test_market(), start);
        assert_eq!(paths.paths.len(), 32);
        assert_eq!(details.pv.num_paths, 16);
        assert_eq!(details.pv.num_simulated_paths, 32);
        for (id, path) in paths.paths.iter().enumerate() {
            assert_eq!(path.path_id, id);
            assert_eq!(path.partner, Some(id ^ 1));
            assert_eq!(path.group, id / 2);
            assert_eq!(path.antithetic, Some(id % 2 == 1));
        }
    }

    #[test]
    fn stochastic_spec_rejects_retired_sampling_keys() {
        let spec = StochasticUtilizationSpec {
            utilization_process: UtilizationProcess::MeanReverting {
                theta: 0.5,
                kappa: 0.75,
                sigma: 0.25,
                spread_sensitivity: 0.0,
            },
            mc_config: None,
        };
        let canonical = serde_json::to_value(&spec).expect("serialize");
        for (key, value) in [
            // schema-rejection-test: `draw_repay_spec.stochastic.num_paths`
            ("num_paths", serde_json::json!(1000)),
            // schema-rejection-test: `draw_repay_spec.stochastic.seed`
            ("seed", serde_json::json!(42)),
            // schema-rejection-test: `draw_repay_spec.stochastic.antithetic`
            ("antithetic", serde_json::json!(true)),
        ] {
            let mut retired = canonical.clone();
            retired
                .as_object_mut()
                .expect("object")
                .insert(key.to_string(), value);
            let err = serde_json::from_value::<StochasticUtilizationSpec>(retired)
                .expect_err("retired sampling key must be rejected");
            assert!(err.to_string().contains(key), "{err}");
        }
    }
}
