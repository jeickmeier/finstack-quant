//! Credit exposure metrics that make the undrawn commitment visible: exposure
//! at default, the expected loss embedded in the valuation, recovery01 and
//! jump-to-default.

use crate::revolving_credit::RevolvingCredit;
use crate::revolving_credit::types::{CreditSpreadProcessSpec, DrawRepaySpec};
use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::Date;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::sensitivities::recovery01::hazard_recovery01;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

use super::{drawn_at, undrawn_at};

/// Sum of distinct pending clean principal amounts economically retired on or
/// before `as_of` whose cash settlement date lies strictly after `as_of`.
fn pending_clean_principal(schedule: &CashFlowSchedule, as_of: Date) -> f64 {
    schedule
        .get_flows()
        .iter()
        .filter(|cf| {
            matches!(
                cf.get_kind(),
                CFKind::Notional | CFKind::Amortization | CFKind::PrePayment
            ) && cf.get_amount().amount() > 0.0
                && cf.get_date() > as_of
                && cf.get_balance_date().is_some_and(|bd| bd <= as_of)
        })
        .map(|cf| cf.get_amount().amount())
        .sum()
}

/// Immediate exposure components `(N_funded, N_pending, U, L)` at `as_of`.
struct ExposureSnapshot {
    n_funded: f64,
    n_pending: f64,
    undrawn: f64,
    lc_face: f64,
}

impl ExposureSnapshot {
    fn at(
        facility: &RevolvingCredit,
        schedule: Option<&CashFlowSchedule>,
        as_of: Date,
    ) -> finstack_quant_core::Result<Self> {
        let n_pending = schedule.map_or(0.0, |s| pending_clean_principal(s, as_of));
        if as_of >= facility.maturity {
            // Availability has expired at legal maturity; only pending clean
            // principal remains exposed to default.
            return Ok(Self {
                n_funded: 0.0,
                n_pending,
                undrawn: 0.0,
                lc_face: 0.0,
            });
        }
        let n_funded = drawn_at(facility, as_of, as_of)?.amount();
        let undrawn = undrawn_at(facility, as_of, n_funded)?;
        let lc_face = facility.lc_outstanding_at(as_of)?.amount();
        Ok(Self {
            n_funded,
            n_pending,
            undrawn,
            lc_face,
        })
    }

    fn ead(&self, q_u: f64, q_l: f64) -> f64 {
        self.n_funded + self.n_pending + q_u * self.undrawn + q_l * self.lc_face
    }

    fn prompt_default_cash(&self, recovery: f64, q_u: f64, q_l: f64) -> f64 {
        recovery * (self.n_funded + self.n_pending)
            + (recovery - 1.0) * (q_u * self.undrawn + q_l * self.lc_face)
    }
}

/// Exposure at default on the valuation date, in the facility currency:
/// `N + q_U * U + q_L * L` where `N` is funded par plus distinct pending clean
/// principal, `U` is available undrawn capacity net of LCs, and `L` is
/// outstanding eligible LC face (Record 12 §5).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct ExposureAtDefaultCalculator;

impl MetricCalculator for ExposureAtDefaultCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &RevolvingCredit = context.instrument_as()?;
        let as_of = context.as_of;
        let schedule = facility.raw_cashflow_schedule(&context.curves, as_of).ok();
        let snap = ExposureSnapshot::at(facility, schedule.as_ref(), as_of)?;
        let q_l = facility.lc.as_ref().map_or(0.0, |lc| lc.leq);
        Ok(snap.ead(facility.leq, q_l))
    }
}

/// Expected credit loss embedded in the valuation, in the facility currency:
/// `H_without_default_on_held_paths − H_live` (Record 12 §6).
///
/// Zero for a facility without an active credit route. A stochastic facility
/// is repriced on the exact same utilization, rate, and bank-discount paths
/// with survival set to 1 and no default leg, so the difference carries no
/// behavioral repricing artifact and works with `spread_sensitivity != 0.0`.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct ExpectedLossCalculator;

impl MetricCalculator for ExpectedLossCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &RevolvingCredit = context.instrument_as()?;
        if !has_active_credit_risk(facility) {
            return Ok(0.0);
        }
        let pv_risk_free = if facility.is_stochastic() {
            crate::revolving_credit::RevolvingCreditPricer::price_monte_carlo_risk_free(
                facility,
                &context.curves,
                context.as_of,
            )?
            .amount()
        } else {
            let mut risk_free = facility.clone();
            risk_free.credit_curve_id = None;
            risk_free.leq = 0.0;
            if let Some(lc) = risk_free.lc.as_mut() {
                lc.leq = 0.0;
            }
            risk_free.value(&context.curves, context.as_of)?.amount()
        };
        Ok(pv_risk_free - context.base_value.amount())
    }
}

/// Check whether a facility has active credit-default risk: either an explicit
/// `credit_curve_id` (Frozen Hazard / MarketAnchored) or an explicit stochastic
/// spread process that carries positive default intensity (CIR, MarketAnchored,
/// or Constant with positive spread). No-Default stochastic facilities return `false`.
fn has_active_credit_risk(facility: &RevolvingCredit) -> bool {
    if facility.credit_curve_id.is_some() {
        return true;
    }
    matches!(
        &facility.draw_repay_spec,
        DrawRepaySpec::Stochastic(spec)
            if spec.mc_config.as_ref().is_some_and(|c| !matches!(
                c.credit_spread_process,
                CreditSpreadProcessSpec::Constant(s) if s == 0.0
            ))
    )
}

/// The hazard curve of a facility priced with one, or the error saying it is not.
fn hazard_curve_id(
    facility: &RevolvingCredit,
    metric: &str,
) -> finstack_quant_core::Result<CurveId> {
    facility.credit_curve_id.clone().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "{metric} for revolving credit '{}' requires an explicit quote-replayable credit_curve_id",
            facility.id
        ))
    })
}

/// `recovery01`: quote-preserving PV change in currency per +1% (0.01 absolute)
/// move in recovery rate (Record 12 §9 & 2026-12-11 Owner Amendment).
///
/// Holds credit spread quotes constant, shocks recovery, and recalibrates the
/// hazard curve via [`hazard_recovery01`]. Facilities without a quote-replayable
/// `credit_curve_id` (including spread-driven stochastic facilities where holding
/// spread fixed while shocking `R` alters `s/(1-R)`) are rejected with an error.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Recovery01Calculator;

impl MetricCalculator for Recovery01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &RevolvingCredit = context.instrument_as()?;
        let as_of = context.as_of;
        let hazard_id = hazard_curve_id(facility, "recovery01")?;
        hazard_recovery01(
            context,
            hazard_id.as_str(),
            facility.discount_curve_id.clone(),
            Some(facility.recovery_rate),
            "Revolving credit Recovery01",
            |market, recovery| {
                let mut bumped = facility.clone();
                bumped.recovery_rate = recovery;
                bumped.value_raw(market, as_of)
            },
        )
    }
}

/// `jump_to_default`: value on immediate default less raw live holder PV, in
/// currency, from the lender's perspective (Record 12 §9).
///
/// ```text
/// K                = R * (N_funded + N_pending) + (R - 1) * (q_U * U + q_L * L)
/// jump_to_default  = K + H_surviving - H_live
/// ```
///
/// Requires an active issuer credit route (Frozen Hazard or Spread Driven);
/// No Default facilities return a validation error. When a quote override is
/// present on the facility, `H_live` is repriced on the raw live holder model
/// rather than subtracting a settlement quote mark.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct JumpToDefaultCalculator;

impl MetricCalculator for JumpToDefaultCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &RevolvingCredit = context.instrument_as()?;
        if !has_active_credit_risk(facility) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "jump_to_default for revolving credit '{}' requires an active credit route \
                 (credit_curve_id or active stochastic credit spread process)",
                facility.id
            )));
        }
        let as_of = context.as_of;
        let recovery = facility.recovery_rate;
        let schedule = facility.raw_cashflow_schedule(&context.curves, as_of)?;
        let snap = ExposureSnapshot::at(facility, Some(&schedule), as_of)?;
        let q_l = facility.lc.as_ref().map_or(0.0, |lc| lc.leq);
        let k_default = snap.prompt_default_cash(recovery, facility.leq, q_l);

        // Independently surviving same-day cash claims at the valuation phase.
        let h_surviving: f64 = if facility.includes_valuation_date_cashflows() {
            schedule
                .get_flows()
                .iter()
                .filter(|cf| cf.get_date() == as_of && cf.get_kind().is_cash_settlement())
                .map(|cf| cf.get_amount().amount())
                .sum()
        } else {
            0.0
        };

        // Never subtract a settlement quote mark: when quote overrides are set,
        // reprice the raw live holder PV directly.
        let quotes = &facility.instrument_pricing_overrides.market_quotes;
        let h_live =
            if quotes.quoted_clean_price_pct.is_some() || quotes.quoted_discount_margin.is_some() {
                let mut raw = facility.clone();
                raw.instrument_pricing_overrides
                    .market_quotes
                    .quoted_clean_price_pct = None;
                raw.instrument_pricing_overrides
                    .market_quotes
                    .quoted_discount_margin = None;
                raw.value_raw(&context.curves, as_of)?
            } else {
                context.base_value.amount()
            };

        Ok(k_default + h_surviving - h_live)
    }
}

#[cfg(test)]
mod stochastic_tests {
    use super::*;
    use crate::revolving_credit::{
        CreditSpreadProcessSpec, DrawRepaySpec, McConfig, StochasticUtilizationSpec,
        UtilizationProcess,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn rec12_arithmetic_ead_prompt_default_and_jtd() {
        use crate::loan_terms::LetterOfCreditSpec;
        use crate::revolving_credit::RevolvingCreditFees;
        use finstack_quant_core::market_data::term_structures::HazardCurve;

        // Record 12 independent arithmetic on production ExposureSnapshot:
        // C=100, D=40, L=10, N_pending=7 -> U=50, q_U=0.5, q_L=0.8 -> EAD=80.
        // R=0.4 -> K = 0.4*47 - 0.6*(25 + 8) = 18.8 - 19.8 = -1.0.
        let snap = ExposureSnapshot {
            n_funded: 40.0,
            n_pending: 7.0,
            undrawn: 50.0,
            lc_face: 10.0,
        };
        assert!((snap.ead(0.5, 0.8) - 80.0).abs() < 1e-12);
        assert!((snap.prompt_default_cash(0.4, 0.5, 0.8) - (-1.0)).abs() < 1e-12);

        // End-to-end production ExposureAtDefaultCalculator & JumpToDefaultCalculator
        // (ADR 0039): C=100, D=40, L=10 -> U=50, q_U=0.5, q_L=0.8, R=0.4, 0% coupon/fees,
        // flat DF=1.0, flat hazard lambda=0.02 over 1Y (ACT/365F, 365 days):
        //   EAD    = 40 + 0.5*50 + 0.8*10 = 73.0
        //   K      = 0.4*40 - 0.6*33 = -3.8
        //   H_live = 40*exp(-0.02) - 3.8*(1 - exp(-0.02)) = 39.132701890835882
        //   JTD    = K - H_live = -43.8*exp(-0.02)        = -42.932701890835882
        let as_of = date!(2025 - 01 - 02);
        let mut facility = RevolvingCredit::example().expect("example");
        facility.issue_date = as_of;
        facility.maturity = date!(2026 - 01 - 02);
        facility.calendar_id = Some("weekends_only".into());
        facility.commitment = Money::from((100_i64, Currency::USD));
        facility.drawn = Money::from((40_i64, Currency::USD));
        facility.rate = finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::ZERO,
        };
        facility.fees = RevolvingCreditFees::default();
        facility.scheduled_fees.clear();
        facility.lc = Some(LetterOfCreditSpec {
            sublimit: Money::from((20_i64, Currency::USD)),
            outstanding: Money::from((10_i64, Currency::USD)),
            events: Vec::new(),
            fee_bp: Some(0.0),
            fronting_fee_bp: 0.0,
            leq: 0.8,
        });
        facility.leq = 0.5;
        facility.recovery_rate = 0.4;
        facility.credit_curve_id = Some(CurveId::new("CORP-HAZARD"));
        facility.draw_repay_spec = DrawRepaySpec::Deterministic(Vec::new());

        let disc = DiscountCurve::builder(facility.discount_curve_id.clone())
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 1.0)])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("disc");
        let hazard = HazardCurve::builder("CORP-HAZARD")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.4)
            .knots([(1.0, 0.02), (2.0, 0.02)])
            .build()
            .expect("hazard");
        let market = MarketContext::new()
            .insert(disc)
            .expect("disc")
            .insert(hazard)
            .expect("hazard");

        let base = facility.value(&market, as_of).expect("base");
        assert!(
            (base.amount() - 39.132_701_890_835_88).abs() < 1e-10,
            "base={}",
            base.amount()
        );
        let mut ctx = MetricContext::new(
            Arc::new(facility.clone()),
            Arc::new(market.clone()),
            as_of,
            base,
            MetricContext::default_config(),
        );
        let ead = ExposureAtDefaultCalculator
            .calculate(&mut ctx)
            .expect("ead");
        assert!((ead - 73.0).abs() < 1e-12, "ead={ead}");
        let jtd = JumpToDefaultCalculator.calculate(&mut ctx).expect("jtd");
        assert!((jtd - (-42.932_701_890_835_88)).abs() < 1e-10, "jtd={jtd}");

        // Even with a clean-price quote override, JTD reprices raw live holder PV.
        facility
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(95.0);
        let mut quoted_ctx = MetricContext::new(
            Arc::new(facility),
            Arc::new(market),
            as_of,
            Money::from((38_i64, Currency::USD)),
            MetricContext::default_config(),
        );
        let jtd_quoted = JumpToDefaultCalculator
            .calculate(&mut quoted_ctx)
            .expect("jtd quoted");
        assert!(
            (jtd_quoted - (-42.932_701_890_835_88)).abs() < 1e-10,
            "jtd_quoted={jtd_quoted}"
        );
    }

    #[test]
    fn stochastic_spread_driven_revolver_jtd_succeeds_and_recovery01_errors() {
        let as_of = date!(2025 - 01 - 02);
        let mut facility = RevolvingCredit::example().expect("example");
        facility.issue_date = as_of;
        facility.maturity = date!(2026 - 01 - 02);
        facility.calendar_id = Some("weekends_only".into());
        facility.commitment = Money::from((10_000_000_i64, Currency::USD));
        facility.drawn = Money::from((4_000_000_i64, Currency::USD));
        facility.rate = finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        };
        facility.credit_curve_id = None;
        facility.recovery_rate = 0.40;
        facility.leq = 0.50;
        facility.instrument_pricing_overrides.model_config.mc_paths = Some(16);
        facility
            .instrument_pricing_overrides
            .model_config
            .mc_antithetic = Some(false);
        facility
            .instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("test".into());
        facility.draw_repay_spec = DrawRepaySpec::Stochastic(Box::new(StochasticUtilizationSpec {
            utilization_process: UtilizationProcess::MeanReverting {
                theta: 0.4,
                kappa: 1.0,
                sigma: 0.0,
                spread_sensitivity: 0.0,
            },
            mc_config: Some(McConfig {
                correlation_matrix: None,
                credit_spread_process: CreditSpreadProcessSpec::Constant(0.02),
                interest_rate_process: None,
                util_credit_corr: None,
            }),
        }));
        let disc = DiscountCurve::builder(facility.discount_curve_id.clone())
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (3.0, 0.88)])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("disc");
        let market = MarketContext::new().insert(disc).expect("market");
        let base = facility.value(&market, as_of).expect("base");
        let mut ctx = MetricContext::new(
            Arc::new(facility),
            Arc::new(market),
            as_of,
            base,
            MetricContext::default_config(),
        );
        // Immediate default: 0.40 * 4M + (0.40 - 1.0) * (0.50 * 6M) = 1.6M - 1.8M = -0.2M
        let jtd = JumpToDefaultCalculator.calculate(&mut ctx).expect("jtd");
        assert!(
            (jtd - (-200_000.0 - base.amount())).abs() < 1e-6,
            "jtd={jtd}"
        );
        // Record 12 §9 & 2026-12-11 Amendment: spread-driven stochastic facility
        // without a quote-replayable hazard curve must error on Recovery01.
        let r01_err = Recovery01Calculator
            .calculate(&mut ctx)
            .expect_err("recovery01 without quote-replayable credit_curve_id must fail");
        assert!(
            r01_err.to_string().contains("credit_curve_id"),
            "unexpected recovery01 error: {r01_err}"
        );
    }
}
