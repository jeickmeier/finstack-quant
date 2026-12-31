//! Loader for interest rate future conventions embedded in JSON registries.

use super::json::{LoadedRegistry, RegistrySpec, require_exact_nonblank, validate_calendar_id};
use crate::market::conventions::ids::IrFutureContractId;
use crate::market::conventions::{IrFutureConventions, IrFutureReferencePeriod};
use finstack_quant_core::Error;

pub(crate) const SPEC: RegistrySpec = RegistrySpec {
    name: "IR future",
    schema: "finstack_quant.calibration.conventions.registry.v1",
    namespace: "calibration.ir_future",
};

/// Exchange tick rounding tolerance in currency units (half a cent covers
/// CME SR1/ZQ $20.835 vs exact $20.83333...).
const TICK_VALUE_ROUNDING_TOLERANCE: f64 = 0.005;

fn validate_ir_future_conventions(conv: IrFutureConventions) -> Result<IrFutureConventions, Error> {
    require_exact_nonblank(conv.index_id.as_str(), "index_id", SPEC.name)?;
    validate_calendar_id(&conv.calendar_id, "calendar_id", SPEC.name)?;

    if conv.delivery_months == 0 {
        return Err(Error::Validation(
            "IR future conventions delivery_months must be > 0".to_string(),
        ));
    }
    if !conv.face_value.is_finite() || conv.face_value <= 0.0 {
        return Err(Error::Validation(
            "IR future conventions face_value must be finite and positive".to_string(),
        ));
    }
    if !conv.tick_size.is_finite() || conv.tick_size <= 0.0 {
        return Err(Error::Validation(
            "IR future conventions tick_size must be finite and positive".to_string(),
        ));
    }
    if !conv.tick_value.is_finite() || conv.tick_value <= 0.0 {
        return Err(Error::Validation(
            "IR future conventions tick_value must be finite and positive".to_string(),
        ));
    }
    let expected_tick_value =
        conv.face_value * (f64::from(conv.delivery_months) / 12.0) / 100.0 * conv.tick_size;
    if !expected_tick_value.is_finite()
        || (conv.tick_value - expected_tick_value).abs() > TICK_VALUE_ROUNDING_TOLERANCE
    {
        return Err(Error::Validation(format!(
            "IR future conventions tick_value ({}) does not match face_value * (delivery_months/12) / 100 * tick_size ({expected_tick_value})",
            conv.tick_value
        )));
    }
    if let Some(adj) = conv.convexity_adjustment
        && !adj.is_finite()
    {
        return Err(Error::Validation(format!(
            "IR future conventions convexity_adjustment must be finite (got {adj})"
        )));
    }
    if conv.settlement_days < 0 {
        return Err(Error::Validation(
            "IR future conventions settlement_days must be non-negative".to_string(),
        ));
    }
    if conv.reference_period != IrFutureReferencePeriod::ForwardStarting
        && conv.settlement_days != 0
    {
        return Err(Error::Validation(
            "IR future conventions settlement_days must be zero for in-arrears contracts"
                .to_string(),
        ));
    }
    if conv.reference_period == IrFutureReferencePeriod::ImmQuarterInArrears
        && conv.delivery_months != 3
    {
        return Err(Error::Validation(
            "IMM-quarter IR future conventions delivery_months must equal 3".to_string(),
        ));
    }
    if matches!(
        conv.reference_period,
        IrFutureReferencePeriod::CalendarMonthInArrears
            | IrFutureReferencePeriod::BusinessMonthInArrears
    ) && conv.delivery_months != 1
    {
        return Err(Error::Validation(
            "calendar-month IR future conventions delivery_months must equal 1".to_string(),
        ));
    }

    Ok(conv)
}

/// Load IR futures conventions from JSON text.
pub(crate) fn load_registry_from_str(
    json: &str,
) -> Result<LoadedRegistry<IrFutureContractId, IrFutureConventions>, Error> {
    super::json::parse_and_rekey(
        json,
        SPEC,
        IrFutureContractId::new,
        validate_ir_future_conventions,
    )
}

/// Load the IR futures conventions from the embedded JSON registry.
pub(crate) fn load_registry()
-> Result<LoadedRegistry<IrFutureContractId, IrFutureConventions>, Error> {
    load_registry_from_str(include_str!(
        "../../../../data/conventions/ir_future_conventions.json"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::types::IndexId;

    #[test]
    fn euribor_three_month_future_contract_is_available() {
        let (_, registry) = load_registry().expect("ir future registry");
        let euribor = &registry
            .get(&IrFutureContractId::new("ICE:ER"))
            .expect("ICE:ER conventions")[0]
            .record;

        assert_eq!(euribor.index_id, IndexId::new("EUR-EURIBOR-3M"));
        assert_eq!(
            euribor.compounding,
            finstack_quant_cashflows::builder::FloatingLegCompounding::Simple
        );
        assert_eq!(
            euribor.reference_period,
            IrFutureReferencePeriod::ForwardStarting
        );
        assert_eq!(euribor.calendar_id, "target2");
        assert_eq!(euribor.settlement_days, 2);
        assert_eq!(euribor.delivery_months, 3);
        assert_eq!(euribor.face_value, 1_000_000.0);
        assert_eq!(euribor.tick_size, 0.005);
        assert_eq!(euribor.tick_value, 12.50);
    }

    #[test]
    fn mismatched_tick_ratio_is_rejected() {
        let json = r#"{
            "schema": "finstack_quant.calibration.conventions.registry.v1",
            "namespace": "calibration.ir_future",
            "version": 1,
            "entries": [{
                "ids": ["CME:BAD"],
                "effective_from": null,
                "effective_to": null,
                "provenance": { "authority": "CME", "source_version": "test", "scope": "test" },
                "record": {
                    "index_id": "USD-SOFR",
                    "compounding": { "compounded_in_arrears": { "lookback_days": 0 } },
                    "reference_period": "imm_quarter_in_arrears",
                    "calendar_id": "usny",
                    "settlement_days": 0,
                    "delivery_months": 3,
                    "face_value": 1000000.0,
                    "tick_size": 0.0025,
                    "tick_value": 12.5,
                    "convexity_adjustment": null
                }
            }]
        }"#;
        let err = load_registry_from_str(json).expect_err("mismatched tick ratio must fail");
        assert!(err.to_string().contains("tick_value"), "{err}");
    }
}
