//! Public input-output catalogue and provider layouts.
mod reader;
mod wiod;

pub(super) use reader::provider_table;
pub use reader::{
    IoCatalogueFit, IoCatalogueSpec, IoFile, IoLayout, IoManifest, IoProvider, IoRelease,
    io_catalogue,
};
