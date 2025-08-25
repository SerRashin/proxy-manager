use chrono::{DateTime, Utc};
pub fn apply_feedback(old_score: f64, status_ok: bool, last_event_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> f64 {
    let lambda = 0.03_f64; // часовое затухание
    let dt_hours = last_event_at.map(|t| (now - t).num_seconds() as f64 / 3600.0).unwrap_or(999.0);
    let decayed = old_score * f64::exp(-lambda * dt_hours);
    if status_ok { decayed + 1.0 } else { decayed - 2.0 }
}
