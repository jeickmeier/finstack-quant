//! Two-region production emissions and household combustion.
pub(super) fn spec() -> crate::FootprintSpec {
    crate::FootprintSpec {
        table: super::accounts::table(),
        satellites: vec![crate::Satellite {
            name: "emissions".into(),
            unit: "t CO2".into(),
            production: vec![10., 10.],
            direct: vec![1., 1.],
        }],
        demand_shock: Some(vec![vec![7.8, 0.], vec![0., 0.]]),
        current: None,
        region_map: None,
        industry_map: None,
        factors: None,
    }
}
