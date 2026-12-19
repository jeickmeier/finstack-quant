//! Deterministic shared fixtures and gates for materialization benchmarks.

use finstack_quant_cashflows::builder::AmortizationSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::IndexId;
use finstack_quant_portfolio::{
    dependencies::flatten_dependencies, materialization::InstrumentArtifact,
    materialization::MaterializedPosition, materialization::PortfolioHeader,
    materialization::PortfolioMaterializationEnvelope, position::PositionUnit, types::Entity,
    types::PositionId,
};
use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CashflowSpec};
use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
use finstack_quant_valuations::instruments::rates::cms_swap::{CmsSwap, FundingLegSpec};
use finstack_quant_valuations::instruments::{Instrument, MarketDependencies, PayReceive};
use indexmap::IndexMap;
use time::macros::date;

/// Number of artifacts in the unique-instrument acceptance fixture.
pub const FIXTURE_A_ARTIFACTS: usize = 5_000;
/// Number of artifacts in the deduplicated acceptance fixture.
pub const FIXTURE_B_ARTIFACTS: usize = 50;
/// Number of positions in both acceptance fixtures.
pub const FIXTURE_POSITION_COUNT: usize = 5_000;

/// Standard materialization benchmark workload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FixtureKind {
    /// One schedule-rich artifact per position.
    UniqueScheduleRich,
    /// Many positions sharing a bounded set of schedule-rich artifacts.
    DeduplicatedScheduleRich,
}

/// Serialized deterministic benchmark fixture and its workload counters.
pub struct BenchmarkFixture {
    /// Stable short fixture label.
    pub name: &'static str,
    /// Complete UTF-8 materialization envelope.
    pub bytes: Vec<u8>,
    /// Number of encoded unique artifacts.
    pub artifact_count: usize,
    /// Number of ordered positions.
    pub position_count: usize,
    /// Sum of normalized market-dependency keys over unique artifacts.
    pub dependency_count: usize,
}

/// Build one deterministic schedule-rich benchmark fixture.
///
/// Artifacts alternate between ten-year semiannual amortizing bonds carrying a
/// complete twenty-step remaining-notional schedule and ten-year CMS swaps
/// whose CMS and funding legs serialize twenty explicit schedule rows each.
///
/// # Arguments
///
/// * `kind` - Unique or deduplicated position-to-artifact distribution.
/// * `artifact_count` - Number of unique instrument artifacts to encode.
/// * `position_count` - Number of ordered positions referencing those artifacts.
///
/// # Panics
///
/// Panics when either count is zero or when an internal benchmark builder or
/// deterministic JSON serialization fails.
#[must_use]
pub fn build_fixture(
    kind: FixtureKind,
    artifact_count: usize,
    position_count: usize,
) -> BenchmarkFixture {
    assert!(artifact_count > 0, "benchmark needs at least one artifact");
    assert!(position_count > 0, "benchmark needs at least one position");
    if kind == FixtureKind::UniqueScheduleRich {
        assert_eq!(
            artifact_count, position_count,
            "unique fixture requires one artifact per position"
        );
    }

    let mut instruments = Vec::with_capacity(artifact_count);
    let mut instrument_ids = Vec::with_capacity(artifact_count);
    let mut dependency_count = 0usize;
    for index in 0..artifact_count {
        let (instrument_id, envelope, dependencies) = if index % 2 == 0 {
            let bond = amortizing_bond(index);
            let dependencies = bond
                .market_dependencies()
                .expect("benchmark bond dependencies");
            (
                bond.id.to_string(),
                InstrumentEnvelope::new(InstrumentJson::Bond(bond)),
                dependencies,
            )
        } else {
            let swap = schedule_rich_swap(index);
            let dependencies = swap
                .market_dependencies()
                .expect("benchmark swap dependencies");
            (
                swap.id.to_string(),
                InstrumentEnvelope::new(InstrumentJson::CmsSwap(swap)),
                dependencies,
            )
        };
        dependency_count += flatten_dependencies(&dependencies).len();
        instrument_ids.push(instrument_id);
        instruments.push(artifact(index, envelope, dependencies));
    }

    let positions = (0..position_count)
        .map(|index| {
            let artifact_index = match kind {
                FixtureKind::UniqueScheduleRich => index,
                FixtureKind::DeduplicatedScheduleRich => index % artifact_count,
            };
            MaterializedPosition {
                id: PositionId::new(format!("position-{index:05}")),
                entity_id: "benchmark-entity".into(),
                instrument_id: instrument_ids[artifact_index].clone(),
                artifact_id: format!("artifact-{artifact_index:05}"),
                quantity: 1.0 + (index % 10) as f64,
                unit: PositionUnit::Units,
                attributes: IndexMap::new(),
                meta: IndexMap::new(),
            }
        })
        .collect();

    let envelope = PortfolioMaterializationEnvelope {
        schema: finstack_quant_portfolio::materialization::PortfolioMaterializationSchema::Materialization,
        portfolio: PortfolioHeader {
            id: format!("materialization-{}", fixture_name(kind)),
            name: Some("Phase 7 deterministic benchmark".to_string()),
            base_currency: Currency::USD,
            as_of: date!(2025 - 01 - 01),
            entities: IndexMap::from([(
                "benchmark-entity".into(),
                Entity::new("benchmark-entity"),
            )]),
            books: IndexMap::new(),
            tags: IndexMap::from([("fixture".to_string(), fixture_name(kind).to_string())]),
            meta: IndexMap::new(),
        },
        instruments,
        positions,
    };
    BenchmarkFixture {
        name: fixture_name(kind),
        bytes: serde_json::to_vec(&envelope).expect("serialize deterministic benchmark fixture"),
        artifact_count,
        position_count,
        dependency_count,
    }
}

/// Build the full 5,000-unique-artifact acceptance fixture.
#[must_use]
pub fn fixture_a() -> BenchmarkFixture {
    build_fixture(
        FixtureKind::UniqueScheduleRich,
        FIXTURE_A_ARTIFACTS,
        FIXTURE_POSITION_COUNT,
    )
}

/// Build the full 5,000-position / 50-artifact deduplication fixture.
#[must_use]
pub fn fixture_b() -> BenchmarkFixture {
    build_fixture(
        FixtureKind::DeduplicatedScheduleRich,
        FIXTURE_B_ARTIFACTS,
        FIXTURE_POSITION_COUNT,
    )
}

fn fixture_name(kind: FixtureKind) -> &'static str {
    match kind {
        FixtureKind::UniqueScheduleRich => "materialization-a-5000-unique",
        FixtureKind::DeduplicatedScheduleRich => "materialization-b-5000-50",
    }
}

fn amortizing_bond(index: usize) -> Bond {
    let notional_amount = 1_000_000.;
    let maturity = date!(2035 - 01 - 01);
    let coupon = 0.03 + (index % 200) as f64 / 100_000.0;
    let cashflows = CashflowSpec::amortizing(
        CashflowSpec::fixed(coupon, Tenor::semi_annual(), DayCount::Thirty360)
            .expect("finite benchmark coupon"),
        // Signed term sheet. USD 1m amortizes in twenty semiannual USD 50k instalments.
        AmortizationSpec::StepRemaining {
            schedule: [
                (date!(2025 - 07 - 01), 950000_i64),
                (date!(2026 - 01 - 01), 900000_i64),
                (date!(2026 - 07 - 01), 850000_i64),
                (date!(2027 - 01 - 01), 800000_i64),
                (date!(2027 - 07 - 01), 750000_i64),
                (date!(2028 - 01 - 01), 700000_i64),
                (date!(2028 - 07 - 01), 650000_i64),
                (date!(2029 - 01 - 01), 600000_i64),
                (date!(2029 - 07 - 01), 550000_i64),
                (date!(2030 - 01 - 01), 500000_i64),
                (date!(2030 - 07 - 01), 450000_i64),
                (date!(2031 - 01 - 01), 400000_i64),
                (date!(2031 - 07 - 01), 350000_i64),
                (date!(2032 - 01 - 01), 300000_i64),
                (date!(2032 - 07 - 01), 250000_i64),
                (date!(2033 - 01 - 01), 200000_i64),
                (date!(2033 - 07 - 01), 150000_i64),
                (date!(2034 - 01 - 01), 100000_i64),
                (date!(2034 - 07 - 01), 50000_i64),
                (date!(2035 - 01 - 01), 0_i64),
            ]
            .into_iter()
            .map(|(when, amount)| (when, Money::from((amount, Currency::USD))))
            .collect(),
        },
    );
    Bond::builder()
        .id(format!("BOND-{index:05}").into())
        .notional(Money::new(notional_amount, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(maturity)
        .cashflow_spec(cashflows)
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .build()
        .expect("benchmark amortizing bond")
}

fn schedule_rich_swap(index: usize) -> CmsSwap {
    let start = date!(2025 - 01 - 01);
    let end = date!(2035 - 01 - 01);
    CmsSwap::from_schedule(
        finstack_quant_valuations::instruments::rates::cms_swap::CmsSwapScheduleParams {
            id: format!("SWAP-{index:05}").into(),
            start_date: start,
            maturity: end,
            cms_frequency: Tenor::semi_annual(),
            cms_tenor: Tenor::new(10, finstack_quant_core::dates::TenorUnit::Years)
                .expect("10Y tenor"),
            cms_spread_bp: rust_decimal::Decimal::new((index % 50) as i64, 1),
            funding_leg: FundingLegSpec::Floating {
                spread_bp: rust_decimal::Decimal::new((index % 25) as i64, 1),
                day_count: DayCount::Act360,
                forward_curve_id: "USD-SOFR-3M".into(),
            },
            notional: Money::new(2_000_000.0 + index as f64, Currency::USD)
                .expect("valid money fixture"),
            day_count: DayCount::Act360,
            index_id: IndexId::new("USD-SOFR-OIS"),
            cms_fixing_index_id: None,
            side: if index % 4 == 1 {
                PayReceive::Pay
            } else {
                PayReceive::Receive
            },
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-SOFR-3M".into(),
            vol_surface_id: "USD-SWAPTION-VOL".into(),
        },
    )
    .expect("benchmark schedule-rich swap")
}

fn artifact(
    index: usize,
    envelope: InstrumentEnvelope,
    dependencies: MarketDependencies,
) -> InstrumentArtifact {
    InstrumentArtifact {
        artifact_id: format!("artifact-{index:05}"),
        content_hash: Some(envelope.content_hash().expect("benchmark artifact hash")),
        envelope,
        dependencies: Some(dependencies),
    }
}
