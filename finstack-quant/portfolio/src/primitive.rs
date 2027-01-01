//! Primitive exposure reporting across direct and composite positions.

use std::borrow::Cow;
use std::collections::{BTreeMap, btree_map::Entry};
use std::sync::Arc;

use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, instrument_json_of};
use finstack_quant_valuations::metrics::{MetricAggregation, MetricBasis, MetricId};
use finstack_quant_valuations::pricer::InstrumentType;
use finstack_quant_valuations::results::ValuationDetails;
use finstack_quant_valuations::results::composite::PrimitiveAggregate;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::Portfolio;
use crate::error::{Error, Result};
use crate::evaluation::{EvaluationProfile, PortfolioEvaluationPlan, PositionExecution};
use crate::metrics::{checked_contribution, fx_rate_for_position};
use crate::position::Position;
use crate::types::PositionId;
use crate::valuation::PositionValue;

/// One primitive exposure path traced back to its owning portfolio position.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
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

/// Portfolio primitive decomposition retaining both path and concentration views.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PortfolioPrimitiveExposureReport {
    /// Reporting currency for PV and monetary risk. Quantities retain their factor units.
    pub base_currency: Currency,
    /// Position-aware primitive paths before overlap netting.
    pub paths: Vec<PortfolioPrimitivePath>,
    /// Net and gross aggregates ordered by primitive identifier.
    pub aggregates: Vec<PrimitiveAggregate>,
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
/// * `config` - Pricing and sensitivity configuration (for example DV01 bucket tenors and rounding).
/// * `metrics` - Additive risk metrics to report; non-additive metrics are rejected.
///
/// # Errors
///
/// Returns an error for conflicting primitive definitions, non-additive metrics,
/// missing market or FX inputs, invalid composites, or valuation failures.
pub fn primitive_exposures(
    portfolio: &Portfolio,
    market: &MarketContext,
    config: &FinstackConfig,
    metrics: &[MetricId],
) -> Result<PortfolioPrimitiveExposureReport> {
    validate_additive_metrics(portfolio, metrics)?;

    let mut plan = PortfolioEvaluationPlan::new(config);
    let market_state = plan.register_market(Cow::Borrowed(market), portfolio.as_of);
    let portfolio_state = plan.register_portfolio(Cow::Borrowed(portfolio));
    let profile = EvaluationProfile::strict_metrics(metrics);
    let evaluation = plan.register_evaluation(
        market_state,
        portfolio_state,
        profile,
        PositionExecution::Auto,
    )?;
    let valuation = plan.execute().take_valuation(evaluation)?;

    let mut paths = Vec::with_capacity(portfolio.positions().len());
    for position in portfolio.positions() {
        let row = valuation
            .position_values
            .get(&position.position_id)
            .ok_or_else(|| {
                Error::invalid_input(format!(
                    "missing valuation row for position '{}'",
                    position.position_id
                ))
            })?;
        extract_position_paths(portfolio.base_currency, position, row, &mut paths)?;
    }

    let aggregates = aggregate_paths(portfolio.base_currency, &paths)?;
    Ok(PortfolioPrimitiveExposureReport {
        base_currency: portfolio.base_currency,
        aggregates,
        paths: paths.into_iter().map(|path| path.row).collect(),
    })
}

fn is_composite_only_metric(id: &MetricId) -> bool {
    *id == MetricId::HVar
        || *id == MetricId::ExpectedShortfall
        || *id == MetricId::Breakeven
        || *id == MetricId::ThetaPeriodDays
        || *id == MetricId::CarryPeriodDays
}

fn validate_additive_metrics(portfolio: &Portfolio, metrics: &[MetricId]) -> Result<()> {
    if metrics.is_empty() {
        return Ok(());
    }
    let registry = finstack_quant_valuations::pricer::STANDARD.metrics();
    for position in portfolio.positions() {
        let instrument = position.instrument.as_ref();
        let is_composite = instrument.key() == InstrumentType::Composite;
        for id in metrics {
            if is_composite_only_metric(id) {
                let kind = if is_composite {
                    "composite"
                } else {
                    "primitive"
                };
                return Err(Error::invalid_input(format!(
                    "metric '{id}' is non-additive on {kind} '{}'",
                    instrument.id()
                )));
            }
        }
        let applicable = instrument.applicable_metrics(metrics, registry);
        if is_composite {
            for id in metrics {
                if !applicable.contains(id) {
                    instrument.validate_invariants().map_err(|err| {
                        Error::valuation(position.position_id.clone(), err.kind(), err.to_string())
                    })?;
                    return Err(Error::invalid_input(format!(
                        "metric '{id}' is non-additive on composite '{}'",
                        instrument.id()
                    )));
                }
            }
        } else {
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
                if !applicable.contains(id) {
                    return Err(Error::invalid_input(format!(
                        "metric '{id}' is not applicable to primitive '{}'",
                        instrument.id()
                    )));
                }
            }
        }
    }
    Ok(())
}

// Runtime evidence lives only through reduction. The owner is the actual
// priced child, including metric defaults inherited from nested composites.
struct PricedPath {
    row: PortfolioPrimitivePath,
    owner: Arc<dyn Instrument>,
    bases: Arc<IndexMap<MetricId, MetricBasis>>,
    theta_days: Option<f64>,
    carry_days: Option<f64>,
}

fn is_carry_metric(id: &MetricId) -> bool {
    matches!(
        id.as_str(),
        "carry_total" | "coupon_income" | "pull_to_par" | "roll_down" | "funding_cost"
    )
}

struct AdditiveMeasures {
    measures: IndexMap<MetricId, f64>,
    theta_horizon: Option<f64>,
    carry_horizon: Option<f64>,
}

fn extract_additive_measures(
    raw_measures: &IndexMap<MetricId, f64>,
    bases: &IndexMap<MetricId, MetricBasis>,
    theta_days: Option<f64>,
    carry_days: Option<f64>,
    position_id: &PositionId,
    scale: f64,
    fx: f64,
) -> Result<AdditiveMeasures> {
    let mut measures = IndexMap::with_capacity(raw_measures.len());
    let mut theta_horizon = None;
    let mut carry_horizon = None;
    for (id, &amount) in raw_measures {
        let Some(basis) = bases.get(id).filter(|basis| basis.is_additive(id)) else {
            continue;
        };
        if basis.aggregation == MetricAggregation::ThetaPeriodMoney {
            if is_carry_metric(id) {
                carry_horizon = Some(crate::metrics::theta_horizon(
                    carry_days,
                    amount,
                    id,
                    position_id,
                )?);
            } else {
                theta_horizon = Some(crate::metrics::theta_horizon(
                    theta_days,
                    amount,
                    id,
                    position_id,
                )?);
            }
        }
        let rate = if basis.aggregation == MetricAggregation::FactorQuantity {
            1.0
        } else {
            fx
        };
        measures.insert(id.clone(), checked_contribution(amount, scale, rate)?);
    }
    Ok(AdditiveMeasures {
        measures,
        theta_horizon,
        carry_horizon,
    })
}

fn extract_position_paths(
    base_currency: Currency,
    position: &Position,
    row: &PositionValue,
    out: &mut Vec<PricedPath>,
) -> Result<()> {
    let result = row
        .valuation_result
        .as_deref()
        .ok_or_else(|| Error::invalid_input("missing position valuation result"))?;
    let fx = fx_rate_for_position(row, base_currency)?;
    let scale = position.scale_factor();
    let theta_days = result
        .get_measures()
        .get(&MetricId::ThetaPeriodDays)
        .copied();
    let carry_days = result
        .get_measures()
        .get(&MetricId::CarryPeriodDays)
        .copied();
    let bases = Arc::clone(&row.metric_bases);
    let is_composite = position.instrument.key() == InstrumentType::Composite;

    match &result.details {
        Some(ValuationDetails::Composite(details)) => {
            for exposure in &details.exposures.paths {
                let owner = exposure
                    .instrument
                    .as_ref()
                    .map(Arc::clone)
                    .ok_or_else(|| Error::invalid_input("missing priced primitive owner"))?;
                if exposure.value.currency() != result.value.currency() {
                    return Err(Error::invalid_input(
                        "primitive exposure has inconsistent reporting currency",
                    ));
                }
                let scaled_native = position.scale_value(exposure.value)?;
                let value = if scaled_native.currency() == base_currency {
                    scaled_native
                } else {
                    Money::from_model_value(
                        checked_contribution(scaled_native.amount(), 1.0, fx)?,
                        base_currency,
                    )?
                };
                let AdditiveMeasures {
                    measures,
                    theta_horizon,
                    carry_horizon,
                } = extract_additive_measures(
                    &exposure.measures,
                    &bases,
                    theta_days,
                    carry_days,
                    &position.position_id,
                    scale,
                    fx,
                )?;
                out.push(PricedPath {
                    owner,
                    bases: Arc::clone(&bases),
                    theta_days: theta_horizon,
                    carry_days: carry_horizon,
                    row: PortfolioPrimitivePath {
                        position_id: position.position_id.clone(),
                        path: exposure.path.clone(),
                        instrument_id: exposure.instrument_id.clone(),
                        instrument_type: exposure.instrument_type.clone(),
                        quantity: checked_contribution(exposure.quantity, scale, 1.0)?,
                        value,
                        measures,
                    },
                });
            }
        }
        _ if is_composite => {
            return Err(Error::invalid_input(
                "missing composite primitive exposures",
            ));
        }
        _ => {
            let AdditiveMeasures {
                measures,
                theta_horizon,
                carry_horizon,
            } = extract_additive_measures(
                result.get_measures(),
                &bases,
                theta_days,
                carry_days,
                &position.position_id,
                scale,
                fx,
            )?;
            out.push(PricedPath {
                owner: Arc::clone(&position.instrument),
                bases,
                theta_days: theta_horizon,
                carry_days: carry_horizon,
                row: PortfolioPrimitivePath {
                    position_id: position.position_id.clone(),
                    path: vec![position.instrument.id().to_owned()],
                    instrument_id: InstrumentId::new(position.instrument.id()),
                    instrument_type: position.instrument.key().as_str().to_owned(),
                    quantity: checked_contribution(1.0, scale, 1.0)?,
                    value: row.value_base,
                    measures,
                },
            });
        }
    }
    Ok(())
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
            || first.carry_days != path.carry_days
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
) -> Result<Vec<PrimitiveAggregate>> {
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
            PrimitiveAggregate::from_paths(
                first.instrument_id.clone(),
                first.instrument_type.clone(),
                base_currency,
                group
                    .rows
                    .into_iter()
                    .map(|row| (row.quantity, row.value, &row.measures)),
            )
            .map_err(Into::into)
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
        let owner: Arc<dyn Instrument> = Arc::new(
            Equity::new("SHARED", "EQ", Currency::USD, 1.0, "USD").with_quoted_spot(100.0),
        );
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
            carry_days: None,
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
            let equity =
                Equity::new("SHARED", "EQ", Currency::USD, 1.0, "USD").with_quoted_spot(spot);
            builder = builder.position(Position::new(
                format!("P{i}"),
                "ENTITY",
                "SHARED",
                Arc::new(equity),
                1.0,
                PositionUnit::Units,
            )?);
        }
        let error = primitive_exposures(
            &builder.build()?,
            &MarketContext::new(),
            &FinstackConfig::default(),
            &[],
        )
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

        let report = primitive_exposures(
            &portfolio,
            &MarketContext::new(),
            &FinstackConfig::default(),
            &[],
        )?;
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

    #[test]
    fn primitive_exposures_threads_custom_finstack_config() -> Result<()> {
        use crate::valuation::{PortfolioValuationOptions, RequestedMetrics, value_portfolio};
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_valuations::instruments::composite::{
            CompositeLegSpec, CompositeSpec, RebalanceRule, WeightingMethod,
        };
        use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
        use finstack_quant_valuations::instruments::rates::deposit::Deposit;

        let as_of = date!(2025 - 01 - 02);
        let market = MarketContext::new().insert(DiscountCurve::flat(
            "USD-OIS",
            as_of,
            0.04,
            DayCount::Act365F,
        )?)?;
        let mut deposit = Deposit::example()?;
        deposit.id = "DEP-2Y".into();
        deposit.start_date = as_of;
        deposit.maturity = date!(2027 - 01 - 02);
        deposit.discount_curve_id = "USD-OIS".into();

        let mut deposit_short = deposit.clone();
        deposit_short.id = "DEP-1Y".into();
        deposit_short.maturity = date!(2026 - 01 - 02);

        let mut custom_config = FinstackConfig::default();
        custom_config.extensions.insert(
            "valuations.sensitivities.v1",
            serde_json::json!({ "dv01_buckets_years": [1.0, 2.0] }),
        )?;

        let direct_portfolio = Portfolio::builder("direct-config")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("DESK"))
            .position(Position::new(
                "P-DEP",
                "DESK",
                deposit.id().to_owned(),
                Arc::new(deposit.clone()),
                1.0,
                PositionUnit::Units,
            )?)
            .build()?;

        let report = primitive_exposures(
            &direct_portfolio,
            &market,
            &custom_config,
            &[MetricId::BucketedDv01],
        )?;
        let keys: Vec<&str> = report.paths[0]
            .measures
            .keys()
            .map(MetricId::as_str)
            .collect();
        let expected_keys = vec![
            "bucketed_dv01",
            "bucketed_dv01::USD-OIS::1y",
            "bucketed_dv01::USD-OIS::2y",
        ];
        assert_eq!(keys, expected_keys);

        let valuation = value_portfolio(
            &direct_portfolio,
            &market,
            &custom_config,
            &PortfolioValuationOptions {
                strict_risk: true,
                metrics: RequestedMetrics::Only(vec![MetricId::BucketedDv01]),
            },
        )?;
        let direct_val = valuation.position_values["P-DEP"]
            .valuation_result
            .as_deref()
            .expect("valuation result");
        for key in &expected_keys {
            assert_eq!(
                report.paths[0].measures[*key].to_bits(),
                direct_val.get_measures()[*key].to_bits()
            );
        }

        // Also verify custom config propagates into CompositeInstrument leg valuation.
        let composite_spec = CompositeSpec::new(
            "COMP-DEP",
            Currency::USD,
            Money::from((1_000_000_i64, Currency::USD)),
            vec![
                CompositeLegSpec::new("DEP-2Y", InstrumentJson::Deposit(deposit), 1.0),
                CompositeLegSpec::new("DEP-1Y", InstrumentJson::Deposit(deposit_short), -1.0),
            ],
            WeightingMethod::FixedQuantity,
            RebalanceRule::Manual,
        );
        let composite = composite_spec.initialize_fixed(as_of)?.instrument;
        let comp_id = composite.id().to_owned();
        let comp_portfolio = Portfolio::builder("comp-config")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("DESK"))
            .position(Position::new(
                "P-COMP",
                "DESK",
                comp_id,
                Arc::new(composite),
                1.0,
                PositionUnit::Units,
            )?)
            .build()?;
        let comp_report = primitive_exposures(
            &comp_portfolio,
            &market,
            &custom_config,
            &[MetricId::BucketedDv01],
        )?;
        let comp_keys: Vec<&str> = comp_report.paths[0]
            .measures
            .keys()
            .map(MetricId::as_str)
            .collect();
        assert_eq!(comp_keys, expected_keys);
        Ok(())
    }

    #[test]
    fn primitive_exposures_enforces_notional_currency_mismatch_on_direct_and_composite()
    -> Result<()> {
        use finstack_quant_valuations::instruments::equity::spot::Equity;

        let as_of = date!(2025 - 01 - 01);
        let market = MarketContext::new();
        let equity = Equity::new("EQ-USD", "EQ", Currency::USD, 1.0, "USD").with_quoted_spot(100.0);

        let direct_bad = Portfolio::builder("direct-mismatch")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("E"))
            .position(Position::new(
                "P-BAD",
                "E",
                equity.id().to_owned(),
                Arc::new(equity.clone()),
                2.0,
                PositionUnit::Notional(Some(Currency::EUR)),
            )?)
            .build()?;
        let direct_err = primitive_exposures(&direct_bad, &market, &FinstackConfig::default(), &[])
            .expect_err("Notional(Some(EUR)) on USD equity must fail");
        assert!(matches!(
            direct_err,
            Error::Core(finstack_quant_core::Error::CurrencyMismatch {
                expected: Currency::EUR,
                actual: Currency::USD,
            })
        ));

        let composite = CompositeInstrument::example()?;
        let comp_id = composite.id().to_owned();
        let comp_bad = Portfolio::builder("comp-mismatch")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("E"))
            .position(Position::new(
                "P-COMP-BAD",
                "E",
                comp_id,
                Arc::new(composite),
                2.0,
                PositionUnit::Notional(Some(Currency::EUR)),
            )?)
            .build()?;
        let comp_err = primitive_exposures(&comp_bad, &market, &FinstackConfig::default(), &[])
            .expect_err("Notional(Some(EUR)) on USD composite must fail");
        assert!(matches!(
            comp_err,
            Error::Core(finstack_quant_core::Error::CurrencyMismatch {
                expected: Currency::EUR,
                actual: Currency::USD,
            })
        ));

        // Matching Notional(Some(USD)) succeeds and matches Units.
        let direct_ok = Portfolio::builder("direct-match")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("E"))
            .position(Position::new(
                "P-OK",
                "E",
                equity.id().to_owned(),
                Arc::new(equity),
                2.0,
                PositionUnit::Notional(Some(Currency::USD)),
            )?)
            .build()?;
        let report = primitive_exposures(&direct_ok, &market, &FinstackConfig::default(), &[])?;
        assert_eq!(report.paths[0].value, Money::from((200_i64, Currency::USD)));
        Ok(())
    }

    #[test]
    fn primitive_exposures_rejects_non_additive_metrics_uniformly_on_composites() -> Result<()> {
        use finstack_quant_core::dates::{DayCount, Tenor};
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
        use finstack_quant_valuations::instruments::composite::{
            CompositeLegSpec, CompositeSpec, RebalanceRule, WeightingMethod,
        };
        use finstack_quant_valuations::instruments::equity::spot::Equity;
        use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
        use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
            DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
        };
        use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
        use finstack_quant_valuations::instruments::rates::deposit::Deposit;

        let as_of = date!(2025 - 01 - 02);
        let market = MarketContext::new()
            .insert(DiscountCurve::flat(
                "USD-OIS",
                as_of,
                0.04,
                DayCount::Act365F,
            )?)?
            .insert(HazardCurve::flat(
                "HZ",
                as_of,
                0.02,
                0.4,
                DayCount::Act365F,
            )?)?;

        // 1. Composite-only equity portfolio rejects DurationMod and all 4 composite-only joint metrics.
        let eq_comp = CompositeInstrument::example()?;
        let eq_comp_id = eq_comp.id().to_owned();
        let eq_comp_portfolio = Portfolio::builder("comp-only-eq")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("E"))
            .position(Position::new(
                "P-EQ",
                "E",
                eq_comp_id,
                Arc::new(eq_comp),
                1.0,
                PositionUnit::Units,
            )?)
            .build()?;
        for metric in [
            MetricId::DurationMod,
            MetricId::HVar,
            MetricId::ExpectedShortfall,
            MetricId::Breakeven,
            MetricId::ThetaPeriodDays,
        ] {
            let err = primitive_exposures(
                &eq_comp_portfolio,
                &market,
                &FinstackConfig::default(),
                std::slice::from_ref(&metric),
            )
            .expect_err("non-additive or joint metric on composite must fail");
            assert!(
                matches!(err, Error::InvalidInput(_)) && err.to_string().contains("non-additive"),
                "metric {metric} produced unexpected error: {err}"
            );
        }

        // 2. Composite([Bond, Equity]) rejects Ytm uniformly.
        let mut bond = Bond::example()?;
        bond.id = "BOND-LEG".into();
        bond.discount_curve_id = "USD-OIS".into();
        let eq_leg =
            Equity::new("EQ-LEG", "EQ", Currency::USD, 1.0, "USD-OIS").with_quoted_spot(100.0);
        let bond_comp = CompositeSpec::new(
            "COMP-BOND",
            Currency::USD,
            Money::from((100_000_i64, Currency::USD)),
            vec![
                CompositeLegSpec::new("BOND-LEG", InstrumentJson::Bond(bond.clone()), 1.0),
                CompositeLegSpec::new("EQ-LEG", InstrumentJson::Equity(eq_leg.clone()), 1.0),
            ],
            WeightingMethod::FixedQuantity,
            RebalanceRule::Manual,
        )
        .initialize_fixed(as_of)?
        .instrument;
        let bond_comp_id = bond_comp.id().to_owned();
        let bond_comp_portfolio = Portfolio::builder("comp-only-bond")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("E"))
            .position(Position::new(
                "P-BOND",
                "E",
                bond_comp_id,
                Arc::new(bond_comp),
                1.0,
                PositionUnit::Units,
            )?)
            .build()?;
        let ytm_err = primitive_exposures(
            &bond_comp_portfolio,
            &market,
            &FinstackConfig::default(),
            &[MetricId::Ytm],
        )
        .expect_err("Ytm on composite must fail");
        assert!(
            matches!(ytm_err, Error::InvalidInput(_))
                && ytm_err.to_string().contains("non-additive"),
            "unexpected error: {ytm_err}"
        );

        // 3. Composite([RevolvingCredit, Equity]) rejects Hazard01 (PositionOnly) uniformly.
        let usd = |amount: f64| Money::new(amount, Currency::USD).expect("usd");
        let rcf = RevolvingCredit::builder()
            .id("RCF".into())
            .commitment(usd(10_000_000.0))
            .drawn(usd(4_000_000.0))
            .issue_date(as_of)
            .maturity(as_of + time::Duration::days(5 * 365))
            .rate(finstack_quant_cashflows::builder::RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD-OIS".into())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .credit_curve_id_opt(Some("HZ".into()))
            .recovery_rate(0.4)
            .leq(0.5)
            .build()?;
        let rcf_comp = CompositeSpec::new(
            "COMP-RCF",
            Currency::USD,
            Money::from((1_000_000_i64, Currency::USD)),
            vec![
                CompositeLegSpec::new("RCF", InstrumentJson::RevolvingCredit(rcf), 1.0),
                CompositeLegSpec::new("EQ-LEG", InstrumentJson::Equity(eq_leg), 1.0),
            ],
            WeightingMethod::FixedQuantity,
            RebalanceRule::Manual,
        )
        .initialize_fixed(as_of)?
        .instrument;
        let rcf_comp_id = rcf_comp.id().to_owned();
        let rcf_comp_portfolio = Portfolio::builder("comp-only-rcf")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("E"))
            .position(Position::new(
                "P-RCF",
                "E",
                rcf_comp_id,
                Arc::new(rcf_comp),
                1.0,
                PositionUnit::Units,
            )?)
            .build()?;
        let hz_err = primitive_exposures(
            &rcf_comp_portfolio,
            &market,
            &FinstackConfig::default(),
            &[MetricId::Hazard01],
        )
        .expect_err("Hazard01 on composite must fail");
        assert!(
            matches!(hz_err, Error::InvalidInput(_)) && hz_err.to_string().contains("non-additive"),
            "unexpected error: {hz_err}"
        );

        // 4. Composite([Deposit, Bond(callable+quoted)]) + Dv01 preserves "incompatible aggregation bases".
        let mut deposit = Deposit::example()?;
        deposit.id = "DEP-LEG".into();
        deposit.start_date = as_of;
        deposit.maturity = date!(2026 - 01 - 02);
        deposit.discount_curve_id = "USD-OIS".into();
        let mut quoted_bond = bond;
        quoted_bond.id = "QUOTED-BOND".into();
        quoted_bond.call_put = Some(
            finstack_quant_valuations::instruments::fixed_income::bond::CallPutSchedule {
                calls: vec![
                    finstack_quant_valuations::instruments::fixed_income::bond::CallPut {
                        start: date!(2027 - 01 - 02),
                        end: date!(2027 - 01 - 02),
                        price_pct_of_par: 100.0,
                        make_whole: None,
                    },
                ],
                puts: vec![],
            },
        );
        quoted_bond.instrument_pricing_overrides = quoted_bond
            .instrument_pricing_overrides
            .with_quoted_clean_price_pct(99.5)
            .with_hw1f_sigma(0.01)
            .with_hw1f_mean_reversion(0.03);
        quoted_bond
            .instrument_pricing_overrides
            .model_config
            .tree_model = Some(
            finstack_quant_valuations::instruments::pricing_overrides::ShortRateTreeModel::HullWhite,
        );
        quoted_bond
            .instrument_pricing_overrides
            .model_config
            .tree_steps = Some(100);
        let mixed_basis_comp = CompositeSpec::new(
            "COMP-MIXED-BASIS",
            Currency::USD,
            Money::from((1_000_000_i64, Currency::USD)),
            vec![
                CompositeLegSpec::new("DEP-LEG", InstrumentJson::Deposit(deposit.clone()), 1.0),
                CompositeLegSpec::new("QUOTED-BOND", InstrumentJson::Bond(quoted_bond), 1.0),
            ],
            WeightingMethod::FixedQuantity,
            RebalanceRule::Manual,
        )
        .initialize_fixed(as_of)?
        .instrument;
        let mixed_id = mixed_basis_comp.id().to_owned();
        let mixed_portfolio = Portfolio::builder("comp-mixed-basis")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("E"))
            .position(Position::new(
                "P-MIXED",
                "E",
                mixed_id,
                Arc::new(mixed_basis_comp),
                1.0,
                PositionUnit::Units,
            )?)
            .build()?;
        let basis_err = primitive_exposures(
            &mixed_portfolio,
            &market,
            &FinstackConfig::default(),
            &[MetricId::Dv01],
        )
        .expect_err("mixed-basis composite Dv01 must fail");
        assert!(
            basis_err
                .to_string()
                .contains("incompatible aggregation bases"),
            "unexpected error: {basis_err}"
        );

        // 5. Direct Deposit rejects bogus qualified request key rather than silently narrowing.
        let dep_id = deposit.id().to_owned();
        let dep_portfolio = Portfolio::builder("direct-dep")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("E"))
            .position(Position::new(
                "P-DEP",
                "E",
                dep_id,
                Arc::new(deposit),
                1.0,
                PositionUnit::Units,
            )?)
            .build()?;
        let qualified_err = primitive_exposures(
            &dep_portfolio,
            &market,
            &FinstackConfig::default(),
            &[MetricId::custom("dv01::USD-OIS")],
        )
        .expect_err("bogus qualified key must be rejected");
        assert!(matches!(qualified_err, Error::InvalidInput(_)));
        Ok(())
    }

    #[test]
    fn primitive_exposures_reconciles_exact_money_and_shared_arc_lots_with_value_portfolio()
    -> Result<()> {
        use crate::valuation::{PortfolioValuationOptions, RequestedMetrics, value_portfolio};
        use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
        use finstack_quant_valuations::instruments::equity::spot::Equity;

        let as_of = date!(2025 - 01 - 01);
        let fx_provider = SimpleFxProvider::new();
        fx_provider.set_quotes(&[(Currency::EUR, Currency::USD, 1.15)])?;
        let market = MarketContext::new().insert_fx(FxMatrix::new(Arc::new(fx_provider), None));

        let usd_eq: Arc<dyn Instrument> = Arc::new(
            Equity::new("USD-EQ", "USD", Currency::USD, 1.0, "USD").with_quoted_spot(100.01),
        );
        let eur_eq: Arc<dyn Instrument> = Arc::new(
            Equity::new("EUR-EQ", "EUR", Currency::EUR, 1.0, "EUR").with_quoted_spot(50.0),
        );
        let big_eq: Arc<dyn Instrument> = Arc::new(
            Equity::new("CANCEL-EQ", "CAN", Currency::USD, 1.0, "USD")
                .with_quoted_spot(1_000_000_000_000_000.0),
        );

        // Shared Arc lots + EUR cross-currency + 64-position parallel fanout.
        let mut builder = Portfolio::builder("reconcile")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("FUND"))
            .position(Position::new(
                "LOT-PCT",
                "FUND",
                "USD-EQ",
                Arc::clone(&usd_eq),
                50.0,
                PositionUnit::Percentage,
            )?)
            .position(Position::new(
                "LOT-SHORT",
                "FUND",
                "USD-EQ",
                Arc::clone(&usd_eq),
                -2.0,
                PositionUnit::Units,
            )?)
            .position(Position::new(
                "EUR-LONG",
                "FUND",
                "EUR-EQ",
                Arc::clone(&eur_eq),
                3.0,
                PositionUnit::Units,
            )?);
        for i in 0..64 {
            builder = builder.position(Position::new(
                format!("FAN-{i}"),
                "FUND",
                "USD-EQ",
                Arc::clone(&usd_eq),
                1.0,
                PositionUnit::Units,
            )?);
        }
        let portfolio = builder.build()?;

        let valuation = value_portfolio(
            &portfolio,
            &market,
            &FinstackConfig::default(),
            &PortfolioValuationOptions {
                strict_risk: true,
                metrics: RequestedMetrics::Only(Vec::new()),
            },
        )?;
        let report = primitive_exposures(&portfolio, &market, &FinstackConfig::default(), &[])?;
        assert_eq!(report.paths.len(), portfolio.positions().len());
        for path in &report.paths {
            let val_row = &valuation.position_values[&path.position_id];
            assert_eq!(
                path.value.amount_decimal(),
                val_row.value_base.amount_decimal(),
                "exact Decimal PV diverged on {}",
                path.position_id
            );
        }

        // Exact Money cancellation in aggregate_paths: 1e15 + 0.01 - 1e15 == 0.01 USD.
        let paths = [
            PricedPath {
                owner: Arc::clone(&big_eq),
                bases: Arc::default(),
                theta_days: None,
                carry_days: None,
                row: PortfolioPrimitivePath {
                    position_id: PositionId::new("BIG-POS"),
                    path: vec!["CANCEL-EQ".into()],
                    instrument_id: InstrumentId::new("CANCEL-EQ"),
                    instrument_type: "equity".into(),
                    quantity: 1.0,
                    value: Money::from_decimal_str("1000000000000000", Currency::USD)?,
                    measures: IndexMap::new(),
                },
            },
            PricedPath {
                owner: Arc::clone(&big_eq),
                bases: Arc::default(),
                theta_days: None,
                carry_days: None,
                row: PortfolioPrimitivePath {
                    position_id: PositionId::new("CENT"),
                    path: vec!["CANCEL-EQ".into()],
                    instrument_id: InstrumentId::new("CANCEL-EQ"),
                    instrument_type: "equity".into(),
                    quantity: 1.0,
                    value: Money::from_decimal_str("0.01", Currency::USD)?,
                    measures: IndexMap::new(),
                },
            },
            PricedPath {
                owner: Arc::clone(&big_eq),
                bases: Arc::default(),
                theta_days: None,
                carry_days: None,
                row: PortfolioPrimitivePath {
                    position_id: PositionId::new("BIG-NEG"),
                    path: vec!["CANCEL-EQ".into()],
                    instrument_id: InstrumentId::new("CANCEL-EQ"),
                    instrument_type: "equity".into(),
                    quantity: -1.0,
                    value: Money::from_decimal_str("-1000000000000000", Currency::USD)?,
                    measures: IndexMap::new(),
                },
            },
        ];
        let agg = aggregate_paths(Currency::USD, &paths)?;
        assert_eq!(
            agg[0].net_value,
            Money::from_decimal_str("0.01", Currency::USD)?
        );
        Ok(())
    }
}
