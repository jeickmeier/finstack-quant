//! Build script for finstack-quant-core: generates calendar implementations from JSON.

#[path = "build/generate_calendars.rs"]
mod generate_calendars;

use std::{io, path::PathBuf};

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=data/calendars");
    println!("cargo:rerun-if-changed=build/generate_calendars.rs");
    let manifest = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR")
            .ok_or_else(|| io::Error::other("CARGO_MANIFEST_DIR not set"))?,
    );
    let output = PathBuf::from(
        std::env::var_os("OUT_DIR").ok_or_else(|| io::Error::other("OUT_DIR not set"))?,
    );
    generate_calendars::generate(
        &manifest.join("data/calendars"),
        &output.join("calendars.rs"),
    )
}
