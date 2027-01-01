//! Exact public factor-engine records for scalar and series generic bump paths.

#[path = "../../../valuations/tests/performance/context_bump_fixture.rs"]
mod fixture;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, PriceId};
use finstack_quant_factor::{
    BumpSizeConfig, FactorDefinition, FactorId, FactorType, MarketMapping,
};
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::sensitivity::compute_factor_sensitivities;
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::equity::variance_swap::VarianceSwap;
use serde_json::{Value, json};
use std::sync::Arc;
use time::Duration;

fn bits(value: f64) -> String {
    assert!(value.is_finite());
    format!("{:016x}", value.to_bits())
}

fn factor(target: &str) -> FactorDefinition {
    FactorDefinition {
        id: FactorId::new("CCM-EQUITY-PCT"),
        factor_type: FactorType::Equity,
        market_mapping: MarketMapping::EquitySpot {
            tickers: vec![target.into()],
        },
        description: None,
    }
}

fn bump_config() -> BumpSizeConfig {
    BumpSizeConfig {
        rates_bp: Some(1.0),
        credit_bp: Some(1.0),
        equity_pct: Some(1.0),
        fx_pct: Some(1.0),
        vol_points: Some(1.0),
        overrides: Default::default(),
    }
}

fn single_position_portfolio(id: &str, instrument: Arc<dyn Instrument>) -> Portfolio {
    let inst_id = instrument.id().to_owned();
    Portfolio::builder("ccm")
        .base_currency(Currency::USD)
        .as_of(fixture::as_of())
        .entity(Entity::new("e"))
        .position(Position::new(id, "e", inst_id, instrument, 1.0, PositionUnit::Units).unwrap())
        .build()
        .unwrap()
}

fn equity_record(unrelated: usize) -> Value {
    let market = fixture::market(unrelated);
    let portfolio = single_position_portfolio("CCM-POS", Arc::new(fixture::option()));
    let matrix = compute_factor_sensitivities(
        &portfolio,
        &[factor("SPX-SPOT")],
        &market,
        fixture::as_of(),
        Some(bump_config()),
    )
    .expect("generic scalar consumer");
    assert_eq!(matrix.n_positions(), 1);
    assert_eq!(matrix.n_factors(), 1);
    let delta = matrix.delta(0, 0).expect("one delta");
    let (reference, _) = fixture::REFERENCE_GREEKS;
    assert!(delta.is_finite());
    assert!((delta - reference).abs() <= 1e-9 * reference.abs().max(1.0));
    json!({
        "case_id": format!("context_bump_consumer/equity_delta_engine/curves_{unrelated}"),
        "role": "generic_money_scalar_consumer", "unrelated_curve_count": unrelated, "total_curve_count": unrelated+1,
        "factor_type": "equity", "factor_units": "percent", "factor_bump": bits(1.0),
        "resolved_multiplier_up": bits(1.01), "resolved_multiplier_down": bits(0.99),
        "target_id": "SPX-SPOT", "position_ids": matrix.position_ids(),
        "factor_ids": matrix.factor_ids().iter().map(|id| id.as_str()).collect::<Vec<_>>(),
        "delta_bits": [bits(delta)], "reference_delta_bits": bits(reference), "currency": "USD", "position_weight": bits(1.0),
        "reference_bound": "1e-9*max(1,abs(reference))", "candidate_comparison_bound": "exact full bits and axes",
    })
}

fn series_record() -> Value {
    let mut market = fixture::market(8);
    let mut swap = VarianceSwap::example().expect("variance swap example");
    swap.id = finstack_quant_core::types::InstrumentId::new("CCM-SERIES-CONTROL");
    swap.spot_id = PriceId::new("SPX-SPOT");
    swap.close_series_id = Some("SPX-CLOSE".into());
    swap.vol_surface_id = CurveId::new("CCM-EQ-VOL");
    swap.div_yield_id = Some(PriceId::new("CCM-DIV"));
    swap.discount_curve_id = CurveId::new("CCM-USD-OIS");
    swap.start_date = fixture::as_of() - Duration::days(31);
    swap.maturity = fixture::as_of() + Duration::days(30);
    swap.settlement_date = swap.maturity;
    swap.publication.as_of = fixture::as_of();
    swap.observation_calendar_id = "weekends_only".into();
    swap.notional = Money::new(1000.0, Currency::USD).expect("variance notional");
    // Future variance uses the explicit 20% CCM-EQ-VOL surface.
    // Column zero supplies daily closes and an indicative forward path of
    // the same shape. The last two columns are independent +/-1% targets for
    // the indicative quotes alone. Published closes are immutable.
    let prices: [[f64; 3]; 32] = [
        [100.0, 101.0, 99.0],
        [100.26865442792976, 101.27134097220906, 99.26596788365046],
        [100.38258949760919, 101.38641539258528, 99.3787636026331],
        [100.32876324640367, 101.3320508788677, 99.32547561393963],
        [100.24894886529307, 101.251438353946, 99.24645937664015],
        [100.30869061631158, 101.3117775224747, 99.30560371014846],
        [100.5455999049059, 101.55105590395496, 99.54014390585684],
        [100.83486302519617, 101.84321165544813, 99.82651439494421],
        [101.00286699033842, 102.01289566024181, 99.99283832043503],
        [100.9872653207483, 101.99713797395579, 99.97739266754083],
        [100.89517875063024, 101.90413053813654, 99.88622696312393],
        [100.90406415378443, 101.91310479532228, 99.89502351224658],
        [101.09867702676085, 102.10966379702846, 100.08769025649325],
        [101.39365548942627, 102.40759204432052, 100.37971893453201],
        [101.61095973147624, 102.62706932879101, 100.59485013416148],
        [101.64341548830456, 102.6598496431876, 100.62698133342151],
        [101.55437601867928, 102.56991977886607, 100.53883225849249],
        [101.51914394617856, 102.53433538564035, 100.50395250671677],
        [101.66348694450882, 102.6801218139539, 100.64685207506373],
        [101.94871986133698, 102.96820705995036, 100.9292326627236],
        [102.20658176110436, 103.22864757871541, 101.18451594349331],
        [102.29323045065799, 103.31616275516457, 101.2702981461514],
        [102.2225688238801, 103.2447945121189, 101.20034313564129],
        [102.15361861712304, 103.17515480329428, 101.13208243095181],
        [102.24368465642202, 103.26612150298624, 101.2212478098578],
        [102.50437519409141, 103.52941894603232, 101.4793314421505],
        [102.79074326322038, 103.81865069585258, 101.76283583058817],
        [102.93347830087065, 103.96281308387935, 101.90414351786194],
        [102.89530320836595, 103.92425624044961, 101.86635017628228],
        [102.80591787274629, 103.83397705147375, 101.77785869401883],
        [102.84203011683113, 103.87045041799944, 101.81360981566282],
        [103.06523226201072, 104.09588458463084, 102.03457993939061],
    ];
    let observations: Vec<_> = (0_i64..)
        .zip(prices)
        .map(|(day, row)| (swap.start_date + Duration::days(day), row[0]))
        .collect();
    market.insert_series_mut(
        ScalarTimeSeries::new(
            "SPX-CLOSE",
            observations.clone(),
            Some(Currency::USD),
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("realized closes")
        .with_authority(swap.publication.authority())
        .unwrap(),
    );
    let indicative: Vec<_> = (1_i64..)
        .zip(prices)
        .map(|(day, row)| (fixture::as_of() + Duration::days(day), row[0]))
        .collect();
    market.insert_series_mut(
        ScalarTimeSeries::new(
            "SPX-INDICATIVE",
            indicative.clone(),
            Some(Currency::USD),
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("indicative quotes"),
    );
    assert!(market.get_price("SPX-CLOSE").is_err());
    assert!(market.curve("SPX-CLOSE").is_none());
    assert!(market.get_surface("SPX-CLOSE").is_err());
    let dependencies = swap.market_dependencies().expect("variance dependencies");
    assert!(dependencies.series_ids.iter().any(|id| id == "SPX-CLOSE"));
    let used_closes = swap
        .get_historical_prices(&market, fixture::as_of())
        .expect("exact dated history");
    assert_eq!(used_closes.len(), 23);
    let portfolio = single_position_portfolio("CCM-SERIES-POS", Arc::new(swap.clone()));
    let rejected = compute_factor_sensitivities(
        &portfolio,
        &[factor("SPX-CLOSE")],
        &market,
        fixture::as_of(),
        Some(bump_config()),
    )
    .expect_err("official fixings must never be shocked by the factor engine");
    assert!(matches!(
        rejected,
        finstack_quant_portfolio::Error::Core(finstack_quant_core::Error::Input(
            finstack_quant_core::InputError::UnsupportedBump { reason }
        ))
            if reason.contains("SPX-CLOSE")
    ));
    let matrix = compute_factor_sensitivities(
        &portfolio,
        &[factor("SPX-INDICATIVE")],
        &market,
        fixture::as_of(),
        Some(bump_config()),
    )
    .expect("series-only factor consumer");
    let delta = matrix.delta(0, 0).expect("one series sensitivity");
    let base = swap
        .value_raw(&market, fixture::as_of())
        .expect("variance base price");
    // Independent Black values from erfc on the forward-split refinement of
    // 80/100/120 and 64 trapezoids on each flat-volatility wing.
    // 22 observed weekends_only log returns annualized at 252 and 22 pending
    // intervals including the move from 103.06523226201072 to live 100.
    // Spot, rate (5%), yield (2%) and volatility (20%) are held fixed.
    // A separately published Dec 17 correction to 114 changes two returns.
    // 1e-8 USD covers tail quadrature and normal-CDF roundoff.
    const BASE_USD: f64 = -15.150737136660302;
    assert!((base - BASE_USD).abs() < 1e-8, "base {base}");
    let mut revised = swap.clone();
    revised.publication.version = "revised".into();
    let mut shock = market.clone();
    let mut shocked = observations;
    shocked[16] = (time::macros::date!(2024 - 12 - 17), 114.);
    shock.insert_series_mut(
        ScalarTimeSeries::new(
            "SPX-CLOSE",
            shocked,
            Some(Currency::USD),
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .unwrap()
        .with_authority(revised.publication.authority())
        .unwrap(),
    );
    assert!(swap.value(&shock, fixture::as_of()).is_err());
    let shock_pv = revised.value(&shock, fixture::as_of()).unwrap();
    assert!(
        (shock_pv.amount() - 136.60529614352163).abs() < 1e-8,
        "{shock_pv:?}"
    );
    let mut endpoints = Vec::new();
    for (multiplier, column) in [(1.01, 1), (0.99, 2)] {
        let endpoint = market
            .bump([MarketDataTarget::Series(CurveId::new("SPX-INDICATIVE"))
                .into_bump(BumpSpec::multiplier(multiplier))])
            .expect("indicative series endpoint");
        let closes = swap
            .get_historical_prices(&endpoint, fixture::as_of())
            .expect("endpoint dated closes");
        assert_eq!(closes, used_closes);
        let series = endpoint
            .get_series("SPX-INDICATIVE")
            .expect("bumped series");
        let mut indicative_bits = Vec::new();
        for ((date, _), prices) in indicative.iter().zip(prices) {
            let actual = series.get_value_exact(*date).expect("bumped quote");
            assert_eq!(actual.to_bits(), prices[column].to_bits());
            indicative_bits.push(bits(actual));
        }
        let raw_price = swap
            .value_raw(&endpoint, fixture::as_of())
            .expect("endpoint variance price");
        let (currency_price, currency) = swap
            .value_raw_with_currency(&endpoint, fixture::as_of())
            .expect("currency-aware endpoint variance price");
        assert_eq!(currency, Currency::USD);
        assert_eq!(raw_price.to_bits(), currency_price.to_bits());
        let portfolio_money = swap
            .value(&endpoint, fixture::as_of())
            .expect("public USD endpoint value");
        assert_eq!(portfolio_money.currency(), Currency::USD);
        let portfolio_price = portfolio_money.amount();
        // An indicative quote has no role in either published returns
        // or the live spot carried into the first pending interval.
        assert!((raw_price - BASE_USD).abs() < 1e-8);
        assert!((portfolio_price - BASE_USD).abs() < 1e-8);
        endpoints.push(json!({
            "multiplier_bits": bits(multiplier),
            "indicative_bits": indicative_bits,
            "used_close_bits": closes.into_iter().map(bits).collect::<Vec<_>>(),
            "raw_pv_bits": bits(raw_price),
            "currency_aware_raw_pv_bits": bits(currency_price),
            "portfolio_currency_view_decimal_mantissa": portfolio_money.amount_decimal().mantissa().to_string(),
            "portfolio_currency_view_decimal_scale": portfolio_money.amount_decimal().scale(),
            "portfolio_currency_view_pv_bits": bits(portfolio_price),
            "currency": "USD",
        }));
    }
    assert_eq!(delta, 0.0, "indicative series is not a pricing input");
    json!({
        "case_id": "context_bump_consumer/variance_series_invariance/curves_8", "role": "indicative_series_control",
        "target_id": "SPX-INDICATIVE", "spot_id": "SPX-SPOT", "factor_bump_percent": bits(1.0),
        "full_series": indicative.iter().map(|(date,value)| json!({"date":date.to_string(),"value_bits":bits(*value)})).collect::<Vec<_>>(),
        "used_close_count": used_closes.len(), "used_close_bits": used_closes.into_iter().map(bits).collect::<Vec<_>>(),
        "declared_series_ids": dependencies.series_ids, "explicit_endpoint_records": endpoints,
        "endpoint_comparison_boundary": "native value_raw_with_currency and value in USD",
        "base_pv_bits": bits(base), "delta_bits": bits(delta), "currency": "USD",
        "reference_bound": "delta == 0", "candidate_comparison_bound": "exact all numeric and structural records",
    })
}

#[test]
fn context_bump_factor_consumers_match_scalar_and_series_contracts() {
    let _ = equity_record(8);
    let _ = equity_record(1024);
    let _ = series_record();
}

#[test]
#[ignore = "exports frozen CCM I1 factor-consumer references on explicit request"]
fn export_context_bump_consumer_reference() {
    let directory =
        std::env::var_os("CCM_CONSUMER_EXPORT_DIR").expect("CCM_CONSUMER_EXPORT_DIR is required");
    let directory = std::path::PathBuf::from(directory);
    std::fs::create_dir_all(&directory).expect("create export directory");
    let report = json!({"schema_version":1, "panel":"ccm_i1_factor_consumers", "records":[equity_record(1024),series_record()]});
    if let Some(reference) = std::env::var_os("CCM_FACTOR_REFERENCE_FILE") {
        let expected: Value =
            serde_json::from_slice(&std::fs::read(reference).expect("read reference"))
                .expect("parse reference");
        assert_eq!(
            report, expected,
            "I1 factor outputs/configuration must match C0 exactly"
        );
    }
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(directory.join("factor-consumer-reference.json"))
        .expect("create new panel without overwriting evidence");
    std::io::Write::write_all(
        &mut output,
        &serde_json::to_vec_pretty(&report).expect("serialize panel"),
    )
    .expect("write panel");
}
