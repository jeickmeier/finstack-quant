//! Foreign exchange shock adapter.

use super::effect::ScenarioEffect;
use crate::context::ExecutionContext;
use crate::error::{Error, Result};
use crate::warning::Warning;
use crate::{FxCrossComparison, FxCrossOutcome, FxDelivery, ShockUnit};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::fx::{
    FxConversionPolicy, FxMatrix, FxMatrixState, FxQuery, GeneratedFxQuote,
};
use std::collections::BTreeSet;

/// Retain both supplied directions within the winning scope. A reverse pin
/// shadows a global direct quote even when they share the same authority.
fn quoted_pairs(state: &FxMatrixState, reference: FxQuery) -> BTreeSet<(Currency, Currency)> {
    let mut pairs = BTreeSet::new();
    for (provider, globals, pins) in [
        (false, &state.quotes, &state.pinned_quotes),
        (true, &state.provider_quotes, &state.provider_pinned_quotes),
    ] {
        let scope = (reference.on, reference.policy);
        let pinned = pins
            .iter()
            .filter_map(|&(from, to, on, policy, _)| ((on, policy) == scope).then_some((from, to)));
        let global = globals.iter().map(|&(from, to, _)| (from, to));
        for (scope, layer) in [
            (Some(scope), pinned.collect::<Vec<_>>()),
            (None, global.collect()),
        ] {
            let admitted: Vec<_> = layer
                .into_iter()
                .filter(|&(from, to)| {
                    !pairs.contains(&(from, to))
                        && !pairs.contains(&(to, from))
                        && state
                            .generated
                            .binary_search(&GeneratedFxQuote {
                                provider,
                                from,
                                to,
                                scope,
                            })
                            .is_err()
                })
                .collect();
            pairs.extend(admitted);
        }
    }
    pairs
}

fn compare_cross(
    bumped: &FxMatrix,
    reference: FxQuery,
    from: Currency,
    to: Currency,
    pivot: Currency,
    direct: f64,
) -> FxCrossOutcome {
    let leg = |from, to| {
        bumped
            .rate(FxQuery::new(from, to, reference.on, reference.policy))
            .map(|rate| rate.rate)
            .map_err(|error| format!("{from}/{to}: {error}"))
    };
    match leg(from, pivot).and_then(|lhs| leg(pivot, to).map(|rhs| lhs * rhs)) {
        Ok(implied) if implied > 0.0 && implied.is_finite() => FxCrossOutcome::Compared {
            implied,
            relative_difference: (direct - implied).abs() / direct.max(implied),
        },
        Ok(_) => FxCrossOutcome::Unavailable {
            reason: "pivot product outside the positive finite rate domain".into(),
        },
        Err(reason) => FxCrossOutcome::Unavailable { reason },
    }
}

/// Generate a checked frozen replacement and diagnostics from that exact candidate.
pub(crate) fn fx_pct_effects(
    base: Currency,
    quote: Currency,
    pct: f64,
    policy: FxConversionPolicy,
    ctx: &ExecutionContext,
) -> Result<Vec<ScenarioEffect>> {
    let reference = FxQuery::new(base, quote, ctx.as_of, policy);
    let (bumped, delivery, warnings) = deliver(ctx.market.fx_required()?, reference, pct)?;
    let mut effects = vec![ScenarioEffect::UpdateFx {
        fx: std::sync::Arc::new(bumped),
        base,
        quote,
        delivery,
    }];
    effects.extend(warnings.into_iter().map(ScenarioEffect::Warning));
    Ok(effects)
}

pub(crate) fn deliver(
    source: &FxMatrix,
    reference: FxQuery,
    pct: f64,
) -> Result<(FxMatrix, FxDelivery, Vec<Warning>)> {
    let FxQuery {
        from: base,
        to: quote,
        on,
        policy,
    } = reference;
    let bump = pct / 100.0;
    if pct != 0.0 && bump == 0.0 {
        return Err(Error::Validation(
            "FX percent underflows on conversion to a fraction".into(),
        ));
    }
    let (bumped, before, state) = source.with_observed_bump(reference, bump)?;
    let after = bumped.rate(reference)?.rate;
    let mut delivery = FxDelivery {
        value: pct,
        unit: ShockUnit::Percent,
        on,
        before_state: Box::new(state),
        after_state: Box::new(bumped.get_serializable_state()?),
        policy,
        before,
        after,
        pivot: bumped.config().pivot_currency,
        comparisons: Vec::new(),
    };
    let mut warnings = Vec::new();
    if let Some(pivot) = delivery.pivot {
        let is_shocked = |a, b| (a, b) == (base, quote) || (a, b) == (quote, base);
        for (from, to) in quoted_pairs(&delivery.after_state, reference) {
            if from == pivot
                || to == pivot
                || !(is_shocked(from, to) || is_shocked(from, pivot) || is_shocked(pivot, to))
            {
                continue;
            }
            let direct = bumped.rate(FxQuery::new(from, to, on, policy))?.rate;
            let outcome = compare_cross(&bumped, reference, from, to, pivot, direct);
            if let FxCrossOutcome::Compared {
                implied,
                relative_difference,
            } = &outcome
                && *relative_difference > 1.0e-8
            {
                warnings.push(Warning::FxTriangulationInconsistent {
                    detail: format!(
                        "FX shock on {base}/{quote} leaves direct quote {from}/{to} inconsistent with {pivot}-triangulated cross (direct={direct:.10}, implied={implied:.10})"
                    ),
                });
            }
            delivery.comparisons.push(FxCrossComparison {
                from,
                to,
                direct,
                outcome,
            });
        }
    }
    Ok((bumped, delivery, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::fx::{FxConfig, FxMatrix, SimpleFxProvider};
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn post_shock_triangulation_check_warns_on_inconsistent_cross() {
        let as_of = date!(2025 - 01 - 01);
        let fx = FxMatrix::with_config(
            Arc::new(SimpleFxProvider::new()),
            FxConfig {
                pivot_currency: Some(Currency::USD),
                cache_capacity: 32,
            },
        )
        .expect("fx config should be valid");
        fx.set_quotes(&[
            (Currency::EUR, Currency::USD, 1.20),
            (Currency::USD, Currency::JPY, 150.0),
            (Currency::EUR, Currency::JPY, 180.0),
        ])
        .expect("quotes should seed");
        let mut market = MarketContext::new().insert_fx(fx);
        let ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };

        let effects = fx_pct_effects(
            Currency::EUR,
            Currency::USD,
            10.0,
            FxConversionPolicy::CashflowDate,
            &ctx,
        )
        .expect("warning generation should succeed");

        assert!(
            effects.iter().any(|effect| matches!(
                effect,
                ScenarioEffect::Warning(warning)
                    if warning.to_string().contains("EUR/JPY")
                        && warning.to_string().contains("implied=198.0000000000")
            )),
            "expected direct cross inconsistency warning, got {effects:?}"
        );
    }

    #[test]
    fn post_shock_triangulation_check_accepts_valid_negative_percent_shock() {
        let as_of = date!(2025 - 01 - 01);
        let fx = FxMatrix::with_config(
            Arc::new(SimpleFxProvider::new()),
            FxConfig {
                pivot_currency: Some(Currency::USD),
                cache_capacity: 32,
            },
        )
        .expect("fx config should be valid");
        fx.set_quotes(&[
            (Currency::EUR, Currency::USD, 1.20),
            (Currency::USD, Currency::JPY, 150.0),
            (Currency::EUR, Currency::JPY, 180.0),
        ])
        .expect("quotes should seed");
        let mut market = MarketContext::new().insert_fx(fx);
        let ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };

        let effects = fx_pct_effects(
            Currency::EUR,
            Currency::USD,
            -5.0,
            FxConversionPolicy::CashflowDate,
            &ctx,
        )
        .expect("valid -5% shock should not fail preview");

        assert!(
            effects.iter().any(|effect| matches!(
                effect,
                ScenarioEffect::Warning(warning)
                    if warning.to_string().contains("EUR/JPY")
                        && warning.to_string().contains("implied=171.0000000000")
            )),
            "expected post-shock state from a -5% bump, got {effects:?}"
        );
    }
}
