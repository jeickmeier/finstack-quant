//! Select the OECD 2023 release covering calendar year 2020.
use crate::{IoCatalogueSpec, IoProvider};

pub(super) fn spec() -> IoCatalogueSpec {
    IoCatalogueSpec {
        provider: Some(IoProvider::OecdIcio),
        release: Some("2023".into()),
        year: Some(2020),
        files: vec![],
        cache: vec![],
        replace: false,
    }
}
