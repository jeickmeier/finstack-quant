use super::error::*;

#[test]
fn core_error_kind_is_selected_from_variant_not_message() {
    use finstack_quant_core::Error;
    use finstack_quant_core::InputError;

    let cases = [
        // A curve literally named "validation" must still classify as a
        // lookup miss — variant, not message sniffing.
        (
            Error::Input(InputError::MissingCurve {
                requested: "validation".to_string(),
                suggestions: vec![],
            }),
            "not_found",
        ),
        (
            Error::Input(InputError::CalendarNotFound {
                requested: "must be valid".to_string(),
                suggestions: vec![],
            }),
            "not_found",
        ),
        (
            Error::Input(InputError::NotFound {
                id: "invalid id containing 'not found'".to_string(),
            }),
            "not_found",
        ),
        (
            Error::Input(InputError::SolverConvergenceFailed {
                iterations: 1,
                residual: 1.0,
                last_x: 0.0,
                reason: "x".to_string(),
            }),
            "computation",
        ),
        (
            Error::CircularDependency {
                path: vec!["a".to_string()],
            },
            "computation",
        ),
        // Calibration stays "computation" even though its message contains
        // every keyword a message sniffer would match.
        (
            Error::Calibration {
                message: "not found: invalid value must be positive".to_string(),
                category: String::new(),
            },
            "computation",
        ),
        // Genuine validation keeps its kind even when an embedded
        // identifier contains "not found".
        (
            Error::Validation("curve 'not found quotes' rejected".to_string()),
            "validation",
        ),
        (Error::Input(InputError::NegativeValue), "validation"),
        (
            Error::Input(InputError::VolatilityConversionFailed {
                tolerance: 1e-8,
                residual: 1e-3,
            }),
            "computation",
        ),
        (
            Error::MetricCalculationFailed {
                metric_id: "dv01".to_string(),
                cause: Box::new(Error::Calibration {
                    message: "solver stalled".to_string(),
                    category: String::new(),
                }),
            },
            "computation",
        ),
        (
            Error::MetricCalculationFailed {
                metric_id: "dv01".to_string(),
                cause: Box::new(Error::Input(InputError::SolverConvergenceFailed {
                    iterations: 1,
                    residual: 1.0,
                    last_x: 0.0,
                    reason: "x".to_string(),
                })),
            },
            "computation",
        ),
        (
            Error::MetricCalculationFailed {
                metric_id: "ytm".to_string(),
                cause: Box::new(Error::Validation("bad quote".to_string())),
            },
            "validation",
        ),
    ];

    for (error, expected) in cases {
        assert_eq!(error.js_kind(), expected);
    }
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn native_nullable_float_values_distinguish_nonfinite_numbers_and_null() {
    use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
    use js_sys::{Array, Reflect};

    let column = TableColumn::new(
        "value",
        TableColumnData::NullableFloat64(vec![
            Some(f64::NAN),
            Some(f64::INFINITY),
            Some(f64::NEG_INFINITY),
            None,
        ]),
    );
    let table = TableEnvelope::new(vec![column], Default::default()).unwrap();
    let js = super::to_js_table_numeric(&table).unwrap();
    let columns = Array::from(&Reflect::get(&js, &"columns".into()).unwrap());
    let data = Reflect::get(&columns.get(0), &"data".into()).unwrap();
    let values = Array::from(&Reflect::get(&data, &"values".into()).unwrap());
    assert!(values.get(0).as_f64().is_some_and(f64::is_nan));
    assert_eq!(values.get(1).as_f64(), Some(f64::INFINITY));
    assert_eq!(values.get(2).as_f64(), Some(f64::NEG_INFINITY));
    assert!(values.get(3).is_null());
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn native_table_preserves_safe_integer_edges_and_rejects_lossy_exports() {
    use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
    use js_sys::{Array, Reflect};

    let table = TableEnvelope::new(
        vec![TableColumn::new(
            "count",
            TableColumnData::NullableInt64(vec![
                Some(-9_007_199_254_740_991),
                None,
                Some(9_007_199_254_740_991),
            ]),
        )],
        Default::default(),
    )
    .unwrap();
    let js = super::to_js_table_numeric(&table).unwrap();
    let columns = Array::from(&Reflect::get(&js, &"columns".into()).unwrap());
    let data = Reflect::get(&columns.get(0), &"data".into()).unwrap();
    let values = Array::from(&Reflect::get(&data, &"values".into()).unwrap());
    assert_eq!(values.get(0).as_f64(), Some(-9_007_199_254_740_991.0));
    assert!(values.get(1).is_null());
    assert_eq!(values.get(2).as_f64(), Some(9_007_199_254_740_991.0));
    for data in [
        TableColumnData::Int64(vec![9_007_199_254_740_992]),
        TableColumnData::Int64(vec![i64::MIN]),
        TableColumnData::NullableInt64(vec![None, Some(i64::MAX)]),
    ] {
        let table =
            TableEnvelope::new(vec![TableColumn::new("count", data)], Default::default()).unwrap();
        assert!(super::to_js_table_numeric(&table).is_err());
    }
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn native_table_round_trip_uses_declared_float_columns_only() {
    use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
    let table = TableEnvelope::new(
        vec![
            TableColumn::new(
                "label",
                TableColumnData::String(vec!["nan".into(), "inf".into(), "-inf".into()]),
            ),
            TableColumn::new(
                "value",
                TableColumnData::NullableFloat64(vec![Some(f64::NAN), None, Some(-0.0)]),
            ),
        ],
        Default::default(),
    )
    .unwrap();
    let value = super::to_js_table_numeric(&table).unwrap();
    let restored = super::input::js_table(value.clone(), "table").unwrap();
    assert_eq!(restored.column("label"), table.column("label"));
    assert!(matches!(&restored.get_columns()[1].data,
        TableColumnData::NullableFloat64(cells)
            if cells[0].is_some_and(f64::is_nan)
            && cells[1].is_none()
            && cells[2].is_some_and(f64::is_sign_negative)
    ));
    js_sys::Reflect::set(&value, &"extra".into(), &wasm_bindgen::JsValue::TRUE).unwrap();
    assert!(super::input::js_table(value, "table").is_err());
}
