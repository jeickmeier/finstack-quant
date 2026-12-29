//! Black-Karasinski short-rate tree reached through bond pricing overrides.
//!
//! The Black-Derman-Toy numbers pinned here were captured before
//! Black-Karasinski became a selectable model, so they also guard the
//! binomial BDT path against drift.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::{Bond, CallPut, CallPutSchedule};
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 01);
const TREE_STEPS: usize = 200;
const SIGMA: f64 = 0.20;

fn market() -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .knots([(0.0, 1.0), (7.0, 0.82)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// 7Y 5% bond callable at `call_price_pct` on 2028-01-01, priced on the
/// rates-only tree selected by `model_config`.
fn callable_bond(call_price_pct: f64, model_config: serde_json::Value) -> Bond {
    let mut bond = Bond::fixed(
        "BK-CALLABLE",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        AS_OF,
        date!(2032 - 01 - 01),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("bond");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 01 - 01),
            end: date!(2028 - 01 - 01),
            price_pct_of_par: call_price_pct,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides = serde_json::from_value(serde_json::json!({
        "market_quotes": { "quoted_clean_price_pct": 103.0 },
        "model_config": model_config,
    }))
    .expect("pricing overrides should deserialize");
    bond
}

fn bdt_config() -> serde_json::Value {
    bdt_config_with_steps(TREE_STEPS)
}

fn bdt_config_with_steps(tree_steps: usize) -> serde_json::Value {
    serde_json::json!({
        "tree_steps": tree_steps,
        "tree_model": "black_derman_toy",
        "bdt_sigma": SIGMA,
    })
}

fn bk_config(kappa: f64) -> serde_json::Value {
    bk_config_with_steps(kappa, TREE_STEPS)
}

fn bk_config_with_steps(kappa: f64, tree_steps: usize) -> serde_json::Value {
    serde_json::json!({
        "tree_steps": tree_steps,
        "tree_model": "black_karasinski",
        "bk_sigma": SIGMA,
        "bk_mean_reversion": kappa,
    })
}

/// Model price at zero OAS and the OAS (decimal) implied by the 103 clean quote.
fn price_and_oas(bond: &Bond) -> (f64, f64) {
    let market = market();
    let mut unquoted = bond.clone();
    unquoted.instrument_pricing_overrides.market_quotes = Default::default();
    let price = unquoted.value(&market, AS_OF).expect("tree price").amount();
    let oas = bond
        .price_with_metrics(&market, AS_OF, &[MetricId::Oas], PricingOptions::default())
        .expect("OAS")
        .get_measures()["oas"];
    (price, oas)
}

#[test]
fn bdt_callable_price_and_oas_are_unchanged() {
    let mut config = bdt_config();
    config["oas_quote_compounding"] = "continuous".into();
    let (price, oas) = price_and_oas(&callable_bond(100.0, config));
    // The Saturday 2028-01-01 call settles Monday 2028-01-03 at USD 1,000,000,
    // beside that day's coupon. Independent BDT lattice whose step count comes
    // from the same alignment search run on the settlement date: 233 steps
    // valued Jan 1, 366 valued Jan 2 for the T+1 quote
    // (bdt_bk200_settle_reference.py). The price stays below
    // USD 1,061,102.25, the holder's value if every path is called.
    assert!((price - 1_060_122.288_185_007_2).abs() < 1e-6, "{price}");
    assert!((oas - 0.009_404_135_382_120_336).abs() < 1e-10, "{oas}");
}

/// As κ → 0 the trinomial Black-Karasinski lattice tends to the binomial
/// Black-Derman-Toy one. The trinomial-versus-binomial discretization residual
/// left at small κ shrinks with the step count, so this test prices on
/// `CONVERGENCE_STEPS` nominal steps (the exercise-alignment search then picks
/// the final count) to keep that residual below the gaps it compares.
/// Measured at σ = 20%:
///
/// | κ | price − BDT (relative) | OAS − BDT |
/// |---|------------------------|-----------|
/// | 1e-2 | 1.40e-4 | 0.907 bp |
/// | 1e-3 | 1.28e-5 | 0.090 bp |
/// | 1e-4 | 7.97e-7 | 0.006 bp |
///
/// The bounds below are those of the 200-step version of this test, which
/// measured 2.45e-6 and 0.012 bp at κ = 1e-4.
#[test]
fn black_karasinski_callable_converges_to_bdt_as_mean_reversion_vanishes() {
    const CONVERGENCE_STEPS: usize = 800;
    let (bdt_price, bdt_oas) = price_and_oas(&callable_bond(
        100.0,
        bdt_config_with_steps(CONVERGENCE_STEPS),
    ));

    let gaps: Vec<(f64, f64)> = [1e-2, 1e-3, 1e-4]
        .into_iter()
        .map(|kappa| {
            let (price, oas) = price_and_oas(&callable_bond(
                100.0,
                bk_config_with_steps(kappa, CONVERGENCE_STEPS),
            ));
            (
                ((price - bdt_price) / bdt_price).abs(),
                ((oas - bdt_oas) * 1e4).abs(),
            )
        })
        .collect();
    for pair in gaps.windows(2) {
        assert!(
            pair[1].0 < pair[0].0 && pair[1].1 < pair[0].1,
            "price and OAS gaps to BDT must shrink with κ: {gaps:?}"
        );
    }
    let (price_gap, oas_gap_bp) = gaps[2];
    assert!(
        price_gap < 5e-6,
        "κ = 1e-4 relative price gap to BDT: {price_gap:e}"
    );
    assert!(
        oas_gap_bp < 0.025,
        "κ = 1e-4 OAS gap to BDT: {oas_gap_bp} bp"
    );
}

/// Mean reversion narrows the long-horizon rate distribution, so the issuer
/// call is worth less and the callable bond more than under BDT.
#[test]
fn black_karasinski_mean_reversion_cheapens_the_issuer_call() {
    let (bdt_price, bdt_oas) = price_and_oas(&callable_bond(100.0, bdt_config()));
    let (slow_price, slow_oas) = price_and_oas(&callable_bond(100.0, bk_config(0.03)));
    let (fast_price, fast_oas) = price_and_oas(&callable_bond(100.0, bk_config(0.10)));

    assert!(
        bdt_price < slow_price && slow_price < fast_price,
        "callable price must rise with κ: bdt={bdt_price}, κ=0.03 {slow_price}, κ=0.10 {fast_price}"
    );
    assert!(
        bdt_oas < slow_oas && slow_oas < fast_oas,
        "OAS at a fixed quote must rise with κ: bdt={bdt_oas}, κ=0.03 {slow_oas}, κ=0.10 {fast_oas}"
    );
}

/// With the call struck far out of reach the tree value is the calibrated
/// lattice's own discounting of the fixed cashflows, so it must equal the
/// discount-curve PV. The lattice is calibrated to 0.1 bp per step; the
/// measured difference is below 1e-6 on a 1.135M PV.
#[test]
fn black_karasinski_tree_reprices_the_discount_curve() {
    let mut straight = callable_bond(100.0, bdt_config());
    straight.call_put = None;
    straight.instrument_pricing_overrides = Default::default();
    let discounted = straight
        .value(&market(), AS_OF)
        .expect("straight PV")
        .amount();

    for kappa in [1e-3, 0.03, 0.10] {
        let (tree_price, _) = price_and_oas(&callable_bond(1000.0, bk_config(kappa)));
        let rel = ((tree_price - discounted) / discounted).abs();
        assert!(
            rel < 1e-9,
            "κ={kappa}: tree={tree_price}, discounted={discounted}, rel={rel:e}"
        );
    }
}

/// Both Black-Karasinski inputs are required, and a mean reversion of zero is
/// Black-Derman-Toy, not Black-Karasinski.
#[test]
fn black_karasinski_pricing_rejects_incomplete_inputs() {
    let market = market();
    for (model_config, expected) in [
        (
            serde_json::json!({ "tree_model": "black_karasinski", "bk_mean_reversion": 0.03 }),
            "model_config.bk_sigma",
        ),
        (
            serde_json::json!({ "tree_model": "black_karasinski", "bk_sigma": SIGMA }),
            "model_config.bk_mean_reversion",
        ),
        (
            serde_json::json!({
                "tree_model": "black_karasinski",
                "bk_sigma": SIGMA,
                "bk_mean_reversion": 0.0
            }),
            "model_config.bk_mean_reversion",
        ),
        (
            serde_json::json!({
                "tree_model": "black_derman_toy",
                "bdt_sigma": SIGMA,
                "bk_mean_reversion": 0.03
            }),
            "model_config.bk_mean_reversion but selects the black_derman_toy tree",
        ),
    ] {
        let mut bond = callable_bond(100.0, model_config);
        bond.instrument_pricing_overrides.market_quotes = Default::default();
        let error = bond
            .value(&market, AS_OF)
            .expect_err("incomplete Black-Karasinski inputs must not price");
        assert!(error.to_string().contains(expected), "{error}");
    }
}

/// Vega bumps `bk_sigma` alone (the mean reversion override stays in place);
/// more rate volatility makes the issuer call dearer to the holder.
#[test]
fn black_karasinski_callable_vega_is_negative_for_the_holder() {
    let vega = callable_bond(100.0, bk_config(0.03))
        .price_with_metrics(
            &market(),
            AS_OF,
            &[MetricId::Oas, MetricId::EmbeddedOptionVega],
            PricingOptions::default(),
        )
        .expect("Black-Karasinski OAS and vega")
        .get_measures()["embedded_option_vega"];
    assert!(vega.is_finite() && vega < 0.0, "vega={vega}");
}
