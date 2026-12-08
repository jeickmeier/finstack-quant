//! SIMM sign and percentage-unit adapters.

use finstack_quant_core::{currency::Currency, market_data::context::MarketContext, money::Money};
use finstack_quant_margin::Marginable;
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::equity::equity_trs::EquityTotalReturnSwap;
use finstack_quant_valuations::instruments::fixed_income::fi_trs::FiIndexTotalReturnSwap;
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;

#[test]
fn equity_delta_is_one_percent_of_the_directional_trade_exposure() {
    let mut instrument = EquityTotalReturnSwap::example().expect("equity TRS");
    instrument.notional = Money::from((1_000_000_i64, Currency::USD));
    instrument.side = PayReceive::Receive;
    let as_of = instrument.schedule.start;
    let market = MarketContext::new();
    let long = instrument
        .simm_sensitivities(&market, as_of)
        .expect("long sensitivity");
    assert_eq!(long.total_equity_delta(), 10_000.0);
    instrument.side = PayReceive::Pay;
    let short = instrument
        .simm_sensitivities(&market, as_of)
        .expect("short sensitivity");
    assert_eq!(short.total_equity_delta(), -10_000.0);
}

/// Without its curves a swap has no SIMM IR delta: there is no
/// duration-proxy fallback (audit F3-4), so margin degrades the position.
/// Payer/receiver signs on a real market are pinned in the rates crate.
#[test]
fn swap_simm_without_curves_is_an_error() {
    let swap = InterestRateSwap::example().expect("IRS");
    assert!(
        swap.simm_sensitivities(&MarketContext::new(), swap.fixed_leg.start)
            .is_err()
    );
}

#[test]
fn fi_index_margin_requires_the_same_duration_as_its_risk_metric() {
    let mut instrument = FiIndexTotalReturnSwap::example().expect("FI TRS");
    instrument.underlying.duration_id = None;
    assert!(
        instrument
            .simm_sensitivities(&MarketContext::new(), instrument.schedule.start)
            .is_err()
    );
}
