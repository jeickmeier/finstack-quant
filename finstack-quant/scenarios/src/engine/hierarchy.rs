//! Hierarchy-target expansion and active-target verification.

use crate::HierarchySelection;
use crate::error::Result;
use crate::spec::{CurveKind, OperationSpec};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::market_data::bumps::MarketDataTarget;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::hierarchy::{
    HierarchyTarget, MarketDataHierarchy, ResolutionMode,
};

struct HierarchyExpansion {
    selector: HierarchyTarget,
    matched_path: Vec<String>,
    operation: OperationSpec,
    key: MarketDataTarget,
}

/// Expanded operations after resolving hierarchy targets against the opening snapshot.
pub(crate) struct ExpansionOutcome<'a> {
    pub(crate) operations: std::borrow::Cow<'a, [OperationSpec]>,
    pub(super) required_targets: Vec<Option<MarketDataTarget>>,
    /// Source slot of each expanded action, including direct actions.
    pub(super) authored_indices: Vec<usize>,
    pub(super) hierarchy_selections: Vec<HierarchySelection>,
}

/// Resolve one hierarchy target and project matches to its declared operation family.
fn expand_target(
    hierarchy: &MarketDataHierarchy,
    target: &HierarchyTarget,
    op_kind: &str,
    mut project: impl FnMut(MarketDataTarget) -> Option<OperationSpec>,
) -> Result<Vec<HierarchyExpansion>> {
    let matches = hierarchy
        .resolve_matches(target)
        .map_err(|err| crate::error::Error::Validation(format!("{op_kind}: {err}")))?;

    let mut expansions = Vec::with_capacity(matches.len());
    for matched in matches {
        let required = matched.target.clone();
        if let Some(operation) = project(matched.target) {
            expansions.push(HierarchyExpansion {
                selector: HierarchyTarget {
                    path: target.path.clone(),
                    tag_filter: target.effective_tag_filter().cloned(),
                },
                matched_path: matched.matched_path,
                key: required,
                operation,
            });
        }
    }

    if expansions.is_empty() {
        return Err(crate::error::Error::Validation(format!(
            "Hierarchy operation '{op_kind}' targeting '{}' matched no targets of its declared family",
            target.path.join("/")
        )));
    }
    Ok(expansions)
}

/// Verify that an active hierarchy-selected target exists in `market` with its exact declared kind.
pub(super) fn verify_active_target(
    market: &MarketContext,
    target: &MarketDataTarget,
) -> Result<()> {
    match target {
        MarketDataTarget::DiscountCurve(id) => {
            market.get_discount(id.as_str()).map(|_| ())?;
        }
        MarketDataTarget::ForwardCurve(id) => {
            market.get_forward(id.as_str()).map(|_| ())?;
        }
        MarketDataTarget::HazardCurve(id) => {
            market.get_hazard(id.as_str()).map(|_| ())?;
        }
        MarketDataTarget::InflationCurve(id) => {
            market.get_inflation_curve(id.as_str()).map(|_| ())?;
        }
        MarketDataTarget::PriceCurve(id) => {
            market.get_price_curve(id.as_str()).map(|_| ())?;
        }
        MarketDataTarget::VolSurface(id) => {
            market.get_surface(id.as_str()).map(|_| ())?;
        }
        MarketDataTarget::BaseCorrelation(id) => {
            market.get_base_correlation(id.as_str()).map(|_| ())?;
        }
        MarketDataTarget::PriceScalar(id) => {
            let scalar = market.get_price(id.as_str())?;
            if !scalar.is_price() {
                return Err(crate::error::Error::Validation(format!(
                    "Active target PriceScalar('{}') resolved to MarketScalar::Unitless in market context",
                    id.as_str()
                )));
            }
        }
        MarketDataTarget::UnitlessScalar(id) => {
            let scalar = market.get_price(id.as_str())?;
            if !scalar.is_unitless() {
                return Err(crate::error::Error::Validation(format!(
                    "Active target UnitlessScalar('{}') resolved to MarketScalar::Price in market context",
                    id.as_str()
                )));
            }
        }
        other => {
            return Err(crate::error::Error::Validation(format!(
                "Unsupported active hierarchy target family '{}:{}'",
                other.kind_name(),
                other.id().as_str()
            )));
        }
    }
    Ok(())
}

/// Expand hierarchy-targeted operations into direct-targeted operations using only the
/// opening hierarchy snapshot and each operation's declared target family.
///
/// Errors if the spec contains hierarchy operations without an attached hierarchy,
/// if any selector fails resolution or matches zero candidates of its declared family,
/// without inspecting or falling back across live market storage during expansion.
pub(crate) fn expand_hierarchy_operations<'a>(
    operations: &'a [OperationSpec],
    market: &MarketContext,
    mode: ResolutionMode,
) -> Result<ExpansionOutcome<'a>> {
    if !operations.iter().any(OperationSpec::is_hierarchy) {
        return Ok(ExpansionOutcome {
            operations: std::borrow::Cow::Borrowed(operations),
            required_targets: Vec::new(),
            authored_indices: (0..operations.len()).collect(),
            hierarchy_selections: Vec::new(),
        });
    }

    let hierarchy = market.hierarchy().ok_or_else(|| {
        crate::error::Error::Validation(
            "Scenario contains hierarchy-targeted operations but the market context has no \
             hierarchy attached. Attach a MarketDataHierarchy via MarketContext::set_hierarchy \
             or remove the Hierarchy* operations from the scenario."
                .to_string(),
        )
    })?;

    enum Slot {
        Direct(OperationSpec),
        Expanded(Vec<HierarchyExpansion>),
    }

    let mut slots: Vec<Slot> = Vec::with_capacity(operations.len());

    for op in operations {
        let expansions = match op {
            OperationSpec::HierarchyCurveParallelBp {
                curve_kind,
                target,
                bp,
                discount_curve_id,
            } => expand_target(hierarchy, target, op.kind(), |matched_target| {
                let ((CurveKind::Discount, MarketDataTarget::DiscountCurve(curve_id))
                | (CurveKind::Forward, MarketDataTarget::ForwardCurve(curve_id))
                | (
                    CurveKind::ParCDS | CurveKind::HazardIntensity,
                    MarketDataTarget::HazardCurve(curve_id),
                )
                | (CurveKind::Inflation, MarketDataTarget::InflationCurve(curve_id))) =
                    (curve_kind, matched_target)
                else {
                    return None;
                };
                Some(OperationSpec::CurveParallelBp {
                    curve_kind: *curve_kind,
                    curve_id,
                    discount_curve_id: discount_curve_id.clone(),
                    bp: *bp,
                })
            })?,
            OperationSpec::HierarchyCommodityCurveParallelPct { target, pct } => {
                expand_target(hierarchy, target, op.kind(), |matched_target| {
                    let MarketDataTarget::PriceCurve(curve_id) = matched_target else {
                        return None;
                    };
                    Some(OperationSpec::CommodityCurveParallelPct {
                        curve_id,
                        pct: *pct,
                    })
                })?
            }
            OperationSpec::HierarchyVolSurfaceParallelPct { target, pct } => {
                expand_target(hierarchy, target, op.kind(), |matched_target| {
                    let MarketDataTarget::VolSurface(vol_surface_id) = matched_target else {
                        return None;
                    };
                    Some(OperationSpec::VolSurfaceParallelPct {
                        vol_surface_id,
                        pct: *pct,
                    })
                })?
            }
            OperationSpec::HierarchyEquityPricePct { target, pct } => expand_target(
                hierarchy,
                target,
                op.kind(),
                |matched_target| match matched_target {
                    MarketDataTarget::PriceScalar(id) | MarketDataTarget::UnitlessScalar(id) => {
                        Some(OperationSpec::EquityPricePct {
                            ids: vec![id.as_str().to_string()],
                            pct: *pct,
                        })
                    }
                    _ => None,
                },
            )?,
            OperationSpec::HierarchyBaseCorrParallelPts { target, points } => {
                expand_target(hierarchy, target, op.kind(), |matched_target| {
                    let MarketDataTarget::BaseCorrelation(surface_id) = matched_target else {
                        return None;
                    };
                    Some(OperationSpec::BaseCorrParallelPts {
                        surface_id,
                        points: *points,
                    })
                })?
            }
            other => {
                slots.push(Slot::Direct(other.clone()));
                continue;
            }
        };
        slots.push(Slot::Expanded(expansions));
    }

    let max_depth = deepest_matches(
        mode,
        slots.iter().flat_map(|slot| {
            let rows: &[HierarchyExpansion] = match slot {
                Slot::Expanded(expansions) => expansions,
                Slot::Direct(_) => &[],
            };
            rows.iter().map(|row| (&row.key, row.matched_path.len()))
        }),
    );

    let mut result = Vec::with_capacity(operations.len());
    let mut required_targets = Vec::with_capacity(operations.len());
    let mut authored_indices = Vec::with_capacity(operations.len());
    let mut hierarchy_selections = Vec::new();
    for (operation_index, slot) in slots.into_iter().enumerate() {
        match slot {
            Slot::Direct(op) => {
                result.push(op);
                required_targets.push(None);
                authored_indices.push(operation_index);
            }
            Slot::Expanded(exps) => {
                for exp in exps {
                    let keep = match mode {
                        ResolutionMode::Cumulative => true,
                        // Ties at the deepest depth all survive and stack.
                        ResolutionMode::MostSpecificWins => max_depth
                            .get(&exp.key)
                            .is_some_and(|&max| exp.matched_path.len() == max),
                    };
                    if keep {
                        result.push(exp.operation);
                        required_targets.push(Some(exp.key.clone()));
                        authored_indices.push(operation_index);
                    }
                    hierarchy_selections.push(HierarchySelection {
                        operation_index,
                        selector: exp.selector,
                        target: exp.key,
                        matched_depth: exp.matched_path.len(),
                        matched_path: exp.matched_path,
                        retained: keep,
                    });
                }
            }
        }
    }

    Ok(ExpansionOutcome {
        operations: std::borrow::Cow::Owned(result),
        required_targets,
        authored_indices,
        hierarchy_selections,
    })
}

fn deepest_matches<'a>(
    mode: ResolutionMode,
    candidates: impl Iterator<Item = (&'a MarketDataTarget, usize)>,
) -> FxHashMap<MarketDataTarget, usize> {
    let mut depths = FxHashMap::default();
    if mode == ResolutionMode::MostSpecificWins {
        for (target, depth) in candidates {
            depths
                .entry(target.clone())
                .and_modify(|best: &mut usize| *best = (*best).max(depth))
                .or_insert(depth);
        }
    }
    depths
}

impl HierarchySelection {
    /// Standalone reports lack the spec. Suppression can only arise from
    /// MostSpecificWins, and every deepest tie must then have been retained.
    pub(crate) fn validate_candidates(rows: &[Self]) -> Result<()> {
        use crate::Error::Validation;
        let mut seen = finstack_quant_core::FxHashSet::default();
        let mut previous: Option<&HierarchySelection> = None;
        for row in rows {
            row.selector.validate()?;
            row.target.validate()?;
            HierarchyTarget::new(row.matched_path.clone(), None)?;
            if row.matched_depth != row.matched_path.len()
                || !row.matched_path.starts_with(&row.selector.path)
                || (row.selector.effective_tag_filter().is_none()
                    && row.matched_path != row.selector.path)
            {
                return Err(Validation(
                    "hierarchy matched path and depth must agree with the selector".into(),
                ));
            }
            if let Some(last) = previous {
                if row.operation_index < last.operation_index
                    || (row.operation_index == last.operation_index
                        && row.selector != last.selector)
                {
                    return Err(Validation(
                        "hierarchy selections must follow authored selector order".into(),
                    ));
                }
                if row.operation_index != last.operation_index {
                    seen.clear();
                }
            }
            if !seen.insert(&row.target) {
                return Err(Validation(
                    "duplicate hierarchy target within one action".into(),
                ));
            }
            previous = Some(row);
        }
        if rows.iter().any(|row| !row.retained) {
            let deepest = deepest_matches(
                ResolutionMode::MostSpecificWins,
                rows.iter().map(|row| (&row.target, row.matched_depth)),
            );
            for row in rows {
                if row.retained != (deepest.get(&row.target) == Some(&row.matched_depth)) {
                    return Err(Validation(
                        "hierarchy suppression conflicts with matched depth".into(),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Link the exact selected source to one market delivery. Price IDs
    /// alone cannot distinguish Money and currency-qualified binary64 quotes.
    pub(crate) fn matches_source(&self, shocks: &[crate::AppliedShock]) -> bool {
        use crate::{AppliedShockTarget, ScenarioMarketTarget as Target, ShockMagnitude as Move};
        use MarketDataTarget as Source;
        let [shock] = shocks else { return false };
        let AppliedShockTarget::Market { target } = &shock.applies_to else {
            return false;
        };
        if target.id_label() != self.target.id().as_str() {
            return false;
        }
        match (target, &self.target, &shock.shock) {
            (Target::Curve { curve_kind, .. }, source, Move::Uniform { .. }) => matches!(
                (curve_kind, source),
                (CurveKind::Discount, Source::DiscountCurve(_))
                    | (CurveKind::Forward, Source::ForwardCurve(_))
                    | (CurveKind::Inflation, Source::InflationCurve(_))
                    | (CurveKind::Commodity, Source::PriceCurve(_))
                    | (
                        CurveKind::ParCDS | CurveKind::HazardIntensity,
                        Source::HazardCurve(_)
                    )
            ),
            (
                Target::BaseCorrelation { .. },
                Source::BaseCorrelation(_),
                Move::BaseCorrelation {
                    detachments_bp: None,
                    ..
                },
            )
            | (
                Target::VolSurface { .. },
                Source::VolSurface(_),
                Move::VolBucket {
                    expiries_years: None,
                    secondary: None,
                    ..
                },
            ) => true,
            (Target::EquityPrice { .. }, source, Move::Equity(quote)) => {
                quote.before.get_price_currency().is_some()
                    && quote.before.get_price_currency() == quote.after.get_price_currency()
                    && matches!(source, Source::PriceScalar(_))
                    && quote.before.get_price().is_some() == quote.after.get_price().is_some()
            }
            _ => false,
        }
    }

    /// Check selector, magnitude and units against the authored request.
    pub(crate) fn matches_request(
        &self,
        operation: &OperationSpec,
        shocks: &[crate::AppliedShock],
    ) -> bool {
        use crate::{AppliedShockTarget, ScenarioMarketTarget, ShockMagnitude, ShockUnit};
        let [shock] = shocks else { return false };
        let AppliedShockTarget::Market { target } = &shock.applies_to else {
            return false;
        };
        match (operation, target, &shock.shock) {
            (
                OperationSpec::HierarchyCurveParallelBp {
                    target: selector,
                    curve_kind,
                    bp,
                    ..
                },
                ScenarioMarketTarget::Curve {
                    curve_kind: delivered,
                    ..
                },
                ShockMagnitude::Uniform {
                    value,
                    unit: ShockUnit::Bp,
                },
            ) => {
                selector == &self.selector
                    && bp.to_bits() == value.to_bits()
                    && curve_kind == delivered
            }
            (
                OperationSpec::HierarchyCommodityCurveParallelPct {
                    target: selector,
                    pct,
                },
                ScenarioMarketTarget::Curve {
                    curve_kind: CurveKind::Commodity,
                    ..
                },
                ShockMagnitude::Uniform {
                    value,
                    unit: ShockUnit::Percent,
                },
            )
            | (
                OperationSpec::HierarchyVolSurfaceParallelPct {
                    target: selector,
                    pct,
                },
                ScenarioMarketTarget::VolSurface { .. },
                ShockMagnitude::VolBucket {
                    value,
                    unit: ShockUnit::Percent,
                    expiries_years: None,
                    secondary: None,
                    ..
                },
            ) => selector == &self.selector && pct.to_bits() == value.to_bits(),
            (
                OperationSpec::HierarchyBaseCorrParallelPts {
                    target: selector,
                    points,
                },
                ScenarioMarketTarget::BaseCorrelation { .. },
                ShockMagnitude::BaseCorrelation {
                    value,
                    unit: ShockUnit::Absolute,
                    detachments_bp: None,
                    ..
                },
            ) => selector == &self.selector && points.to_bits() == value.to_bits(),
            (
                OperationSpec::HierarchyEquityPricePct {
                    target: selector,
                    pct,
                },
                ScenarioMarketTarget::EquityPrice { .. },
                ShockMagnitude::Equity(quote),
            ) => {
                selector == &self.selector
                    && pct.to_bits() == quote.value.to_bits()
                    && quote.unit == ShockUnit::Percent
            }
            _ => false,
        }
    }
}

impl crate::ApplicationReport {
    /// Verify the full candidate sequence against the original execution inputs.
    pub(crate) fn verify_hierarchy_selections<'a>(
        &self,
        spec: &'a crate::ScenarioSpec,
        opening_market: &MarketContext,
    ) -> Result<std::borrow::Cow<'a, [OperationSpec]>> {
        let expected =
            expand_hierarchy_operations(&spec.operations, opening_market, spec.resolution_mode)?;
        if self.user_operations != spec.operations.len()
            || self.expanded_operations != expected.operations.len()
            || self.hierarchy_selections != expected.hierarchy_selections
        {
            return Err(crate::Error::Validation(format!(
                "Scenario '{}' hierarchy selections or operation counts differ from the opening inputs",
                spec.id
            )));
        }
        Ok(expected.operations)
    }
}
