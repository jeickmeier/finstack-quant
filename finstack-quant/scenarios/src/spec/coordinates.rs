//! Exact, unadjusted date and native-time selectors shared by market adapters.

use crate::error::{Error, Result};
use finstack_quant_core::dates::{BusinessDayConvention, Date, Tenor, parse_iso_date};

/// Direct recipe selectors apply only to exact par-CDS nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ParQuote<'a> {
    Id(&'a str),
    Index(usize),
}

impl<'a> ParQuote<'a> {
    pub(crate) fn parse(label: &'a str) -> Result<Option<Self>> {
        let invalid = || Error::Validation(format!("Invalid par-CDS quote selector '{label}'"));
        if let Some(id) = label.strip_prefix("quote:") {
            if id.trim().is_empty() || id.trim() != id {
                return Err(invalid());
            }
            return Ok(Some(Self::Id(id)));
        }
        if let Some(index) = label.strip_prefix("index:") {
            if !index.bytes().all(|b| b.is_ascii_digit()) {
                return Err(invalid());
            }
            return Ok(Some(Self::Index(index.parse().map_err(|_| invalid())?)));
        }
        Ok(None)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum NodeCoordinate {
    Time(f64),
    Date(Date),
    Tenor { origin: Option<Date>, tenor: Tenor },
}

impl NodeCoordinate {
    pub(crate) fn parse(label: &str) -> Result<Self> {
        let invalid = || Error::InvalidTenor(format!("Invalid node coordinate '{label}'"));
        if label.is_empty() || label.chars().any(char::is_whitespace) {
            return Err(invalid());
        }
        if let Some(text) = label.strip_prefix("time:") {
            let time = text.parse::<f64>().map_err(|_| invalid())?;
            // An unrepresentable nonzero coordinate must not select the origin.
            let significand = text.split(['e', 'E']).next().unwrap_or_default();
            if !time.is_finite()
                || (time == 0.0 && significand.bytes().any(|d| matches!(d, b'1'..=b'9')))
            {
                return Err(invalid());
            }
            return Ok(Self::Time(if time == 0.0 { 0.0 } else { time }));
        }
        if let Some((origin, tenor)) = label.split_once('+') {
            return Ok(Self::Tenor {
                origin: Some(parse_iso_date(origin).map_err(|_| invalid())?),
                tenor: Tenor::parse(tenor).map_err(|_| invalid())?,
            });
        }
        if label.contains('-') {
            return Ok(Self::Date(parse_iso_date(label).map_err(|_| invalid())?));
        }
        Ok(Self::Tenor {
            origin: None,
            tenor: Tenor::parse(label).map_err(|e| Error::InvalidTenor(e.to_string()))?,
        })
    }

    pub(crate) fn resolve(self, default_origin: Date) -> Result<Date> {
        match self {
            Self::Date(date) => Ok(date),
            Self::Tenor { origin, tenor } => Ok(tenor.add_to_date(
                origin.unwrap_or(default_origin),
                None,
                BusinessDayConvention::Unadjusted,
            )?),
            Self::Time(_) => Err(Error::InvalidTenor(
                "A native curve coordinate has no unique calendar date".into(),
            )),
        }
    }
}
