use crate::common::{sensitivity_market, test_fx_market, with_other_curve};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use finstack_quant_factor::{BumpSizeConfig, FactorDefinition, FactorId};
use finstack_quant_factor::{FactorType, MarketMapping};
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::sensitivity::{
    FactorPnlProfile, compute_factor_sensitivities, compute_pnl_profiles,
};
use finstack_quant_portfolio::types::DUMMY_ENTITY_ID;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::MarketDependencies;
use finstack_quant_valuations::pricer::InstrumentType;
use std::any::Any;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use time::macros::date;

use finstack_quant_valuations::instruments::rates::deposit::Deposit;
/// Only counts calls and injects malformed values or unavailable metadata.
/// PV and dependencies are those of the actual deposit.
#[derive(Clone)]
pub(super) struct CountedDeposit {
    inner: Deposit,
    nonfinite: bool,
    money_value_calls: Option<Arc<AtomicUsize>>,
    raw_value_calls: Option<Arc<AtomicUsize>>,
    dependencies_fail: bool,
}
finstack_quant_valuations::impl_empty_cashflow_provider!(
    CountedDeposit,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);
impl CountedDeposit {
    pub(super) fn new(id: &str, curve: &str) -> Self {
        let inner = Deposit::builder()
            .id(id.into())
            .notional(Money::from((100_000_i64, Currency::USD)))
            .start_date(date!(2025 - 01 - 01))
            .maturity(date!(2026 - 01 - 01))
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .fixed_rate_opt(Some(rust_decimal::Decimal::ZERO))
            .discount_curve_id(curve.into())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .unwrap();
        Self {
            inner,
            nonfinite: false,
            money_value_calls: None,
            raw_value_calls: None,
            dependencies_fail: false,
        }
    }
    pub(super) fn non_finite_raw(id: &str) -> Self {
        Self {
            nonfinite: true,
            ..Self::new(id, "USD-OIS")
        }
    }
    pub(super) fn with_dependency_failure(self) -> Self {
        Self {
            dependencies_fail: true,
            ..self
        }
    }
    pub(super) fn with_raw_value_calls(self, calls: Arc<AtomicUsize>) -> Self {
        Self {
            raw_value_calls: Some(calls),
            ..self
        }
    }
}

impl Instrument for CountedDeposit {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.inner.includes_valuation_date_cashflows()
    }
    fn id(&self) -> &str {
        self.inner.id()
    }

    fn key(&self) -> InstrumentType {
        self.inner.key()
    }

    fn default_model(&self) -> finstack_quant_valuations::pricer::ModelKey {
        self.inner.default_model()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn attributes(&self) -> &Attributes {
        self.inner.attributes()
    }

    fn attributes_mut(&mut self) -> &mut Attributes {
        self.inner.attributes_mut()
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn base_value(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        if let Some(calls) = &self.money_value_calls {
            calls.fetch_add(1, Ordering::Relaxed);
        }
        self.inner.value(market, as_of)
    }

    fn base_value_raw(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        if let Some(calls) = &self.raw_value_calls {
            calls.fetch_add(1, Ordering::Relaxed);
        }
        if self.nonfinite {
            return Ok(f64::NAN);
        }
        self.inner.value_raw(market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, Currency)> {
        Ok((
            self.base_value_raw(market, as_of)?,
            self.inner.notional.currency(),
        ))
    }

    fn value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, Currency)> {
        if self.nonfinite {
            return Ok((
                self.base_value_raw(market, as_of)?,
                self.inner.notional.currency(),
            ));
        }
        let (base, currency) = self.inner.value_raw_with_currency(market, as_of)?;
        if let Some(calls) = &self.raw_value_calls {
            calls.fetch_add(1, Ordering::Relaxed);
        }
        Ok((base, currency))
    }

    fn market_dependencies(&self) -> Result<MarketDependencies> {
        if self.dependencies_fail {
            return Err(Error::Validation(
                "mock dependency introspection failed".to_string(),
            ));
        }
        self.inner.market_dependencies()
    }
}

#[test]
fn profile_deserialization_rejects_bad_axes_unknown_fields_and_duplicate_ids() {
    let valid = serde_json::json!({"base_currency":"USD","factor_id":"rates","position_ids":["p"],"shifts":[0.0],"bump_size":1.0,"coordinate":"rates_bp","bump_units":"rate_bp","position_pnls":[[0.0]]});
    assert!(serde_json::from_value::<FactorPnlProfile>(valid.clone()).is_ok());
    for (field, value) in [
        ("position_pnls", serde_json::json!([[]])),
        ("shifts", serde_json::json!([])),
        ("bump_size", serde_json::json!(0.0)),
        ("coordinate", serde_json::json!("vol_points")),
        ("stale", serde_json::json!(true)),
    ] {
        let mut malformed = valid.clone();
        malformed[field] = value;
        assert!(serde_json::from_value::<FactorPnlProfile>(malformed).is_err());
    }
}

#[test]
fn profile_validation_rejects_duplicate_ids_and_non_finite_values() {
    let mut profile = FactorPnlProfile {
        base_currency: Currency::USD,
        factor_id: FactorId::new("rates"),
        position_ids: vec!["p".to_string(), "p".to_string()],
        shifts: vec![0.0],
        bump_size: 1.0,
        coordinate: finstack_quant_factor::FactorCoordinate::RatesBp,
        bump_units: BumpUnits::RateBp,
        position_pnls: vec![vec![0.0, 0.0]],
    };
    assert!(profile.validate().is_err());
    profile.position_ids[1] = "q".to_string();
    assert!(profile.validate().is_ok());
    profile.shifts[0] = f64::INFINITY;
    assert!(profile.validate().is_err());
    profile.shifts[0] = 0.0;
    profile.bump_size = f64::NAN;
    assert!(profile.validate().is_err());
    profile.bump_size = 1.0;
    profile.position_pnls[0][1] = f64::NAN;
    assert!(profile.validate().is_err());
}

fn portfolio(as_of: Date, positions: Vec<(&str, Arc<dyn Instrument>, f64)>) -> Portfolio {
    let mut builder = Portfolio::builder("repricing-test")
        .base_currency(Currency::USD)
        .as_of(as_of);
    for (id, instrument, qty) in positions {
        let inst_id = instrument.id().to_owned();
        builder = builder.position(
            Position::new(
                id,
                DUMMY_ENTITY_ID,
                inst_id,
                instrument,
                qty,
                PositionUnit::Units,
            )
            .expect("position"),
        );
    }
    builder.build().expect("portfolio")
}

#[test]
fn full_repricing_rejects_too_few_points() {
    let as_of = date!(2025 - 01 - 01);
    let empty = portfolio(as_of, vec![]);
    let result = compute_pnl_profiles(&empty, &[], &MarketContext::new(), as_of, None, Some(2));
    assert!(
        result.is_err(),
        "full repricing engine must return a validation error instead of panicking"
    );
}

#[test]
fn delta_engine_usd_per_basis_point() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = CountedDeposit::new("curve-inst", "USD-OIS");
    let book = portfolio(as_of, vec![("curve-pos", Arc::new(instrument), 1.0)]);
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let matrix = compute_factor_sensitivities(
        &book,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
    )?;

    // 100,000 face at DF(1Y)=0.97. Central USD per bp.
    assert!((matrix.delta(0, 0).unwrap() + 9.700000016166667).abs() < 1e-10);
    Ok(())
}

#[test]
fn full_repricing_reprices_triangulated_fx_cross_for_any_leg_change() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = test_fx_market()?;
    let instrument = crate::common::eur_forward("eur-jpy", Currency::JPY, 100, 165.);
    let book = portfolio(as_of, vec![("eur-jpy", Arc::new(instrument), 1.0)]);
    let factors = vec![FactorDefinition {
        id: FactorId::new("usd-eur"),
        factor_type: FactorType::Fx,
        market_mapping: finstack_quant_factor::MarketMapping::FxRate {
            pair: (Currency::USD, Currency::EUR),
        },
        description: None,
    }];

    let profiles = compute_pnl_profiles(
        &book,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
        Some(5),
    )?;
    // EUR 100 at JPY 165. Spot 1.10 and JPY 150 per USD.
    assert_eq!(profiles[0].shifts, [-2., -1., 0., 1., 2.]);
    for (row, amount) in profiles[0].position_pnls.iter().zip([
        2.24489795918367,
        1.11111111111111,
        0.,
        -1.08910891089109,
        -2.15686274509804,
    ]) {
        assert!((row[0] - amount).abs() < 1e-10, "{row:?} vs {amount}");
    }
    Ok(())
}

#[test]
fn delta_and_full_grid_use_requested_bump_width() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = CountedDeposit::new("curve-inst", "USD-OIS");
    let book = portfolio(as_of, vec![("curve-pos", Arc::new(instrument), 1.0)]);
    let factor_id = FactorId::new("rates");
    let factors = vec![FactorDefinition {
        id: factor_id.clone(),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let mut bump_config = BumpSizeConfig::default();
    bump_config.overrides.insert(factor_id, 5.0);
    let matrix =
        compute_factor_sensitivities(&book, &factors, &market, as_of, Some(bump_config.clone()))?;

    assert!((matrix.delta(0, 0).unwrap() + 9.700000404166673).abs() < 1e-10);
    let profiles =
        compute_pnl_profiles(&book, &factors, &market, as_of, Some(bump_config), Some(5))?;
    for (row, amount) in profiles[0].position_pnls.iter().zip([
        97.04851617071,
        48.51212702109,
        0.,
        -48.48787702058,
        -96.95151616263,
    ]) {
        assert!((row[0] - amount).abs() < 1e-9);
    }

    Ok(())
}

#[test]
fn test_full_repricing_rejects_zero_bump_size() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = CountedDeposit::new("curve-inst", "USD-OIS");
    let book = portfolio(as_of, vec![("curve-pos", Arc::new(instrument), 1.0)]);
    let factor_id = FactorId::new("rates");
    let factors = vec![FactorDefinition {
        id: factor_id.clone(),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let mut bump_config = BumpSizeConfig::default();
    bump_config.overrides.insert(factor_id, 0.0);
    assert!(
        compute_pnl_profiles(
            &book,
            &factors,
            &market,
            as_of,
            Some(bump_config.clone()),
            Some(5),
        )
        .is_err()
    );
    let result = compute_factor_sensitivities(&book, &factors, &market, as_of, Some(bump_config));

    assert!(
        result.is_err(),
        "zero bump size must return an error instead of a NaN delta"
    );
    Ok(())
}

#[test]
fn full_repricing_reports_factor_errors_in_input_order() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = CountedDeposit::new("curve-inst", "USD-OIS");
    let book = portfolio(as_of, vec![("curve-pos", Arc::new(instrument), 1.0)]);
    let first_id = FactorId::new("first-invalid");
    let second_id = FactorId::new("second-invalid");
    let factors = vec![
        FactorDefinition {
            id: first_id.clone(),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        },
        FactorDefinition {
            id: second_id.clone(),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        },
    ];
    let mut bump_config = BumpSizeConfig::default();
    bump_config.overrides.insert(first_id, 0.0);
    bump_config.overrides.insert(second_id, 0.0);

    let error = compute_pnl_profiles(&book, &factors, &market, as_of, Some(bump_config), Some(5))
        .expect_err("both factors are invalid");
    let message = error.to_string();
    assert!(
        message.contains("first-invalid"),
        "logical first factor must win: {message}"
    );
    assert!(
        !message.contains("second-invalid"),
        "later factor error must not win: {message}"
    );
    Ok(())
}

#[test]
fn full_repricing_rejects_non_finite_base_pv() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = CountedDeposit::non_finite_raw("bad-inst");
    let book = portfolio(as_of, vec![("bad-pos", Arc::new(instrument), 1.0)]);
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let err = compute_pnl_profiles(
        &book,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
        Some(5),
    )
    .expect_err("non-finite base PV must fail fast");
    let msg = err.to_string();
    assert!(
        msg.contains("non-finite base PV") && !msg.contains("minor 15"),
        "unexpected error: {msg}"
    );
    Ok(())
}

#[test]
fn test_full_repricing_engine_pnl_profiles_include_center_scenario() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = CountedDeposit::new("curve-inst", "USD-OIS");
    let book = portfolio(as_of, vec![("curve-pos", Arc::new(instrument), 1.0)]);
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let profiles = compute_pnl_profiles(
        &book,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
        Some(5),
    )?;

    assert_eq!(profiles.len(), 1);
    let profile = &profiles[0];
    assert_eq!(profile.shifts, vec![-2.0, -1.0, 0.0, 1.0, 2.0]);
    // USD 97,000 times the ACT/365F parallel discount shift at one year.
    for (row, target) in profile.position_pnls.iter().zip([
        19.40194012934,
        9.70048501617,
        0.,
        -9.69951501617,
        -19.39806012933,
    ]) {
        assert!((row[0] - target).abs() < 1e-9);
    }
    Ok(())
}

#[test]
fn full_repricing_reuses_base_pv_for_zero_shift() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let raw_calls = Arc::new(AtomicUsize::new(0));
    let money_calls = Arc::new(AtomicUsize::new(0));
    let mut instrument = CountedDeposit::new("curve-inst", "USD-OIS");
    instrument.raw_value_calls = Some(Arc::clone(&raw_calls));
    instrument.money_value_calls = Some(Arc::clone(&money_calls));
    let book = portfolio(as_of, vec![("curve-pos", Arc::new(instrument), 1.0)]);
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let profiles = compute_pnl_profiles(
        &book,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
        Some(5),
    )?;

    assert_eq!(profiles[0].position_pnls[2], vec![0.0]);
    assert_eq!(
        raw_calls.load(Ordering::Relaxed),
        5,
        "one combined base raw PV plus four non-zero grid shocks should be priced"
    );
    assert_eq!(
        money_calls.load(Ordering::Relaxed),
        0,
        "currency validation must not trigger a second Money pricing call"
    );
    Ok(())
}

#[test]
fn full_repricing_fails_closed_when_cross_currency_fx_is_missing() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let usd = CountedDeposit::new("usd-inst", "USD-OIS");
    let mut eur = CountedDeposit::new("eur-inst", "USD-OIS");
    eur.inner.notional = Money::from((100_000_i64, Currency::EUR));
    let book = portfolio(
        as_of,
        vec![
            ("usd-pos", Arc::new(usd), 1.0),
            ("eur-pos", Arc::new(eur), 1.0),
        ],
    );
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let error = compute_pnl_profiles(
        &book,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
        Some(5),
    )
    .expect_err("cross-currency conversion without FX must fail");
    let message = error.to_string();
    assert!(
        message.contains("FX matrix") || message.contains("FX conversion"),
        "unexpected error: {message}"
    );
    Ok(())
}

#[test]
fn delta_skips_unaffected_and_profiles_keep_zero_rows() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = with_other_curve(sensitivity_market(as_of)?, as_of)?;
    let affected_calls = Arc::new(AtomicUsize::new(0));
    let unaffected_calls = Arc::new(AtomicUsize::new(0));
    let mut affected = CountedDeposit::new("affected", "USD-OIS");
    affected.raw_value_calls = Some(Arc::clone(&affected_calls));
    let mut unaffected = CountedDeposit::new("unaffected", "USD-OTHER");
    unaffected.raw_value_calls = Some(Arc::clone(&unaffected_calls));
    let book = portfolio(
        as_of,
        vec![
            ("affected", Arc::new(affected), 1.0),
            ("unaffected", Arc::new(unaffected), 1.0),
        ],
    );
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let matrix = compute_factor_sensitivities(
        &book,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
    )?;
    assert!((matrix.delta(0, 0).unwrap() + 9.700000016166667).abs() < 1e-10);
    assert_eq!(matrix.delta(1, 0).expect("in range"), 0.0);
    assert_eq!(
        affected_calls.load(Ordering::Relaxed),
        2,
        "matrix extraction needs only the two central endpoints"
    );
    assert_eq!(
        unaffected_calls.load(Ordering::Relaxed),
        0,
        "a proven-unaffected sensitivity row needs no endpoint pricing"
    );
    let profile = compute_pnl_profiles(
        &book,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
        Some(5),
    )?;
    for (row, target) in profile[0].position_pnls.iter().zip([
        19.40194012934,
        9.70048501617,
        0.,
        -9.69951501617,
        -19.39806012933,
    ]) {
        assert!((row[0] - target).abs() < 1e-9);
        assert_eq!(row[1], 0.);
    }
    Ok(())
}

#[test]
fn delta_reprices_dependency_failures_conservatively() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = with_other_curve(sensitivity_market(as_of)?, as_of)?;
    let calls = Arc::new(AtomicUsize::new(0));
    let mut unresolved = CountedDeposit::new("unresolved", "USD-OTHER").with_dependency_failure();
    unresolved.raw_value_calls = Some(Arc::clone(&calls));
    let book = portfolio(as_of, vec![("unresolved", Arc::new(unresolved), 1.0)]);
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let matrix = compute_factor_sensitivities(
        &book,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
    )?;

    assert_eq!(matrix.delta(0, 0).expect("in range"), 0.0);
    assert_eq!(
        calls.load(Ordering::Relaxed),
        2,
        "failed dependency introspection must price both central endpoints"
    );
    Ok(())
}

#[test]
fn delta_routes_curve_mapping_by_actual_market_storage() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = with_other_curve(sensitivity_market(as_of)?, as_of)?;
    let calls = Arc::new(AtomicUsize::new(0));
    let mut instrument = CountedDeposit::new("custom", "USD-OTHER");
    instrument.raw_value_calls = Some(Arc::clone(&calls));
    let book = portfolio(as_of, vec![("custom", Arc::new(instrument), 1.0)]);
    let factors = vec![FactorDefinition {
        id: FactorId::new("custom"),
        factor_type: FactorType::Custom {
            name: "curve".to_string(),
            units: BumpUnits::RateBp,
        },
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    compute_factor_sensitivities(
        &book,
        &factors,
        &market,
        as_of,
        Some(BumpSizeConfig {
            overrides: [(finstack_quant_factor::FactorId::new("custom"), 1.0)].into(),
            ..Default::default()
        }),
    )?;

    assert_eq!(
        calls.load(Ordering::Relaxed),
        0,
        "declared factor type must not override the exact stored curve role"
    );
    Ok(())
}

#[test]
fn sensitivity_extraction_prices_two_endpoints_independent_of_profile_grid() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let calls = Arc::new(AtomicUsize::new(0));
    let mut instrument = CountedDeposit::new("counted", "USD-OIS");
    instrument.raw_value_calls = Some(Arc::clone(&calls));
    let book = portfolio(as_of, vec![("counted", Arc::new(instrument), 1.0)]);
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];
    let _reference = compute_factor_sensitivities(
        &book,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
    )?;
    assert_eq!(calls.swap(0, Ordering::Relaxed), 2);
    for points in [3, 5, 7] {
        let profiles = compute_pnl_profiles(
            &book,
            &factors,
            &market,
            as_of,
            Some(crate::common::one_unit_bumps()),
            Some(points),
        )?;
        assert_eq!(profiles[0].position_pnls.len(), points);
        assert_eq!(calls.swap(0, Ordering::Relaxed), points);
    }
    Ok(())
}

#[test]
fn weighted_sensitivity_and_profile_overflow_fail_with_finite_endpoint_pvs() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = CountedDeposit::new("large-weight", "USD-OIS");
    let book = portfolio(as_of, vec![("large-weight", Arc::new(instrument), 1e308)]);
    let factors = [FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];
    let error = compute_factor_sensitivities(
        &book,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
    )
    .expect_err("finite endpoints must not produce an infinite weighted sensitivity");
    assert!(
        error
            .to_string()
            .contains("non-finite weighted sensitivity")
    );
    let error = compute_pnl_profiles(
        &book,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
        Some(5),
    )
    .expect_err("weighted profile overflow must fail before JSON serialization");
    assert!(error.to_string().contains("non-finite weighted P&L"));
    Ok(())
}

#[test]
fn full_repricing_engine_directly_rejects_factors_without_exposure() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let empty = portfolio(as_of, vec![]);
    let market = finstack_quant_core::market_data::context::MarketContext::new();

    let credit_hierarchy = vec![FactorDefinition {
        id: FactorId::new("credit::generic"),
        factor_type: FactorType::Credit,
        market_mapping: MarketMapping::AssignmentCredit,
        description: None,
    }];
    let err = compute_pnl_profiles(
        &empty,
        &credit_hierarchy,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
        Some(5),
    )
    .expect_err("assignment-driven credit factor must be rejected directly by engine");
    assert!(
        matches!(err, finstack_quant_portfolio::Error::InvalidInput(_))
            && err.to_string().contains("credit::generic"),
        "{err}"
    );

    let empty_bucketed = vec![FactorDefinition {
        id: FactorId::new("empty-bucket"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveBucketed {
            curve_id: CurveId::new("USD-OIS"),
            tenor_weights: vec![],
        },
        description: None,
    }];
    let err = compute_pnl_profiles(
        &empty,
        &empty_bucketed,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
        Some(5),
    )
    .expect_err("empty bucketed mapping must be rejected directly by engine");
    assert!(
        matches!(
            err,
            finstack_quant_portfolio::Error::Core(finstack_quant_core::Error::Validation(_))
        ) && err.to_string().contains("empty-bucket"),
        "{err}"
    );
    Ok(())
}

#[test]
fn full_repricing_engine_rejects_full_multiplicative_move_on_price_curve() -> Result<()> {
    use finstack_quant_core::market_data::term_structures::{PriceCurve, PriceCurveKind};

    let as_of = date!(2025 - 01 - 01);
    let empty = portfolio(as_of, vec![]);
    let wti = PriceCurve::builder("WTI")
        .kind(PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, 80.0), (1.0, 100.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .build()?;
    let market = sensitivity_market(as_of)?.insert(wti)?;
    let factors = vec![FactorDefinition {
        id: FactorId::new("commodity::wti"),
        factor_type: FactorType::Commodity,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("WTI")],
            units: BumpUnits::Percent,
        },
        description: None,
    }];

    // 5-point grid with 50% bump reaches ±100% -> must fail before scenario repricing.
    let too_wide = BumpSizeConfig {
        equity_pct: Some(50.0),
        ..Default::default()
    };
    let err = compute_pnl_profiles(&empty, &factors, &market, as_of, Some(too_wide), Some(5))
        .expect_err("±100% commodity price curve grid must be rejected");
    let msg = err.to_string();
    assert!(
        matches!(err, finstack_quant_portfolio::Error::InvalidInput(_))
            && msg.contains("commodity::wti")
            && msg.contains("100%"),
        "{msg}"
    );

    // 5-point grid with 5% bump reaches ±10% -> valid.
    let valid = BumpSizeConfig {
        equity_pct: Some(5.0),
        ..Default::default()
    };
    let profiles = compute_pnl_profiles(&empty, &factors, &market, as_of, Some(valid), Some(5))?;
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].moves(), vec![-10.0, -5.0, 0.0, 5.0, 10.0]);
    Ok(())
}
