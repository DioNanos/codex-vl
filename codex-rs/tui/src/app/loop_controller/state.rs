//! codex-vl loop_controller: free helpers (timing + error wrapping).
//!
//! `loop_state_runtime` remains a `pub(super) async fn` on `impl App`
//! in `mod.rs` because several App methods share that call pattern. It
//! clones the process-owned state handle instead of reopening and
//! migrating SQLite from a consumer path. Only the byte-pure timing and
//! error helpers remain here.

use std::sync::LazyLock;

use jiff::Timestamp;
use jiff::tz::AmbiguousOffset;
use jiff::tz::TimeZone;
use jiff::tz::TimeZoneDatabase;

pub(super) fn loop_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub(super) fn loop_state_error(err: anyhow::Error) -> color_eyre::Report {
    color_eyre::eyre::eyre!("{err}")
}

/// Schedule descriptor inputs for [`next_run_at_ms`]. All values come
/// from persisted storage (0930 job + 0933 descriptor); nothing here touches
/// I/O or the clock — `now_ms` is always passed in by the caller.
pub(super) struct SchedulePlan<'a> {
    pub schedule_kind: &'a str,
    pub interval_seconds: i64,
    pub schedule_at: Option<&'a str>,
    pub tz: Option<&'a str>,
    pub one_shot_at_ms: Option<i64>,
}

/// Grace window for an expired, never-claimed one-shot: a rapid restart within 5 minutes still fires the
/// tick; past the grace the occurrence is terminal `expired` (disarm, no
/// late execution, tick summary).
pub(super) const ONE_SHOT_GRACE_MS: i64 = 5 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RetryTickRuntimeState {
    pub next_run_ms: Option<i64>,
    pub pending_tick: bool,
}

/// One transition for every failed or busy tick. One-shots are consumed;
/// recurring schedules retain the claimed occurrence as the pending key.
pub(super) fn retry_tick_runtime_state(
    schedule_kind: &str,
    occurrence_ms: Option<i64>,
) -> RetryTickRuntimeState {
    if schedule_kind == "one_shot" {
        RetryTickRuntimeState {
            next_run_ms: None,
            pending_tick: false,
        }
    } else if occurrence_ms.is_some() {
        RetryTickRuntimeState {
            next_run_ms: occurrence_ms,
            pending_tick: true,
        }
    } else {
        RetryTickRuntimeState {
            next_run_ms: None,
            pending_tick: false,
        }
    }
}

pub(super) fn next_run_after_tick_ms(plan: &SchedulePlan<'_>, now_ms: i64) -> Option<i64> {
    if plan.schedule_kind == "one_shot" {
        None
    } else {
        next_run_at_ms(plan, now_ms)
    }
}

pub(super) fn one_shot_expired(plan: &SchedulePlan<'_>, now_ms: i64) -> bool {
    plan.schedule_kind == "one_shot"
        && plan
            .one_shot_at_ms
            .is_some_and(|at| now_ms > at.saturating_add(ONE_SHOT_GRACE_MS))
}

/// Pure scheduler (the single place computing the next run instant).
/// `interval` keeps today's behaviour (`now + interval`); `at` resolves the
/// next wall-clock HH:MM in the persisted IANA tz (DST-aware: fold picks the
/// first valid instant, gap skips to the next day — both pinned by tests);
/// `one_shot` fires at its epoch-ms instant, stays claimable within the
/// grace window after its instant, and expires (None) past the grace.
/// Returns epoch-ms UTC, or None when the schedule disarms (expired
/// one-shot, invalid schedule input).
pub(super) fn next_run_at_ms(plan: &SchedulePlan<'_>, now_ms: i64) -> Option<i64> {
    match plan.schedule_kind {
        "interval" => Some(now_ms.saturating_add(plan.interval_seconds.saturating_mul(1000))),
        "at" => next_daily_at_ms(plan.schedule_at?, plan.tz?, now_ms),
        "one_shot" => (!one_shot_expired(plan, now_ms))
            .then_some(plan.one_shot_at_ms)
            .flatten(),
        _ => None,
    }
}

/// Next strictly-future wall-clock HH:MM occurrence in `tz_name` (IANA).
fn next_daily_at_ms(hhmm: &str, tz_name: &str, now_ms: i64) -> Option<i64> {
    let (hour, minute) = parse_hhmm(hhmm)?;
    let tz = parse_loop_timezone(tz_name)?;
    let now = Timestamp::from_millisecond(now_ms).ok()?;
    let mut day = now.to_zoned(tz.clone()).date();
    // At most one DST gap per calendar day can swallow the requested time,
    // so a bounded 0..=2-day search always finds the next occurrence.
    for _ in 0..=2 {
        let wall = day.at(hour, minute, 0, 0);
        match tz.to_ambiguous_timestamp(wall).offset() {
            AmbiguousOffset::Unambiguous { offset } => {
                // An out-of-range conversion skips this day; it never panics.
                if let Ok(instant) = offset.to_timestamp(wall)
                    && instant.as_millisecond() > now_ms
                {
                    return Some(instant.as_millisecond());
                }
            }
            // DST fold: try both instants in chronological order. If `now`
            // is exactly the first occurrence, the second occurrence is the
            // next valid instant on the same wall-clock day.
            AmbiguousOffset::Fold { before, after } => {
                for offset in [before, after] {
                    if let Ok(instant) = offset.to_timestamp(wall)
                        && instant.as_millisecond() > now_ms
                    {
                        return Some(instant.as_millisecond());
                    }
                }
            }
            // DST gap: the wall-clock time does not exist on this day; the
            // next occurrence is the same HH:MM on the following day.
            AmbiguousOffset::Gap { .. } => {}
        }
        // Extreme civil dates overflow instead of panicking: the schedule
        // simply disarms.
        day = day.tomorrow().ok()?;
    }
    None
}

/// The embedded time zone database, resolved once per process. Resolving
/// against the platform zoneinfo (the global `TimeZone::get` database)
/// would read the host's disk and change behavior per node; the bundled
/// database is the same everywhere, including Android/Termux builds.
static BUNDLED_TZ_DB: LazyLock<TimeZoneDatabase> = LazyLock::new(TimeZoneDatabase::bundled);

/// chrono-tz accepted only its closed, case-sensitive list of IANA names.
/// The replacement lookup is case-insensitive and understands POSIX TZ
/// strings and absolute paths, so keep the old surface: resolve against the
/// embedded database only and reject everything that is not the canonical
/// IANA spelling.
fn parse_loop_timezone(name: &str) -> Option<TimeZone> {
    if name.is_empty() || name.starts_with('/') {
        return None;
    }
    if !name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+' | b'/'))
    {
        return None;
    }
    let tz = BUNDLED_TZ_DB.get(name).ok()?;
    (tz.iana_name() == Some(name)).then_some(tz)
}

fn parse_hhmm(hhmm: &str) -> Option<(i8, i8)> {
    let (hour, minute) = hhmm.trim().split_once(':')?;
    // Parse as i32 and range-check so the accepted surface matches the old u32
    // parse: leading '+' is allowed, negatives and out-of-range values are not.
    let hour: i32 = hour.trim().parse().ok()?;
    let minute: i32 = minute.trim().parse().ok()?;
    ((0..24).contains(&hour) && (0..60).contains(&minute)).then_some((hour as i8, minute as i8))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan<'a>(
        schedule_kind: &'a str,
        interval_seconds: i64,
        schedule_at: Option<&'a str>,
        tz: Option<&'a str>,
        one_shot_at_ms: Option<i64>,
    ) -> SchedulePlan<'a> {
        SchedulePlan {
            schedule_kind,
            interval_seconds,
            schedule_at,
            tz,
            one_shot_at_ms,
        }
    }

    #[test]
    fn interval_keeps_today_now_plus_interval() {
        let plan = plan("interval", 90, None, None, None);
        assert_eq!(next_run_at_ms(&plan, 1_000), Some(91_000));
    }

    #[test]
    fn at_rule_change_without_clock_change_is_not_a_fold() {
        // On 2023-10-29 01:00Z Nuuk moves to "-02/-01" without moving the clock,
        // so 23:30 local on 2023-10-28 exists once, at 01:30Z, and is not a fold.
        let plan = plan("at", 60, Some("23:30"), Some("America/Nuuk"), None);
        assert_eq!(
            next_run_at_ms(&plan, 1_698_537_600_000),
            Some(1_698_543_000_000)
        );
    }

    #[test]
    fn at_before_fold_picks_the_first_instant() {
        // 2026-10-24 22:00Z is 00:00 local on 2026-10-25, before the 02:30 fold;
        // the first valid instant is 00:30Z, the pre-fold occurrence.
        let plan = plan("at", 60, Some("02:30"), Some("Europe/Rome"), None);
        assert_eq!(
            next_run_at_ms(&plan, 1_792_879_200_000),
            Some(1_792_888_200_000)
        );
    }

    #[test]
    fn at_gap_tomorrow_reaches_the_third_day() {
        // 2026-03-28 12:00Z: today's 02:30 is already past and tomorrow's falls in
        // the DST gap, so the next occurrence is the following day, 00:30Z.
        let plan = plan("at", 60, Some("02:30"), Some("Europe/Rome"), None);
        assert_eq!(
            next_run_at_ms(&plan, 1_774_699_200_000),
            Some(1_774_830_600_000)
        );
    }

    #[test]
    fn parse_hhmm_keeps_the_u32_sign_and_range_surface() {
        assert_eq!(parse_hhmm("-1:30"), None);
        assert_eq!(parse_hhmm("09:-5"), None);
        assert_eq!(parse_hhmm("+9:00"), Some((9, 0)));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("09:60"), None);
    }

    #[test]
    fn at_resolves_next_wall_clock_in_tz() {
        // 2026-09-03 08:00Z = 10:00 CEST in Rome; the 09:00 occurrence is in
        // the past, so the next one is tomorrow 09:00 CEST = 07:00Z.
        let plan = plan("at", 60, Some("09:00"), Some("Europe/Rome"), None);
        assert_eq!(
            next_run_at_ms(&plan, 1_788_422_400_000),
            Some(1_788_505_200_000)
        );
    }

    #[test]
    fn at_fold_picks_the_first_valid_instant() {
        // 2026-10-25 00:30Z is 02:30 CEST, right before the fall-back
        // transition: 02:30 is in the fold (00:30Z CEST and 01:30Z CET). The
        // first fold instant equals `now` (not strictly future), so the next
        // occurrence is the second fold instant, 02:30 CET = 01:30Z.
        let plan = plan("at", 60, Some("02:30"), Some("Europe/Rome"), None);
        assert_eq!(
            next_run_at_ms(&plan, 1_792_888_200_000),
            Some(1_792_891_800_000)
        );
    }

    #[test]
    fn at_gap_skips_to_the_next_day() {
        // 2026-03-29 01:30Z is 02:30 CET, inside the spring-forward gap
        // (02:00-02:59 does not exist that day). The next 02:30 is on
        // 2026-03-30 CET = 00:30Z.
        let plan = plan("at", 60, Some("02:30"), Some("Europe/Rome"), None);
        assert_eq!(
            next_run_at_ms(&plan, 1_774_747_800_000),
            Some(1_774_830_600_000)
        );
    }

    #[test]
    fn at_invalid_tz_or_time_disarms() {
        assert_eq!(
            next_run_at_ms(
                &plan("at", 60, Some("09:00"), Some("Not/AZone"), None),
                1_000
            ),
            None
        );
        assert_eq!(
            next_run_at_ms(
                &plan("at", 60, Some("25:00"), Some("Europe/Rome"), None),
                1_000
            ),
            None
        );
    }

    #[test]
    fn at_resolves_in_new_york() {
        // 2026-09-03 22:00Z = 18:00 EDT; the next 09:00 New York occurrence
        // is 2026-09-04 09:00 EDT = 13:00Z.
        let plan = plan("at", 60, Some("09:00"), Some("America/New_York"), None);
        assert_eq!(
            next_run_at_ms(&plan, 1_788_472_800_000),
            Some(1_788_526_800_000)
        );
    }

    #[test]
    fn at_half_hour_fold_in_lord_howe_picks_the_second_instant() {
        // Lord Howe shifts DST by 30 minutes. 2026-04-05 01:45 local is in
        // the fold: the first instant is 14:45Z (+11), the second is 15:15Z
        // (+10:30). `now` is exactly the first instant, so the next
        // occurrence is the second one on the same wall-clock day.
        let plan = plan("at", 60, Some("01:45"), Some("Australia/Lord_Howe"), None);
        assert_eq!(
            next_run_at_ms(&plan, 1_775_313_900_000),
            Some(1_775_315_700_000)
        );
    }

    #[test]
    fn at_half_hour_gap_in_lord_howe_skips_to_the_next_day() {
        // 2026-10-04 02:15 local does not exist (02:00 AEST jumps straight
        // to 02:30 AEDT). With now = 2026-10-03 15:00Z, the next 02:15 is
        // on 2026-10-05 AEDT (+11) = 2026-10-04 15:15Z.
        let plan = plan("at", 60, Some("02:15"), Some("Australia/Lord_Howe"), None);
        assert_eq!(
            next_run_at_ms(&plan, 1_791_039_600_000),
            Some(1_791_126_900_000)
        );
    }

    #[test]
    fn at_accepts_utc_and_legacy_aliases() {
        // The previous tz database accepted the closed IANA list including
        // its legacy links; the embedded database keeps them available.
        let utc = plan("at", 60, Some("09:00"), Some("UTC"), None);
        assert_eq!(
            next_run_at_ms(&utc, 1_788_422_400_000),
            Some(1_788_426_000_000)
        );
        let etc_utc = plan("at", 60, Some("09:00"), Some("Etc/UTC"), None);
        assert_eq!(
            next_run_at_ms(&etc_utc, 1_788_422_400_000),
            Some(1_788_426_000_000)
        );
        // US/Eastern links to America/New_York: 09:00 EDT = 13:00Z.
        let eastern = plan("at", 60, Some("09:00"), Some("US/Eastern"), None);
        assert_eq!(
            next_run_at_ms(&eastern, 1_788_472_800_000),
            Some(1_788_526_800_000)
        );
    }

    #[test]
    fn at_rejects_non_canonical_zone_spellings() {
        // The previous tz database accepted only exact IANA spellings. The
        // replacement lookup is case-insensitive and understands POSIX TZ
        // strings and absolute paths, and the platform zoneinfo also carries
        // the right/ and posix/ variants, so the loop keeps refusing
        // everything that is not the canonical embedded spelling.
        for tz in [
            "europe/rome",
            "<+03>-3",
            "/usr/share/zoneinfo/Europe/Rome",
            "right/Europe/Rome",
            "posix/Europe/Rome",
            "localtime",
            "Etc/Unknown",
        ] {
            assert_eq!(
                next_run_at_ms(&plan("at", 60, Some("09:00"), Some(tz), None), 1_000),
                None,
                "tz {tz} must not arm the loop"
            );
        }
    }

    #[test]
    fn at_now_outside_the_timestamp_range_disarms() {
        // Past the maximum representable timestamp: there is nothing to
        // schedule, so the plan disarms.
        assert_eq!(
            next_run_at_ms(
                &plan("at", 60, Some("23:30"), Some("UTC"), None),
                253_402_300_799_000
            ),
            None
        );
    }

    #[test]
    fn at_last_representable_day_disarms_instead_of_panicking() {
        // 9999-12-30 21:00Z: today's 20:00 is already past, tomorrow's
        // 20:00 no longer fits the timestamp range, and the day after
        // overflows the civil date range: the bounded search must disarm
        // with None instead of panicking.
        assert_eq!(
            next_run_at_ms(
                &plan("at", 60, Some("20:00"), Some("UTC"), None),
                253_402_203_600_000
            ),
            None
        );
    }

    #[test]
    fn one_shot_fires_once_then_expires() {
        let plan = plan("one_shot", 60, None, None, Some(5_000));
        assert_eq!(next_run_at_ms(&plan, 1_000), Some(5_000));
        // Inside the grace window the occurrence stays claimable (rapid
        // restart: the timer fires with delay 0 and the tick executes).
        assert_eq!(next_run_at_ms(&plan, 5_000), Some(5_000));
        assert_eq!(
            next_run_at_ms(&plan, 5_000 + ONE_SHOT_GRACE_MS),
            Some(5_000)
        );
        // Past the grace: terminal expired, never rescheduled.
        assert_eq!(next_run_at_ms(&plan, 5_000 + ONE_SHOT_GRACE_MS + 1), None);
    }

    #[test]
    fn retry_transition_is_shared_across_runner_paths() {
        let occurrence_ms = Some(5_000);
        for runner in ["main", "child_agent", "vivling"] {
            assert_eq!(
                retry_tick_runtime_state("interval", occurrence_ms),
                RetryTickRuntimeState {
                    next_run_ms: occurrence_ms,
                    pending_tick: true,
                },
                "recurring failure/busy transition diverged for {runner}"
            );
            assert_eq!(
                retry_tick_runtime_state("one_shot", occurrence_ms),
                RetryTickRuntimeState {
                    next_run_ms: None,
                    pending_tick: false,
                },
                "one-shot failure/busy transition diverged for {runner}"
            );
        }
        assert_eq!(
            retry_tick_runtime_state("interval", None),
            RetryTickRuntimeState {
                next_run_ms: None,
                pending_tick: false,
            }
        );
    }

    #[test]
    fn successful_one_shot_is_terminal_and_at_uses_wall_clock_scheduler() {
        let one_shot = plan("one_shot", 60, None, None, Some(5_000));
        assert_eq!(next_run_after_tick_ms(&one_shot, 5_000), None);

        let at = plan("at", 60, Some("09:00"), Some("Europe/Rome"), None);
        assert_eq!(
            next_run_after_tick_ms(&at, 1_788_422_400_000),
            Some(1_788_505_200_000)
        );
    }

    #[test]
    fn expired_one_shot_is_terminal_before_claim_or_schedule() {
        let plan = plan("one_shot", 60, None, None, Some(5_000));
        assert!(!one_shot_expired(&plan, 5_000 + ONE_SHOT_GRACE_MS));
        assert!(one_shot_expired(&plan, 5_000 + ONE_SHOT_GRACE_MS + 1));
        assert_eq!(next_run_at_ms(&plan, 5_000 + ONE_SHOT_GRACE_MS + 1), None);
    }
}
