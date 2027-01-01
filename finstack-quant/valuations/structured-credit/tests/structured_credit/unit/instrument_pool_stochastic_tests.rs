//! Stochastic pools of real instruments: per-name factor paths, revolver
//! utilization linked to the simulated spread, funding diagnostics per path,
//! and option-adjusted spread on instrument collateral.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_models::credit::pool::{CorrelationStructure, StochasticDefaultSpec};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::results::structured_credit::{
    StochasticPricingResult, StructuredCreditPricingMode,
};
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    CreditSpreadProcessSpec, DrawRepaySpec, McConfig, RevolvingCredit, RevolvingCreditFees,
    StochasticUtilizationSpec, UtilizationProcess,
};
use finstack_quant_valuations_structured_credit::structured_credit::{
    CallExercisePolicy, InstrumentCollateral, OasConfig, StructuredCredit, tranche_oas,
};
use time::macros::date;

use super::instrument_pool_tests::{DealSpec, deal_with, fixed_revolver, market_with_curves, usd};

const CLOSING: Date = date!(2024 - 01 - 15);
const MATURITY: Date = date!(2034 - 01 - 15);
const HAZARD_ID: &str = "BORROWER-HZ";

/// Stochastic-utilization revolver. `credit` attaches the borrower hazard
/// curve with a market-anchored spread process so the utilization target can
/// follow the simulated spread through `spread_sensitivity`.
fn stochastic_revolver(
    theta: f64,
    volatility: f64,
    spread_sensitivity: f64,
    credit: bool,
) -> RevolvingCredit {
    let mc_config = if credit {
        Some(McConfig {
            correlation_matrix: None,
            credit_spread_process: CreditSpreadProcessSpec::MarketAnchored {
                credit_curve_id: HAZARD_ID.into(),
                kappa: 0.5,
                implied_vol: 0.6,
                tenor_years: None,
            },
            interest_rate_process: None,
            util_credit_corr: Some(0.5),
        })
    } else {
        Some(McConfig {
            correlation_matrix: None,
            credit_spread_process: CreditSpreadProcessSpec::Constant(0.0),
            interest_rate_process: None,
            util_credit_corr: None,
        })
    };
    let mut builder = RevolvingCredit::builder()
        .id("RCF-STOCH".into())
        .commitment(usd(50_000_000.0))
        .drawn(usd(10_000_000.0))
        .issue_date(CLOSING)
        .maturity(date!(2027 - 01 - 15))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).expect("fees"))
        .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
            StochasticUtilizationSpec {
                utilization_process: UtilizationProcess::MeanReverting {
                    theta,
                    kappa: 1.0,
                    sigma: volatility,
                    spread_sensitivity,
                },
                mc_config,
            },
        )))
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(
            InstrumentPricingOverrides::default()
                .with_mc_paths(2)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .recovery_rate(0.4)
        .leq(0.5);
    if credit {
        builder = builder.credit_curve_id(HAZARD_ID.into());
    }
    builder
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("stochastic revolver")
}

/// Fixed, floating and callable bonds, a deterministic revolver and a
/// zero-volatility stochastic revolver, with every draw fundable.
fn zero_volatility_deal(reserve: f64, theta: f64) -> StructuredCredit {
    let mut deal = deal_with(DealSpec {
        collateral: InstrumentCollateral {
            bonds: vec![
                Bond::example().expect("fixed bond"),
                Bond::example_floating().expect("floating bond"),
                Bond::example_callable().expect("callable bond"),
            ],
            revolvers: vec![
                fixed_revolver(CLOSING, date!(2027 - 01 - 15)),
                stochastic_revolver(theta, 0.0, 0.0, false),
            ],
            call_exercise: CallExercisePolicy::FirstCall,
            ..Default::default()
        },
        reserve,
        reserve_target: None,
        closing: CLOSING,
        maturity: MATURITY,
        senior: 11_700_000.0,
        senior_coupon: 0.05,
        equity: 1_300_000.0,
    });
    deal.credit_model.factor_mean_reversion = Some(0.0);
    deal.stochastic_seed = Some(42);
    deal
}

fn monte_carlo(num_paths: usize) -> StructuredCreditPricingMode {
    StructuredCreditPricingMode::MonteCarlo {
        num_paths,
        antithetic: true,
    }
}

fn tranche_npv(result: &StochasticPricingResult, id: &str) -> f64 {
    result
        .tranche_results
        .iter()
        .find(|t| t.tranche_id == id)
        .unwrap_or_else(|| panic!("tranche {id}"))
        .npv
        .amount()
}

/// The independent ledger holds the USD 50m facility at USD 10m throughout.
/// Its opening utilization and target are both 20%. With no volatility,
/// spread sensitivity or defaults every path follows this stationary state.
#[test]
fn zero_volatility_paths_reproduce_the_deterministic_pool() {
    let deal = zero_volatility_deal(60_000_000.0, 0.20);
    let market = market_with_curves(CLOSING);

    let deterministic = deal.value(&market, CLOSING).expect("deterministic pv");
    let stochastic = deal
        .price_stochastic_with_mode(
            &market,
            CLOSING,
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 4,
                antithetic: false,
            },
            None,
        )
        .expect("stochastic pricing of instrument collateral");

    assert_eq!(stochastic.num_paths, 4);
    assert_eq!(
        stochastic.pv_std_error, 0.0,
        "every path must be identical without volatility"
    );
    assert_eq!(stochastic.unfunded_draw_path_fraction, 0.0);
    // Offline ACT/360 cash ledger with QuantLib 1.43 SOFR and NYSE dates.
    // Discount at 3% continuous. The fixed revolver runs at USD 10m, 15m,
    // then 12m, and the frozen one at 10m. Both charge 6% plus 10 bp on
    // drawn, 25 bp on unused and 5 bp on commitment. Include the 103 call
    // in 2027 and USD 55m unused reserve at final. For A see the OAS test.
    // USD 1e-6 covers rounding over the 40 periods on both pricing paths.
    assert!((deterministic.amount() - 71_606_761.924_669_07).abs() < 1e-6);
    assert!((stochastic.npv.amount() - 71_606_761.924_669_07).abs() < 1e-6);
    assert_eq!(stochastic.tranche_results.len(), 2);
    for (id, expected) in [("A", 12_289_726.302_026_175), ("EQ", 59_317_035.622_642_9)] {
        let value = deal
            .value_tranche(id, &market, CLOSING)
            .expect("tranche pv");
        assert!(
            (value.amount() - expected).abs() < 1e-6,
            "deterministic {id}"
        );
        assert!(
            (tranche_npv(&stochastic, id) - expected).abs() < 1e-6,
            "stochastic {id}"
        );
    }
    // The deterministic revolver draws 5M once and the frozen stochastic
    // revolver never draws, so the expected draws are exactly that.
    assert!(
        (stochastic.expected_collateral_draws.amount() - 5_000_000.0).abs() < 1e-6,
        "expected draws {}",
        stochastic.expected_collateral_draws.amount()
    );
}

/// MC-11 retains deterministic mean reversion even without volatility.
#[test]
fn zero_volatility_does_not_freeze_utilization_away_from_target() {
    let deal = zero_volatility_deal(60_000_000.0, 0.50);
    let market = market_with_curves(CLOSING);
    let result = deal
        .price_stochastic_with_mode(
            &market,
            CLOSING,
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 4,
                antithetic: false,
            },
            None,
        )
        .expect("zero-volatility pool");

    // Closed-form OU drift from 2024-01-15 to the last live quarter end
    // 2026-10-15, 1004 ACT/365F days. The USD 50m line moves from 20%
    // towards 50% with kappa=1. Offline 60-digit Decimal evaluation gives
    // USD 14,041,738.650116179 drawn, plus USD 5m on the fixed facility.
    // A microdollar covers summation rounding across the eleven draws.
    assert!(
        (result.expected_collateral_draws.amount() - 19_041_738.650_116_18).abs() < 1e-6,
        "expected draws {}",
        result.expected_collateral_draws.amount()
    );
    assert_eq!(result.pv_std_error, 0.0);
    assert_eq!(result.unfunded_draw_path_fraction, 0.0);
}

/// An unfundable mandatory scheduled draw fails both deterministic and
/// stochastic valuation (Record 08 item 6 / Record 16 item 4), while an
/// unfundable discretionary utilization draw is capped and recorded per path.
#[test]
fn unfunded_draws_are_recorded_per_path() {
    let market = market_with_curves(CLOSING);
    let unfundable_mandatory = zero_volatility_deal(1_000_000.0, 0.50);
    let err = unfundable_mandatory
        .value(&market, CLOSING)
        .expect_err("the deterministic run must refuse an unfundable calendar");
    assert!(err.to_string().contains("exceeds the reserve"), "{err}");
    let stoch_err = unfundable_mandatory
        .price_stochastic_with_mode(&market, CLOSING, monte_carlo(2), None)
        .expect_err("stochastic run must fail unfundable mandatory scheduled draws");
    assert!(
        stoch_err.to_string().contains("mandatory collateral draws"),
        "{stoch_err}"
    );

    // Reserve of 6M covers the 5M mandatory draw on the fixed revolver, leaving
    // 1M against ~14M of stochastic discretionary draws -> capped & recorded.
    let discretionary_shortfall = zero_volatility_deal(6_000_000.0, 0.50);
    let stochastic = discretionary_shortfall
        .price_stochastic_with_mode(&market, CLOSING, monte_carlo(2), None)
        .expect("stochastic pricing records discretionary draw shortfalls");
    assert_eq!(stochastic.unfunded_draw_path_fraction, 1.0);
}

/// Borrower hazard curve whose term structure rises, so the market-anchored
/// spread process reverts above its starting level: a widening spread path
/// on average.
fn widening_hazard_curve() -> HazardCurve {
    HazardCurve::builder(HAZARD_ID)
        .base_date(CLOSING)
        .knots([(1.0, 0.04), (3.0, 0.10), (5.0, 0.14)])
        .recovery_rate(0.4)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard curve")
}

fn spread_linked_deal(spread_sensitivity: f64) -> StructuredCredit {
    let mut deal = deal_with(DealSpec {
        collateral: InstrumentCollateral {
            bonds: vec![Bond::example().expect("fixed bond")],
            revolvers: vec![stochastic_revolver(0.5, 0.25, spread_sensitivity, true)],
            ..Default::default()
        },
        reserve: 40_000_000.0,
        reserve_target: None,
        closing: CLOSING,
        maturity: MATURITY,
        senior: 45_900_000.0,
        senior_coupon: 0.05,
        equity: 5_100_000.0,
    });
    deal.instrument_pricing_overrides
        .model_config
        .structured_credit_pool_granularity =
        Some(finstack_quant_models::credit::pool::PoolGranularity::PerName);
    deal.credit_model.correlation_structure =
        Some(CorrelationStructure::flat(0.30).expect("spread correlation"));
    deal.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::gaussian_copula(0.02, 0.3));
    deal.credit_model.factor_mean_reversion = Some(0.0);
    deal.stochastic_seed = Some(42);
    deal.compute_draw_spread_attribution = true;
    deal
}

#[test]
fn stochastic_revolver_requires_an_explicit_flat_spread_correlation() {
    let market = market_with_curves(CLOSING)
        .insert(widening_hazard_curve())
        .expect("borrower hazard");
    let mut deal = spread_linked_deal(3.0);
    let flat = deal
        .price_stochastic_with_mode(&market, CLOSING, monte_carlo(10), None)
        .expect("market-anchored revolver with a flat spread factor");
    assert!(flat.expected_collateral_draws.amount() > 0.0);

    // Keep the Gaussian copula fixed and vary only the separate spread input.
    // With the same draws, changing the systematic loading must change
    // utilization. This comparison makes no claim about the direction.
    deal.credit_model.correlation_structure =
        Some(CorrelationStructure::flat(0.10).expect("lower spread correlation"));
    let lower = deal
        .price_stochastic_with_mode(&market, CLOSING, monte_carlo(10), None)
        .expect("lower spread loading");
    assert_ne!(
        lower.expected_collateral_draws,
        flat.expected_collateral_draws
    );

    for (correlation, reason) in [
        (
            Some(CorrelationStructure::sectored(0.30, 0.10).expect("sector inputs")),
            "scalar pool pricing requires flat asset correlation",
        ),
        (
            None,
            "stochastic revolver utilization requires explicit flat spread correlation",
        ),
    ] {
        deal.credit_model.correlation_structure = correlation;
        let error = deal
            .price_stochastic_with_mode(&market, CLOSING, monte_carlo(10), None)
            .expect_err("no scalar spread correlation");
        assert!(
            matches!(&error, finstack_quant_core::Error::Validation(message) if message == reason),
            "{error}"
        );
    }
}

/// Linking the utilization target to the simulated spread raises draws on a
/// widening spread path, and the wide-spread paths are the paths where names
/// default: exposure at default grows, so expected loss rises and the senior
/// tranche is worth less than with an unlinked target on the same random
/// numbers.
#[test]
fn spread_sensitivity_raises_draws_and_losses_on_stress_paths() {
    let market = market_with_curves(CLOSING)
        .insert(widening_hazard_curve())
        .expect("insert market curve");

    let unlinked = spread_linked_deal(0.0)
        .price_stochastic_with_mode(&market, CLOSING, monte_carlo(200), None)
        .expect("unlinked pricing");
    let linked = spread_linked_deal(3.0)
        .price_stochastic_with_mode(&market, CLOSING, monte_carlo(200), None)
        .expect("linked pricing");

    assert!(
        linked.expected_collateral_draws.amount() > unlinked.expected_collateral_draws.amount(),
        "draws: linked {} vs unlinked {}",
        linked.expected_collateral_draws.amount(),
        unlinked.expected_collateral_draws.amount()
    );
    // Note losses are realized as principal shortfall at legal final (the CLO
    // par-preserving policy), where the extra spread income on the drawn par
    // partly offsets the extra defaults; the draw option cost isolates the
    // channel this test is about — draws at the contractual margin on the
    // paths where the fair spread has widened cost the deal more (the cost is
    // negative when spreads widen, so "more" means more negative).
    let linked_attr = linked
        .draw_spread_attribution
        .expect("draw spread attribution")
        .amount();
    let unlinked_attr = unlinked
        .draw_spread_attribution
        .expect("draw spread attribution")
        .amount();
    assert!(
        linked_attr < unlinked_attr,
        "draw spread attribution: linked {linked_attr} vs unlinked {unlinked_attr}"
    );
    assert!(
        tranche_npv(&linked, "A") < tranche_npv(&unlinked, "A"),
        "senior npv: linked {} vs unlinked {}",
        tranche_npv(&linked, "A"),
        tranche_npv(&unlinked, "A")
    );
    assert!(unlinked.unfunded_draw_path_fraction < 1.0);
}

/// The same seed reproduces the result bit for bit, whatever the thread count.
#[test]
fn same_seed_is_bit_identical_across_thread_counts() {
    let mut deal = deal_with(DealSpec {
        collateral: InstrumentCollateral {
            bonds: vec![Bond::example_floating().expect("floating bond")],
            revolvers: vec![stochastic_revolver(0.5, 0.25, 2.0, true)],
            ..Default::default()
        },
        reserve: 40_000_000.0,
        reserve_target: None,
        closing: CLOSING,
        maturity: MATURITY,
        senior: 45_900_000.0,
        senior_coupon: 0.05,
        equity: 5_100_000.0,
    });
    deal.instrument_pricing_overrides
        .model_config
        .structured_credit_pool_granularity =
        Some(finstack_quant_models::credit::pool::PoolGranularity::PerName);
    deal.credit_model.correlation_structure =
        Some(CorrelationStructure::flat(0.30).expect("spread correlation"));
    deal.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::gaussian_copula(0.02, 0.3));
    deal.credit_model.factor_mean_reversion = Some(0.0);
    deal.stochastic_seed = Some(42);
    let market = market_with_curves(CLOSING)
        .insert(
            HazardCurve::flat(
                HAZARD_ID,
                CLOSING,
                0.05,
                0.4,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("hazard curve"),
        )
        .expect("insert market curve");

    let price = || {
        deal.price_stochastic_with_mode(&market, CLOSING, monte_carlo(32), None)
            .expect("pricing")
    };
    let parallel = price();
    let again = price();
    let serial = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("single-thread pool")
        .install(price);

    assert_eq!(parallel.tranche_results.len(), 2);
    for other in [&again, &serial] {
        assert_eq!(other.tranche_results.len(), 2);
        assert_eq!(parallel.npv, other.npv);
        assert_eq!(
            parallel.pv_std_error.to_bits(),
            other.pv_std_error.to_bits()
        );
        assert_eq!(parallel.expected_loss, other.expected_loss);
        assert_eq!(
            parallel.expected_collateral_draws,
            other.expected_collateral_draws
        );
        for (a, b) in parallel.tranche_results.iter().zip(&other.tranche_results) {
            assert_eq!(a.tranche_id, b.tranche_id);
            assert_eq!(a.npv, b.npv);
            assert_eq!(a.expected_loss, b.expected_loss);
        }
    }
    assert!(parallel.pv_std_error > 0.0, "the paths must differ");
}

/// Independent CPython reference for a clean par quote at closing.
/// The 5% ACT/360 senior receives USD 3m on July 15, 2025 and USD 8.7m on
/// January 15, 2027. Discount quarterly payments at 3% continuous ACT/360
/// and solve the ACT/365F spread by bisection. The curve is flat at
/// `z = 3% * 365/360`, so a continuous spread `c` is `4 (e^((z+c)/4) - e^(z/4))`
/// quarterly, the CLO default: 0.019959017670 and 0.020909700693 continuous become
/// the values below. For the eight rate paths,
/// use Philox4x32-10 seed 42 (even streams) and Box-Muller normals. The
/// monthly OU discount shocks use closed-form geometric weights and their
/// squared norm for the variance correction (kappa 0.05, sigma 0.01).
#[test]
fn oas_solves_on_instrument_collateral() {
    let deal = zero_volatility_deal(60_000_000.0, 0.50);
    let market = market_with_curves(CLOSING);
    let price_pct = 100.0;

    let deterministic = tranche_oas(
        &deal,
        "A",
        &market,
        CLOSING,
        price_pct,
        &OasConfig {
            num_paths: 1,
            stochastic_rates: false,
            stochastic_credit: false,
            ..OasConfig::default()
        },
    )
    .expect("deterministic oas");
    // Default OAS solver tolerance is 1e-12 in decimal spread units; Act/360
    // curve day count is preserved for the quarterly spread (Rec 17/20).
    assert!((deterministic.oas - 0.019_882_688_780_396_4).abs() < 1e-7);
    assert_eq!(deterministic.price_std_error, None);

    let stochastic = tranche_oas(
        &deal,
        "A",
        &market,
        CLOSING,
        price_pct,
        &OasConfig {
            num_paths: 8,
            stochastic_rates: true,
            stochastic_credit: false,
            hw1f_sigma: 0.01,
            ..OasConfig::default()
        },
    )
    .expect("stochastic-rate oas");
    assert_eq!(stochastic.num_paths, 8);
    assert_eq!(stochastic.physical_paths, 16);
    assert!(stochastic.antithetic);
    assert!((stochastic.oas - 0.019_855_002_485_845_4).abs() < 1e-7);
    // Price error in points per 100 across 8 antithetic estimator groups.
    let se = stochastic
        .price_std_error
        .expect("stochastic run reports standard error");
    assert!((se - 0.012_353_553_703_397_3).abs() < 1e-6);
}

/// Currency is preserved on every reported money field.
#[test]
fn stochastic_result_money_fields_share_the_pool_currency() {
    let deal = zero_volatility_deal(60_000_000.0, 0.50);
    let market = market_with_curves(CLOSING);
    let result = deal
        .price_stochastic_with_mode(&market, CLOSING, monte_carlo(2), None)
        .expect("pricing");
    assert_eq!(result.npv.currency(), Currency::USD);
    assert_eq!(result.expected_collateral_draws.currency(), Currency::USD);
}
