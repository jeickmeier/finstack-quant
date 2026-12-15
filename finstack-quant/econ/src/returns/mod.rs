//! Research on market reactions and return predictability.
//!
//! Event windows follow MacKinlay (1997), [Event Studies in Economics and
//! Finance](https://ideas.repec.org/a/aea/jeclit/v35y1997i1p13-39.html).

mod events;
mod predictive;

pub(crate) use events::event_study_example;
pub(crate) use predictive::predictive_example;

pub use events::{AnnouncementEffect, EventAsset, EventStudyFit, EventStudySpec, event_study};
pub use predictive::{PredictiveFit, PredictiveOrigin, PredictiveSpec, predictive};
