//! Catalogue request for OECD intercountry input-output tables. The 2023 release is
//! selected independently of the 2020 accounting year.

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
