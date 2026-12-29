//! Per-day playtime history.
//!
//! `instance.json` only stores the grand total (`play_time_ms`). Every finished
//! session is also appended to `<instance>/play-history.json` so the stats page
//! can show which day the time was spent on. Old installations have no history
//! file yet: their sessions are reconstructed once from the timestamps around
//! their `logs/launch-*.log` files, which add up to `play_time_ms`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use chrono::{Local, NaiveDateTime, TimeZone};

use crate::model::{PlayDayStat, PlaySession};
use crate::util::{read_json, write_json};

pub const PLAY_HISTORY_FILE: &str = "play-history.json";

/// Local calendar date (`YYYY-MM-DD`) of a millisecond timestamp.
pub fn date_key(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|time| time.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

fn sort_sessions(mut sessions: Vec<PlaySession>) -> Vec<PlaySession> {
    sessions.sort_by_key(|session| (session.started_at, session.ended_at));
    sessions
}

/// Aggregates sessions into ascending per-day totals. A session that crosses
/// midnight counts toward the day it started.
pub fn aggregate_days(sessions: &[PlaySession]) -> Vec<PlayDayStat> {
    let mut days: BTreeMap<String, (u64, usize)> = BTreeMap::new();
    for session in sessions {
        let key = date_key(session.started_at);
        if key.is_empty() {
            continue;
        }
        let entry = days.entry(key).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(session.duration_ms);
        entry.1 += 1;
    }
    days.into_iter()
        .map(|(date, (duration_ms, session_count))| PlayDayStat {
            date,
            duration_ms,
            session_count,
        })
        .collect()
}

/// Reads the session history of one instance. When no history file exists yet
/// (installed before 0.2.9), it is rebuilt from the launch logs and saved so
/// later sessions append to the same list.
pub fn load_sessions(instance_dir: &Path) -> Vec<PlaySession> {
    let path = instance_dir.join(PLAY_HISTORY_FILE);
    if path.is_file() {
        if let Ok(list) = read_json::<Vec<PlaySession>>(&path) {
            return sort_sessions(list);
        }
    }
    let sessions = sessions_from_logs(instance_dir);
    if !sessions.is_empty() {
        let _ = write_json(&path, &sessions);
    }
    sessions
}

/// Appends one finished session to the instance history. Identical starts are
/// ignored so a repeated finalize can never count a session twice.
pub fn record_session(instance_dir: &Path, started_at: i64, ended_at: i64) {
    let ended_at = ended_at.max(started_at);
    let duration_ms = (ended_at - started_at) as u64;
    let mut sessions = load_sessions(instance_dir);
    if sessions.iter().any(|session| session.started_at == started_at) {
        return;
    }
    sessions.push(PlaySession {
        started_at,
        ended_at,
        duration_ms,
    });
    let _ = write_json(&instance_dir.join(PLAY_HISTORY_FILE), &sessions);
}

fn parse_log_timestamp(line: &str) -> Option<i64> {
    let mut parts = line.split_whitespace();
    let date = parts.next()?;
    let time = parts.next()?;
    let stamp = format!("{date} {time}");
    let naive = NaiveDateTime::parse_from_str(&stamp, "%Y-%m-%d %H:%M:%S%.f").ok()?;
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|value| value.timestamp_millis())
}

fn file_modified_ms(path: &Path) -> Option<i64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    let since_epoch = modified.duration_since(UNIX_EPOCH).ok()?;
    Some(since_epoch.as_millis() as i64)
}

/// End of a launch log: timestamp of its last line, else file modification time.
fn log_end_ms(path: &Path) -> Option<i64> {
    let text = fs::read_to_string(path).ok()?;
    if let Some(line) = text.lines().rev().find(|line| !line.trim().is_empty()) {
        if let Some(ms) = parse_log_timestamp(line) {
            return Some(ms);
        }
    }
    file_modified_ms(path)
}

/// Reconstructs sessions from `logs/launch-YYYYMMDD-HHMMSS.log` files. The file
/// name carries the launch time and the last log line the exit time.
fn sessions_from_logs(instance_dir: &Path) -> Vec<PlaySession> {
    let Ok(entries) = fs::read_dir(instance_dir.join("logs")) else {
        return Vec::new();
    };
    let mut sessions = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(stamp) = name
            .strip_prefix("launch-")
            .and_then(|rest| rest.strip_suffix(".log"))
        else {
            continue;
        };
        let Ok(start) = NaiveDateTime::parse_from_str(stamp, "%Y%m%d-%H%M%S") else {
            continue;
        };
        let Some(start) = Local.from_local_datetime(&start).earliest() else {
            continue;
        };
        let started_at = start.timestamp_millis();
        let path = entry.path();
        let ended_at = log_end_ms(&path)
            .or_else(|| file_modified_ms(&path))
            .unwrap_or(started_at)
            .max(started_at);
        let duration_ms = (ended_at - started_at) as u64;
        if duration_ms == 0 {
            continue;
        }
        sessions.push(PlaySession {
            started_at,
            ended_at,
            duration_ms,
        });
    }
    sort_sessions(sessions)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local_ms(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> i64 {
        Local
            .with_ymd_and_hms(year, month, day, hour, minute, second)
            .single()
            .unwrap()
            .timestamp_millis()
    }

    #[test]
    fn aggregates_sessions_by_local_day() {
        let sessions = vec![
            PlaySession {
                started_at: local_ms(2026, 12, 29, 20, 0, 0),
                ended_at: local_ms(2026, 12, 29, 21, 0, 0),
                duration_ms: 3_600_000,
            },
            PlaySession {
                started_at: local_ms(2026, 12, 29, 22, 0, 0),
                ended_at: local_ms(2026, 12, 29, 22, 30, 0),
                duration_ms: 1_800_000,
            },
            PlaySession {
                started_at: local_ms(2026, 12, 28, 16, 30, 0),
                ended_at: local_ms(2026, 12, 28, 16, 32, 0),
                duration_ms: 120_000,
            },
        ];
        let days = aggregate_days(&sessions);
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].date, "2026-12-28");
        assert_eq!(days[0].duration_ms, 120_000);
        assert_eq!(days[0].session_count, 1);
        assert_eq!(days[1].date, "2026-12-29");
        assert_eq!(days[1].duration_ms, 5_400_000);
        assert_eq!(days[1].session_count, 2);
    }

    #[test]
    fn records_sessions_and_ignores_duplicates() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        record_session(dir, 1_000, 61_000);
        record_session(dir, 1_000, 61_000);
        record_session(dir, 120_000, 180_000);

        let sessions = load_sessions(dir);
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].duration_ms, 60_000);
        assert_eq!(sessions[1].duration_ms, 60_000);
        assert!(dir.join(PLAY_HISTORY_FILE).is_file());
    }

    #[test]
    fn rebuilds_history_from_launch_logs_once() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let logs = dir.join("logs");
        fs::create_dir_all(&logs).unwrap();
        fs::write(
            logs.join("launch-20261229-201241.log"),
            "2026-12-29 20:12:41.343 starting\n2026-12-29 20:39:13.863 helper exiting\n",
        )
        .unwrap();

        let sessions = load_sessions(dir);
        assert_eq!(sessions.len(), 1);
        let expected_start = local_ms(2026, 12, 29, 20, 12, 41);
        assert_eq!(sessions[0].started_at, expected_start);
        assert_eq!(sessions[0].duration_ms, 1_592_863);
        // The rebuilt list is persisted so new sessions append to it.
        assert!(dir.join(PLAY_HISTORY_FILE).is_file());
        assert_eq!(load_sessions(dir), sessions);
    }
}
