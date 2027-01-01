//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_models::trees::short_rate_tree::{ShortRateTree, ShortRateTreeConfig};
use finstack_quant_models::trees::tree_framework::LatticeSpread;
use finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel;
use finstack_quant_valuations_fixed_income::bond::pricing::tree::BondValuator;
use finstack_quant_valuations_fixed_income::bond::{Bond, CallPut, CallPutSchedule};
use time::macros::date;

fn market(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.85), (10.0, 0.70)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

fn callable_bond(as_of: Date) -> Bond {
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("CALLABLE-FRIC".into())
                .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();

    let mut schedule = CallPutSchedule::default();
    schedule.calls.push(CallPut {
        start: date!(2027 - 01 - 01),
        end: date!(2027 - 01 - 01),
        price_pct_of_par: 102.0,
        make_whole: None,
    });
    bond.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);
    bond.call_put = Some(schedule);
    bond.tree_grid_policy =
        Some(finstack_quant_valuations_fixed_income::bond::TreeGridPolicy::SnappedSteps);
    bond
}

#[test]
fn call_friction_raises_callable_price_toward_straight() {
    let as_of = date!(2025 - 01 - 01);
    let market = market(as_of);

    let discount_curve = market.get_discount("USD-OIS").unwrap();
    let day_count = discount_curve.day_count();
    let maturity = date!(2030 - 01 - 01);
    let time_to_maturity = day_count
        .year_fraction(as_of, maturity, DayCountContext::default())
        .unwrap();

    let steps = 60usize;
    let vol = 0.01;
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::ho_lee(steps, vol));
    tree.calibrate(discount_curve.as_ref(), time_to_maturity)
        .unwrap();

    let oas_bp = 0.0;

    // Straight bond (no callability), priced on the same tree.
    let mut straight = callable_bond(as_of);
    straight.call_put = None;
    let valuator_straight =
        BondValuator::new(straight, &market, as_of, time_to_maturity, steps).unwrap();
    let price_straight = tree
        .price(LatticeSpread::continuous(oas_bp), &valuator_straight)
        .unwrap();

    // Callable with friction = 0
    let mut callable0 = callable_bond(as_of);
    callable0
        .instrument_pricing_overrides
        .model_config
        .call_friction_cents = Some(0.0);
    let valuator0 = BondValuator::new(callable0, &market, as_of, time_to_maturity, steps).unwrap();
    let price0 = tree
        .price(LatticeSpread::continuous(oas_bp), &valuator0)
        .unwrap();

    // Callable with friction = 200 cents (= 2.00 points)
    let mut callable200 = callable_bond(as_of);
    callable200
        .instrument_pricing_overrides
        .model_config
        .call_friction_cents = Some(200.0);
    let valuator200 =
        BondValuator::new(callable200, &market, as_of, time_to_maturity, steps).unwrap();
    let price200 = tree
        .price(LatticeSpread::continuous(oas_bp), &valuator200)
        .unwrap();

    assert!(
        price200 >= price0,
        "Callable PV should increase with friction. price0={} price200={}",
        price0,
        price200
    );
    assert!(
        price_straight >= price200,
        "Straight PV should be >= callable PV. straight={} price200={}",
        price_straight,
        price200
    );
}

/// Callable-bond values at a non-zero OAS: the OAS reaches the valuator and
/// the short-rate induction unchanged. Price ranges use independent Decimal references.
#[test]
fn callable_bond_tree_prices_are_bit_pinned() {
    use finstack_quant_valuations_core::pricer::ModelKey;
    use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::price_from_oas;

    let as_of = date!(2025 - 01 - 01);
    let market = market(as_of);
    let discount_curve = market.get_discount("USD-OIS").unwrap();
    let time_to_maturity = discount_curve
        .day_count()
        .year_fraction(as_of, date!(2030 - 01 - 01), DayCountContext::default())
        .unwrap();

    let steps = 60usize;
    let mut bits = Vec::new();
    for config in [
        ShortRateTreeConfig::ho_lee(steps, 0.01),
        ShortRateTreeConfig::bdt(steps, 0.20),
        ShortRateTreeConfig::black_karasinski(steps, 0.20, 0.03),
    ] {
        let mut tree = ShortRateTree::new(config);
        tree.calibrate(discount_curve.as_ref(), time_to_maturity)
            .unwrap();
        let oas_bp = 75.0;
        let valuator = BondValuator::new(
            callable_bond(as_of),
            &market,
            as_of,
            time_to_maturity,
            steps,
        )
        .unwrap();
        bits.push(
            tree.price(LatticeSpread::continuous(oas_bp), &valuator)
                .unwrap()
                .to_bits(),
        );
    }
    // Through the bond tree pricer: Black-Derman-Toy lattice, then the
    // Hull-White trinomial lattice.
    let mut bdt_bond = callable_bond(as_of);
    bdt_bond
        .instrument_pricing_overrides
        .model_config
        .tree_model = Some(ShortRateTreeModel::BlackDermanToy);
    bdt_bond.instrument_pricing_overrides.model_config.bdt_sigma = Some(0.20);
    bdt_bond
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(142);
    bdt_bond.tree_grid_policy =
        Some(finstack_quant_valuations_fixed_income::bond::TreeGridPolicy::SnappedSteps);
    let mut hw_bond = callable_bond(as_of);
    hw_bond.instrument_pricing_overrides = hw_bond
        .instrument_pricing_overrides
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03)
        .with_tree_steps(100);
    hw_bond.instrument_pricing_overrides.model_config.tree_model =
        Some(ShortRateTreeModel::HullWhite);
    for mut bond in [bdt_bond, hw_bond] {
        bond.instrument_pricing_overrides
            .model_config
            .oas_quote_compounding = Some(finstack_quant_core::math::Compounding::Continuous);
        bits.push(
            price_from_oas(&bond, &market, as_of, ModelKey::Tree, 0.0075)
                .unwrap()
                .to_bits(),
        );
    }

    // MODELS-NUMERICAL-003–007 retired the split/naive rollback,
    // synthetic terminal quotes, unscaled binary drift recurrences, capped
    // BDT fits and Euler branches. The old macOS samples lay at bit
    // positions 4652314062403719576, 4652323155517882489,
    // 4652324286871007264, 4652322927094764552 and
    // 4652316577323931156–4652316577323931161, respectively.
    //
    // Independent 40-digit Decimal state-price calculation. Fit each
    // Gaussian center by the exact discounted mass ratio and each
    // lognormal center by Newton iteration on the median quote. Use the
    // OU conditional mean and variance for both trinomials, 75 bp of
    // continuous spread and the linear crossing-cell correction. The
    // three direct runs use 60 continuous intervals to Jan 1, 2030.
    // The owner's BDT uses 142 Simple intervals. Hull-White uses ten
    // intervals per coupon to Jan 2, 2030. The resulting amounts are
    // 1045.74768496779717252, 1047.81521975624349793,
    // 1048.07655319621271978, 1047.76328235236174504 and
    // 1046.31863850936336811. Preserve every earlier ULP width about
    // these independent centers, including the six-value HW interval.
    //
    // Historical comparison when holiday exercise began settling on the next
    // business day: the New Year 2027-01-01 call settles Monday 2027-01-04
    // beside that day's coupon. The lattices fell by about USD 20 to
    // 1,045.75-1,048.07 (bond-pricer BDT 1,047.76 with its step search aligned
    // to the settlement date), below the USD 1,048.86 holder value if every path is
    // called (the old values exceeded it). QuantLib 1.44.1 60-step trees give
    // 1,045.67 (Hull-White with no reversion), 1,046.66 and 1,047.12 (Black-
    // Karasinski with no and 3% reversion, fitted to the spread curve). The
    // Hull-White value fell by USD 0.248, against USD 0.255 in QuantLib for
    // the same date shift.
    // The Linux bounds are not yet re-observed.
    const PIN_BOUNDS: [(u64, u64); 5] = [
        (4_652_314_062_403_719_576, 4_652_314_062_403_719_578),
        (4_652_323_155_517_882_489, 4_652_323_155_517_882_491),
        (4_652_324_304_874_506_380, 4_652_324_304_874_506_382),
        (4_652_322_927_094_764_551, 4_652_322_927_094_764_553),
        (4_652_316_573_483_951_062, 4_652_316_573_483_951_067),
    ];
    let got: [u64; 5] = bits.try_into().expect("five tree prices");
    assert!(
        got.iter()
            .zip(PIN_BOUNDS)
            .all(|(bits, (min, max))| (min..=max).contains(bits)),
        "callable bond tree prices moved off the Decimal references: {got:?}"
    );
}
