//! Return history lengths shared by the benches that sweep series length.

/// Daily histories of 1, 5 and 10 years at 252 observations a year.
pub const HISTORIES: [usize; 3] = [252, 1_260, 2_520];
