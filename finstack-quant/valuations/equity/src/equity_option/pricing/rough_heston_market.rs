//! Shared scoped rough-Heston parameter lookup.
//!
//! Both `RoughHestonFourier` and `MonteCarloRoughHeston` pricers source their
//! coherent parameter block keyed by `(RoughHeston, underlying)` from
//! `MarketContext`.

use finstack_quant_core::market_data::context::{
    MarketContext, StochasticVolModelKind, StochasticVolParameters,
};

/// Bundle of rough-Heston parameters resolved from a market context.
#[derive(Debug, Clone, Copy)]
pub struct RoughHestonScalars {
    /// Initial variance.
    pub v0: f64,
    /// Mean reversion speed of variance.
    pub kappa: f64,
    /// Long-run variance level.
    pub theta: f64,
    /// Vol-of-vol.
    pub vol_of_vol: f64,
    /// Spot/variance correlation.
    pub rho: f64,
    /// Hurst exponent.
    pub hurst: f64,
}

impl RoughHestonScalars {
    /// Resolve the scoped rough-Heston parameter block for `underlying`.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context holding scoped stochastic-volatility blocks.
    /// * `underlying` - Underlying identifier scoping the rough-Heston block.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` when no rough-Heston block is installed
    /// for `underlying`.
    pub fn from_market_strict(
        market: &MarketContext,
        underlying: &str,
    ) -> finstack_quant_core::Result<Self> {
        let model =
            market.get_stochastic_vol_model(StochasticVolModelKind::RoughHeston, underlying)?;
        let StochasticVolParameters::RoughHeston {
            v0,
            kappa,
            theta,
            vol_of_vol,
            rho,
            hurst,
        } = model.parameters
        else {
            return Err(finstack_quant_core::Error::Validation(format!(
                "stochastic volatility block for '{underlying}' is not rough Heston"
            )));
        };
        Ok(Self {
            v0,
            kappa,
            theta,
            vol_of_vol,
            rho,
            hurst,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::StochasticVolModel;
    use time::macros::date;

    #[test]
    fn from_market_strict_errors_when_scoped_block_is_missing() {
        let err = RoughHestonScalars::from_market_strict(&MarketContext::new(), "SPX")
            .expect_err("strict resolver must reject missing rough-Heston block");
        let msg = err.to_string();
        assert!(
            msg.contains("rough_heston") && msg.contains("SPX"),
            "unexpected error message: {msg}"
        );
    }

    #[test]
    fn from_market_strict_isolates_distinct_underliers() {
        let as_of = date!(2025 - 01 - 01);
        let market = MarketContext::new()
            .insert_stochastic_vol_model(StochasticVolModel {
                underlying: "SPX".into(),
                base_date: as_of,
                day_count: DayCount::Act365F,
                parameters: StochasticVolParameters::RoughHeston {
                    v0: 0.05,
                    kappa: 1.5,
                    theta: 0.06,
                    vol_of_vol: 0.4,
                    rho: -0.5,
                    hurst: 0.08,
                },
            })
            .expect("SPX block")
            .insert_stochastic_vol_model(StochasticVolModel {
                underlying: "NDX".into(),
                base_date: as_of,
                day_count: DayCount::Act365F,
                parameters: StochasticVolParameters::RoughHeston {
                    v0: 0.08,
                    kappa: 2.0,
                    theta: 0.09,
                    vol_of_vol: 0.5,
                    rho: -0.7,
                    hurst: 0.12,
                },
            })
            .expect("NDX block");

        let spx = RoughHestonScalars::from_market_strict(&market, "SPX").expect("SPX");
        let ndx = RoughHestonScalars::from_market_strict(&market, "NDX").expect("NDX");
        assert_eq!(spx.v0, 0.05);
        assert_eq!(spx.hurst, 0.08);
        assert_eq!(ndx.v0, 0.08);
        assert_eq!(ndx.hurst, 0.12);
    }
}
