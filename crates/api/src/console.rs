use crate::config::Radio;
use laravel::config::Section;
use laravel::config::app::App;
use laravel::console::{Console, command};

/// Write the configuration file of Icecast.
#[command("icecast:config")]
pub async fn icecast_config(radio: Section<Radio>, app: Section<App>, console: &mut Console) -> laravel::Result<()> {
    let file = radio.icecast_file(&app);
    radio.icecast()?.write_xml(&file)?;
    console.success(format!("{} written. Restart Icecast to apply it.", file.display()));
    Ok(())
}
