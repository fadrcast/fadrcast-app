use laravel::model::model;

/// Something that went on air.
#[model]
pub struct Play {
    pub id: i64,
    pub station_id: i64,
    pub track_id: Option<i64>,
    pub playlist_id: Option<i64>,
    /// `music`, `jingle` or `live`.
    pub kind: String,
    pub title: String,
    pub artist: Option<String>,
    #[serde(skip)]
    pub path: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
}
