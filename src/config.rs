//! Los ajustes que se guardan, en el archivo `config` de la carpeta de naica: idioma, colores, claro u oscuro y las
//! categorías abiertas de la barra lateral.
use crate::theme::{Mode, Stone};
use std::path::{Path, PathBuf};
use std::{env, fs, io};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    pub spanish: bool,
    pub stone: Stone,
    pub mode: Mode,
    /// Por su nombre en inglés. Nada, si nunca se ha abierto o cerrado ninguna.
    pub open: Option<Vec<String>>,
}

/// La carpeta de ajustes de quien usa la app.
fn base() -> Option<PathBuf> {
    let (var, fallback) = match env::consts::OS {
        "windows" => ("LOCALAPPDATA", "AppData/Local"),
        "macos" => ("", "Library/Application Support"),
        _ => ("XDG_CONFIG_HOME", ".config"),
    };
    let base = env::var_os(var).map(PathBuf::from).filter(|path| path.is_absolute());
    base.or_else(|| Some(env::home_dir()?.join(fallback)))
}

pub fn load() -> Config {
    base().map_or_else(Config::default, |base| stored(&base))
}

fn stored(base: &Path) -> Config {
    let text = fs::read_to_string(base.join("naica/config"));
    let mut config = Config::default();
    for line in text.unwrap_or_default().lines() {
        match line.trim().split_once('=') {
            Some(("language", value)) => config.spanish = value == "es",
            Some(("theme", key)) => config.stone = Stone::ALL.into_iter().find(|stone| stone.key() == key).unwrap_or_default(),
            Some(("mode", "light")) => config.mode = Mode::Light,
            Some(("mode", "dark")) => config.mode = Mode::Dark,
            Some(("open", names)) => {
                config.open = Some(names.split(',').filter(|name| !name.is_empty()).map(String::from).collect())
            }
            _ => {}
        }
    }
    config
}

pub fn save(config: &Config) -> io::Result<()> {
    write(&base().ok_or(io::ErrorKind::NotFound)?, config)
}

fn write(base: &Path, config: &Config) -> io::Result<()> {
    let folder = base.join("naica");
    fs::create_dir_all(&folder)?;
    let language = if config.spanish { "es" } else { "en" };
    let theme = config.stone.key();
    let mode = match config.mode {
        Mode::System => "system",
        Mode::Light => "light",
        Mode::Dark => "dark",
    };
    let mut text = format!("language={language}\ntheme={theme}\nmode={mode}\n");
    if let Some(open) = &config.open {
        text += &format!("open={}\n", open.join(","));
    }
    fs::write(folder.join("config"), text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_kept() {
        let base = env::temp_dir().join(format!("naica-config-{}", std::process::id()));
        assert_eq!(stored(&base), Config::default());
        let open = Some(vec!["Images".into(), "Audio and video".into()]);
        let chosen = Config { spanish: true, stone: Stone::FireOpal, mode: Mode::Dark, open };
        write(&base, &chosen).unwrap();
        assert_eq!(stored(&base), chosen);
        let closed = Config { open: Some(Vec::new()), ..chosen };
        write(&base, &closed).unwrap();
        assert_eq!(stored(&base), closed);
        fs::remove_dir_all(base).unwrap();
    }
}
