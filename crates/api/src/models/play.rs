use laravel::model::model;

/// Something that went on air.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Play {
    pub id: i64,
    pub station_id: i64,
    pub track_id: Option<i64>,
    pub playlist_id: Option<i64>,
    /// `music`, `jingle` or `live`.
    #[cfg_attr(test, ts(type = "\"music\" | \"jingle\" | \"live\""))]
    pub kind: String,
    pub title: String,
    pub artist: Option<String>,
    #[serde(skip)]
    pub path: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
}
