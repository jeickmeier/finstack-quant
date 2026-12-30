//! Regional input-output example using the accounts table with its original regions and
//! industries. No extraction is applied.

pub(super) fn spec() -> crate::RegionalSpec {
    crate::RegionalSpec {
        table: super::accounts::table(),
        region_map: None,
        industry_map: None,
        extraction: None,
    }
}
