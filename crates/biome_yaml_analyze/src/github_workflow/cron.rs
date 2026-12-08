//! POSIX 5-field cron syntax and GitHub Actions minimum-interval validation.

use biome_rowan::TextRange;

use super::WorkflowIssue;

/// Shortest schedule interval GitHub Actions supports (5 minutes).
const MIN_INTERVAL_MINUTES: u32 = 5;

const MONTH_NAMES: &[&str] = &[
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];

const DOW_NAMES: &[&str] = &["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

/// Validates a 5-field GitHub Actions cron expression and reports syntax errors or intervals
/// shorter than 5 minutes.
pub fn validate_cron_expression(expr: &str, range: TextRange, issues: &mut Vec<WorkflowIssue>) {
    let fields: Vec<&str> = expr.split_ascii_whitespace().collect();
    if fields.len() != 5 {
        issues.push(WorkflowIssue::new(
            range,
            format!(
                "Invalid cron expression `{expr}`: expected 5 space-separated fields, found {}.",
                fields.len()
            ),
            "Use standard 5-field POSIX cron syntax: `minute hour day-of-month month day-of-week`.",
        ));
        return;
    }

    let specs: &[(&str, u32, u32, &[&str])] = &[
        ("minute", 0, 59, &[]),
        ("hour", 0, 23, &[]),
        ("day of month", 1, 31, &[]),
        ("month", 1, 12, MONTH_NAMES),
        ("day of week", 0, 6, DOW_NAMES),
    ];

    for (field, (label, min, max, names)) in fields.iter().zip(specs) {
        if !is_valid_cron_field(field, *min, *max, names) {
            issues.push(WorkflowIssue::new(
                range,
                format!("Invalid {label} field `{field}` in cron expression `{expr}`."),
                format!(
                    "Use values in {min}..={max}, `*`, ranges (`a-b`), steps (`*/n`), or comma-separated lists."
                ),
            ));
            return;
        }
    }

    if let Some(gap) = min_minute_interval(fields[0])
        && gap < MIN_INTERVAL_MINUTES
    {
        issues.push(WorkflowIssue::new(
            range,
            format!(
                "Cron schedule `{expr}` triggers every {gap} minute(s), which is faster than GitHub's 5-minute minimum."
            ),
            "Increase the schedule interval to at least 5 minutes (for example `*/5 * * * *`).",
        ));
    }
}

fn is_valid_cron_field(field: &str, min: u32, max: u32, names: &[&str]) -> bool {
    !field.is_empty()
        && field.split(',').all(|part| {
            let (base, step) = match part.split_once('/') {
                Some((base, step)) => (base, Some(step)),
                None => (part, None),
            };
            if let Some(step) = step
                && !step
                    .parse::<u32>()
                    .is_ok_and(|step| step > 0 && step <= max)
            {
                return false;
            }
            if base == "*" {
                return true;
            }
            match base.split_once('-') {
                Some((start, end)) => {
                    match (
                        parse_cron_atom(start, min, max, names),
                        parse_cron_atom(end, min, max, names),
                    ) {
                        (Some(start), Some(end)) => start <= end,
                        _ => false,
                    }
                }
                None => parse_cron_atom(base, min, max, names).is_some(),
            }
        })
}

fn parse_cron_atom(atom: &str, min: u32, max: u32, names: &[&str]) -> Option<u32> {
    if let Ok(value) = atom.parse::<u32>() {
        return (min..=max).contains(&value).then_some(value);
    }
    names
        .iter()
        .position(|name| name.eq_ignore_ascii_case(atom))
        .and_then(|index| u32::try_from(index).ok())
        .map(|index| min + index)
}

/// Computes the smallest gap in minutes between scheduled runs within an hour (including wrap
/// across the hour boundary) by expanding the minute field into a 60-bit mask.
fn min_minute_interval(minute_field: &str) -> Option<u32> {
    let mut mask: u64 = 0;
    for part in minute_field.split(',') {
        let (base, step) = match part.split_once('/') {
            Some((base, step)) => (base, step.parse::<u32>().ok()?),
            None => (part, 1),
        };
        if step == 0 {
            return None;
        }
        let (start, end) = if base == "*" {
            (0, 59)
        } else if let Some((s, e)) = base.split_once('-') {
            (s.parse::<u32>().ok()?, e.parse::<u32>().ok()?)
        } else {
            let v = base.parse::<u32>().ok()?;
            // A stepped single value like `5/10` runs from `5` through `59` by `10`.
            (v, if part.contains('/') { 59 } else { v })
        };
        let mut minute = start;
        while minute <= end && minute < 60 {
            mask |= 1u64 << minute;
            minute += step;
        }
    }

    if mask.count_ones() < 2 {
        return Some(60);
    }

    let first = mask.trailing_zeros();
    let mut prev = first;
    let mut min_gap = 60u32;
    let mut remaining = mask & !(1u64 << first);
    while remaining != 0 {
        let next = remaining.trailing_zeros();
        min_gap = min_gap.min(next - prev);
        prev = next;
        remaining &= remaining - 1;
    }
    // Check wrap-around gap from the last minute of the hour to the first minute of the next hour.
    min_gap = min_gap.min(first + 60 - prev);
    Some(min_gap)
}
