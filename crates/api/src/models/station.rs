use crate::config::Radio;
use laravel::model::{create, model};
use laravel::time::Timestamp;

/// A radio station: one stream.
#[model]
pub struct Station {
    pub id: i64,
    pub name: String,
    /// Icecast mount point, such as `/live`.
    pub mount: String,
    /// IANA name of its time zone, such as `Europe/Paris`.
    #[default]
    pub timezone: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl Station {
    /// The station of this installation, created at the first call.
    pub async fn current() -> laravel::Result<Self> {
        let config = laravel::config();
        let radio = config.section::<Radio>();
        Self::first_or_create(Self::mount.eq(&radio.icecast_mount), create!(Station { name: &radio.station_name, .. }))
            .await
    }
}
