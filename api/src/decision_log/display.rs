use super::types::{ReleaseDetail, ReleaseRow, ScorePart};

// Logged totals are match (0..1) + quality (about 0..1) + small tie-breakers, so 2 is a perfect score.
const POINTS_PER_UNIT: f64 = 50.0;

fn points(raw: f64) -> i32 {
    (raw * POINTS_PER_UNIT).round() as i32
}

impl From<ReleaseRow> for ReleaseDetail {
    fn from(row: ReleaseRow) -> Self {
        let score = if row.decision.starts_with("rejected") {
            0
        } else {
            points(row.total_score.unwrap_or(0.0)).clamp(0, 100)
        };
        let match_percent = row.match_score.map(|m| (m * 100.0).round() as i32);
        let score_parts = score_parts(&row);
        Self {
            row,
            score,
            match_percent,
            score_parts,
        }
    }
}

/// The lines add up to the score, give or take rounding.
fn score_parts(row: &ReleaseRow) -> Vec<ScorePart> {
    let mut parts = Vec::new();
    let mut push = |key: &str, raw: f64| {
        let points = points(raw);
        if points != 0 {
            parts.push(ScorePart {
                key: key.to_string(),
                points,
            });
        }
    };
    if let Some(m) = row.match_score {
        push("match", m);
    }
    if let Some(serde_json::Value::Object(breakdown)) = &row.quality_score_breakdown {
        for (key, value) in breakdown {
            if key != "total"
                && let Some(v) = value.as_f64()
            {
                push(key, v);
            }
        }
    }
    let rest = row.total_score.unwrap_or(0.0)
        - row.match_score.unwrap_or(0.0)
        - row.quality_score.unwrap_or(0.0);
    push("tie_breakers", rest);
    parts
}
