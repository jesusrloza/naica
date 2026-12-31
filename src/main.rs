// En Windows, sin consola: si no, al abrir naica saldría también una ventana de terminal.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod about;
mod barcode;
mod bench;
mod calc;
mod canvas;
mod clock;
mod code;
mod compose;
mod computer;
mod config;
mod crypt;
mod data;
mod design;
mod dev;
mod draw;
mod editor;
mod files;
mod forms;
mod glass;
mod images;
mod lang;
mod markdown;
mod media;
mod office;
mod paper;
mod pdf;
mod pixels;
mod press;
mod prose;
mod record;
mod render;
mod secrets;
mod settings;
mod sound;
mod studio;
mod svg;
mod text;
mod theme;
mod tools;
mod unicode;
mod views;
mod web;
mod window;

use std::path::PathBuf;

/// `naica [archivo...]`: abre la ventana, con esos archivos ya puestos en su panel.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = config::load();
    lang::set(config.spanish);
    // La ruta completa, porque los resultados se guardan junto al original.
    let files = std::env::args_os().skip(1).map(PathBuf::from).map(std::path::absolute).collect::<Result<Vec<_>, _>>()?;
    window::run(files, config)
}
