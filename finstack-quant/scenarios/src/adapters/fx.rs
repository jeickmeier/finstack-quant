//! Foreign exchange shock adapter.

use super::effect::ScenarioEffect;
use crate::context::ExecutionContext;
use crate::error::Result;
use crate::warning::Warning;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::MarketBump;
use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrixState, FxQuery};
use std::collections::BTreeSet;

/// Directed pairs that answer a lookup on `as_of` from their own stored quote.
///
/// A matrix quote in either direction outranks the provider's, so the
/// provider's quotes for that pair are shadowed and left out.
fn quoted_pairs(state: &FxMatrixState, as_of: Date) -> BTreeSet<(Currency, Currency)> {
    let in_scope = |&(from, to, on, policy, _): &(_, _, Date, FxConversionPolicy, f64)| {
        ((on, policy) == (as_of, FxConversionPolicy::CashflowDate)).then_some((from, to))
    };
    let global = |&(from, to, _): &(Currency, Currency, f64)| (from, to);
    let mut pairs: BTreeSet<_> = state
        .pinned_quotes
        .iter()
        .filter_map(in_scope)
        .chain(state.quotes.iter().map(global))
        .collect();
    let provider: Vec<_> = state
        .provider_pinned_quotes
        .iter()
        .filter_map(in_scope)
        .chain(state.provider_quotes.iter().map(global))
        .filter(|&(from, to)| !pairs.contains(&(from, to)) && !pairs.contains(&(to, from)))
        .collect();
    pairs.extend(provider);
    pairs
}

/// Report each quoted cross the shock leaves out of line with its pivot legs.
///
/// The check runs on the shocked matrix, so it covers a cross that had no quote
/// until the shock pinned it. Only a cross that is the shocked pair, or has it
/// as a pivot leg, can move out of line. The shocked matrix stores a pinned
/// pair in both directions, so a cross already reported is not repeated for its
/// reverse; the shocked pair is reported as the caller named it.
fn post_shock_triangulation_warnings(
    bumped: &finstack_quant_core::money::fx::FxMatrix,
    base: Currency,
    quote: Currency,
    as_of: Date,
) -> Result<Vec<Warning>> {
    let Some(pivot) = bumped.config().pivot_currency else {
        return Ok(Vec::new());
    };
    let query = |from, to| FxQuery::new(from, to, as_of, FxConversionPolicy::CashflowDate);
    let is_shocked = |a, b| (a, b) == (base, quote) || (a, b) == (quote, base);
    let mut pairs: Vec<_> = quoted_pairs(&bumped.get_serializable_state()?, as_of)
        .into_iter()
        .collect();
    pairs.sort_by_key(|&pair| pair != (base, quote));
    let mut reported = BTreeSet::new();
    let mut warnings = Vec::new();

    for (from, to) in pairs {
        if from == to || from == pivot || to == pivot || reported.contains(&(to, from)) {
            continue;
        }
        if !is_shocked(from, to) && !is_shocked(from, pivot) && !is_shocked(pivot, to) {
            continue;
        }

        let direct = bumped.rate(query(from, to)).map(|r| r.rate);
        let via_pivot = bumped
            .rate(query(from, pivot))
            .and_then(|lhs| bumped.rate(query(pivot, to)).map(|rhs| lhs.rate * rhs.rate));

        let (Ok(direct), Ok(implied)) = (direct, via_pivot) else {
            continue;
        };

        if (direct - implied).abs() > 1.0e-8 * direct.max(implied) {
            reported.insert((from, to));
            warnings.push(Warning::FxTriangulationInconsistent {
                detail: format!(
                    "FX shock on {base}/{quote} leaves direct quote {from}/{to} inconsistent with {pivot}-triangulated cross (direct={direct:.10}, implied={implied:.10})"
                ),
            });
        }
    }

    Ok(warnings)
}

/// Generate effects for an FX percent shock.
pub(crate) fn fx_pct_effects(
    base: Currency,
    quote: Currency,
    pct: f64,
    ctx: &ExecutionContext,
) -> Result<Vec<ScenarioEffect>> {
    let Some(fx) = ctx.market.fx() else {
        return Ok(vec![ScenarioEffect::MarketBump(MarketBump::FxPct {
            base,
            quote,
            pct,
            as_of: ctx.as_of,
            policy: FxConversionPolicy::CashflowDate,
        })]);
    };
    let query = FxQuery::new(base, quote, ctx.as_of, FxConversionPolicy::CashflowDate);
    let bumped = fx.with_bumped_rate(query, pct / 100.0)?;
    let warnings = post_shock_triangulation_warnings(&bumped, base, quote, ctx.as_of)?;
    let mut effects = vec![ScenarioEffect::UpdateFx {
        fx: std::sync::Arc::new(bumped),
        base,
        quote,
        pct,
    }];
    effects.extend(warnings.into_iter().map(ScenarioEffect::Warning));
    Ok(effects)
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

        let effects = fx_pct_effects(Currency::EUR, Currency::USD, 10.0, &ctx)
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

        let effects = fx_pct_effects(Currency::EUR, Currency::USD, -5.0, &ctx)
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
