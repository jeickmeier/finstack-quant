//! Generic FX01 calculator.
//!
//! Computes the sensitivity of any instrument's PV to a **1% relative** move
//! in its FX exposure via central finite difference.
//!
//! # Convention
//!
//! FX01 = `(PV(S + 1%) − PV(S − 1%)) / 2`, where `+ 1%` means the FX matrix
//! is bumped by `+1%` of spot via `MarketBump::FxPct`. The result is
//! "$ per 1% relative spot move", matching:
//!
//! - `core::market_data::diff::measure_fx_shift`'s output (percentage points)
//! - `finstack_quant_attribution::attribute_pnl_metrics_based`'s
//!   consumer (`fx01 × fx_shift_pct` gives the right P&L magnitude).
//!
//! When an instrument has no FX exposure (`fx_pairs` empty), FX01 is `0.0`.
//!
//! # Multi-pair instruments
//!
//! When an instrument depends on more than one FX pair, every pair is bumped
//! together by `+1%` (then `−1%`) in the same reprice. The result is the
//! joint sensitivity to a simultaneous 1% move across all pairs.

use finstack_quant_core::Result;
use finstack_quant_core::market_data::bumps::MarketBump;

use crate::metrics::{MetricCalculator, MetricContext};

/// Generic, instrument-agnostic FX01 calculator.
///
pub struct GenericFx01Calculator;

impl GenericFx01Calculator {
    /// Bump size (percentage points of spot). 1.0 means +1% of spot.
    const BUMP_PCT: f64 = 1.0;
}

impl MetricCalculator for GenericFx01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let deps = context.instrument.market_dependencies()?;
        let pairs = deps.fx_pairs;
        if pairs.is_empty() {
            return Ok(0.0);
        }

        // Rec 11 Cl. 8: reject conflicting reciprocal FX directions in one joint shock.
        for (i, pair) in pairs.iter().enumerate() {
            if pair.base != pair.quote
                && pairs[i + 1..]
                    .iter()
                    .any(|other| other.base == pair.quote && other.quote == pair.base)
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FX01 cannot apply a joint shock with conflicting reciprocal pairs {}/{} and {}/{}",
                    pair.base, pair.quote, pair.quote, pair.base
                )));
            }
        }

        let as_of = context.as_of;
        let market = std::sync::Arc::clone(&context.curves);

        let (pv_up, pv_dn) = match (
            context
                .instrument
                .with_bumped_fx_quote(Self::BUMP_PCT / 100.0, as_of),
            context
                .instrument
                .with_bumped_fx_quote(-Self::BUMP_PCT / 100.0, as_of),
        ) {
            (Some(up), Some(down)) => {
                let pv_up = context.reprice_instrument_raw(up.as_ref(), &market, as_of)?;
                let pv_dn = context.reprice_instrument_raw(down.as_ref(), &market, as_of)?;
                (pv_up, pv_dn)
            }
            (Some(_), None) | (None, Some(_)) => {
                return Err(finstack_quant_core::Error::Validation(
                    "FX01 quote override supported only one bump direction; refusing fallback to MarketBump::FxPct"
                        .into(),
                ));
            }
            (None, None) => {
                let make_bumps = |direction: f64| -> Vec<MarketBump> {
                    pairs
                        .iter()
                        .map(|pair| MarketBump::FxPct {
                            base: pair.base,
                            quote: pair.quote,
                            pct: direction * Self::BUMP_PCT,
                            as_of,
                            policy:
                                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                        })
                        .collect()
                };

                let market_up = market.bump(make_bumps(1.0))?;
                let market_dn = market.bump(make_bumps(-1.0))?;

                let pv_up = context.reprice_raw(&market_up, as_of)?;
                let pv_dn = context.reprice_raw(&market_dn, as_of)?;
                (pv_up, pv_dn)
            }
        };

        // Central finite difference. Bump size is 1% on each side, so the
        // denominator is 2 (PV per 1% relative spot move).
        let fx01 = (pv_up - pv_dn) / 2.0;
        if !pv_up.is_finite() || !pv_dn.is_finite() || !fx01.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FX01 produced non-finite result: pv_up={pv_up}, pv_dn={pv_dn}, fx01={fx01}"
            )));
        }
        Ok(fx01)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruments::{Instrument, MarketDependencies};
    use crate::pricer::InstrumentType;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::money::fx::CurrencyPair;
    use finstack_quant_core::types::Attributes;
    use std::sync::Arc;
    use time::macros::date;

    #[derive(Clone)]
    struct Fx01Stub {
        attrs: Attributes,
        pairs: Vec<CurrencyPair>,
        one_sided_override: bool,
        non_finite_value: bool,
    }

    crate::impl_empty_cashflow_provider!(
        Fx01Stub,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );

    impl Instrument for Fx01Stub {
        fn includes_valuation_date_cashflows(&self) -> bool {
            false
        }
        fn id(&self) -> &str {
            "fx01-stub"
        }
        fn key(&self) -> InstrumentType {
            InstrumentType::FxForward
        }
        fn default_model(&self) -> crate::pricer::ModelKey {
            crate::pricer::ModelKey::Discounting
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
        fn attributes(&self) -> &Attributes {
            &self.attrs
        }
        fn attributes_mut(&mut self) -> &mut Attributes {
            &mut self.attrs
        }
        fn market_dependencies(&self) -> Result<MarketDependencies> {
            let mut deps = MarketDependencies::new();
            for pair in &self.pairs {
                deps.add_fx_pair(pair.base, pair.quote);
            }
            Ok(deps)
        }
        fn with_bumped_fx_quote(
            &self,
            bump_fraction: f64,
            _as_of: Date,
        ) -> Option<Box<dyn Instrument>> {
            if self.one_sided_override && bump_fraction > 0.0 {
                return Some(Box::new(self.clone()));
            }
            if self.non_finite_value {
                return Some(Box::new(self.clone()));
            }
            None
        }
        fn base_value(&self, _: &MarketContext, _: Date) -> Result<Money> {
            Ok(Money::zero(Currency::USD))
        }
        fn base_value_raw(&self, _: &MarketContext, _: Date) -> Result<f64> {
            Ok(if self.non_finite_value {
                f64::INFINITY
            } else {
                0.0
            })
        }
        fn clone_box(&self) -> Box<dyn Instrument> {
            Box::new(self.clone())
        }
    }

    fn ctx(inst: Fx01Stub) -> MetricContext {
        let mut reg = crate::pricer::PricerRegistry::new();
        reg.replace(crate::instruments::pricing::GenericInstrumentPricer::<
            Fx01Stub,
        >::discounting(InstrumentType::FxForward));
        let mut context = MetricContext::new(
            Arc::new(inst),
            Arc::new(MarketContext::new()),
            date!(2025 - 01 - 01),
            Money::zero(Currency::USD),
            MetricContext::default_config(),
        );
        context.set_pricer_dispatch(crate::pricer::PricingDispatch::registered(
            crate::pricer::ModelKey::Discounting,
            Arc::new(reg),
        ));
        context
    }

    #[test]
    fn rejects_reciprocal_pair_conflict() {
        let mut c = ctx(Fx01Stub {
            attrs: Attributes::default(),
            pairs: vec![
                CurrencyPair::new(Currency::EUR, Currency::USD).expect("pair"),
                CurrencyPair::new(Currency::USD, Currency::EUR).expect("pair"),
            ],
            one_sided_override: false,
            non_finite_value: false,
        });
        let err = GenericFx01Calculator
            .calculate(&mut c)
            .expect_err("reciprocal pair conflict must fail");
        assert!(err.to_string().contains("reciprocal"));
    }

    #[test]
    fn rejects_one_sided_quote_override() {
        let mut c = ctx(Fx01Stub {
            attrs: Attributes::default(),
            pairs: vec![CurrencyPair::new(Currency::EUR, Currency::USD).expect("pair")],
            one_sided_override: true,
            non_finite_value: false,
        });
        let err = GenericFx01Calculator
            .calculate(&mut c)
            .expect_err("one-sided quote override must not fall back");
        assert!(err.to_string().contains("one bump direction"));
    }

    #[test]
    fn rejects_non_finite_fx01_output() {
        let mut c = ctx(Fx01Stub {
            attrs: Attributes::default(),
            pairs: vec![CurrencyPair::new(Currency::EUR, Currency::USD).expect("pair")],
            one_sided_override: false,
            non_finite_value: true,
        });
        let err = GenericFx01Calculator
            .calculate(&mut c)
            .expect_err("non-finite FX01 must fail");
        assert!(
            err.to_string().contains("finite"),
            "unexpected error: {err}"
        );
    }
}
