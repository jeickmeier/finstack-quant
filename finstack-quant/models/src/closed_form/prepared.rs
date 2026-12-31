//! Shared object decoding and discounted Black geometry for prepared option requests.
use super::black::black_log_time_value;
use crate::types::OptionType;
use finstack_quant_core::math::summation::log_add_exp;
use finstack_quant_core::{Error, Result};

// Serde's default struct visitor also accepts positional sequences. These
// requests require named fields, including the rows nested in the schedule.
macro_rules! read_object {
    ($deserializer:ident, $name:ident, $wire:ident) => {{
        struct Object;
        impl<'de> serde::de::Visitor<'de> for Object {
            type Value = $name;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(concat!(stringify!($name), " object"))
            }

            fn visit_map<M: serde::de::MapAccess<'de>>(
                self,
                map: M,
            ) -> std::result::Result<$name, M::Error> {
                let value = $wire::deserialize(serde::de::value::MapAccessDeserializer::new(map))?;
                value.validate().map_err(serde::de::Error::custom)?;
                Ok(value)
            }
        }
        $deserializer.deserialize_map(Object)
    }};
}
pub(super) use read_object;

// Separate total log deviation keeps an ATM premium representable even if
// the deviation itself rounds to zero. Negative infinity denotes zero risk.
pub(super) fn log_premium(
    side: OptionType,
    log_strike: f64,
    m: f64,
    sd: f64,
    log_sd: f64,
) -> Result<f64> {
    let in_money = match side {
        OptionType::Call => m > 0.0,
        OptionType::Put => m < 0.0,
    };
    let deterministic = log_sd == f64::NEG_INFINITY;
    if deterministic && !in_money {
        return Ok(f64::NEG_INFINITY);
    }
    let distance = m.abs();
    let intrinsic = if in_money { -(-distance).exp_m1() } else { 0.0 };
    let time_value = if deterministic || distance.is_infinite() {
        f64::NEG_INFINITY
    } else if distance == 0.0 && sd < 1e-8 {
        // The deviation itself may round to zero before scaling by D*K.
        log_sd - 0.5 * std::f64::consts::TAU.ln()
    } else if (sd * sd).is_infinite() {
        // Both Gaussian tails are beyond binary64 even after discounting.
        -distance
    } else if sd == 0.0 {
        return Err(Error::Internal("unresolved total deviation".into()));
    } else {
        black_log_time_value(distance, sd)?
    };
    Ok(log_strike + m.max(0.0) + log_add_exp(intrinsic.ln(), time_value))
}
