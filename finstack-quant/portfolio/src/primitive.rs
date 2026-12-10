//! Primitive exposure reporting across direct and composite positions.

use crate::Portfolio;
use crate::error::{Error, Result};
use crate::evaluation::try_map_positions;
use crate::fx::spot_rate_to_base;
use crate::metrics::checked_contribution;
use crate::position::Position;
use crate::types::PositionId;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::composite::CompositeInstrument;
use finstack_quant_valuations::instruments::json_loader::InstrumentEnvelope;
use finstack_quant_valuations::instruments::json_loader::instrument_json_of;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::{MetricAggregation, MetricBasis, MetricId};
use finstack_quant_valuations::results::ValuationDetails;
use finstack_quant_valuations::results::composite::{PrimitiveAggregate, PrimitiveExposure};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, btree_map::Entry};
use std::sync::Arc;

/// One primitive exposure path traced back to its owning portfolio position.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PortfolioPrimitivePath {
    /// Portfolio position containing the direct instrument or root composite.
    pub position_id: PositionId,
    /// Composite and leg identifiers ending at the primitive instrument.
    pub path: Vec<String>,
    /// Primitive instrument identifier.
    pub instrument_id: InstrumentId,
    /// Canonical primitive instrument type discriminator.
    pub instrument_type: String,
    /// Signed primitive quantity after position and nested-leg scaling.
    pub quantity: f64,
    /// Signed primitive value in portfolio base currency.
    pub value: Money,
    /// Additive measures, with money in base currency and quantities in factor units.
    pub measures: IndexMap<MetricId, f64>,
}

/// Net and gross portfolio exposure for one primitive instrument identifier.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PortfolioPrimitiveAggregate {
    /// Primitive instrument identifier.
    pub instrument_id: InstrumentId,
    /// Canonical primitive instrument type discriminator.
    pub instrument_type: String,
    /// Algebraic primitive quantity across all positions and paths.
    pub net_quantity: f64,
    /// Sum of absolute primitive path quantities.
    pub gross_quantity: f64,
    /// Algebraic primitive value in portfolio base currency.
    pub net_value: Money,
    /// Sum of absolute primitive path values in portfolio base currency.
    pub gross_value: Money,
    /// Algebraic additive risk by metric.
    pub net_measures: IndexMap<MetricId, f64>,
    /// Sum of absolute additive risk by metric.
    pub gross_measures: IndexMap<MetricId, f64>,
}

/// Portfolio primitive decomposition retaining both path and concentration views.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PortfolioPrimitiveExposureReport {
    /// Reporting currency for PV and monetary risk. Quantities retain their factor units.
    pub base_currency: Currency,
    /// Position-aware primitive paths before overlap netting.
    pub paths: Vec<PortfolioPrimitivePath>,
    /// Net and gross aggregates ordered by primitive identifier.
    pub aggregates: Vec<PortfolioPrimitiveAggregate>,
}

/// Decompose every portfolio position into primitive economic exposures.
///
/// Direct instruments produce one primitive path. Composite positions recurse
/// through frozen resolved quantities, and the portfolio position scale
/// multiplies every resulting quantity, value, and additive risk amount.
/// Instruments sharing an identifier must also share an identical canonical
/// definition so concentration cannot silently combine unlike contracts.
///
/// # Arguments
///
/// * `portfolio` - Portfolio whose direct and composite positions are decomposed.
/// * `market` - Complete market context used for primitive valuation and FX.
/// * `metrics` - Additive risk metrics to report; non-additive metrics are rejected.
///
/// # Errors
///
/// Returns an error for conflicting primitive definitions, non-additive metrics,
/// missing market or FX inputs, invalid composites, or valuation failures.
pub fn primitive_exposures(
    portfolio: &Portfolio,
    market: &MarketContext,
    metrics: &[MetricId],
) -> Result<PortfolioPrimitiveExposureReport> {
    // One provider for the whole decomposition, as portfolio valuation does,
    // so quote-recalibrated metrics (cs01, bucketed DV01) are available.
    let options = finstack_quant_calibration::recalibration::pricing_options();
    let rows = try_map_positions(portfolio.positions(), |position| {
        position_primitive_report(portfolio, position, market, metrics, &options)
    })?;
    let paths: Vec<_> = rows.into_iter().flatten().collect();
    let aggregates = aggregate_paths(portfolio.base_currency, &paths)?;
    Ok(PortfolioPrimitiveExposureReport {
        base_currency: portfolio.base_currency,
        aggregates,
        paths: paths.into_iter().map(|path| path.row).collect(),
    })
}

// Runtime evidence lives only through reduction. The owner is the actual
// priced child, including metric defaults inherited from nested composites.
struct PricedPath {
    row: PortfolioPrimitivePath,
    owner: Arc<dyn Instrument>,
    bases: Arc<IndexMap<MetricId, MetricBasis>>,
    theta_days: Option<f64>,
}

fn position_primitive_report(
    portfolio: &Portfolio,
    position: &Position,
    market: &MarketContext,
    metrics: &[MetricId],
    options: &PricingOptions,
) -> Result<Vec<PricedPath>> {
    let instrument = position.instrument.as_ref();
    let composite = instrument.as_any().is::<CompositeInstrument>();
    let registry = options
        .metric_registry
        .as_deref()
        .unwrap_or_else(|| instrument.family().metrics());
    if !composite {
        for id in metrics {
            if registry
                .metric_basis(id, instrument)
                .is_none_or(|basis| basis.aggregation == MetricAggregation::PositionOnly)
            {
                return Err(Error::invalid_input(format!(
                    "metric '{id}' is non-additive on primitive '{}'",
                    instrument.id()
                )));
            }
        }
    }

    let mut pricing = options.clone();
    if !metrics.is_empty() {
        pricing.instrument_owner = Some(Arc::clone(&position.instrument));
    }
    let result = instrument
        .price_with_metrics(market, portfolio.as_of, metrics, pricing)
        .map_err(|err| {
            Error::valuation(position.position_id.clone(), err.kind(), err.to_string())
        })?;
    let theta_days = result.measures.get(&MetricId::ThetaPeriodDays).copied();
    let (exposures, bases) = match result.details {
        Some(ValuationDetails::Composite(details)) => {
            (details.exposures.paths, details.metric_bases)
        }
        _ if composite => {
            return Err(Error::invalid_input(
                "missing composite primitive exposures",
            ));
        }
        _ => {
            let bases = registry.metric_bases_in_market(result.measures.keys(), instrument, market);
            let direct = PrimitiveExposure {
                path: vec![instrument.id().to_owned()],
                instrument_id: InstrumentId::new(instrument.id()),
                instrument_type: instrument.key().as_str().to_owned(),
                quantity: 1.0,
                value: result.value,
                measures: result.measures,
                instrument: Some(Arc::clone(&position.instrument)),
                metric_defaults: Default::default(),
            };
            (vec![direct], bases)
        }
    };
    let bases = Arc::new(bases);
    let scale = position.scale_factor();
    // Nested leg quantities and internal FX are included in the canonical
    // exposure. Resolve one reporting spot for this position's PV and risk.
    let fx = spot_rate_to_base(
        result.value.currency(),
        portfolio.as_of,
        market,
        portfolio.base_currency,
    )?;
    let mut paths = Vec::with_capacity(exposures.len());
    for exposure in exposures {
        let owner = exposure
            .instrument
            .ok_or_else(|| Error::invalid_input("missing priced primitive owner"))?;
        if exposure.value.currency() != result.value.currency() {
            return Err(Error::invalid_input(
                "primitive exposure has inconsistent reporting currency",
            ));
        }
        let mut measures = IndexMap::with_capacity(exposure.measures.len());
        let mut horizon = None;
        for (id, amount) in exposure.measures {
            let Some(basis) = bases.get(&id).filter(|basis| basis.is_additive(&id)) else {
                continue;
            };
            if basis.aggregation == MetricAggregation::ThetaPeriodMoney {
                horizon = Some(crate::metrics::theta_horizon(
                    theta_days,
                    amount,
                    &id,
                    &position.position_id,
                )?);
            }
            let rate = if basis.aggregation == MetricAggregation::FactorQuantity {
                1.0
            } else {
                fx
            };
            measures.insert(id, checked_contribution(amount, scale, rate)?);
        }
        paths.push(PricedPath {
            owner,
            bases: Arc::clone(&bases),
            theta_days: horizon,
            row: PortfolioPrimitivePath {
                position_id: position.position_id.clone(),
                path: exposure.path,
                instrument_id: exposure.instrument_id,
                instrument_type: exposure.instrument_type,
                quantity: checked_contribution(exposure.quantity, scale, 1.0)?,
                value: Money::from_model_value(
                    checked_contribution(exposure.value.amount(), scale, fx)?,
                    portfolio.base_currency,
                )?,
                measures,
            },
        });
    }
    Ok(paths)
}

fn definition_hash(instrument: &dyn Instrument) -> Result<String> {
    let definition = instrument_json_of(instrument)
        .ok_or_else(|| Error::invalid_input("repeated primitive lacks a canonical definition"))?;
    Ok(InstrumentEnvelope::new(definition).content_hash()?)
}

struct PrimitiveGroup<'a> {
    first: &'a PricedPath,
    hash: Option<String>,
    rows: Vec<&'a PortfolioPrimitivePath>,
}

impl<'a> PrimitiveGroup<'a> {
    fn add(&mut self, path: &'a PricedPath) -> Result<()> {
        let first = self.first;
        let id = &path.row.instrument_id;
        if first.theta_days != path.theta_days
            || first.row.measures.len() != path.row.measures.len()
            || first.row.measures.keys().any(|key| {
                !path.row.measures.contains_key(key) || first.bases.get(key) != path.bases.get(key)
            })
        {
            return Err(Error::invalid_input(format!(
                "primitive instrument id '{id}' has incompatible metric bases across portfolio positions"
            )));
        }
        // Arc identity proves matching terms. Different owners require a
        // canonical comparison only when their identifiers collide.
        if !Arc::ptr_eq(&first.owner, &path.owner) {
            if self.hash.is_none() {
                self.hash = Some(definition_hash(first.owner.as_ref())?);
            }
            if self.hash.as_ref() != Some(&definition_hash(path.owner.as_ref())?) {
                return Err(Error::invalid_input(format!(
                    "primitive instrument id '{id}' has conflicting definitions across portfolio positions"
                )));
            }
        }
        self.rows.push(&path.row);
        Ok(())
    }
}

fn aggregate_paths(
    base_currency: Currency,
    paths: &[PricedPath],
) -> Result<Vec<PortfolioPrimitiveAggregate>> {
    let mut groups = BTreeMap::<&str, PrimitiveGroup<'_>>::new();
    for path in paths {
        match groups.entry(path.row.instrument_id.as_str()) {
            Entry::Vacant(entry) => {
                entry.insert(PrimitiveGroup {
                    first: path,
                    hash: None,
                    rows: vec![&path.row],
                });
            }
            Entry::Occupied(mut entry) => entry.get_mut().add(path)?,
        }
    }
    groups
        .into_values()
        .map(|group| {
            let first = &group.first.row;
            let total = PrimitiveAggregate::from_paths(
                first.instrument_id.clone(),
                first.instrument_type.clone(),
                base_currency,
                group
                    .rows
                    .into_iter()
                    .map(|row| (row.quantity, row.value, &row.measures)),
            )?;
            Ok(PortfolioPrimitiveAggregate {
                instrument_id: total.instrument_id,
                instrument_type: total.instrument_type,
                net_quantity: total.net_quantity,
                gross_quantity: total.gross_quantity,
                net_value: total.net_value,
                gross_value: total.gross_value,
                net_measures: total.net_measures,
                gross_measures: total.gross_measures,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::position::{Position, PositionUnit};
    use crate::types::Entity;
    use finstack_quant_valuations::instruments::composite::CompositeInstrument;
    use time::macros::date;

    #[test]
    fn same_owner_still_requires_compatible_risk_and_checked_sums() -> Result<()> {
        use finstack_quant_valuations::instruments::equity::spot::Equity;
        use finstack_quant_valuations::metrics::ShockBasis;
        let owner: Arc<dyn Instrument> =
            Arc::new(Equity::new("SHARED", "EQ", Currency::USD).with_quoted_spot(100.0));
        let path = |quantity: f64, shock| PricedPath {
            owner: Arc::clone(&owner),
            bases: Arc::new(
                [(
                    MetricId::Dv01,
                    MetricBasis::new(MetricAggregation::NativeMoney, shock),
                )]
                .into(),
            ),
            theta_days: None,
            row: PortfolioPrimitivePath {
                position_id: PositionId::new("P"),
                path: vec!["SHARED".into()],
                instrument_id: InstrumentId::new("SHARED"),
                instrument_type: "equity".into(),
                quantity,
                value: Money::from((0_i64, Currency::USD)),
                measures: [(MetricId::Dv01, quantity)].into(),
            },
        };
        let direct = ShockBasis::DirectRate;
        let paths = [1e16, 1.0, -1e16].map(|amount| path(amount, direct));
        let aggregate = aggregate_paths(Currency::USD, &paths)?;
        assert_eq!(aggregate[0].net_quantity, 1.0);
        assert_eq!(aggregate[0].net_measures["dv01"], 1.0);
        let conflict = [path(1.0, direct), path(-1.0, ShockBasis::RateQuote)];
        assert!(
            aggregate_paths(Currency::USD, &conflict)
                .unwrap_err()
                .to_string()
                .contains("incompatible metric bases")
        );
        let overflow = [path(f64::MAX, direct), path(-f64::MAX, direct)];
        assert!(aggregate_paths(Currency::USD, &overflow).is_err());
        Ok(())
    }

    #[test]
    fn conflicting_definitions_across_position_workers_are_rejected() -> Result<()> {
        use finstack_quant_valuations::instruments::equity::spot::Equity;

        let mut builder = Portfolio::builder("PORTFOLIO")
            .base_currency(Currency::USD)
            .as_of(date!(2025 - 01 - 01))
            .entity(Entity::new("ENTITY"));
        for i in 0..64 {
            let spot = if i == 63 { 101.0 } else { 100.0 };
            let equity = Equity::new("SHARED", "EQ", Currency::USD).with_quoted_spot(spot);
            builder = builder.position(Position::new(
                format!("P{i}"),
                "ENTITY",
                "SHARED",
                Arc::new(equity),
                1.0,
                PositionUnit::Units,
            )?);
        }
        let error = primitive_exposures(&builder.build()?, &MarketContext::new(), &[])
            .expect_err("the final position conflicts with the first");
        assert!(
            error
                .to_string()
                .contains("'SHARED' has conflicting definitions")
        );
        Ok(())
    }

    #[test]
    fn overlapping_composite_and_direct_positions_report_net_and_gross() -> Result<()> {
        let composite = CompositeInstrument::example()?;
        let direct = composite.spec.legs[0]
            .instrument
            .as_ref()
            .clone()
            .into_boxed()?;
        let direct_id = direct.id().to_string();
        let composite_position = Position::new(
            "P-COMPOSITE",
            "ENTITY",
            composite.spec.id.to_string(),
            Arc::new(composite),
            2.0,
            PositionUnit::Units,
        )?;
        let direct_position = Position::new(
            "P-DIRECT",
            "ENTITY",
            direct_id,
            Arc::from(direct),
            -2.0,
            PositionUnit::Units,
        )?;
        let portfolio = Portfolio::builder("PORTFOLIO")
            .base_currency(Currency::USD)
            .as_of(date!(2025 - 01 - 01))
            .entity(Entity::new("ENTITY"))
            .position(composite_position)
            .position(direct_position)
            .build()?;

        let report = primitive_exposures(&portfolio, &MarketContext::new(), &[])?;
        let long = report
            .aggregates
            .iter()
            .find(|aggregate| aggregate.instrument_id.as_str() == "COMPOSITE-LONG")
            .ok_or_else(|| Error::invalid_input("missing long primitive aggregate"))?;
        assert_eq!(long.net_quantity, 0.0);
        assert_eq!(long.gross_quantity, 4.0);
        assert_eq!(long.net_value.amount(), 0.0);
        assert_eq!(long.gross_value.amount(), 400.0);
        Ok(())
    }
}
