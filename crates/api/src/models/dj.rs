use laravel::hash::PasswordHash;
use laravel::model::model;
use laravel::time::Timestamp;

/// Someone who may take the air live.
#[model]
pub struct Dj {
    pub id: i64,
    pub station_id: i64,
    pub name: String,
    pub username: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[default]
    pub enabled: bool,
    pub last_live_at: Option<i64>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
