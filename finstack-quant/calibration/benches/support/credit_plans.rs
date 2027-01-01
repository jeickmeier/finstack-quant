//! Credit plans: index base correlation and credit option volatility.
use super::cds::{RECOVERY, convention, hazard_step, par_spreads};
use super::discount::discount_step;
use super::plan::{calibrate, plan};
use super::usd_strip::{AS_OF, rate_quotes};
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
    CdsTrancheQuote, CdsUpfrontBasis, MarketQuote, Pillar, QuoteId, VolQuote,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor, TenorUnit};
use finstack_quant_core::market_data::context::{
    CreditCompositionState, CreditIndexState, CurveState, MarketContext,
};
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::{BaseCorrelationCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_models::correlation::CopulaSpec;
use finstack_quant_models::volatility::VolatilityConvention;
use finstack_quant_models::volatility::sabr::{SabrFitControls, SabrFitMode, SabrParameters};
use finstack_quant_valuations_credit::cds_tranche::{
    TrancheSchedule, TrancheSettlement, TrancheTerms,
};
use time::macros::date;

pub(super) const TENORS: [u32; 5] = [1, 3, 5, 7, 10];
const INDEX_SPREADS: [f64; 5] = [50.0, 75.0, 100.0, 110.0, 120.0];

pub(super) fn years(n: u32) -> Pillar {
    Pillar::Tenor(Tenor::new(n, TenorUnit::Years).expect("CDS tenor"))
}

pub(super) fn spreads(entity: &str, tenors: [u32; 5], spreads: [f64; 5]) -> Vec<MarketQuote> {
    let quotes: [_; 5] = std::array::from_fn(|i| (years(tenors[i]), spreads[i]));
    par_spreads(entity, quotes)
}

pub(super) fn ois_step(interpolation: InterpStyle) -> StepParams {
    discount_step(
        "USD-OIS",
        "USD-SOFR-OIS",
        AS_OF,
        CalibrationMethod::Bootstrap,
        interpolation,
    )
}

pub(super) fn cds_step(curve_id: &str, entity: &str) -> StepParams {
    hazard_step(
        curve_id,
        entity,
        AS_OF,
        "USD-OIS",
        CalibrationMethod::Bootstrap,
    )
}

/// Keep the last step only, with the solved earlier curves as its prior market.
pub(super) fn isolate_last(envelope: &CalibrationEnvelope) -> CalibrationEnvelope {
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
            schedule: TrancheSchedule::Quarterly {
                first_accrual_day: date!(2026 - 03 - 20),
                calendar_id: "nyse".into(),
            },
            terms: TrancheTerms {
                first_covered_day: date!(2026 - 03 - 20),
                settlement: TrancheSettlement::same_day(),
            },
            credit_events: vec![],
            coupon_bp: 100.0,
            convention: convention(),
        })
    })
    .to_vec()
}

/// Discount curve, index hazard curve, then the correlation of five tranches.
pub(super) fn base_correlation_plan() -> CalibrationEnvelope {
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

pub(super) const FORWARD: f64 = 0.01;

/// Strikes from 50 to 150 basis points, five apart.
pub(super) fn strikes() -> [f64; 21] {
    std::array::from_fn(|i| (50 + 5 * i) as f64 / 10_000.0)
}

pub(super) const SABR_CONTROLS: SabrFitControls = SabrFitControls {
    residual_tolerance: 1e-12,
    step_tolerance: 1e-12,
    max_iterations: 2000,
    nu_bounds: [0.001, 2.0],
    rho_bounds: [-0.99, 0.99],
};

pub(super) fn smile(alpha: f64, beta: f64) -> SabrParameters {
    SabrParameters::new(alpha, beta, 0.5, -0.25, None).expect("SABR parameters")
}

/// One lognormal smile per expiry, with a level that rises by half a point each
/// time. Only the surface step is left in the plan.
pub(super) fn credit_vol_plan(days: &[i64], strikes: &[f64]) -> CalibrationEnvelope {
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
                    VolatilityConvention::Lognormal,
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
        sabr_controls: SABR_CONTROLS,
        sabr_mode: SabrFitMode::Free,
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

/// Ten expiries, 180 days apart, with 21 strikes each.
pub(super) fn credit_vol_10x21() -> CalibrationEnvelope {
    let days: [i64; 10] = std::array::from_fn(|i| 180 * (i as i64 + 1));
    credit_vol_plan(&days, &strikes())
}
