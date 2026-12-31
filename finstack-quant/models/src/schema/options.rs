//! One-year call inputs and the corresponding closed-form outputs.

use crate::closed_form::{
    self, AsianPriceParams, AsianProjection, OptionCalculation, OptionModel, OptionSolve,
};
use crate::monte_carlo::payoff::asian::AveragingMethod;
use crate::types::{ExerciseStyle, OptionMarketParams, OptionType};
use finstack_quant_core::schema::example;
use finstack_quant_core::{Error, Result};
use serde_json::Value;

pub(super) fn lookback_price_params() -> Result<Vec<Value>> {
    example(&closed_form::LookbackPriceParams {
        spot: 100.,
        strike: None,
        extremum: 95.,
        carry: 0.03,
        discount: 0.96,
        time: 1.,
        volatility: 0.2,
        option_type: OptionType::Call,
    })
}
pub(super) fn quanto_price_params() -> Result<Vec<Value>> {
    example(&closed_form::QuantoPriceParams {
        spot: 100.,
        strike: 100.,
        foreign_log_carry: 0.03,
        payment_df: 0.96,
        time: 1.,
        volatility: 0.2,
        fx_volatility: 0.1,
        correlation: 0.3,
        option_type: OptionType::Call,
    })
}

fn market() -> OptionMarketParams {
    OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.04,
        volatility: 0.20,
        time_to_expiry: 1.0,
        dividend_yield: 0.01,
        option_type: OptionType::Call,
    }
}

fn request() -> OptionCalculation {
    let m = market();
    OptionCalculation {
        model: OptionModel::BlackScholes {
            spot: m.spot,
            strike: m.strike,
            rate: m.rate,
            div_yield: m.dividend_yield,
            expiry: m.time_to_expiry,
            is_call: m.option_type == OptionType::Call,
        },
        solve: OptionSolve::Price { vol: m.volatility },
    }
}

pub(super) fn option_market_params() -> Result<Vec<Value>> {
    example(&market())
}

pub(super) fn option_contract_params() -> Result<Vec<Value>> {
    example(&market().contract())
}

pub(super) fn option_type() -> Result<Vec<Value>> {
    example(&OptionType::Call)
}

pub(super) fn exercise_style() -> Result<Vec<Value>> {
    example(&ExerciseStyle::European)
}

pub(super) fn option_calculation() -> Result<Vec<Value>> {
    example(&request())
}

pub(super) fn option_calculation_result() -> Result<Vec<Value>> {
    example(&closed_form::option_calculation(&request())?)
}

pub(super) fn bs_greeks() -> Result<Vec<Value>> {
    let greeks = closed_form::bs_greeks(&market())?
        .ok_or_else(|| Error::Internal("missing Black-Scholes example Greeks".into()))?;
    example(&greeks)
}

fn hedge() -> Result<closed_form::DeltaHedgeLedger> {
    use time::macros::date;
    closed_form::delta_hedge(
        &market(),
        -1.0,
        date!(2025 - 01 - 15),
        &[(date!(2025 - 01 - 16), 100.5)],
    )
}

pub(super) fn delta_hedge_ledger() -> Result<Vec<Value>> {
    example(&hedge()?)
}

pub(super) fn delta_hedge_row() -> Result<Vec<Value>> {
    example(&hedge()?.rows[1])
}

pub(super) fn forward_greeks() -> Result<Vec<Value>> {
    let m = market();
    let greeks = closed_form::black76_greeks(
        103.0,
        m.strike,
        m.volatility,
        m.time_to_expiry,
        m.option_type,
    )?
    .ok_or_else(|| Error::Internal("missing Black-76 example Greeks".into()))?;
    example(&greeks)
}

pub(super) fn asian_price_params() -> Result<Vec<Value>> {
    example(&AsianPriceParams {
        strike: 100.0,
        option_type: OptionType::Call,
        averaging: AveragingMethod::Arithmetic,
        volatility: 0.20,
        payment_time: 1.0,
        payment_df: 0.96,
        observed_fixings: vec![99.0],
        projected_fixings: vec![AsianProjection {
            time: 1.0,
            forward: 103.0,
        }],
    })
}
