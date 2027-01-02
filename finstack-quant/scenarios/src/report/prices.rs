//! Admission of linked scalar and FX transitions in an application report.

use crate::{
    AppliedShock, AppliedShockTarget, EquityDelivery, Error, LevelChange, OperationSpec, Result,
    ScenarioMarketTarget, ShockMagnitude, Warning,
};
use finstack_quant_core::market_data::scalars::{MarketScalar, MarketScalarKind};
use finstack_quant_core::money::fx::{FxMatrix, FxMatrixState, FxQuery};
use std::collections::{BTreeMap, BTreeSet};

fn inconsistent() -> Error {
    Error::Validation(
        "Price evidence conflicts with the authored operation or previous quote".into(),
    )
}

impl EquityDelivery {
    pub(crate) fn levels(&self) -> LevelChange {
        let level = |scalar: &MarketScalar| match scalar.get_kind() {
            MarketScalarKind::Unitless(x) | MarketScalarKind::EquityQuote { value: x, .. } => x,
            MarketScalarKind::Price(money) => money.amount(),
        };
        LevelChange {
            before: level(&self.before),
            after: level(&self.after),
        }
    }
}

/// The standalone checks establish the internal transition. A specification
/// additionally fixes the target sequence, percentage and policy.
pub(super) fn check_request(op: &OperationSpec, shocks: &[AppliedShock]) -> Result<()> {
    use ScenarioMarketTarget as Target;
    let matches = match op {
        OperationSpec::MarketFxPct {base,quote,pct,policy} => matches!(
            shocks, [AppliedShock {
                applies_to: AppliedShockTarget::Market {target: Target::Fx {base: from,quote: to}},
                shock: ShockMagnitude::Fx(delivery), ..
            }] if (from,to) == (base,quote) && delivery.policy == *policy && delivery.value.to_bits() == pct.to_bits()
        ),
        OperationSpec::EquityPricePct {ids,pct} => shocks.len() == ids.len() && shocks.iter().zip(ids).all(|(shock,id)| matches!(
            shock, AppliedShock {
                applies_to: AppliedShockTarget::Market {target: Target::EquityPrice {spot_id}},
                shock: ShockMagnitude::Equity(delivery), ..
            } if spot_id.as_str() == id && delivery.value.to_bits() == pct.to_bits()
        )),
        // Hierarchy selection validation binds the concrete id and scalar kind.
        OperationSpec::HierarchyEquityPricePct {pct,..} => matches!(
            shocks, [AppliedShock {shock: ShockMagnitude::Equity(delivery),..}] if delivery.value.to_bits() == pct.to_bits()
        ),
        _ => !shocks.iter().any(|shock| matches!(
            shock.shock, ShockMagnitude::Equity(_) | ShockMagnitude::Fx(_)
        )),
    };
    if matches { Ok(()) } else { Err(inconsistent()) }
}

#[derive(Default)]
pub(super) struct PriceHistory<'a> {
    equity: BTreeMap<&'a str, &'a MarketScalar>,
    fx: Option<&'a FxMatrixState>,
}

impl<'a> PriceHistory<'a> {
    pub(super) fn check(
        &mut self,
        shocks: &'a [AppliedShock],
        expected_warnings: &mut Vec<Warning>,
    ) -> Result<()> {
        use ScenarioMarketTarget as Target;
        let mut ids = BTreeSet::new();
        for shock in shocks {
            match (&shock.applies_to, &shock.shock) {
                (
                    AppliedShockTarget::Market {
                        target: Target::Fx { base, quote },
                    },
                    ShockMagnitude::Fx(delivery),
                ) => {
                    if shocks.len() != 1
                        || self
                            .fx
                            .is_some_and(|state| state != delivery.before_state.as_ref())
                    {
                        return Err(inconsistent());
                    }
                    let baseline = FxMatrix::from_state(&delivery.before_state)?;
                    let query = FxQuery::new(*base, *quote, delivery.on, delivery.policy);
                    let (_, expected, warnings) =
                        crate::adapters::fx::deliver(&baseline, query, delivery.value)?;
                    if *delivery != expected {
                        return Err(inconsistent());
                    }
                    self.fx = Some(&delivery.after_state);
                    expected_warnings.extend(warnings);
                }
                (
                    AppliedShockTarget::Market {
                        target: Target::EquityPrice { spot_id },
                    },
                    ShockMagnitude::Equity(delivery),
                ) => {
                    let key = spot_id.as_str();
                    if !ids.insert(key)
                        || self
                            .equity
                            .insert(key, &delivery.after)
                            .is_some_and(|previous| previous != &delivery.before)
                        || *delivery
                            != EquityDelivery::checked(key, &delivery.before, delivery.value)?
                        || !matches!(&shocks[0].shock, ShockMagnitude::Equity(first) if first.value.to_bits() == delivery.value.to_bits())
                    {
                        return Err(inconsistent());
                    }
                }
                _ => {}
            }
        }
        if !ids.is_empty() && ids.len() != shocks.len() {
            return Err(inconsistent());
        }
        Ok(())
    }
}
