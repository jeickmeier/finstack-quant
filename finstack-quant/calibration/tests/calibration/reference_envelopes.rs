//! Reference envelope integration tests.
//!
//! Each test loads one of the JSON examples under
//! `finstack-quant/calibration/examples/market_bootstrap/`, runs it through the
//! calibration engine, and asserts that the resulting `MarketContext` answers
//! a typical analyst-style accessor query. The reference envelopes are the
//! canonical user-facing examples for the "build a MarketContext from quotes"
//! workflow.

use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::schema::CalibrationEnvelope;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::VolQuoteType;
use finstack_quant_models::volatility::{VolBoundary, VolPoint};
use std::path::PathBuf;
use time::macros::date;

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/market_bootstrap")
}

pub(crate) fn load_envelope(file_name: &str) -> CalibrationEnvelope {
    let path = examples_dir().join(file_name);
    let json = std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
    serde_json::from_str(&json).unwrap_or_else(|err| {
        panic!(
            "deserialize {} as CalibrationEnvelope: {err}",
            path.display()
        )
    })
}

pub(crate) fn execute(envelope: &CalibrationEnvelope) -> MarketContext {
    let result = engine::calibrate(envelope).expect("calibration engine succeeded");
    assert!(result.result.report.success, "{:?}", result.result.report);
    for step in &envelope.plan.steps {
        let report = &result.result.step_reports[&step.id];
        assert!(report.success, "{}: {:?}", step.id, report);
    }
    MarketContext::try_from(result.result.final_market)
        .expect("rehydrate MarketContext from final_market state")
}

#[test]
fn sparse_surface_report_matches_published_grid_and_enforces_tolerance() {
    use finstack_quant_calibration::api::market_datum::MarketDatum;
    use finstack_quant_calibration::api::schema::StepParams;
    use finstack_quant_calibration::quotes::VolQuote;
    let mut envelope = load_envelope("08_equity_vol_surface.json");
    envelope.plan.settings.fail_on_bad_fit = false;
    let StepParams::VolSurface(params) = &mut envelope.plan.steps[1].params else {
        unreachable!("equity surface")
    };
    // Omit the ATM strike. A total variance interpolation cannot
    // match the supplied ATM levels within the normal acceptance gate.
    params.target_strikes = vec![145., 155., 195.];
    let result = engine::calibrate(&envelope).expect("diagnostic calibration");
    let report = &result.result.step_reports[&envelope.plan.steps[1].id];
    let market = MarketContext::try_from(result.result.final_market).expect("market");
    let surface = market.get_surface("AAPL-EQUITY-VOL").expect("surface");
    // The table is the idealisation with no fit error. The 155 and 195 rows
    // hold the supplied quotes. The 175 rows hold the root mean square of
    // those two quotes, which is the published grid's total-variance
    // interpolation at the midpoint strike, and that value less the 175 quote.
    // Production does not interpolate through the quotes: it fits each
    // expiry's SABR slice to all of its quotes by least squares and rejects
    // a slice that misses a quote by more than the default 0.001 volatility
    // validation tolerance. The published grid may therefore differ from
    // these rows by up to that tolerance, and the 0.001 bands below bound it
    // to the fit budget. The rows are not an independent calibration
    // reference. The exact checks are the residual identities below.
    assert_eq!(report.residuals.len(), 9);
    let mut worst = 0.0_f64;
    for (id, t, k, expected, delta) in [
        (
            "AAPL-VOL-20260808-155.0",
            0.25205479452054796,
            155.0,
            0.28,
            0.0,
        ),
        (
            "AAPL-VOL-20260808-175.0",
            0.25205479452054796,
            175.0,
            0.25179356624028343,
            0.0017935662402834285,
        ),
        (
            "AAPL-VOL-20260808-195.0",
            0.25205479452054796,
            195.0,
            0.22,
            0.0,
        ),
        (
            "AAPL-VOL-20261108-155.0",
            0.5041095890410959,
            155.0,
            0.27,
            0.0,
        ),
        (
            "AAPL-VOL-20261108-175.0",
            0.5041095890410959,
            175.0,
            0.24186773244895649,
            0.001867732448956494,
        ),
        (
            "AAPL-VOL-20261108-195.0",
            0.5041095890410959,
            195.0,
            0.21,
            0.0,
        ),
        ("AAPL-VOL-20270508-155.0", 1.0, 155.0, 0.26, 0.0),
        (
            "AAPL-VOL-20270508-175.0",
            1.0,
            175.0,
            0.23194827009486405,
            0.0019482700948640352,
        ),
        ("AAPL-VOL-20270508-195.0", 1.0, 195.0, 0.2, 0.0),
    ] {
        let actual =
            finstack_quant_models::volatility::get_surface_vol(&surface, t, k).expect("vol");
        assert!((actual - expected).abs() <= 0.001);
        assert!((report.residuals[id] - delta).abs() <= 0.001);
        // The report and the published surface must agree with each other
        // to binary64: each reported residual is the published volatility
        // less the supplied quote.
        let quote = envelope
            .market_data
            .iter()
            .find_map(|datum| match datum {
                MarketDatum::VolQuote(VolQuote::OptionVol {
                    id: quote_id, vol, ..
                }) if quote_id.as_str() == id => Some(*vol),
                _ => None,
            })
            .expect("quoted volatility");
        assert!(
            (report.residuals[id] - (actual - quote)).abs() < 1e-12,
            "{id}: residual={}, surface={actual}, quote={quote}",
            report.residuals[id]
        );
        worst = worst.max(report.residuals[id].abs());
    }
    assert!((report.max_residual - 0.0019482700948640352).abs() <= 0.001);
    // The headline residual is the largest reported one.
    assert!(
        (report.max_residual - worst).abs() < 1e-12,
        "max={}, worst={worst}",
        report.max_residual
    );
    assert!(report.max_residual > 0.001);
    assert!(!report.success);
    envelope.plan.settings.fail_on_bad_fit = true;
    assert!(engine::calibrate(&envelope).is_err());
}

#[test]
fn parametric_calibration_rejects_disconnected_discount_curve() {
    let mut envelope =
        serde_json::to_value(load_envelope("01_usd_discount.json")).expect("envelope");
    let discount = envelope["plan"]["steps"][0].clone();
    let step = serde_json::json!({
        "id": "NS", "quote_set": discount["quote_set"], "kind": "parametric",
        "curve_id": "NS", "currency": "USD", "base_date": discount["base_date"], "model": "ns",
        "initial_params": {
            "variant": "ns", "beta0": 0.03, "beta1": -0.02, "beta2": 0.01, "tau": 1.5
        },
        "tau_bounds": {
            "variant": "ns", "tau": { "lower": 0.01, "upper": 30.0 }
        },
        "discount_curve_id": discount["curve_id"]
    });
    envelope["plan"]["steps"]
        .as_array_mut()
        .expect("steps")
        .push(step);
    let error = serde_json::from_value::<CalibrationEnvelope>(envelope)
        .expect_err("separate discount option must not be accepted");
    assert!(error.to_string().contains("discount_curve_id"));
}

#[test]
fn distressed_hazard_quotes_do_not_expand_explicit_bounds() {
    use finstack_quant_calibration::api::market_datum::MarketDatum;
    use finstack_quant_calibration::quotes::CdsQuote;
    let mut envelope = load_envelope("03_single_name_hazard.json");
    for datum in &mut envelope.market_data {
        if let MarketDatum::CdsQuote(CdsQuote::CdsParSpread { spread_bp, .. }) = datum {
            *spread_bp = 2000.0;
        }
    }
    envelope.plan.settings.hazard_curve.hazard_hard_max = 0.1;
    envelope.plan.settings.fail_on_bad_fit = true;
    assert!(
        engine::calibrate(&envelope).is_err(),
        "20% spread cannot fit a hazard bounded at 10% with 40% recovery"
    );
    envelope.plan.settings.hazard_curve.hazard_hard_max = 1.0;
    let result = engine::calibrate(&envelope).expect("explicitly adequate bounds");
    let report = &result.result.step_reports[&envelope.plan.steps[1].id];
    assert_eq!(
        report.success_tolerance,
        Some(envelope.plan.settings.hazard_curve.validation_tolerance)
    );
}

#[test]
fn example_01_usd_discount_builds_queryable_curve() {
    let envelope = load_envelope("01_usd_discount.json");
    let market = execute(&envelope);

    let curve = market
        .get_discount("USD-OIS")
        .expect("USD-OIS discount curve present in calibrated market");

    // Discount factor at the curve base date is 1.0 by construction; a
    // forward date should produce a strictly positive DF less than 1 as a
    // sanity check that the bootstrap actually populated knot points.
    let df_today = curve.df(0.0).expect("valid");
    assert!(
        (df_today - 1.0).abs() < 1e-9,
        "df at t=0 should be 1.0, got {df_today}"
    );

    // May 12 spot, First 31-day ACT/360 deposit at 5.25%.
    assert!(
        (curve.df_on_date(date!(2026 - 06 - 12)).expect("1M") - 0.9949202818482888).abs() < 1e-8
    );
    // Log-linear table between the 3M deposit and OIS annual coupon,
    // ACT/365F 1Y point on May 8 2027, discounting from May 8 2026.
    assert!((curve.df(1.).expect("1Y") - 0.9507990163037011).abs() < 1e-8);
}

#[test]
fn example_03_single_name_hazard_composes_on_initial_market() {
    let envelope = load_envelope("03_single_name_hazard.json");
    let market = execute(&envelope);

    // Discount curve must survive from source_market unchanged.
    market
        .get_discount("USD-OIS")
        .expect("discount curve carried through from source_market");

    // Hazard curve must be produced by the calibration step.
    let hazard = market
        .get_hazard("ISSUER-A-CDS")
        .expect("hazard curve present after single-name CDS calibration");

    // Survival probability must be in (0, 1) for any positive horizon.
    let survival_one_year = hazard.sp(1.0).expect("valid");
    // 80 bp IMM Jun 2027 CDS on log-linear USD discount factors.
    // Daily four-node Gauss-Legendre integration of ACT/360 protection
    // and coupon accrual, 40% recovery. Allow 1e-7 for the nested roots.
    assert!((survival_one_year - 0.9868428074309142).abs() < 1e-7);
    assert!(
        survival_one_year > 0.0 && survival_one_year < 1.0,
        "sp(1y) should be in (0, 1), got {survival_one_year}"
    );
}

#[test]
fn example_09_fx_matrix_supports_cross_rate_lookup() {
    use finstack_quant_core::money::fx::FxQuery;

    let envelope = load_envelope("09_fx_matrix.json");
    let market = execute(&envelope);

    let fx = market
        .fx()
        .expect("FX matrix must be present in the snapshot-only market");

    let as_of = date!(2026 - 05 - 08);

    // --- Direct quote: EUR/USD ---
    let eur_usd = fx
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            as_of,
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        ))
        .expect("EUR/USD direct quote must be retrievable");
    assert!(
        !eur_usd.triangulated,
        "EUR/USD is a direct quote and should not be marked as triangulated"
    );
    assert_eq!(eur_usd.rate, 1.085);
    let eur_jpy = fx
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::JPY,
            as_of,
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        ))
        .expect("EUR/JPY cross rate must be computable via USD triangulation");
    assert!(
        eur_jpy.triangulated,
        "EUR/JPY should be marked as triangulated (no direct quote supplied)"
    );
    assert!(
        eur_jpy.rate > 0.0,
        "EUR/JPY triangulated rate must be positive, got {}",
        eur_jpy.rate
    );

    // Sanity: EUR/JPY ≈ EUR/USD × USD/JPY = 1.085 × 152.40 ≈ 165.35
    let usd_jpy = fx
        .rate(FxQuery::new(
            Currency::USD,
            Currency::JPY,
            as_of,
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        ))
        .expect("USD/JPY");
    assert!(!usd_jpy.triangulated);
    assert_eq!(usd_jpy.rate, 152.4);
    assert!((eur_jpy.rate - 165.354).abs() < 1e-12);
}

#[test]
fn example_02_usd_3m_forward_builds_queryable_curve() {
    let envelope = load_envelope("02_usd_3m_forward_curve.json");
    let market = execute(&envelope);

    // Discount curve passes through unchanged from source_market.
    market
        .get_discount("USD-OIS")
        .expect("discount curve carried through from source_market");

    // Forward curve must be produced by the calibration step.
    let forward = market
        .get_forward("USD-SOFR-3M")
        .expect("forward curve present after forward step");

    // Forward rate at t=1y should be a sane positive rate.
    // Quoted FRA for 92 ACT/360 days.
    assert!(
        (forward
            .rate_between_dates(
                date!(2026 - 05 - 12),
                date!(2026 - 08 - 12),
                0.25555555555555554
            )
            .expect("3M")
            - 0.0495)
            .abs()
            < 1e-8
    );
    let rate_one_year = forward.instantaneous_forward(1.0).expect("forward rate");
    assert!(
        rate_one_year > 0.0 && rate_one_year < 0.20,
        "forward rate at t=1y should be in (0, 0.20), got {rate_one_year}"
    );
}

#[test]
fn example_04_cdx_ig_hazard_builds_queryable_curve() {
    let envelope = load_envelope("04_cdx_ig_hazard.json");
    let market = execute(&envelope);

    market
        .get_discount("USD-OIS")
        .expect("discount carried through from source_market");

    let hazard = market
        .get_hazard("CDX-NA-IG-46")
        .expect("CDX hazard curve present after calibration");

    let survival_5y = hazard.sp(5.0).expect("valid");
    // 50, 75, 100 bp IMM Jun 2027/29/31 CDS on linear USD factors.
    // Daily four-node Gauss-Legendre integration of ACT/360 protection
    // and coupon accrual, 40% recovery. Allow 1e-7 for the nested roots.
    assert!((survival_5y - 0.9193483251751674).abs() < 1e-7);
    assert!(
        survival_5y > 0.0 && survival_5y < 1.0,
        "5y survival should be in (0, 1), got {survival_5y}"
    );
}

#[test]
fn example_05_cdx_base_correlation_builds_queryable_curve() {
    let envelope = load_envelope("05_cdx_base_correlation.json");
    let market = execute(&envelope);

    market
        .get_discount("USD-OIS")
        .expect("discount carried through from source_market");
    market
        .get_hazard("CDX-NA-IG-46")
        .expect("CDX index hazard carried through from source_market");

    let bc = market
        .get_base_correlation("CDX-NA-IG-46_CORR")
        .expect("base correlation curve present after calibration");

    // Independent USD deposit/OIS and ACT/360 par CDS bootstrap.
    // 125-name Gaussian conditional binomial, 40% recovery, NYSE coupons,
    // zero-lag civil protection and opening daily premium through maturity,
    // 224-point Legendre integration over [-10, 10]. Solve the upfront
    // equations in detachment order. The synthetic 05 envelope retains
    // the quoted cash amounts from the original 0.20 to 0.24 skew.
    // Allow 1e-6 in correlation for nested root errors.
    assert_eq!(bc.detachment_points(), &[3., 7., 10., 15., 30.]);
    for (strike, expected) in [
        (3., 0.2005122167650906),
        (7., 0.2108272017138305),
        (10., 0.21917530648763883),
        (15., 0.23074321433875955),
        (30., 0.2360726024924586),
    ] {
        let actual = bc.get_correlation(strike).expect("detachment");
        assert!(
            (actual - expected).abs() < 1e-6,
            "{strike}: {actual} vs {expected}"
        );
    }
}

#[test]
fn example_06_cdx_index_vol_builds_queryable_surface() {
    let envelope = load_envelope("06_cdx_index_vol.json");
    let market = execute(&envelope);

    market
        .get_discount("USD-OIS")
        .expect("discount carried through from source_market");
    market
        .get_hazard("CDX-NA-IG-46")
        .expect("CDX index hazard carried through from source_market");

    let surface = market
        .get_surface("CDX-NA-IG-46-CDSO-VOL")
        .expect("CDX index vol surface present after calibration");

    // Snapshot quotes, ACT/365F from May 8. Standard 0.001 vol fit limit.
    for (expiry, strike, expected) in [
        (0.1095890410958904, 0.004, 0.3603),
        (0.1095890410958904, 0.01, 0.3603),
        (0.1095890410958904, 0.0125, 0.3603),
        (0.36164383561643837, 0.004, 0.37),
        (0.36164383561643837, 0.01, 0.37),
        (0.36164383561643837, 0.0125, 0.37),
        (0.6109589041095891, 0.004, 0.38),
        (0.6109589041095891, 0.01, 0.38),
        (0.6109589041095891, 0.0125, 0.38),
    ] {
        let vol = finstack_quant_models::volatility::get_surface_vol(&surface, expiry, strike)
            .expect("volatility");
        assert!((vol - expected).abs() <= 0.001, "{expiry} {strike}: {vol}");
    }
}

#[test]
fn example_07_swaption_vol_surface_builds_queryable_surface() {
    let envelope = load_envelope("07_swaption_vol_surface.json");
    let market = execute(&envelope);

    market
        .get_discount("USD-OIS")
        .expect("discount carried through from source_market");
    market
        .get_forward("USD-SOFR-3M")
        .expect("forward carried through from source_market");

    // swaption_vol calibration produces a VolCube (SABR params on expiry x tenor
    // grid). Resolve through the valuations-owned volatility source resolver.
    let surface = finstack_quant_valuations_core::market::resolve_vol_source(
        &market,
        "USD-SWAPTION-NORMAL-VOL",
    )
    .expect("swaption vol cube present after calibration");

    let vol = surface
        .quote(
            VolPoint::Cube {
                expiry: 1.0,
                tenor: 5.0,
                strike: 0.05,
                output: VolQuoteType::Normal,
            },
            VolBoundary::Strict,
        )
        .expect("vol query at 1y × 5y × ATM should succeed")
        .sigma;
    assert!(
        surface
            .quote(
                VolPoint::Tenor {
                    expiry: 1.0,
                    tenor: 5.0
                },
                VolBoundary::Strict
            )
            .is_err()
    );
    let black = surface
        .quote(
            VolPoint::Cube {
                expiry: 1.0,
                tenor: 5.0,
                strike: 0.05,
                output: VolQuoteType::BlackLognormal,
            },
            VolBoundary::Strict,
        )
        .expect("explicit relative quote")
        .sigma;
    assert!(black > vol);
    // Envelope 07, 1y x 5y payer at 5%, quoted normal volatility 60bp.
    assert!((vol - 0.006).abs() <= 0.0005);
    assert!(
        vol > 0.0 && vol < 0.05,
        "normal volatility must be below 500 bp, got {vol}"
    );
}

#[test]
fn example_08_equity_vol_surface_builds_queryable_surface() {
    let envelope = load_envelope("08_equity_vol_surface.json");
    let market = execute(&envelope);

    market
        .get_discount("USD-OIS")
        .expect("discount carried through from source_market");

    // Equity spot price must be present in source_market.prices.
    let scalar = market
        .get_price("AAPL")
        .expect("AAPL spot price present in source_market.prices");
    let spot = scalar.get_price().expect("AAPL money quote");
    assert_eq!(spot.currency(), Currency::USD);
    assert_eq!(spot.amount(), 175.);
    // Equity vol surface produced by the calibration step. The vol_surface
    // step stores its output as a VolSurface (not a VolCube), so use
    // get_surface — which returns Arc<VolSurface>, already implementing
    // concrete VolSource rather than a trait-object provider.
    let surface = market
        .get_surface("AAPL-EQUITY-VOL")
        .expect("AAPL equity vol surface present after calibration");

    // Snapshot quotes, ACT/365F from May 8. Standard 0.001 vol fit limit.
    for (expiry, strike, expected) in [
        (0.25205479452054796, 155.0, 0.28),
        (0.25205479452054796, 175.0, 0.25),
        (0.25205479452054796, 195.0, 0.22),
        (0.5041095890410959, 155.0, 0.27),
        (0.5041095890410959, 175.0, 0.24),
        (0.5041095890410959, 195.0, 0.21),
        (1.0, 155.0, 0.26),
        (1.0, 175.0, 0.23),
        (1.0, 195.0, 0.2),
    ] {
        let vol = finstack_quant_models::volatility::get_surface_vol(&surface, expiry, strike)
            .expect("volatility");
        assert!((vol - expected).abs() <= 0.001, "{expiry} {strike}: {vol}");
    }
}

#[test]
fn example_08_equity_vol_surface_reports_fitted_sabr_slices() {
    use finstack_quant_calibration::{FittedSliceParameters, ResidualUnits, SolverMethod};

    let envelope = load_envelope("08_equity_vol_surface.json");
    let result = engine::calibrate(&envelope).expect("calibration engine succeeded");
    let report = &result.result.step_reports[&envelope.plan.steps[1].id];

    assert!(report.success);
    assert_eq!(
        report.solver_method,
        Some(SolverMethod::PerSliceLeastSquares)
    );
    assert_eq!(report.residual_units, Some(ResidualUnits::QuotedVolatility));

    // One slice per quoted expiry, in increasing expiry order, accounting for
    // every solver iteration the step reports.
    let slices = &report.fitted_slices;
    assert_eq!(
        slices.len().to_string(),
        report.metadata["calibrated_expiry_count"]
    );
    assert_eq!(slices.len(), 3);
    assert!(
        slices
            .windows(2)
            .all(|pair| pair[0].expiry < pair[1].expiry)
    );
    assert_eq!(
        slices.iter().map(|slice| slice.iterations).sum::<usize>(),
        report.iterations
    );
    for slice in slices {
        let FittedSliceParameters::Sabr(params) = &slice.parameters else {
            panic!("equity vol surface slices are SABR fits");
        };
        assert!(params.alpha() > 0.0 && params.nu() >= 0.0 && params.rho().abs() < 1.0);
        let error = slice.max_abs_quote_error;
        assert!(error.is_finite() && error >= 0.0);
    }

    // The slices survive the report's wire form.
    let json = serde_json::to_string(report).expect("serialize report");
    let restored: finstack_quant_calibration::CalibrationReport =
        serde_json::from_str(&json).expect("deserialize report");
    assert_eq!(restored.fitted_slices.len(), slices.len());
}

#[test]
fn example_10_bond_prices_supports_lookup() {
    let envelope = load_envelope("10_bond_prices.json");
    let market = execute(&envelope);

    for (id, expected) in [
        ("US-TREASURY-10Y-2026-05-08", 99.875),
        ("IBM-7YR-2033", 101.25),
        ("MSFT-5YR-2031", 103.50),
    ] {
        let price = market
            .get_price(id)
            .expect("bond quote")
            .get_price()
            .expect("clean price in USD");
        assert_eq!(price.currency(), Currency::USD);
        assert_eq!(price.amount(), expected);
    }
}

#[test]
fn example_11_equity_spots_and_dividends_support_lookup() {
    let envelope = load_envelope("11_equity_spots_dividends.json");
    let market = execute(&envelope);

    for (id, expected) in [("AAPL", 175.), ("MSFT", 410.)] {
        let price = market
            .get_price(id)
            .expect("equity quote")
            .get_price()
            .expect("spot money");
        assert_eq!(price.currency(), Currency::USD);
        assert_eq!(price.amount(), expected);
    }
    // Dividend schedule for AAPL must be retrievable by schedule ID.
    let aapl_divs = market
        .dividends_iter()
        .find(|(id, _)| id.as_str() == "AAPL-DIVS")
        .map(|(_, schedule)| schedule)
        .expect("AAPL dividend schedule present in source_market.dividends");
    let events = aapl_divs.get_events();
    assert_eq!(events.len(), 4);
    for (event, day) in events.iter().zip([
        date!(2026 - 08 - 15),
        date!(2026 - 11 - 15),
        date!(2027 - 02 - 15),
        date!(2027 - 05 - 15),
    ]) {
        assert_eq!(event.get_pay_date(), day);
        assert_eq!(event.get_ex_date(), day);
        assert_eq!(event.get_amount().currency(), Currency::USD);
        assert_eq!(event.get_amount().amount(), 0.25);
    }
}

#[test]
fn example_12_full_credit_desk_market_chains_steps() {
    let envelope = load_envelope("12_full_credit_desk_market.json");
    let market = execute(&envelope);

    // All three calibrated curves should be present.
    market
        .get_discount("USD-OIS")
        .expect("discount curve produced by step");
    let hazard = market
        .get_hazard("CDX-NA-IG-46")
        .expect("hazard curve produced by step");
    market
        .get_base_correlation("CDX-NA-IG-46_CORR")
        .expect("base correlation curve produced by step");

    // FX matrix from source_market must survive.
    let fx = market.fx().expect("fx matrix from source_market");
    let _ = fx;

    // Same par panel and ACT/360 worksheet as the 04 CDX example.
    let sp_5y = hazard.sp(5.0).expect("valid");
    assert!(
        (sp_5y - 0.9193483251751674).abs() < 1e-7,
        "5y SP should reflect a 100 bp par spread at 40% recovery, got {sp_5y}"
    );
}

#[test]
fn example_03_curves_report_the_quote_coordinates_they_executed() {
    use finstack_quant_calibration::recalibration::{
        CalibrationQuoteCoordinate, quote_coordinates,
    };
    use finstack_quant_core::dates::Date;
    use time::Month;

    let market = execute(&load_envelope("03_single_name_hazard.json"));
    let coordinate = |id: &str, year, month, day| CalibrationQuoteCoordinate {
        quote_id: id.to_string(),
        pillar_date: Date::from_calendar_date(year, month, day).expect("valid date"),
    };
    // Trade Friday 8 May 2026, spot two business days later on Tuesday 12 May.
    // Deposits mature 1M and 3M after spot (12 June, 12 August, both business
    // days). SOFR OIS swaps pay two business days after their end date, and the
    // pillar is that final payment: ends 12 May 2027 (Wed), 12 May 2028 (Fri),
    // 12 May 2031 (Mon) and 12 May 2036 (Mon) pay on 14 May, 16 May (Tue),
    // 14 May and 14 May.
    assert_eq!(
        quote_coordinates(&market, "USD-OIS").expect("calibrated discount curve"),
        vec![
            coordinate("USD-SOFR-DEP-1M", 2026, Month::June, 12),
            coordinate("USD-SOFR-DEP-3M", 2026, Month::August, 12),
            coordinate("USD-OIS-SWAP-1Y", 2027, Month::May, 14),
            coordinate("USD-OIS-SWAP-2Y", 2028, Month::May, 16),
            coordinate("USD-OIS-SWAP-5Y", 2031, Month::May, 14),
            coordinate("USD-OIS-SWAP-10Y", 2036, Month::May, 14),
        ]
    );
    // Standard CDS traded between 20 March and 19 September mature on the
    // 20 June roll date of the tenor's year (ISDA semi-annual roll, unadjusted).
    assert_eq!(
        quote_coordinates(&market, "ISSUER-A-CDS").expect("calibrated hazard curve"),
        vec![
            coordinate("ISSUER-A-CDS-1Y", 2027, Month::June, 20),
            coordinate("ISSUER-A-CDS-3Y", 2029, Month::June, 20),
            coordinate("ISSUER-A-CDS-5Y", 2031, Month::June, 20),
            coordinate("ISSUER-A-CDS-7Y", 2033, Month::June, 20),
            coordinate("ISSUER-A-CDS-10Y", 2036, Month::June, 20),
        ]
    );
    assert!(quote_coordinates(&market, "NO-SUCH-CURVE").is_err());
}
