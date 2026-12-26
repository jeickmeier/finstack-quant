use super::regulatory_quotes::{RegulatoryQuoteReprice, reprice_rows};
use crate::valuation::{PortfolioValuationOptions, RequestedMetrics, value_portfolio_at};
use crate::{Error, Portfolio, Result};
use finstack_quant_calibration::recalibration::{
    CachedRecalibrationProvider, CalibrationQuoteCoordinate,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, TenorUnit};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    RateCalibrationCurveRole, RateCalibrationPillar, RateCalibrationQuote, RateCalibrationRecipe,
};
use finstack_quant_core::types::CurveId;
use finstack_quant_margin::regulatory::frtb::{
    FrtbSensitivities, params::girr::GIRR_DELTA_RISK_WEIGHTS,
};
use finstack_quant_valuations::instruments::MarketDependencies;
use finstack_quant_valuations::recalibration::{
    DiscountCurveRecalibrationRequest, QuoteBump, RateMarketRecalibrationRequest,
    RecalibrationProvider,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::collections::HashSet;
use std::sync::Arc;

/// The held and rebuilt views of an ordinary GIRR yield curve.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GirrQuoteSource {
    /// An independent discount curve, holding its pricing dependencies fixed.
    Discount {
        /// Exact discount-curve identifier.
        curve_id: CurveId,
    },
    /// A term projection curve, holding its discounting curve fixed.
    Projection {
        /// Exact term projection-curve identifier.
        curve_id: CurveId,
    },
    /// Reciprocal discount and projection views of the same OIS curve.
    LinkedOis {
        /// Discount representation of the OIS curve.
        discount_curve_id: CurveId,
        /// Projection representation of the same OIS curve.
        forward_curve_id: CurveId,
    },
}

/// Source and grouping for one qualified ordinary GIRR delta vertex.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GirrQuoteTarget {
    /// Risk currency used to bucket the factor, independent of PV currency.
    pub risk_currency: Currency,
    /// Exact grouping ID for this yield curve, preserving the regulated subcurve.
    pub risk_curve_id: CurveId,
    /// Qualified regulatory vertex, matching an admitted ordinary GIRR label.
    pub vertex: String,
    /// Curve representation, roles, and dependency replay basis.
    pub source: GirrQuoteSource,
    /// Recorded quote ID and exact contractual pillar of the target source.
    pub quote: CalibrationQuoteCoordinate,
}

impl GirrQuoteSource {
    /// Refit this curve with one recorded quote one basis point higher.
    fn shock(
        &self,
        provider: &CachedRecalibrationProvider,
        market: &Arc<MarketContext>,
        quote: &CalibrationQuoteCoordinate,
    ) -> Result<Arc<MarketContext>> {
        let bump = QuoteBump::RateQuoteBp {
            curve_id: self.primary_curve().clone(),
            quote_id: quote.quote_id.clone(),
            pillar_date: quote.pillar_date,
            bp: 1.0,
        };
        Ok(match self {
            Self::Discount { curve_id } => {
                let bumped =
                    provider.rebuild_discount_curve(&DiscountCurveRecalibrationRequest {
                        curve: market.get_discount(curve_id.as_str())?,
                        market: Arc::clone(market),
                        bump,
                    })?;
                Arc::new(market.as_ref().clone().insert(bumped)?)
            }
            Self::Projection { curve_id } => {
                let RateCalibrationCurveRole::Projection { discount_curve_id } =
                    self.recipe(market)?.role
                else {
                    return Err(Error::invalid_input(format!(
                        "GIRR source '{curve_id}' is not an independent projection curve"
                    )));
                };
                provider.rebuild_rate_market(
                    &RateMarketRecalibrationRequest::LinkedDiscountForward {
                        market: Arc::clone(market),
                        discount_curve_id,
                        forward_curve_id: curve_id.clone(),
                        bump,
                    },
                )?
            }
            Self::LinkedOis {
                discount_curve_id,
                forward_curve_id,
            } => {
                if market.get_overnight_projection_source(forward_curve_id)
                    != Some(discount_curve_id)
                {
                    return Err(Error::invalid_input(format!(
                        "GIRR source '{forward_curve_id}' is not a projection of OIS curve \
                         '{discount_curve_id}'"
                    )));
                }
                provider.rebuild_rate_market(&RateMarketRecalibrationRequest::SingleOis {
                    market: Arc::clone(market),
                    curve_id: discount_curve_id.clone(),
                    bump,
                })?
            }
        })
    }

    fn recipe(&self, market: &MarketContext) -> Result<RateCalibrationRecipe> {
        let recipe = match self {
            Self::Discount { curve_id }
            | Self::LinkedOis {
                discount_curve_id: curve_id,
                ..
            } => market
                .get_discount(curve_id.as_str())?
                .rate_calibration()
                .cloned(),
            Self::Projection { curve_id } => market
                .get_forward(curve_id.as_str())?
                .rate_calibration()
                .cloned(),
        };
        recipe.ok_or_else(|| {
            Error::invalid_input(format!(
                "No executed rate quote recipe on '{}'",
                self.primary_curve()
            ))
        })
    }

    fn primary_curve(&self) -> &CurveId {
        match self {
            Self::Discount { curve_id } | Self::Projection { curve_id } => curve_id,
            Self::LinkedOis {
                discount_curve_id, ..
            } => discount_curve_id,
        }
    }

    fn includes_discount(&self, id: &CurveId) -> bool {
        match self {
            Self::Discount { curve_id }
            | Self::LinkedOis {
                discount_curve_id: curve_id,
                ..
            } => curve_id == id,
            Self::Projection { .. } => false,
        }
    }

    fn includes_forward(&self, id: &CurveId) -> bool {
        match self {
            Self::Projection { curve_id }
            | Self::LinkedOis {
                forward_curve_id: curve_id,
                ..
            } => curve_id == id,
            Self::Discount { .. } => false,
        }
    }

    fn matches(&self, dependencies: &MarketDependencies) -> bool {
        dependencies
            .curves
            .discount_curves
            .iter()
            .any(|id| self.includes_discount(id))
            || dependencies
                .curves
                .forward_curves
                .iter()
                .any(|id| self.includes_forward(id))
    }
}

/// Signed FRTB GIRR contributions for one qualified quote and their position reprices.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GirrQuoteRisk {
    /// Exact regulatory target and source binding for every included reprice.
    pub target: GirrQuoteTarget,
    /// Position basis and signed contributions before aggregation.
    pub positions: Vec<RegulatoryQuoteReprice>,
}

/// Exact quote yield-delta input and auditable position evidence.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GirrQuoteDelta {
    /// Valuation date held fixed across all reprices.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Identifier of the trading book whose positions and sign were priced.
    pub portfolio_id: String,
    /// Content fingerprint of the center market, including its calibration evidence.
    pub market_hash: String,
    /// Content fingerprint of the chosen pricing configuration.
    pub pricing_hash: String,
    /// Aggregation inputs for the ordinary yield-curve component of GIRR.
    pub sensitivities: FrtbSensitivities,
    /// Position-level signed differences in input target order.
    pub quote_risk: Vec<GirrQuoteRisk>,
}

/// Derive the ordinary yield-curve component of FRTB GIRR delta from exact rate quotes.
///
/// # Arguments
/// * `portfolio` - Trading-book positions to value together at their stored as-of date and base currency.
/// * `market` - Held pricing and FX observations with accepted calibration executions for every requested rate quote.
/// * `pricing` - Valuation configuration shared by the unshocked and shocked trades.
/// * `targets` - Approved quote mappings covering every regulatory vertex for each dependent yield curve.
///
/// # Errors
/// Rejects duplicate coordinates, missing curves or regulated vertices, and incomplete repricing.
/// Also rejects a source whose accepted calibration includes a quote with no vertex target (for
/// example a 7Y swap): that quote stays fixed in every bump, so its risk would appear in no row.
/// Other components such as inflation and cross-currency basis require separately qualified inputs.
pub fn girr_quote_delta(
    portfolio: &Portfolio,
    market: &MarketContext,
    pricing: &FinstackConfig,
    targets: &[GirrQuoteTarget],
) -> Result<GirrQuoteDelta> {
    let groups = validate_targets(targets)?;
    for source in &groups {
        let recipe = source.recipe(market)?;
        let source_targets: Vec<_> = targets
            .iter()
            .filter(|target| &target.source == *source)
            .collect();
        for target in &source_targets {
            validate_quote_vertex(target, &recipe)?;
        }
        validate_quote_coverage(source.primary_curve(), &source_targets, &recipe)?;
    }
    let dependencies = portfolio
        .positions
        .iter()
        .map(|position| {
            Ok((
                &position.position_id,
                position.instrument.market_dependencies()?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    for (id, deps) in &dependencies {
        for discount in &deps.curves.discount_curves {
            if !groups
                .iter()
                .any(|source| source.includes_discount(discount))
            {
                return Err(Error::invalid_input(format!(
                    "Missing GIRR delta source for discount curve '{discount}' on position '{id}'"
                )));
            }
        }
        for forward in &deps.curves.forward_curves {
            if !groups.iter().any(|source| source.includes_forward(forward)) {
                return Err(Error::invalid_input(format!(
                    "Missing GIRR delta source for projection curve '{forward}' on position '{id}'"
                )));
            }
        }
    }

    let date = portfolio.as_of;
    let options = PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(Vec::new()),
    };
    let center = value_portfolio_at(portfolio, market, pricing, &options, date)?;
    let provider = CachedRecalibrationProvider::default();
    let shared_market = Arc::new(market.clone());
    let quote_risk = targets
        .iter()
        .map(|target| {
            let affected = dependencies
                .iter()
                .enumerate()
                .filter_map(|(index, (id, deps))| {
                    target.source.matches(deps).then_some((index, *id))
                })
                .collect::<Vec<_>>();
            if affected.is_empty() {
                return Err(Error::invalid_input(format!(
                    "No positions depend on GIRR delta curve '{}'",
                    target.risk_curve_id
                )));
            }
            let shocked_market = target
                .source
                .shock(&provider, &shared_market, &target.quote)?;
            Ok(GirrQuoteRisk {
                target: target.clone(),
                positions: reprice_rows(portfolio, &shocked_market, pricing, &center, &affected)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let sensitivities = girr_frtb_sensitivities(portfolio.base_currency, &quote_risk)?;
    Ok(GirrQuoteDelta {
        as_of: date,
        portfolio_id: portfolio.id.clone(),
        market_hash: finstack_quant_core::canonical::content_hash(market)?,
        pricing_hash: finstack_quant_core::canonical::content_hash(pricing)?,
        sensitivities,
        quote_risk,
    })
}

fn validate_targets(targets: &[GirrQuoteTarget]) -> Result<Vec<&GirrQuoteSource>> {
    let mut groups = Vec::new();
    let mut source_vertices = HashSet::new();
    let mut bindings = HashSet::new();
    let allowed: BTreeSet<_> = GIRR_DELTA_RISK_WEIGHTS
        .iter()
        .map(|(vertex, _)| *vertex)
        .collect();
    for target in targets {
        if &target.risk_curve_id != target.source.primary_curve()
            || !allowed.contains(target.vertex.as_str())
            || !source_vertices.insert((&target.source, target.vertex.as_str()))
            || !bindings.insert((&target.source, target.quote.quote_id.as_str()))
        {
            return Err(Error::invalid_input(format!(
                "Invalid or duplicate GIRR quote coordinate on curve '{}' at {}",
                target.risk_curve_id, target.vertex
            )));
        }
        if !groups.contains(&&target.source) {
            groups.push(&target.source);
        }
    }
    for source in &groups {
        for other in &groups {
            if source == other {
                continue;
            }
            if source.primary_curve() == other.primary_curve()
                || matches!(source, GirrQuoteSource::LinkedOis { forward_curve_id, .. } if other.includes_forward(forward_curve_id))
            {
                return Err(Error::invalid_input(format!(
                    "Overlapping GIRR quote replay sources on '{}'",
                    source.primary_curve()
                )));
            }
        }
        let mut currency = None;
        for target in targets.iter().filter(|target| &&target.source == source) {
            if currency
                .replace(target.risk_currency)
                .is_some_and(|observed| observed != target.risk_currency)
            {
                return Err(Error::invalid_input(format!(
                    "Conflicting GIRR risk currencies on curve '{}'",
                    source.primary_curve()
                )));
            }
        }
        for vertex in &allowed {
            if !source_vertices.contains(&(*source, *vertex)) {
                return Err(Error::invalid_input(format!(
                    "Missing GIRR delta vertex {vertex} on curve '{}'",
                    source.primary_curve()
                )));
            }
        }
    }
    Ok(groups)
}

fn girr_frtb_sensitivities(
    base_currency: Currency,
    rows: &[GirrQuoteRisk],
) -> Result<FrtbSensitivities> {
    let mut sensitivities = FrtbSensitivities::new(base_currency);
    let mut seen = HashSet::new();
    for row in rows {
        let target = &row.target;
        if !seen.insert((target.risk_currency, &target.risk_curve_id, &target.vertex)) {
            return Err(Error::invalid_input("Duplicate GIRR output coordinate"));
        }
        for position in &row.positions {
            sensitivities.add_girr_delta(
                target.risk_currency,
                target.risk_curve_id.clone(),
                &target.vertex,
                position.pnl_base_per_pp,
            )?;
        }
    }
    Ok(sensitivities)
}

/// Every quote of the source's accepted calibration must be a vertex target.
///
/// A bump re-bootstraps the curve with every other quote held, so a quote on
/// no regulatory vertex (a 7Y swap, a 1M deposit) pins its pillar in every
/// scenario and the risk around it appears in no GIRR row. Such a source is
/// rejected rather than allowed to under-report (MAR21 allocation of
/// off-vertex risk to adjacent vertices is not implemented).
fn validate_quote_coverage(
    curve_id: &CurveId,
    targets: &[&GirrQuoteTarget],
    recipe: &RateCalibrationRecipe,
) -> Result<()> {
    let Some(execution) = recipe.execution.as_ref() else {
        return Ok(());
    };
    for binding in &execution.bindings {
        let targeted = targets.iter().any(|target| {
            target.quote.quote_id == binding.quote_id
                && target.quote.pillar_date == binding.pillar_date
        });
        if !targeted {
            return Err(Error::invalid_input(format!(
                "Quote '{}' calibrates GIRR curve '{curve_id}' but maps to no regulated \
                 vertex; its risk would be held fixed in every vertex bump",
                binding.quote_id
            )));
        }
    }
    Ok(())
}

fn validate_quote_vertex(target: &GirrQuoteTarget, recipe: &RateCalibrationRecipe) -> Result<()> {
    let invalid = || {
        Error::invalid_input(format!(
            "Quote '{}' does not establish the {} regulated vertex in {} on curve '{}'",
            target.quote.quote_id, target.vertex, target.risk_currency, target.risk_curve_id
        ))
    };
    if recipe.currency != target.risk_currency {
        return Err(invalid());
    }
    let execution = recipe
        .execution
        .as_ref()
        .filter(|execution| execution.accepted)
        .ok_or_else(invalid)?;
    let position = execution
        .bindings
        .iter()
        .position(|binding| {
            binding.quote_id == target.quote.quote_id
                && binding.pillar_date == target.quote.pillar_date
        })
        .ok_or_else(invalid)?;
    let Some(
        RateCalibrationQuote::Deposit { pillar, .. } | RateCalibrationQuote::Swap { pillar, .. },
    ) = recipe.quotes.get(position)
    else {
        return Err(invalid());
    };
    let RateCalibrationPillar::Tenor(tenor) = pillar else {
        return Err(invalid());
    };
    let months = match tenor.unit() {
        TenorUnit::Months => tenor.count(),
        TenorUnit::Years => tenor.count() * 12,
        _ => return Err(invalid()),
    };
    let expected = match target.vertex.as_str() {
        "0.25Y" => 3,
        "0.5Y" => 6,
        years => years
            .strip_suffix('Y')
            .and_then(|text| text.parse::<u32>().ok())
            .and_then(|value| value.checked_mul(12))
            .ok_or_else(invalid)?,
    };
    if months != expected {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::position::{Position, PositionUnit};
    use crate::types::Entity;
    use finstack_quant_calibration::api::{engine::calibrate, schema::CalibrationEnvelope};
    use finstack_quant_core::math::Compounding;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
    use serde_json::json;
    use time::macros::date;

    /// GBP-SONIA discount curve bootstrapped from 5.7% deposits at `pillars`.
    fn gbp_deposit_market(pillars: &[(&str, u32, &str)]) -> MarketContext {
        let market_data: Vec<_> = pillars
            .iter()
            .map(|(label, count, unit)| {
                json!({
                    "kind": "rate_quote", "type": "deposit", "id": label, "index": "GBP-SONIA-OIS",
                    "pillar": {"tenor": {"count": count, "unit": unit}}, "rate": 0.057
                })
            })
            .collect();
        let labels: Vec<_> = pillars.iter().map(|(label, _, _)| *label).collect();
        let calibration: CalibrationEnvelope = serde_json::from_value(json!({
            "schema": "finstack_quant.calibration/1",
            "plan": {
                "id": "gbp", "quote_sets": {"gbp": labels},
                "steps": [{
                    "id": "GBP-SONIA", "quote_set": "gbp", "kind": "discount",
                    "curve_id": "GBP-SONIA", "currency": "GBP", "base_date": "2025-01-02",
                    "method": "bootstrap", "interpolation": "log_linear", "extrapolation": "extend",
                    "conventions": {"curve_day_count": "act_365f"}
                }],
                "settings": {}
            },
            "market_data": market_data
        }))
        .expect("valid schema");
        MarketContext::try_from(
            calibrate(&calibration)
                .expect("qualified deposit fit")
                .result
                .final_market,
        )
        .expect("market context")
    }

    /// S10 (audit F3-2): a curve calibrated with a quote that sits on no
    /// regulatory vertex (here 7Y) keeps that pillar fixed in every vertex
    /// bump, so the risk near 7Y lands in no GIRR row at all. A source whose
    /// accepted calibration has an untargeted quote must be rejected, not
    /// silently under-report.
    #[test]
    fn off_vertex_calibration_quote_is_rejected() {
        let as_of = date!(2025 - 01 - 02);
        let market = gbp_deposit_market(&[
            ("0.25Y", 3, "months"),
            ("0.5Y", 6, "months"),
            ("1Y", 1, "years"),
            ("2Y", 2, "years"),
            ("3Y", 3, "years"),
            ("5Y", 5, "years"),
            ("7Y", 7, "years"),
            ("10Y", 10, "years"),
            ("15Y", 15, "years"),
            ("20Y", 20, "years"),
            ("30Y", 30, "years"),
        ]);
        let discount = market.get_discount("GBP-SONIA").expect("discount");
        let execution = discount
            .rate_calibration()
            .expect("recipe")
            .execution
            .as_ref()
            .expect("execution");
        let targets = execution
            .bindings
            .iter()
            .filter(|binding| binding.quote_id != "7Y")
            .map(|binding| GirrQuoteTarget {
                risk_currency: Currency::GBP,
                risk_curve_id: "GBP-SONIA".into(),
                vertex: binding.quote_id.clone(),
                source: GirrQuoteSource::Discount {
                    curve_id: "GBP-SONIA".into(),
                },
                quote: CalibrationQuoteCoordinate {
                    quote_id: binding.quote_id.clone(),
                    pillar_date: binding.pillar_date,
                },
            })
            .collect::<Vec<_>>();
        assert_eq!(targets.len(), 10);
        let bond = Bond::zero_coupon(
            "ZC7",
            Money::new(100_000.0, Currency::GBP).expect("principal"),
            as_of,
            date!(2032 - 01 - 02),
            Compounding::Periodic(std::num::NonZeroU32::MIN),
            "GBP-SONIA",
        )
        .expect("bond");
        let portfolio = Portfolio::builder("rates")
            .base_currency(Currency::GBP)
            .as_of(as_of)
            .entity(Entity::new("RATES"))
            .position(
                Position::new(
                    "LONG",
                    "RATES",
                    "ZC7",
                    Arc::new(bond),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("position"),
            )
            .build()
            .expect("book");

        let error = girr_quote_delta(&portfolio, &market, &FinstackConfig::default(), &targets)
            .expect_err("the 7Y quote has no GIRR vertex target");
        assert!(error.to_string().contains("7Y"), "{error}");
    }

    /// S10 (audit F3-1): every bond carries non-securitisation CSR under
    /// MAR21, but the only CSR source here is single-name CDS. A bond admitted
    /// for GIRR must therefore be reported as missing its CSR bridge, not
    /// counted as fully mapped with CSR capital silently zero.
    #[test]
    fn admitted_bond_is_reported_missing_csr() {
        use crate::margin::frtb::{
            OrdinaryDeltaStatus, PortfolioFrtbConfig, portfolio_frtb_sensitivities,
        };
        let as_of = date!(2025 - 01 - 02);
        let market = gbp_deposit_market(&[
            ("0.25Y", 3, "months"),
            ("0.5Y", 6, "months"),
            ("1Y", 1, "years"),
            ("2Y", 2, "years"),
            ("3Y", 3, "years"),
            ("5Y", 5, "years"),
            ("10Y", 10, "years"),
            ("15Y", 15, "years"),
            ("20Y", 20, "years"),
            ("30Y", 30, "years"),
        ]);
        let discount = market.get_discount("GBP-SONIA").expect("discount");
        let girr_targets = discount
            .rate_calibration()
            .expect("recipe")
            .execution
            .as_ref()
            .expect("execution")
            .bindings
            .iter()
            .map(|binding| GirrQuoteTarget {
                risk_currency: Currency::GBP,
                risk_curve_id: "GBP-SONIA".into(),
                vertex: binding.quote_id.clone(),
                source: GirrQuoteSource::Discount {
                    curve_id: "GBP-SONIA".into(),
                },
                quote: CalibrationQuoteCoordinate {
                    quote_id: binding.quote_id.clone(),
                    pillar_date: binding.pillar_date,
                },
            })
            .collect();
        let bond = Bond::zero_coupon(
            "ZC",
            Money::new(100_000.0, Currency::GBP).expect("principal"),
            as_of,
            date!(2030 - 01 - 02),
            Compounding::Periodic(std::num::NonZeroU32::MIN),
            "GBP-SONIA",
        )
        .expect("bond");
        let portfolio = Portfolio::builder("rates")
            .base_currency(Currency::GBP)
            .as_of(as_of)
            .entity(Entity::new("RATES"))
            .position(
                Position::new(
                    "BOND",
                    "RATES",
                    "ZC",
                    Arc::new(bond),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("position"),
            )
            .build()
            .expect("book");
        let report = portfolio_frtb_sensitivities(
            &portfolio,
            &market,
            &FinstackConfig::default(),
            &PortfolioFrtbConfig {
                girr_targets,
                csr_sources: Vec::new(),
            },
        )
        .expect("GIRR route");
        // GIRR is computed for the bond...
        assert_eq!(report.positions_mapped, 1);
        assert!(!report.sensitivities.girr_delta.is_empty());
        // ...and its missing CSR is disclosed.
        let unmapped: Vec<_> = report
            .positions_unmapped
            .iter()
            .map(|entry| (entry.position_id.as_str(), &entry.reason))
            .collect();
        assert!(
            matches!(
                unmapped.as_slice(),
                [("BOND", OrdinaryDeltaStatus::MissingCsrBridge)]
            ),
            "{unmapped:?}"
        );
    }

    #[test]
    fn one_year_quote_reprices_a_signed_position_and_preserves_the_market() {
        let as_of = date!(2025 - 01 - 02);
        let pillars = [
            ("0.25Y", 3, "months"),
            ("0.5Y", 6, "months"),
            ("1Y", 1, "years"),
            ("2Y", 2, "years"),
            ("3Y", 3, "years"),
            ("5Y", 5, "years"),
            ("10Y", 10, "years"),
            ("15Y", 15, "years"),
            ("20Y", 20, "years"),
            ("30Y", 30, "years"),
        ];
        let market_data = pillars.map(|(label, count, unit)| {
            json!({
                "kind": "rate_quote", "type": "deposit", "id": label, "index": "GBP-SONIA-OIS",
                "pillar": {"tenor": {"count": count, "unit": unit}}, "rate": 0.057
            })
        });
        let calibration: CalibrationEnvelope = serde_json::from_value(json!({
            "schema": "finstack_quant.calibration/1",
            "plan": {
                "id": "gbp", "quote_sets": {"gbp": pillars.map(|(label, _, _)| label)},
                "steps": [{
                    "id": "GBP-SONIA", "quote_set": "gbp", "kind": "discount",
                    "curve_id": "GBP-SONIA", "currency": "GBP", "base_date": "2025-01-02",
                    "method": "bootstrap", "interpolation": "log_linear", "extrapolation": "extend",
                    "conventions": {"curve_day_count": "act_365f"}
                }],
                "settings": {}
            },
            "market_data": market_data
        }))
        .expect("valid schema");
        let market = MarketContext::try_from(
            calibrate(&calibration)
                .expect("qualified deposit fit")
                .result
                .final_market,
        )
        .expect("market context");
        let discount = market.get_discount("GBP-SONIA").expect("discount");
        let execution = discount
            .rate_calibration()
            .expect("recipe")
            .execution
            .as_ref()
            .expect("execution");
        let mut targets = execution
            .bindings
            .iter()
            .map(|binding| GirrQuoteTarget {
                risk_currency: Currency::GBP,
                risk_curve_id: "GBP-SONIA".into(),
                vertex: binding.quote_id.clone(),
                source: GirrQuoteSource::Discount {
                    curve_id: "GBP-SONIA".into(),
                },
                quote: CalibrationQuoteCoordinate {
                    quote_id: binding.quote_id.clone(),
                    pillar_date: binding.pillar_date,
                },
            })
            .collect::<Vec<_>>();

        let principal = Money::new(100_000.0, Currency::GBP).expect("principal");
        let bond = Bond::zero_coupon(
            "ZC",
            principal,
            as_of,
            date!(2026 - 01 - 02),
            Compounding::Periodic(std::num::NonZeroU32::MIN),
            "GBP-SONIA",
        )
        .expect("bond");
        let position = Position::new(
            "SHORT",
            "RATES",
            "ZC",
            Arc::new(bond),
            -2.0,
            PositionUnit::Units,
        )
        .expect("short position");
        let portfolio = Portfolio::builder("rates")
            .base_currency(Currency::GBP)
            .as_of(as_of)
            .entity(Entity::new("RATES"))
            .position(position)
            .build()
            .expect("book");
        let pricing = FinstackConfig::default();
        let before = finstack_quant_core::canonical::content_hash(&market).expect("market hash");

        let result = girr_quote_delta(&portfolio, &market, &pricing, &targets)
            .expect("exact quote repricing");
        assert_eq!(result.market_hash, before);
        assert_eq!(result.sensitivities.girr_delta.len(), 10);
        let one_year = result
            .quote_risk
            .iter()
            .find(|row| row.target.vertex == "1Y")
            .expect("1Y risk");
        // Short GBP 200k, one-year simple deposit from 5.70% to 5.71%.
        // Two pence per bp allow for the calibrated pillar tolerance.
        assert!(
            (one_year.positions[0].pnl_native_per_bp.amount() - 17.899419047506804).abs() < 0.02
        );
        assert!((one_year.positions[0].pnl_base_per_pp - 1789.9419047506804).abs() < 2.);
        assert_eq!(
            finstack_quant_core::canonical::content_hash(&market).expect("unchanged hash"),
            before
        );

        // This curve has no overnight projection view to move with it.
        let linked: Vec<_> = targets
            .iter()
            .cloned()
            .map(|target| GirrQuoteTarget {
                source: GirrQuoteSource::LinkedOis {
                    discount_curve_id: "GBP-SONIA".into(),
                    forward_curve_id: "GBP-SONIA-VIEW".into(),
                },
                ..target
            })
            .collect();
        assert!(
            girr_quote_delta(&portfolio, &market, &pricing, &linked)
                .expect_err("unlinked projection")
                .to_string()
                .contains("GBP-SONIA-VIEW")
        );

        let original_quote = targets[0].quote.clone();
        targets[0].quote = targets[1].quote.clone();
        targets[1].quote = original_quote;
        assert!(
            girr_quote_delta(&portfolio, &market, &pricing, &targets)
                .expect_err("swapped binding")
                .to_string()
                .contains("regulated vertex")
        );
        targets.pop();
        assert!(
            girr_quote_delta(&portfolio, &market, &pricing, &targets)
                .expect_err("missing vertex")
                .to_string()
                .contains("Missing GIRR delta vertex")
        );
    }
}
