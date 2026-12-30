//! Dates module integration tests.
//!
//! This test suite verifies market-standard correctness for:
//! - Calendar holiday calculations (USNY, TARGET2, NYSE, GBLO, HKHK, etc.)
//! - Business day conventions (Following, ModifiedFollowing, etc.)
//! - Day count conventions (30/360, Act/360, Act/365, Act/Act, Bus/252)
//! - Schedule generation with stub rules and EOM conventions
//! - Date extensions (fiscal year, quarters, weekdays)
//!
//! # Test Organization
//!
//! - `common`: Shared date, calendar and tolerance helpers
//! - `calendars`: Built-in regional calendar holiday tests
//! - `adjustment`: Business day convention tests
//! - `registry`: free calendar lookup and resolution tests
//! - `generated`: Low-level bitset and helper tests
//! - `daycount`: Day count convention tests
//! - `schedule`: Schedule generation tests
//! - `extensions`: DateExt trait tests
//! - `fx_forward`: Rejected FX forward value-date inputs

mod common;

// Calendar Infrastructure
mod adjustment;

mod calendars;

mod generated;

mod registry;

// Day Count Conventions
mod daycount;

// Schedules & Utilities
mod extensions;

mod fx_forward;

mod schedule;
