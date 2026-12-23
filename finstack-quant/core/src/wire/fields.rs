//! Field declarations and serde impls shared between checked public types and
//! private serde mirrors.

/// Declare a struct and its private serde remote with one field list.
///
/// Deriving a serde remote on the public type would expose unchecked inherent
/// methods. The owner keeps the check and passes it to
/// [`checked_wire!`](crate::checked_wire), which calls the private mirror only
/// after validating output or before validating input.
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

/// Implement `Serialize` and `Deserialize` through a private serde mirror from
/// [`wire_fields!`](crate::wire_fields).
///
/// `$check` is the owner's own `fn(&Self) -> Result<_, impl Display>`. It runs
/// before a value is written and after one is read, and its message becomes the
/// serde error.
#[macro_export]
macro_rules! checked_wire {
    ($name:ty, $wire:ident, $check:expr) => {
        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(
                &self,
                serializer: S,
            ) -> std::result::Result<S::Ok, S::Error> {
                $check(self).map_err(serde::ser::Error::custom)?;
                $wire::serialize(self, serializer)
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> std::result::Result<Self, D::Error> {
                let value = $wire::deserialize(deserializer)?;
                $check(&value).map_err(serde::de::Error::custom)?;
                Ok(value)
            }
        }
    };
}
