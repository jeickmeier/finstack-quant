//! Embedded structured-credit assumptions registry.

use crate::structured_credit::pricing::stochastic::calibrations::{
    CloCalibration, CmbsCalibration, RmbsCalibration,
};
use crate::structured_credit::types::{DealFees, DealType, IncentiveFeeSpec};
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Tenor;
use finstack_quant_core::embedded_registry::EmbeddedJsonRegistry;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, InputError, Result};
use serde::{Deserialize, Serialize};

pub(crate) const DEFAULT_REFI_RATE: f64 = 0.04;
const DEFAULT_PREPAYMENT_CPR: f64 = 0.2;
const DEFAULT_CDR: f64 = 0.02;
const DEFAULT_RECOVERY_RATE: f64 = 0.6;
const DEFAULT_RECOVERY_LAG_MONTHS: u32 = 12;

pub(crate) const RMBS_STANDARD_CALIBRATION: RmbsCalibration = RmbsCalibration {
    base_cdr: 0.02,
    default_correlation: 0.05,
    base_cpr: 0.06,
    prepay_factor_loading: 0.4,
    cpr_volatility: 0.2,
    refi_sensitivity: 2.0,
    burnout_rate: 0.1,
};

pub(crate) const CLO_STANDARD_CALIBRATION: CloCalibration = CloCalibration {
    base_cdr: 0.02,
    default_correlation: 0.2,
    base_cpr: 0.2,
    prepay_factor_loading: 0.25,
    cpr_volatility: 0.15,
};

pub(crate) const CMBS_STANDARD_CALIBRATION: CmbsCalibration = CmbsCalibration {
    base_cdr: 0.025,
    default_correlation: 0.15,
    base_cpr: 0.03,
    prepay_factor_loading: 0.2,
    cpr_volatility: 0.1,
};

pub(crate) const CMO_COLLATERAL_DEFAULTS: CmoCollateralDefaults = CmoCollateralDefaults {
    wac: 0.045,
    wam_months: 360,
    servicing_fee_bp: 25.0,
    guarantee_fee_bp: 25.0,
    speed_multiplier: 1.0,
};

pub(crate) fn default_prepayment_spec() -> PrepaymentModelSpec {
    PrepaymentModelSpec::Constant {
        cpr: DEFAULT_PREPAYMENT_CPR,
    }
}

pub(crate) fn default_default_spec() -> DefaultModelSpec {
    DefaultModelSpec::Constant { cdr: DEFAULT_CDR }
}

pub(crate) fn default_recovery_spec() -> RecoveryModelSpec {
    RecoveryModelSpec {
        rate: DEFAULT_RECOVERY_RATE,
        recovery_lag: DEFAULT_RECOVERY_LAG_MONTHS,
        severity_vector: None,
    }
}

pub(crate) fn clo_standard_fees(currency: Currency) -> DealFees {
    DealFees {
        trustee_fee: Money::from((50_000_i64, currency)),
        senior_mgmt_fee_bp: 15.0,
        subordinated_mgmt_fee_bp: 35.0,
        servicing_fee_bp: 0.0,
        master_servicer_fee_bp: None,
        special_servicer_fee_bp: None,
        workout_fee_pct: None,
        liquidation_fee_pct: None,
        incentive_fee: Some(IncentiveFeeSpec {
            hurdle_irr: 0.12,
            share: 0.2,
        }),
    }
}

pub(crate) fn abs_standard_fees(currency: Currency) -> DealFees {
    DealFees {
        trustee_fee: Money::from((25_000_i64, currency)),
        senior_mgmt_fee_bp: 0.0,
        subordinated_mgmt_fee_bp: 0.0,
        servicing_fee_bp: 50.0,
        master_servicer_fee_bp: None,
        special_servicer_fee_bp: None,
        workout_fee_pct: None,
        liquidation_fee_pct: None,
        incentive_fee: None,
    }
}

pub(crate) fn cmbs_standard_fees(currency: Currency) -> DealFees {
    DealFees {
        trustee_fee: Money::from((75_000_i64, currency)),
        senior_mgmt_fee_bp: 0.0,
        subordinated_mgmt_fee_bp: 0.0,
        servicing_fee_bp: 0.0,
        master_servicer_fee_bp: Some(25.0),
        special_servicer_fee_bp: Some(25.0),
        workout_fee_pct: None,
        liquidation_fee_pct: None,
        incentive_fee: None,
    }
}

pub(crate) fn rmbs_standard_fees(currency: Currency) -> DealFees {
    DealFees {
        trustee_fee: Money::from((30_000_i64, currency)),
        senior_mgmt_fee_bp: 0.0,
        subordinated_mgmt_fee_bp: 0.0,
        servicing_fee_bp: 25.0,
        master_servicer_fee_bp: None,
        special_servicer_fee_bp: None,
        workout_fee_pct: None,
        liquidation_fee_pct: None,
        incentive_fee: None,
    }
}

static EMBEDDED_REGISTRY: EmbeddedJsonRegistry<StructuredCreditAssumptionRegistry> =
    EmbeddedJsonRegistry::new(
        include_str!("../../data/assumptions/structured_credit_assumptions.v1.json"),
        "structured-credit assumptions",
    );

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StructuredCreditAssumptionRegistry {
    schema: String,
    market_conditions: MarketConditionsRecord,
    credit_model_defaults: CreditModelDefaultsRecord,
    cmo_collateral_defaults: CmoCollateralDefaultsRecord,
    simulation: SimulationRecord,
    stochastic_calibrations: StochasticCalibrationsRecord,
    deal_profiles: Vec<DealProfileRecord>,
}

impl StructuredCreditAssumptionRegistry {
    #[cfg(test)]
    pub(crate) fn market_conditions(&self) -> f64 {
        self.market_conditions.refi_rate
    }

    #[cfg(test)]
    pub(crate) fn default_prepayment_spec(&self) -> PrepaymentModelSpec {
        PrepaymentModelSpec::constant_cpr(self.credit_model_defaults.prepayment_cpr)
            .expect("valid model")
    }

    #[cfg(test)]
    pub(crate) fn default_default_spec(&self) -> DefaultModelSpec {
        DefaultModelSpec::constant_cdr(self.credit_model_defaults.default_cdr).expect("valid model")
    }

    #[cfg(test)]
    pub(crate) fn default_recovery_spec(&self) -> RecoveryModelSpec {
        RecoveryModelSpec::with_lag(
            self.credit_model_defaults.recovery_rate,
            self.credit_model_defaults.recovery_lag_months,
        )
        .expect("valid model")
    }

    #[cfg(test)]
    pub(crate) fn cmo_collateral_defaults(&self) -> CmoCollateralDefaults {
        CmoCollateralDefaults {
            wac: self.cmo_collateral_defaults.wac,
            wam_months: self.cmo_collateral_defaults.wam_months,
            servicing_fee_bp: self.cmo_collateral_defaults.servicing_fee_bp,
            guarantee_fee_bp: self.cmo_collateral_defaults.guarantee_fee_bp,
            speed_multiplier: self.cmo_collateral_defaults.speed_multiplier,
        }
    }

    pub(crate) fn pool_balance_cleanup_threshold(&self) -> f64 {
        self.simulation.pool_balance_cleanup_threshold
    }

    #[cfg(test)]
    pub(crate) fn rmbs_stochastic_calibration(&self, id: &str) -> Result<RmbsCalibration> {
        let record = self
            .stochastic_calibrations
            .rmbs_profiles
            .iter()
            .find(|record| record.ids.iter().any(|candidate| candidate == id))
            .ok_or_else(|| not_found("RMBS stochastic calibration", id))?;
        Ok(RmbsCalibration {
            base_cdr: record.base_cdr,
            default_correlation: record.default_correlation,
            base_cpr: record.base_cpr,
            prepay_factor_loading: record.prepay_factor_loading,
            cpr_volatility: record.cpr_volatility,
            refi_sensitivity: record.refi_sensitivity,
            burnout_rate: record.burnout_rate,
        })
    }

    #[cfg(test)]
    pub(crate) fn clo_stochastic_calibration(&self, id: &str) -> Result<CloCalibration> {
        let record = self
            .stochastic_calibrations
            .clo_profiles
            .iter()
            .find(|record| record.ids.iter().any(|candidate| candidate == id))
            .ok_or_else(|| not_found("CLO stochastic calibration", id))?;
        Ok(CloCalibration {
            base_cdr: record.base_cdr,
            default_correlation: record.default_correlation,
            base_cpr: record.base_cpr,
            prepay_factor_loading: record.prepay_factor_loading,
            cpr_volatility: record.cpr_volatility,
        })
    }

    #[cfg(test)]
    pub(crate) fn cmbs_stochastic_calibration(&self, id: &str) -> Result<CmbsCalibration> {
        let record = self
            .stochastic_calibrations
            .cmbs_profiles
            .iter()
            .find(|record| record.ids.iter().any(|candidate| candidate == id))
            .ok_or_else(|| not_found("CMBS stochastic calibration", id))?;
        Ok(CmbsCalibration {
            base_cdr: record.base_cdr,
            default_correlation: record.default_correlation,
            base_cpr: record.base_cpr,
            prepay_factor_loading: record.prepay_factor_loading,
            cpr_volatility: record.cpr_volatility,
        })
    }

    #[cfg(test)]
    pub(crate) fn deal_fees(&self, id: &str, currency: Currency) -> Result<DealFees> {
        let fees = &self.deal_profile(id)?.fees;
        Ok(DealFees {
            trustee_fee: Money::new(fees.trustee_fee, currency)?,
            senior_mgmt_fee_bp: fees.senior_mgmt_fee_bp,
            subordinated_mgmt_fee_bp: fees.subordinated_mgmt_fee_bp,
            servicing_fee_bp: fees.servicing_fee_bp,
            master_servicer_fee_bp: fees.master_servicer_fee_bp,
            special_servicer_fee_bp: fees.special_servicer_fee_bp,
            workout_fee_pct: None,
            liquidation_fee_pct: None,
            incentive_fee: fees.incentive_fee,
        })
    }

    pub(crate) fn constructor_defaults(&self, id: &str) -> Result<ConstructorDefaults> {
        let profile = self.deal_profile(id)?;
        Ok(ConstructorDefaults {
            frequency: profile.constructor.frequency.tenor(),
            quote_compounding: profile.constructor.quote_compounding,
            prepayment_spec: profile.constructor.prepayment.spec()?,
            default_spec: DefaultModelSpec::constant_cdr(profile.constructor.default_cdr)?,
            recovery_spec: RecoveryModelSpec::with_lag(
                profile.constructor.recovery_rate,
                profile.constructor.recovery_lag_months,
            )?,
        })
    }

    fn deal_profile(&self, id: &str) -> Result<&DealProfileRecord> {
        self.deal_profiles
            .iter()
            .find(|profile| profile.ids.iter().any(|candidate| candidate == id))
            .ok_or_else(|| not_found("structured-credit deal profile", id))
    }

    fn validate(&self) -> Result<()> {
        if self.schema != "finstack_quant.structured_credit_assumptions/1" {
            return Err(Error::Validation(format!(
                "unsupported structured-credit assumptions schema version '{}'",
                self.schema
            )));
        }
        finstack_quant_core::validation::validate_f64_unit_interval(
            self.market_conditions.refi_rate,
            "refi rate",
        )?;
        finstack_quant_core::validation::validate_f64_unit_interval(
            self.credit_model_defaults.prepayment_cpr,
            "default prepayment CPR",
        )?;
        finstack_quant_core::validation::validate_f64_unit_interval(
            self.credit_model_defaults.default_cdr,
            "default CDR",
        )?;
        finstack_quant_core::validation::validate_f64_unit_interval(
            self.credit_model_defaults.recovery_rate,
            "default recovery rate",
        )?;
        finstack_quant_core::validation::validate_f64_unit_interval(
            self.cmo_collateral_defaults.wac,
            "CMO collateral WAC",
        )?;
        validate_nonzero_u32(
            self.cmo_collateral_defaults.wam_months,
            "CMO collateral WAM",
        )?;
        validate_nonnegative_finite(
            self.cmo_collateral_defaults.servicing_fee_bp,
            "cmo_collateral_defaults.servicing_fee_bp",
        )?;
        validate_nonnegative_finite(
            self.cmo_collateral_defaults.guarantee_fee_bp,
            "cmo_collateral_defaults.guarantee_fee_bp",
        )?;
        validate_nonnegative_finite(
            self.cmo_collateral_defaults.speed_multiplier,
            "CMO collateral PSA multiplier",
        )?;
        validate_nonnegative_finite(
            self.simulation.pool_balance_cleanup_threshold,
            "pool balance cleanup threshold",
        )?;
        finstack_quant_core::validation::validate_unique_ids(
            "structured-credit assumptions registry",
            "structured-credit deal profile",
            self.deal_profiles
                .iter()
                .map(|profile| profile.ids.as_slice()),
        )?;
        finstack_quant_core::validation::validate_unique_ids(
            "structured-credit assumptions registry",
            "RMBS stochastic calibration",
            self.stochastic_calibrations
                .rmbs_profiles
                .iter()
                .map(|record| record.ids.as_slice()),
        )?;
        finstack_quant_core::validation::validate_unique_ids(
            "structured-credit assumptions registry",
            "CLO stochastic calibration",
            self.stochastic_calibrations
                .clo_profiles
                .iter()
                .map(|record| record.ids.as_slice()),
        )?;
        finstack_quant_core::validation::validate_unique_ids(
            "structured-credit assumptions registry",
            "CMBS stochastic calibration",
            self.stochastic_calibrations
                .cmbs_profiles
                .iter()
                .map(|record| record.ids.as_slice()),
        )?;

        for record in &self.stochastic_calibrations.rmbs_profiles {
            validate_rmbs_stochastic_record(record)?;
        }
        for record in &self.stochastic_calibrations.clo_profiles {
            validate_clo_stochastic_record(record)?;
        }
        for record in &self.stochastic_calibrations.cmbs_profiles {
            validate_cmbs_stochastic_record(record)?;
        }
        for profile in &self.deal_profiles {
            validate_fee_record(&profile.fees)?;
            validate_constructor_record(&profile.constructor)?;
        }
        Ok(())
    }
}

pub(crate) struct ConstructorDefaults {
    pub(crate) frequency: Tenor,
    pub(crate) quote_compounding: Compounding,
    pub(crate) prepayment_spec: PrepaymentModelSpec,
    pub(crate) default_spec: DefaultModelSpec,
    pub(crate) recovery_spec: RecoveryModelSpec,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CmoCollateralDefaults {
    pub(crate) wac: f64,
    pub(crate) wam_months: u32,
    pub(crate) servicing_fee_bp: f64,
    pub(crate) guarantee_fee_bp: f64,
    pub(crate) speed_multiplier: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MarketConditionsRecord {
    refi_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CreditModelDefaultsRecord {
    prepayment_cpr: f64,
    default_cdr: f64,
    recovery_rate: f64,
    recovery_lag_months: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CmoCollateralDefaultsRecord {
    wac: f64,
    wam_months: u32,
    servicing_fee_bp: f64,
    guarantee_fee_bp: f64,
    speed_multiplier: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SimulationRecord {
    pool_balance_cleanup_threshold: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StochasticCalibrationsRecord {
    rmbs_profiles: Vec<RmbsStochasticRecord>,
    clo_profiles: Vec<CloStochasticRecord>,
    cmbs_profiles: Vec<CmbsStochasticRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RmbsStochasticRecord {
    ids: Vec<String>,
    base_cdr: f64,
    default_correlation: f64,
    base_cpr: f64,
    prepay_factor_loading: f64,
    cpr_volatility: f64,
    default_factor_loading: f64,
    default_mean_reversion: f64,
    default_volatility: f64,
    refi_sensitivity: f64,
    burnout_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CloStochasticRecord {
    ids: Vec<String>,
    base_cdr: f64,
    default_correlation: f64,
    base_cpr: f64,
    prepay_factor_loading: f64,
    cpr_volatility: f64,
    default_factor_loading: f64,
    default_mean_reversion: f64,
    default_volatility: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CmbsStochasticRecord {
    ids: Vec<String>,
    base_cdr: f64,
    default_correlation: f64,
    base_cpr: f64,
    prepay_factor_loading: f64,
    cpr_volatility: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DealProfileRecord {
    ids: Vec<String>,
    deal_type: DealType,
    fees: FeeRecord,
    constructor: ConstructorRecord,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FeeRecord {
    trustee_fee: f64,
    senior_mgmt_fee_bp: f64,
    subordinated_mgmt_fee_bp: f64,
    servicing_fee_bp: f64,
    master_servicer_fee_bp: Option<f64>,
    special_servicer_fee_bp: Option<f64>,
    #[serde(default)]
    incentive_fee: Option<IncentiveFeeSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConstructorRecord {
    frequency: ConstructorFrequency,
    quote_compounding: Compounding,
    prepayment: ConstructorPrepaymentRecord,
    default_cdr: f64,
    recovery_rate: f64,
    recovery_lag_months: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ConstructorFrequency {
    Monthly,
    Quarterly,
}

impl ConstructorFrequency {
    fn tenor(self) -> Tenor {
        match self {
            Self::Monthly => Tenor::monthly(),
            Self::Quarterly => Tenor::quarterly(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConstructorPrepaymentRecord {
    kind: ConstructorPrepaymentKind,
    rate: f64,
    lockout_months: Option<u32>,
}

impl ConstructorPrepaymentRecord {
    fn spec(&self) -> Result<PrepaymentModelSpec> {
        match self.kind {
            ConstructorPrepaymentKind::ConstantCpr => PrepaymentModelSpec::constant_cpr(self.rate),
            ConstructorPrepaymentKind::Psa => PrepaymentModelSpec::psa(self.rate),
            ConstructorPrepaymentKind::MonthlyAbsSpeed => PrepaymentModelSpec::abs(self.rate),
            ConstructorPrepaymentKind::CmbsLockout => {
                PrepaymentModelSpec::cmbs_with_lockout(self.lockout_months.unwrap_or(0), self.rate)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ConstructorPrepaymentKind {
    ConstantCpr,
    Psa,
    MonthlyAbsSpeed,
    CmbsLockout,
}

pub(crate) fn embedded_registry() -> Result<&'static StructuredCreditAssumptionRegistry> {
    EMBEDDED_REGISTRY.load_validated(StructuredCreditAssumptionRegistry::validate)
}

fn validate_rmbs_stochastic_record(record: &RmbsStochasticRecord) -> Result<()> {
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.base_cdr,
        "RMBS stochastic base CDR",
    )?;
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.default_correlation,
        "RMBS stochastic default correlation",
    )?;
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.base_cpr,
        "RMBS stochastic base CPR",
    )?;
    validate_factor_loading(
        record.prepay_factor_loading,
        "RMBS stochastic prepay factor loading",
    )?;
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.cpr_volatility,
        "RMBS stochastic CPR volatility",
    )?;
    validate_factor_loading(
        record.default_factor_loading,
        "RMBS stochastic default factor loading",
    )?;
    validate_nonnegative_finite(
        record.default_mean_reversion,
        "RMBS stochastic default mean reversion",
    )?;
    validate_nonnegative_finite(
        record.default_volatility,
        "RMBS stochastic default volatility",
    )?;
    validate_nonnegative_finite(record.refi_sensitivity, "RMBS stochastic refi sensitivity")?;
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.burnout_rate,
        "RMBS stochastic burnout rate",
    )
}

fn validate_clo_stochastic_record(record: &CloStochasticRecord) -> Result<()> {
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.base_cdr,
        "CLO stochastic base CDR",
    )?;
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.default_correlation,
        "CLO stochastic default correlation",
    )?;
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.base_cpr,
        "CLO stochastic base CPR",
    )?;
    validate_factor_loading(
        record.prepay_factor_loading,
        "CLO stochastic prepay factor loading",
    )?;
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.cpr_volatility,
        "CLO stochastic CPR volatility",
    )?;
    validate_factor_loading(
        record.default_factor_loading,
        "CLO stochastic default factor loading",
    )?;
    validate_nonnegative_finite(
        record.default_mean_reversion,
        "CLO stochastic default mean reversion",
    )?;
    validate_nonnegative_finite(
        record.default_volatility,
        "CLO stochastic default volatility",
    )
}

fn validate_cmbs_stochastic_record(record: &CmbsStochasticRecord) -> Result<()> {
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.base_cdr,
        "CMBS stochastic base CDR",
    )?;
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.default_correlation,
        "CMBS stochastic default correlation",
    )?;
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.base_cpr,
        "CMBS stochastic base CPR",
    )?;
    validate_factor_loading(
        record.prepay_factor_loading,
        "CMBS stochastic prepay factor loading",
    )?;
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.cpr_volatility,
        "CMBS stochastic CPR volatility",
    )
}

fn validate_fee_record(record: &FeeRecord) -> Result<()> {
    validate_nonnegative_finite(record.trustee_fee, "trustee fee")?;
    validate_nonnegative_finite(record.senior_mgmt_fee_bp, "senior management fee bp")?;
    validate_nonnegative_finite(
        record.subordinated_mgmt_fee_bp,
        "subordinated management fee bp",
    )?;
    validate_nonnegative_finite(record.servicing_fee_bp, "servicing fee bp")?;
    if let Some(fee) = record.master_servicer_fee_bp {
        validate_nonnegative_finite(fee, "master servicer fee bp")?;
    }
    if let Some(incentive) = record.incentive_fee
        && (!incentive.hurdle_irr.is_finite()
            || !incentive.share.is_finite()
            || !(0.0..=1.0).contains(&incentive.share))
    {
        return Err(finstack_quant_core::Error::Validation(
            "incentive fee needs a finite hurdle IRR and a share in [0, 1]".into(),
        ));
    }
    if let Some(fee) = record.special_servicer_fee_bp {
        validate_nonnegative_finite(fee, "special servicer fee bp")?;
    }
    Ok(())
}

fn validate_constructor_record(record: &ConstructorRecord) -> Result<()> {
    validate_nonnegative_finite(record.prepayment.rate, "constructor prepayment rate")?;
    if matches!(
        record.prepayment.kind,
        ConstructorPrepaymentKind::CmbsLockout
    ) && record.prepayment.lockout_months.is_none()
    {
        return Err(Error::Validation(
            "CMBS lockout constructor prepayment must include lockout_months".to_string(),
        ));
    }
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.default_cdr,
        "constructor default CDR",
    )?;
    finstack_quant_core::validation::validate_f64_unit_interval(
        record.recovery_rate,
        "constructor recovery rate",
    )?;
    Ok(())
}

fn validate_nonzero_u32(value: u32, label: &str) -> Result<()> {
    if value == 0 {
        Err(Error::Validation(format!(
            "structured-credit assumptions registry has invalid {label} {value}"
        )))
    } else {
        Ok(())
    }
}

fn validate_nonnegative_finite(value: f64, label: &str) -> Result<()> {
    finstack_quant_core::validation::validate_f64_non_negative(value, label)
}

fn validate_factor_loading(value: f64, label: &str) -> Result<()> {
    if value.is_finite() && (-1.0..=1.0).contains(&value) {
        Ok(())
    } else {
        Err(Error::Validation(format!(
            "structured-credit assumptions registry has invalid {label} {value}"
        )))
    }
}

fn not_found(kind: &str, id: &str) -> Error {
    InputError::NotFound {
        id: format!("{kind} '{id}'"),
    }
    .into()
}

#[cfg(test)]
mod tests {

    /// M2.14 golden values: the canonical SDA shape at 100% SDA with the
    /// standard registry curve (peak 0.60% at month 30, plateau through 60,
    /// decline to 0.03% by 120, flat after). Historical re-implementations
    /// omitted the plateau and ended the decline at month 60, giving 0.315%
    /// at month 45 and 0.03% at month 90.
    #[test]
    fn sda_curve_golden_values() {
        let spec =
            finstack_quant_cashflows::builder::DefaultModelSpec::sda(1.0).expect("valid model");
        assert!(spec.mdr(0).is_err());
        // Monthly equivalents of the annual SDA anchors, calculated
        // independently with 42-digit Decimal survival probabilities.
        for (month, expected) in [
            (1, 0.000_016_668_194_639_689),
            (15, 0.000_250_344_410_298_805),
            (30, 0.000_501_380_294_002_146),
            (45, 0.000_501_380_294_002_146),
            (60, 0.000_501_380_294_002_146),
            (90, 0.000_262_879_748_837_229),
            (120, 0.000_025_003_438_158_998),
            (130, 0.000_025_003_438_158_998),
        ] {
            let actual = spec.mdr(month).expect("SDA");
            assert!(
                (actual - expected).abs() < 1e-14,
                "month {month}: {actual} vs {expected}"
            );
        }
    }

    #[test]
    // schema-rejection-test
    fn clo_stochastic_record_rejects_retired_default_factor_sensitivity_key() {
        let legacy = serde_json::json!({
            "ids": ["clo_standard"],
            "base_cdr": 0.02,
            "default_correlation": 0.2,
            "base_cpr": 0.2,
            "prepay_factor_loading": 0.25,
            "cpr_volatility": 0.15,
            "default_factor_sensitivity": 0.8,
            "default_mean_reversion": 0.3,
            "default_volatility": 0.4,
        });
        assert!(serde_json::from_value::<super::CloStochasticRecord>(legacy).is_err());
    }

    /// The default-side loading uses the same [-1, 1] range as every other
    /// systematic-factor loading.
    #[test]
    fn default_factor_loading_outside_unit_range_is_rejected() {
        assert!(super::validate_factor_loading(0.8, "default factor loading").is_ok());
        assert!(super::validate_factor_loading(1.5, "default factor loading").is_err());
    }

    #[test]
    fn typed_defaults_match_embedded_json_asset() {
        use finstack_quant_core::currency::Currency;

        let registry = super::embedded_registry().expect("embedded assumptions registry");

        assert_eq!(super::DEFAULT_REFI_RATE, registry.market_conditions());
        assert_eq!(
            super::default_prepayment_spec(),
            registry.default_prepayment_spec()
        );
        assert_eq!(
            super::default_default_spec(),
            registry.default_default_spec()
        );
        assert_eq!(
            super::default_recovery_spec(),
            registry.default_recovery_spec()
        );
        assert_eq!(
            super::CMO_COLLATERAL_DEFAULTS,
            registry.cmo_collateral_defaults()
        );

        assert_eq!(
            super::RMBS_STANDARD_CALIBRATION,
            registry
                .rmbs_stochastic_calibration("rmbs_standard")
                .expect("rmbs_standard calibration")
        );
        assert_eq!(
            super::CLO_STANDARD_CALIBRATION,
            registry
                .clo_stochastic_calibration("clo_standard")
                .expect("clo_standard calibration")
        );
        assert_eq!(
            super::CMBS_STANDARD_CALIBRATION,
            registry
                .cmbs_stochastic_calibration("cmbs_standard")
                .expect("cmbs_standard calibration")
        );

        let assert_fees_eq = |actual: super::DealFees, expected: super::DealFees| {
            assert_eq!(actual.trustee_fee, expected.trustee_fee);
            assert_eq!(actual.senior_mgmt_fee_bp, expected.senior_mgmt_fee_bp);
            assert_eq!(
                actual.subordinated_mgmt_fee_bp,
                expected.subordinated_mgmt_fee_bp
            );
            assert_eq!(actual.servicing_fee_bp, expected.servicing_fee_bp);
            assert_eq!(
                actual.master_servicer_fee_bp,
                expected.master_servicer_fee_bp
            );
            assert_eq!(
                actual.special_servicer_fee_bp,
                expected.special_servicer_fee_bp
            );
            assert_eq!(actual.workout_fee_pct, expected.workout_fee_pct);
            assert_eq!(actual.liquidation_fee_pct, expected.liquidation_fee_pct);
            assert_eq!(actual.incentive_fee, expected.incentive_fee);
        };

        for (actual, id) in [
            (super::clo_standard_fees(Currency::USD), "clo_standard"),
            (super::abs_standard_fees(Currency::USD), "abs_auto_standard"),
            (super::cmbs_standard_fees(Currency::USD), "cmbs_standard"),
            (super::rmbs_standard_fees(Currency::USD), "rmbs_standard"),
        ] {
            let expected = registry
                .deal_fees(id, Currency::USD)
                .expect("standard deal fees");
            assert_fees_eq(actual, expected);
        }
    }
}
