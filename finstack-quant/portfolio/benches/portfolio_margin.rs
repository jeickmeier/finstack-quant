//! Portfolio margin over real USD term repos and expiry-resolved SIMM inputs.

use std::sync::Arc;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_margin::Marginable;
use finstack_quant_margin::calculators::im::SimmCalculator;
use finstack_quant_margin::types::{
    NettingSetId, OtcMarginSpec, SimmCurvatureSensitivity, SimmRiskClass, SimmSensitivities,
};
use finstack_quant_portfolio::types::DUMMY_ENTITY_ID;
use finstack_quant_portfolio::{
    Portfolio, margin::portfolio_margin, position::Position, position::PositionUnit, types::Entity,
};
use finstack_quant_valuations::instruments::{Instrument, MarketDependencies};
use finstack_quant_valuations::pricer::InstrumentType;
use time::macros::date;

#[derive(Clone)]
struct BenchTrade {
    id: String,
    netting_set: NettingSetId,
    ir_delta_3m: f64,
    mtm: Money,
    attributes: finstack_quant_core::types::Attributes,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    BenchTrade,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for BenchTrade {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn key(&self) -> InstrumentType {
        InstrumentType::Irs
    }
    fn default_model(&self) -> finstack_quant_valuations::pricer::ModelKey {
        finstack_quant_valuations::pricer::ModelKey::Discounting
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn attributes(&self) -> &finstack_quant_core::types::Attributes {
        &self.attributes
    }
    fn attributes_mut(&mut self) -> &mut finstack_quant_core::types::Attributes {
        &mut self.attributes
    }
    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        Ok(MarketDependencies::new())
    }
    fn base_value(&self, _: &MarketContext, _: Date) -> finstack_quant_core::Result<Money> {
        Ok(self.mtm)
    }
    fn as_marginable(&self) -> Option<&dyn Marginable> {
        Some(self)
    }
    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }
}

impl Marginable for BenchTrade {
    fn id(&self) -> &str {
        &self.id
    }
    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        None
    }
    fn netting_set_id(&self) -> Option<NettingSetId> {
        Some(self.netting_set.clone())
    }
    fn simm_sensitivities(
        &self,
        _: &MarketContext,
        _: Date,
    ) -> finstack_quant_core::Result<SimmSensitivities> {
        let mut sens = SimmSensitivities::new(Currency::USD);
        sens.add_ir_delta(Currency::USD, "3M", self.ir_delta_3m);
        Ok(sens)
    }
    fn mtm_for_vm(&self, _: &MarketContext, _: Date) -> finstack_quant_core::Result<Money> {
        Ok(self.mtm)
    }
}

fn margin_portfolio(n_positions: usize, as_of: Date) -> Portfolio {
    let mut builder = Portfolio::builder("MARGIN_BENCH")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new(DUMMY_ENTITY_ID));
    // Stated 3M IR delta (principal * 33/365 * 1e-4) and MTM (principal * 0.045 * 32/360)
    // matching the original lot economics under explicit bilateral agreements (Record 18 §7).
    let trades = [
        ("A", 10_000_000.0_f64),
        ("B", 20_000_000.0),
        ("C", 30_000_000.0),
        ("D", 40_000_000.0),
    ]
    .map(|(id, principal)| {
        let trade = BenchTrade {
            id: id.to_owned(),
            netting_set: NettingSetId::bilateral(id, "CSA-BENCH"),
            ir_delta_3m: principal * (33.0 / 365.0) * 1e-4,
            mtm: Money::from_model_value(principal * 0.045 * (32.0 / 360.0), Currency::USD)
                .expect("bench mtm"),
            attributes: Default::default(),
        };
        (id, Arc::new(trade))
    });

    for (index, (id, trade)) in trades.iter().cycle().take(n_positions).enumerate() {
        let position = Position::new(
            format!("POS_{index}"),
            DUMMY_ENTITY_ID,
            *id,
            Arc::<BenchTrade>::clone(trade),
            1.0,
            PositionUnit::Notional(None),
        )
        .expect("bench: margin position");
        builder = builder.position(position);
    }
    builder.build().expect("bench: margin portfolio")
}

fn bench_margin_aggregation(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_margin_aggregation");
    group.sample_size(10);
    let as_of = date!(2025 - 01 - 01);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("USD discount"),
        )
        .expect("USD market");
    let collateral_balances = finstack_quant_core::FxHashMap::default();

    // Decimal worksheet. Each $10m lot earns $40k over 32 days on ACT/360
    // at par discount. IR risk is 33 days on ACT/365 at one basis point of
    // principal, SIMM v2.6 D.2 regular 3M weight 90. Each set has 64 or 256
    // lots. Allow one microdollar for floating-point accumulation.
    for (n_positions, total_im, total_vm, sets) in [
        (
            256_usize,
            5_207_671.232_876_712,
            -25_600_000.0,
            [
                ("A", 520_767.123_287_671_25, -2_560_000.0),
                ("B", 1_041_534.246_575_342_5, -5_120_000.0),
                ("C", 1_562_301.369_863_013_7, -7_680_000.0),
                ("D", 2_083_068.493_150_685, -10_240_000.0),
            ],
        ),
        (
            1_024,
            20_830_684.931_506_85,
            -102_400_000.0,
            [
                ("A", 2_083_068.493_150_685, -10_240_000.0),
                ("B", 4_166_136.986_301_37, -20_480_000.0),
                ("C", 6_249_205.479_452_055, -30_720_000.0),
                ("D", 8_332_273.972_602_74, -40_960_000.0),
            ],
        ),
    ] {
        let portfolio = margin_portfolio(n_positions, as_of);
        let result = portfolio_margin(&portfolio, &market, as_of, &collateral_balances)
            .expect("portfolio margin");
        assert!(result.degraded_positions.is_empty());
        assert_eq!(result.positions_without_margin, 0);
        assert_eq!(result.total_positions, n_positions);
        assert_eq!(result.by_netting_set.len(), 4);
        assert!((result.total_initial_margin.amount() - total_im).abs() < 1e-6);
        assert_eq!(result.total_variation_margin.amount(), total_vm);
        for (id, im, vm) in sets {
            let set = &result.by_netting_set[&NettingSetId::bilateral(id, "CSA-BENCH")];
            assert!((set.initial_margin.amount() - im).abs() < 1e-6);
            assert_eq!(set.variation_margin.amount(), vm);
        }
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{n_positions}pos_x_4sets")),
            &n_positions,
            |b, _| {
                b.iter(|| {
                    portfolio_margin(
                        std::hint::black_box(&portfolio),
                        std::hint::black_box(&market),
                        as_of,
                        std::hint::black_box(&collateral_balances),
                    )
                    .expect("bench: portfolio margin")
                });
            },
        );
    }
    group.finish();
}

fn bench_expiry_resolved_curvature(c: &mut Criterion) {
    let calculator = SimmCalculator::new(finstack_quant_margin::SimmVersion::default())
        .expect("embedded registry");
    let mut group = c.benchmark_group("simm_expiry_resolved_curvature");
    // SIMM v2.6 paragraph 11 and D.2. Per-factor curvature USD 480.8219178
    // after separate 14-day and 365-day expiry scaling. Same 5Y tenor,
    // squared subcurve correlation 0.993², theta zero, 99.5% normal quantile,
    // IR historical volatility ratio 0.47. Decimal worksheet, USD 1e-6.
    for (factor_count, expected) in [(16, 229_781.968_695_182_32), (64, 918_869.469_211_724_9)] {
        let mut sensitivities = SimmSensitivities::new(Currency::USD);
        sensitivities.curvature = (0..factor_count)
            .flat_map(|factor| {
                [("2W", 1_000.0), ("1Y", -1_000.0)].map(|(expiry, vega)| SimmCurvatureSensitivity {
                    risk_class: SimmRiskClass::InterestRate,
                    bucket: "USD".into(),
                    factor: format!("CURVE_{factor}"),
                    risk_tenor: Some("5Y".into()),
                    expiry_tenor: expiry.into(),
                    volatility_weighted_vega: vega,
                })
            })
            .collect();
        let as_of = date!(2025 - 01 - 15);
        let result = calculator
            .calculate_from_sensitivities(&sensitivities, Currency::USD, as_of)
            .expect("IR curvature");
        assert!((result.amount.amount() - expected).abs() < 1e-6);
        assert!((result.breakdown["IR_Curvature"].amount() - expected).abs() < 1e-6);
        group.bench_with_input(
            BenchmarkId::from_parameter(factor_count),
            &sensitivities,
            |b, sensitivities| {
                b.iter(|| {
                    calculator
                        .calculate_from_sensitivities(
                            std::hint::black_box(sensitivities),
                            Currency::USD,
                            as_of,
                        )
                        .expect("valid expiry-resolved curvature inputs")
                });
            },
        );
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_margin_aggregation,
    bench_expiry_resolved_curvature
);
criterion_main!(benches);
