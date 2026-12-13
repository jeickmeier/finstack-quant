//! Field declarations shared between checked public types and private serde mirrors.

/// Declare a struct and its private serde remote with one field list.
///
/// Deriving a serde remote on the public type would expose unchecked inherent
/// methods. The checked trait implementations stay with the owner and call
/// the private mirror only after validating output or before validating input.
/// Field documentation and schema constraints belong on the public type.
/// Put field serde adapters after any schema attributes.
#[macro_export]
macro_rules! wire_fields {
    (
        $(#[$outer:meta])*
        pub struct $name:ident {
            $(
                $(#[doc = $doc:literal])*
                $(#[schemars $schema:tt])*
                $(#[serde $adapter:tt])*
                $vis:vis $field:ident: $ty:ty
            ),+ $(,)?
        }
        #[serde $remote:tt]
        struct $wire:ident;
    ) => {
        $(#[$outer])*
        pub struct $name {
            $(
                $(#[doc = $doc])*
                $(#[schemars $schema])*
                $(#[serde $adapter])*
                $vis $field: $ty,
            )+
        }

        #[derive(serde::Serialize, serde::Deserialize)]
        #[serde $remote]
        struct $wire {
            $(
                $(#[serde $adapter])*
                $field: $ty,
            )+
        }
    };
}
