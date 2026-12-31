//! Internal cashflow-replay regression cases for MBS OAS performance workloads.
//!
//! `mc_oas_references.json` is explicitly scoped as an internal Philox/Hull-White
//! cashflow-replay regression fixture for the `#[ignore]`d `accuracy_seeds!`
//! performance suite (see `fi_fixtures_reference.py` for independent verification
//! of `first_payment_years`, bracket monotonicity, deterministic `RatePath` PVs,
//! and the zero-volatility analytical MBS OAS benchmark). The fresh-pool cases
//! were regenerated with the issue month as PSA month 1 by replaying the
//! cases' Hull-White rate paths through an independent projection
//! (`.plans/notebook-analyst-remediation/psa-references/t_mc_replay.py`).
//!
//! Separately, `deterministic_zero_vol_mbs_oas_matches_analytical_annuity` tests
//! the real `calculate_mc_oas` solver with `hw1f_sigma = 0.0` against the
//! independent closed-form analytical MBS OAS from `fi_fixtures_reference.py`.

use super::*;
use crate::mbs_passthrough::{AgencyProgram, PoolType};
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DateExt;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_test_support::discount_forward_curves;
use serde::Deserialize;
use std::collections::BTreeMap;
use time::macros::date;

const SPREADS: [f64; 8] = [-0.10, -0.05, -0.01, 0.0, 0.01, 0.05, 0.10, 0.20];
const QUOTE_PCT: f64 = 95.0;

/// Production value at a continuous spread, which does not depend on zero rates.
fn continuous_spread_value(coefficients: &[f64], times: &[f64], spread: f64) -> f64 {
    let zero_rates = vec![0.0; times.len()];
    spread_value(
        coefficients,
        times,
        &zero_rates,
        Compounding::Continuous,
        spread,
    )
    .expect("continuous spread value")
}

struct Fixture {
    case: &'static str,
    pool: AgencyMbsPassthrough,
    market: MarketContext,
    as_of: Date,
}

fn fixture(index: usize) -> Fixture {
    if index == 0 {
        let as_of = date!(2025 - 01 - 01);
        let mut pool = AgencyMbsPassthrough::example().expect("original MBS fixture");
        pool.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(QUOTE_PCT);
        return Fixture {
            case: "agency_mbs_metrics/oas",
            pool,
            market: MarketContext::new()
                .insert(discount_forward_curves::flat_discount(
                    "USD-OIS",
                    as_of,
                    0.05,
                    finstack_quant_core::dates::DayCount::Act365F,
                ))
                .expect("insert market curve"),
            as_of,
        };
    }
    let (case, paths, months, agency, delay, act360, seasoned) = [
        (
            "agency_mbs_oas_scaling/paths_512_months_360",
            512,
            360,
            AgencyProgram::Fnma,
            None,
            false,
            false,
        ),
        (
            "agency_mbs_oas_scaling/paths_2048_months_360",
            2048,
            360,
            AgencyProgram::Fnma,
            None,
            false,
            false,
        ),
        (
            "agency_mbs_oas_scaling/paths_8192_months_360",
            8192,
            360,
            AgencyProgram::Fnma,
            None,
            false,
            false,
        ),
        (
            "agency_mbs_oas_scaling/paths_2048_months_60",
            2048,
            60,
            AgencyProgram::Fnma,
            None,
            false,
            false,
        ),
        (
            "agency_mbs_oas_scaling/paths_2048_months_180",
            2048,
            180,
            AgencyProgram::Fnma,
            None,
            false,
            false,
        ),
        (
            "agency_mbs_oas_scaling/gnma_i_paths_2048_months_360",
            2048,
            360,
            AgencyProgram::GnmaI,
            None,
            false,
            false,
        ),
        (
            "agency_mbs_oas_scaling/delay_15_paths_2048_months_360",
            2048,
            360,
            AgencyProgram::Fnma,
            Some(15),
            false,
            false,
        ),
        (
            "agency_mbs_oas_scaling/fresh_act360_paths_2048_months_300",
            2048,
            300,
            AgencyProgram::Fnma,
            None,
            true,
            false,
        ),
        (
            "agency_mbs_oas_scaling/seasoned_act360_paths_2048_months_300",
            2048,
            300,
            AgencyProgram::Fnma,
            None,
            true,
            true,
        ),
    ][index - 1];
    let as_of = if act360 {
        date!(2026 - 01 - 15)
    } else {
        date!(2025 - 01 - 01)
    };
    let accrual_start = as_of.replace_day(1).expect("accrual month");
    let issue = if seasoned {
        date!(2021 - 01 - 01)
    } else {
        accrual_start
    };
    let mut pool = AgencyMbsPassthrough::builder()
        .id(InstrumentId::new("MBS-OAS-B4"))
        .pool_id("MBS-OAS-B4-POOL".into())
        .agency(agency)
        .pool_type(PoolType::Generic)
        .original_face(Money::from((1_000_000_i64, Currency::USD)))
        .current_face(Money::from((
            if act360 { 850_000_i64 } else { 1_000_000_i64 },
            Currency::USD,
        )))
        .wac(0.045)
        .coupon(0.04)
        .servicing_fee_bp(25.0)
        .guarantee_fee_bp(25.0)
        .wam_months(months)
        .issue_date(issue)
        .issue_loan_age_months(0)
        .maturity(
            accrual_start
                .add_months(i32::try_from(months).expect("bounded WAM"))
                .expect("contractual maturity"),
        )
        .stated_delay_days_opt(delay)
        .last_paid_accrual_end_opt(None)
        .prepayment_spec(PrepaymentModelSpec::psa(1.0).expect("valid model"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(if act360 {
            DayCount::Act360
        } else {
            DayCount::Thirty360
        })
        .build()
        .expect("B4 MBS fixture");
    pool.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(QUOTE_PCT);
    let model = &mut pool.instrument_pricing_overrides.model_config;
    model.mc_paths = Some(paths);
    model.hw1f_mean_reversion = Some(0.05);
    model.hw1f_sigma = Some(0.01);
    model.mc_seed_scenario = Some("base".into());
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .knots([(0.0, 1.0), (40.0, 0.135_335_283_236_612_7)])
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("B4 flat discount curve");
    Fixture {
        case,
        pool,
        market: MarketContext::new()
            .insert(curve)
            .expect("insert market curve"),
        as_of,
    }
}

#[derive(Deserialize)]
struct Reference {
    seed: u64,
    first_payment_years: f64,
    pv: [f64; 8],
    root_spreads: [f64; 3],
    root_pvs: [f64; 3],
}

fn assert_pv(actual: f64, expected: f64, spread: f64) {
    let tolerance = 1e-8_f64.max(1e-10 * expected.abs());
    assert!(
        (actual - expected).abs() <= tolerance,
        "spread {spread}, PV {actual}, reference {expected}"
    );
}

fn run_case(index: usize, scenario: &str) {
    let mut fixture = fixture(index);
    // The stored spreads are continuous.
    fixture
        .pool
        .instrument_pricing_overrides
        .model_config
        .oas_quote_compounding = Some(Compounding::Continuous);
    let cases: BTreeMap<String, BTreeMap<String, Reference>> =
        serde_json::from_str(include_str!("mc_oas_references.json")).expect("MBS OAS references");
    let reference = &cases[fixture.case][scenario];
    if scenario != "base" {
        fixture
            .pool
            .instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some(scenario.into());
    }
    let config = McOasConfig::resolve(&fixture.pool).expect("MC configuration");
    assert_eq!(config.seed, reference.seed);
    let oas = calculate_mc_oas(
        &fixture.pool,
        QUOTE_PCT,
        &fixture.market,
        fixture.as_of,
        &config,
    )
    .expect("production OAS");
    assert!(
        (oas - reference.root_spreads[1]).abs() <= 1e-7,
        "{} / {scenario} / OAS {oas}, reference {}",
        fixture.case,
        reference.root_spreads[1]
    );

    // Exercise the projection kernel on the same fixed scenarios. The
    // independent PV grid tests the full path reduction at every spread.
    let pool = quote_basis_pool(&fixture.pool, fixture.as_of).expect("quote-basis pool");
    let discount = fixture
        .market
        .get_discount(&pool.discount_curve_id)
        .expect("discount curve");
    let months = pool.wam_months as usize;
    let steps = mc_step_schedule(
        &pool,
        fixture.as_of,
        months,
        discount.day_count(),
        discount.day_count_context(),
    )
    .expect("monthly schedule");
    assert!((steps.spread_times[0] - reference.first_payment_years).abs() < 1e-15);
    assert_eq!(
        steps.spread_times, steps.payment_times,
        "Act/365F quote clock"
    );
    let params = HullWhiteParams::constant(config.hw1f_mean_reversion, config.hw1f_sigma).unwrap();
    let hw = FittedHullWhite::new(params, discount, fixture.as_of).unwrap();
    let paths = simulate_rate_paths(&hw, &steps, config.num_paths, config.seed).unwrap();
    assert_eq!(paths.len(), config.num_paths);
    for path in &paths {
        assert_eq!(path.rates.len(), months);
        assert_eq!(path.payment_discounts.len(), months);
        assert!(
            path.rates
                .iter()
                .chain(&path.payment_discounts)
                .all(|x| x.is_finite())
        );
    }
    let coefficients = mean_zero_oas_cashflows(
        &pool,
        &paths,
        hw.get_initial_rate().unwrap(),
        super::super::PREPAY_RATE_SENSITIVITY,
        &steps,
    );
    assert_eq!(coefficients.len(), months);
    assert!(coefficients.iter().all(|cf| cf.is_finite() && *cf >= 0.0));
    for (spread, expected) in SPREADS
        .into_iter()
        .zip(reference.pv)
        .chain(reference.root_spreads.into_iter().zip(reference.root_pvs))
    {
        assert_pv(
            continuous_spread_value(&coefficients, &steps.spread_times, spread),
            expected,
            spread,
        );
    }
}

/// Exercise the production factorization with negative payment adjustments,
/// incomplete paths and a payoff that ends before the available rate horizon.
#[test]
fn production_factorization_preserves_negative_extra_and_early_exit() {
    let fixture = fixture(7);
    let pool = quote_basis_pool(&fixture.pool, fixture.as_of).expect("quote-basis pool");
    let discount = fixture
        .market
        .get_discount(&pool.discount_curve_id)
        .expect("discount curve");
    let steps = mc_step_schedule(
        &pool,
        fixture.as_of,
        12,
        discount.day_count(),
        discount.day_count_context(),
    )
    .expect("short monthly schedule");
    // Jan 15 settlement in the same month, then monthly payments rolled
    // on the USNY calendar. Discounts are fixed 4% continuous Act/365F inputs.
    assert!((steps.payment_times[0] - 0.038_356_164_383_561_646).abs() < 1e-15);
    let path = RatePath {
        payment_discounts: vec![
            0.9984669297792516,
            0.9947535370413465,
            0.9918145070108791,
            0.988667442452346,
            0.9854223662377162,
            0.9819726907689891,
            0.9788568546618119,
            0.9755370654424911,
            0.9722285352754088,
            0.9690374160380029,
            0.9655392811652148,
            0.9625810714385065,
        ],
        rates: vec![
            0.04, 0.041, 0.042, 0.04, 0.041, 0.042, 0.04, 0.041, 0.042, 0.04, 0.041, 0.042,
        ],
    };
    let short_path = RatePath {
        rates: path.rates[..2].to_vec(),
        payment_discounts: path.payment_discounts[..2].to_vec(),
    };
    let base_rate = 0.05;
    let mut early_pool = pool.clone();
    early_pool.current_face = Money::from((100_i64, Currency::USD));
    early_pool.prepayment_spec = PrepaymentModelSpec::constant_cpr(1.0).expect("valid model");
    let early_steps = mc_step_schedule(
        &early_pool,
        fixture.as_of,
        12,
        discount.day_count(),
        discount.day_count_context(),
    )
    .expect("early-payoff schedule");
    // Independent annuity-factor calculation with January 2025, the issue
    // month, as PSA month 1 (.plans/notebook-analyst-remediation/psa-references/t_mc_deterministic.py).
    // With 100% CPR the remaining balance falls below one cent after month 1.
    for (candidate_pool, candidate_path, candidate_steps, active_months, expected) in [
        (
            &pool,
            &path,
            &steps,
            12,
            [
                81822.8510086734,
                79634.17381078463,
                77936.6858058741,
                77519.55127260783,
                77105.26791224636,
                75476.21679130371,
                73501.51296796447,
                69747.88711980323,
            ],
        ),
        (
            &pool,
            &short_path,
            &steps,
            2,
            [
                10307.11613455579,
                10262.730851980257,
                10227.400184694536,
                10218.592076581866,
                10209.793767504154,
                10174.698277846881,
                10131.047935129272,
                10044.471584114897,
            ],
        ),
        (
            &early_pool,
            &path,
            &early_steps,
            1,
            // Exact 12-month sum without the retired $0.01 truncation cutoff
            // (which dropped ~1 bp of residual principal on a $100 face pool).
            [
                100.564_593_007_771_9,
                100.371_867_381_060_88,
                100.217_952_999_607_22,
                100.179_511_317_976_62,
                100.141_084_390_483_26,
                99.987_524_108_433_58,
                99.795_905_043_719_98,
                99.413_768_520_786_14,
            ],
        ),
    ] {
        let coefficients = mean_zero_oas_cashflows(
            candidate_pool,
            std::slice::from_ref(candidate_path),
            base_rate,
            super::super::PREPAY_RATE_SENSITIVITY,
            candidate_steps,
        );
        assert_eq!(coefficients.len(), 12);
        assert!(coefficients[..active_months].iter().all(|cf| *cf > 0.0));
        assert!(
            coefficients[active_months..].iter().all(|cf| *cf < 0.01),
            "tail payments after payoff must remain sub-cent without the 0.01 truncation cutoff"
        );
        for (spread, pv) in SPREADS.into_iter().zip(expected) {
            assert_pv(
                continuous_spread_value(&coefficients, &candidate_steps.spread_times, spread),
                pv,
                spread,
            );
        }
    }
}

/// Independent zero-volatility (`hw1f_sigma = 0.0`) analytical MBS OAS check
/// (no RNG dependence). `fi_fixtures_reference.py` gives -0.0035643923204365276
/// continuous. On the flat 5% curve of this case that is
/// `2 (e^((0.05 - 0.00356439232)/2) - e^(0.05/2))` semiannual, the default.
#[test]
fn deterministic_zero_vol_mbs_oas_matches_analytical_annuity() {
    let mut fx = fixture(0);
    let model = &mut fx.pool.instrument_pricing_overrides.model_config;
    model.mc_paths = Some(2);
    model.hw1f_mean_reversion = Some(0.05);
    model.hw1f_sigma = Some(0.0);
    let config = McOasConfig::resolve(&fx.pool).expect("deterministic MC-OAS config");
    let oas = calculate_mc_oas(&fx.pool, QUOTE_PCT, &fx.market, fx.as_of, &config)
        .expect("zero-vol MBS OAS");
    let expected = -0.003_651_370_645_788_798;
    assert!(
        (oas - expected).abs() <= 1e-6,
        "zero-vol OAS={oas}, analytical={expected}"
    );
}

macro_rules! accuracy_seeds {
    ($module:ident, $fixture:expr) => {
        mod $module {
            use super::*;
            #[test]
            #[ignore = "full-size MBS OAS accuracy regression"]
            fn base() {
                run_case($fixture, "base");
            }
            #[test]
            #[ignore = "full-size MBS OAS accuracy regression"]
            fn seed_0() {
                run_case($fixture, "b4-mbs-seed-0");
            }
            #[test]
            #[ignore = "full-size MBS OAS accuracy regression"]
            fn seed_1() {
                run_case($fixture, "b4-mbs-seed-1");
            }
            #[test]
            #[ignore = "full-size MBS OAS accuracy regression"]
            fn seed_2() {
                run_case($fixture, "b4-mbs-seed-2");
            }
            #[test]
            #[ignore = "full-size MBS OAS accuracy regression"]
            fn seed_3() {
                run_case($fixture, "b4-mbs-seed-3");
            }
            #[test]
            #[ignore = "full-size MBS OAS accuracy regression"]
            fn seed_4() {
                run_case($fixture, "b4-mbs-seed-4");
            }
            #[test]
            #[ignore = "full-size MBS OAS accuracy regression"]
            fn seed_5() {
                run_case($fixture, "b4-mbs-seed-5");
            }
            #[test]
            #[ignore = "full-size MBS OAS accuracy regression"]
            fn seed_6() {
                run_case($fixture, "b4-mbs-seed-6");
            }
            #[test]
            #[ignore = "full-size MBS OAS accuracy regression"]
            fn seed_7() {
                run_case($fixture, "b4-mbs-seed-7");
            }
        }
    };
}
accuracy_seeds!(original_512_348, 0);
accuracy_seeds!(paths_512_months_360, 1);
accuracy_seeds!(paths_2048_months_360, 2);
accuracy_seeds!(paths_8192_months_360, 3);
accuracy_seeds!(paths_2048_months_60, 4);
accuracy_seeds!(paths_2048_months_180, 5);
accuracy_seeds!(gnma_i_paths_2048_months_360, 6);
accuracy_seeds!(delay_15_paths_2048_months_360, 7);
accuracy_seeds!(fresh_act360_paths_2048_months_300, 8);
accuracy_seeds!(seasoned_act360_paths_2048_months_300, 9);
