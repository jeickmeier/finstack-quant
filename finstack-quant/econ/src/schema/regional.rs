pub(super) fn spec() -> crate::RegionalSpec {
    crate::RegionalSpec {
        table: super::accounts::table(),
        region_map: None,
        industry_map: None,
        extraction: None,
    }
}
