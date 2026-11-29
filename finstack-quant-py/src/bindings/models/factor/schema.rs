//! Python bindings for `finstack_quant_factor::schema`.

crate::bindings::schema_registry::domain_schema!(
    "factor_model",
    "finstack_quant.models.factor.schema"
);
