use super::*;
use crate::position::PositionUnit;
use crate::types::{DUMMY_ENTITY_ID, Entity};
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_margin::calculators::im::ScheduleAssetClass;
use finstack_quant_margin::types::{CsaSpec, OtcMarginSpec, VmParameters};
use finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap;
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
use std::sync::Arc;
use time::macros::date;

#[path = "../../../tests/common/fixed_trade.rs"]
mod fixed_trade;
use fixed_trade::FixedTrade;

const AS_OF: Date = date!(2023 - 12 - 20);

/// A one-lot position in a trade whose margin inputs are stated outright.
fn stated_position(trade: FixedTrade) -> Position {
    let id = trade.id.clone();
    Position::new(
        id.as_str(),
        DUMMY_ENTITY_ID,
        id.as_str(),
        Arc::new(trade),
        1.0,
        PositionUnit::Units,
    )
    .unwrap()
}

fn stated_trade(id: &str, netting_set: NettingSetId, ir_delta_5y: f64, mtm: i64) -> FixedTrade {
    FixedTrade {
        id: id.to_owned(),
        netting_set,
        ir_delta_5y,
        mtm: Money::from((mtm, Currency::USD)),
        margin_spec: None,
        exposure_base: None,
        expiry: date!(2025 - 01 - 01),
        attributes: Default::default(),
    }
}

// Independent worksheet for the 10m payer. QuantLib 1.43 Federal Reserve
// payments and SOFR value dates, 4% semiannual coupons, quarterly forwards.
// Central 1 bp triangular zero shocks, netting both curves and distributing
// 7Y 60:40 to 5Y/10Y, give USD DV01 by 3M,6M,1Y,2Y,3Y,5Y,10Y of
// [-36.462000, 8.448696, 28.245097, 71.804225, 127.809233, 4279.085892,
// 94.198338]. SIMM v2.6 D.2, regular USD. Check to half a cent.
fn market() -> MarketContext {
    MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", AS_OF, 0.04, DayCount::Act365F).unwrap())
        .unwrap()
        .insert(ForwardCurve::flat("USD-SOFR-3M", AS_OF, 0.045, DayCount::Act360).unwrap())
        .unwrap()
}

fn swap_position(id: &str, spec: OtcMarginSpec, lots: f64, unit: PositionUnit) -> Position {
    let mut swap = InterestRateSwap::example().unwrap();
    swap.id = id.into();
    swap.margin_spec = Some(spec);
    Position::new(id, DUMMY_ENTITY_ID, id, Arc::new(swap), lots, unit).unwrap()
}

fn book(positions: impl IntoIterator<Item = Position>) -> Portfolio {
    let mut builder = Portfolio::builder("book")
        .base_currency(Currency::USD)
        .as_of(AS_OF)
        .entity(Entity::new(DUMMY_ENTITY_ID));
    for p in positions {
        builder = builder.position(p);
    }
    builder.build().unwrap()
}

#[test]
fn production_csa_threshold_is_applied_once_with_separate_custody() {
    // The account stage consumes two independent $12k IM statements
    // under one CSA. A single $10k threshold leaves $14k required.
    let market = market();
    let run = MarginRun {
        market: &market,
        as_of: AS_OF,
        base_currency: Currency::USD,
        simm_calculator: SimmCalculator::new(finstack_quant_margin::SimmVersion::default())
            .unwrap(),
    };
    for (mta, balance, segregated, transfer, custody) in [
        (1500, 13000, true, 0, 14000),
        (1000, 13000, true, 1000, 14000),
        (1000, 16000, false, -2000, 0),
    ] {
        let mut spec = OtcMarginSpec::usd_bilateral("USD-OIS").unwrap();
        spec.csa.id = "shared-csa".into();
        let params = spec.csa.im_params.as_mut().unwrap();
        params.threshold = Money::from((10000_i64, Currency::USD));
        params.mta = Money::from((i64::from(mta), Currency::USD));
        params.segregated = segregated;
        spec.validate().unwrap();
        let mut result = PortfolioMarginResult::new(AS_OF, Currency::USD);
        let mut sets = NettingSets::default();
        for name in ["a", "b"] {
            let id = NettingSetId::bilateral("BANK", name);
            let mut set = NettingSet::new(id.clone());
            set.margin_spec = Some(spec.clone());
            sets.insert(id.clone(), set);
            let mut statement = NettingSetMargin::new(
                id,
                AS_OF,
                Money::from((12_000_i64, Currency::USD)),
                Money::zero(Currency::USD),
                1,
                ImMethodology::Simm,
            )
            .unwrap();
            statement.csa_id = Some("shared-csa".into());
            result.add_netting_sets([statement]).unwrap();
        }
        let current = FxHashMap::from_iter([(
            "shared-csa".to_owned(),
            Money::from((i64::from(balance), Currency::USD)),
        )]);
        run.apply_csa_im_terms(&sets, &mut result, &current)
            .unwrap();
        assert_eq!(result.total_initial_margin.amount(), 24000.0);
        assert_eq!(result.by_csa.len(), 1);
        assert_eq!(result.total_required_im_collateral.amount(), 14000.0);
        assert_eq!(result.total_im_transfer.amount(), f64::from(transfer));
        assert_eq!(result.total_segregated_im.amount(), f64::from(custody));
        let json = serde_json::to_string(&result).unwrap();
        let restored: PortfolioMarginResult = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.total_im_transfer.amount(), f64::from(transfer));
        assert_eq!(restored.by_csa, result.by_csa);
    }
}

#[test]
fn portfolio_margin_applies_one_csa_threshold_across_netting_sets_at_the_csa_mpor() {
    // End to end through `portfolio_margin`: two netting sets under one CSA,
    // each stating a USD 100/bp 5Y rate delta. ISDA SIMM v2.6 regular-currency
    // 5Y weight is 60 and concentration is inactive, so each set is 6,000 at
    // the 10-day horizon and 12,000 at the CSA's 40-day MPOR (sqrt(40/10) = 2).
    // The single 10,000 threshold then leaves 14,000 required.
    let as_of = date!(2024 - 01 - 01);
    for (mta, balance, segregated, transfer, custody) in [
        (1500, 13000, true, 0, 14000),
        (1000, 13000, true, 1000, 14000),
        (1000, 16000, false, -2000, 0),
    ] {
        let mut spec = OtcMarginSpec::usd_bilateral("USD-OIS").unwrap();
        spec.csa.id = "shared-csa".into();
        let params = spec.csa.im_params.as_mut().unwrap();
        params.mpor_days = 40;
        params.threshold = Money::from((10000_i64, Currency::USD));
        params.mta = Money::from((i64::from(mta), Currency::USD));
        params.segregated = segregated;
        let mut builder = Portfolio::builder("two-netting-sets")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new(DUMMY_ENTITY_ID));
        for name in ["a", "b"] {
            let mut trade = stated_trade(name, NettingSetId::bilateral("BANK", name), 100.0, 0);
            trade.margin_spec = Some(spec.clone());
            builder = builder.position(stated_position(trade));
        }
        let portfolio = builder.build().unwrap();
        let current = FxHashMap::from_iter([(
            "shared-csa".to_owned(),
            Money::from((i64::from(balance), Currency::USD)),
        )]);
        let result = portfolio_margin(&portfolio, &MarketContext::new(), as_of, &current).unwrap();
        assert!(
            result.degraded_positions.is_empty(),
            "{:?}",
            result.degraded_positions
        );
        assert_eq!(result.by_netting_set.len(), 2);
        assert_eq!(result.total_initial_margin.amount(), 24000.0);
        assert_eq!(result.by_csa.len(), 1);
        assert_eq!(result.total_required_im_collateral.amount(), 14000.0);
        assert_eq!(result.total_im_transfer.amount(), f64::from(transfer));
        assert_eq!(result.total_segregated_im.amount(), f64::from(custody));
    }
}

#[test]
fn portfolio_margin_charges_schedule_im_on_the_stated_regulatory_notional() {
    // End to end: a schedule CSA and a stated USD 1m regulatory notional
    // expiring in one year. The BCBS-IOSCO interest-rate rate for up to two
    // years is 1% and NGR is 1, so IM is 10,000. The stated SIMM delta is
    // enormous and must not enter a schedule netting set.
    let as_of = date!(2024 - 01 - 01);
    let mut spec = OtcMarginSpec::bilateral_schedule(CsaSpec::usd_regulatory("USD-OIS").unwrap());
    spec.csa.im_params.as_mut().unwrap().methodology = ImMethodology::Schedule;
    let mut trade = stated_trade(
        "schedule",
        NettingSetId::bilateral("BANK", "CSA"),
        1e12,
        100,
    );
    trade.margin_spec = Some(spec);
    trade.exposure_base = Some(Money::from((1_000_000_i64, Currency::USD)));
    let portfolio = Portfolio::builder("schedule")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new(DUMMY_ENTITY_ID))
        .position(stated_position(trade))
        .build()
        .unwrap();
    let result = portfolio_margin(
        &portfolio,
        &MarketContext::new(),
        as_of,
        &FxHashMap::default(),
    )
    .unwrap();
    assert!(
        result.degraded_positions.is_empty(),
        "{:?}",
        result.degraded_positions
    );
    let net = &result.by_netting_set[&NettingSetId::bilateral("BANK", "CSA")];
    assert_eq!(net.im_methodology, ImMethodology::Schedule);
    assert_eq!(result.total_initial_margin.amount(), 10_000.0);
}

#[test]
fn production_schedule_dispatches_and_csa_methodology_conflicts_fail() {
    let mut spec = OtcMarginSpec::bilateral_schedule(CsaSpec::usd_regulatory("USD-OIS").unwrap())
        .with_counterparty_id("BANK");
    let portfolio = book([swap_position(
        "schedule",
        spec.clone(),
        1.0,
        PositionUnit::Units,
    )]);
    let result = portfolio_margin(&portfolio, &market(), AS_OF, &FxHashMap::default()).unwrap();
    let net = &result.by_netting_set[&NettingSetId::bilateral("BANK", &spec.csa.id)];
    assert_eq!(net.im_methodology, ImMethodology::Schedule);
    // The production swap states its USD 10m contract notional as its
    // regulatory notional and is classified as interest rate, 5.04 years to its
    // 2 Jan 2029 end: the BCBS-IOSCO rate above five years is 4%. The payer
    // receives 4.5% SOFR against 4% fixed, so its mark is positive (USD
    // 276,204.29 in the independent worksheet of
    // `b6_cleared_swap_requires_a_ccp_exposure_base_and_still_marks_vm`), NGR
    // is 1 and the charge is 4% of USD 10m.
    assert!(
        result.degraded_positions.is_empty(),
        "{:?}",
        result.degraded_positions
    );
    let swap = InterestRateSwap::example().unwrap();
    let (notional, class, _) = finstack_quant_valuations::margin::schedule_im_terms(&swap, AS_OF)
        .unwrap()
        .expect("live swap");
    assert_eq!(notional, Money::from((10_000_000_i64, Currency::USD)));
    assert_eq!(class, ScheduleAssetClass::InterestRate);
    assert_eq!(net.initial_margin.amount(), 400_000.0);
    // With declared regulatory exposure, the BCBS-IOSCO one-year IRS
    // rate is 1% on USD 1m, NGR 1.
    let schedule = ScheduleImCalculator::from_registry_id("bcbs_iosco").unwrap();
    let im = schedule
        .calculate_netting_set_with_ngr(
            &[ScheduleNettingPosition::new(
                Money::from((100_i64, Currency::USD)),
                Money::from((1_000_000_i64, Currency::USD)),
                ScheduleAssetClass::InterestRate,
                1.0,
            )],
            AS_OF,
        )
        .unwrap()
        .expect("schedule amount");
    assert_eq!(im.amount.amount(), 10_000.0);
    spec.csa.im_params.as_mut().unwrap().methodology = ImMethodology::ClearingHouse;
    let invalid = book([swap_position("conflict", spec, 1.0, PositionUnit::Units)]);
    let err = build_netting_sets(&invalid).expect_err("cleared methodology on bilateral swap");
    assert!(
        err.to_string()
            .contains("Clearing status conflicts with IM methodology")
    );
}

#[test]
fn conflicting_csa_terms_are_rejected_in_either_order() {
    let mut first = OtcMarginSpec::usd_bilateral("USD-OIS")
        .expect("CSA")
        .with_counterparty_id("BANK");
    first.csa.vm_params.settlement_lag = 1;
    let mut second = first.clone();
    second.csa.vm_params.settlement_lag = 2;
    for specs in [[first.clone(), second.clone()], [second, first]] {
        let portfolio = book(specs.into_iter().enumerate().map(|(i, spec)| {
            swap_position(&format!("position-{i}"), spec, 1.0, PositionUnit::Units)
        }));
        let error = build_netting_sets(&portfolio).expect_err("conflicting CSA");
        assert!(
            error
                .to_string()
                .contains("Conflicting margin specifications")
        );
    }
}

#[test]
fn different_credit_classifications_share_one_agreement() {
    use finstack_quant_margin::types::{SimmCreditClassification, SimmCreditSector};
    let first = OtcMarginSpec::usd_bilateral("USD-OIS")
        .expect("CSA")
        .with_counterparty_id("BANK")
        .with_simm_credit_classification(SimmCreditClassification::Qualifying {
            sector: SimmCreditSector::Financial,
        });
    let second =
        first
            .clone()
            .with_simm_credit_classification(SimmCreditClassification::Qualifying {
                sector: SimmCreditSector::Sovereign,
            });
    for specs in [[first.clone(), second.clone()], [second, first]] {
        let portfolio = book(specs.into_iter().enumerate().map(|(i, spec)| {
            let id = format!("credit-{i}");
            let mut cds = CreditDefaultSwap::example().unwrap();
            cds.id = id.as_str().into();
            cds.margin_spec = Some(spec);
            Position::new(
                id.as_str(),
                DUMMY_ENTITY_ID,
                &id,
                Arc::new(cds),
                1.0,
                PositionUnit::Units,
            )
            .unwrap()
        }));
        let (netting_sets, _) = build_netting_sets(&portfolio)
            .expect("instrument classifications may differ within one CSA");
        assert_eq!(netting_sets.len(), 1);
    }
}

#[test]
fn rescale_to_mpor_uses_square_root_of_time_and_rejects_zero_source() {
    assert_eq!(rescale_to_mpor(100.0, 10, 40).unwrap(), 200.0);
    assert_eq!(rescale_to_mpor(100.0, 10, 10).unwrap(), 100.0);
    assert!(rescale_to_mpor(100.0, 0, 10).is_err());
}

#[test]
fn mo17_cross_currency_fx_delta_rebase_fails_fast() {
    let market = MarketContext::new();
    let run = MarginRun {
        market: &market,
        as_of: date!(2024 - 01 - 01),
        base_currency: Currency::USD,
        simm_calculator: SimmCalculator::new(finstack_quant_margin::SimmVersion::default())
            .expect("embedded registry"),
    };
    let mut sensitivities = SimmSensitivities::new(Currency::EUR);
    sensitivities.fx_delta.insert(Currency::USD, 1_000.0);

    let err = run
        .convert_sensitivities_to_base(sensitivities, &PositionId::new("pos-fx"))
        .expect_err("FX-delta calc-currency rebase must not silently relabel");
    assert!(
        matches!(err, Error::InvalidInput(_)),
        "unexpected error: {err}"
    );
    let msg = err.to_string();
    assert!(
        msg.contains("cannot rebase SIMM FX delta") && msg.contains("pos-fx"),
        "unexpected error: {msg}"
    );
    assert!(!msg.contains("MO-17"), "audit tag leaked: {msg}");
}

#[test]
fn test_b2_repeated_runs_do_not_accumulate_simm_sensitivities() {
    let market = market();
    // Decision #5 Option A / Record 18 §3-4: upward +1 bp exact-vertex ISDA
    // SIMM v2.6 D.2 repricing with distinct USD-OIS and USD-SOFR-3M subcurves
    // (φ = 0.993). The 40-day CSA doubles the 10-day USD charge.
    for (mpor, expected) in [(10, 275_068.37), (40, 550_136.73)] {
        let mut spec = OtcMarginSpec::usd_bilateral("USD-OIS")
            .unwrap()
            .with_counterparty_id("BANK");
        spec.csa.im_params.as_mut().unwrap().mpor_days = mpor;
        let portfolio = book([swap_position("swap", spec, 1.0, PositionUnit::Units)]);
        for _ in 0..2 {
            let result =
                portfolio_margin(&portfolio, &market, AS_OF, &FxHashMap::default()).unwrap();
            assert_eq!(result.by_netting_set.len(), 1);
            assert!(result.degraded_positions.is_empty());
            assert!(
                (result.total_initial_margin.amount() - expected).abs() < 0.005,
                "{}",
                result.total_initial_margin
            );
        }
    }
}

#[test]
fn minor18_calculate_degrades_notional_currency_mismatch_for_vm() {
    let portfolio = book([swap_position(
        "pos-1",
        OtcMarginSpec::usd_bilateral("USD-OIS")
            .unwrap()
            .with_counterparty_id("BANK"),
        1.0,
        PositionUnit::Notional(Some(Currency::EUR)),
    )]);
    let result = portfolio_margin(&portfolio, &market(), AS_OF, &FxHashMap::default()).unwrap();
    assert_eq!(result.degraded_positions.len(), 1);
    assert_eq!(result.degraded_positions[0].0.as_str(), "pos-1");
    assert!(result.degraded_positions[0].1.contains("notional currency"));
    assert!(!result.degraded_positions[0].1.contains("minor 18"));
    assert_eq!(result.total_variation_margin.amount(), 0.0);
    assert_eq!(result.total_positions, 0);
    assert_eq!(result.positions_without_margin, 1);
}

#[test]
fn m13_calculate_applies_csa_vm_threshold_and_mta() {
    // The independent swap PV is USD 276,204.292821. With a $1m threshold
    // and $100k MTA, 3.9 lots are inside the MTA, five lots require a
    // $381,021.46 collection before rounding to the next $10k.
    let mut csa = CsaSpec::usd_regulatory("USD-OIS").unwrap();
    csa.vm_params = VmParameters::with_threshold(
        Money::from((1_000_000_i64, Currency::USD)),
        Money::from((100_000_i64, Currency::USD)),
    );
    for (lots, expected) in [(3.9, 0.0), (5.0, -390_000.0)] {
        let portfolio = book([swap_position(
            "swap",
            OtcMarginSpec::bilateral_simm(csa.clone()).with_counterparty_id("BANK"),
            lots,
            PositionUnit::Units,
        )]);
        let result = portfolio_margin(&portfolio, &market(), AS_OF, &FxHashMap::default()).unwrap();
        assert!(result.degraded_positions.is_empty());
        assert_eq!(result.total_variation_margin.amount(), expected);
    }
}

#[test]
fn m10_cleared_netting_set_uses_clearing_house_im_calculator() {
    let spec = OtcMarginSpec::cleared("LCH", Currency::USD, "USD-OIS").unwrap();
    let portfolio = book([swap_position(
        "swap",
        spec.clone(),
        1.0,
        PositionUnit::Units,
    )]);
    let result = portfolio_margin(&portfolio, &market(), AS_OF, &FxHashMap::default()).unwrap();
    let net = &result.by_netting_set[&NettingSetId::cleared("LCH")];
    assert_eq!(net.im_methodology, ImMethodology::ClearingHouse);
    assert_eq!(net.initial_margin.amount(), 0.0);
    assert_eq!(result.degraded_positions.len(), 1);
    assert!(
        result.degraded_positions[0]
            .1
            .contains("requires an explicit CCP exposure base")
    );

    // An explicit USD 10m scan-risk amount attracts the LCH SwapClear 2%
    // charge. Both sides post the gross amount at the five-day MPOR.
    let calculator = ClearingHouseImCalculator::for_ccp("LCH");
    let unit = calculator
        .calculate_conservative(Money::from((10_000_000_i64, Currency::USD)))
        .unwrap();
    assert_eq!(unit, Money::from((200_000_i64, Currency::USD)));
    for (lots, days, expected) in [
        (1.0, None, 200_000_i64),
        (-1.0, Some(5), 200_000),
        (10.0, Some(5), 2_000_000),
        (-10.0, Some(20), 4_000_000),
    ] {
        let p = swap_position("swap", spec.clone(), lots, PositionUnit::Notional(None));
        let held = scale_cleared_im(&p, unit, 5, days).unwrap();
        assert_eq!(held, Money::from((expected, Currency::USD)));
    }
}

#[test]
fn m10_portfolio_margin_charges_cleared_im_on_the_stated_ccp_exposure_base() {
    // End to end: a cleared netting set with a stated USD 10m CCP exposure
    // base. LCH SwapClear's conservative proxy rate is 2%, so IM is 200,000.
    // The stated SIMM delta must not enter a cleared netting set.
    let as_of = date!(2024 - 01 - 01);
    let mut trade = stated_trade("irs-1", NettingSetId::cleared("LCH"), 9_999_999.0, 0);
    trade.exposure_base = Some(Money::from((10_000_000_i64, Currency::USD)));
    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new(DUMMY_ENTITY_ID))
        .position(stated_position(trade))
        .build()
        .unwrap();
    let result = portfolio_margin(
        &portfolio,
        &MarketContext::new(),
        as_of,
        &FxHashMap::default(),
    )
    .unwrap();
    assert!(
        result.degraded_positions.is_empty(),
        "{:?}",
        result.degraded_positions
    );
    let net = &result.by_netting_set[&NettingSetId::cleared("LCH")];
    assert_eq!(net.im_methodology, ImMethodology::ClearingHouse);
    assert_eq!(
        net.initial_margin,
        Money::from((200_000_i64, Currency::USD))
    );
    assert_eq!(
        result.total_initial_margin,
        Money::from((200_000_i64, Currency::USD))
    );
}

#[test]
fn portfolio_margin_is_invariant_across_position_and_collateral_orders() {
    let as_of = date!(2024 - 01 - 01);

    let mut csa_a = OtcMarginSpec::usd_bilateral("USD-OIS").unwrap();
    csa_a.csa.id = "CSA-A".into();
    let params_a = csa_a.csa.im_params.as_mut().unwrap();
    params_a.threshold = Money::from((5_000_i64, Currency::USD));
    params_a.mta = Money::from((500_i64, Currency::USD));
    params_a.segregated = true;

    let mut csa_b = OtcMarginSpec::usd_bilateral("USD-OIS").unwrap();
    csa_b.csa.id = "CSA-B".into();
    let params_b = csa_b.csa.im_params.as_mut().unwrap();
    params_b.threshold = Money::from((1_000_i64, Currency::USD));
    params_b.mta = Money::from((250_i64, Currency::USD));
    params_b.segregated = false;

    let mut t1 = stated_trade("pos-1", NettingSetId::bilateral("BANK_A", "NS-1"), 100.0, 0);
    t1.margin_spec = Some(csa_a.clone());
    let mut t2 = stated_trade("pos-2", NettingSetId::bilateral("BANK_A", "NS-2"), 100.0, 0);
    t2.margin_spec = Some(csa_a);
    let mut t3 = stated_trade("pos-3", NettingSetId::bilateral("BANK_B", "NS-3"), 50.0, 0);
    t3.margin_spec = Some(csa_b);

    let forward_positions = vec![
        stated_position(t1.clone()),
        stated_position(t2.clone()),
        stated_position(t3.clone()),
    ];
    let reverse_positions = vec![
        stated_position(t3),
        stated_position(t2),
        stated_position(t1),
    ];

    let mut forward_collateral = FxHashMap::default();
    forward_collateral.insert("CSA-A".to_string(), Money::from((4_000_i64, Currency::USD)));
    forward_collateral.insert("CSA-B".to_string(), Money::from((1_000_i64, Currency::USD)));

    let mut reverse_collateral = FxHashMap::default();
    reverse_collateral.insert("CSA-B".to_string(), Money::from((1_000_i64, Currency::USD)));
    reverse_collateral.insert("CSA-A".to_string(), Money::from((4_000_i64, Currency::USD)));

    let forward_portfolio = book(forward_positions);
    let reverse_portfolio = book(reverse_positions);

    let forward_result = portfolio_margin(
        &forward_portfolio,
        &MarketContext::new(),
        as_of,
        &forward_collateral,
    )
    .unwrap();
    let reverse_result = portfolio_margin(
        &reverse_portfolio,
        &MarketContext::new(),
        as_of,
        &reverse_collateral,
    )
    .unwrap();

    assert_eq!(
        serde_json::to_vec(&forward_result).unwrap(),
        serde_json::to_vec(&reverse_result).unwrap()
    );
    let csa_keys: Vec<&str> = forward_result.by_csa.keys().map(String::as_str).collect();
    assert_eq!(csa_keys, vec!["CSA-A", "CSA-B"]);
    // ISDA SIMM v2.6 USD 5Y weight = 60, 10d MPOR:
    // NS-1 = 6,000, NS-2 = 6,000 => CSA-A gross = 12,000, threshold = 5,000 => required = 7,000 (segregated), current = 4,000 => transfer = 3,000.
    // NS-3 = 3,000 => CSA-B gross = 3,000, threshold = 1,000 => required = 2,000 (not segregated), current = 1,000 => transfer = 1,000.
    assert_eq!(
        forward_result.total_initial_margin,
        Money::from((15_000_i64, Currency::USD))
    );
    assert_eq!(
        forward_result.total_required_im_collateral,
        Money::from((9_000_i64, Currency::USD))
    );
    assert_eq!(
        forward_result.total_im_transfer,
        Money::from((4_000_i64, Currency::USD))
    );
    assert_eq!(
        forward_result.total_segregated_im,
        Money::from((7_000_i64, Currency::USD))
    );
}

#[test]
fn unknown_im_collateral_csa_error_is_deterministic_across_insertion_orders() {
    let as_of = date!(2024 - 01 - 01);
    let portfolio = book([]);

    let mut forward = FxHashMap::default();
    for key in ["CSA-Z", "CSA-A", "CSA-M"] {
        forward.insert(key.to_string(), Money::from((100_i64, Currency::USD)));
    }
    let mut reverse = FxHashMap::default();
    for key in ["CSA-M", "CSA-A", "CSA-Z"] {
        reverse.insert(key.to_string(), Money::from((100_i64, Currency::USD)));
    }

    let err_fwd = portfolio_margin(&portfolio, &MarketContext::new(), as_of, &forward)
        .expect_err("unknown CSA must fail");
    let err_rev = portfolio_margin(&portfolio, &MarketContext::new(), as_of, &reverse)
        .expect_err("unknown CSA must fail");

    assert!(matches!(err_fwd, Error::InvalidInput(_)));
    assert!(matches!(err_rev, Error::InvalidInput(_)));
    assert!(
        err_fwd.to_string().contains("CSA-A"),
        "expected lexicographically smallest unknown CSA, got: {err_fwd}"
    );
    assert_eq!(err_fwd.to_string(), err_rev.to_string());
}

#[test]
fn build_netting_sets_reports_first_conflicting_csa_in_portfolio_order() {
    let make_trade = |id: &str, cpty: &str, ns: &str, csa_id: &str| {
        let mut spec = OtcMarginSpec::usd_bilateral("USD-OIS").unwrap();
        spec.csa.id = csa_id.into();
        let mut trade = stated_trade(id, NettingSetId::bilateral(cpty, ns), 0.0, 0);
        trade.margin_spec = Some(spec);
        stated_position(trade)
    };

    // CSA-1 has two counterparties (BANK_A, BANK_B), followed by CSA-2 with two counterparties.
    let portfolio = book([
        make_trade("p1", "BANK_A", "NS-1", "CSA-1"),
        make_trade("p2", "BANK_B", "NS-2", "CSA-1"),
        make_trade("p3", "BANK_C", "NS-3", "CSA-2"),
        make_trade("p4", "BANK_D", "NS-4", "CSA-2"),
    ]);
    let err = build_netting_sets(&portfolio).expect_err("conflicting CSA counterparties must fail");
    assert!(
        err.to_string().contains("CSA-1"),
        "expected first-encountered conflicting CSA 'CSA-1', got: {err}"
    );
}

#[test]
fn portfolio_margin_vm_preserves_sub_ulp_cancellation_and_exact_negation() {
    let as_of = date!(2024 - 01 - 01);
    let ns = NettingSetId::bilateral("BANK_A", "NO_CSA");
    let make_trade = |id: &str, amount: &str| FixedTrade {
        id: id.to_owned(),
        netting_set: ns.clone(),
        ir_delta_5y: 0.0,
        mtm: Money::from_decimal_str(amount, Currency::USD).unwrap(),
        margin_spec: None,
        exposure_base: None,
        expiry: date!(2025 - 01 - 01),
        attributes: Default::default(),
    };

    let big_pos = make_trade("big-pos", "1000000000000000");
    let cent = make_trade("cent", "0.01");
    let big_neg = make_trade("big-neg", "-1000000000000000");

    for order in [
        [big_pos.clone(), cent.clone(), big_neg.clone()],
        [cent, big_pos, big_neg],
    ] {
        let portfolio = book(order.into_iter().map(stated_position));
        let result = portfolio_margin(
            &portfolio,
            &MarketContext::new(),
            as_of,
            &FxHashMap::default(),
        )
        .unwrap();
        assert_eq!(
            result.total_variation_margin,
            Money::from_decimal_str("-0.01", Currency::USD).unwrap()
        );
    }
}

#[test]
fn portfolio_margin_cleared_im_preserves_sub_ulp_sum() {
    let as_of = date!(2024 - 01 - 01);
    let make_cleared = |id: &str, exposure: &str| FixedTrade {
        id: id.to_owned(),
        netting_set: NettingSetId::cleared("LCH"),
        ir_delta_5y: 0.0,
        mtm: Money::zero(Currency::USD),
        margin_spec: None,
        exposure_base: Some(Money::from_decimal_str(exposure, Currency::USD).unwrap()),
        expiry: date!(2025 - 01 - 01),
        attributes: Default::default(),
    };

    // LCH conservative proxy = 2%: 2% of 5e16 = 1e15, 2% of 0.50 = 0.01.
    let portfolio = book([
        stated_position(make_cleared("large", "50000000000000000")),
        stated_position(make_cleared("small", "0.50")),
    ]);
    let result = portfolio_margin(
        &portfolio,
        &MarketContext::new(),
        as_of,
        &FxHashMap::default(),
    )
    .unwrap();
    assert_eq!(
        result.total_initial_margin,
        Money::from_decimal_str("1000000000000000.01", Currency::USD).unwrap()
    );
}

#[test]
fn apply_csa_im_terms_preserves_sub_ulp_multi_csa_totals() {
    let market = market();
    let run = MarginRun {
        market: &market,
        as_of: AS_OF,
        base_currency: Currency::USD,
        simm_calculator: SimmCalculator::new(finstack_quant_margin::SimmVersion::default())
            .unwrap(),
    };

    let mut result = PortfolioMarginResult::new(AS_OF, Currency::USD);
    let mut sets = NettingSets::default();
    for (cpty, csa_id, im_str) in [
        ("BANK_A", "CSA-A", "1000000000000000"),
        ("BANK_B", "CSA-B", "0.01"),
    ] {
        let mut spec = OtcMarginSpec::usd_bilateral("USD-OIS").unwrap();
        spec.csa.id = csa_id.into();
        let params = spec.csa.im_params.as_mut().unwrap();
        params.threshold = Money::zero(Currency::USD);
        params.mta = Money::zero(Currency::USD);
        params.segregated = true;

        let id = NettingSetId::bilateral(cpty, csa_id);
        let mut set = NettingSet::new(id.clone());
        set.margin_spec = Some(spec);
        sets.insert(id.clone(), set);

        let mut statement = NettingSetMargin::new(
            id,
            AS_OF,
            Money::from_decimal_str(im_str, Currency::USD).unwrap(),
            Money::zero(Currency::USD),
            1,
            ImMethodology::Simm,
        )
        .unwrap();
        statement.csa_id = Some(csa_id.into());
        result.add_netting_sets([statement]).unwrap();
    }

    run.apply_csa_im_terms(&sets, &mut result, &FxHashMap::default())
        .unwrap();
    let expected = Money::from_decimal_str("1000000000000000.01", Currency::USD).unwrap();
    assert_eq!(result.total_required_im_collateral, expected);
    assert_eq!(result.total_im_transfer, expected);
    assert_eq!(result.total_segregated_im, expected);
}
