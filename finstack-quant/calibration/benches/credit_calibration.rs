//! Credit calibration: issuer hazards, bucketed rebuilds, base correlation and
//! credit option volatility.
//!
//! Full plans time every step. Isolated plans time only the last step: the earlier
//! ones are solved during setup and given as prior curves. Both include restoring
//! the market, checking the fit and building the report.

#[path = "support/cds.rs"]
mod cds;
#[path = "support/discount.rs"]
mod discount;
#[path = "support/plan.rs"]
mod plan;
#[path = "support/usd_strip.rs"]
mod usd_strip;

use cds::{RECOVERY, convention, hazard_step, par_spreads};
use criterion::{Criterion, criterion_group, criterion_main};
use discount::discount_step;
use finstack_quant_calibration::CalibrationMethod;
use finstack_quant_calibration::api::{
    market_datum::{MarketDatum, PriceDatum},
    prior_market::PriorMarketObject,
    schema::{
        BaseCorrelationParams, CalibrationEnvelope, FittedExpiryExtrapolation, StepParams,
        VolSurfaceParams,
    },
};
use finstack_quant_calibration::quotes::{
    CdsQuote, CdsTrancheQuote, CdsUpfrontBasis, MarketQuote, Pillar, QuoteId, VolQuote,
};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor, TenorUnit};
use finstack_quant_core::market_data::context::{
    CreditCompositionState, CreditIndexState, CurveState, MarketContext,
};
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::VolQuoteType;
use finstack_quant_core::market_data::term_structures::{BaseCorrelationCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::types::CurveId;
use finstack_quant_models::correlation::CopulaSpec;
use finstack_quant_models::volatility::sabr::{SabrCalibrator, SabrParameters};
use finstack_quant_valuations_core::market::conventions::ids::CdsDocClause;
use finstack_quant_valuations_core::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest, QuoteBump, RecalibrationProvider,
};
use finstack_quant_valuations_credit::CdsDateRegime;
use plan::{calibrate, plan};
use std::hint::black_box;
use std::sync::Arc;
use time::macros::date;
use usd_strip::{AS_OF, rate_quotes};

const TENORS: [u32; 5] = [1, 3, 5, 7, 10];
const ISSUER_SPREADS: [f64; 5] = [80.0, 110.0, 130.0, 145.0, 155.0];
const INDEX_SPREADS: [f64; 5] = [50.0, 75.0, 100.0, 110.0, 120.0];

fn years(n: u32) -> Pillar {
    Pillar::Tenor(Tenor::new(n, TenorUnit::Years).expect("CDS tenor"))
}

fn spreads(entity: &str, tenors: [u32; 5], spreads: [f64; 5]) -> Vec<MarketQuote> {
    let quotes: [_; 5] = std::array::from_fn(|i| (years(tenors[i]), spreads[i]));
    par_spreads(entity, quotes)
}

fn ois_step(interpolation: InterpStyle) -> StepParams {
    discount_step(
        "USD-OIS",
        "USD-SOFR-OIS",
        AS_OF,
        CalibrationMethod::Bootstrap,
        interpolation,
    )
}

fn cds_step(curve_id: &str, entity: &str) -> StepParams {
    hazard_step(
        curve_id,
        entity,
        AS_OF,
        "USD-OIS",
        CalibrationMethod::Bootstrap,
    )
}

/// Keep the last step only, with the solved earlier curves as its prior market.
fn isolate_last(envelope: &CalibrationEnvelope) -> CalibrationEnvelope {
    let mut earlier = envelope.clone();
    let last = earlier.plan.steps.pop().expect("last step");
    let solved = calibrate(&earlier).result.final_market;
    let mut isolated = envelope.clone();
    isolated
        .plan
        .quote_sets
        .retain(|name, _| *name == last.quote_set);
    let ids = &isolated.plan.quote_sets[&last.quote_set];
    isolated
        .market_data
        .retain(|datum| !datum.is_quote() || ids.iter().any(|id| id.as_str() == datum.id()));
    isolated.plan.steps = vec![last];
    isolated.prior_market = solved
        .curves
        .into_iter()
        .map(|curve| match curve {
            CurveState::Discount(c) => PriorMarketObject::DiscountCurve(c),
            CurveState::Hazard(c) => PriorMarketObject::HazardCurve(c),
            CurveState::BaseCorrelation(c) => PriorMarketObject::BaseCorrelationCurve(c),
            _ => unreachable!("credit plans solve discount, hazard and correlation curves"),
        })
        .collect();
    isolated
}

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

/// Upfronts that a pool of 125 names gives on this market for correlations close to
/// 0.20, 0.21, 0.22, 0.23 and 0.24.
fn tranche_quotes() -> Vec<MarketQuote> {
    [
        (0.0, 0.03, 0.6683840994),
        (0.03, 0.07, 0.2868463538),
        (0.07, 0.10, 0.1068773173),
        (0.10, 0.15, 0.0241734717),
        (0.15, 0.30, -0.0322877182),
    ]
    .map(|(attachment, detachment, upfront_fraction)| {
        MarketQuote::CdsTranche(CdsTrancheQuote {
            id: QuoteId::new(format!("CDX-IG-46-{attachment}-{detachment}")),
            index: "CDX-NA-IG-46".into(),
            series: 46,
            index_version: 1,
            attachment,
            detachment,
            maturity: date!(2031 - 06 - 20),
            upfront_fraction,
            fit_tolerance: 0.001,
            upfront_basis: CdsUpfrontBasis::ActualCash,
            settlement_date: date!(2026 - 05 - 13),
            credit_events: vec![],
            coupon_bp: 100.0,
            convention: convention(),
        })
    })
    .to_vec()
}

/// Discount curve, index hazard curve, then the correlation of five tranches.
fn base_correlation_plan() -> CalibrationEnvelope {
    let correlation = StepParams::BaseCorrelation(BaseCorrelationParams {
        copula: CopulaSpec::gaussian(),
        index_id: "CDX-NA-IG-46".into(),
        series: 46,
        curve_id: "CDX-NA-IG-46_CORR".into(),
        index_version: 1,
        maturity: date!(2031 - 06 - 20),
        base_date: AS_OF,
        discount_curve_id: "USD-OIS".into(),
        currency: Currency::USD,
        notional: 1.0,
        date_regime: CdsDateRegime::Standard,
    });
    let mut envelope = plan(
        "index_base_correlation",
        [
            ("rates", rate_quotes(), ois_step(InterpStyle::Linear)),
            (
                "index",
                spreads("CDX.NA.IG.46", TENORS, INDEX_SPREADS),
                cds_step("CDX-NA-IG-46", "CDX.NA.IG.46"),
            ),
            ("tranches", tranche_quotes(), correlation),
        ],
    );
    // The index must refer to curves that exist before the first step runs.
    envelope
        .market_data
        .push(MarketDatum::CreditIndex(CreditIndexState {
            id: "CDX-NA-IG-46".into(),
            composition: CreditCompositionState::Homogeneous {
                num_constituents: 125,
                recovery_rate: RECOVERY,
            },
            index_credit_curve_id: "CDX-NA-IG-46".into(),
            base_correlation_curve_id: "CDX-NA-IG-46_CORR".into(),
            correlation_bindings: vec![],
        }));
    let hazard = HazardCurve::builder("CDX-NA-IG-46")
        .base_date(AS_OF)
        .knots([(5.0, 0.0012), (10.0, 0.0015)])
        .recovery_rate(RECOVERY)
        .day_count(DayCount::Act365F)
        .build()
        .expect("starting hazard");
    let correlation = BaseCorrelationCurve::builder("CDX-NA-IG-46_CORR")
        .knots([
            (3.0, 0.20),
            (7.0, 0.21),
            (10.0, 0.22),
            (15.0, 0.23),
            (30.0, 0.24),
        ])
        .build()
        .expect("starting correlation");
    envelope.prior_market = vec![
        PriorMarketObject::HazardCurve(hazard),
        PriorMarketObject::BaseCorrelationCurve(correlation),
    ];
    envelope
}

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

const FORWARD: f64 = 0.01;

/// Strikes from 50 to 150 basis points, five apart.
fn strikes() -> [f64; 21] {
    std::array::from_fn(|i| (50 + 5 * i) as f64 / 10_000.0)
}

fn smile(alpha: f64, beta: f64) -> SabrParameters {
    SabrParameters::new(alpha, beta, 0.5, -0.25).expect("SABR parameters")
}

/// One lognormal smile per expiry, with a level that rises by half a point each
/// time. Only the surface step is left in the plan.
fn credit_vol_plan(days: &[i64], strikes: &[f64]) -> CalibrationEnvelope {
    let rates = plan(
        "rates",
        [("rates", rate_quotes(), ois_step(InterpStyle::Linear))],
    );
    let market = MarketContext::try_from(calibrate(&rates).result.final_market).expect("rates");
    let discount = market.get_discount("USD-OIS").expect("discount curve");
    let mut quotes = vec![];
    for (i, &days) in days.iter().enumerate() {
        let expiry: Date = AS_OF + time::Duration::days(days);
        let forward = FORWARD / discount.df_on_date(expiry).expect("expiry discount");
        let smile = smile((280 + 5 * i) as f64 / 1000.0, 1.0);
        for (j, &strike) in strikes.iter().enumerate() {
            let vol = smile
                .implied_vol(
                    forward,
                    strike,
                    days as f64 / 365.0,
                    VolQuoteType::BlackLognormal,
                )
                .expect("quoted volatility");
            quotes.push(MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new(format!("CREDIT-VOL-{i}-{j}")),
                underlying: "CDX-NA-IG-46".into(),
                expiry,
                strike,
                vol,
            }));
        }
    }
    let surface = StepParams::VolSurface(VolSurfaceParams {
        vol_surface_id: "CDX-NA-IG-46-CDSO-VOL".into(),
        base_date: AS_OF,
        underlying_ticker: "CDX-NA-IG-46".into(),
        discount_curve_id: Some("USD-OIS".into()),
        beta: 1.0,
        target_expiries: days.iter().map(|&days| days as f64 / 365.0).collect(),
        target_strikes: strikes.to_vec(),
        spot_override: None,
        dividend_yield_override: None,
        expiry_extrapolation: FittedExpiryExtrapolation::FlatTotalVariance,
    });
    let mut isolated = isolate_last(&plan(
        "credit_vol",
        [
            ("rates", rate_quotes(), ois_step(InterpStyle::Linear)),
            (
                "index",
                spreads("CDX.NA.IG.46", TENORS, INDEX_SPREADS),
                cds_step("CDX-NA-IG-46", "CDX.NA.IG.46"),
            ),
            ("vols", quotes, surface),
        ],
    ));
    for (id, value) in [("CDX-NA-IG-46", FORWARD), ("CDX-NA-IG-46-DIVYIELD", 0.0)] {
        isolated.market_data.push(MarketDatum::Price(PriceDatum {
            id: id.into(),
            scalar: MarketScalar::unitless(value).expect("quoted scalar"),
        }));
    }
    isolated
}

fn bench_credit_vol(c: &mut Criterion) {
    let small = credit_vol_plan(&[40, 132, 223], &[0.006, 0.008, 0.010, 0.012, 0.014]);
    c.bench_function("credit_vol/3x5", |b| {
        b.iter(|| calibrate(black_box(&small)))
    });
    let days: [i64; 10] = std::array::from_fn(|i| 180 * (i as i64 + 1));
    let large = credit_vol_plan(&days, &strikes());
    c.bench_function("credit_vol/10x21", |b| {
        b.iter(|| calibrate(black_box(&large)))
    });

    let strikes = strikes();
    let vols = strikes.map(|strike| {
        smile(0.3, 1.0)
            .implied_vol(FORWARD, strike, 2.0, VolQuoteType::BlackLognormal)
            .expect("quoted volatility")
    });
    for (label, pinned) in [("free", false), ("pinned", true)] {
        let calibrator = SabrCalibrator::new().with_atm_pinning(pinned);
        c.bench_function(&format!("credit_vol/{label}_21"), |b| {
            b.iter(|| {
                calibrator
                    .calibrate(
                        black_box(FORWARD),
                        black_box(&strikes),
                        black_box(&vols),
                        black_box(2.0),
                        black_box(1.0),
                        VolQuoteType::BlackLognormal,
                    )
                    .expect("fit")
            })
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
                                finstack_quant_models::volatility::VolatilityConvention::Lognormal,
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
    bench_base_correlation_bootstrap,
    bench_credit_vol,
    bench_sabr_formula
);
criterion_main!(benches);
