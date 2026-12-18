use serde::Deserialize;
use std::{env, fs, io, path::PathBuf};

pub struct Paths {
    pub config_home: PathBuf,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub appearance: Appearance,
    pub extensions: Vec<External>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct External {
    pub name: String,
    pub suffixes: Vec<String>,
    pub executable: PathBuf,
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Appearance {
    pub theme: String,
    pub font: Option<String>,
    pub monospace_font: Option<String>,
    pub font_size: Option<u16>,
    pub follow_dank: bool,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: "nord".into(),
            font: None,
            monospace_font: None,
            font_size: None,
            follow_dank: true,
        }
    }
}

pub fn load() -> Result<(Paths, Config), String> {
    let paths = Paths {
        config_home: env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .ok_or("HOME or XDG_CONFIG_HOME required")?,
    };
    let path = paths.config_home.join("niri-tonic-viewers/config.yaml");
    let config = match fs::read_to_string(&path) {
        Ok(text) => {
            serde_yaml_ng::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Config::default(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    Ok((paths, config))
}
