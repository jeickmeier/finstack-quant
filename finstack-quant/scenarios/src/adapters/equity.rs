//! Equity price shock adapter.

use super::effect::ScenarioEffect;
use crate::context::ExecutionContext;
use crate::error::{Error, Result};
use crate::{EquityDelivery, ShockUnit};
use finstack_quant_core::market_data::bumps::{BumpSpec, Bumpable};
use finstack_quant_core::market_data::fixings::FIXING_PREFIX;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::types::CurveId;

impl EquityDelivery {
    pub(crate) fn checked(id: &str, before: &MarketScalar, pct: f64) -> Result<Self> {
        if id.is_empty() || id.trim() != id {
            return Err(Error::Validation("Invalid equity quote identifier".into()));
        }
        if id.starts_with(FIXING_PREFIX) {
            return Err(Error::Validation(format!(
                "Cannot shock historical fixing '{id}'"
            )));
        }
        if before.get_price_currency().is_none() {
            return Err(Error::Validation(format!(
                "'{id}' is not a qualified per-share equity price"
            )));
        }
        if before
            .get_price()
            .is_some_and(|price| price.amount_decimal().is_sign_negative())
        {
            return Err(Error::Validation(format!("negative equity spot '{id}'")));
        }
        let factor = (100.0 + pct) / 100.0;
        if !factor.is_finite() || factor < 0.0 || (pct > -100.0 && factor == 0.0) {
            return Err(Error::Validation("invalid equity price factor".into()));
        }
        let after = before.apply_bump(BumpSpec::multiplier(factor))?;
        Ok(Self {
            value: pct,
            unit: ShockUnit::Percent,
            before: before.clone(),
            after,
        })
    }
}

/// Stage every target in authored order before publishing any replacement.
pub(crate) fn equity_pct_effects(
    ids: &[String],
    pct: f64,
    ctx: &ExecutionContext,
) -> Result<Vec<ScenarioEffect>> {
    ids.iter()
        .map(|id| {
            let current = ctx
                .market
                .get_price(id)
                .map_err(|error| match error.kind() {
                    finstack_quant_core::ErrorKind::NotFound => {
                        Error::MarketDataNotFound { id: id.clone() }
                    }
                    _ => Error::Core(error),
                })?;
            Ok(ScenarioEffect::PriceBump {
                id: CurveId::from(id.as_str()),
                delivery: EquityDelivery::checked(id, current, pct)?,
            })
        })
        .collect()
}
