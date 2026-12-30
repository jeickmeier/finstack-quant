//! Long-run covariance, spectral inference and historical Fourier projections.
//! Frequencies are cycles per observation. Empirical powers live on discrete
//! bins while parametric transfer functions give a continuous two-sided
//! density evaluated on the nonnegative half of the frequency grid.

mod covariance;
mod filters;
mod periodogram;
mod response;

pub use covariance::{LongRunDivisor, LongRunFit, LongRunSpec, long_run_covariance};
pub use filters::{FilterResponseFit, FilterResponseSpec, ResponseFilter, filter_response};
pub(crate) use periodogram::regular_grid;
pub use periodogram::{
    FourierFilterFit, FourierFilterSpec, PeriodogramTestFit, PeriodogramTestSpec, fourier_filter,
    periodogram_test,
};
pub use response::{
    ArSpectrumFit, ArSpectrumSpec, BurgSpectrumFit, BurgSpectrumSpec, TransferFit, TransferSpec,
    ar_spectrum, burg_spectrum, transfer,
};
