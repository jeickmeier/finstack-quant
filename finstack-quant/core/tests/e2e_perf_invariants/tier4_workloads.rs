//! Tier 4: Realistic end-user multi-stage application workloads.
//!
//! End-to-end financial and quantitative pipelines exercising public `finstack_quant_core` APIs.

use std::collections::BTreeMap;
use std::str::FromStr;
use std::sync::Arc;

use crate::market_data::hierarchy_json::HierarchyJson;
use finstack_quant_core::canonical::{content_hash, to_canonical_bytes};
use finstack_quant_core::cashflow::{npv, xirr};
use finstack_quant_core::config::RoundingMode;
use finstack_quant_core::contract::{
    LoadLimits, check_json_limits, check_json_value_limits, parse_json_value,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, DayCount, DayCountContext, FiscalConfig, GridMode, Schedule, StubKind,
    Tenor, build_fiscal_periods, calendar_by_id_strict, ltm_window,
};
use finstack_quant_core::expr::{BinOp, CompiledExpr, Expr, Function, SimpleContext};
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump, MarketDataTarget};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::market_data::hierarchy::{HierarchyTarget, TagFilter, TagPredicate};
use finstack_quant_core::market_data::scalars::{
    MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, DiscountCurve, ForwardCurve, HazardCurve,
    InflationCurve, NelsonSiegelModel, ParametricCurve, PriceCurve, PriceCurveKind,
};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle, Interpolator};
use finstack_quant_core::math::linalg::{
    NearestCorrelationOpts, cholesky_psd, factor_correlation_matrix, ledoit_wolf_shrinkage,
    nearest_correlation, symmetric_eigen, validate_correlation_matrix, validate_covariance_matrix,
};
use finstack_quant_core::math::random::SobolRng;
use finstack_quant_core::math::solver_multi::{LevenbergMarquardtSolver, LmTerminationReason};
use finstack_quant_core::math::stats::{
    OnlineStats, correlation, expected_shortfall, mean, quantile, quantile_and_tail_mean_sorted,
    variance,
};
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, SimpleFxProvider};
use finstack_quant_core::money::{FormatOpts, Money};
use finstack_quant_core::parallel::try_map_ordered;
use finstack_quant_core::types::{CurveId, Rate};
use finstack_quant_core::{Error, InputError};
use time::macros::date;

fn assert_close(actual: f64, expected: f64, tol: f64, label: &str) {
    let diff = (actual - expected).abs();
    assert!(
        diff <= tol,
        "{label}: actual={actual:.16e}, expected={expected:.16e}, diff={diff:.3e} > tol={tol:.3e}"
    );
}

#[test]
fn t4_30y_bond_swap_schedule_npv_xirr_keyrate_ladder_and_canonical_digest() {
    let as_of = date!(2025 - 01 - 15);
    let mat = date!(2055 - 01 - 15);
    let sched = Schedule::builder(as_of, mat)
        .expect("b")
        .frequency(Tenor::semi_annual())
        .stub_rule(StubKind::None)
        .grid(GridMode::Natural)
        .adjust_with(BusinessDayConvention::ModifiedFollowing, "nyse")
        .build()
        .expect("sched");
    assert_eq!(sched.get_payment_dates().len(), 60);

    // QuantLib NYSE modified-following payment dates and explicit semiannual
    // contractual amounts. Day counts and rounding are separate production calls.
    let payments: Vec<(String, f64)> =
        serde_json::from_str(include_str!("../math/fixtures/nyse_30y.json")).expect("30Y payments");
    assert_eq!(payments.len(), 60);
    let mut flows = Vec::with_capacity(60);
    for (i, (date, amount)) in payments.into_iter().enumerate() {
        let w = &sched.get_dates()[i..=i + 1];
        let yf = DayCount::Thirty360
            .year_fraction(w[0], w[1], DayCountContext::default())
            .expect("30/360");
        assert_close(yf, 0.5, 1e-14, "semiannual accrual");
        let d = sched.get_payment_dates()[i];
        assert_eq!(d.to_string(), date);
        let rounded = Money::new(amount, Currency::USD)
            .expect("money")
            .round_to_scale(2, RoundingMode::Bankers)
            .expect("round");
        assert_eq!(rounded.amount(), amount);
        flows.push((d, rounded));
    }

    let pillars = [
        (0.25, 0.042),
        (0.5, 0.0425),
        (1.0, 0.043),
        (2.0, 0.0435),
        (3.0, 0.044),
        (5.0, 0.045),
        (7.0, 0.046),
        (10.0, 0.047),
        (15.0, 0.048),
        (20.0, 0.0485),
        (25.0, 0.049),
        (30.0, 0.0495),
    ];
    let disc = DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &pillars,
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::MonotoneConvex,
        ExtrapolationPolicy::Extend,
    )
    .expect("disc");
    let base_ctx = MarketContext::new().insert(disc.clone()).expect("ins");
    let base_hash = content_hash(&base_ctx).expect("hash");

    let pv0 = npv(&disc, as_of, &flows, false).expect("pv0");
    let mut xirr_flows = Vec::with_capacity(61);
    // Decimal Hagan–West forward integrals over ACT/365F times. The raw
    // PV tolerance allows sub-cent accumulation error over all 60 payments.
    assert_close(pv0.amount(), 9_335_950.519_654_073, 1e-6, "base PV");
    xirr_flows.push((as_of, -9_335_950.519_654_073));
    for &(d, m) in &flows {
        xirr_flows.push((d, m.amount()));
    }
    let y = xirr(&xirr_flows).expect("xirr");
    // Independent Decimal bisection on the fixed initial price.
    assert_close(y, 0.049836459834409444, 1e-11, "annual yield");

    let par_ctx = base_ctx
        .bump([MarketDataTarget::DiscountCurve(CurveId::new("USD-OIS"))
            .into_bump(BumpSpec::parallel_bp(1.0))])
        .expect("par");
    let pv_par = npv(
        par_ctx.get_discount("USD-OIS").expect("d").as_ref(),
        as_of,
        &flows,
        false,
    )
    .expect("pv_par");
    assert_close(pv_par.amount(), 9_320_924.570_395_447, 1e-6, "parallel PV");
    // 7-bucket key-rate ladder: compare immutable bump vs reusable scratch in-place + revert.
    let buckets = [1.0, 2.0, 5.0, 10.0, 15.0, 20.0, 30.0];
    let mut scratch = base_ctx.clone();
    // Independently discounted payments under each triangular 1 bp shift.
    let bucket_pvs = [
        9_335_902.139_887_046,
        9_335_739.823_074_222,
        9_335_178.354_314_152,
        9_334_567.831_950_74,
        9_334_323.712_273_76,
        9_333_435.195_872_34,
        9_327_478.287_059_633,
    ];
    for i in 0..buckets.len() {
        let spec = BumpSpec::triangular_key_rate_bucket_bp(
            buckets[..i].last().copied(),
            buckets[i],
            buckets.get(i + 1).copied(),
            1.0,
        );
        let imm_ctx = base_ctx
            .bump([MarketDataTarget::DiscountCurve(CurveId::new("USD-OIS")).into_bump(spec)])
            .expect("imm");
        let pv_imm = npv(
            imm_ctx.get_discount("USD-OIS").expect("d").as_ref(),
            as_of,
            &flows,
            false,
        )
        .expect("pv_imm");

        let tok = scratch
            .apply_curve_bump_in_place(&CurveId::new("USD-OIS"), spec)
            .expect("scratch");
        let pv_scr = npv(
            scratch.get_discount("USD-OIS").expect("d").as_ref(),
            as_of,
            &flows,
            false,
        )
        .expect("pv_scr");
        assert_eq!(
            pv_scr.amount().to_bits(),
            pv_imm.amount().to_bits(),
            "bucket {} scratch vs bump bit-exact",
            buckets[i]
        );
        scratch.revert_scratch_bump(tok).expect("revert");
        assert_close(pv_imm.amount(), bucket_pvs[i], 1e-6, "bucket PV");
    }
    assert_eq!(content_hash(&scratch).expect("reverted"), base_hash);
}

#[test]
fn t4_multicurrency_fx_portfolio_aggregation_shock_and_reporting() {
    let as_of = date!(2025 - 01 - 15);
    let d_settle = date!(2026 - 01 - 15);
    let prov = Arc::new(SimpleFxProvider::new());
    prov.set_quotes(&[
        (Currency::EUR, Currency::USD, 1.0850),
        (Currency::GBP, Currency::USD, 1.2650),
        (Currency::USD, Currency::JPY, 152.50),
        (Currency::BHD, Currency::USD, 2.6525),
    ])
    .expect("quotes");
    let fx = Arc::new(FxMatrix::new(
        Arc::clone(&prov) as Arc<_>,
        Some(Currency::USD),
    ));
    fx.set_quote_on(
        Currency::EUR,
        Currency::USD,
        d_settle,
        FxConversionPolicy::CashflowDate,
        1.0900,
    )
    .expect("pin");
    fx.set_quotes(&[(Currency::BHD, Currency::USD, 2.65252)])
        .expect("peg");

    let mut ctx = MarketContext::new().insert_fx(fx);
    for (id, rate) in [
        ("USD-OIS", 0.045),
        ("EUR-OIS", 0.030),
        ("GBP-OIS", 0.042),
        ("JPY-OIS", 0.005),
        ("BHD-OIS", 0.050),
    ] {
        ctx.insert_mut(DiscountCurve::flat(id, as_of, rate, DayCount::Act365F).expect("c"))
            .expect("ins");
    }

    // Decimal one-year continuous discounting, FX conversion via quoted USD
    // crosses and a 2% EUR/USD shock. Values are native PV, EUR PV, shocked EUR.
    let positions = [
        (
            "USD-OIS",
            Currency::USD,
            1_000_000_i64,
            955_997.481_833_099_9,
            881_103.669_892_258,
            863_827.127_345_350_9,
        ),
        (
            "EUR-OIS",
            Currency::EUR,
            800_000,
            776_356.426_838_806_6,
            776_356.426_838_806_6,
            776_356.426_838_806_6,
        ),
        (
            "GBP-OIS",
            Currency::GBP,
            500_000,
            479_434.890_286_242_3,
            558_972.475_771_517_5,
            548_012.231_148_546_6,
        ),
        (
            "JPY-OIS",
            Currency::JPY,
            120_000_000,
            119_401_497.503_121_88,
            721_622.709_091_920_4,
            707_473.244_207_765_1,
        ),
        (
            "BHD-OIS",
            Currency::BHD,
            250_000,
            237_807.356_125_178_5,
            581_372.136_653_602_2,
            569_972.682_993_727_7,
        ),
    ];

    let mut native_map: BTreeMap<Currency, Money> = BTreeMap::new();
    let mut eur_total = Money::zero(Currency::EUR);
    for (cid, ccy, notional, expected_native, expected_eur, _) in positions {
        let curve = ctx.get_discount(cid).expect("c");
        let pv = npv(
            curve.as_ref(),
            as_of,
            &[(d_settle, Money::from((notional, ccy)))],
            false,
        )
        .expect("npv");
        assert_close(
            pv.amount(),
            expected_native,
            1e-6,
            &format!("native analytical pv {ccy}"),
        );
        native_map.insert(ccy, pv);
        let conv = ctx
            .convert_money(pv, Currency::EUR, as_of, FxConversionPolicy::CashflowDate)
            .expect("conv");
        assert_close(
            conv.amount.amount(),
            expected_eur,
            1e-5,
            &format!("eur converted pv {ccy}"),
        );
        eur_total = eur_total.checked_add(conv.amount).expect("add");
    }
    assert_close(
        eur_total.amount(),
        3_519_427.418_248_105,
        1e-4,
        "analytical eur portfolio total",
    );

    // Verify date-pinned EUR/USD fixing on d_settle (1.0900) vs spot on as_of (1.0850).
    let conv_as_of = ctx
        .convert_money(
            Money::from((1_000_i64, Currency::EUR)),
            Currency::USD,
            as_of,
            FxConversionPolicy::CashflowDate,
        )
        .expect("as_of conv");
    let conv_settle = ctx
        .convert_money(
            Money::from((1_000_i64, Currency::EUR)),
            Currency::USD,
            d_settle,
            FxConversionPolicy::CashflowDate,
        )
        .expect("settle conv");
    assert_close(conv_as_of.amount.amount(), 1_085.0, 1e-12, "EUR/USD as_of");
    assert_close(
        conv_settle.amount.amount(),
        1_090.0,
        1e-12,
        "pinned EUR/USD d_settle",
    );

    // Verify deterministic alphabetic BTreeMap ordering: BHD < EUR < GBP < JPY < USD.
    let keys: Vec<Currency> = native_map.keys().copied().collect();
    assert_eq!(
        keys,
        [
            Currency::BHD,
            Currency::EUR,
            Currency::GBP,
            Currency::JPY,
            Currency::USD
        ]
    );
    let opts =
        FormatOpts::new(Some(2), Some(true), Some(","), Some(RoundingMode::Bankers)).expect("opts");
    let formatted = eur_total
        .round_to_scale(2, RoundingMode::Bankers)
        .expect("rnd")
        .format_with(opts);
    assert!(formatted.starts_with("EUR ") && formatted.contains(','));

    // +2% FX shock on EUR/USD: EUR-native unchanged, every non-EUR position in EUR scales by 1/1.02.
    let base_snap =
        serde_json::to_value(MarketContextState::try_from(&ctx).expect("s")).expect("v");
    let shocked = ctx
        .bump([MarketBump::FxPct {
            base: Currency::EUR,
            quote: Currency::USD,
            pct: 2.0,
            as_of,
            policy: FxConversionPolicy::CashflowDate,
        }])
        .expect("shock");
    let mut shocked_total = Money::zero(Currency::EUR);
    for (_, ccy, _, _, _, expected) in positions {
        let new_eur = shocked
            .convert_money(
                native_map[&ccy],
                Currency::EUR,
                as_of,
                FxConversionPolicy::CashflowDate,
            )
            .expect("sconv")
            .amount;
        assert_close(new_eur.amount(), expected, 1e-5, &format!("shock {ccy}"));
        shocked_total = shocked_total.checked_add(new_eur).expect("add");
    }
    assert_close(
        shocked_total.amount(),
        3_465_641.712_534_196_7,
        1e-4,
        "shocked EUR total",
    );
    let after_snap =
        serde_json::to_value(MarketContextState::try_from(&ctx).expect("s")).expect("v");
    assert_eq!(base_snap, after_snap);
}

#[test]
fn t4_cross_asset_credit_vol_horizon_conditioning_and_snapshot_audit() {
    let base = date!(2025 - 01 - 01);
    let horizon = date!(2025 - 04 - 01);
    let fut = date!(2027 - 01 - 01);

    let dc = DiscountCurve::flat("USD-OIS", base, 0.042, DayCount::Act365F).expect("dc");
    let fc = ForwardCurve::from_discount_curve("USD-SOFR3M", &dc, Some(Tenor::quarterly()));
    let cdx_hzd =
        Arc::new(HazardCurve::flat("CDX-HZD", base, 0.015, 0.4, DayCount::Act365F).expect("ch"));
    let iss_a =
        Arc::new(HazardCurve::flat("ISSUER-A", base, 0.012, 0.4, DayCount::Act365F).expect("ia"));
    let iss_b =
        Arc::new(HazardCurve::flat("ISSUER-B", base, 0.022, 0.35, DayCount::Act365F).expect("ib"));
    let cdx_bc = Arc::new(
        BaseCorrelationCurve::builder("CDX-BC")
            .knots([(3.0, 0.22), (7.0, 0.40), (10.0, 0.52)])
            .build()
            .expect("bc"),
    );
    let idx = CreditIndexData::builder()
        .index_credit_curve(Arc::clone(&cdx_hzd))
        .base_correlation_curve(Arc::clone(&cdx_bc))
        .named([
            (
                "ISSUER-A".into(),
                finstack_quant_core::market_data::term_structures::CreditMember {
                    curve: Arc::clone(&iss_a),
                    recovery_rate: 0.4,
                    weight: 0.6,
                },
            ),
            (
                "ISSUER-B".into(),
                finstack_quant_core::market_data::term_structures::CreditMember {
                    curve: Arc::clone(&iss_b),
                    recovery_rate: 0.4,
                    weight: 0.4,
                },
            ),
        ])
        .build()
        .expect("idx");
    let inf = InflationCurve::builder("US-CPI")
        .series(
            finstack_quant_core::market_data::scalars::InflationSeries::new(
                "US-CPI-U",
                "fixture=100",
                false,
                finstack_quant_core::currency::Currency::USD,
                "first",
            ),
        )
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 300.0), (1.0, 306.0), (5.0, 331.224)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("inf");
    let wti = PriceCurve::builder("WTI")
        .kind(PriceCurveKind::Price)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 72.0), (1.0, 74.0)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .build()
        .expect("wti");
    let vix = PriceCurve::builder("VIX")
        .kind(PriceCurveKind::VolIndex)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 17.0), (1.0, 19.0)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .build()
        .expect("vix");
    let vs = VolSurface::from_grid(
        "EQ-VOL",
        &[0.5, 1.0],
        &[90.0, 100.0],
        &[0.20, 0.18, 0.22, 0.19],
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("vs");
    let spx = ScalarTimeSeries::new(
        "SPX-CLOSE",
        vec![(base, 5_000.0), (horizon, 5_150.0)],
        Some(Currency::USD),
        SeriesInterpolation::Linear,
        SeriesExtrapolation::Flat,
    )
    .expect("spx");
    let fix = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![(base, 0.043)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Flat,
    )
    .expect("fix");
    let prov = Arc::new(SimpleFxProvider::new());
    prov.set_quotes(&[(Currency::EUR, Currency::USD, 1.08)])
        .expect("fx");
    let hier = HierarchyJson::default()
        .add_node("Credit/IG")
        .tag("shock_group", "ig_credit")
        .targets([
            MarketDataTarget::HazardCurve(CurveId::new("CDX-HZD")),
            MarketDataTarget::HazardCurve(CurveId::new("ISSUER-A")),
            MarketDataTarget::HazardCurve(CurveId::new("ISSUER-B")),
        ])
        .build()
        .expect("hier");

    let mut ctx = MarketContext::new()
        .insert(dc)
        .expect("dc")
        .insert(fc)
        .expect("fc")
        .insert((*cdx_hzd).clone())
        .expect("ch")
        .insert((*iss_a).clone())
        .expect("ia")
        .insert((*iss_b).clone())
        .expect("ib")
        .insert((*cdx_bc).clone())
        .expect("bc")
        .insert_credit_index("CDX-IG", idx)
        .expect("idx")
        .insert(inf)
        .expect("inf")
        .insert(wti)
        .expect("wti")
        .insert(vix)
        .expect("vix")
        .insert_surface(vs)
        .insert_series(spx)
        .insert_series(fix)
        .insert_price("SPX-SPOT", MarketScalar::unitless(5_150.0).expect("p"))
        .insert_fx(Arc::new(FxMatrix::new(prov, Some(Currency::USD))));
    ctx.set_hierarchy(hier);

    let cond = ctx.condition(horizon).expect("cond");
    assert_close(
        cond.get_discount("USD-OIS")
            .expect("d")
            .df_on_date(fut)
            .expect("d"),
        0.9290025125320758,
        1e-12,
        "conditioned df",
    );
    let cond_idx = cond.get_credit_index("CDX-IG").expect("ci");
    assert!(Arc::ptr_eq(
        &cond.get_hazard("CDX-HZD").expect("h"),
        cond_idx.index_credit_curve()
    ));
    assert_eq!(
        cond.get_inflation_curve("US-CPI").expect("i").base_date(),
        base
    );

    let sel = HierarchyTarget::new(
        vec!["Credit".to_string()],
        Some(TagFilter {
            predicates: vec![TagPredicate::Equals {
                key: "shock_group".to_string(),
                value: "ig_credit".to_string(),
            }],
        }),
    )
    .expect("sel");
    let mut bumps: Vec<MarketBump> = cond
        .hierarchy()
        .expect("h")
        .resolve_matches(&sel)
        .expect("m")
        .into_iter()
        .map(|m| m.target.into_bump(BumpSpec::parallel_bp(10.0)))
        .collect();
    bumps.push(MarketBump::VolBucketPct {
        vol_surface_id: CurveId::new("EQ-VOL"),
        expiries: Some(vec![1.0]),
        secondary_values: None,
        pct: 5.0,
    });
    bumps.push(MarketBump::BaseCorrBucketPts {
        surface_id: CurveId::new("CDX-BC"),
        detachments: Some(vec![7.0]),
        points: 0.01,
    });
    bumps.push(
        MarketDataTarget::InflationCurve(CurveId::new("US-CPI"))
            .into_bump(BumpSpec::parallel_bp(25.0)),
    );

    let stressed = cond.bump(bumps).expect("stress");
    let digest = content_hash(&stressed).expect("digest");
    let bytes = serde_json::to_vec(&stressed).expect("ser");
    let (reloaded, report) =
        MarketContext::from_state_slice(&bytes, &LoadLimits::default()).expect("reload");
    assert!(!report.has_errors());
    assert_eq!(content_hash(&reloaded).expect("rdigest"), digest);
    assert_eq!(
        reloaded.get_surface("EQ-VOL").expect("v").vols()[2].to_bits(),
        0.231_f64.to_bits()
    );
    assert_eq!(
        reloaded
            .get_base_correlation("CDX-BC")
            .expect("bc")
            .get_correlation(7.0)
            .expect("c")
            .to_bits(),
        (0.40_f64 + 0.01).to_bits()
    );
    let r_idx = reloaded.get_credit_index("CDX-IG").expect("ri");
    assert_eq!(
        r_idx
            .index_credit_curve()
            .sp_on_date(fut)
            .expect("s")
            .to_bits(),
        stressed
            .get_hazard("CDX-HZD")
            .expect("h")
            .sp_on_date(fut)
            .expect("s")
            .to_bits()
    );
}

#[test]
fn t4_qmc_32d_correlation_and_scenario_statistics() {
    let n_assets = 4_usize;
    let steps = 8_usize;
    let dim = n_assets * steps;
    let paths = 2_048_usize;
    let corr = [
        1.0, 0.5, 0.3, 0.2, 0.5, 1.0, 0.4, 0.25, 0.3, 0.4, 1.0, 0.35, 0.2, 0.25, 0.35, 1.0,
    ];
    let factor = cholesky_psd(&corr, n_assets, 1e-12).expect("fac");
    let grid = TimeGrid::uniform(1.0, steps).expect("grid");
    let mut sobol = SobolRng::new(dim, Some(2026)).expect("sobol");
    let mut z_all = vec![0.0; paths * dim];
    sobol.fill_std_normals(&mut z_all).expect("fill");

    assert_eq!(
        grid.get_times(),
        &[0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0]
    );
    assert_eq!(grid.get_dts(), &[0.125; 8]);
    let mut cols = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for normals in z_all.chunks_exact(n_assets) {
        let mut draw = [0.0; 4];
        factor.apply(normals, &mut draw).expect("correlated draw");
        for (col, value) in cols.iter_mut().zip(draw) {
            col.push(value);
        }
    }
    for (i, x) in cols.iter().enumerate() {
        assert_eq!(x.len(), 16384);
        for (j, y) in cols.iter().enumerate() {
            assert_close(
                correlation(x, y).expect("correlation").expect("sample"),
                corr[i * n_assets + j],
                0.03,
                "Sobol correlation",
            );
        }
    }
    // NumPy PCG64 seed 2026, four correlated one-year lognormal assets at
    // 25 each, drift 3% and volatilities 18%, 22%, 25%, 15%. Statistics
    // use sample variance, R-7 quantile and a fractional 5% lower tail.
    let pnls: Vec<f64> = serde_json::from_str(include_str!("../math/fixtures/pnl_2048.json"))
        .expect("scenario returns");
    assert_eq!(pnls.len(), paths);
    let run_stats = || {
        // Split across 4 chunks and merge OnlineStats.
        let chunk_sz = paths / 4;
        let mut merged = OnlineStats::new();
        for c in 0..4 {
            let mut st = OnlineStats::new();
            for &v in &pnls[c * chunk_sz..(c + 1) * chunk_sz] {
                st.update(v).expect("u");
            }
            merged.merge(&st).expect("merge");
        }
        let m = merged.get_mean().expect("m").expect("s");
        let v = merged.get_variance().expect("v").expect("s");
        let ci = merged.get_ci_half_width(0.05).expect("ci").expect("s");
        let mut copy = pnls.clone();
        let var95 = quantile(&mut copy, 0.05).expect("q").expect("s");
        let es95 = expected_shortfall(&pnls, 0.95).expect("es");
        (m, v, ci, var95, es95)
    };
    let (m1, v1, ci1, var1, es1) = run_stats();
    let (m2, v2, ci2, var2, es2) = run_stats();
    assert_eq!(ci1.to_bits(), ci2.to_bits());
    assert_close(m1, 3.1720582084183713, 1e-11, "mean");
    assert_close(v1, 231.6346678286384, 1e-10, "variance");
    // Student t critical value at 2047 degrees of freedom, Cornish–Fisher
    // expansion through inverse degrees of freedom cubed.
    assert_close(ci1, 0.6595409423789771, 1e-10, "95% half width");
    assert_close(var1, -18.983661568211037, 1e-11, "5% quantile");
    assert_close(es1, -23.649579018040953, 1e-11, "expected shortfall");
    assert_eq!(m1.to_bits(), m2.to_bits());
    assert_eq!(v1.to_bits(), v2.to_bits());
    assert_eq!(var1.to_bits(), var2.to_bits());
    assert_eq!(es1.to_bits(), es2.to_bits());

    assert_close(
        m1,
        mean(&pnls).expect("bm").expect("s"),
        1e-11,
        "online vs batch mean",
    );
    assert_close(
        v1,
        variance(&pnls).expect("bv").expect("s"),
        1e-10,
        "online vs batch var",
    );
    assert_close(
        neumaier_sum(pnls.iter().copied()).expect("s"),
        6496.3752108408235,
        1e-10,
        "sum",
    );
    let mut sorted = pnls;
    sorted.sort_by(f64::total_cmp);
    assert_close(
        quantile_and_tail_mean_sorted(&sorted, 0.05)
            .expect("tail")
            .1,
        -23.649579018040953,
        1e-11,
        "sorted lower tail",
    );
    assert!(
        es1 <= var1,
        "coherent tail ordering ES={es1} <= VaR_5%={var1}"
    );
}

#[test]
fn t4_lm_nonlinear_parametric_discount_curve_calibration() {
    let tenors = [0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0];
    let truth = [0.045, -0.015, 0.02, 1.8];
    // Decimal Nelson–Siegel discounts at the calibration and holdout tenors.
    // Core exposes the model and the solver. The callback only compares a
    // production discount to a quote, leaving parameter validation to the model.
    let targets = [
        0.9919669846654738,
        0.9830373510474419,
        0.9633281657816921,
        0.9204712207519185,
        0.8772462112659682,
        0.7967432808787034,
        0.7254593368205834,
        0.6324260244000162,
        0.5046320516675374,
        0.40292941254319525,
    ];
    let curve = |p: &[f64]| -> finstack_quant_core::Result<ParametricCurve> {
        ParametricCurve::builder("NS")
            .base_date(date!(2025 - 01 - 15))
            .day_count(DayCount::Act365F)
            .model(NelsonSiegelModel::ns(p[0], p[1], p[2], p[3])?)
            .build()
    };
    let res_fn = |p: &[f64], r: &mut [f64]| -> finstack_quant_core::Result<()> {
        let fitted = curve(p)?;
        for (i, &t) in tenors.iter().enumerate() {
            r[i] = fitted.df(t)? - targets[i];
        }
        Ok(())
    };

    let lm = LevenbergMarquardtSolver::new(1e-11, 1e-12, 100).expect("lm");
    let init = [0.03, 0.0, 0.0, 1.0];
    let fd = lm
        .solve_least_squares(res_fn, &init, tenors.len())
        .expect("fd");
    assert_eq!(
        fd.stats.termination_reason,
        LmTerminationReason::ConvergedResidualNorm
    );
    assert!(fd.stats.final_residual_norm < 1e-10);
    for (&actual, expected) in fd.params.iter().zip(truth) {
        assert_close(actual, expected, 1e-7, "fit parameter");
    }
    let fitted = curve(&fd.params).expect("fitted curve");
    let mut knots = vec![0.0];
    knots.extend_from_slice(&tenors);
    let mut vals = vec![1.0];
    for (&t, expected) in tenors.iter().zip(targets) {
        let df = fitted.df(t).expect("df");
        assert_close(df, expected, 1e-10, "quote");
        vals.push(df);
    }
    let ll = Interpolator::new(
        InterpStyle::LogLinear,
        knots.clone().into_boxed_slice(),
        vals.clone().into_boxed_slice(),
        ExtrapolationPolicy::Extend,
    )
    .expect("ll");
    let mc = Interpolator::new(
        InterpStyle::MonotoneConvex,
        knots.clone().into_boxed_slice(),
        vals.clone().into_boxed_slice(),
        ExtrapolationPolicy::Extend,
    )
    .expect("mc");
    let pqf = Interpolator::new(
        InterpStyle::PiecewiseQuadraticForward,
        knots.clone().into_boxed_slice(),
        vals.clone().into_boxed_slice(),
        ExtrapolationPolicy::Extend,
    )
    .expect("pqf");
    for (&t, &v) in knots.iter().zip(&vals) {
        assert_eq!(mc.interp(t).expect("mc knot").to_bits(), v.to_bits());
        assert_eq!(pqf.interp(t).expect("pqf knot").to_bits(), v.to_bits());
    }
    let mut max_err_ll = 0.0_f64;
    let mut max_err_mc = 0.0_f64;
    let mut max_err_pqf = 0.0_f64;
    let mut max_diff_mc_ll = 0.0_f64;
    let mut max_diff_pqf_ll = 0.0_f64;
    for (t, d_true) in [
        (0.75, 0.9734311071562103),
        (4.0, 0.8358089289284061),
        (8.5, 0.6771193525584404),
        (12.5, 0.5648187869815257),
    ] {
        assert_close(
            fitted.df(t).expect("holdout"),
            d_true,
            1e-10,
            "holdout discount",
        );
        let d_ll = ll.interp(t).expect("ll");
        let d_mc = mc.interp(t).expect("mc");
        let d_pqf = pqf.interp(t).expect("pqf");
        max_err_ll = max_err_ll.max((d_ll - d_true).abs());
        max_err_mc = max_err_mc.max((d_mc - d_true).abs());
        max_err_pqf = max_err_pqf.max((d_pqf - d_true).abs());
        max_diff_mc_ll = max_diff_mc_ll.max((d_mc - d_ll).abs());
        max_diff_pqf_ll = max_diff_pqf_ll.max((d_pqf - d_ll).abs());
        assert_close(d_mc, d_true, 2.5e-4, "mc vs analytical");
        assert_close(d_pqf, d_true, 5e-5, "pqf vs analytical");
        assert_close(d_mc, d_pqf, 2.5e-4, "mc vs pqf");
        if (t - 4.0).abs() > 1e-9 {
            assert_close(d_mc, d_true, 3e-5, "mc vs analytical off-hump");
            assert_close(d_pqf, d_true, 3e-5, "pqf vs analytical off-hump");
        } else {
            // At the hump peak t=4.0, Hagan-West and natural-spline PQF also separate from each other.
            assert!((d_mc - d_pqf).abs() > 1e-4);
        }
        let semi = Compounding::SEMI_ANNUAL
            .rate_from_df(d_mc, t)
            .expect("semi");
        assert!(semi > 0.02 && semi < 0.08);
    }
    assert!(
        max_err_mc < max_err_ll && max_err_pqf < max_err_ll,
        "MC ({max_err_mc:.3e}) and PQF ({max_err_pqf:.3e}) must beat LogLinear ({max_err_ll:.3e})"
    );
    assert!(
        max_diff_mc_ll > 2e-4 && max_diff_pqf_ll > 2e-4,
        "MC ({max_diff_mc_ll:.3e}) and PQF ({max_diff_pqf_ll:.3e}) must separate from LogLinear"
    );
}

#[test]
fn t4_lm_explicit_jacobian_and_numerical_derivatives() {
    // Rosenbrock residuals have a known zero at (1,1). This isolates the
    // solver's analytic-Jacobian contract from financial calibration.
    let f = |p: &[f64], r: &mut [f64]| {
        r.copy_from_slice(&[10.0 * (p[1] - p[0] * p[0]), 1.0 - p[0]]);
        Ok(())
    };
    let j = |p: &[f64], j: &mut [f64]| {
        j.copy_from_slice(&[-20.0 * p[0], 10.0, -1.0, 0.0]);
        Ok(())
    };
    let lm = LevenbergMarquardtSolver::new(1e-11, 1e-12, 100).expect("lm");
    let init = [0.8, 0.64];
    let fd = lm.solve_least_squares(f, &init, 2).expect("numerical");
    let an = lm
        .solve_least_squares_with_jacobian(f, j, &init, 2)
        .expect("analytical");
    assert!(an.stats.residual_evals < fd.stats.residual_evals);
    for fit in [an, fd] {
        assert_eq!(
            fit.stats.termination_reason,
            LmTerminationReason::ConvergedResidualNorm
        );
        assert!(fit.stats.final_residual_norm < 1e-10);
        assert_close(fit.params[0], 1.0, 1e-7, "x");
        assert_close(fit.params[1], 1.0, 1e-7, "y");
    }
}

#[test]
fn t4_multi_asset_risk_matrix_repair_shrinkage_and_shock_generation() {
    let t = 60_usize;
    let n = 16_usize;
    // NumPy PCG64, seed 9001. Independent Ledoit–Wolf covariance uses a
    // population covariance and Frobenius norms of centered outer products.
    #[derive(serde::Deserialize)]
    struct Panel {
        panel: Vec<f64>,
        shrinkage: f64,
        covariance: Vec<f64>,
        correlation: Vec<f64>,
        repaired: Vec<f64>,
    }
    let data: Panel = serde_json::from_str(include_str!("../math/fixtures/shrinkage_16.json"))
        .expect("factor panel");
    let lw = ledoit_wolf_shrinkage(&data.panel, t, n).expect("lw");
    validate_covariance_matrix(&lw.covariance, n).expect("valid");
    assert_close(lw.shrinkage, data.shrinkage, 1e-13, "shrinkage intensity");
    assert_eq!(lw.covariance.len(), data.covariance.len());
    for (&actual, expected) in lw.covariance.iter().zip(data.covariance) {
        assert_close(actual, expected, 1e-16, "shrunk covariance");
    }
    let corr = data.correlation;
    // Trader-edited off-diagonal block defect creating mild non-PSD matrix.
    let mut broken = corr;
    broken[1] = 0.95;
    broken[n] = 0.95;
    broken[2] = 0.95;
    broken[2 * n] = 0.95;
    broken[n + 2] = -0.90;
    broken[2 * n + 1] = -0.90;
    assert!(validate_correlation_matrix(&broken, n, 1e-10).is_err());

    let repaired = nearest_correlation(
        &broken,
        n,
        NearestCorrelationOpts::new(1e-12, 200, f64::EPSILON, 1000, 1e-10, 10.0)
            .expect("valid controls"),
    )
    .expect("repair");
    validate_correlation_matrix(&repaired, n, 1e-10).expect("repaired valid");
    // Independent NumPy eigh and Higham projection to the PSD cone at
    // zero eigenvalue floor, stopping below 2e-14 absolute Frobenius change.
    assert_eq!(repaired.len(), data.repaired.len());
    for (&actual, &expected) in repaired.iter().zip(&data.repaired) {
        assert_close(actual, expected, 1e-9, "repaired correlation");
    }
    let (eigs, _) = symmetric_eigen(&repaired, n, f64::EPSILON, 1000).expect("eig");
    assert!(eigs.iter().all(|&ev| ev >= -1e-10));

    let factor = factor_correlation_matrix(&repaired, n, 1e-10).expect("factor");
    let n_shocks = 2_048_usize;
    let mut sobol = SobolRng::new(n, Some(99)).expect("sobol");
    let mut zs = vec![0.0; n_shocks * n];
    sobol.fill_std_normals(&mut zs).expect("z");

    let mut cols: Vec<Vec<f64>> = (0..n).map(|_| Vec::with_capacity(n_shocks)).collect();
    let mut shock = vec![0.0; n];
    let mut port_vals = Vec::with_capacity(n_shocks);
    for p in 0..n_shocks {
        let z = &zs[p * n..(p + 1) * n];
        factor.apply(z, &mut shock).expect("apply");
        for (col, &value) in cols.iter_mut().zip(&shock) {
            col.push(value);
        }
        port_vals.push(mean(&shock).expect("mean").expect("equal exposures"));
    }

    for i in 0..n {
        for j in (i + 1)..n {
            let emp = correlation(&cols[i], &cols[j]).expect("c").expect("s");
            assert_close(
                emp,
                data.repaired[i * n + j],
                0.04,
                &format!("pair ({i},{j})"),
            );
        }
    }
    // NumPy equal-exposure quadratic form. The absolute tolerance equals
    // the original 5% sampling budget over 2048 Sobol shocks.
    let emp_port_var = variance(&port_vals).expect("pv").expect("s");
    assert_close(
        emp_port_var,
        0.4493788141777658,
        0.02246894070888829,
        "portfolio variance",
    );
}

#[test]
fn t4_fiscal_period_ltm_expr_dag_financial_model_pipeline() {
    let fiscal = FiscalConfig::new(10, 1).expect("oct1");
    let plan = build_fiscal_periods("FY2022Q1..FY2025Q4", fiscal, Some("FY2024Q4")).expect("fp");
    plan.validate_canonical().expect("canon");
    assert_eq!(plan.len(), 16);
    assert_eq!(plan.iter().filter(|p| p.is_actual()).count(), 12);
    assert_eq!(plan.iter().filter(|p| !p.is_actual()).count(), 4);

    // Explicit quarterly reports and independent trailing-four-quarter totals.
    let q_rev = [
        100.0, 105.0, 110.0, 115.0, 120.0, 125.0, 130.0, 135.0, 140.0, 145.0, 150.0, 155.0, 160.0,
        165.0, 170.0, 175.0,
    ];
    let q_ebitda = [
        22.0, 23.5, 25.0, 26.5, 28.0, 29.5, 31.0, 32.5, 34.0, 35.5, 37.0, 38.5, 40.0, 41.5, 43.0,
        44.5,
    ];
    let idx_by_id: BTreeMap<_, usize> = plan
        .iter()
        .enumerate()
        .map(|(i, p)| (p.get_id(), i))
        .collect();

    let mut ltm_rev = Vec::with_capacity(16);
    let mut ltm_ebitda = Vec::with_capacity(16);
    for (i, p) in plan.iter().enumerate() {
        let win = ltm_window(p.get_id(), &plan).expect("ltm");
        if i < 3 {
            assert!(!win.is_complete());
            assert_eq!(win.missing, (3 - i) as u32);
            ltm_rev.push(f64::NAN);
            ltm_ebitda.push(f64::NAN);
        } else {
            assert!(win.is_complete() && win.slots.len() == 4);
            let r_sum: f64 =
                neumaier_sum(win.slots.iter().map(|id| q_rev[idx_by_id[id]])).expect("LTM revenue");
            let e_sum: f64 = neumaier_sum(win.slots.iter().map(|id| q_ebitda[idx_by_id[id]]))
                .expect("LTM earnings");
            ltm_rev.push(r_sum);
            ltm_ebitda.push(e_sum);
        }
    }

    let raw_margin = Expr::bin_op(
        BinOp::Div,
        Expr::column("ltm_ebitda"),
        Expr::column("ltm_rev"),
    );
    let adj_margin = Expr::if_then_else(
        Expr::call(Function::IsMissing, vec![raw_margin.clone()]),
        Expr::literal(0.0),
        Expr::call(
            Function::Round,
            vec![
                Expr::call(
                    Function::Clamp,
                    vec![raw_margin, Expr::literal(0.0), Expr::literal(1.0)],
                ),
                Expr::literal(4.0),
            ],
        ),
    );
    let compiled = CompiledExpr::new(adj_margin.clone()).expect("compile");
    let ctx = SimpleContext::new(["ltm_rev", "ltm_ebitda"]).expect("ctx");
    let margins = compiled
        .eval(&ctx, &[&ltm_rev, &ltm_ebitda], 16)
        .expect("eval");

    assert_eq!(
        &ltm_rev[3..],
        &[
            430.0, 450.0, 470.0, 490.0, 510.0, 530.0, 550.0, 570.0, 590.0, 610.0, 630.0, 650.0,
            670.0
        ]
    );
    assert_eq!(
        &ltm_ebitda[3..],
        &[
            97.0, 103.0, 109.0, 115.0, 121.0, 127.0, 133.0, 139.0, 145.0, 151.0, 157.0, 163.0,
            169.0
        ]
    );
    assert_eq!(
        &margins[..],
        &[
            0.0, 0.0, 0.0, 0.2256, 0.2289, 0.2319, 0.2347, 0.2373, 0.2396, 0.2418, 0.2439, 0.2458,
            0.2475, 0.2492, 0.2508, 0.2522
        ]
    );
    assert_eq!(
        content_hash(&plan).expect("h1"),
        content_hash(&plan).expect("h2")
    );
    assert_eq!(
        content_hash(&adj_margin).expect("e1"),
        content_hash(&adj_margin).expect("e2")
    );
}

#[test]
fn t4_market_context_state_contract_limits_and_canonical_sha256_pipeline() {
    let lim = LoadLimits::default();
    let pinned_str = include_str!("../data/canonical/market_context_state.json");
    let pinned_hash = "sha256:c88c17a1fb54f90b6259d6d7970fe48261aaa741041c1277580b6da54ab04aa1";

    check_json_limits(pinned_str.as_bytes(), &lim).expect("lim");
    let parsed = parse_json_value(pinned_str.as_bytes(), &lim).expect("parse");
    check_json_value_limits(&parsed, &lim).expect("vlim");
    let (g_ctx, g_rep) =
        MarketContext::from_state_slice(pinned_str.as_bytes(), &lim).expect("load");
    assert!(!g_rep.has_errors());
    assert_eq!(content_hash(&g_ctx).expect("pin"), pinned_hash);
    assert_eq!(
        to_canonical_bytes(&g_ctx).expect("cb"),
        pinned_str.trim().as_bytes()
    );

    // Key-permuted equivalent hashes identically.
    let permuted = r#"{"vol_cubes":[],"surfaces":[],"series":[],"schema_version":1,"prices":{},"inflation_indices":[],"hierarchy":{"roots":[{"node":{"tags":{"region":"us","desk":"rates"}},"name":"Rates"}]},"fx_delta_vol_surfaces":[],"fx":null,"dividends":[],"curves":[],"credit_indices":[]}"#;
    let (p_ctx, _) = MarketContext::from_state_slice(permuted.as_bytes(), &lim).expect("perm");
    assert_eq!(content_hash(&p_ctx).expect("ph"), pinned_hash);

    // Multi-curve 16-discount + forward + hazard + hierarchy ingress & tag-order invariance.
    let base = date!(2025 - 01 - 01);
    let build_large = |flip_tags: bool| -> MarketContext {
        let mut c = MarketContext::new();
        for (i, rate) in [
            0.03, 0.031, 0.032, 0.033, 0.034, 0.035, 0.036, 0.037, 0.038, 0.039, 0.040, 0.041,
            0.042, 0.043, 0.044, 0.045,
        ]
        .into_iter()
        .enumerate()
        {
            let dc = DiscountCurve::flat(format!("DISC-{i:02}"), base, rate, DayCount::Act365F)
                .expect("dc");
            c.insert_mut(dc).expect("ins");
        }
        let d0 = c.get_discount("DISC-00").expect("d0");
        c.insert_mut(ForwardCurve::from_discount_curve(
            "FWD-3M",
            d0.as_ref(),
            Some(Tenor::quarterly()),
        ))
        .expect("ins");
        c.insert_mut(HazardCurve::flat("HZD-IG", base, 0.015, 0.4, DayCount::Act365F).expect("h"))
            .expect("ins");
        let hb = HierarchyJson::default().add_node("Desk/Rates");
        let hb = if flip_tags {
            hb.tag("region", "us").tag("desk", "rates")
        } else {
            hb.tag("desk", "rates").tag("region", "us")
        };
        c.set_hierarchy(
            hb.targets([MarketDataTarget::DiscountCurve(CurveId::new("DISC-00"))])
                .build()
                .expect("h"),
        );
        c
    };

    let ctx_a = build_large(false);
    let ctx_b = build_large(true);
    let bytes_a = serde_json::to_vec(&ctx_a).expect("ser");
    check_json_limits(&bytes_a, &lim).expect("lim a");
    let val_a = parse_json_value(&bytes_a, &lim).expect("parse a");
    check_json_value_limits(&val_a, &lim).expect("vlim a");
    assert_eq!(
        to_canonical_bytes(&ctx_a).expect("ca"),
        to_canonical_bytes(&ctx_b).expect("cb")
    );
    let h_a = content_hash(&ctx_a).expect("ha");
    assert_eq!(h_a, content_hash(&ctx_b).expect("hb"));
    let (rt, rep) = MarketContext::from_state_slice(&bytes_a, &lim).expect("rt");
    assert!(!rep.has_errors());
    assert_eq!(content_hash(&rt).expect("hrt"), h_a);

    // Duplicate-key injection rejected at ingress.
    let dup = br#"{"schema_version":1,"schema_version":1}"#;
    assert!(parse_json_value(dup, &lim).is_err());
}

#[test]
fn t4_parallel_try_map_ordered_schedule_expressions_and_error_parity() {
    // Independent 65-digit Decimal totals for 64 rows per task. The quoted
    // ACT/360 and ACT/365F fractions use the unadjusted first accrual period.
    #[derive(serde::Deserialize)]
    struct Panel {
        multipliers: Vec<f64>,
        tasks: Vec<(String, f64, f64, f64)>,
    }
    let panel: Panel =
        serde_json::from_str(include_str!("../math/fixtures/schedule_parallel.json"))
            .expect("schedule cases");
    assert_eq!(panel.multipliers.len(), 64);
    assert_eq!(panel.tasks.len(), 128);
    let expr = CompiledExpr::new(Expr::bin_op(
        BinOp::Mul,
        Expr::bin_op(BinOp::Mul, Expr::column("yf"), Expr::column("multiplier")),
        Expr::bin_op(BinOp::Div, Expr::column("spread"), Expr::column("scale")),
    ))
    .expect("compile");
    let ctx = SimpleContext::new(["yf", "spread", "scale", "multiplier"]).expect("ctx");

    let eval_task = |idx: usize, inject_fail: bool| -> finstack_quant_core::Result<f64> {
        if inject_fail {
            match idx {
                19 => {
                    let _ = calendar_by_id_strict("missing_cal_19")?;
                }
                47 => {
                    let _ = expr.eval(&ctx, &[&[1.0], &[0.01], &[0.0], &[1.0]], 1)?;
                }
                83 => {
                    let _ = Rate::from_str("bad%%")?;
                }
                111 => {
                    let jpto = calendar_by_id_strict("jpto")?;
                    let _ = jpto.is_holiday(date!(2151 - 01 - 01))?;
                }
                _ => {}
            }
        }
        let cal_id = if idx.is_multiple_of(2) {
            "nyse"
        } else {
            "target2"
        };
        let start = date!(2025 - 01 - 15);
        let end = date!(2027 - 01 - 15);
        let sched = Schedule::builder(start, end)?
            .frequency(if idx.is_multiple_of(3) {
                Tenor::quarterly()
            } else {
                Tenor::semi_annual()
            })
            .stub_rule(StubKind::None)
            .grid(GridMode::Natural)
            .adjust_with(BusinessDayConvention::ModifiedFollowing, cal_id)
            .build()?;
        let (quote, scale, accrual, _) = &panel.tasks[idx];
        let spread = Rate::from_str(quote)?.as_decimal();
        let dc = if idx.is_multiple_of(2) {
            DayCount::Act360
        } else {
            DayCount::Act365F
        };
        let base_yf = dc.year_fraction(
            sched.get_dates()[0],
            sched.get_dates()[1],
            DayCountContext::default(),
        )?;
        assert_close(base_yf, *accrual, 1e-15, "first accrual");
        let rows = expr.eval(
            &ctx,
            &[
                &[base_yf; 64],
                &[spread; 64],
                &[*scale; 64],
                &panel.multipliers,
            ],
            64,
        )?;
        neumaier_sum(rows)
    };

    let serial: Vec<f64> = (0..128_usize)
        .map(|i| eval_task(i, false).expect("serial"))
        .collect();
    let parallel = try_map_ordered(0..128_usize, |i| eval_task(i, false)).expect("parallel");
    assert_eq!(parallel.len(), serial.len());
    for i in 0..128 {
        assert_close(
            parallel[i],
            panel.tasks[i].3,
            1e-14,
            "schedule expression sum",
        );
        assert_eq!(
            parallel[i].to_bits(),
            serial[i].to_bits(),
            "task {i} bit-exact"
        );
    }
    assert_eq!(
        content_hash(&parallel).expect("hp"),
        content_hash(&serial).expect("hs")
    );

    let serial_err = (0..128_usize)
        .map(|i| eval_task(i, true))
        .collect::<finstack_quant_core::Result<Vec<_>>>()
        .unwrap_err();
    assert!(matches!(
        serial_err,
        Error::Input(InputError::CalendarNotFound { ref requested, .. }) if requested == "missing_cal_19"
    ));
    for _ in 0..20 {
        let par_err = try_map_ordered(0..128_usize, |i| eval_task(i, true)).unwrap_err();
        assert!(matches!(
            par_err,
            Error::Input(InputError::CalendarNotFound { ref requested, .. }) if requested == "missing_cal_19"
        ));
    }
}
