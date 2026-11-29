/// Return the canonical instrument discriminators in registry order.
#[must_use]
pub fn instrument_types() -> &'static [&'static str] {
    crate::instruments::json_loader::instrument_types()
}
