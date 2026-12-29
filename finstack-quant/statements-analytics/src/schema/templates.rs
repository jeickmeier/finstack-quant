//! Schema examples for comparable-company and statement-template contracts.

use super::fixtures::{first, quarters};
use crate::analysis::{
    CompanyMetrics, MetricExtractor, Multiple, PeerFilter, PeerSet, PeriodBasis,
    RelativeValueReportConfig, ScoreDirection, ScoringDimension, peer_stats, regression_fair_value,
    relative_value_report, score_relative_value,
};
use crate::templates::cash_tax::{LeveragedTaxSpec, add_leveraged_tax_schedule};
use crate::templates::real_estate::{
    LeaseGrowthConvention, LeaseSpec, ManagementFeeBase, ManagementFeeSpec, PropertyTemplateNodes,
    add_property_operating_statement,
};
use crate::templates::working_capital::{WorkingCapitalSpec, add_working_capital_schedule};
use finstack_quant_core::schema::example;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::{Error, Result};
use finstack_quant_statements::builder::ModelBuilder;
use serde_json::Value;

// --- Comparable companies ------------------------------------------------

/// One company's credit and valuation metrics.
fn company(id: &str, sector: &str, leverage: f64, oas_bp: f64, ebitda: f64) -> CompanyMetrics {
    let mut metrics = CompanyMetrics::new(id);
    metrics.attributes = Attributes::default()
        .with_meta("gics_sector", sector)
        .with_meta("country", "US");
    metrics.leverage = Some(leverage);
    metrics.oas_bp = Some(oas_bp);
    metrics.ebitda = Some(ebitda);
    metrics.enterprise_value = Some(ebitda * (12.0 - leverage));
    metrics
}

/// The subject energy issuer.
fn subject() -> CompanyMetrics {
    company("SUBJ", "Energy", 4.2, 400.0, 500.0)
}

/// Five candidate issuers, four of them in the subject's sector.
fn universe() -> Vec<CompanyMetrics> {
    vec![
        company("A", "Energy", 3.0, 250.0, 750.0),
        company("B", "Energy", 4.0, 320.0, 1_200.0),
        company("C", "Energy", 5.5, 450.0, 450.0),
        company("D", "Energy", 3.5, 280.0, 900.0),
        company("E", "Technology", 2.0, 150.0, 3_000.0),
    ]
}

/// Energy issuers only.
fn energy_filter() -> PeerFilter {
    PeerFilter {
        gics_sectors: vec!["Energy".into()],
        ..PeerFilter::default()
    }
}

/// Spread regressed on leverage, wider spread reading cheap.
fn spread_dimension() -> ScoringDimension {
    ScoringDimension {
        label: "spread vs leverage".into(),
        y_extractor: MetricExtractor::Named("oas_bp".into()),
        x_extractor: Some(MetricExtractor::Named("leverage".into())),
        weight: 1.0,
        direction: ScoreDirection::HigherIsCheap,
    }
}

fn peer_set() -> Result<PeerSet> {
    PeerSet::from_universe(subject(), &universe(), &energy_filter(), PeriodBasis::Ltm)
        .map(|(peer_set, _)| peer_set)
}

fn report_config() -> RelativeValueReportConfig {
    RelativeValueReportConfig {
        filter: energy_filter(),
        period_basis: PeriodBasis::Ltm,
        dimensions: vec![spread_dimension()],
        multiples: vec![Multiple::EvEbitda],
    }
}

/// Energy issuers only.
pub(super) fn peer_filter_examples() -> Result<Vec<Value>> {
    example(&energy_filter())
}

/// The subject with its four energy peers on an LTM basis.
pub(super) fn peer_set_examples() -> Result<Vec<Value>> {
    example(&peer_set()?)
}

/// Spread regressed on leverage, wider spread reading cheap.
pub(super) fn scoring_dimension_examples() -> Result<Vec<Value>> {
    example(&spread_dimension())
}

/// Peer leverage statistics.
pub(super) fn peer_stats_examples() -> Result<Vec<Value>> {
    let leverage: Vec<f64> = peer_set()?
        .peers
        .iter()
        .filter_map(|c| c.leverage)
        .collect();
    let stats = peer_stats(&leverage)
        .ok_or_else(|| Error::Internal("peer statistics example is empty".into()))?;
    example(&stats)
}

/// The subject's spread against the peer spread-on-leverage line.
pub(super) fn regression_result_examples() -> Result<Vec<Value>> {
    let peers = peer_set()?.peers;
    let x: Vec<f64> = peers.iter().filter_map(|c| c.leverage).collect();
    let y: Vec<f64> = peers.iter().filter_map(|c| c.oas_bp).collect();
    let fit = regression_fair_value(&x, &y, 4.2, 400.0)
        .ok_or_else(|| Error::Internal("regression example has no fit".into()))?;
    example(&fit)
}

/// The subject's composite rich/cheap score on the spread dimension.
pub(super) fn relative_value_result_examples() -> Result<Vec<Value>> {
    example(&score_relative_value(&peer_set()?, &[spread_dimension()])?)
}

/// Energy peers scored on spread vs leverage with an EV/EBITDA column.
pub(super) fn relative_value_report_config_examples() -> Result<Vec<Value>> {
    example(&report_config())
}

/// The subject against its energy peers: comps, statistics and score.
pub(super) fn relative_value_report_examples() -> Result<Vec<Value>> {
    example(&relative_value_report(
        &subject(),
        &universe(),
        &report_config(),
    )?)
}

// --- Statement templates -------------------------------------------------

/// A quarterly 2025 model builder.
fn quarterly_builder(id: &str) -> Result<ModelBuilder> {
    let mut builder = ModelBuilder::new(id);
    builder.periods("2025Q1..Q4", None)?;
    Ok(builder)
}

/// Add one scalar series over the four 2025 quarters.
fn scalar_series(builder: &mut ModelBuilder, node: &str, values: [f64; 4]) -> Result<()> {
    let series: Vec<_> = quarters()?.into_iter().zip(values).collect();
    builder.value_scalar(node, &series);
    Ok(())
}

/// The standard DSO/DIO/DPO schedule over quarterly revenue and COGS.
fn working_capital() -> Result<(
    WorkingCapitalSpec,
    crate::templates::working_capital::WorkingCapitalNodes,
)> {
    let mut builder = quarterly_builder("working-capital-example")?;
    scalar_series(
        &mut builder,
        "revenue",
        [1_000.0, 1_050.0, 1_100.0, 1_150.0],
    )?;
    scalar_series(&mut builder, "cogs", [600.0, 630.0, 660.0, 690.0])?;
    scalar_series(&mut builder, "dso", [45.0; 4])?;
    scalar_series(&mut builder, "dio", [30.0; 4])?;
    scalar_series(&mut builder, "dpo", [40.0; 4])?;
    let spec = WorkingCapitalSpec::standard();
    let nodes = add_working_capital_schedule(&mut builder, &spec)?;
    builder.build()?;
    Ok((spec, nodes))
}

/// The standard DSO/DIO/DPO schedule over quarterly revenue and COGS.
pub(super) fn working_capital_spec_examples() -> Result<Vec<Value>> {
    example(&working_capital()?.0)
}

/// Node identifiers the working-capital schedule added.
pub(super) fn working_capital_nodes_examples() -> Result<Vec<Value>> {
    example(&working_capital()?.1)
}

/// The standard 21% US leveraged cash-tax schedule over EBIT, interest and EBITDA.
fn leveraged_tax() -> Result<(
    LeveragedTaxSpec,
    crate::templates::cash_tax::LeveragedTaxNodes,
)> {
    let mut builder = quarterly_builder("cash-tax-example")?;
    scalar_series(&mut builder, "ebit", [80.0, 90.0, -20.0, 100.0])?;
    scalar_series(&mut builder, "interest_expense", [40.0; 4])?;
    scalar_series(&mut builder, "ebitda", [100.0, 110.0, 0.0, 120.0])?;
    let spec = LeveragedTaxSpec::standard(0.21);
    let nodes = add_leveraged_tax_schedule(&mut builder, &spec)?;
    builder.build()?;
    Ok((spec, nodes))
}

/// The standard 21% US leveraged cash-tax schedule.
pub(super) fn leveraged_tax_spec_examples() -> Result<Vec<Value>> {
    example(&leveraged_tax()?.0)
}

/// Node identifiers the leveraged cash-tax schedule added.
pub(super) fn leveraged_tax_nodes_examples() -> Result<Vec<Value>> {
    example(&leveraged_tax()?.1)
}

/// Two in-place leases, one with a free first quarter.
fn leases() -> Result<Vec<LeaseSpec>> {
    let [q1, _, _, q4] = quarters()?;
    let lease = |node_id: &str, base_rent: f64, free_rent_periods: u32, occupancy: f64| LeaseSpec {
        node_id: node_id.into(),
        start: q1,
        end: Some(q4),
        base_rent,
        growth_rate: 0.03,
        growth_convention: LeaseGrowthConvention::AnnualEscalator,
        rent_steps: vec![],
        free_rent_periods,
        free_rent_windows: vec![],
        occupancy,
        renewal: None,
    };
    Ok(vec![
        lease("lease_a", 100.0, 1, 1.0),
        lease("lease_b", 50.0, 0, 0.9),
    ])
}

/// A 3% management fee on effective gross income.
fn management_fee() -> ManagementFeeSpec {
    ManagementFeeSpec {
        rate: 0.03,
        base: ManagementFeeBase::Egi,
    }
}

/// Build the full property operating statement with the default node names.
fn property_statement() -> Result<PropertyTemplateNodes> {
    let mut builder = quarterly_builder("property-example")?;
    scalar_series(&mut builder, "parking", [5.0; 4])?;
    scalar_series(&mut builder, "repairs", [10.0; 4])?;
    scalar_series(&mut builder, "roof", [0.0, 0.0, 20.0, 0.0])?;
    let nodes = PropertyTemplateNodes::default();
    add_property_operating_statement(
        &mut builder,
        &leases()?,
        &["parking"],
        &["repairs"],
        &["roof"],
        Some(management_fee()),
        &nodes,
    )?;
    builder.build()?;
    Ok(nodes)
}

/// A one-year lease with a free first quarter and a 3% annual escalator.
pub(super) fn lease_spec_examples() -> Result<Vec<Value>> {
    property_statement()?;
    first(&leases()?, "lease")
}

/// A 3% management fee on effective gross income.
pub(super) fn management_fee_spec_examples() -> Result<Vec<Value>> {
    property_statement()?;
    example(&management_fee())
}

/// The default node names of a property operating statement.
pub(super) fn property_template_nodes_examples() -> Result<Vec<Value>> {
    example(&property_statement()?)
}
