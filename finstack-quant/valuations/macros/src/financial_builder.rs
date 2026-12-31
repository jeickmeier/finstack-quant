//! FinancialBuilder derive macro for generating type-safe builder patterns.

use proc_macro::TokenStream;
use quote::{format_ident, quote};
use std::collections::{HashMap, HashSet};
use syn::{Data, DeriveInput, Expr, Fields, Lit, Meta, parse_macro_input};

/// Implementation of the FinancialBuilder derive macro.
///
/// Automatically generates a type-safe builder with:
/// - Required fields (non-Option types must be set)
/// - Optional fields (`Option<T>`, `core::option::Option<T>`, `std::option::Option<T>`)
/// - Validation on build (e.g., start_date < maturity)
/// - Ergonomic setter methods
/// - `to_builder(&self)` for cloning an existing contract back into a builder
///
/// # Builder pattern: no-args entry point
///
/// The generated `builder()` method takes **no arguments**. All fields —
/// including required ones — are set through individual setter methods.
/// This is an intentional design choice for instrument types where the number
/// of required fields is large (e.g. `Bond` has 7+ required fields).
/// Passing them all as positional arguments would be error-prone and
/// unreadable; setters give each value a name and allow any call order.
///
/// This differs from the hand-written builders in `finstack-quant-core` for
/// market-data curves (e.g. `DiscountCurve::builder(id)`), which accept a
/// single required key — the curve identifier — as a constructor argument.
/// Curves have a natural unique key and few other required parameters,
/// making the args-based entry point both practical and ergonomic.
///
/// **Summary of the two patterns:**
///
/// | Layer | Pattern | Example | Rationale |
/// |-------|---------|---------|-----------|
/// | `finstack-quant-core` curves | `Type::builder(id)` | `DiscountCurve::builder("USD-OIS")` | Curves have a single natural key; remaining params have sensible defaults. |
/// | `finstack-quant-valuations` instruments | `Type::builder()` | `Bond::builder().id(id).notional(n)…` | Many required fields; named setters are clearer than positional args. |
///
/// # Example
///
/// ```text
/// #[derive(FinancialBuilder)]
/// pub struct Bond {
///     pub id: InstrumentId,
///     pub notional: Money,
///     pub coupon: f64,
///     pub maturity: Date,
///     pub attributes: Attributes,
/// }
///
/// // Generated builder usage:
/// let bond = Bond::builder()
///     .id(id)
///     .notional(notional)
///     .coupon(0.05)
///     .maturity(maturity)
///     .build()?;
/// ```
pub(crate) fn derive_financial_builder_impl(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let struct_name = input.ident.clone();

    if !input.generics.params.is_empty() || input.generics.where_clause.is_some() {
        return syn::Error::new_spanned(
            &input.generics,
            "FinancialBuilder does not support generic structs",
        )
        .to_compile_error()
        .into();
    }

    // Collect fields and builder annotations
    let mut required_fields: Vec<(syn::Ident, syn::Type)> = Vec::new();
    let mut optional_fields: Vec<(syn::Ident, syn::Type, syn::Type)> = Vec::new();
    let mut defaults: HashMap<syn::Ident, Expr> = HashMap::new();
    let mut staged: HashMap<syn::Ident, syn::Type> = HashMap::new();
    let mut skipped_fields = Vec::new();
    let mut field_docs: HashMap<syn::Ident, String> = HashMap::new();
    let mut generated_methods: HashSet<String> = HashSet::from([String::from("build")]);

    let mut custom_validator: Option<Expr> = None;
    for attr in &input.attrs {
        if attr.path().is_ident("builder") {
            let parsed = attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("validate") {
                    if custom_validator.is_some() {
                        return Err(meta.error("duplicate struct builder attribute `validate`"));
                    }
                    custom_validator = Some(meta.value()?.parse()?);
                    Ok(())
                } else {
                    Err(meta.error("unsupported struct builder attribute; expected validate"))
                }
            });
            if let Err(error) = parsed {
                return error.to_compile_error().into();
            }
        }
    }

    let fields = match input.data {
        Data::Struct(s) => s.fields,
        _ => {
            return syn::Error::new_spanned(
                &input.ident,
                "FinancialBuilder can only be derived for structs",
            )
            .to_compile_error()
            .into();
        }
    };

    // Treat Option<T> fields as optional.
    if let Fields::Named(named) = fields {
        for f in named.named {
            let Some(ident) = f.ident else {
                return syn::Error::new_spanned(&f.ty, "Named field should have an identifier")
                    .to_compile_error()
                    .into();
            };
            let ty = f.ty.clone();

            let docs = f
                .attrs
                .iter()
                .filter_map(|attr| {
                    if !attr.path().is_ident("doc") {
                        return None;
                    }
                    match &attr.meta {
                        Meta::NameValue(value) => match &value.value {
                            Expr::Lit(expr) => match &expr.lit {
                                Lit::Str(text) => Some(text.value().trim().to_owned()),
                                _ => None,
                            },
                            _ => None,
                        },
                        _ => None,
                    }
                })
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let docs = if docs.is_empty() {
                format!("Replacement value for `{ident}`.")
            } else {
                docs
            };
            field_docs.insert(ident.clone(), docs);

            let mut default_expr: Option<Expr> = None;
            let mut staged_ty: Option<syn::Type> = None;
            let mut default_seen = false;
            let mut staged_seen = false;
            let mut skip_seen = false;
            let mut skip = false;
            for attr in f.attrs {
                if attr.path().is_ident("builder")
                    && let Err(error) = attr.parse_nested_meta(|meta| {
                        if meta.path.is_ident("default") {
                            if default_seen {
                                return Err(meta.error("duplicate builder attribute `default`"));
                            }
                            default_seen = true;
                            // Support #[builder(default)] and #[builder(default = <expr>)]
                            if meta.input.peek(syn::Token![=]) {
                                let value: Expr = meta.value()?.parse()?;
                                default_expr = Some(value);
                            } else {
                                // Use type's Default::default()
                                let ty_default: Expr =
                                    syn::parse_quote! { ::core::default::Default::default() };
                                default_expr = Some(ty_default);
                            }
                        } else if meta.path.is_ident("staged") {
                            if staged_seen {
                                return Err(meta.error("duplicate builder attribute `staged`"));
                            }
                            staged_seen = true;
                            staged_ty = Some(meta.value()?.parse()?);
                        } else if meta.path.is_ident("skip") {
                            if skip_seen {
                                return Err(meta.error("duplicate builder attribute `skip`"));
                            }
                            skip_seen = true;
                            skip = true;
                        } else if meta.path.is_ident("optional") {
                            return Err(meta.error(
                                "unsupported builder attribute `optional`; declare Option<T> instead",
                            ));
                        } else {
                            return Err(meta.error(
                                "unsupported builder attribute; expected default, staged or skip",
                            ));
                        }
                        Ok(())
                    })
                {
                    return error.to_compile_error().into();
                }
            }

            let option_ty = match classify_option(&ty) {
                Ok(opt) => opt.cloned(),
                Err(error) => return error.to_compile_error().into(),
            };
            let is_optional = option_ty.is_some();
            if is_optional && default_expr.is_some() && !skip {
                return syn::Error::new_spanned(
                    &ident,
                    "#[builder(default)] is not allowed on Option<T> fields; optional fields already default to None",
                )
                .to_compile_error()
                .into();
            }
            if staged_ty.is_some() && (is_optional || skip || default_expr.is_some()) {
                return syn::Error::new_spanned(
                    &ident,
                    "#[builder(staged = <type>)] applies only to required non-skipped fields without a default",
                )
                .to_compile_error()
                .into();
            }

            if skip {
                let expr = default_expr.unwrap_or_else(|| {
                    syn::parse_quote! { ::core::default::Default::default() }
                });
                skipped_fields.push((ident, expr));
                continue;
            }
            let setter_name = ident.to_string();
            if !generated_methods.insert(setter_name.clone()) {
                return syn::Error::new_spanned(
                    &ident,
                    format!(
                        "FinancialBuilder setter `{setter_name}` collides with another generated method"
                    ),
                )
                .to_compile_error()
                .into();
            }
            if is_optional {
                let opt_setter_name = format!("{setter_name}_opt");
                if !generated_methods.insert(opt_setter_name.clone()) {
                    return syn::Error::new_spanned(
                        &ident,
                        format!(
                            "FinancialBuilder optional setter `{opt_setter_name}` collides with another generated method"
                        ),
                    )
                    .to_compile_error()
                    .into();
                }
            }
            if let Some(expr) = default_expr {
                defaults.insert(ident.clone(), expr);
            }
            if let Some(ty_staged) = staged_ty {
                staged.insert(ident.clone(), ty_staged);
            }

            if let Some(inner) = option_ty {
                optional_fields.push((ident, ty, inner));
            } else {
                required_fields.push((ident, ty));
            }
        }
    } else {
        return syn::Error::new_spanned(&struct_name, "FinancialBuilder requires named fields")
            .to_compile_error()
            .into();
    }

    let builder_name = format_ident!("{}Builder", struct_name);

    // Builder struct fields are Option<...> for required, and standard Option<T> for optional.
    let builder_req_fields = required_fields.iter().map(|(id, ty)| {
        if let Some(staged_ty) = staged.get(id) {
            quote! { #id: #staged_ty }
        } else {
            quote! { #id: ::core::option::Option<#ty> }
        }
    });
    let builder_opt_fields = optional_fields.iter().map(|(id, ty, _)| {
        quote! { #id: #ty }
    });

    // Setter methods
    let setter_req = required_fields.iter().map(|(id, ty)| {
        let argument = field_docs
            .get(id)
            .cloned()
            .unwrap_or_else(|| format!("Replacement value for `{id}`."));
        let doc_text = format!("Sets the `{id}` field.\n\n# Arguments\n\n* `value` - {argument}");
        if staged.contains_key(id) {
            quote! {
                #[doc = #doc_text]
                #[must_use]
                pub fn #id(mut self, value: #ty) -> Self { self.#id = ::core::convert::From::from(value); self }
            }
        } else {
            quote! {
                #[doc = #doc_text]
                #[must_use]
                pub fn #id(mut self, value: #ty) -> Self { self.#id = ::core::option::Option::Some(value); self }
            }
        }
    });
    let setter_opt = optional_fields.iter().map(|(id, ty, inner)| {
        let argument = field_docs
            .get(id)
            .cloned()
            .unwrap_or_else(|| format!("Replacement value for `{id}`."));
        let doc_text = format!("Sets the `{id}` field.\n\n# Arguments\n\n* `value` - {argument}");
        let doc_text_opt = format!(
            "Sets the `{id}` field from an optional value.\n\n# Arguments\n\n* `value` - Optional field value. Pass `None` to leave `{id}` unset."
        );
        let set_opt = format_ident!("{}_opt", id);
        quote! {
            #[doc = #doc_text]
            #[must_use]
            pub fn #id(mut self, value: #inner) -> Self { self.#id = ::core::option::Option::Some(value); self }
            #[doc = #doc_text_opt]
            #[must_use]
            pub fn #set_opt(mut self, value: #ty) -> Self { self.#id = value; self }
        }
    });

    // Required fields without a default must all be set before anything else is
    // resolved. `build()` reports every unset one in a single validation error:
    // the first in declaration order in the text
    // `"<Builder>: missing required field '<field>'"`, the others appended as
    // `" (also missing: '<field>', ...)"`.
    let builder_name_str = builder_name.to_string();
    let checked_fields: Vec<&syn::Ident> = required_fields
        .iter()
        .map(|(id, _)| id)
        .filter(|id| !defaults.contains_key(*id) && !staged.contains_key(*id))
        .collect();
    let checked_names: Vec<String> = checked_fields.iter().map(|id| id.to_string()).collect();
    // Prefixed so a binding cannot shadow a name a default expression refers to.
    let checked_binding = |id: &syn::Ident| format_ident!("__required_{}", id);
    let checked_bindings = checked_fields.iter().map(|id| checked_binding(id));
    let missing_prefix = format!("{builder_name_str}: missing required field");
    let require_fields = if checked_fields.is_empty() {
        quote! {}
    } else {
        quote! {
            let __unset = [#(self.#checked_fields.is_none()),*];
            let (#(::core::option::Option::Some(#checked_bindings),)*) = (#(self.#checked_fields,)*)
            else {
                const __NAMES: &[&str] = &[#(#checked_names),*];
                let mut __missing = __NAMES
                    .iter()
                    .copied()
                    .zip(__unset)
                    .filter_map(|(__name, __is_unset)| __is_unset.then_some(__name));
                let mut __message = ::std::string::String::from(#missing_prefix);
                if let ::core::option::Option::Some(__first) = __missing.next() {
                    __message.push_str(" '");
                    __message.push_str(__first);
                    __message.push('\'');
                }
                if let ::core::option::Option::Some(__second) = __missing.next() {
                    __message.push_str(" (also missing: '");
                    __message.push_str(__second);
                    __message.push('\'');
                    for __name in __missing {
                        __message.push_str(", '");
                        __message.push_str(__name);
                        __message.push('\'');
                    }
                    __message.push(')');
                }
                return ::core::result::Result::Err(finstack_quant_core::Error::Validation(__message));
            };
        }
    };

    // Build expression: checked required fields are already unwrapped, defaulted
    // ones evaluate lazily only on omission (allowing `?` propagation), and
    // optional fields carry through after verifying they resolve to std Option.
    let assert_std_options = optional_fields.iter().map(|(_, ty, inner)| {
        quote! {
            let _: fn(#ty) -> ::core::option::Option<#inner> = ::core::convert::identity;
        }
    });

    let assign_req = required_fields.iter().map(|(id, _)| {
        if let Some(expr) = defaults.get(id) {
            let expr_clone = expr.clone();
            quote! {
                #id: match self.#id {
                    ::core::option::Option::Some(__value) => __value,
                    ::core::option::Option::None => #expr_clone,
                }
            }
        } else if staged.contains_key(id) {
            quote! { #id: self.#id.finish(#builder_name_str)? }
        } else {
            let binding = checked_binding(id);
            quote! { #id: #binding }
        }
    });

    let assign_opt = optional_fields.iter().map(|(id, _, _)| {
        quote! { #id: self.#id }
    });

    let assign_skipped = skipped_fields
        .iter()
        .map(|(id, expr)| quote! { #id: #expr });

    let to_builder_req = required_fields.iter().map(|(id, _)| {
        if staged.contains_key(id) {
            quote! { #id: ::core::convert::From::from(::core::clone::Clone::clone(&self.#id)) }
        } else {
            quote! { #id: ::core::option::Option::Some(::core::clone::Clone::clone(&self.#id)) }
        }
    });
    let to_builder_opt = optional_fields.iter().map(|(id, _, _)| {
        quote! { #id: ::core::clone::Clone::clone(&self.#id) }
    });
    let to_builder_doc = "Seed an independent builder with the complete existing contract.";

    let builder_doc = format!("Builder for `{}`.", struct_name);
    let build_doc = "Builds the final instance.\n\n# Errors\n\nReturns a validation error naming every required field that was not set, or the validator's error for the assembled value.";
    let builder_method_doc = "Creates a new builder.";
    let validation = if let Some(validator) = custom_validator {
        quote! {
            let __validate: fn(&#struct_name) -> finstack_quant_core::Result<()> = #validator;
            __validate(&__built)?;
        }
    } else {
        quote! {
            finstack_quant_valuations_core::instruments::Instrument::validate_invariants(&__built)?;
        }
    };
    let expanded = quote! {
        #[doc = #builder_doc]
        #[must_use]
        #[derive(Default)]
        pub struct #builder_name {
            #(#builder_req_fields,)*
            #(#builder_opt_fields,)*
        }

        impl #builder_name {
            #(#setter_req)*
            #(#setter_opt)*
            #[doc = #build_doc]
            pub fn build(self) -> finstack_quant_core::Result<#struct_name> {
                #(#assert_std_options)*
                #require_fields
                let __built = #struct_name {
                    #(#assign_req,)*
                    #(#assign_opt,)*
                    #(#assign_skipped,)*
                };
                #validation
                Ok(__built)
            }
        }

        impl #struct_name {
            #[doc = #builder_method_doc]
            #[must_use]
            pub fn builder() -> #builder_name { #builder_name::default() }

            #[doc = #to_builder_doc]
            #[must_use]
            pub fn to_builder(&self) -> #builder_name {
                #builder_name {
                    #(#to_builder_req,)*
                    #(#to_builder_opt,)*
                }
            }
        }
    };

    TokenStream::from(expanded)
}

/// Classifies a field type as standard `Option<T>` (`Ok(Some(T))`), an
/// ordinary non-option type (`Ok(None)`), or rejects an unrelated/malformed
/// type named `Option`.
fn classify_option(ty: &syn::Type) -> syn::Result<Option<&syn::Type>> {
    let syn::Type::Path(path) = ty else {
        return Ok(None);
    };
    let segments: Vec<_> = path.path.segments.iter().collect();
    let is_last_option = segments.last().is_some_and(|s| s.ident == "Option");
    if path.qself.is_some() {
        return if is_last_option {
            Err(syn::Error::new_spanned(
                ty,
                "FinancialBuilder rejects qualified types named `Option`; use `Option<T>`, `core::option::Option<T>`, or `std::option::Option<T>`",
            ))
        } else {
            Ok(None)
        };
    }
    let is_std_option = match segments.as_slice() {
        [only] => path.path.leading_colon.is_none() && only.ident == "Option",
        [root, module, only] => {
            (root.ident == "std" || root.ident == "core")
                && module.ident == "option"
                && only.ident == "Option"
        }
        _ => false,
    };
    if !is_std_option {
        return if is_last_option {
            Err(syn::Error::new_spanned(
                ty,
                "FinancialBuilder rejects non-standard types named `Option`; use `Option<T>`, `core::option::Option<T>`, or `std::option::Option<T>`",
            ))
        } else {
            Ok(None)
        };
    }
    let Some(segment) = segments.last() else {
        return Ok(None);
    };
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return Err(syn::Error::new_spanned(
            ty,
            "standard `Option<T>` field must have exactly one type argument",
        ));
    };
    if arguments.args.len() != 1 {
        return Err(syn::Error::new_spanned(
            ty,
            "standard `Option<T>` field must have exactly one type argument",
        ));
    }
    match arguments.args.first() {
        Some(syn::GenericArgument::Type(inner)) => Ok(Some(inner)),
        _ => Err(syn::Error::new_spanned(
            ty,
            "standard `Option<T>` field must have exactly one type argument",
        )),
    }
}
