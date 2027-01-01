//! Breakeven spread widening over built-in instruments.
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::{BreakevenConfig, BreakevenMode, BreakevenTarget};
use finstack_quant_valuations::metrics::sensitivities::breakeven::BreakevenCalculator;
use finstack_quant_valuations::metrics::{MetricCalculator, MetricContext, MetricId};
use std::sync::Arc;
use time::macros::date;

fn flat_discount_curve(
    id: &str,
    rate: f64,
    base_date: finstack_quant_core::dates::Date,
) -> DiscountCurve {
    DiscountCurve::flat(id, base_date, rate, DayCount::Act365F).expect("flat discount curve")
}

fn bond_context() -> MetricContext {
    let as_of = date!(2025 - 01 - 15);
    let instrument = Arc::new(plain_bond("CONTEXT"));
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
        .expect("insert market curve");
    let base_value = instrument.value(&market, as_of).expect("pv");
    MetricContext::new(
        instrument,
        Arc::new(market),
        as_of,
        base_value,
        Arc::new(FinstackConfig::default()),
    )
}

#[test]
fn linear_targets_require_their_signed_quote_exposure() {
    use BreakevenTarget::*;
    use finstack_quant_valuations::instruments::pricing_overrides::MetricPricingOverrides;
    let mut context = bond_context();
    for (target, id) in [
        (BaseCorrelation, "correlation01"),
        (Price, "delta"),
        (VolIndex, "delta_vol"),
        (Fx, "fx01"),
        (Wacc, "dcf::wacc01"),
        (DiscountRate, "real_estate::discount_rate01"),
        (Nav, "nav01"),
        (BasketMark, "basket_mark_shock"),
    ] {
        let options = |mode| {
            MetricPricingOverrides::default()
                .with_breakeven_config(BreakevenConfig { target, mode })
        };
        context.set_metric_pricing_overrides(Some(options(BreakevenMode::Linear)));
        let dependencies = BreakevenCalculator.dynamic_dependencies(&context);
        assert_eq!(dependencies.len(), 2);
        assert_eq!(dependencies[0], MetricId::CarryTotal);
        assert_eq!(dependencies[1].as_str(), id);
        context.set_metric_pricing_overrides(Some(options(BreakevenMode::Iterative)));
        let error = BreakevenCalculator
            .calculate(&mut context)
            .expect_err("iterative mode not supported");
        assert!(
            error.to_string().contains("Iterative is unsupported"),
            "{error}"
        );
        assert!(
            error.to_string().contains(&format!("{target:?}")),
            "{error}"
        );
    }
}

/// End-to-end `BreakevenMode::Linear` coverage for every non-bond `BreakevenTarget`
/// through real production instruments, asserted against fixed regression pins.
#[test]
fn linear_targets_compute_end_to_end_across_all_eight_non_bond_instruments() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::term_structures::{
        BaseCorrelationCurve, CreditIndexData, HazardCurve, PriceCurve, PriceCurveKind,
    };
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::{
        CdsTranche, CdsTrancheParams, TrancheSchedule, TrancheSettlement, TrancheTerms,
    };
    use finstack_quant_valuations::instruments::equity::dcf_equity::DiscountedCashFlow;
    use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
    use finstack_quant_valuations::instruments::equity::private_markets_fund::{
        FundEventKind, PrivateMarketsFund,
    };
    use finstack_quant_valuations::instruments::equity::real_estate::RealEstateAsset;
    use finstack_quant_valuations::instruments::equity::vol_index_future::VolatilityIndexFuture;
    use finstack_quant_valuations::instruments::exotics::basket::{
        Basket, BasketConstituent, BasketExpense, BasketPricingConfig, ConstituentReference,
    };
    use finstack_quant_valuations::instruments::fx::fx_forward::FxForward;
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
    use finstack_quant_valuations::instruments::pricing_overrides::MetricPricingOverrides;
    use finstack_quant_valuations::instruments::{PayReceive, PricingOptions};

    let cfg = |target| {
        MetricPricingOverrides::default().with_breakeven_config(BreakevenConfig {
            target,
            mode: BreakevenMode::Linear,
        })
    };

    // 1. Price -> EquityOption (1Y ATM call, S=100, K=100, r=4%, sigma=20%, qty=100)
    {
        let as_of = date!(2025 - 01 - 15);
        let mut opt = EquityOption::example().expect("equity option example");
        opt.strike = 100.0;
        opt.expiry = date!(2026 - 01 - 15);
        opt.div_yield_id = None;
        opt.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.20);
        opt.metric_pricing_overrides = cfg(BreakevenTarget::Price);
        let market = MarketContext::new()
            .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
            .expect("usd curve")
            .insert_price("EQUITY-SPOT", MarketScalar::unitless(100.0).expect("spot"));
        let res = opt
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::CarryTotal, MetricId::Delta, MetricId::Breakeven],
                PricingOptions::default(),
            )
            .expect("Price breakeven");
        assert!((res.get_measures()[&MetricId::CarryTotal] - (-1.614_077_257_229)).abs() < 1e-6);
        assert!((res.get_measures()[&MetricId::Delta] - 61.791_142_218_895).abs() < 1e-6);
        assert!((res.get_measures()[&MetricId::Breakeven] - 0.026_121_498_960_3).abs() < 1e-7);
    }

    // 2. Fx -> FxForward::example (EUR/USD 1M EUR, spot 1.10, r_usd=4%, r_eur=2%)
    {
        let as_of = date!(2025 - 01 - 15);
        let mut fwd = FxForward::example().expect("fx forward example");
        fwd.metric_pricing_overrides = cfg(BreakevenTarget::Fx);
        let fx_provider = Arc::new(SimpleFxProvider::new());
        fx_provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
            .expect("fx quote");
        let market = MarketContext::new()
            .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
            .expect("usd curve")
            .insert(flat_discount_curve("EUR-OIS", 0.02, as_of))
            .expect("eur curve")
            .insert_fx(FxMatrix::new(fx_provider, None));
        let res = fwd
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::CarryTotal, MetricId::Fx01, MetricId::Breakeven],
                PricingOptions::default(),
            )
            .expect("Fx breakeven");
        assert!((res.get_measures()[&MetricId::CarryTotal] - (-60.953_001_338_2)).abs() < 1e-4);
        assert!((res.get_measures()[&MetricId::Fx01] - 10_909.361_787_493).abs() < 1e-4);
        assert!((res.get_measures()[&MetricId::Breakeven] - 0.005_587_219_722_4).abs() < 1e-7);
    }

    // 3. VolIndex -> VolatilityIndexFuture::example
    {
        let as_of = date!(2025 - 01 - 15);
        let mut fut = VolatilityIndexFuture::example().expect("vol index future example");
        fut.metric_pricing_overrides = cfg(BreakevenTarget::VolIndex);
        let vix = PriceCurve::builder("VIX")
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .kind(PriceCurveKind::VolIndex)
            .base_date(as_of)
            .knots([(0.0, 18.0), (0.25, 20.0), (0.5, 21.0), (1.0, 22.0)])
            .build()
            .expect("vix curve");
        let market = MarketContext::new()
            .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
            .expect("usd curve")
            .insert(vix)
            .expect("vix curve");
        let res = fut
            .price_with_metrics(
                &market,
                as_of,
                &[
                    MetricId::CarryTotal,
                    MetricId::DeltaVol,
                    MetricId::Breakeven,
                ],
                PricingOptions::default(),
            )
            .expect("VolIndex breakeven");
        assert!((res.get_measures()[&MetricId::DeltaVol] - 4_651.162_790_697_675).abs() < 1e-9);
        assert!(res.get_measures()[&MetricId::Breakeven].abs() < 1e-12);
    }

    // 4. BaseCorrelation -> 5Y 3-7% mezzanine CdsTranche
    {
        let as_of = date!(2025 - 01 - 01);
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
            .interp(InterpStyle::LogLinear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("disc");
        let hz = Arc::new(
            HazardCurve::builder("CDX.NA.IG.42")
                .base_date(as_of)
                .recovery_rate(0.40)
                .knots([(1.0, 0.01), (3.0, 0.015), (5.0, 0.02), (10.0, 0.025)])
                .day_count(DayCount::Act365F)
                .build()
                .expect("hazard"),
        );
        let bc = Arc::new(
            BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
                .knots([
                    (3.0, 0.25),
                    (7.0, 0.30),
                    (10.0, 0.34),
                    (15.0, 0.40),
                    (30.0, 0.50),
                ])
                .build()
                .expect("bc"),
        );
        let index = CreditIndexData::builder()
            .numeric_tranche(
                42,
                1,
                date!(2030 - 01 - 01),
                as_of,
                finstack_quant_models::correlation::CopulaSpec::Gaussian
                    .fingerprint()
                    .expect("Gaussian copula fingerprint"),
            )
            .homogeneous(125, 0.40)
            .index_credit_curve(Arc::clone(&hz))
            .base_correlation_curve(Arc::clone(&bc))
            .build()
            .expect("index");
        let market = MarketContext::new()
            .insert(disc)
            .expect("disc")
            .insert(hz)
            .expect("hz")
            .insert(bc)
            .expect("bc")
            .insert_credit_index("CDX.NA.IG.42", index)
            .expect("index");
        let params = CdsTrancheParams::gaussian_mezzanine_tranche(
            "CDX.NA.IG.42",
            42,
            Money::new(10_000_000.0, Currency::USD).expect("notional"),
            date!(2030 - 01 - 01),
            500.0,
        )
        .expect("params");
        let mut tranche = CdsTranche::new(
            "CDX_IG42_3_7_5Y",
            &params,
            TrancheSchedule::Quarterly {
                first_accrual_day: date!(2024 - 12 - 20),
                calendar_id: "weekends_only".into(),
            },
            TrancheTerms {
                first_covered_day: date!(2024 - 12 - 20),
                settlement: TrancheSettlement::same_day(),
            },
            CurveId::from("USD-OIS"),
            CurveId::from("CDX.NA.IG.42"),
            PayReceive::Receive,
        )
        .expect("tranche");
        tranche.metric_pricing_overrides = cfg(BreakevenTarget::BaseCorrelation);
        let res = tranche
            .price_with_metrics(
                &market,
                as_of,
                &[
                    MetricId::CarryTotal,
                    MetricId::Correlation01,
                    MetricId::Breakeven,
                ],
                PricingOptions::default(),
            )
            .expect("BaseCorrelation breakeven");
        // Independent SciPy binomial tails integrated over [-10, 10] with
        // 192, 256 and 384 Legendre nodes. Daily opening ACT/360 balances
        // and loss payments give USD -496944.541920 on Jan 1. Conditioning
        // hazard survival and discount factors on Jan 2 gives -495760.159888.
        // No authenticated cash settles over the roll. At correlations
        // shifted by -/+ 0.01 the opening PVs are -515978.271900 and
        // -477705.439606. Linear breakeven is in correlation points.
        assert!((res.get_measures()[&MetricId::CarryTotal] - 1_184.382_032).abs() < 0.05);
        assert!((res.get_measures()[&MetricId::Correlation01] - 19_136.416_147).abs() < 0.1);
        assert!((res.get_measures()[&MetricId::Breakeven] - (-0.061_891_528)).abs() < 1e-5);
    }

    // 5. Wacc -> DiscountedCashFlow::example
    {
        let as_of = date!(2025 - 01 - 01);
        let mut dcf = DiscountedCashFlow::example().expect("dcf example");
        dcf.metric_pricing_overrides = cfg(BreakevenTarget::Wacc);
        let wacc01_id = MetricId::custom("dcf::wacc01");
        let res = dcf
            .price_with_metrics(
                &MarketContext::new(),
                as_of,
                &[MetricId::CarryTotal, wacc01_id.clone(), MetricId::Breakeven],
                PricingOptions::default(),
            )
            .expect("Wacc breakeven");
        assert!((res.get_measures()[&wacc01_id] - (-113_801.543_209_66)).abs() < 1e-2);
        assert!(res.get_measures()[&MetricId::Breakeven].abs() < 1e-12);
    }

    // 6. DiscountRate -> RealEstateAsset::example
    {
        let as_of = date!(2025 - 01 - 01);
        let mut asset = RealEstateAsset::example().expect("real estate example");
        asset.metric_pricing_overrides = cfg(BreakevenTarget::DiscountRate);
        let rate01_id = MetricId::custom("real_estate::discount_rate01");
        let res = asset
            .price_with_metrics(
                &MarketContext::new(),
                as_of,
                &[MetricId::CarryTotal, rate01_id.clone(), MetricId::Breakeven],
                PricingOptions::default(),
            )
            .expect("DiscountRate breakeven");
        assert!((res.get_measures()[&MetricId::CarryTotal] - 345.075_765_289).abs() < 1e-4);
        assert!((res.get_measures()[&rate01_id] - (-678.330_837_229)).abs() < 1e-4);
        assert!((res.get_measures()[&MetricId::Breakeven] - 0.508_713_073_8).abs() < 1e-6);
    }

    // 7. Nav -> PrivateMarketsFund (NAV-mark mode: 7M paid-in, 4M unrealized NAV, 1M future call in 2027)
    {
        let as_of = date!(2025 - 01 - 15);
        let mut fund = PrivateMarketsFund::example().expect("pmf example");
        fund.events
            .retain(|e| matches!(e.kind, FundEventKind::Contribution));
        fund.events.push(
            finstack_quant_valuations::instruments::equity::private_markets_fund::FundEvent::contribution(
                date!(2027 - 01 - 01),
                Money::from((1_000_000_i64, Currency::USD)),
            ),
        );
        fund.unrealized_nav = Some(Money::from((4_000_000_i64, Currency::USD)));
        fund.metric_pricing_overrides = cfg(BreakevenTarget::Nav);
        let market = MarketContext::new()
            .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
            .expect("usd curve");
        let res = fund
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::CarryTotal, MetricId::Nav01, MetricId::Breakeven],
                PricingOptions::default(),
            )
            .expect("Nav breakeven");
        // Offline 60-digit Decimal references for 4M NAV + 1M call on 2027-01-01 at 4% Act/365F:
        // CarryTotal = -101.324315916249, Nav01 = 40_000.0, Breakeven = 0.0025331078979
        assert!((res.get_measures()[&MetricId::CarryTotal] - (-101.324_315_916)).abs() < 1e-4);
        assert!((res.get_measures()[&MetricId::Nav01] - 40_000.0).abs() < 1e-6);
        assert!((res.get_measures()[&MetricId::Breakeven] - 0.002_533_107_898).abs() < 1e-7);
    }

    // 8. BasketMark -> 1-constituent Basket wrapping plain_bond("BASKET-BOND")
    {
        let as_of = date!(2025 - 01 - 15);
        let bond = plain_bond("BASKET-BOND");
        let mut basket = Basket::builder()
            .id("BASKET-BE".into())
            .constituents(vec![BasketConstituent {
                id: "BOND".to_string(),
                reference: ConstituentReference::Instrument(Box::new(InstrumentJson::Bond(bond))),
                sizing: finstack_quant_valuations::instruments::exotics::basket::ConstituentSizing::Weight(
                    1.0,
                ),
                ticker: None,
            }])
            .expense(BasketExpense::None)
            .reporting_currency(Currency::USD)
            .unit_count(1.0)
            .attributes(Default::default())
            .pricing_config(BasketPricingConfig::default())
            .build()
            .expect("basket");
        basket.metric_pricing_overrides =
            cfg(BreakevenTarget::BasketMark).with_theta_period(Tenor::quarterly());
        let market = MarketContext::new()
            .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
            .expect("usd curve");
        let res = basket
            .price_with_metrics(
                &market,
                as_of,
                &[
                    MetricId::CarryTotal,
                    MetricId::BasketMarkShock,
                    MetricId::Breakeven,
                ],
                PricingOptions::default(),
            )
            .expect("BasketMark breakeven");
        let carry = res.get_measures()[&MetricId::CarryTotal];
        assert!(
            (carry - 1.033_764_466_867_865).abs() < 1e-8,
            "BasketMark CarryTotal mismatch: {carry}"
        );
        let shock = res.get_measures()[&MetricId::BasketMarkShock];
        assert!(
            (shock - 1.042_961_981_031_596_2).abs() < 1e-8,
            "BasketMark shock mismatch: {shock}"
        );
        let breakeven = res.get_measures()[&MetricId::Breakeven];
        assert!(
            (breakeven - (-0.991_181_352_406_888_3)).abs() < 1e-7,
            "BasketMark Breakeven mismatch: {breakeven}"
        );
    }
}

#[test]
fn linear_breakeven_preserves_positive_and_negative_carry() {
    let as_of = date!(2025 - 01 - 15);
    let bond = breakeven_bond("SIGNED", BreakevenTarget::ZSpread, BreakevenMode::Linear);
    // Same six-month DCF references as below, including a negative-rate
    // case in which the holding-period return is negative. Per VALUATIONS-BONDS-19
    // and Record 13 §10, ZSpread bumps in `bond.quote_compounding` (Periodic(2))
    // carried back to `rolled_date` via `quote_dirty_at_as_of` (60-digit Python Decimal).
    for (rate, carry, cs01, shift) in [
        (0.04, 2.089433474901, -0.045975475327, 50.066515581888),
        (-0.01, -0.647167161215, -0.059962560905, -12.165656640783),
    ] {
        let market = MarketContext::new()
            .insert(flat_discount_curve("USD-OIS", rate, as_of))
            .expect("curve");
        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Breakeven, MetricId::CarryTotal, MetricId::Cs01],
                Default::default(),
            )
            .expect("signed breakeven");
        assert!((result.get_measures()["carry_total"] - carry).abs() < 1e-10);
        assert!((result.get_measures()["cs01"] - cs01).abs() < 1e-10);
        assert!((result.get_measures()["breakeven"] - shift).abs() < 1e-8);
    }
}

#[test]
fn test_missing_sensitivity_returns_error() {
    use finstack_quant_valuations::instruments::pricing_overrides::MetricPricingOverrides;
    let mut ctx = bond_context();
    ctx.set_metric_pricing_overrides(Some(
        MetricPricingOverrides::default().with_breakeven_config(BreakevenConfig {
            target: BreakevenTarget::ZSpread,
            mode: BreakevenMode::Linear,
        }),
    ));
    finstack_quant_valuations::pricer::STANDARD
        .metrics()
        .compute(&[MetricId::CarryTotal], &mut ctx)
        .expect("carry without a spread sensitivity");
    let error = BreakevenCalculator
        .calculate(&mut ctx)
        .expect_err("missing sensitivity");
    assert!(error.to_string().contains("requires cs01"), "{error}");
}

#[test]
fn test_missing_config_returns_error() {
    let error = BreakevenCalculator
        .calculate(&mut bond_context())
        .expect_err("missing configuration");
    assert!(error.to_string().contains("breakeven_config"), "{error}");
}

/// Offline discounted-cash-flow references for USD 100 principal and ten
/// semiannual USD 2.50 coupons. The USNY payment dates in 2028 and 2029
/// are Jan 18, Jul 17, Jan 16 and Jul 16. Discounting uses continuous 4%
/// ACT/365F. DV01 uses symmetric 1 bp shifts. CS01 uses a +1 bp shift
/// of the semiannual zero rates as of Jan 16 (T+1).
fn plain_bond(id: &str) -> Bond {
    let as_of = date!(2025 - 01 - 15);
    {
    let __issue = as_of;
    let __maturity = date!(2030 - 01 - 15);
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
            .id((id).into())
            .notional(Money::from((100_i64, Currency::USD)))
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

fn breakeven_bond(id: &str, target: BreakevenTarget, mode: BreakevenMode) -> Bond {
    use finstack_quant_valuations::instruments::pricing_overrides::MetricPricingOverrides;
    let mut bond = plain_bond(id);
    bond.metric_pricing_overrides = MetricPricingOverrides::default()
        .with_theta_period(Tenor::semi_annual())
        .with_breakeven_config(BreakevenConfig { target, mode });
    bond
}

/// The sensitivity metric is declared via `dynamic_dependencies`, so the
/// result must not depend on the order the caller lists metrics in.
///
/// Regression: `dependencies()` declared only `CarryTotal`, so
/// `[Cs01, Breakeven]` returned a value while `[Breakeven, Cs01]` and a
/// bare `[Breakeven]` both failed with "compute cs01 alongside Breakeven".
#[test]
fn test_breakeven_is_independent_of_request_order() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::PricingOptions;

    let as_of = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
        .expect("insert market curve");
    let bond = breakeven_bond("ORDER", BreakevenTarget::ZSpread, BreakevenMode::Linear);

    let breakeven_for = |ids: &[MetricId]| -> f64 {
        bond.price_with_metrics(&market, as_of, ids, PricingOptions::default())
            .unwrap_or_else(|e| panic!("price_with_metrics failed for {ids:?}: {e}"))
            .get_measures()
            .get(MetricId::Breakeven.as_str())
            .copied()
            .unwrap_or_else(|| panic!("breakeven missing for {ids:?}"))
    };

    let sensitivity_first = breakeven_for(&[MetricId::Cs01, MetricId::Breakeven]);
    let breakeven_first = breakeven_for(&[MetricId::Breakeven, MetricId::Cs01]);
    let breakeven_alone = breakeven_for(&[MetricId::Breakeven]);

    assert!((sensitivity_first - 50.066515581888).abs() < 1e-8);
    assert_eq!(sensitivity_first, breakeven_first);
    assert_eq!(sensitivity_first, breakeven_alone);
}

/// A `Ytm` breakeven depends on `Dv01`, not `Cs01`; the dynamic dependency
/// must follow the configured target.
#[test]
fn test_breakeven_ytm_target_resolves_dv01_dependency_alone() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::PricingOptions;

    let as_of = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
        .expect("insert market curve");
    let bond = breakeven_bond("YTM-DEP", BreakevenTarget::Ytm, BreakevenMode::Linear);

    // Requesting Breakeven alone must succeed: the dynamic dependency has to
    // resolve Dv01 (not Cs01) for a Ytm target. The registry returns only
    // the metrics the caller asked for, so compare against an explicit run.
    let alone = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Breakeven],
            PricingOptions::default(),
        )
        .expect("Ytm breakeven should resolve Dv01 without being asked")
        .get_measures()
        .get(MetricId::Breakeven.as_str())
        .copied()
        .expect("breakeven");

    let explicit = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::CarryTotal, MetricId::Breakeven],
            PricingOptions::default(),
        )
        .expect("explicit run");
    let breakeven = explicit
        .get_measures()
        .get(MetricId::Breakeven.as_str())
        .copied()
        .expect("breakeven");
    let dv01 = explicit
        .get_measures()
        .get(MetricId::Dv01.as_str())
        .copied()
        .expect("dv01");
    let carry = explicit
        .get_measures()
        .get(MetricId::CarryTotal.as_str())
        .copied()
        .expect("carry_total");

    assert_eq!(
        alone, breakeven,
        "Breakeven must not depend on request list"
    );
    assert!((carry - 2.089433474901).abs() < 1e-10);
    assert!((dv01 - (-0.046939863574)).abs() < 1e-10);
    assert!((breakeven - 44.5129856760).abs() < 1e-8);
}

/// The independent iterative reference solves the July 15 horizon cash-flow
/// equation by bisection. The nine remaining payments must lose USD 2.089433475
/// in value from their unshifted USD 103.885631578.
#[test]
fn test_iterative_breakeven_zeroes_the_horizon_pnl() {
    use finstack_quant_valuations::instruments::PricingOptions;

    let as_of = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
        .expect("insert market curve");

    for (mode, expected_bp) in [
        (BreakevenMode::Linear, 50.066515581888),
        (BreakevenMode::Iterative, 50.670485989689),
    ] {
        let result = breakeven_bond("BE", BreakevenTarget::ZSpread, mode)
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Cs01, MetricId::CarryTotal, MetricId::Breakeven],
                PricingOptions::default(),
            )
            .expect("breakeven");
        assert!((result.get_measures()[&MetricId::CarryTotal] - 2.089433474901).abs() < 1e-10);
        assert!((result.get_measures()[&MetricId::Cs01] - (-0.045975475327)).abs() < 1e-10);
        assert!((result.get_measures()[&MetricId::Breakeven] - expected_bp).abs() < 1e-8);
    }
}

/// On a credit-curve instrument, CS01 is a hazard-curve (par spread) bump
/// while the iterative solve shifts the discount curve. Reporting that as a
/// "ZSpread breakeven" would mislabel the risk factor, so it must be
/// rejected rather than silently returned.
#[test]
fn test_iterative_zspread_rejected_for_credit_curve_instrument() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::PricingOptions;
    let as_of = date!(2025 - 01 - 15);
    let mut bond = breakeven_bond(
        "CREDIT-BE",
        BreakevenTarget::ZSpread,
        BreakevenMode::Iterative,
    );
    bond.credit_curve_id = Some(CurveId::new("USD-CREDIT"));

    let hazard = HazardCurve::builder("USD-CREDIT")
        .base_date(as_of)
        .recovery_rate(0.4)
        .knots([(5.0, 0.02)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard curve");
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let err = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Breakeven],
            PricingOptions::default(),
        )
        .expect_err("iterative ZSpread on a credit bond should be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("hazard-curve") && msg.contains("BreakevenMode::Linear"),
        "error should explain the risk-factor mismatch and the remedy: {msg}"
    );
}

/// A near-zero sensitivity must explain itself rather than emitting the
/// context-free "Invalid input data".
#[test]
fn test_zero_sensitivity_error_names_the_metric_and_value() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_valuations::instruments::equity::spot::Equity;
    let as_of = date!(2025 - 01 - 15);
    let mut equity = Equity::new("FLAT", "EQ", Currency::USD, 1.0, "USD").with_spot_id("EQ-SPOT");
    equity.metric_pricing_overrides =
        equity
            .metric_pricing_overrides
            .with_breakeven_config(BreakevenConfig {
                target: BreakevenTarget::Ytm,
                mode: BreakevenMode::Linear,
            });
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD", 0.04, as_of))
        .expect("curve")
        .insert_price("EQ-SPOT", MarketScalar::unitless(100.0).expect("spot"));
    // A spot equity's price has no exposure to the discount curve.
    let err = equity
        .price_with_metrics(&market, as_of, &[MetricId::Breakeven], Default::default())
        .expect_err("zero sensitivity should error");
    let msg = err.to_string();
    assert!(
        msg.contains("Ytm") && msg.contains("dv01 is 0") && msg.contains("undefined"),
        "{msg}"
    );
}

#[test]
fn test_breakeven_horizon_matches_carry_horizon() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::PricingOptions;

    let as_of = date!(2025 - 01 - 15);

    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
        .expect("insert market curve");

    // Feb 15 and Jul 15 are 31 and 181 calendar days from issue.
    // The July holding period includes the first USD 2.50 coupon.
    // Linear breakeven uses the matched horizon slope m_H (Record 13 §10).
    for (period, expected_carry, expected_bp) in [
        (Tenor::monthly(), 0.354923873571, 7.850311529171),
        (Tenor::semi_annual(), 2.089433474901, 50.066515581888),
    ] {
        let mut bond = breakeven_bond("HORIZON", BreakevenTarget::ZSpread, BreakevenMode::Linear);
        bond.metric_pricing_overrides = bond.metric_pricing_overrides.with_theta_period(period);
        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::CarryTotal, MetricId::Cs01, MetricId::Breakeven],
                PricingOptions::default(),
            )
            .expect("breakeven with explicit horizon");
        assert!((result.get_measures()[&MetricId::CarryTotal] - expected_carry).abs() < 1e-10);
        assert!((result.get_measures()[&MetricId::Cs01] - (-0.045975475327)).abs() < 1e-10);
        assert!((result.get_measures()[&MetricId::Breakeven] - expected_bp).abs() < 1e-8);
    }
}

/// An authored volatility and a quoted futures price set the value, so a
/// surface or curve shift cannot reach it although vega and DV01 are nonzero.
/// The iterative solve must say so instead of returning a huge shift.
#[test]
fn iterative_breakeven_rejects_a_target_that_cannot_move_the_price() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface, VolSurfaceAxis};
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_valuations::instruments::PricingOptions;
    use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
    use finstack_quant_valuations::instruments::rates::ir_future::InterestRateFuture;

    let config = |target| BreakevenConfig {
        target,
        mode: BreakevenMode::Iterative,
    };

    let mut option = EquityOption::example().expect("option");
    option
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.20);
    option.metric_pricing_overrides = option
        .metric_pricing_overrides
        .with_breakeven_config(config(BreakevenTarget::ImpliedVol));
    let day = date!(2024 - 01 - 02);
    let mut market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.04, day))
        .expect("curve")
        .insert_price(
            option.spot_id.as_str(),
            MarketScalar::unitless(option.strike).expect("spot"),
        )
        .insert_surface(
            VolSurface::flat(
                option.vol_surface_id.as_str(),
                0.20,
                VolSurfaceAxis::Strike,
                VolQuoteType::BlackLognormal,
            )
            .expect("surface"),
        );
    if let Some(id) = &option.div_yield_id {
        market = market.insert_price(id.as_str(), MarketScalar::unitless(0.0).expect("yield"));
    }
    let error = option
        .price_with_metrics(
            &market,
            day,
            &[MetricId::Breakeven],
            PricingOptions::default(),
        )
        .expect_err("authored volatility");
    assert!(
        error.to_string().contains("cannot move ImpliedVol"),
        "{error}"
    );

    let mut future = InterestRateFuture::example().expect("future");
    future.terms.quoted_price = Some(95.5);
    future.metric_pricing_overrides = future
        .metric_pricing_overrides
        .with_breakeven_config(config(BreakevenTarget::Ytm));
    let day = date!(2025 - 01 - 02);
    let market = MarketContext::new()
        .insert(flat_discount_curve(
            future.discount_curve_id.as_str(),
            0.04,
            day,
        ))
        .expect("curve")
        .insert(
            ForwardCurve::flat(
                future.forward_curve_id.as_str(),
                day,
                0.045,
                DayCount::Act360,
            )
            .expect("forward"),
        )
        .expect("forward curve");
    let error = future
        .price_with_metrics(
            &market,
            day,
            &[MetricId::Breakeven],
            PricingOptions::default(),
        )
        .expect_err("quoted future");
    let msg = error.to_string();
    assert!(msg.contains("cannot move Ytm"), "unexpected error: {msg}");
}

#[test]
fn oas_breakeven_target_has_no_cs01_substitute() {
    use finstack_quant_valuations::instruments::pricing_overrides::MetricPricingOverrides;

    assert!(BreakevenTarget::Oas.sensitivity_metric().is_none());

    let mut context = bond_context();
    context
        .insert_computed(MetricId::CarryTotal, 100.0)
        .expect("insert");
    context
        .insert_computed(MetricId::Cs01, -50.0)
        .expect("insert");

    for mode in [BreakevenMode::Linear, BreakevenMode::Iterative] {
        let overrides = MetricPricingOverrides::default().with_breakeven_config(BreakevenConfig {
            target: BreakevenTarget::Oas,
            mode,
        });
        context.set_metric_pricing_overrides(Some(overrides));
        let deps = BreakevenCalculator.dynamic_dependencies(&context);
        assert_eq!(deps.as_ref(), &[MetricId::CarryTotal]);
        let error = BreakevenCalculator
            .calculate(&mut context)
            .expect_err("OAS breakeven must not substitute CS01 or discount-curve shift");
        assert!(
            error
                .to_string()
                .contains("dedicated OAS sensitivity metric"),
            "{mode:?}: {error}"
        );
    }
}
