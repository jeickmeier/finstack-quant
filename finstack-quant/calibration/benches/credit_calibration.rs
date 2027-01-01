//! Credit calibration: issuer hazards, bucketed rebuilds, base correlation and
//! credit option volatility.
//!
//! Full plans time every step. Isolated plans time only the last step: the earlier
//! ones are solved during setup and given as prior curves. Both include restoring
//! the market, checking the fit and building the report.

#[path = "support/cds.rs"]
mod cds;
#[path = "support/credit_plans.rs"]
mod credit_plans;
#[path = "support/discount.rs"]
mod discount;
#[path = "support/plan.rs"]
mod plan;
#[path = "support/usd_strip.rs"]
mod usd_strip;

use cds::{RECOVERY, convention};
use credit_plans::{
    FORWARD, SABR_CONTROLS, TENORS, base_correlation_plan, cds_step, credit_vol_10x21,
    credit_vol_plan, isolate_last, ois_step, smile, spreads, strikes, years,
};
use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_calibration::api::schema::CalibrationEnvelope;
use finstack_quant_calibration::quotes::{CdsQuote, CdsUpfrontBasis, MarketQuote, QuoteId};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::types::CurveId;
use finstack_quant_models::volatility::VolatilityConvention;
use finstack_quant_models::volatility::sabr::{
    SabrCalibrationRequest, SabrCalibrator, SabrFitMode,
};
use finstack_quant_valuations_core::market::conventions::ids::CdsDocClause;
use finstack_quant_valuations_core::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest, QuoteBump, RecalibrationProvider,
};
use plan::{calibrate, plan};
use std::hint::black_box;
use std::sync::Arc;
use usd_strip::rate_quotes;

const ISSUER_SPREADS: [f64; 5] = [80.0, 110.0, 130.0, 145.0, 155.0];

// Issuer hazard curves

/// Discount curve, then the issuer hazard curve on five quotes.
fn issuer_plan(cds_quotes: Vec<MarketQuote>) -> CalibrationEnvelope {
    plan(
        "issuer_hazard",
        [
            ("rates", rate_quotes(), ois_step(InterpStyle::LogLinear)),
            ("cds", cds_quotes, cds_step("ISSUER-A-CDS", "Issuer-A")),
        ],
    )
}

fn issuer_market() -> Arc<MarketContext> {
    let envelope = issuer_plan(spreads("Issuer-A", TENORS, ISSUER_SPREADS));
    let market = calibrate(&envelope).result.final_market;
    Arc::new(MarketContext::try_from(market).expect("calibrated market"))
}

fn rebuild_request(
    market: &Arc<MarketContext>,
    doc_clause: Option<CdsDocClause>,
    action: HazardRecalibrationAction,
) -> HazardRecalibrationRequest {
    HazardRecalibrationRequest {
        hazard: market.get_hazard("ISSUER-A-CDS").expect("issuer hazard"),
        source_market: Arc::clone(market),
        target_market: Arc::clone(market),
        discount_curve_id: CurveId::new("USD-OIS"),
        doc_clause,
        cds_valuation_convention: None,
        deal_quote_override: None,
        action,
    }
}

fn bench_hazard_bootstrap(c: &mut Criterion) {
    let envelope = issuer_plan(spreads("Issuer-A", TENORS, ISSUER_SPREADS));
    let isolated = isolate_last(&envelope);
    c.bench_function("calibration_hazard_isolated_5_pillars", |b| {
        b.iter(|| calibrate(black_box(&isolated)))
    });
    c.bench_function("calibration_hazard_full_plan_5_pillars", |b| {
        b.iter(|| calibrate(black_box(&envelope)))
    });

    let request = rebuild_request(
        &issuer_market(),
        Some(CdsDocClause::IsdaNa),
        HazardRecalibrationAction::SpreadBump(QuoteBump::ParallelBp(1.0)),
    );
    c.bench_function("calibration_hazard_rebootstrap_parallel_5_pillars", |b| {
        b.iter(|| {
            CachedRecalibrationProvider::default()
                .rebuild_hazard_curve(black_box(&request))
                .expect("hazard rebootstrap should succeed")
        })
    });
}

fn bench_hazard_variants(c: &mut Criterion) {
    let upfront = [0.005, 0.008, 0.011, 0.014, 0.017];
    let upfront = (0..5)
        .map(|i| {
            MarketQuote::Cds(CdsQuote::CdsUpfront {
                id: QuoteId::new(format!("Issuer-A-{i}")),
                entity: "Issuer-A".into(),
                convention: convention(),
                pillar: years(TENORS[i]),
                coupon_bp: 100.0,
                upfront_fraction: upfront[i],
                upfront_basis: CdsUpfrontBasis::Clean,
                recovery_rate: RECOVERY,
            })
        })
        .collect();
    let distressed = [640.0, 880.0, 1040.0, 1160.0, 1240.0];
    for (variant, quotes) in [
        ("distressed", spreads("Issuer-A", TENORS, distressed)),
        ("upfront", upfront),
        (
            "long_tenor",
            spreads("Issuer-A", [5, 10, 15, 20, 30], ISSUER_SPREADS),
        ),
    ] {
        let isolated = isolate_last(&issuer_plan(quotes));
        c.bench_function(
            &format!("calibration_hazard_{variant}_isolated_5_pillars"),
            |b| b.iter(|| calibrate(black_box(&isolated))),
        );
    }
}

/// One-basis-point bumps of single quotes. Bumps that share a provider replay the
/// unbumped source curve once.
fn bench_hazard_bucket_batches(c: &mut Criterion) {
    let market = issuer_market();
    let requests: [_; 5] = std::array::from_fn(|quote_index| {
        rebuild_request(
            &market,
            None,
            HazardRecalibrationAction::ExactQuoteIndexBump {
                quote_index,
                bump_bp: 1.0,
            },
        )
    });
    let rebuild = |provider: &CachedRecalibrationProvider, index: usize| {
        provider
            .rebuild_hazard_curve(black_box(&requests[index]))
            .expect("bucket")
    };
    let mut group = c.benchmark_group("hazard_bucket_batch");
    group.bench_function("one_bump", |b| {
        b.iter(|| rebuild(&CachedRecalibrationProvider::default(), 0))
    });
    for (label, order) in [
        ("five_ascending", [0, 1, 2, 3, 4]),
        ("five_reverse", [4, 3, 2, 1, 0]),
    ] {
        group.bench_function(label, |b| {
            b.iter(|| {
                let provider = CachedRecalibrationProvider::default();
                order.map(|index| rebuild(&provider, index))
            })
        });
    }
    group.bench_function("five_concurrent", |b| {
        b.iter(|| {
            let provider = CachedRecalibrationProvider::default();
            std::thread::scope(|scope| {
                let provider = &provider;
                let workers =
                    [0, 1, 2, 3, 4].map(|index| scope.spawn(move || rebuild(provider, index)));
                workers.map(|worker| worker.join().expect("worker"))
            })
        })
    });
    group.finish();
}

// Index base correlation

fn bench_base_correlation_bootstrap(c: &mut Criterion) {
    let envelope = base_correlation_plan();
    let isolated = isolate_last(&envelope);
    c.bench_function("calibration_base_correlation_isolated_5_knots", |b| {
        b.iter(|| calibrate(black_box(&isolated)))
    });
    c.bench_function("calibration_base_correlation_full_plan_5_knots", |b| {
        b.iter(|| calibrate(black_box(&envelope)))
    });
}

// Credit option volatility

fn bench_credit_vol(c: &mut Criterion) {
    let small = credit_vol_plan(&[40, 132, 223], &[0.006, 0.008, 0.010, 0.012, 0.014]);
    c.bench_function("credit_vol/3x5", |b| {
        b.iter(|| calibrate(black_box(&small)))
    });
    let large = credit_vol_10x21();
    c.bench_function("credit_vol/10x21", |b| {
        b.iter(|| calibrate(black_box(&large)))
    });

    let strikes = strikes();
    let vols = strikes.map(|strike| {
        smile(0.3, 1.0)
            .implied_vol(FORWARD, strike, 2.0, VolatilityConvention::Lognormal)
            .expect("quoted volatility")
    });
    let pinned = SabrFitMode::Pinned {
        alpha_bracket: [1e-10, 1.0],
        alpha_tolerance: 1e-15,
        max_updates: 150,
        quote_tolerance: 1e-12,
    };
    for (label, mode) in [("free", SabrFitMode::Free), ("pinned", pinned)] {
        let calibrator = SabrCalibrator::new(SABR_CONTROLS).expect("fit controls");
        let request = SabrCalibrationRequest {
            forward: FORWARD,
            strikes: strikes.to_vec(),
            market_vols: vols.to_vec(),
            time_to_expiry: 2.0,
            beta: 1.0,
            convention: VolatilityConvention::Lognormal,
            shift: None,
            mode,
            max_abs_quote_error: 1e-4,
            companion_quotes: vec![],
        };
        c.bench_function(&format!("credit_vol/{label}_21"), |b| {
            b.iter(|| calibrator.calibrate(black_box(&request)).expect("fit"))
        });
    }
}

fn bench_sabr_formula(c: &mut Criterion) {
    let strikes = strikes();
    for (label, alpha, beta) in [
        ("normal", 0.01, 0.0),
        ("cev", 0.05, 0.5),
        ("lognormal", 0.3, 1.0),
    ] {
        let parameters = smile(alpha, beta);
        c.bench_function(&format!("sabr_formula/{label}_21"), |b| {
            b.iter(|| {
                for &strike in &strikes {
                    black_box(
                        parameters
                            .implied_vol(
                                black_box(FORWARD),
                                black_box(strike),
                                black_box(2.0),
                                VolatilityConvention::Lognormal,
                            )
                            .expect("valid vol"),
                    );
                }
            })
        });
    }
}

criterion_group!(
    benches,
    bench_hazard_bootstrap,
    bench_hazard_variants,
    bench_hazard_bucket_batches,
    bench_credit_vol,
    bench_sabr_formula
);
criterion_group! {
    // One fit takes tens of seconds.
    name = correlation;
    config = Criterion::default().sample_size(10);
    targets = bench_base_correlation_bootstrap
}
criterion_main!(benches, correlation);
