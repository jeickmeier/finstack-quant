//! Hazard-rate (intensity) bond pricer with fractional recovery of par (FRP).
//!
//! This engine prices non-callable defaultable bonds using a reduced-form
//! hazard-rate model with piecewise-constant hazard curve and **fractional
//! recovery of par**. Embedded exercise rights belong to the explicit
//! rates-credit model.
//!
//! Let:
//! - `D(as_of, t)` be the risk-free discount factor from valuation date to t.
//! - `S(t)` be the survival probability from the hazard curve.
//! - `R` be the recovery rate (fraction of outstanding notional).
//! - `CF_i` be signed canonical schedule cashflows (coupons + principal) at dates `T_i`.
//! - `N(t)` be the outstanding notional process (including amortization).
//!
//! Under deterministic rates and credit and FRP, the price at `as_of` is:
//! ```text
//! PV = Σ_i CF_i · D(as_of, T_i) · S(T_i)
//!    + R · Σ_k D(as_of, t_k) · S(t_k) · N(t_k) · W_k
//! ```
//! where:
//! - `W_k = λ_k · (1 - exp(-(r_k + s + λ_k)Δt_k)) /
//!   (r_k + s + λ_k)` is the exact within-step discounted default weight,
//! - `N(t_k)` is the canonical after-event balance at the start of the step,
//! - the ACT/365F grid contains every calendar date through the final adjusted
//!   payment date and treats `tree_steps` as a minimum resolution.
//!
//! Recovery is taken as a fraction of **outstanding notional** (par) during
//! each interval, which matches the fractional recovery of par convention used
//! in the two-factor rates+credit tree (`BondValuator`).
//!
//! # Settlement Convention
//!
//! Settlement days affect quote interpretation (accrued interest at settlement),
//! but the PV is always anchored at `as_of`. The quote engine handles
//! settlement-date accrued interest separately.

use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::money::Money;

use crate::rates_credit::{build_daily_bond_rates_credit_targets, frp_from_integrated_hazard};
use finstack_quant_cashflows::builder::CashFlowSchedule;

use crate::bond::Bond;

/// Resolve the hazard curve for the bond from its explicit
/// `credit_curve_id` opt-in.
///
/// Credit-risky pricing requires the instrument to name its hazard curve.
/// The previous implicit discovery (`discount_curve_id` /
/// `<discount_curve_id>-CREDIT` naming magic) could silently switch a
/// bond to credit-risky pricing just because a similarly-named hazard
/// curve existed in the market context.
pub(crate) fn require_hazard_curve(
    bond: &Bond,
    market: &MarketContext,
) -> Result<std::sync::Arc<HazardCurve>> {
    let credit_id = bond.credit_curve_id.as_ref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "credit-consuming bond pricing for '{}' requires an explicit credit_curve_id",
            bond.id.as_str()
        ))
    })?;
    market.get_hazard(credit_id.as_str())
}

/// Reject option-bearing bonds at the deterministic straight-bond leaf.
fn reject_embedded_options(bond: &Bond) -> Result<()> {
    if bond.has_exercise_rights() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "HazardBondEngine is a straight-bond leaf and cannot price embedded options \
             for bond '{}'; use the 'rates_credit' model for joint rates-credit optional pricing",
            bond.id.as_str()
        )));
    }
    Ok(())
}

/// Build pricing cashflows and the full internal schedule.
fn build_schedules(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
) -> Result<(Vec<(Date, Money)>, CashFlowSchedule)> {
    let schedule = bond.full_cashflow_schedule(market, as_of)?;
    if schedule.get_flows().iter().any(|flow| {
        matches!(
            flow.get_kind(),
            finstack_quant_core::cashflow::CFKind::Recovery
                | finstack_quant_core::cashflow::CFKind::DefaultedNotional
                | finstack_quant_core::cashflow::CFKind::AccruedOnDefault
                | finstack_quant_core::cashflow::CFKind::ProtectionPayment
        )
    }) {
        return Err(finstack_quant_core::Error::Validation(
            "the straight-bond hazard model requires promised performing cash and cannot combine explicit credit-event claims with fractional recovery of par".into()
        ));
    }
    let flows = bond.pricing_dated_cashflows_from_schedule(&schedule, as_of, as_of)?;
    Ok((flows, schedule))
}

#[cfg(test)]
fn price(bond: &Bond, market: &MarketContext, as_of: Date) -> Result<Money> {
    Ok(
        Money::new(price_raw(bond, market, as_of)?, bond.notional.currency())
            .expect("valid money fixture"),
    )
}

/// Price a bond using a hazard curve and return the unrounded PV.
#[cfg(test)]
pub(crate) fn price_raw(bond: &Bond, market: &MarketContext, as_of: Date) -> Result<f64> {
    price_raw_with_oas(bond, market, as_of, 0.0)
}

/// Price a non-callable hazard-rate bond with a constant OAS.
///
/// `oas_quote_decimal` follows the bond's configured OAS quote
/// compounding. The scalar FRP kernel converts it to a continuous spread
/// and applies it consistently to promised cash and within-step recovery.
pub(crate) fn price_raw_with_oas(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    oas_quote_decimal: f64,
) -> Result<f64> {
    price_with_components(bond, market, as_of, oas_quote_decimal, |_, _, _, _| Ok(()))
}

// The observer receives each day's cash factor and survival plus the recovery
// attributed to defaults during the interval ending on that day.
pub(crate) fn price_with_components(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    oas_quote_decimal: f64,
    mut observe: impl FnMut(Date, f64, f64, f64) -> Result<()>,
) -> Result<f64> {
    reject_embedded_options(bond)?;
    if !oas_quote_decimal.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard-rate OAS must be finite, got {oas_quote_decimal}"
        )));
    }
    let compounding = bond
        .instrument_pricing_overrides
        .model_config
        .oas_quote_compounding;
    if compounding != finstack_quant_core::math::Compounding::Continuous {
        return Err(finstack_quant_core::Error::Validation(format!(
            "a {compounding} OAS quote is not supported by the hazard-rate model; \
             quote the OAS as continuous"
        )));
    }
    let continuous_oas = oas_quote_decimal;
    let disc = market.get_discount(&bond.discount_curve_id)?;

    // Explicit hazard-rate pricing must fail loudly when credit market data
    // is missing; risk-free pricing belongs on the discounting model path.
    let hazard = require_hazard_curve(bond, market)?;
    let (flows, schedule) = build_schedules(bond, market, as_of)?;
    let Some(final_payment_date) = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_date() > as_of && flow.get_kind().is_cash_settlement())
        .map(|flow| flow.get_date())
        .max()
    else {
        return Ok(0.0);
    };
    let minimum_steps = bond
        .instrument_pricing_overrides
        .model_config
        .tree_steps
        .unwrap_or(1);
    let targets = build_daily_bond_rates_credit_targets(
        disc.as_ref(),
        hazard.as_ref(),
        as_of,
        final_payment_date,
        minimum_steps,
    )?;
    let steps = targets.times.len() - 1;
    let span_days = usize::try_from((final_payment_date - as_of).whole_days()).map_err(|_| {
        finstack_quant_core::Error::Validation(
            "hazard bond payment horizon exceeds supported grid size".to_string(),
        )
    })?;
    let substeps_per_day = steps / span_days;

    let mut remaining_cash = flows.into_iter().peekable();

    // `outstanding_by_date` is the canonical after-event balance replay;
    // it includes historical and future amortization, PIK, draws, and
    // repayments in schedule order.
    let outstanding_path = crate::bond::pricing::settlement::recovery_principal_path(&schedule)?;
    let mut outstanding = schedule.get_notional().initial.amount();
    let mut balance_cursor = 0;
    while balance_cursor < outstanding_path.len() && outstanding_path[balance_cursor].0 <= as_of {
        outstanding = outstanding_path[balance_cursor].1.amount();
        balance_cursor += 1;
    }

    let recovery = targets.recovery_rate;
    let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();
    let mut daily_recovery = finstack_quant_core::math::summation::NeumaierAccumulator::default();
    let mut step_intensity = 0.0;
    for step in 0..=steps {
        let oas_discount = (-continuous_oas * targets.times[step]).exp();
        let survival = targets.survival_probabilities[step];
        let cash_factor = targets.discount_factors[step] * survival * oas_discount;
        let day = step / substeps_per_day;
        let date = as_of + time::Duration::days(day as i64);
        if step % substeps_per_day == 0 {
            while let Some((_, amount)) = remaining_cash.next_if(|(payment, _)| *payment == date) {
                pv.add(amount.amount() * cash_factor)?;
            }
            observe(date, cash_factor, survival, daily_recovery.get_total()?)?;
            daily_recovery = Default::default();
            if step == steps {
                break;
            }
            while balance_cursor < outstanding_path.len()
                && outstanding_path[balance_cursor].0 <= date
            {
                outstanding = outstanding_path[balance_cursor].1.amount();
                balance_cursor += 1;
            }
            step_intensity = hazard
                .integrated_hazard_between_dates(date, date + time::Duration::DAY)?
                / substeps_per_day as f64;
        }

        // Opening face on the schedule is funded only at issuance. Position
        // direction is applied to the complete claim by the portfolio owner.
        if date >= bond.issue_date && recovery > 0.0 && outstanding != 0.0 {
            let log_interval_discount = targets.discount_factors[step + 1].ln()
                - targets.discount_factors[step].ln()
                - continuous_oas * (targets.times[step + 1] - targets.times[step]);
            let recovery_pv = cash_factor
                * recovery
                * outstanding
                * frp_from_integrated_hazard(log_interval_discount, step_intensity);
            pv.add(recovery_pv)?;
            daily_recovery.add(recovery_pv)?;
        }
    }

    if remaining_cash.next().is_some() {
        return Err(finstack_quant_core::Error::Validation(
            "bond payment dates could not be aligned to the hazard valuation grid".into(),
        ));
    }
    pv.get_total()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bond::pricing::discount;
    use crate::bond::pricing::tree::{TreePricer, bond_tree_settings};
    use crate::bond::{BondSettlementConvention, CallPut, CallPutSchedule, CashflowSpec};
    use finstack_quant_cashflows::builder::CouponType;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_core::{dates::Date, money::Money};
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::pricer::{ModelKey, PricingError};
    use finstack_quant_valuations_core::results::ValuationDetails;
    use time::Month;

    fn build_test_bond(issue: Date, maturity: Date) -> Bond {
        Bond::builder()
            .id("TEST_BOND_HAZARD".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(
                CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                    .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .credit_curve_id_opt(Some(CurveId::new("USD-CREDIT")))
            .instrument_pricing_overrides(
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
            )
            .attributes(Attributes::new())
            .build()
            .expect("Bond builder should succeed in hazard engine test")
    }

    fn build_flat_discount(issue: Date) -> DiscountCurve {
        DiscountCurve::builder("USD-OIS")
            .base_date(issue)
            .knots([(0.0, 1.0), (10.0, 0.8)])
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("DiscountCurve builder should succeed in hazard engine test")
    }

    fn build_flat_hazard(id: &str, issue: Date, lambda: f64, recovery: f64) -> HazardCurve {
        HazardCurve::builder(id)
            .base_date(issue)
            .recovery_rate(recovery)
            .knots([(10.0, lambda)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("HazardCurve builder should succeed in hazard engine test")
    }

    fn build_pik_bond(issue: Date, maturity: Date) -> Bond {
        let mut spec = CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
            .expect("finite test coupon");
        if let CashflowSpec::Fixed(ref mut inner) = spec {
            inner.coupon_type = CouponType::Pik;
        }
        Bond::builder()
            .id("TEST_PIK_BOND_HAZARD".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(spec)
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .credit_curve_id_opt(Some(CurveId::new("USD-CREDIT")))
            .instrument_pricing_overrides(
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
            )
            .attributes(Attributes::new())
            .build()
            .expect("PIK bond builder should succeed in hazard engine test")
    }

    #[test]
    fn hazard_zero_matches_discounting_for_plain_bond() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

        let bond = build_test_bond(issue, maturity);
        let disc = build_flat_discount(issue);
        let hazard_zero = build_flat_hazard("USD-CREDIT", issue, 0.0, 0.4);

        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(hazard_zero)
            .expect("insert market curve");

        let pv_rf =
            discount::price_with_oas(&bond, &market, issue, 0.0).expect("RF price should succeed");
        let pv_haz = price(&bond, &market, issue).expect("Hazard price should succeed");

        let diff = (pv_rf - pv_haz.amount()).abs();
        assert!(
            diff < 1e-6,
            "Hazard price with zero intensity should match risk-free price; diff={}",
            diff
        );
    }

    /// Same-day cashflow handling must be consistent across the discount and
    /// hazard engines. The unified convention **excludes** cashflows dated
    /// exactly on `as_of` (settlement convention, strict `d > as_of`),
    /// matching the tree and YTM engines. With a zero hazard intensity the
    /// two engines must agree to floating-point precision even when a coupon
    /// lands exactly on the valuation date.
    #[test]
    fn hazard_zero_matches_discounting_with_cashflow_on_as_of() {
        // Issue one year before `as_of` with an annual coupon, so a coupon
        // falls exactly on `as_of`.
        let issue = Date::from_calendar_date(2024, Month::January, 1).expect("valid date");
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");

        let bond = Bond::builder()
            .id("TEST_BOND_HAZARD_ONDATE".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(
                CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Act365F)
                    .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .credit_curve_id_opt(Some(CurveId::new("USD-CREDIT")))
            .instrument_pricing_overrides(
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
            )
            .attributes(Attributes::new())
            .build()
            .expect("Bond builder should succeed");

        let disc = build_flat_discount(issue);
        let hazard_zero = build_flat_hazard("USD-CREDIT", issue, 0.0, 0.4);
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(hazard_zero)
            .expect("insert market curve");

        // The unified settlement convention excludes the on-`as_of` coupon
        // from buyer flows.
        let flows = bond
            .pricing_dated_cashflows(&market, as_of)
            .expect("cashflows");
        assert!(
            flows.iter().all(|(d, _)| *d > as_of),
            "settlement convention: cashflows dated on as_of must be excluded"
        );

        let pv_rf =
            discount::price_with_oas(&bond, &market, as_of, 0.0).expect("RF price should succeed");
        let pv_haz = price(&bond, &market, as_of).expect("Hazard price should succeed");

        let diff = (pv_rf - pv_haz.amount()).abs();
        assert!(
            diff < 1e-6,
            "zero-hazard price must match the discounting engine when a coupon \
             lands on as_of; pv_rf={}, pv_haz={}, diff={}",
            pv_rf,
            pv_haz.amount(),
            diff
        );
    }

    #[test]
    fn hazard_pricing_requires_hazard_curve() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

        let bond = build_test_bond(issue, maturity);
        let market = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve");

        let err = price(&bond, &market, issue)
            .expect_err("hazard pricing should reject missing hazard curve");

        assert!(
            err.to_string().contains("USD-CREDIT"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn straight_hazard_leaf_rejects_embedded_options() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");
        let mut callable = build_test_bond(issue, maturity);
        callable.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: Date::from_calendar_date(2027, Month::January, 1).expect("valid call date"),
                end: Date::from_calendar_date(2027, Month::January, 1).expect("valid call date"),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        let market = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert(build_flat_hazard("USD-CREDIT", issue, 0.02, 0.4))
            .expect("insert market curve");

        let err = price_raw(&callable, &market, issue)
            .expect_err("straight hazard leaf must reject embedded options");
        assert!(
            err.to_string().contains("straight-bond leaf"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn explicit_registry_model_matrix_preserves_rates_and_credit_boundaries() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");
        let exercise =
            Date::from_calendar_date(2027, Month::January, 1).expect("valid exercise date");
        let bullet = build_test_bond(issue, maturity);
        let mut callable = bullet.clone();
        callable.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: exercise,
                end: exercise,
                price_pct_of_par: 90.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });

        // The rates-only tree reads its Hull-White pair from the pre-fitted
        // market scalars, leaving the joint model's overrides deterministic.
        let (kappa_key, sigma_key) =
            finstack_quant_models::rates::hull_white::hw1f_scalar_keys("USD-OIS");
        let discount_only = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert_price(
                kappa_key.as_str(),
                finstack_quant_core::market_data::scalars::MarketScalar::unitless(0.03)
                    .expect("valid scalar"),
            )
            .insert_price(
                sigma_key.as_str(),
                finstack_quant_core::market_data::scalars::MarketScalar::unitless(0.01)
                    .expect("valid scalar"),
            );
        let credit_market = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert(build_flat_hazard("USD-CREDIT", issue, 0.02, 0.4))
            .expect("insert market curve");
        let registry = crate::FIXED_INCOME.pricers();
        let options = finstack_quant_valuations_core::instruments::PricingOptions::default();

        let discounting = registry
            .price_with_metrics(
                &bullet,
                ModelKey::Discounting,
                &discount_only,
                issue,
                &[],
                options.clone(),
            )
            .expect("straight bond must support explicit discounting");
        let hazard = registry
            .price_with_metrics(
                &bullet,
                ModelKey::HazardRate,
                &credit_market,
                issue,
                &[],
                options.clone(),
            )
            .expect("straight bond must support explicit hazard pricing");
        assert!(discounting.value.amount().is_finite());
        assert!(hazard.value.amount().is_finite());

        for model in [ModelKey::Discounting, ModelKey::HazardRate] {
            let err = registry
                .price_with_metrics(
                    &callable,
                    model,
                    &credit_market,
                    issue,
                    &[],
                    options.clone(),
                )
                .expect_err("straight-bond model must reject callable bonds");
            assert!(
                matches!(err, PricingError::InvalidInput { .. }),
                "{model} callable rejection must remain typed, got {err:?}"
            );
        }

        let tree_with_credit_id = registry
            .price_with_metrics(
                &callable,
                ModelKey::Tree,
                &discount_only,
                issue,
                &[],
                options.clone(),
            )
            .expect("rates-only tree must not require an attached credit curve");
        let mut rates_only_callable = callable.clone();
        rates_only_callable.credit_curve_id = None;
        let tree_without_credit_id = registry
            .price_with_metrics(
                &rates_only_callable,
                ModelKey::Tree,
                &discount_only,
                issue,
                &[],
                options.clone(),
            )
            .expect("rates-only tree must price without a credit curve id");
        assert!(
            (tree_with_credit_id.value.amount() - tree_without_credit_id.value.amount()).abs()
                < 1.0e-9,
            "Tree must remain rates-only when the instrument also names a credit curve"
        );

        let missing_hazard = registry
            .price_with_metrics(
                &callable,
                ModelKey::RatesCredit,
                &discount_only,
                issue,
                &[],
                options,
            )
            .expect_err("joint rates-credit pricing must require its hazard curve");
        assert!(
            matches!(missing_hazard, PricingError::MissingMarketData { .. }),
            "missing joint-model hazard data must remain typed, got {missing_hazard:?}"
        );
    }

    #[test]
    fn explicit_rates_credit_registry_values_calls_puts_and_raw_path() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");
        let exercise =
            Date::from_calendar_date(2027, Month::January, 1).expect("valid exercise date");
        let mut bullet = build_test_bond(issue, maturity);
        bullet.instrument_pricing_overrides.model_config.tree_steps = Some(20);

        let mut callable = bullet.clone();
        callable.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: exercise,
                end: exercise,
                price_pct_of_par: 80.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });

        let mut puttable = bullet.clone();
        puttable.call_put = Some(CallPutSchedule {
            calls: Vec::new(),
            puts: vec![CallPut {
                start: exercise,
                end: exercise,
                price_pct_of_par: 130.0,
                make_whole: None,
            }],
        });

        let market = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert(build_flat_hazard("USD-CREDIT", issue, 0.02, 0.4))
            .expect("insert market curve");
        let registry = crate::FIXED_INCOME.pricers();
        let price = |bond: &Bond| {
            registry
                .price_with_metrics(
                    bond,
                    ModelKey::RatesCredit,
                    &market,
                    issue,
                    &[],
                    finstack_quant_valuations_core::instruments::PricingOptions::default(),
                )
                .expect("explicit rates-credit pricing")
                .value
                .amount()
        };

        let bullet_pv = price(&bullet);
        let callable_pv = price(&callable);
        let puttable_pv = price(&puttable);
        assert!(
            callable_pv < bullet_pv,
            "issuer call must lower holder value: callable={callable_pv}, bullet={bullet_pv}"
        );
        assert!(
            puttable_pv > bullet_pv,
            "holder put must raise holder value: puttable={puttable_pv}, bullet={bullet_pv}"
        );

        let default_pv = callable
            .value(&market, issue)
            .expect("default callable valuation")
            .amount();
        assert!(
            (callable_pv - default_pv).abs() < 1e-9,
            "explicit rates-credit and default bond policy must share the option-aware tree"
        );

        let raw_registered = registry
            .price_raw(&callable, ModelKey::RatesCredit, &market, issue)
            .expect("registered raw rates-credit valuation");
        let raw_default = callable
            .value_raw(&market, issue)
            .expect("default raw callable valuation");
        assert!(
            (raw_registered - raw_default).abs() < 1e-9,
            "registered and default raw paths must share the option-aware rates-credit tree"
        );
    }

    #[test]
    fn stochastic_rates_credit_bullet_surfaces_reproducibility_diagnostics() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let maturity = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
        let mut bond = build_test_bond(issue, maturity);
        bond.instrument_pricing_overrides.model_config.hazard_sigma = Some(0.01);
        bond.instrument_pricing_overrides.model_config.mc_paths = Some(8);
        bond.instrument_pricing_overrides.model_config.tree_steps = Some(4);
        let market = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert(build_flat_hazard("USD-CREDIT", issue, 0.02, 0.4))
            .expect("insert market curve");

        let result = crate::FIXED_INCOME
            .pricers()
            .price_with_metrics(
                &bond,
                ModelKey::RatesCredit,
                &market,
                issue,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("stochastic rates-credit bullet price");
        assert!(result.value.amount().is_finite());
        assert_eq!(result.get_metric("mc_num_paths"), Some(8.0));
        assert_eq!(result.get_metric("mc_num_simulated_paths"), Some(16.0));
        let Some(ValuationDetails::MonteCarlo(details)) = result.details else {
            panic!("stochastic rates-credit result must include Monte Carlo details");
        };
        assert_eq!(details.model_key, ModelKey::RatesCredit);
        assert_eq!(details.training_paths, 0);
        assert_eq!(details.training_simulated_paths, 0);
        assert_eq!(details.make_whole_training_paths, 0);
        assert_eq!(details.make_whole_training_simulated_paths, 0);
        assert_eq!(details.estimator_paths, 8);
        assert_eq!(details.simulated_paths, 16);
        assert!(details.time_grid.len() >= 366);
        assert_eq!(
            details.sampling,
            finstack_quant_models::monte_carlo::results::Sampling::Antithetic
        );
    }

    #[test]
    fn stochastic_quoted_oas_surfaces_reproducibility_diagnostics() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let maturity = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
        let mut bond = build_test_bond(issue, maturity);
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: Date::from_calendar_date(2025, Month::July, 1).expect("valid call date"),
                end: Date::from_calendar_date(2025, Month::July, 1).expect("valid call date"),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        bond.settlement_convention = Some(BondSettlementConvention {
            settlement_days: 2,
            ..Default::default()
        });
        bond.instrument_pricing_overrides.model_config.hazard_sigma = Some(0.01);
        bond.instrument_pricing_overrides.model_config.mc_paths = Some(32);
        bond.instrument_pricing_overrides.model_config.tree_steps = Some(4);
        bond.instrument_pricing_overrides.market_quotes.quoted_oas = Some(0.0025);
        let market = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert(build_flat_hazard("USD-CREDIT", issue, 0.02, 0.4))
            .expect("insert market curve");

        let result = crate::FIXED_INCOME
            .pricers()
            .price_with_metrics(
                &bond,
                ModelKey::RatesCredit,
                &market,
                issue,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("stochastic quoted-OAS hazard price");

        assert!(result.value.amount().is_finite());
        let expected_direct = TreePricer::rates_credit(bond_tree_settings(&bond))
            .price_at_oas(&bond, &market, issue, 25.0)
            .expect("direct as-of quoted-OAS value");
        assert!(
            (result.value.amount() - expected_direct).abs() < 1.0e-10,
            "quoted OAS must price on the as-of tree kernel rather than a settlement-date carry"
        );
        let expected_amount = bond
            .value_raw(&market, issue)
            .expect("canonical quoted-OAS value");
        assert!((result.value.amount() - expected_amount).abs() < 1.0e-10);
        assert_eq!(result.get_metric("mc_num_paths"), Some(32.0));
        assert_eq!(result.get_metric("mc_num_simulated_paths"), Some(64.0));
        let Some(ValuationDetails::MonteCarlo(details)) = result.details else {
            panic!("quoted OAS remains a stochastic model run with diagnostics");
        };
        assert_eq!(details.training_paths, 32);
        assert_eq!(details.training_simulated_paths, 64);
        assert_eq!(details.make_whole_training_paths, 0);
        assert_eq!(details.make_whole_training_simulated_paths, 0);
        assert_eq!(details.estimator_paths, 32);
        assert_eq!(details.simulated_paths, 64);
        assert!(details.standard_error.is_some_and(f64::is_finite));

        let mut clean_price = bond;
        clean_price
            .instrument_pricing_overrides
            .market_quotes
            .quoted_oas = None;
        clean_price
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(100.0);
        let clean_result = crate::FIXED_INCOME
            .pricers()
            .price_with_metrics(
                &clean_price,
                ModelKey::RatesCredit,
                &market,
                issue,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("quoted clean-price rates-credit value");
        assert!(clean_result.details.is_none());
    }

    #[test]
    fn explicit_hazard_validates_credit_before_quote_short_circuit() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");
        let mut quoted = build_test_bond(issue, maturity);
        quoted
            .instrument_pricing_overrides
            .market_quotes
            .quoted_dirty_price_currency = Some(1_000_000.0);
        let market = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve");
        let registry = crate::FIXED_INCOME.pricers();

        let missing_curve = registry
            .price_with_metrics(
                &quoted,
                ModelKey::HazardRate,
                &market,
                issue,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect_err("quoted hazard bond must still require its market hazard curve");
        assert!(
            matches!(missing_curve, PricingError::MissingMarketData { .. }),
            "missing hazard curve must retain its typed error, got {missing_curve:?}"
        );

        quoted.credit_curve_id = None;
        let missing_id = registry
            .price_with_metrics(
                &quoted,
                ModelKey::HazardRate,
                &market,
                issue,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect_err("explicit hazard model must require credit_curve_id");
        assert!(
            matches!(missing_id, PricingError::InvalidInput { .. }),
            "missing credit_curve_id must be invalid input, got {missing_id:?}"
        );
    }

    #[test]
    fn higher_hazard_produces_lower_price() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

        let bond = build_test_bond(issue, maturity);
        let hazard_low = build_flat_hazard("USD-CREDIT", issue, 0.01, 0.4);
        let hazard_high = build_flat_hazard("USD-CREDIT", issue, 0.05, 0.4);

        let market_low = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert(hazard_low)
            .expect("insert market curve");
        let market_high = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert(hazard_high)
            .expect("insert market curve");

        let pv_low = price(&bond, &market_low, issue).expect("Low hazard price succeeds");
        let pv_high = price(&bond, &market_high, issue).expect("High hazard price succeeds");

        assert!(
            pv_high.amount() < pv_low.amount(),
            "Price with higher hazard should be lower (pv_high={}, pv_low={})",
            pv_high.amount(),
            pv_low.amount()
        );
    }

    #[test]
    fn higher_recovery_increases_price() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

        let bond = build_test_bond(issue, maturity);
        let hazard_low_recovery = build_flat_hazard("USD-CREDIT", issue, 0.03, 0.0);
        let hazard_high_recovery = build_flat_hazard("USD-CREDIT", issue, 0.03, 1.0);

        let market_low_r = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert(hazard_low_recovery)
            .expect("insert market curve");
        let market_high_r = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert(hazard_high_recovery)
            .expect("insert market curve");

        let pv_low_r =
            price(&bond, &market_low_r, issue).expect("Low recovery hazard price succeeds");
        let pv_high_r =
            price(&bond, &market_high_r, issue).expect("High recovery hazard price succeeds");

        assert!(
            pv_high_r.amount() > pv_low_r.amount(),
            "Price with higher recovery should be higher (pv_high={}, pv_low={})",
            pv_high_r.amount(),
            pv_low_r.amount()
        );
    }

    #[test]
    fn quote_engine_works_for_bond_with_hazard_curve() {
        use crate::BondQuoteInput;
        use crate::bond::pricing::quote_conversions::compute_quotes;
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

        let bond = build_test_bond(issue, maturity);
        let market = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert(build_flat_hazard("USD-CREDIT", issue, 0.02, 0.4))
            .expect("insert market curve");

        // Use a simple clean price quote; the quote engine should handle bonds
        // with hazard curves present in the MarketContext without error.
        let quotes = compute_quotes(
            &bond,
            &market,
            issue,
            BondQuoteInput::CleanPricePct(99.5),
            finstack_quant_valuations_core::instruments::PricingOptions::default()
                .with_model(ModelKey::HazardRate),
        )
        .expect("Quote engine should work for bonds with hazard curves");

        assert!(
            (quotes.clean_price_pct - 99.5).abs() < 1e-9,
            "Clean price pct should reflect the input quote"
        );
        // Basic sanity: core yield/spread metrics should be populated.
        assert!(quotes.ytm.is_some(), "YTM should be computed");
        assert!(
            quotes.z_spread.is_some(),
            "Z-spread should be computed for quoted bond"
        );
    }

    #[test]
    fn hazard_zero_matches_discounting_for_pik_bond() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

        let bond = build_pik_bond(issue, maturity);
        let disc = build_flat_discount(issue);
        let hazard_zero = build_flat_hazard("USD-CREDIT", issue, 0.0, 0.4);

        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(hazard_zero)
            .expect("insert market curve");

        let pv_rf =
            discount::price_with_oas(&bond, &market, issue, 0.0).expect("RF price should succeed");
        let pv_haz = price(&bond, &market, issue).expect("Hazard price should succeed");

        let diff = (pv_rf - pv_haz.amount()).abs();
        assert!(
            diff < 1e-6,
            "PIK hazard price with zero intensity should match risk-free price; \
             pv_rf={}, pv_haz={}, diff={}",
            pv_rf,
            pv_haz.amount(),
            diff
        );
    }

    #[test]
    fn pik_recovery_uses_accreted_notional() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

        let cash_bond = build_test_bond(issue, maturity);
        let pik_bond = build_pik_bond(issue, maturity);

        let lambda = 0.05;
        let recovery = 0.4;
        let market = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert(build_flat_hazard("USD-CREDIT", issue, lambda, recovery))
            .expect("insert market curve");

        let pv_cash = price(&cash_bond, &market, issue).expect("Cash bond price succeeds");
        let pv_pik = price(&pik_bond, &market, issue).expect("PIK bond price succeeds");

        // With zero recovery, isolate the alive-leg difference.
        let market_no_rec = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert(build_flat_hazard("USD-CREDIT", issue, lambda, 0.0))
            .expect("insert market curve");

        let pv_cash_norec =
            price(&cash_bond, &market_no_rec, issue).expect("Cash bond no-recovery price");
        let pv_pik_norec =
            price(&pik_bond, &market_no_rec, issue).expect("PIK bond no-recovery price");

        // Recovery benefit = PV(with recovery) - PV(without recovery)
        let rec_benefit_cash = pv_cash.amount() - pv_cash_norec.amount();
        let rec_benefit_pik = pv_pik.amount() - pv_pik_norec.amount();

        // PIK accretes notional above par, so its recovery base is larger on
        // average → the PIK recovery benefit must exceed the cash bond's.
        assert!(
            rec_benefit_pik > rec_benefit_cash,
            "PIK recovery benefit ({:.2}) should exceed cash bond recovery benefit ({:.2}) \
             because PIK accretes notional above par",
            rec_benefit_pik,
            rec_benefit_cash
        );
    }

    #[test]
    fn pik_higher_hazard_produces_lower_price() {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

        let bond = build_pik_bond(issue, maturity);

        let market_low = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert(build_flat_hazard("USD-CREDIT", issue, 0.01, 0.4))
            .expect("insert market curve");
        let market_high = MarketContext::new()
            .insert(build_flat_discount(issue))
            .expect("insert market curve")
            .insert(build_flat_hazard("USD-CREDIT", issue, 0.05, 0.4))
            .expect("insert market curve");

        let pv_low = price(&bond, &market_low, issue).expect("Low hazard price succeeds");
        let pv_high = price(&bond, &market_high, issue).expect("High hazard price succeeds");

        assert!(
            pv_high.amount() < pv_low.amount(),
            "PIK price with higher hazard should be lower (pv_high={}, pv_low={})",
            pv_high.amount(),
            pv_low.amount()
        );
    }

    #[test]
    fn local_intensity_preserves_small_default_mass_and_zero_terminal_survival() {
        let issue = time::macros::date!(2025 - 04 - 02);
        let maturity = time::macros::date!(2026 - 04 - 02);
        let bond = build_test_bond(issue, maturity);
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(issue)
            .knots([(0.0, 1.0), (2.0, 1.0)])
            .interp(InterpStyle::LogLinear)
            .day_count(DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        for hazard in [2_f64.powi(-54), 1000.0] {
            let market = MarketContext::new()
                .insert(discount.clone())
                .unwrap()
                .insert(build_flat_hazard("USD-CREDIT", issue, hazard, 0.4))
                .unwrap();
            let mut recovery = 0.0;
            price_with_components(&bond, &market, issue, 0.0, |_, _, _, value| {
                recovery += value;
                Ok(())
            })
            .unwrap();
            let expected = 400_000.0 * -(-hazard).exp_m1();
            assert!(
                (recovery - expected).abs() <= 1e-12 * expected,
                "{recovery} vs {expected}"
            );
        }
    }

    #[test]
    fn remote_origin_survival_underflow_still_prices_the_living_claim() {
        let issue = Date::from_calendar_date(2020, Month::January, 1).expect("valid date");
        let as_of = Date::from_calendar_date(2100, Month::January, 1).expect("valid date");
        let maturity = Date::from_calendar_date(2110, Month::January, 1).expect("valid date");

        let bond = build_test_bond(issue, maturity);
        // Need a discount curve that extends past `as_of` so PV anchoring
        // works at a far-future as_of.
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(issue)
            .knots([(0.0, 1.0), (100.0, 0.01)])
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("DiscountCurve builder should succeed");
        // lambda = 10/year, FlatForward extrapolation. S(80y) = exp(-800) = 0.
        let hazard = build_flat_hazard("USD-CREDIT", issue, 10.0, 0.4);
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(hazard)
            .expect("insert market curve");

        let value = price(&bond, &market, as_of).expect("locally conditioned price");
        assert!(value.amount() > 0.0);
    }
}
