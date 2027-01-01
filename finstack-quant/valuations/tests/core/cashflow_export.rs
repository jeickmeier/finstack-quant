//! The cashflow exporter over built-in instruments: reconciliation,
//! rejection of non-decomposable values and the explain trace.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::cashflow_export::*;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use finstack_quant_valuations::instruments::fixed_income::structured_credit::StructuredCredit;
use finstack_quant_valuations::instruments::fx::fx_swap::FxSwap;
use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
use finstack_quant_valuations::instruments::pricing_overrides::ScenarioPricingOverrides;
use finstack_quant_valuations::pricer::ModelKey;
use std::sync::Arc;
use time::Month;
use time::macros::date;

/// Parse a canonical instrument envelope and export its cashflows as JSON.
fn instrument_cashflows_json(
    instrument_json: &str,
    market: &MarketContext,
    as_of: &str,
    model: &str,
) -> finstack_quant_core::Result<String> {
    let instrument = finstack_quant_valuations::pricer::parse_boxed_instrument_from_json(
        instrument_json,
        None,
        None,
    )?;
    let envelope = instrument_cashflows(instrument.as_instrument(), market, as_of, model)?;
    Ok(serde_json::to_string(&envelope).expect("serialize cashflow envelope"))
}

fn serialize_bond(bond: &Bond) -> String {
    let envelope = InstrumentEnvelope {
        schema: finstack_quant_valuations::instruments::envelope::InstrumentSchema::CURRENT,
        instrument: InstrumentJson::Bond(bond.clone()),
    };
    serde_json::to_string(&envelope).expect("serialize bond envelope")
}

#[test]
fn cashflow_export_rejects_exercise_contingent_bond_rows() {
    let bond = Bond::example_callable().expect("callable example");
    for model in ["discounting", "hazard_rate"] {
        let err = instrument_cashflows_json(
            &serialize_bond(&bond),
            &MarketContext::new(),
            "2025-01-01",
            model,
        )
        .expect_err("static rows cannot represent exercise-contingent value");

        assert!(
            err.to_string().contains("exercise-contingent value"),
            "unexpected error for {model}: {err}"
        );
    }
}

#[test]
fn revolving_credit_credit_risk_export_fails_instead_of_returning_false_reconciliation() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let maturity = Date::from_calendar_date(2026, Month::January, 1).expect("date");
    let facility = RevolvingCredit::builder()
        .id("RC-CASHFLOW-CREDIT".into())
        .commitment(Money::from((1_000_000_i64, Currency::USD)))
        .drawn(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(maturity)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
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
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("facility");
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve")
        .insert(
            HazardCurve::builder("USD-HZ")
                .base_date(as_of)
                .recovery_rate(0.4)
                .knots([(1.0, 0.20), (5.0, 0.20)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .build()
                .expect("hazard curve"),
        )
        .expect("insert market curve");
    let priced = facility
        .price_with_metrics(
            &market,
            as_of,
            &[],
            finstack_quant_valuations::instruments::PricingOptions::default()
                .with_model(ModelKey::Discounting)
                .with_explain(finstack_quant_core::explain::ExplainOpts::enabled()),
        )
        .expect("the valid mark survives unavailable optional decomposition");
    let trace = priced.explanation.expect("requested trace");
    assert!(trace.get_entries().is_empty());
    assert_eq!(trace.get_total_entries(), None);
    assert!(
        trace
            .get_unavailable_reason()
            .is_some_and(|reason| reason.contains("model-specific cashflow decomposition"))
    );

    let json = serde_json::to_string(&InstrumentEnvelope::new(InstrumentJson::RevolvingCredit(
        facility,
    )))
    .expect("serialize");

    let err = instrument_cashflows_json(&json, &market, "2025-01-01", "discounting")
        .expect_err("generic rows cannot represent the recovery leg");
    assert!(
        err.to_string()
            .contains("model-specific cashflow decomposition"),
        "unexpected error: {err}"
    );
}

#[test]
fn malformed_instrument_precedes_model_and_date_errors() {
    let mut deal = StructuredCredit::example().expect("example");
    deal.cleanup_call_decimal = Some(-0.5);
    let json = serde_json::to_string(&InstrumentEnvelope::new(InstrumentJson::StructuredCredit(
        Box::new(deal),
    )))
    .expect("serialize structured credit");

    let err = instrument_cashflows_json(&json, &MarketContext::new(), "not-a-date", "not-a-model")
        .expect_err("instrument validation must win");

    assert!(
        err.to_string().contains("cleanup_call_decimal"),
        "unexpected error ordering: {err}"
    );
}

#[test]
fn mixed_currency_fx_swap_rows_use_native_curves_and_reporting_currency_pv() {
    let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("date");
    let mut swap = FxSwap::example().expect("example");
    swap.far_date = date!(2024 - 12 - 31);
    swap.far_rate = 1.0;
    swap.scenario_pricing_overrides =
        ScenarioPricingOverrides::default().with_scenario_price_shock_decimal(-0.10);
    swap.notional = Money::from((100_000_000_i64, Currency::EUR));
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("fx quote");
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 0.95)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("usd curve"),
        )
        .expect("insert market curve")
        .insert(
            DiscountCurve::builder("EUR-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 0.98)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("eur curve"),
        )
        .expect("insert market curve")
        .insert_fx(FxMatrix::new(provider, None));
    let instrument = InstrumentEnvelope {
        schema: finstack_quant_valuations::instruments::envelope::InstrumentSchema::CURRENT,
        instrument: InstrumentJson::FxSwap(swap),
    };
    let json = serde_json::to_string(&instrument).expect("serialize fx swap");

    let payload = instrument_cashflows_json(&json, &market, "2024-01-01", "discounting")
        .expect("mixed-currency cashflow export");
    let envelope: InstrumentCashflowEnvelope =
        serde_json::from_str(&payload).expect("parse envelope");

    assert_eq!(envelope.currency, Currency::USD);
    assert!(envelope.reconciles_with_base_value);
    assert!(envelope.flows.iter().any(|row| {
        row.currency == Currency::EUR
            && row.discount_curve_id.as_ref().map(|c| c.as_str()) == Some("EUR-OIS")
    }));
    assert!(envelope.flows.iter().any(|row| {
        row.currency == Currency::USD
            && row.discount_curve_id.as_ref().map(|c| c.as_str()) == Some("USD-OIS")
    }));
    let far_period = finstack_quant_core::dates::Period::new(
        finstack_quant_core::dates::PeriodId::quarter(2024, 4).expect("quarter"),
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        false,
    )
    .expect("canonical period");
    let totals = envelope
        .native_pv_by_period(
            &finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![far_period],
            )
            .expect("quarterly plan"),
        )
        .expect("native PV buckets");
    let usd = totals
        .get_amount("2024Q4".parse().expect("period id"), Currency::USD)
        .expect("in plan")
        .expect("USD leg");
    let eur = totals
        .get_amount("2024Q4".parse().expect("period id"), Currency::EUR)
        .expect("in plan")
        .expect("EUR leg");
    assert!((usd.amount() - 95_000_000.0).abs() < 1e-7);
    assert!((eur.amount() + 98_000_000.0).abs() < 1e-7);
    assert_eq!(envelope.scenario_price_shock_decimal, Some(-0.10));
    // Offline native and USD PVs from 4/365 and 365/365 discount
    // factors, EUR/USD 1.10 and a single -10% reporting shock.
    let references = [
        (
            Currency::EUR,
            Some(1.10),
            99_977_862.497_482_09,
            98_978_083.872_507_29,
        ),
        (
            Currency::USD,
            None,
            -109_938_184.363_065_51,
            -98_944_365.926_758_96,
        ),
        (Currency::EUR, Some(1.10), -98_000_000.0, -97_020_000.0),
        (Currency::USD, None, 95_000_000.0, 85_500_000.0),
    ];
    assert_eq!(envelope.flows.len(), references.len());
    for (row, (currency, fx, native, reported)) in envelope.flows.iter().zip(references) {
        assert_eq!(row.currency, currency);
        assert_eq!(row.fx_rate, fx);
        assert!((row.native_pv.expect("native leg").amount() - native).abs() < 1e-7);
        assert!((row.pv - reported).abs() < 1e-7);
    }
}

#[test]
fn discounting_reconciles_with_schedule_pv_for_fixed_bond() {
    use finstack_quant_valuations_core::instruments::pricing::discounting::schedule_pv_raw;

    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("date");
    let maturity = Date::from_calendar_date(2030, Month::January, 15).expect("date");
    let bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("BOND-DISC-RECONCILE".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond");

    // Use as_of strictly after issue so the initial notional outflow is
    // unambiguously in the past and excluded by both the schedule-based
    // engine and `base_value`. Note this makes the instrument *seasoned*
    // (as_of != curve base_date), which is exactly the case where a wrong
    // time origin in the exporter's discount factors would surface.
    let as_of_date = Date::from_calendar_date(2025, Month::July, 1).expect("date");

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.80)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let json = serialize_bond(&bond);
    let payload = instrument_cashflows_json(&json, &market, "2025-07-01", "discounting")
        .expect("cashflows envelope");
    let envelope: InstrumentCashflowEnvelope =
        serde_json::from_str(&payload).expect("parse envelope");

    // The raw and Money paths share the core relative-discounting kernel;
    // the raw path is used here to avoid Money rounding in reconciliation.
    let discount_curve_id = bond
        .market_dependencies()
        .expect("deps")
        .curves
        .discount_curves
        .first()
        .cloned()
        .expect("bond should declare a discount curve");
    let reference = schedule_pv_raw(&bond, &market, as_of_date, &discount_curve_id, false)
        .expect("schedule pv");

    let diff = (envelope.total_pv - reference).abs();
    assert!(
        diff < 1e-2,
        "total_pv {} should reconcile with schedule PV {} (diff={})",
        envelope.total_pv,
        reference,
        diff,
    );
    assert_eq!(envelope.model, "discounting");
    assert_eq!(envelope.currency, Currency::USD);
    assert!(envelope.reconciles_with_base_value);
    assert!(!envelope.flows.is_empty());
    for row in &envelope.flows {
        assert!(row.survival_probability.is_none());
        assert!(row.fx_rate.is_none());
        if row.native_pv.is_none() {
            assert_eq!(row.discount_factor, None);
            assert_eq!(row.year_fraction, None);
            continue;
        }
        assert!(row.discount_factor.expect("priced discount factor") > 0.0);
        if row.date > as_of_date {
            assert!((row.pv - row.native_pv.expect("contractual PV").amount()).abs() < 1e-9);
        }
    }
    assert!(envelope.scenario_price_shock_decimal.is_none());

    // Every coupon row carries the inputs it was computed from.
    let coupons: Vec<_> = envelope
        .flows
        .iter()
        .filter(|row| row.kind == CFKind::Fixed)
        .collect();
    assert_eq!(coupons.len(), 10);
    for row in coupons {
        let start = row.accrual_start.expect("accrual start");
        let end = row.accrual_end.expect("accrual end");
        assert!(start < end && end <= row.date);
        assert!(row.accrual_day_count.is_some());
        let notional = row.accrual_notional.expect("accrual notional");
        let rate = row.rate.expect("coupon rate");
        assert!((notional - 1_000_000.0).abs() < 1e-9);
        // Semiannual 30/360 fixed coupons on USD 1M.
        assert_eq!(rate, 0.05);
        assert_eq!(row.accrual_factor, 0.5);
        assert!((row.amount - 25_000.0).abs() < 1e-6);
    }
}

// Independent Hagan-West valuation on July 1, 2025. Each row gives the
// Federal Reserve payment date, base USD PV and USD PV after a -10% shock.
// The last coupon and principal are separate payments on January 15, 2030.
const BOND_PVS: [(Date, f64, f64); 12] = [
    // Historical issue funding remains in the source schedule without a PV.
    (date!(2025 - 01 - 15), 0.0, 0.0),
    (
        date!(2025 - 07 - 15),
        24_961.031_063_190_5,
        22_464.927_956_871_452,
    ),
    (
        date!(2026 - 01 - 15),
        24_448.262_585_180_957,
        22_003.436_326_662_86,
    ),
    (
        date!(2026 - 07 - 15),
        23_938.964_818_330_056,
        21_545.068_336_497_05,
    ),
    (
        date!(2027 - 01 - 15),
        23_417.343_463_706_97,
        21_075.609_117_336_273,
    ),
    (
        date!(2027 - 07 - 15),
        22_903.143_539_962_84,
        20_612.829_185_966_555,
    ),
    (
        date!(2028 - 01 - 18),
        22_373.446_227_383_138,
        20_136.101_604_644_824,
    ),
    (
        date!(2028 - 07 - 17),
        21_864.621_631_088_503,
        19_678.159_467_979_654,
    ),
    (
        date!(2029 - 01 - 16),
        21_356.243_740_618_62,
        19_220.619_366_556_76,
    ),
    (
        date!(2029 - 07 - 16),
        20_861.381_526_902_096,
        18_775.243_374_211_89,
    ),
    (
        date!(2030 - 01 - 15),
        20_370.901_881_239_12,
        18_333.811_693_115_207,
    ),
    (
        date!(2030 - 01 - 15),
        814_836.075_249_564_8,
        733_352.467_724_608_4,
    ),
];
const SHOCKED_BOND_PV: f64 = 937_198.274_154_450_9;

#[test]
fn explained_price_carries_reconciling_trace_and_provenance() {
    use finstack_quant_core::explain::ExplainOpts;
    use finstack_quant_valuations::instruments::PricingOptions;
    use finstack_quant_valuations::metrics::MetricId;

    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("date");
    let maturity = Date::from_calendar_date(2030, Month::January, 15).expect("date");
    let mut bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("BOND-EXPLAIN".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond");
    bond.scenario_pricing_overrides =
        ScenarioPricingOverrides::default().with_scenario_price_shock_decimal(-0.10);
    bond.metric_pricing_overrides.bump_config.rate_bump_bp = Some(5.0);
    let as_of = Date::from_calendar_date(2025, Month::July, 1).expect("date");
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(issue)
                .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.80)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve");

    let plain = bond
        .price_with_metrics(&market, as_of, &[], PricingOptions::default())
        .expect("plain price");
    assert!(plain.explanation.is_none());
    let provenance = plain.provenance.expect("registry stamps provenance");
    assert_eq!(provenance.model, ModelKey::Discounting);
    assert_eq!(provenance.requested_as_of, as_of);
    assert_eq!(
        provenance.market_dependencies,
        bond.market_dependencies().expect("deps")
    );
    assert_eq!(provenance.scenario_price_shock_decimal, Some(-0.10));
    assert!(provenance.sensitivity_bumps.is_none());

    let explained = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            PricingOptions::default().with_explain(ExplainOpts::enabled()),
        )
        .expect("explained price");
    assert!((plain.value.amount() - SHOCKED_BOND_PV).abs() < 1e-8);
    assert!((explained.value.amount() - SHOCKED_BOND_PV).abs() < 1e-8);
    assert_eq!(explained.value, plain.value);
    let bumps = explained
        .provenance
        .as_ref()
        .and_then(|p| p.sensitivity_bumps.as_ref())
        .expect("metric request stamps bumps");
    assert_eq!(bumps.rate_bump_bp, 5.0);
    assert_eq!(bumps.vol_bump_decimal, 0.01);

    let capped = bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_explain(ExplainOpts {
                enabled: true,
                max_entries: 0,
            }),
        )
        .expect("price with capped decomposition");
    let capped = capped.explanation.expect("capped trace");
    assert!(capped.get_entries().is_empty());
    assert!(capped.is_truncated());
    assert_eq!(
        capped.get_total_entries(),
        Some(u32::try_from(BOND_PVS.len()).unwrap())
    );
    assert!(capped.get_unavailable_reason().is_none());

    let trace = explained.explanation.expect("trace");
    assert_eq!(trace.get_trace_type(), "pricing");
    assert_eq!(trace.get_entries().len(), BOND_PVS.len());
    assert_eq!(
        trace.get_total_entries(),
        Some(u32::try_from(BOND_PVS.len()).unwrap())
    );
    assert!(trace.get_unavailable_reason().is_none());
    for (entry, (expected_date, _, expected_pv)) in trace.get_entries().iter().zip(BOND_PVS) {
        let row = entry.get_cashflow().expect("pricing projection");
        let (date, pv_amount, curve_id, survival_probability) = (
            &row.date,
            &row.pv_amount,
            &row.curve_id,
            row.survival_probability,
        );
        assert_eq!(curve_id, "USD-OIS");
        assert!(survival_probability.is_none());
        assert_eq!(*date, expected_date);
        assert!(
            (*pv_amount - expected_pv).abs() < 1e-8,
            "{date}: {pv_amount}"
        );
    }
}

#[test]
fn trace_names_the_reason_when_no_decomposition_exists() {
    use finstack_quant_core::explain::ExplainOpts;
    use finstack_quant_valuations::instruments::PricingOptions;
    use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;

    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("date");
    let maturity = Date::from_calendar_date(2030, Month::January, 15).expect("date");
    let mut bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("BOND-TREE".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond");
    // The rates-only tree requires an explicit model and a positive Hull-White pair.
    bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03)
        .with_tree_steps(100);
    bond.instrument_pricing_overrides.model_config.tree_model = Some(
        finstack_quant_valuations::instruments::pricing_overrides::ShortRateTreeModel::HullWhite,
    );
    let as_of = Date::from_calendar_date(2025, Month::July, 1).expect("date");
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(issue)
                .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.80)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve");

    let priced = bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default()
                .with_model(ModelKey::Tree)
                .with_explain(ExplainOpts {
                    enabled: true,
                    max_entries: 0,
                }),
        )
        .expect("tree price");
    let trace = priced.explanation.expect("explain attaches a trace");
    assert!(trace.get_entries().is_empty());
    let wire = serde_json::to_value(trace).expect("trace");
    assert!(
        wire["unavailable_reason"]
            .as_str()
            .is_some_and(|s| s.contains("tree")),
        "{wire}"
    );
}

#[test]
fn scenario_price_shock_scales_cashflow_rows_and_total_once() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("date");
    let maturity = Date::from_calendar_date(2030, Month::January, 15).expect("date");
    let mut bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("BOND-CASHFLOW-SCENARIO".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond");
    let as_of = Date::from_calendar_date(2025, Month::July, 1).expect("date");
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(issue)
                .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.80)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve");

    let baseline: InstrumentCashflowEnvelope = serde_json::from_str(
        &instrument_cashflows_json(&serialize_bond(&bond), &market, "2025-07-01", "discounting")
            .expect("baseline cashflows"),
    )
    .expect("baseline envelope");

    bond.scenario_pricing_overrides =
        ScenarioPricingOverrides::default().with_scenario_price_shock_decimal(-0.10);
    let shocked: InstrumentCashflowEnvelope = serde_json::from_str(
        &instrument_cashflows_json(&serialize_bond(&bond), &market, "2025-07-01", "discounting")
            .expect("shocked cashflows"),
    )
    .expect("shocked envelope");

    assert_eq!(shocked.as_of, as_of);
    assert_eq!(shocked.scenario_price_shock_decimal, Some(-0.10));
    assert!((baseline.total_pv - 1_041_331.415_727_167_6).abs() < 1e-8);
    assert!((shocked.total_pv - SHOCKED_BOND_PV).abs() < 1e-8);
    assert!(shocked.reconciles_with_base_value);
    assert_eq!(baseline.flows.len(), BOND_PVS.len());
    assert_eq!(shocked.flows.len(), BOND_PVS.len());
    for ((baseline_row, shocked_row), (date, base, shocked_pv)) in
        baseline.flows.iter().zip(&shocked.flows).zip(BOND_PVS)
    {
        assert_eq!(baseline_row.date, date);
        assert_eq!(shocked_row.date, date);
        assert!((baseline_row.pv - base).abs() < 1e-8);
        assert!((shocked_row.pv - shocked_pv).abs() < 1e-8);
        assert_eq!(shocked_row.native_pv, baseline_row.native_pv);
    }
}

#[test]
fn seasoned_instrument_discount_factors_use_correct_time_origin() {
    // Failure mode: `discount.df(year_fraction)` measures `year_fraction`
    // from `as_of`, but `DiscountCurve::df` expects time from the curve's
    // own `base_date`. When `as_of != base_date` (a seasoned instrument)
    // every exported discount factor and PV lands on the wrong time origin,
    // and `total_pv` no longer reconciles with `base_value`
    // (`Instrument::value`), which uses date-based `df_between_dates`.
    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("date");
    let maturity = Date::from_calendar_date(2030, Month::January, 15).expect("date");
    let bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("BOND-SEASONED-TIME-ORIGIN".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond");

    // as_of strictly after the curve base_date => seasoned instrument.
    let as_of_date = Date::from_calendar_date(2025, Month::July, 1).expect("date");

    // Curve base_date == issue, deliberately != as_of.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.80)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = MarketContext::new()
        .insert(disc.clone())
        .expect("insert market curve");

    // base_value: the canonical price from Instrument::value, which the
    // discounting kernel computes via df_between_dates(as_of, date).
    let base_value = bond
        .value(&market, as_of_date)
        .expect("bond base value")
        .amount();

    let json = serialize_bond(&bond);
    let payload = instrument_cashflows_json(&json, &market, "2025-07-01", "discounting")
        .expect("cashflows envelope");
    let envelope: InstrumentCashflowEnvelope =
        serde_json::from_str(&payload).expect("parse envelope");

    // total_pv must reconcile with base_value within rounding.
    let diff = (envelope.total_pv - base_value).abs();
    assert!(
        diff < 1e-2,
        "seasoned-instrument total_pv {} must reconcile with base_value {} (diff={}); \
         a wrong time origin in the exported discount factors breaks reconciliation",
        envelope.total_pv,
        base_value,
        diff,
    );

    // Each exported discount factor must equal df_between_dates(as_of, date).
    for row in &envelope.flows {
        if row.native_pv.is_none() {
            assert_eq!(row.pv, 0.0);
            assert_eq!(row.fx_rate, None);
            continue;
        }
        let expected_df = disc
            .df_between_dates(as_of_date, row.date)
            .expect("df_between_dates");
        let actual_df = row.discount_factor.expect("priced discount factor");
        assert!(
            (actual_df - expected_df).abs() < 1e-12,
            "discount_factor for flow {} is {actual_df}, expected df_between_dates(as_of, date)={expected_df}",
            row.date,
        );
    }

    // The reconciliation flag must be honest: it is only `true` here
    // because the export actually reconciles.
    assert!(envelope.reconciles_with_base_value);
}

#[test]
fn rejects_unsupported_model_for_equity_option_style_instrument() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("date");
    let maturity = Date::from_calendar_date(2026, Month::January, 15).expect("date");
    let bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("BOND-BAD-MODEL".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond");
    let json = serialize_bond(&bond);
    let market = MarketContext::new();

    let err = instrument_cashflows_json(&json, &market, "2025-01-15", "monte_carlo_gbm")
        .expect_err("monte_carlo_gbm should reject bond");
    let msg = err.to_string();
    assert!(
        msg.contains("monte_carlo_gbm") || msg.contains("not priced") || msg.contains("supported"),
        "error should explain unsupported model: {msg}"
    );
}

#[test]
fn bond_recovery_is_funded_and_attributed_to_default_intervals() {
    use finstack_quant_core::explain::ExplainOpts;
    use finstack_quant_core::math::Compounding;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_valuations::instruments::PricingOptions;

    let as_of = date!(2024 - 04 - 02);
    let issue = date!(2025 - 04 - 02);
    let maturity = date!(2026 - 04 - 02);
    let mut bond = Bond::zero_coupon(
        "FUNDED",
        Money::from((100_i64, Currency::USD)),
        issue,
        maturity,
        Compounding::Continuous,
        "USD-OIS",
    )
    .expect("bond");
    bond.credit_curve_id = Some("ISSUER".into());
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Extend)
                .knots([(0.0, 1.0), (3.0, 1.0)])
                .build()
                .expect("zero rates"),
        )
        .expect("discount")
        .insert(
            HazardCurve::builder("ISSUER")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([(3.0, 0.223_143_551_314_209_7)]) // annual survival 80%
                .recovery_rate(0.4)
                .build()
                .expect("issuer"),
        )
        .expect("hazard");
    // USD 100 at zero discount, 80% annual survival and 40% recovery
    // starting at issue. Offline annual splits cover 273 and 92 days,
    // with redemption in the second bucket. The first valuation also
    // requires survival through the unfunded year.
    for (origin, total, redemption, first, last, annual_pvs) in [
        (
            as_of,
            70.4,
            64.0,
            0.019_557_291_446_542_28,
            0.015_655_401_196_106_31,
            [4.918_881_426_218_92, 65.481_118_573_781_09],
        ),
        (
            issue,
            88.0,
            80.0,
            0.024_446_614_308_177_85,
            0.019_569_251_495_132_89,
            [6.148_601_782_773_65, 81.851_398_217_226_35],
        ),
    ] {
        let envelope = instrument_cashflows(&bond, &market, &origin.to_string(), "hazard_rate")
            .expect("bond decomposition");
        assert!(envelope.recovery.iter().all(|r| r.date > issue));
        assert_eq!(envelope.recovery.len(), 365);
        assert!((envelope.recovery[0].native_pv.amount() - first).abs() < 1e-7);
        assert!((envelope.recovery[364].native_pv.amount() - last).abs() < 1e-7);
        assert!((envelope.total_pv - total).abs() < 1e-7);
        let priced = bond
            .price_with_metrics(
                &market,
                origin,
                &[],
                PricingOptions::default()
                    .with_model(ModelKey::HazardRate)
                    .with_explain(ExplainOpts::enabled()),
            )
            .expect("explained hazard price");
        let trace = priced.explanation.expect("trace");
        assert!(!trace.is_truncated());
        let mut intervals = envelope.recovery.iter();
        let mut saw_coupon = false;
        let mut saw_redemption = false;
        for entry in trace.get_entries() {
            match (entry.get_cashflow(), entry.get_step()) {
                (Some(row), _) => {
                    let (date, cashflow_amount, pv_amount, survival_probability) = (
                        &row.date,
                        &row.cashflow_amount,
                        &row.pv_amount,
                        row.survival_probability,
                    );
                    if *date == issue {
                        assert_eq!(*pv_amount, 0.0);
                        assert!(survival_probability.is_none());
                    } else if *cashflow_amount == 0.0 {
                        // The annual fixed leg records its zero coupon separately
                        // from the USD 100 principal due on the same date.
                        assert_eq!(*date, maturity);
                        assert_eq!(*pv_amount, 0.0);
                        assert!(!saw_coupon);
                        saw_coupon = true;
                    } else {
                        assert_eq!(*date, maturity);
                        assert_eq!(*cashflow_amount, 100.0);
                        assert!((*pv_amount - redemption).abs() < 1e-7, "{entry:?}");
                        assert!(!saw_redemption);
                        saw_redemption = true;
                    }
                }
                (_, Some(("default_recovery_pv", _, Some(metadata)))) => {
                    let recovery = intervals.next().expect("default interval");
                    let reported = metadata["pv_amount"].as_f64().expect("reporting PV");
                    assert!((reported - recovery.pv).abs() < 1e-7);
                    assert!((reported - recovery.native_pv.amount()).abs() < 1e-7);
                }
                other => {
                    panic!("unexpected hazard trace entry {other:?}")
                }
            }
        }
        // Under VALUATIONS-BONDS-01 §2, `Bond::zero_coupon` uses genuine
        // `CashflowSpec::ZeroCoupon` with no synthetic 0.0 fixed coupon row.
        assert!(!saw_coupon && saw_redemption);
        assert!(intervals.next().is_none());
        assert!((priced.value.amount() - total).abs() < 1e-7);
        let annual = envelope.calendar_year_ladder_by_currency().expect("ladder");
        assert_eq!(annual.len(), 1);
        assert_eq!(annual[0].rows.len(), annual_pvs.len());
        for (row, expected) in annual[0].rows.iter().zip(annual_pvs) {
            assert!((row.pv - expected).abs() < 1e-7);
        }
        assert!(envelope.flows.iter().all(|r| r.kind != CFKind::Recovery));
    }
}

/// No event carries synthetic intraday balances. A tracked maturity batch
/// includes the capitalisation, amortisation and redemption on that date.
fn assert_repaid(envelope: &InstrumentCashflowEnvelope) {
    assert!(
        envelope
            .flows
            .iter()
            .all(|row| row.beginning_balance.is_none() && row.ending_balance.is_none())
    );
    let last = envelope
        .flows
        .iter()
        .filter_map(|row| row.principal_date)
        .max()
        .expect("principal movements");
    for row in envelope
        .flows
        .iter()
        .filter(|r| r.principal_date == Some(last))
    {
        assert_eq!(row.closing_outstanding, Some(Money::zero(Currency::USD)));
    }
}

fn balance_market(as_of: Date) -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 0.97), (10.0, 0.70)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
        .expect("insert market curve")
}

fn balance_bond(id: &str) -> Bond {
    {
    let __issue = Date::from_calendar_date(2025, Month::January, 15).expect("date");
    let __maturity = Date::from_calendar_date(2030, Month::January, 15).expect("date");
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id((id).into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond")
}

fn export(instrument: &dyn Instrument, as_of: Date) -> InstrumentCashflowEnvelope {
    instrument_cashflows(
        instrument,
        &balance_market(as_of),
        &as_of.to_string(),
        "discounting",
    )
    .expect("envelope")
}

#[test]
fn bullet_bond_balances_hold_until_redemption() {
    let as_of = Date::from_calendar_date(2026, Month::March, 1).expect("date");
    let envelope = export(&balance_bond("BOND-BULLET"), as_of);
    assert_repaid(&envelope);
    for row in envelope
        .flows
        .iter()
        .filter(|row| row.kind == CFKind::Fixed)
    {
        assert_eq!(row.accrual_notional, Some(1_000_000.0));
    }
}

#[test]
fn tracked_export_preserves_principal_cents_beyond_binary64_resolution() {
    // The cent above 2^53 is absent from a binary64 display. A bullet's
    // opening principal and final repayment have opposite exact effects.
    let bond = {
    let __issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let __maturity = Date::from_calendar_date(2030, Month::January, 15).unwrap();
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).unwrap();
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("BOND-EXACT-PRINCIPAL".into())
            .notional(Money::from_decimal_str("9007199254740992.01", Currency::USD).unwrap())
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();
    let envelope = export(
        &bond,
        Date::from_calendar_date(2026, Month::March, 1).unwrap(),
    );
    let encoded = serde_json::to_vec(&envelope).unwrap();
    let restored: InstrumentCashflowEnvelope = serde_json::from_slice(&encoded).unwrap();
    let opening = restored.opening.unwrap();
    assert_eq!(
        opening.balance,
        Money::from_decimal_str("9007199254740992.01", Currency::USD).unwrap()
    );
    assert_eq!(
        opening.opening_date,
        Date::from_calendar_date(2025, Month::January, 15).unwrap()
    );
    let terminal = Date::from_calendar_date(2030, Month::January, 15).unwrap();
    assert_eq!(opening.through_date, terminal);
    let redemption = restored
        .flows
        .iter()
        .find(|row| row.kind == CFKind::Notional && row.principal_date == Some(terminal))
        .unwrap();
    assert_eq!(
        redemption.principal_delta,
        Some(Money::from_decimal_str("-9007199254740992.01", Currency::USD).unwrap())
    );
    assert_eq!(
        redemption.closing_outstanding,
        Some(Money::zero(Currency::USD))
    );
}

#[test]
fn issue_funding_row_keeps_the_opening_balance() {
    // The opening notional already holds the funded principal, so the funding
    // cash moves nothing (record CORE-CONVENTIONS-015 #5).
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("date");
    let envelope = export(&balance_bond("BOND-FUNDING"), as_of);
    let funding = &envelope.flows[0];
    assert_eq!(funding.kind, CFKind::Notional);
    assert_eq!(funding.principal_delta, Some(Money::zero(Currency::USD)));
    let opening = envelope.opening.expect("tracked bond principal");
    assert_eq!(opening.balance, Money::from((1_000_000_i64, Currency::USD)));
    assert_eq!(opening.opening_date, as_of);
    assert_eq!(
        funding.closing_outstanding,
        Some(Money::from((1_000_000_i64, Currency::USD)))
    );
    assert_repaid(&envelope);
}

#[test]
fn amortizing_term_loan_balances_match_the_schedule_path() {
    let json = include_str!("../instruments/json_examples/term_loan.json");
    let instrument =
        finstack_quant_valuations::pricer::parse_boxed_instrument_from_json(json, None, None)
            .expect("example loan");
    let as_of = Date::from_calendar_date(2025, Month::February, 1).expect("date");
    let envelope = export(instrument.as_instrument(), as_of);
    // The complete schedule starts at issue and includes all four 2024
    // reductions of 2.5% of remaining principal, annual opening USD 10m.
    let after_year = envelope
        .flows
        .iter()
        .find(|row| {
            row.kind == CFKind::Amortization && row.principal_date == Some(date!(2025 - 01 - 01))
        })
        .expect("fourth amortization");
    assert_eq!(
        after_year.closing_outstanding,
        Some(Money::from_decimal_str("9036878.90625", Currency::USD).unwrap())
    );
    let coupon = envelope
        .flows
        .iter()
        .find(|row| row.kind == CFKind::Fixed && row.accrual_start == Some(date!(2025 - 01 - 01)))
        .expect("next coupon");
    assert_eq!(coupon.accrual_notional, Some(9_036_878.906_25));
    assert_repaid(&envelope);
}

#[test]
fn pik_bond_balance_capitalises_every_coupon() {
    let mut bond = balance_bond("BOND-PIK");
    let finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(spec) =
        &mut bond.cashflow_spec
    else {
        panic!("fixed bond");
    };
    spec.coupon_type = finstack_quant_cashflows::builder::CouponType::Pik;
    let as_of = Date::from_calendar_date(2025, Month::January, 16).expect("date");
    let envelope = export(&bond, as_of);
    assert_repaid(&envelope);

    let pik: Vec<_> = envelope
        .flows
        .iter()
        .filter(|row| row.kind == CFKind::Pik)
        .collect();
    assert!(!pik.is_empty());
    for row in &pik {
        assert!(
            row.principal_delta
                .is_some_and(|delta| delta.amount_decimal() > rust_decimal::Decimal::ZERO)
        );
        assert_eq!(row.native_pv, None);
    }
    // Capitalisation and redemption on the final date close together.
    let redeemed = envelope
        .flows
        .iter()
        .find(|row| row.kind == CFKind::Notional && row.amount > 0.0)
        .expect("redemption");
    assert_eq!(
        redeemed.closing_outstanding,
        Some(Money::zero(Currency::USD))
    );
    assert_eq!(
        pik.last().unwrap().closing_outstanding,
        Some(Money::zero(Currency::USD))
    );
    assert!(redeemed.amount > 1_000_000.0);
}

#[test]
fn revolver_balances_follow_draws_and_repayments() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let maturity = Date::from_calendar_date(2027, Month::January, 1).expect("date");
    let draw = Date::from_calendar_date(2025, Month::June, 2).expect("date");
    let repay = Date::from_calendar_date(2026, Month::March, 2).expect("date");
    let mut facility = RevolvingCredit::example().expect("example facility");
    facility.issue_date = issue;
    facility.maturity = maturity;
    facility.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(5, 2),
    };
    facility.drawn = Money::new(10_000_000.0, Currency::USD).expect("money");
    facility.commitment = Money::new(50_000_000.0, Currency::USD).expect("money");
    facility.draw_repay_spec = DrawRepaySpec::Deterministic(vec![
        finstack_quant_valuations::instruments::fixed_income::revolving_credit::DrawRepayEvent {
            date: draw,
            amount: Money::new(5_000_000.0, Currency::USD).expect("money"),
            is_draw: true,
        },
        finstack_quant_valuations::instruments::fixed_income::revolving_credit::DrawRepayEvent {
            date: repay,
            amount: Money::new(2_000_000.0, Currency::USD).expect("money"),
            is_draw: false,
        },
    ]);
    let as_of = issue;
    let envelope = export(&facility, as_of);
    assert_repaid(&envelope);
    let at = |date: Date| {
        envelope
            .flows
            .iter()
            .find(|row| row.date == date && row.kind == CFKind::Notional)
            .expect("principal row")
    };
    assert_eq!(
        at(draw).closing_outstanding,
        Some(Money::from((15_000_000_i64, Currency::USD)))
    );
    assert_eq!(
        at(repay).closing_outstanding,
        Some(Money::from((13_000_000_i64, Currency::USD)))
    );
}

/// A coupon row shows the balance its period opened with. A draw on the opening
/// date is in it; a draw inside the period changes only the coupon.
#[test]
fn revolver_accrual_notional_is_the_opening_balance() {
    let date = |year, month, day| Date::from_calendar_date(year, month, day).expect("date");
    let usd = |amount| Money::new(amount, Currency::USD).expect("money");
    let mut facility = RevolvingCredit::example().expect("example facility");
    facility.issue_date = date(2025, Month::January, 1);
    facility.maturity = date(2025, Month::July, 1);
    facility.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(5, 2),
    };
    facility.day_count = DayCount::Act360;
    facility.frequency = Tenor::quarterly();
    facility.drawn = usd(10_000_000.0);
    facility.commitment = usd(50_000_000.0);
    facility.draw_repay_spec = DrawRepaySpec::Deterministic(
        [
            (date(2025, Month::February, 15), 5_000_000.0),
            (date(2025, Month::April, 1), 3_000_000.0),
        ]
        .into_iter()
        .map(|(date, amount)| {
            finstack_quant_valuations::instruments::fixed_income::revolving_credit::DrawRepayEvent {
                date,
                amount: usd(amount),
                is_draw: true,
            }
        })
        .collect(),
    );
    let envelope = export(&facility, facility.issue_date);
    let coupons: Vec<_> = envelope
        .flows
        .iter()
        .filter(|row| row.kind == CFKind::Fixed)
        .collect();
    assert_eq!(coupons.len(), 2);
    for (row, (start, opening, amount)) in coupons.iter().zip([
        // 10m for 45 days, then 15m for 45 days, at 5% on ACT/360.
        (date(2025, Month::January, 1), 10_000_000.0, 156_250.0),
        // 18m for 91 days: the April 1 draw is in the opening balance.
        (date(2025, Month::April, 1), 18_000_000.0, 227_500.0),
    ]) {
        assert_eq!(row.accrual_start, Some(start));
        assert_eq!(row.accrual_notional, Some(opening));
        assert!((row.amount - amount).abs() < 1e-6, "{}", row.amount);
    }
}
