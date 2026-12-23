use laravel::model::model;

/// A track that went on air.
#[model]
pub struct Play {
    pub id: i64,
    pub station_id: i64,
    pub title: String,
    pub artist: Option<String>,
    #[serde(skip)]
    pub path: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
}
