//! Public input-output catalogue and provider layouts.
//! A catalogue entry identifies a publisher and vintage. Loading a file
//! requires a separate format and a supported parser layout.

mod reader;
mod wiod;

pub(super) use reader::provider_table;
pub use reader::{
    IoCatalogueFit, IoCatalogueSpec, IoFile, IoLayout, IoManifest, IoProvider, IoRelease,
    io_catalogue,
};
