//! Research on market reactions and return predictability.
//!
//! Event windows follow MacKinlay (1997), [Event Studies in Economics and
//! Finance](https://ideas.repec.org/a/aea/jeclit/v35y1997i1p13-39.html).
//!
//! Event studies sum market-adjusted simple returns over trading sessions. Predictive
//! regressions instead require additive returns on consecutive periods and freeze predictor
//! information at each forecast origin.

mod events;
mod predictive;

pub use events::{AnnouncementEffect, EventAsset, EventStudyFit, EventStudySpec, event_study};
pub use predictive::{PredictiveFit, PredictiveOrigin, PredictiveSpec, predictive};
