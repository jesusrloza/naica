//! Lo que este equipo dice de sí mismo. Sin el nombre del equipo ni el de quien lo usa, para poder enseñarlo.
use crate::files;
use crate::lang::tr;
use std::fs::read_to_string;

/// El valor de `nombre: valor` o `NOMBRE="valor"` en un archivo del sistema.
fn value(text: &str, name: &str, mark: char) -> Option<String> {
    let found = text.lines().filter_map(|line| line.split_once(mark)).find(|(key, _)| key.trim() == name)?;
    Some(found.1.trim().trim_matches('"').to_owned()).filter(|value| !value.is_empty())
}

/// `screen` es la pantalla en píxeles, y `scale`, cuántos hay por punto.
// shortcut: procesador, memoria y nombre del sistema solo en Linux; en Windows y macOS harían falta llamadas propias.
pub fn rows(screen: Option<(f32, f32)>, scale: f32) -> Vec<(String, String)> {
    let file = |path: &str| read_to_string(path).unwrap_or_default();
    let env = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let system = value(&file("/etc/os-release"), "PRETTY_NAME", '=').unwrap_or_else(|| std::env::consts::OS.into());
    let memory = value(&file("/proc/meminfo"), "MemTotal", ':');
    let memory = memory.and_then(|text| text.trim_end_matches(" kB").parse::<u64>().ok());
    let all = [
        (tr("System", "Sistema"), Some(system)),
        (tr("Kernel", "Núcleo"), Some(file("/proc/sys/kernel/osrelease").trim().to_owned())),
        (tr("Architecture", "Arquitectura"), Some(std::env::consts::ARCH.into())),
        (tr("Processor", "Procesador"), value(&file("/proc/cpuinfo"), "model name", ':')),
        (tr("Threads", "Hilos"), std::thread::available_parallelism().ok().map(|n| n.to_string())),
        (tr("Memory", "Memoria"), memory.map(|kilobytes| files::size(kilobytes * 1024))),
        (tr("Screen", "Pantalla"), screen.map(|(width, height)| format!("{width:.0} × {height:.0}"))),
        (tr("Scale", "Escala"), Some(format!("{:.0} %", scale * 100.0))),
        (tr("Desktop", "Escritorio"), env("XDG_CURRENT_DESKTOP")),
        (tr("Session", "Sesión"), env("XDG_SESSION_TYPE")),
        (tr("Language", "Idioma"), env("LANG")),
        (tr("Time zone", "Zona horaria"), Some(chrono::Local::now().format("UTC%:z").to_string())),
        ("naica", Some(env!("CARGO_PKG_VERSION").into())),
    ];
    let known = |(name, value): (&str, Option<String>)| Some((name.to_owned(), value.filter(|value| !value.is_empty())?));
    all.into_iter().filter_map(known).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_of_system_files() {
        assert_eq!(value("NAME=x\nPRETTY_NAME=\"Ubuntu 26.10\"", "PRETTY_NAME", '=').as_deref(), Some("Ubuntu 26.10"));
        assert_eq!(value("MemTotal:       32 kB\nMemFree: 1 kB", "MemTotal", ':').as_deref(), Some("32 kB"));
        assert_eq!(value("model name :\n", "model name", ':'), None);
        let rows = rows(Some((2560.0, 1440.0)), 1.25);
        assert!(rows.contains(&("Screen".into(), "2560 × 1440".into())) && rows.contains(&("Scale".into(), "125 %".into())));
        assert!(rows.iter().all(|(_, value)| !value.is_empty()));
    }
}
