//! Finite credit inputs. JSON would silently serialize a nonfinite float as
//! null, including an optional amount that then looks like absent collateral.

use finstack_quant_core::{Error, Result};

/// Validate that a value is finite, returning [`Error::Validation`] if not.
pub(crate) fn check_finite(field: &'static str, value: f64) -> Result<()> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(Error::Validation(format!(
            "input field '{field}' is not finite: {value}"
        )))
    }
}

// Keep remote derives private. Deriving on the public type also exposes
// unchecked inherent methods that shadow the validated serde traits. A slice
// here can be a Vec<f64> or the zero/one-element view of Option<f64>.
macro_rules! finite_credit_input {
    // Score inputs are entirely ratios. The same list defines their wire fields.
    ($ty:ident, [$($field:ident),+ $(,)?] $(,)?) => {
        const _: () = {
            use $ty as Input;
            #[derive(serde::Serialize, serde::Deserialize)]
            #[serde(remote = "Input", deny_unknown_fields)]
            struct Wire {
                $($field: f64,)+
            }
            $crate::credit::input::finite_credit_input!($ty, Wire, [$($field),+]);
        };
    };
    ($ty:ident, $wire:ident, [$($field:ident),+ $(,)?] $(, $slice:ident)? $(,)?) => {
        impl $ty {
            /// Check that every supplied numeric field can be represented in JSON.
            /// Financial range and cross-field constraints remain with the calculation.
            ///
            /// # Errors
            ///
            /// Returns a validation error for a NaN or infinite input.
            pub fn validate_finite(&self) -> finstack_quant_core::Result<()> {
                $($crate::credit::input::check_finite(stringify!($field), self.$field)?;)+
                $(finstack_quant_core::validation::validate_f64_slice_finite(
                    self.$slice.as_slice(), stringify!($slice),
                )?;)?
                Ok(())
            }
        }

        impl serde::Serialize for $ty {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
                self.validate_finite().map_err(serde::ser::Error::custom)?;
                $wire::serialize(self, serializer)
            }
        }

        impl<'de> serde::Deserialize<'de> for $ty {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
                let input = $wire::deserialize(deserializer)?;
                input.validate_finite().map_err(serde::de::Error::custom)?;
                Ok(input)
            }
        }
    };
}

pub(crate) use finite_credit_input;
