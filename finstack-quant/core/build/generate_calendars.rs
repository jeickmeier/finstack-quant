//! Build-time generator for exchange and holiday calendar implementations.
//!
/// Generate calendar implementations from JSON definitions.
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Date conventions rather than markets. They have no source-backed history, so
/// they cover the whole date domain and need no `supported_periods`.
const CONVENTION_IDS: [&str; 2] = ["weekday-me", "weekends_only"];

/// One maintained calendar definition. Unknown fields are rejected and every
/// financial control is explicit (CORE-CONVENTIONS-004 item 10).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CalendarDef {
    id: String,
    name: String,
    /// The use the calendar's data is qualified for (CORE-CONVENTIONS-005).
    purpose: Purpose,
    ignore_weekends: bool,
    /// Open the last calendar day of every month even on a Saturday or Sunday.
    #[serde(default)]
    open_month_ends: bool,
    #[serde(default)]
    supported_periods: Option<Vec<PeriodDef>>,
    notes: Option<String>,
    comment: Option<String>,
    /// Pinned primary sources for the dated data (record CORE-CONVENTIONS-005).
    #[serde(default)]
    sources: Vec<SourceDef>,
    rules: Vec<RuleDef>,
    /// Source-backed full-day openings and closures that supersede the rules.
    #[serde(default)]
    exceptions: Vec<ExceptionDef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
struct IsoDate(time::Date);

impl TryFrom<String> for IsoDate {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let format = time::macros::format_description!("[year]-[month]-[day]");
        if value.len() != 10 {
            return Err(format!("expected YYYY-MM-DD, found {value:?}"));
        }
        time::Date::parse(&value, format)
            .map(Self)
            .map_err(|err| format!("invalid calendar date {value:?}: {err}"))
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExceptionDef {
    date: IsoDate,
    status: Status,
    reason: String,
    source: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Open,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Purpose {
    BankingCentre,
    ExchangeTrading,
    Settlement,
    ReferenceRate,
    PublicHolidays,
    HolidayLabels,
    DateConvention,
}

/// Evidence behind a coverage period's dates (CORE-CONVENTIONS-004 item 8).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Basis {
    Published,
    RecurringRule,
    Secondary,
    Projected,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PeriodDef {
    from: Option<IsoDate>,
    through: Option<IsoDate>,
    basis: Basis,
}

/// One pinned primary source: where it is, which edition, when it was
/// retrieved and the SHA-256 of the retrieved bytes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceDef {
    name: String,
    url: String,
    edition: String,
    retrieved: String,
    sha256: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum RuleDef {
    Fixed {
        #[serde(default)]
        name: Option<String>,
        month: MonthName,
        day: u8,
        observed: ObservedName,
        #[serde(default)]
        from_year: Option<i32>,
        #[serde(default)]
        to_year: Option<i32>,
    },
    EasterOffset {
        #[serde(default)]
        name: Option<String>,
        days: i16,
        #[serde(default)]
        from_year: Option<i32>,
        #[serde(default)]
        to_year: Option<i32>,
    },
    NthWeekday {
        #[serde(default)]
        name: Option<String>,
        n: i8,
        weekday: WeekdayName,
        month: MonthName,
        #[serde(default)]
        from_year: Option<i32>,
        #[serde(default)]
        to_year: Option<i32>,
    },
    WeekdayShift {
        #[serde(default)]
        name: Option<String>,
        weekday: WeekdayName,
        month: MonthName,
        day: u8,
        dir: DirectionName,
        #[serde(default)]
        from_year: Option<i32>,
        #[serde(default)]
        to_year: Option<i32>,
    },
    Span {
        #[serde(default)]
        name: Option<String>,
        start: Box<RuleDef>,
        len: u8,
        offset: i16,
        #[serde(default)]
        from_year: Option<i32>,
        #[serde(default)]
        to_year: Option<i32>,
    },
    ChineseNewYear {},
    HongKongPublicHolidays {
        #[serde(default)]
        name: Option<String>,
    },
    JapanPublicHolidays {
        #[serde(default)]
        name: Option<String>,
    },
}

#[derive(Debug, Clone, Copy)]
enum ObservedName {
    None,
    NextMonday,
    FriIfSatMonIfSun,
    MonIfSun,
    MonIfSatTueIfSun,
}

#[derive(Debug, Clone, Copy)]
enum MonthName {
    January,
    February,
    March,
    April,
    May,
    June,
    July,
    August,
    September,
    October,
    November,
    December,
}

#[derive(Debug, Clone, Copy)]
enum WeekdayName {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

#[derive(Debug, Clone, Copy)]
enum DirectionName {
    After,
    Before,
}

impl<'de> Deserialize<'de> for MonthName {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?.to_lowercase();
        match s.as_str() {
            "january" => Ok(Self::January),
            "february" => Ok(Self::February),
            "march" => Ok(Self::March),
            "april" => Ok(Self::April),
            "may" => Ok(Self::May),
            "june" => Ok(Self::June),
            "july" => Ok(Self::July),
            "august" => Ok(Self::August),
            "september" => Ok(Self::September),
            "october" => Ok(Self::October),
            "november" => Ok(Self::November),
            "december" => Ok(Self::December),
            _ => Err(serde::de::Error::custom(format!("Unknown month: {s}"))),
        }
    }
}

impl<'de> Deserialize<'de> for WeekdayName {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?.to_lowercase();
        match s.as_str() {
            "monday" => Ok(Self::Monday),
            "tuesday" => Ok(Self::Tuesday),
            "wednesday" => Ok(Self::Wednesday),
            "thursday" => Ok(Self::Thursday),
            "friday" => Ok(Self::Friday),
            "saturday" => Ok(Self::Saturday),
            "sunday" => Ok(Self::Sunday),
            _ => Err(serde::de::Error::custom(format!("Unknown weekday: {s}"))),
        }
    }
}

impl<'de> Deserialize<'de> for DirectionName {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?.to_lowercase();
        match s.as_str() {
            "after" => Ok(Self::After),
            "before" => Ok(Self::Before),
            _ => Err(serde::de::Error::custom(format!("Unknown direction: {s}"))),
        }
    }
}

impl<'de> Deserialize<'de> for ObservedName {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?.to_lowercase();
        match s.as_str() {
            "none" => Ok(Self::None),
            "next_monday" => Ok(Self::NextMonday),
            "fri_if_sat_mon_if_sun" => Ok(Self::FriIfSatMonIfSun),
            "mon_if_sun" => Ok(Self::MonIfSun),
            "mon_if_sat_tue_if_sun" => Ok(Self::MonIfSatTueIfSun),
            _ => Err(serde::de::Error::custom(format!("Unknown observed: {s}"))),
        }
    }
}

impl MonthName {
    fn max_days(self) -> u8 {
        match self {
            Self::January
            | Self::March
            | Self::May
            | Self::July
            | Self::August
            | Self::October
            | Self::December => 31,
            Self::April | Self::June | Self::September | Self::November => 30,
            Self::February => 29,
        }
    }

    fn to_rust_code(self) -> &'static str {
        match self {
            Self::January => "Month::January",
            Self::February => "Month::February",
            Self::March => "Month::March",
            Self::April => "Month::April",
            Self::May => "Month::May",
            Self::June => "Month::June",
            Self::July => "Month::July",
            Self::August => "Month::August",
            Self::September => "Month::September",
            Self::October => "Month::October",
            Self::November => "Month::November",
            Self::December => "Month::December",
        }
    }
}

impl WeekdayName {
    fn to_rust_code(self) -> &'static str {
        match self {
            Self::Monday => "Weekday::Monday",
            Self::Tuesday => "Weekday::Tuesday",
            Self::Wednesday => "Weekday::Wednesday",
            Self::Thursday => "Weekday::Thursday",
            Self::Friday => "Weekday::Friday",
            Self::Saturday => "Weekday::Saturday",
            Self::Sunday => "Weekday::Sunday",
        }
    }
}

impl DirectionName {
    fn to_rust_code(self) -> &'static str {
        match self {
            Self::After => "Direction::After",
            Self::Before => "Direction::Before",
        }
    }
}

impl ObservedName {
    fn to_rust_code(self) -> &'static str {
        match self {
            Self::None => "Observed::None",
            Self::NextMonday => "Observed::NextMonday",
            Self::FriIfSatMonIfSun => "Observed::FriIfSatMonIfSun",
            Self::MonIfSun => "Observed::MonIfSun",
            Self::MonIfSatTueIfSun => "Observed::MonIfSatTueIfSun",
        }
    }
}

/// Wrap every bare `http(s)://` URL in free-text calendar notes in `<...>`
/// so rustdoc renders it as a hyperlink instead of warning on a bare URL.
///
/// # Arguments
///
/// * `line` - One line of a calendar's `notes` or `comment` text. Trailing
///   sentence punctuation (`.`, `,`, `;`, `:`, `)`) stays outside the link and
///   URLs already written as `<...>` are left unchanged.
fn autolink_urls(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 8);
    let mut rest = line;
    while let Some(start) = rest
        .find("http://")
        .into_iter()
        .chain(rest.find("https://"))
        .min()
    {
        let (before, tail) = rest.split_at(start);
        out.push_str(before);
        let end = tail.find(char::is_whitespace).unwrap_or(tail.len());
        let token = &tail[..end];
        let url = token.trim_end_matches(['.', ',', ';', ':', ')']);
        if before.ends_with('<') {
            out.push_str(token);
        } else {
            out.push('<');
            out.push_str(url);
            out.push('>');
            out.push_str(&token[url.len()..]);
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// Wrap an inner rule's generated code in a `Rule::Effective { .. }` gate when
/// either bound is present; otherwise return the inner code unchanged.
fn wrap_effective(inner: String, from_year: Option<i32>, to_year: Option<i32>) -> String {
    if from_year.is_none() && to_year.is_none() {
        return inner;
    }
    let render = |b: Option<i32>| match b {
        Some(y) => format!("Some({y})"),
        None => "None".to_string(),
    };
    format!(
        "Rule::Effective {{ from_year: {}, to_year: {}, inner: &({}) }}",
        render(from_year),
        render(to_year),
        inner,
    )
}

impl RuleDef {
    /// Human-readable rule name, emitted as a comment in the generated code.
    fn name(&self) -> Option<&str> {
        match self {
            RuleDef::Fixed { name, .. }
            | RuleDef::EasterOffset { name, .. }
            | RuleDef::NthWeekday { name, .. }
            | RuleDef::WeekdayShift { name, .. }
            | RuleDef::Span { name, .. }
            | RuleDef::HongKongPublicHolidays { name }
            | RuleDef::JapanPublicHolidays { name } => name.as_deref(),
            RuleDef::ChineseNewYear {} => None,
        }
    }

    fn to_rust_code(&self) -> String {
        match self {
            RuleDef::Fixed {
                month,
                day,
                observed,
                from_year,
                to_year,
                ..
            } => {
                let inner = format!(
                    "Rule::Fixed {{ month: {}, day: {}, observed: {} }}",
                    month.to_rust_code(),
                    day,
                    observed.to_rust_code()
                );
                wrap_effective(inner, *from_year, *to_year)
            }
            RuleDef::EasterOffset {
                days,
                from_year,
                to_year,
                ..
            } => wrap_effective(
                format!("Rule::EasterOffset({})", days),
                *from_year,
                *to_year,
            ),
            RuleDef::NthWeekday {
                n,
                weekday,
                month,
                from_year,
                to_year,
                ..
            } => {
                let inner = format!(
                    "Rule::NthWeekday {{ n: {}, weekday: {}, month: {} }}",
                    n,
                    weekday.to_rust_code(),
                    month.to_rust_code()
                );
                wrap_effective(inner, *from_year, *to_year)
            }
            RuleDef::WeekdayShift {
                weekday,
                month,
                day,
                dir,
                from_year,
                to_year,
                ..
            } => {
                let inner = format!(
                    "Rule::WeekdayShift {{ weekday: {}, month: {}, day: {}, dir: {} }}",
                    weekday.to_rust_code(),
                    month.to_rust_code(),
                    day,
                    dir.to_rust_code()
                );
                wrap_effective(inner, *from_year, *to_year)
            }
            RuleDef::Span {
                start,
                len,
                offset,
                from_year,
                to_year,
                ..
            } => {
                let inner = format!(
                    "Rule::Span {{ start: &({}), len: {}, offset: {} }}",
                    start.to_rust_code(),
                    len,
                    offset
                );
                wrap_effective(inner, *from_year, *to_year)
            }
            RuleDef::ChineseNewYear {} => "Rule::ChineseNewYear".to_string(),
            RuleDef::HongKongPublicHolidays { .. } => "Rule::HongKongPublicHolidays".to_string(),
            RuleDef::JapanPublicHolidays { .. } => "Rule::JapanPublicHolidays".to_string(),
        }
    }
}

fn validate_year_bounds(
    from_year: Option<i32>,
    to_year: Option<i32>,
    context: &str,
) -> io::Result<()> {
    if let (Some(from), Some(to)) = (from_year, to_year)
        && from > to
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{context}: inverted year bounds from_year={from} > to_year={to}"),
        ));
    }
    Ok(())
}

fn validate_rule(rule: &RuleDef, context: &str) -> io::Result<()> {
    match rule {
        RuleDef::Fixed {
            month,
            day,
            from_year,
            to_year,
            ..
        } => {
            let max_day = month.max_days();
            if !(1..=max_day).contains(day) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{context}: impossible fixed month/day {month:?}-{day}"),
                ));
            }
            validate_year_bounds(*from_year, *to_year, context)?;
        }
        RuleDef::EasterOffset {
            from_year, to_year, ..
        } => {
            validate_year_bounds(*from_year, *to_year, context)?;
        }
        RuleDef::NthWeekday {
            n,
            from_year,
            to_year,
            ..
        } => {
            if !((-5..=-1).contains(n) || (1..=5).contains(n)) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "{context}: invalid nth_weekday ordinal {n} (expected -5..=-1 or 1..=5)"
                    ),
                ));
            }
            validate_year_bounds(*from_year, *to_year, context)?;
        }
        RuleDef::WeekdayShift {
            month,
            day,
            from_year,
            to_year,
            ..
        } => {
            validate_year_bounds(*from_year, *to_year, context)?;
            let max_day = month.max_days();
            if !(1..=max_day).contains(day) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{context}: impossible weekday_shift month/day {month:?}-{day}"),
                ));
            }
        }
        RuleDef::Span {
            start,
            len,
            from_year,
            to_year,
            ..
        } => {
            if *len == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{context}: span rule len must be >= 1"),
                ));
            }
            validate_year_bounds(*from_year, *to_year, context)?;
            validate_rule(start, context)?;
        }
        RuleDef::ChineseNewYear {}
        | RuleDef::HongKongPublicHolidays { .. }
        | RuleDef::JapanPublicHolidays { .. } => {}
    }
    Ok(())
}

fn validate_calendar_def(cal: &CalendarDef, path: &Path) -> io::Result<()> {
    let context = format!("{} (calendar '{}')", path.display(), cal.id);
    if cal.name.trim().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{context}: calendar name cannot be empty"),
        ));
    }
    let invalid =
        |message: &str| io::Error::new(io::ErrorKind::InvalidData, format!("{context}: {message}"));
    let is_market = !CONVENTION_IDS.contains(&cal.id.as_str());
    if is_market == (cal.purpose == Purpose::DateConvention) {
        return Err(invalid(
            "purpose date_convention is reserved for the convention calendars",
        ));
    }
    if is_market && cal.supported_periods.is_none() {
        return Err(invalid("market calendars must declare supported_periods"));
    }
    if let Some(periods) = &cal.supported_periods {
        for period in periods {
            if is_market && period.from.is_none() {
                return Err(invalid("market coverage requires an exact starting date"));
            }
            if let (Some(from), Some(through)) = (period.from, period.through)
                && through < from
            {
                return Err(invalid("inverted calendar coverage interval"));
            }
        }
        for pair in periods.windows(2) {
            if !matches!((pair[0].through, pair[1].from), (Some(end), Some(start)) if start > end) {
                return Err(invalid("coverage intervals must be sorted and disjoint"));
            }
        }
    }
    for source in &cal.sources {
        let pinned = source.url.starts_with("https://")
            && !source.name.trim().is_empty()
            && !source.edition.trim().is_empty()
            && IsoDate::try_from(source.retrieved.clone()).is_ok()
            && source.sha256.len() == 64
            && source
                .sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !pinned {
            return Err(invalid(&format!(
                "source {} needs a name, edition, https url, ISO retrieval date and lowercase SHA-256",
                source.url
            )));
        }
    }
    let published: Vec<&PeriodDef> = cal
        .supported_periods
        .iter()
        .flatten()
        .filter(|period| matches!(period.basis, Basis::Published))
        .collect();
    if !published.is_empty() && cal.sources.is_empty() {
        return Err(invalid(
            "published coverage requires pinned primary sources",
        ));
    }
    for exception in &cal.exceptions {
        if exception.source.trim().is_empty() || exception.reason.trim().is_empty() {
            return Err(invalid(&format!(
                "exception {} needs a reason and source",
                exception.date.0
            )));
        }
        let in_published = published.iter().any(|p| {
            p.from.is_none_or(|from| exception.date >= from)
                && p.through.is_none_or(|through| exception.date <= through)
        });
        if in_published
            && !cal
                .sources
                .iter()
                .any(|source| exception.source.contains(&source.url))
        {
            return Err(invalid(&format!(
                "exception {} in published coverage must cite a pinned source url",
                exception.date.0
            )));
        }
        if cal.supported_periods.as_ref().is_some_and(|periods| {
            !periods.iter().any(|p| {
                p.from.is_none_or(|from| exception.date >= from)
                    && p.through.is_none_or(|through| exception.date <= through)
            })
        }) {
            return Err(invalid(&format!(
                "exception {} is outside supported coverage",
                exception.date.0
            )));
        }
    }
    if let Some(pair) = cal
        .exceptions
        .windows(2)
        .find(|pair| pair[0].date >= pair[1].date)
    {
        return Err(invalid(&format!(
            "exception dates must be strictly increasing; {} follows {}",
            pair[1].date.0, pair[0].date.0
        )));
    }
    for (idx, rule) in cal.rules.iter().enumerate() {
        validate_rule(rule, &format!("{context}.rules[{idx}]"))?;
    }
    Ok(())
}

pub(crate) fn generate(calendar_dir: &Path, out_path: &Path) -> io::Result<()> {
    // Collect all calendar definitions
    let mut calendars = BTreeMap::new();
    let mut calendar_sources: BTreeMap<String, PathBuf> = BTreeMap::new();

    for entry in fs::read_dir(calendar_dir)? {
        let path = entry?.path();
        if path.extension().and_then(|s| s.to_str()) == Some("json") {
            let json_str = fs::read_to_string(&path)?;
            let cal: CalendarDef = serde_json::from_str(&json_str).map_err(|e| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("Failed to parse {}: {}", path.display(), e),
                )
            })?;
            let valid_id = !cal.id.is_empty()
                && cal.id.len() <= 32
                && cal.id.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-')
                });
            if !valid_id {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "{}: calendar id '{}' must be 1..=32 lowercase ASCII letters, digits, '_' or '-'",
                        path.display(),
                        cal.id
                    ),
                ));
            }
            validate_calendar_def(&cal, &path)?;
            if let Some(previous_path) = calendar_sources.get(&cal.id) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "Duplicate calendar id '{}': {} and {}",
                        cal.id,
                        previous_path.display(),
                        path.display()
                    ),
                ));
            }
            calendar_sources.insert(cal.id.clone(), path);
            calendars.insert(cal.id.to_owned(), cal);
        }
    }

    let mut output = String::new();

    // Header
    output.push_str("// Auto-generated from JSON calendar definitions - DO NOT EDIT\n\n");
    output.push_str("use time::{Month, Weekday};\n");
    output.push_str("use crate::dates::calendar::rule::{Rule, Observed, Direction};\n");
    output.push_str("use crate::dates::calendar::types::Calendar;\n");
    output.push_str(
        "use crate::dates::calendar::business_days::{CalendarPeriod, CalendarPurpose, CalendarSource, CoverageBasis};\n",
    );

    // Generate constants for each calendar
    let mut calendar_names = Vec::new();
    for (id, cal) in &calendars {
        let const_name = id.to_uppercase().replace('-', "_");
        calendar_names.push((id.clone(), const_name.clone()));

        // Generate rules array
        output.push_str(&format!("static {}_RULES: &[Rule] = &[\n", const_name));
        for rule in &cal.rules {
            if let Some(name) = rule.name() {
                output.push_str(&format!("    // {}\n", name.replace('\n', " ")));
            }
            output.push_str("    ");
            output.push_str(&rule.to_rust_code());
            output.push_str(",\n");
        }
        output.push_str("];\n\n");

        // Generate calendar constant
        output.push_str(&format!("/// {}\n", cal.name));
        for note in [cal.notes.as_deref(), cal.comment.as_deref()]
            .into_iter()
            .flatten()
        {
            output.push_str("///\n");
            for line in note.lines() {
                output.push_str(&format!("/// {}\n", autolink_urls(line)));
            }
        }
        for source in &cal.sources {
            output.push_str(&format!(
                "///\n/// Source: {} ({}), <{}>, retrieved {}, sha256 `{}`.\n",
                source.name, source.edition, source.url, source.retrieved, source.sha256
            ));
        }
        // Market calendars are reached by id (`calendar_by_id_strict`); only the
        // weekends-only fallback is a public static (`dates::WEEKENDS_ONLY`).
        let visibility = if id == "weekends_only" {
            "pub"
        } else {
            "pub(crate)"
        };
        let date_token = |date: Option<IsoDate>| match date {
            Some(date) => format!("Some(time::macros::date!({}))", date.0),
            None => "None".to_string(),
        };
        let period_token = |from, through, basis: Basis| {
            format!(
                "CalendarPeriod::new({}, {}, Some(CoverageBasis::{basis:?}))",
                date_token(from),
                date_token(through)
            )
        };
        // Convention calendars cover the whole date domain by their own rule.
        let periods = match &cal.supported_periods {
            Some(periods) => periods
                .iter()
                .map(|p| period_token(p.from, p.through, p.basis))
                .collect::<Vec<_>>()
                .join(", "),
            None => period_token(None, None, Basis::RecurringRule),
        };
        let sources = if cal.sources.is_empty() {
            String::new()
        } else {
            let entries = cal
                .sources
                .iter()
                .map(|source| {
                    format!(
                        "CalendarSource {{ name: {:?}, url: {:?}, edition: {:?}, retrieved: {:?}, sha256: {:?} }}",
                        source.name, source.url, source.edition, source.retrieved, source.sha256
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!(".with_sources(&[{entries}])")
        };
        let exceptions = cal
            .exceptions
            .iter()
            .map(|exception| {
                format!(
                    "(time::macros::date!({}), {})",
                    exception.date.0,
                    matches!(exception.status, Status::Open)
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let month_ends = if cal.open_month_ends {
            ".with_open_month_ends()"
        } else {
            ""
        };
        output.push_str(&format!(
            "{visibility} static {const_name}: Calendar = Calendar::new(\n    {id:?},\n    {name:?},\n    CalendarPurpose::{purpose:?},\n    {ignore_weekends},\n    {const_name}_RULES,\n    &[{periods}],\n    &[{exceptions}],\n){month_ends}{sources};\n\n",
            name = cal.name, purpose = cal.purpose, ignore_weekends = cal.ignore_weekends,
        ));
    }

    // Test-only list of every built-in calendar, so rule tests reach the rules.
    output.push_str("#[cfg(test)]\npub(crate) static ALL_CALENDARS: &[&Calendar] = &[\n");
    for (_, const_name) in &calendar_names {
        output.push_str(&format!("    &{},\n", const_name));
    }
    output.push_str("];\n\n");

    output.push_str("pub(in crate::dates) mod registry {\n");
    output.push_str("    use super::*;\n\n");

    // Generate ALL_IDS array
    output.push_str(
        "    /// All available calendar identifiers.\n    pub static ALL_IDS: &[&str] = &[\n",
    );
    for (id, _) in &calendar_names {
        output.push_str(&format!("        \"{}\",\n", id));
    }
    output.push_str("    ];\n\n");

    // Generate calendar_by_id function. The inner `lookup` matches against the
    // canonical lowercase ids; the outer function tries the input verbatim first
    // (the common case — callers pass canonical ids) to avoid allocating, then
    // falls back to an ASCII-lowercased copy in a stack buffer for mixed-case
    // input. All built-in ids are short ASCII, so the 32-byte buffer never
    // truncates a known id.
    output.push_str("    /// Resolve a calendar by its identifier (ASCII case-insensitive).\n    ///\n    /// # Arguments\n    ///\n    /// * `id` - Built-in calendar identifier. Matching is ASCII case-insensitive;\n    ///   unknown or non-ASCII identifiers return `None`.\n    pub fn calendar_by_id(id: &str) -> Option<&'static Calendar> {\n");
    output.push_str("        fn lookup(id: &str) -> Option<&'static Calendar> {\n");
    output.push_str("            match id {\n");
    for (id, const_name) in &calendar_names {
        output.push_str(&format!(
            "                \"{}\" => Some(&{}),\n",
            id, const_name
        ));
    }
    output.push_str("                _ => None,\n");
    output.push_str("            }\n");
    output.push_str("        }\n");
    output.push_str("        if let Some(c) = lookup(id) {\n");
    output.push_str("            return Some(c);\n");
    output.push_str("        }\n");
    output.push_str("        let bytes = id.as_bytes();\n");
    output.push_str("        if id.is_ascii() && bytes.len() <= 32 {\n");
    output.push_str("            let mut buf = [0u8; 32];\n");
    output.push_str("            for (b, s) in buf.iter_mut().zip(bytes) {\n");
    output.push_str("                *b = s.to_ascii_lowercase();\n");
    output.push_str("            }\n");
    output.push_str("            if let Ok(lower) = core::str::from_utf8(&buf[..bytes.len()]) {\n");
    output.push_str("                return lookup(lower);\n");
    output.push_str("            }\n");
    output.push_str("        }\n");
    output.push_str("        None\n");
    output.push_str("    }\n");
    output.push_str("}\n\n");

    fs::write(out_path, output)?;
    Ok(())
}
