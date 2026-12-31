use super::*;
use crate::cds::CreditDefaultSwap;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

#[test]
fn expected_loss_conditions_on_survival_even_below_the_old_floor() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::{context::MarketContext, term_structures::HazardCurve};
    use finstack_quant_core::money::Money;
    use std::sync::Arc;
    use time::macros::date;

    let base = date!(1900 - 01 - 01);
    let as_of = date!(2025 - 01 - 01);
    let end = date!(2026 - 01 - 01);
    let mut cds = CreditDefaultSwap::example().expect("example");
    cds.premium_leg.end = end;
    cds.notional = Money::new(10_000_000.0, Currency::USD).expect("notional");
    cds.protection_leg.recovery_rate = 0.4;
    // One year conditional exponential loss on USD 6m LGD, rounded only to binary64.
    for (tail_hazard, expected) in [
        (0.0, 0.0),
        (0.02, 118_807.960_159_468_19),
        (10.0, 5_999_727.600_421_425),
    ] {
        let hazard = HazardCurve::builder(cds.protection_leg.credit_curve_id.clone())
            .base_date(base)
            .knots([(100.0, 7.0), (101.0, tail_hazard)])
            .recovery_rate(0.4)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("curve");
        assert!(hazard.sp_on_date(as_of).expect("survival") < 1e-12);
        let market = Arc::new(
            MarketContext::new()
                .insert(hazard)
                .expect("insert market curve"),
        );
        let mut context = MetricContext::new(
            Arc::new(cds.clone()),
            Arc::clone(&market),
            as_of,
            Money::new(0.0, Currency::USD).expect("mark"),
            MetricContext::default_config(),
        );
        let actual = ExpectedLossCalculator.calculate(&mut context).expect("EL");
        assert!((actual - expected).abs() < 1e-8);
        let mut matured = MetricContext::new(
            Arc::new(cds.clone()),
            market,
            end,
            Money::new(0.0, Currency::USD).expect("mark"),
            MetricContext::default_config(),
        );
        assert_eq!(
            ExpectedLossCalculator
                .calculate(&mut matured)
                .expect("matured"),
            0.0
        );
    }
}

#[test]
fn cds_quote_override_returns_provider_contract() {
    let mut cds = CreditDefaultSwap::example().expect("example");
    cds.instrument_pricing_overrides.market_quotes.cds_quote_bp = Some(321.0);
    let request = deal_quote_override(&cds).expect("deal quote override");
    assert_eq!(request.contract_end, cds.premium_leg.end);
    assert_eq!(request.spread_bp, 321.0);
}

#[test]
fn forward_loss_excludes_prior_defaults_without_reconditioning() -> finstack_quant_core::Result<()>
{
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::{context::MarketContext, term_structures::HazardCurve};
    use finstack_quant_core::money::Money;
    use std::sync::Arc;
    use time::macros::date;

    let as_of = date!(2025 - 01 - 01);
    let mut cds = CreditDefaultSwap::example()?;
    cds.premium_leg.end = date!(2026 - 01 - 01);
    cds.protection_effective_date = Some(date!(2025 - 12 - 31));
    cds.validate()?;
    let hazard = HazardCurve::flat("CORP-HAZARD", as_of, 0.02, 0.40, DayCount::Act365F)?;
    let market = Arc::new(MarketContext::new().insert(hazard)?);
    let mut context = MetricContext::new(
        Arc::new(cds),
        market,
        as_of,
        Money::from((0_i64, finstack_quant_core::currency::Currency::USD)),
        MetricContext::default_config(),
    );
    // USD 6m loss, 364 days survival then one day of covered 2% hazard.
    // Offline Decimal exponentials (50 digits), 1e-8 USD for binary64 rounding.
    let actual = ExpectedLossCalculator.calculate(&mut context)?;
    assert!((actual - 322.265_927_196_306_6).abs() < 1e-8, "{actual}");
    Ok(())
}

#[test]
fn spread_gamma_rejects_an_unrepresentable_decimal_step() -> finstack_quant_core::Result<()> {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides;
    use std::sync::Arc;
    let mut context = MetricContext::new(
        Arc::new(CreditDefaultSwap::example()?),
        Arc::new(MarketContext::new()),
        time::macros::date!(2025 - 01 - 01),
        Money::from((0_i64, finstack_quant_core::currency::Currency::USD)),
        MetricContext::default_config(),
    );
    context.set_metric_pricing_overrides(Some(
        MetricPricingOverrides::default().with_credit_spread_bump_bp(1e-200),
    ));
    let error = spread_gamma::SpreadGammaCalculator
        .calculate(&mut context)
        .expect_err("squared decimal bump underflows");
    assert!(
        error
            .to_string()
            .contains("unrepresentable CDS spread gamma step"),
        "{error}"
    );
    Ok(())
}
