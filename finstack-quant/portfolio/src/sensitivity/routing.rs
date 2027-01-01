//! Factor-to-market routing, dependency planning, and shared bump helpers.
//!
use crate::dependencies::{MarketFactorKey, resolved_dependencies, with_overnight_aliases};
use crate::{Error, Result};
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::market_data::context::{CurveStorage, MarketContext};
use finstack_quant_core::types::CurveId;
use finstack_quant_factor::{BumpSizeConfig, FactorDefinition, MarketMapping};
use finstack_quant_valuations::instruments::{Instrument, RatesCurveKind};

/// Resolve one factor definition to the exact dependency keys its market bump
/// can change.
///
/// Curve mappings resolve each identifier against the actual market storage;
/// the declarative factor type is not sufficient because factor-model configs
/// do not require it to match the stored curve role. An unsupported or missing
/// storage classification returns `None`, which tells callers to
/// conservatively reprice every position. `curve_ids_override` is used by
/// assignment-driven credit factors whose concrete curve IDs are discovered
/// from the portfolio rather than stored in the definition. A discount curve
/// with a linked overnight projection also yields its forward alias key,
/// since bumping the source rebuilds the alias.
pub(crate) fn exact_factor_market_keys(
    factor: &FactorDefinition,
    market: &MarketContext,
    curve_ids_override: Option<&[CurveId]>,
) -> Option<Vec<MarketFactorKey>> {
    let mut keys = Vec::new();
    match &factor.market_mapping {
        MarketMapping::AssignmentCredit => {
            for curve_id in curve_ids_override? {
                push_unique_key(&mut keys, exact_curve_key(market, curve_id)?);
            }
        }
        MarketMapping::CurveParallel { curve_ids, .. }
        | MarketMapping::CreditSpread { curve_ids } => {
            for curve_id in curve_ids {
                push_unique_key(&mut keys, exact_curve_key(market, curve_id)?);
            }
        }
        MarketMapping::CurveBucketed { curve_id, .. } => {
            push_unique_key(&mut keys, exact_curve_key(market, curve_id)?);
        }
        MarketMapping::EquitySpot { tickers } => {
            for ticker in tickers {
                push_unique_key(&mut keys, exact_spot_or_series_key(market, ticker)?);
            }
        }
        MarketMapping::FxRate { pair } => {
            push_unique_key(&mut keys, MarketFactorKey::fx(pair.0, pair.1));
        }
        MarketMapping::VolShift {
            vol_surface_ids, ..
        } => {
            for vol_surface_id in vol_surface_ids {
                // Generic curve bumps resolve curves before surfaces. A
                // same-named curve therefore makes a VolShift mapping
                // ambiguous even when a vol surface is also present.
                if market.curve(vol_surface_id.as_str()).is_some()
                    || market.get_surface(vol_surface_id.as_str()).is_err()
                {
                    return None;
                }
                push_unique_key(
                    &mut keys,
                    MarketFactorKey::vol_surface(vol_surface_id.clone()),
                );
            }
        }
    }
    Some(with_overnight_aliases(keys, market))
}

fn exact_curve_key(market: &MarketContext, curve_id: &CurveId) -> Option<MarketFactorKey> {
    let kind = match market.curve(curve_id.as_str())? {
        CurveStorage::Discount(_) => RatesCurveKind::Discount,
        CurveStorage::Forward(_) => RatesCurveKind::Forward,
        CurveStorage::Hazard(_) => RatesCurveKind::Credit,
        CurveStorage::Inflation(_) => RatesCurveKind::Inflation,
        CurveStorage::BaseCorrelation(_) => {
            return Some(MarketFactorKey::BaseCorrelation(curve_id.clone()));
        }
        CurveStorage::Price(_) | CurveStorage::Parametric(_) => {
            return None;
        }
    };
    Some(MarketFactorKey::curve(curve_id.clone(), kind))
}

fn exact_spot_or_series_key(market: &MarketContext, id: &str) -> Option<MarketFactorKey> {
    // MarketContext's generic Curve bump resolves in the order curve,
    // surface, scalar price, then time series. Only the latter two have exact
    // portfolio dependency keys for an EquitySpot mapping.
    if market.curve(id).is_some() || market.get_surface(id).is_ok() {
        return None;
    }
    if market.get_price(id).is_ok() {
        return Some(MarketFactorKey::spot(id));
    }
    if market.get_series(id).is_ok() {
        return Some(MarketFactorKey::series(id));
    }
    None
}

fn push_unique_key(keys: &mut Vec<MarketFactorKey>, key: MarketFactorKey) {
    if !keys.contains(&key) {
        keys.push(key);
    }
}

fn dependencies_intersect_factor(
    dependencies: &finstack_quant_core::FxHashSet<MarketFactorKey>,
    factor_keys: &[MarketFactorKey],
) -> bool {
    // FxMatrix rebuilds derived cross rates after any quote bump. A position
    // depending on EUR/JPY can therefore move when USD/EUR changes even
    // though neither the direct nor reverse dependency key matches. Keep the
    // routing conservative for FX while retaining exact matching elsewhere.
    if factor_keys
        .iter()
        .any(|key| matches!(key, MarketFactorKey::Fx { .. }))
        && dependencies
            .iter()
            .any(|key| matches!(key, MarketFactorKey::Fx { .. }))
    {
        return true;
    }

    factor_keys.iter().any(|key| dependencies.contains(key))
}

/// Precomputed position routing for an ordered set of factors.
///
/// The plan is request-local. Instruments with dependency-introspection
/// failures are included in every non-empty factor mapping, and ambiguous
/// factor mappings include every position. Resolved positions with no matching
/// dependency are proven unaffected for **native** pricing and receive an
/// exact zero unless the factor is an FX mapping: engines still reconvert
/// those rows through the bumped spot matrix so translation P&L is not
/// dropped.
pub(crate) struct FactorRepricingPlan {
    affected_by_factor: Vec<Vec<bool>>,
}

impl FactorRepricingPlan {
    pub(crate) fn build(
        positions: &[(String, &dyn Instrument, f64)],
        factors: &[FactorDefinition],
        market: &MarketContext,
    ) -> Self {
        if factors.is_empty() {
            return Self {
                affected_by_factor: Vec::new(),
            };
        }
        let position_dependencies: Vec<_> = positions
            .iter()
            .map(|(_, instrument, _)| {
                instrument
                    .market_dependencies()
                    .ok()
                    .and_then(|dependencies| resolved_dependencies(&dependencies, market).ok())
            })
            .collect();

        let affected_by_factor = factors
            .iter()
            .map(
                |factor| match exact_factor_market_keys(factor, market, None) {
                    None => vec![true; positions.len()],
                    Some(keys) => position_dependencies
                        .iter()
                        .zip(positions)
                        .map(|(dependencies, (_, instrument, _))| {
                            // Raw endpoints have no leg results to establish
                            // that a composite made no internal FX conversion.
                            if instrument.key()
                                == finstack_quant_valuations::pricer::InstrumentType::Composite
                                && keys
                                    .iter()
                                    .any(|key| matches!(key, MarketFactorKey::Fx { .. }))
                            {
                                return true;
                            }
                            dependencies.as_ref().map_or(!keys.is_empty(), |resolved| {
                                dependencies_intersect_factor(resolved, &keys)
                            })
                        })
                        .collect(),
                },
            )
            .collect();

        Self { affected_by_factor }
    }

    pub(crate) fn affected(&self, factor_index: usize) -> &[bool] {
        &self.affected_by_factor[factor_index]
    }
}

/// Bump size and units for `factor`, shared by both sensitivity engines.
///
/// The size comes from `bump_config` in the factor type's canonical units.
///
/// # Errors
///
/// Rejects a missing, non-finite or nonpositive bump size.
pub(crate) fn factor_bump(
    bump_config: &BumpSizeConfig,
    factor: &FactorDefinition,
) -> Result<(f64, BumpUnits)> {
    let bump_size = bump_config.bump_size_for_factor(&factor.id, &factor.factor_type)?;
    Ok((bump_size, factor.factor_type.bump_units()))
}

/// Reject factors the standalone sensitivity engines cannot give an exposure
/// (every cell would silently be zero): assignment-driven credit hierarchy
/// factors, and mappings that name no market object.
pub(super) fn validate_market_factors(
    factors: &[FactorDefinition],
    market: &MarketContext,
    bumps: &BumpSizeConfig,
) -> Result<()> {
    for factor in factors {
        if factor.is_assignment_driven() {
            return Err(Error::invalid_input(format!(
                "credit factor '{}' maps to no curve (a credit hierarchy factor); its exposure \
                 comes from the factor assignment, so compute it with \
                 FactorModel::compute_sensitivities",
                factor.id
            )));
        }
    }
    bumps.validate(factors)?;
    for factor in factors {
        validate_curve_targets(factor, market)?;
    }
    Ok(())
}

/// Require the financial coordinate to agree with the stored curve role.
/// In particular a rate basis point and a spread basis point share the
/// core conversion unit, but are distinct shocks and covariance coordinates.
pub(crate) fn validate_curve_targets(
    factor: &FactorDefinition,
    market: &MarketContext,
) -> Result<()> {
    use finstack_quant_core::market_data::bumps::MarketDataTarget as Target;
    use finstack_quant_factor::FactorType as Type;
    let ids = match &factor.market_mapping {
        MarketMapping::CurveParallel { curve_ids, .. }
        | MarketMapping::CreditSpread { curve_ids } => curve_ids.as_slice(),
        MarketMapping::CurveBucketed { curve_id, .. } => std::slice::from_ref(curve_id),
        _ => return Ok(()),
    };
    for id in ids {
        let target = market.curve_target(id)?;
        let compatible = match &target {
            Target::DiscountCurve(_) | Target::ForwardCurve(_) | Target::ParametricCurve(_) => {
                matches!(factor.factor_type, Type::Rates | Type::Custom { .. })
            }
            Target::InflationCurve(_) => {
                matches!(factor.factor_type, Type::Inflation | Type::Custom { .. })
            }
            Target::HazardCurve(_) => factor.factor_type == Type::Credit,
            Target::PriceCurve(_) => factor.factor_type == Type::Commodity,
            Target::BaseCorrelation(_) => matches!(factor.factor_type, Type::Custom { .. }),
            _ => false,
        };
        if !compatible {
            return Err(Error::invalid_input(format!(
                "factor '{}' has incompatible {} coordinate for {target:?}",
                factor.id, factor.factor_type
            )));
        }
    }
    Ok(())
}

/// Whether a factor bump can change the FX matrix used by [`crate::fx::raw_pv_in_base`].
///
/// Instruments that do not declare an FX dependency still have a translation
/// effect when their native currency differs from the reporting currency, so
/// FX mappings must reprice (or at least reconvert) every position.
///
/// # Arguments
///
/// * `mapping` - Factor-to-market mapping whose bump target is inspected.
pub(crate) fn mapping_bumps_fx(mapping: &MarketMapping) -> bool {
    matches!(mapping, MarketMapping::FxRate { .. })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::bumps::BumpUnits;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_factor::{FactorId, FactorType};
    use time::macros::date;

    #[test]
    fn curve_routing_uses_actual_market_storage_not_declared_factor_type() {
        let curve_id = CurveId::new("USD-OIS");
        let discount = DiscountCurve::builder(curve_id.clone())
            .base_date(date!(2025 - 01 - 01))
            .knots([(0.0, 1.0), (1.0, 0.96)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let market = MarketContext::new()
            .insert(discount)
            .expect("insert market curve");
        let factor = FactorDefinition {
            id: FactorId::new("misclassified-credit"),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![curve_id.clone()],
                units: BumpUnits::RateBp,
            },
            description: None,
        };

        let bumps = BumpSizeConfig {
            credit_bp: Some(1.0),
            ..Default::default()
        };
        let factors = std::slice::from_ref(&factor);
        let date = date!(2025 - 01 - 01);
        let usd = finstack_quant_core::currency::Currency::USD;
        let delta = crate::sensitivity::DeltaBasedEngine::new(bumps.clone())
            .compute_sensitivities(&[], factors, &market, date, usd)
            .expect_err("a discount curve cannot deliver a credit shock");
        let profile = crate::sensitivity::FullRepricingEngine::new(bumps, 3)
            .expect("valid grid")
            .compute_pnl_profiles(&[], factors, &market, date, usd)
            .expect_err("profiles reject a wrong-kind curve even with no positions");
        for err in [delta, profile] {
            assert!(
                err.to_string().contains("incompatible credit coordinate"),
                "{err}"
            );
        }
        assert_eq!(
            exact_factor_market_keys(&factor, &market, None),
            Some(vec![MarketFactorKey::curve(
                curve_id,
                RatesCurveKind::Discount,
            )]),
        );
    }

    #[test]
    fn missing_curve_storage_requests_conservative_full_repricing() {
        let factor = FactorDefinition {
            id: FactorId::new("missing"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("MISSING")],
                units: BumpUnits::RateBp,
            },
            description: None,
        };

        assert_eq!(
            exact_factor_market_keys(&factor, &MarketContext::new(), None),
            None,
        );
    }

    #[test]
    fn any_fx_quote_affects_triangulated_fx_dependencies() {
        let dependencies = finstack_quant_core::FxHashSet::from_iter([MarketFactorKey::fx(
            finstack_quant_core::currency::Currency::EUR,
            finstack_quant_core::currency::Currency::JPY,
        )]);

        assert!(dependencies_intersect_factor(
            &dependencies,
            &[MarketFactorKey::fx(
                finstack_quant_core::currency::Currency::USD,
                finstack_quant_core::currency::Currency::EUR,
            )],
        ));
    }
}
