use super::*;
use crate::Portfolio;
use crate::position::{Position, PositionUnit};
use crate::types::{DUMMY_ENTITY_ID, Entity};
use finstack_quant_core::types::Attributes;
use finstack_quant_margin::Marginable;
use finstack_quant_margin::calculators::im::ClearingHouseImCalculator;
use finstack_quant_margin::types::{CsaSpec, OtcMarginSpec, VmParameters};
use finstack_quant_valuations::instruments::{Instrument, MarketDependencies};
use finstack_quant_valuations::pricer::InstrumentType;
use std::any::Any;
use std::sync::Arc;
use time::macros::date;

#[derive(Clone)]
struct TestMarginableInstrument {
    id: String,
    netting_set_id: NettingSetId,
    attributes: Attributes,
    ir_delta: f64,
    mtm: Money,
    margin_spec: Option<OtcMarginSpec>,
    im_exposure_base: Option<Money>,
}

impl TestMarginableInstrument {
    fn new(id: &str, netting_set_id: NettingSetId, ir_delta: f64, mtm: Money) -> Self {
        Self {
            id: id.to_string(),
            netting_set_id,
            attributes: Attributes::default(),
            ir_delta,
            mtm,
            margin_spec: None,
            im_exposure_base: None,
        }
    }

    fn with_margin_spec(mut self, margin_spec: OtcMarginSpec) -> Self {
        self.margin_spec = Some(margin_spec);
        self
    }

    fn with_im_exposure_base(mut self, im_exposure_base: Money) -> Self {
        self.im_exposure_base = Some(im_exposure_base);
        self
    }
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    TestMarginableInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for TestMarginableInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn id(&self) -> &str {
        &self.id
    }

    fn key(&self) -> InstrumentType {
        InstrumentType::Irs
    }

    fn expiry(&self) -> Option<Date> {
        Some(date!(2025 - 01 - 01))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn attributes(&self) -> &Attributes {
        &self.attributes
    }

    fn attributes_mut(&mut self) -> &mut Attributes {
        &mut self.attributes
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn base_value(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        Ok(self.mtm)
    }

    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        Ok(MarketDependencies::new())
    }

    fn as_marginable(&self) -> Option<&dyn Marginable> {
        Some(self)
    }
}

impl Marginable for TestMarginableInstrument {
    fn id(&self) -> &str {
        &self.id
    }

    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        self.margin_spec.as_ref()
    }

    fn netting_set_id(&self) -> Option<NettingSetId> {
        Some(self.netting_set_id.clone())
    }

    fn simm_sensitivities(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<SimmSensitivities> {
        let mut sensitivities = SimmSensitivities::new(self.mtm.currency());
        sensitivities.add_ir_delta(self.mtm.currency(), "5Y", self.ir_delta);
        Ok(sensitivities)
    }

    fn mtm_for_vm(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        Ok(self.mtm)
    }

    fn im_exposure_base(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Option<Money>> {
        Ok(self.im_exposure_base)
    }
}

#[test]
fn production_csa_threshold_is_applied_once_with_mpor_and_separate_custody() {
    let as_of = date!(2024 - 01 - 01);
    for (mta, current, segregated, expected_transfer) in [
        (1500.0, 13000.0, true, 0.0),
        (1000.0, 13000.0, true, 1000.0),
        (1000.0, 16000.0, false, -2000.0),
    ] {
        let mut spec = OtcMarginSpec::usd_bilateral().unwrap();
        spec.csa.id = "shared-csa".into();
        let params = spec.csa.im_params.as_mut().unwrap();
        params.mpor_days = 40;
        params.threshold = Money::new(10000.0, Currency::USD).unwrap();
        params.mta = Money::new(mta, Currency::USD).unwrap();
        params.segregated = segregated;
        let mut builder = Portfolio::builder("two-netting-sets")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new(DUMMY_ENTITY_ID));
        for n in ["a", "b"] {
            let instrument = Arc::new(
                TestMarginableInstrument::new(
                    n,
                    NettingSetId::bilateral("BANK", n),
                    100.0,
                    Money::from((0_i64, Currency::USD)),
                )
                .with_margin_spec(spec.clone()),
            );
            builder = builder.position(
                Position::new(n, DUMMY_ENTITY_ID, n, instrument, 1.0, PositionUnit::Units).unwrap(),
            );
        }
        let portfolio = builder.build().unwrap();
        let current = FxHashMap::from_iter([(
            "shared-csa".to_owned(),
            Money::new(current, Currency::USD).unwrap(),
        )]);
        let result = portfolio_margin(&portfolio, &MarketContext::new(), as_of, &current).unwrap();
        // USD 5Y RW=60, no concentration, sqrt(40/10)=2 on each NS.
        assert_eq!(result.total_initial_margin.amount(), 24000.0);
        assert_eq!(result.by_csa.len(), 1);
        assert_eq!(result.total_required_im_collateral.amount(), 14000.0);
        assert_eq!(result.total_im_transfer.amount(), expected_transfer);
        assert_eq!(
            result.total_segregated_im.amount(),
            if segregated { 14000.0 } else { 0.0 }
        );
        let json = serde_json::to_string(&result).unwrap();
        let restored: PortfolioMarginResult = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.total_im_transfer, result.total_im_transfer);
        assert_eq!(restored.by_csa, result.by_csa);
    }
}

#[test]
fn production_schedule_dispatches_and_csa_methodology_conflicts_fail() {
    let as_of = date!(2024 - 01 - 01);
    let mut spec = OtcMarginSpec::bilateral_schedule(
        finstack_quant_margin::types::CsaSpec::usd_regulatory().unwrap(),
    );
    spec.csa.im_params.as_mut().unwrap().methodology = ImMethodology::Schedule;
    let instrument = Arc::new(
        TestMarginableInstrument::new(
            "schedule",
            NettingSetId::bilateral("BANK", "CSA"),
            1e12,
            Money::from((100_i64, Currency::USD)),
        )
        .with_margin_spec(spec.clone())
        .with_im_exposure_base(Money::from((1_000_000_i64, Currency::USD))),
    );
    let portfolio = Portfolio::builder("schedule")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new(DUMMY_ENTITY_ID))
        .position(
            Position::new(
                "p",
                DUMMY_ENTITY_ID,
                "schedule",
                instrument,
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        )
        .build()
        .unwrap();
    let result = portfolio_margin(
        &portfolio,
        &MarketContext::new(),
        as_of,
        &finstack_quant_core::FxHashMap::default(),
    )
    .unwrap();
    assert_eq!(
        result
            .by_netting_set
            .values()
            .next()
            .unwrap()
            .im_methodology,
        ImMethodology::Schedule
    );
    // One-year IRS grid is 1%, NGR = 1. Huge irrelevant SIMM input has no effect.
    assert_eq!(result.total_initial_margin.amount(), 10_000.0);
    spec.csa.im_params.as_mut().unwrap().methodology = ImMethodology::ClearingHouse;
    let instrument = Arc::new(
        TestMarginableInstrument::new(
            "conflict",
            NettingSetId::bilateral("BANK", "CSA"),
            0.0,
            Money::from((0_i64, Currency::USD)),
        )
        .with_margin_spec(spec),
    );
    let portfolio = Portfolio::builder("conflict")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new(DUMMY_ENTITY_ID))
        .position(
            Position::new(
                "p",
                DUMMY_ENTITY_ID,
                "conflict",
                instrument,
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        )
        .build()
        .unwrap();
    assert!(build_netting_sets(&portfolio).is_err());
}

#[test]
fn conflicting_csa_terms_are_rejected_in_either_order() {
    let mut first = OtcMarginSpec::usd_bilateral().expect("CSA");
    first.csa.vm_params.settlement_lag = 1;
    let mut second = first.clone();
    second.csa.vm_params.settlement_lag = 2;
    for specs in [[first.clone(), second.clone()], [second, first]] {
        let mut builder = Portfolio::builder("CONFLICT")
            .base_currency(Currency::USD)
            .as_of(date!(2024 - 01 - 01))
            .entity(Entity::new(DUMMY_ENTITY_ID));
        for (i, spec) in specs.into_iter().enumerate() {
            let id = format!("position-{i}");
            let instrument = Arc::new(
                TestMarginableInstrument::new(
                    &id,
                    NettingSetId::bilateral("BANK", "CSA"),
                    0.0,
                    Money::from((0_i64, Currency::USD)),
                )
                .with_margin_spec(spec),
            );
            builder = builder.position(
                Position::new(
                    id.as_str(),
                    DUMMY_ENTITY_ID,
                    &id,
                    instrument,
                    1.0,
                    PositionUnit::Units,
                )
                .unwrap(),
            );
        }
        let portfolio = builder.build().unwrap();
        let error = build_netting_sets(&portfolio).expect_err("conflicting CSA");
        assert!(
            error
                .to_string()
                .contains("Conflicting margin specifications")
        );
    }
}

#[test]
fn different_credit_classifications_share_one_agreement() {
    use finstack_quant_margin::types::{SimmCreditClassification, SimmCreditSector};
    let first = OtcMarginSpec::usd_bilateral()
        .expect("CSA")
        .with_simm_credit_classification(SimmCreditClassification::Qualifying {
            sector: SimmCreditSector::Financial,
        });
    let second =
        first
            .clone()
            .with_simm_credit_classification(SimmCreditClassification::Qualifying {
                sector: SimmCreditSector::Sovereign,
            });
    for specs in [[first.clone(), second.clone()], [second, first]] {
        let mut builder = Portfolio::builder("CONFLICT")
            .base_currency(Currency::USD)
            .as_of(date!(2024 - 01 - 01))
            .entity(Entity::new(DUMMY_ENTITY_ID));
        for (i, spec) in specs.into_iter().enumerate() {
            let id = format!("position-{i}");
            let instrument = Arc::new(
                TestMarginableInstrument::new(
                    &id,
                    NettingSetId::bilateral("BANK", "CSA"),
                    0.0,
                    Money::from((0_i64, Currency::USD)),
                )
                .with_margin_spec(spec),
            );
            builder = builder.position(
                Position::new(
                    id.as_str(),
                    DUMMY_ENTITY_ID,
                    &id,
                    instrument,
                    1.0,
                    PositionUnit::Units,
                )
                .unwrap(),
            );
        }
        let portfolio = builder.build().unwrap();
        let (netting_sets, _) = build_netting_sets(&portfolio)
            .expect("instrument classifications may differ within one CSA");
        assert_eq!(netting_sets.len(), 1);
    }
}

#[test]
fn rescale_to_mpor_uses_square_root_of_time_and_rejects_zero_source() {
    assert_eq!(rescale_to_mpor(100.0, 10, 40).unwrap(), 200.0);
    assert_eq!(rescale_to_mpor(100.0, 10, 10).unwrap(), 100.0);
    assert!(rescale_to_mpor(100.0, 0, 10).is_err());
}

#[test]
fn mo17_cross_currency_fx_delta_rebase_fails_fast() {
    let market = MarketContext::new();
    let run = MarginRun {
        market: &market,
        as_of: date!(2024 - 01 - 01),
        base_currency: Currency::USD,
        simm_calculator: SimmCalculator::new(finstack_quant_margin::SimmVersion::default())
            .expect("embedded registry"),
    };
    let mut sensitivities = SimmSensitivities::new(Currency::EUR);
    sensitivities.fx_delta.insert(Currency::USD, 1_000.0);

    let err = run
        .convert_sensitivities_to_base(sensitivities, &PositionId::new("pos-fx"))
        .expect_err("MO-17: FX-delta calc-currency rebase must not silently relabel");
    assert!(err.to_string().contains("MO-17"), "unexpected error: {err}");
}

#[test]
fn test_b2_repeated_runs_do_not_accumulate_simm_sensitivities() {
    let as_of = date!(2024 - 01 - 01);
    let netting_set_id = NettingSetId::bilateral("BANK", "CSA");
    let instrument = Arc::new(TestMarginableInstrument::new(
        "irs-1",
        netting_set_id,
        1_000_000.0,
        Money::from((0_i64, Currency::USD)),
    ));
    let position = Position::new(
        "pos-1",
        DUMMY_ENTITY_ID,
        "irs-1",
        instrument,
        1.0,
        PositionUnit::Units,
    )
    .expect("position should build");
    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new(DUMMY_ENTITY_ID))
        .position(position)
        .build()
        .expect("portfolio should build");
    let run = || {
        portfolio_margin(
            &portfolio,
            &MarketContext::new(),
            as_of,
            &finstack_quant_core::FxHashMap::default(),
        )
    };
    let first = run().expect("first margin run should succeed");
    let second = run().expect("second margin run should succeed");

    assert_eq!(first.by_netting_set.len(), 1);
    assert_eq!(second.by_netting_set.len(), 1);
    assert!(
        (first.total_initial_margin.amount() - second.total_initial_margin.amount()).abs() < 1e-9,
        "B-2 repeated margin runs should be idempotent, first IM {}, second IM {}",
        first.total_initial_margin.amount(),
        second.total_initial_margin.amount()
    );
}

#[test]
fn minor18_calculate_degrades_notional_currency_mismatch_for_vm() {
    let as_of = date!(2024 - 01 - 01);
    let netting_set_id = NettingSetId::bilateral("BANK", "CSA");
    let instrument = Arc::new(TestMarginableInstrument::new(
        "irs-1",
        netting_set_id,
        0.0,
        Money::from((100_i64, Currency::USD)),
    ));
    let position = Position::new(
        "pos-1",
        DUMMY_ENTITY_ID,
        "irs-1",
        instrument,
        1.0,
        PositionUnit::Notional(Some(Currency::EUR)),
    )
    .expect("position should build");
    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new(DUMMY_ENTITY_ID))
        .position(position)
        .build()
        .expect("portfolio should build");
    let result = portfolio_margin(
        &portfolio,
        &MarketContext::new(),
        as_of,
        &finstack_quant_core::FxHashMap::default(),
    )
    .expect("minor 18: portfolio-level margin should degrade the bad position");
    assert!(
        result
            .degraded_positions
            .iter()
            .any(|(id, reason)| id.as_str() == "pos-1" && reason.contains("notional currency")),
        "minor 18: expected degraded notional-currency mismatch, got {:?}",
        result.degraded_positions
    );
    assert_eq!(result.total_variation_margin.amount(), 0.0);
    assert_eq!(result.total_positions, 0);
    assert_eq!(result.degraded_positions.len(), 1);
    assert_eq!(result.positions_without_margin, 1);
}

#[test]
fn m13_calculate_applies_csa_vm_threshold_and_mta() {
    let as_of = date!(2024 - 01 - 01);
    let netting_set_id = NettingSetId::bilateral("BANK", "CSA");
    let mut csa = CsaSpec::usd_regulatory().expect("registry should load");
    csa.vm_params = VmParameters::with_threshold(
        Money::from((1_000_000_i64, Currency::USD)),
        Money::from((100_000_i64, Currency::USD)),
    );
    let margin_spec = OtcMarginSpec::bilateral_simm(csa);
    let instrument = Arc::new(
        TestMarginableInstrument::new(
            "irs-1",
            netting_set_id,
            0.0,
            Money::from((1_200_000_i64, Currency::USD)),
        )
        .with_margin_spec(margin_spec),
    );
    let position = Position::new(
        "pos-1",
        DUMMY_ENTITY_ID,
        "irs-1",
        instrument,
        1.0,
        PositionUnit::Units,
    )
    .expect("position should build");
    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new(DUMMY_ENTITY_ID))
        .position(position)
        .build()
        .expect("portfolio should build");
    let result = portfolio_margin(
        &portfolio,
        &MarketContext::new(),
        as_of,
        &finstack_quant_core::FxHashMap::default(),
    )
    .expect("M-13: CSA VM terms should calculate");

    assert_eq!(
        result.total_variation_margin.amount(),
        -200_000.0,
        "M-13: positive exposure above threshold is a desk collection"
    );
}

#[test]
fn m10_cleared_netting_set_uses_clearing_house_im_calculator() {
    let as_of = date!(2024 - 01 - 01);
    let netting_set_id = NettingSetId::cleared("LCH");
    let exposure_base = Money::from((10_000_000_i64, Currency::USD));
    let expected_im = ClearingHouseImCalculator::for_ccp("LCH")
        .calculate_conservative(exposure_base)
        .expect("conservative im")
        .amount();
    let instrument = Arc::new(
        TestMarginableInstrument::new(
            "irs-1",
            netting_set_id,
            9_999_999.0,
            Money::from((0_i64, Currency::USD)),
        )
        .with_im_exposure_base(exposure_base),
    );
    let position = Position::new(
        "pos-1",
        DUMMY_ENTITY_ID,
        "irs-1",
        instrument,
        1.0,
        PositionUnit::Units,
    )
    .expect("position should build");
    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new(DUMMY_ENTITY_ID))
        .position(position)
        .build()
        .expect("portfolio should build");
    let result = portfolio_margin(
        &portfolio,
        &MarketContext::new(),
        as_of,
        &finstack_quant_core::FxHashMap::default(),
    )
    .expect("M-10: cleared IM should calculate from CCP exposure base");
    let netting_set = result
        .by_netting_set
        .get(&NettingSetId::cleared("LCH"))
        .expect("M-10: cleared netting set should be present");

    assert_eq!(netting_set.im_methodology, ImMethodology::ClearingHouse);
    assert!(
        (netting_set.initial_margin.amount() - expected_im).abs() < 1e-9,
        "M-10: cleared IM should use CCP calculator, expected {expected_im}, got {}",
        netting_set.initial_margin.amount()
    );
}
