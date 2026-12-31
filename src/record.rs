//! Grabar la pantalla, la cámara y la voz con ffmpeg, pasar la pantalla a GIF y capturarla. Sigue grabando aunque se
//! mire otra herramienta, y nunca enciende la cámara ni el micrófono sin pulsar un botón.
use crate::bench::color_image;
use crate::clock::clock;
use crate::lang::tr;
use crate::theme::{self, Palette, Springy};
use crate::tools::{self, Op};
use crate::{draw, files, media, text};
use eframe::egui::{
    self, Button, ComboBox, CursorIcon, Image, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, pos2,
};
use image::RgbaImage;
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Por si se queda olvidado grabando.
const LONGEST: &str = "14400";
const EVEN: &str = "crop=trunc(iw/2)*2:trunc(ih/2)*2";

/// De dónde sale la imagen o el sonido: lo que va delante de ffmpeg.
type Source = Vec<String>;

fn words(text: &str) -> Source {
    text.split_whitespace().map(String::from).collect()
}

/// Lo que hay que tener abierto mientras se graba la pantalla.
#[derive(Default)]
struct Screen {
    input: Source,
    /// Quien le pasa la imagen a ffmpeg por su entrada.
    from: Option<Child>,
    /// Al soltarla, el escritorio deja de compartir la pantalla.
    #[cfg(target_os = "linux")]
    portal: Option<zbus::blocking::Connection>,
}

struct Live {
    op: Op,
    child: Child,
    /// Una «q» aquí le pide que termine bien el archivo.
    keys: Option<ChildStdin>,
    screen: Screen,
    since: Instant,
    /// Dónde se guarda; la cámara encendida para una foto no guarda nada.
    path: Option<PathBuf>,
    frame: Arc<Mutex<Option<RgbaImage>>>,
    errors: Arc<Mutex<String>>,
}

impl Live {
    /// Una sola orden: lo que se graba y, en pequeño, lo que se va viendo.
    fn start(op: Op, screen: Screen, sound: Option<Source>, path: Option<PathBuf>, ctx: &egui::Context) -> Result<Live, String> {
        let mut screen = screen;
        let mut command = media::command("ffmpeg");
        command.args(["-hide_banner", "-v", "error", "-y"]).args(&screen.input);
        let has_video = !screen.input.is_empty();
        if let Some(sound) = &sound {
            command.args(sound);
        }
        let sound_at = usize::from(has_video);
        if let Some(path) = &path {
            if has_video {
                command.args(["-map", "0:v", "-vf", EVEN]);
                command.args(words("-c:v libx264 -preset veryfast -crf 22 -pix_fmt yuv420p -movflags +faststart"));
            }
            if sound.is_some() {
                command.args(["-map", &format!("{sound_at}:a"), "-c:a", "aac", "-b:a", "160k"]);
            }
            // Sin `-shortest`: al parar tira los últimos segundos.
            command.args(["-t", LONGEST]).arg(path);
        }
        match op {
            Op::Voice => {
                command.args([
                    "-filter_complex",
                    "[0:a]aformat=channel_layouts=mono,showwaves=s=640x120:r=15:mode=cline:colors=0x5FB36B[w]",
                ]);
                command.args(["-map", "[w]"]);
            }
            // La foto sale de aquí: al tamaño de la cámara.
            Op::WebcamPhoto => drop(command.args(["-map", "0:v"])),
            Op::ScreenRecord | Op::ScreenGif => drop(command.args(["-map", "0:v", "-vf", "fps=4,scale=640:-2"])),
            _ => drop(command.args(["-map", "0:v", "-vf", "fps=15,scale=640:-2"])),
        }
        // Si naica desaparece, nadie lee esto y ffmpeg termina solo.
        command.args(["-pix_fmt", "rgb24", "-f", "image2pipe", "-c:v", "ppm", "pipe:1"]);
        let from = screen.from.as_mut().and_then(|child| child.stdout.take());
        command.stdin(from.map_or_else(Stdio::piped, Stdio::from)).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| {
            stop(&mut screen);
            media::missing(&e)
        })?;
        let (frame, errors) = (Arc::new(Mutex::new(None)), Arc::new(Mutex::new(String::new())));
        let mut out = BufReader::new(child.stdout.take().expect("se ha pedido"));
        let (to, ctx) = (frame.clone(), ctx.clone());
        std::thread::spawn(move || {
            while let Some(image) = media::frame(&mut out) {
                *to.lock().expect("nadie falla con esto tomado") = Some(image);
                ctx.request_repaint();
            }
            // Leer hasta el final: con la salida cerrada, el archivo acabaría antes de tiempo.
            let _ = std::io::copy(&mut out, &mut std::io::sink());
            ctx.request_repaint();
        });
        let mut problems = BufReader::new(child.stderr.take().expect("se ha pedido"));
        let to = errors.clone();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = problems.read_to_end(&mut bytes);
            *to.lock().expect("nadie falla con esto tomado") = String::from_utf8_lossy(&bytes).into_owned();
        });
        let keys = child.stdin.take();
        Ok(Live { op, child, keys, screen, since: Instant::now(), path, frame, errors })
    }

    /// Termina el archivo y espera a que esté entero.
    fn finish(mut self) -> Result<Option<PathBuf>, String> {
        if let Some(mut keys) = self.keys.take() {
            let _ = keys.write_all(b"q");
        } else {
            // Su entrada es la pantalla: como con Ctrl+C, que también acaba bien el archivo. Solo pasa en Linux.
            let _ = std::process::Command::new("kill").args(["-INT", &self.child.id().to_string()]).status();
            let end = Instant::now() + Duration::from_secs(1);
            while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        // Sin nadie que mande imagen, ffmpeg acaba el archivo.
        stop(&mut self.screen);
        let end = Instant::now() + Duration::from_secs(20);
        while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let Some(path) = self.path.take() else { return Ok(None) };
        if std::fs::metadata(&path).is_ok_and(|about| about.len() > 0) {
            return Ok(Some(path));
        }
        let _ = std::fs::remove_file(&path);
        Err(self.problem())
    }

    fn problem(&self) -> String {
        // El hilo que lo lee acaba justo después que el programa.
        std::thread::sleep(Duration::from_millis(50));
        let text = self.errors.lock().expect("nadie falla con esto tomado");
        let nothing = tr("Nothing was recorded", "No se ha grabado nada");
        text.trim().lines().last().map_or(nothing.into(), |line| format!("{nothing}: {line}"))
    }
}

fn stop(screen: &mut Screen) {
    if let Some(mut child) = screen.from.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    #[cfg(target_os = "linux")]
    drop(screen.portal.take());
}

/// Las cámaras: cómo se piden y cómo se llaman.
fn cameras() -> Vec<(String, String)> {
    match std::env::consts::OS {
        "linux" => {
            let read = |path: PathBuf| std::fs::read_to_string(path).unwrap_or_default().trim().to_owned();
            let devices = std::fs::read_dir("/sys/class/video4linux").into_iter().flatten().flatten();
            // Cada cámara tiene varios dispositivos; la imagen está en el primero.
            let first = devices.filter(|device| read(device.path().join("index")) == "0");
            let mut all: Vec<_> = first
                .map(|device| {
                    let name = read(device.path().join("name"));
                    let name = name.split_once(": ").filter(|(a, b)| a.starts_with(b)).map_or(name.clone(), |(a, _)| a.into());
                    (format!("/dev/{}", device.file_name().to_string_lossy()), name)
                })
                .collect();
            all.sort();
            all
        }
        "windows" => windows_devices("video").into_iter().map(|name| (format!("video={name}"), name)).collect(),
        _ => vec![("default".into(), tr("Camera", "Cámara").into())],
    }
}

fn windows_devices(kind: &str) -> Vec<String> {
    let mut list = media::command("ffmpeg");
    let list = list.args(["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"]).stdin(Stdio::null()).output();
    list.map(|out| listed(&String::from_utf8_lossy(&out.stderr), kind)).unwrap_or_default()
}

/// `[dshow @ 0000] "Integrated Camera" (video)`.
fn listed(text: &str, kind: &str) -> Vec<String> {
    let end = format!("\" ({kind})");
    text.lines().filter_map(|line| Some(line.trim().strip_suffix(&end)?.split_once('"')?.1.to_owned())).collect()
}

fn camera(device: &str) -> Source {
    // Comprimida, si puede: sin comprimir, muchas cámaras solo dan cinco imágenes por segundo a este tamaño.
    let packed = || {
        let mut list = media::command("ffmpeg");
        let list = list.args(["-hide_banner", "-f", "v4l2", "-list_formats", "all", "-i", device]).stdin(Stdio::null()).output();
        list.is_ok_and(|out| String::from_utf8_lossy(&out.stderr).contains("mjpeg"))
    };
    let mut out = words(match std::env::consts::OS {
        "linux" if packed() => "-thread_queue_size 512 -f v4l2 -input_format mjpeg -video_size 1280x720 -framerate 30 -i",
        "linux" => "-thread_queue_size 512 -f v4l2 -i",
        "windows" => "-thread_queue_size 512 -rtbufsize 200M -f dshow -i",
        _ => "-thread_queue_size 512 -f avfoundation -framerate 30 -i",
    });
    out.push(device.into());
    out
}

/// El micrófono o, con `system`, lo que suena en el equipo.
fn microphone(system: bool) -> Result<Source, String> {
    match std::env::consts::OS {
        "linux" => {
            Ok(words(&format!("-thread_queue_size 1024 -f pulse -i {}", if system { "@DEFAULT_MONITOR@" } else { "default" })))
        }
        _ if system => Err(tr("Here only the microphone can be recorded", "Aquí solo se puede grabar el micrófono").into()),
        "windows" => {
            let name = windows_devices("audio").into_iter().next();
            let name = name.ok_or(tr("There is no microphone", "No hay ningún micrófono"))?;
            Ok([words("-thread_queue_size 1024 -f dshow -i"), vec![format!("audio={name}")]].concat())
        }
        _ => Ok(words("-thread_queue_size 1024 -f avfoundation -i :default")),
    }
}

fn screen() -> Result<Screen, String> {
    let input = match std::env::consts::OS {
        #[cfg(target_os = "linux")]
        "linux" if std::env::var_os("WAYLAND_DISPLAY").is_some() => return portal::screen(),
        "linux" => {
            let display = std::env::var("DISPLAY").map_err(|_| tr("There is no screen", "No hay pantalla"))?;
            words(&format!("-thread_queue_size 64 -f x11grab -framerate 30 -i {display}"))
        }
        "windows" => words("-thread_queue_size 64 -f gdigrab -framerate 30 -i desktop"),
        _ => [words("-thread_queue_size 64 -f avfoundation -framerate 30 -i"), vec!["Capture screen 0:none".into()]].concat(),
    };
    Ok(Screen { input, ..Default::default() })
}

/// En Wayland nadie ve la pantalla sin permiso: el escritorio pregunta, y pasa la imagen por PipeWire.
#[cfg(target_os = "linux")]
pub mod portal {
    use super::*;
    use std::collections::HashMap;
    use zbus::blocking::{Connection, MessageIterator};
    use zbus::zvariant::{OwnedFd, OwnedObjectPath, OwnedValue, Value};

    const NAME: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const CAST: &str = "org.freedesktop.portal.ScreenCast";
    const SHOT: &str = "org.freedesktop.portal.Screenshot";
    type Details<'a> = HashMap<&'static str, Value<'a>>;

    /// Cada petición se contesta con una señal, a veces mucho después. Nada, si quien la recibe cancela.
    fn ask<B: serde::Serialize + zbus::zvariant::DynamicType>(
        connection: &Connection,
        interface: &str,
        method: &str,
        token: &str,
        body: &B,
    ) -> Result<Option<HashMap<String, OwnedValue>>, String> {
        let error = |e: zbus::Error| format!("{}: {e}", tr("The desktop does not allow it", "El escritorio no lo permite"));
        let sender = connection.unique_name().map(|name| name.trim_start_matches(':').replace('.', "_")).unwrap_or_default();
        let request = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
        let rule = format!("type='signal',interface='org.freedesktop.portal.Request',member='Response',path='{request}'");
        // Se escucha antes de preguntar, para no perderse la respuesta.
        let mut answers = MessageIterator::for_match_rule(rule.as_str(), connection, None).map_err(error)?;
        connection.call_method(Some(NAME), PATH, Some(interface), method, body).map_err(error)?;
        let answer = answers.next().ok_or("D-Bus")?.map_err(error)?;
        let (code, found): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize().map_err(error)?;
        Ok((code == 0).then_some(found))
    }

    fn no_screen() -> String {
        tr("Canceled: no screen was chosen", "Cancelado: no se eligió pantalla").into()
    }

    /// El color de un punto cualquiera de la pantalla, que se elige con el ratón. Nada, si se cancela.
    pub fn pick_color() -> Result<Option<[u8; 3]>, String> {
        let connection = Connection::session().map_err(|e| e.to_string())?;
        let options = Details::from([("handle_token", Value::from("naicacolor"))]);
        let Some(found) = ask(&connection, SHOT, "PickColor", "naicacolor", &("", options))? else { return Ok(None) };
        let color = found.get("color").and_then(|value| value.try_clone().ok()).ok_or("color")?;
        let (r, g, b): (f64, f64, f64) = color.try_into().map_err(|_| "color")?;
        Ok(Some([r, g, b].map(|part| (part * 255.0).round() as u8)))
    }

    /// Una captura: el escritorio deja elegir la pantalla, una ventana o una zona. Nada, si se cancela.
    pub fn screenshot() -> Result<Option<PathBuf>, String> {
        let connection = Connection::session().map_err(|e| e.to_string())?;
        let options = Details::from([("handle_token", Value::from("naicashot")), ("interactive", Value::from(true))]);
        let Some(found) = ask(&connection, SHOT, "Screenshot", "naicashot", &("", options))? else { return Ok(None) };
        let uri: String = found.get("uri").and_then(|value| value.try_clone().ok()?.try_into().ok()).ok_or("uri")?;
        let path = url::Url::parse(&uri).ok().and_then(|uri| uri.to_file_path().ok()).ok_or("uri")?;
        Ok(Some(path))
    }

    /// Hasta aquí no se pregunta ni se comparte nada.
    pub fn prepare() -> Result<(Connection, OwnedObjectPath), String> {
        let error = |e: zbus::Error| e.to_string();
        let connection = Connection::session().map_err(error)?;
        let token = |name: &'static str| ("handle_token", Value::from(name));
        let options = Details::from([token("naica1"), ("session_handle_token", Value::from("naica"))]);
        let made = ask(&connection, CAST, "CreateSession", "naica1", &(options,))?.ok_or_else(no_screen)?;
        let session: String =
            made.get("session_handle").and_then(|value| value.try_clone().ok()?.try_into().ok()).ok_or("session")?;
        let session = OwnedObjectPath::try_from(session).map_err(|e| e.to_string())?;
        // Una pantalla (1) o una ventana (2): un recuadro no se ofrece a las apps, se recorta al terminar. El cursor, dibujado (2).
        let options = Details::from([token("naica2"), ("types", Value::from(3u32)), ("cursor_mode", Value::from(2u32))]);
        ask(&connection, CAST, "SelectSources", "naica2", &(&session, options))?.ok_or_else(no_screen)?;
        Ok((connection, session))
    }

    pub(super) fn screen() -> Result<Screen, String> {
        let error = |e: zbus::Error| e.to_string();
        let (connection, session) = prepare()?;
        let started =
            ask(&connection, CAST, "Start", "naica3", &(&session, "", Details::from([("handle_token", Value::from("naica3"))])))?
                .ok_or_else(no_screen)?;
        let streams = started.get("streams").and_then(|value| value.try_clone().ok()).ok_or("streams")?;
        let streams: Vec<(u32, HashMap<String, OwnedValue>)> = streams.try_into().map_err(|_| "streams")?;
        let (node, about) = streams.first().ok_or("streams")?;
        let size = about.get("size").and_then(|value| <(i32, i32)>::try_from(value.try_clone().ok()?).ok());
        let options = Details::new();
        let body = (&session, options);
        let remote = connection.call_method(Some(NAME), PATH, Some(CAST), "OpenPipeWireRemote", &body).map_err(error)?;
        let remote: OwnedFd = remote.body().deserialize().map_err(error)?;
        Ok(Screen { portal: Some(connection), ..read(Stdio::from(std::os::fd::OwnedFd::from(remote)), *node, size)? })
    }

    /// GStreamer viene con GNOME y KDE, y sabe leer PipeWire; ffmpeg todavía no. Recibe la conexión en su entrada.
    /// Con `size`, siempre de ese tamaño: una ventana que cambia de tamaño queda con bandas, porque y4m no admite cambios.
    fn read(remote: Stdio, node: u32, size: Option<(i32, i32)>) -> Result<Screen, String> {
        let mut command = media::command("gst-launch-1.0");
        command.args(["-q", "pipewiresrc", "fd=0", &format!("path={node}"), "do-timestamp=true", "keepalive-time=100"]);
        let fixed = size.filter(|&(w, h)| w > 1 && h > 1).map_or(String::new(), |(w, h)| {
            format!("! videoscale add-borders=true ! video/x-raw,width={},height={} ", w / 2 * 2, h / 2 * 2)
        });
        let rest =
            format!("! queue ! videoconvert {fixed}! videorate ! video/x-raw,format=I420,framerate=30/1 ! y4menc ! fdsink fd=1");
        command.args(rest.split(' ')).stdin(remote).stdout(Stdio::piped()).stderr(Stdio::null());
        let from = command.spawn().map_err(|_| {
            tr(
                "To record the screen, install gstreamer1.0-tools and gstreamer1.0-pipewire",
                "Para grabar la pantalla, instala gstreamer1.0-tools y gstreamer1.0-pipewire",
            )
        })?;
        Ok(Screen { input: words("-thread_queue_size 64 -f yuv4mpegpipe -i pipe:0"), from: Some(from), portal: None })
    }
}

/// Vídeos, Música, Imágenes o Descargas de cada quien.
pub fn home(op: Op) -> PathBuf {
    let (xdg, name) = match op {
        Op::Voice => ("MUSIC", "Music"),
        Op::WebcamPhoto | Op::ScreenShot => ("PICTURES", "Pictures"),
        // Un navegador en snap o flatpak no puede leer la carpeta temporal, pero esta sí.
        Op::Playground => ("DOWNLOAD", "Downloads"),
        _ if cfg!(target_os = "macos") => ("", "Movies"),
        _ => ("VIDEOS", "Videos"),
    };
    let home = std::env::home_dir().unwrap_or_default();
    let named = std::process::Command::new("xdg-user-dir").arg(xdg).output().ok().filter(|_| cfg!(target_os = "linux"));
    let named = named.map(|out| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()));
    named.into_iter().chain([home.join(name)]).find(|path| path.is_absolute() && path.is_dir()).unwrap_or(home)
}

fn new_file(op: Op, folder: Option<&Path>, extension: &str) -> Result<(File, PathBuf), String> {
    let folder = folder.map_or_else(|| home(op), Path::to_path_buf);
    let stem = format!("{}-{}", text::slug(tools::name(op)), chrono::Local::now().format("%Y-%m-%d-%H%M%S"));
    files::fresh(&folder, &stem, extension, |path| File::create_new(path))
}

/// Lo que se hace al terminar de grabar la pantalla: quedarse con una zona, menos imágenes por segundo, más pequeño
/// o en GIF.
#[derive(Clone, Copy)]
struct Finish {
    /// En fracciones de la pantalla.
    area: Option<Rect>,
    rate: u32,
    /// En %.
    scale: u32,
    crf: u32,
    gif: bool,
    /// Lo que se guarda de lo grabado, en segundos: sin el rato de elegir la zona ni la vuelta a naica para detener.
    start: f64,
    end: Option<f64>,
}

impl Finish {
    fn filters(&self) -> String {
        let mut all = Vec::new();
        if let Some(a) = self.area {
            let (w, h, x, y) = (a.width(), a.height(), a.left(), a.top());
            all.push(format!("crop=trunc(iw*{w:.4}/2)*2:trunc(ih*{h:.4}/2)*2:trunc(iw*{x:.4}):trunc(ih*{y:.4})"));
        }
        all.push(format!("fps={}", self.rate));
        all.push(format!("scale=trunc(iw*{}/200)*2:-2:flags=lanczos", self.scale));
        if self.gif {
            all.push(media::GIF_COLORS.into());
        }
        all.join(",")
    }
}

/// Pasa lo grabado a lo pedido. Si algo falla, lo grabado se queda como estaba.
fn polish(recorded: PathBuf, finish: Finish) -> Result<PathBuf, String> {
    let to = if finish.gif {
        let folder = recorded.parent().unwrap_or(Path::new("."));
        let stem = recorded.file_stem().unwrap_or_default().to_string_lossy();
        files::fresh(folder, &stem, ".gif", |path| File::create_new(path))?.1
    } else {
        recorded.with_extension("part.mp4")
    };
    let mut command = media::command("ffmpeg");
    command.args(["-hide_banner", "-v", "error", "-y", "-ss", &format!("{:.2}", finish.start), "-i"]).arg(&recorded);
    if let Some(end) = finish.end.filter(|&end| end > finish.start) {
        command.args(["-t", &format!("{:.2}", end - finish.start)]);
    }
    command.args(["-vf", &finish.filters()]);
    if finish.gif {
        command.args(["-an", "-loop", "0"]);
    } else {
        let crf = finish.crf;
        command.args(words(&format!("-c:v libx264 -preset veryfast -crf {crf} -pix_fmt yuv420p -movflags +faststart -c:a copy")));
    }
    let out = command.arg(&to).stdin(Stdio::null()).output().map_err(|e| media::missing(&e))?;
    if !out.status.success() || std::fs::metadata(&to).map_or(true, |about| about.len() == 0) {
        let _ = std::fs::remove_file(&to);
        let why = String::from_utf8_lossy(&out.stderr).trim().lines().last().unwrap_or_default().to_owned();
        let kept = tr("the recording is still in", "la grabación sigue en");
        return Err(format!("{}: {why}; {kept} {}", tr("Could not finish", "No se pudo terminar"), files::name(&recorded)));
    }
    if finish.gif {
        std::fs::remove_file(&recorded).map_err(|e| e.to_string())?;
        Ok(to)
    } else {
        std::fs::rename(&to, &recorded).map_err(|e| e.to_string())?;
        Ok(recorded)
    }
}

/// Una captura de la pantalla en un PNG nuevo. Nada, si se cancela.
fn snapshot(folder: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let path = new_file(Op::ScreenShot, folder, ".png")?.1;
    let taken = take(&path);
    if !matches!(taken, Ok(true)) {
        let _ = std::fs::remove_file(&path);
    }
    taken.map(|taken| taken.then_some(path))
}

/// `false` si se cancela.
fn take(path: &Path) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        // shortcut: se copia y no se borra el archivo que hace el escritorio, por si es una de sus capturas guardadas.
        let Some(from) = portal::screenshot()? else { return Ok(false) };
        std::fs::copy(from, path).map_err(|e| e.to_string())?;
        return Ok(true);
    }
    let mut command = media::command("ffmpeg");
    command.args(["-hide_banner", "-v", "error", "-y"]).args(screen()?.input).args(["-frames:v", "1"]).arg(path);
    let out = command.stdin(Stdio::null()).output().map_err(|e| media::missing(&e))?;
    let why = String::from_utf8_lossy(&out.stderr).trim().lines().last().unwrap_or_default().to_owned();
    if out.status.success() { Ok(true) } else { Err(why) }
}

/// El botón principal, en el color de acento.
fn main_button(ui: &mut Ui, label: &str, p: &Palette) -> bool {
    let text = crate::theme::title(label, 14.0).color(p.on_accent);
    ui.tap_on(true, Button::new(text).fill(p.accent)).clicked()
}

/// 0 para el vídeo de la pantalla, 1 para el GIF.
fn which(op: Op) -> usize {
    usize::from(op == Op::ScreenGif)
}

#[derive(Default)]
pub struct Recorder {
    cameras: Option<Vec<(String, String)>>,
    camera: usize,
    /// Nada, micrófono o lo que suena en el equipo.
    sound: usize,
    /// Mientras el escritorio pregunta o la cámara se enciende.
    starting: Option<Receiver<Result<Live, String>>>,
    live: Option<Live>,
    finishing: Option<Receiver<Result<Option<PathBuf>, String>>>,
    texture: Option<TextureHandle>,
    saved: Option<PathBuf>,
    error: Option<String>,
    /// Imágenes por segundo y tamaño en %, del vídeo y del GIF. Nada: lo de siempre.
    rate: [Option<u32>; 2],
    scale: [Option<u32>; 2],
    /// Alta, media o pequeña.
    quality: usize,
    /// La zona de la pantalla que se guarda, en fracciones. Nada: entera.
    area: Option<Rect>,
    /// Donde se empezó a marcarla.
    corner: Option<Pos2>,
    /// Segundos antes de capturar, para dejar a la vista lo que se quiere.
    delay: u64,
    shooting: Option<Receiver<Result<Option<PathBuf>, String>>>,
    /// La última captura, para verla.
    shot: Option<TextureHandle>,
    /// Desde dónde vale lo grabado de la pantalla: hasta pulsar «Empezar» solo se elige la zona.
    begun: Option<Duration>,
    /// Cuándo se volvió a naica, para no guardar el final en que se detiene.
    back: Option<Duration>,
    focused: bool,
}

impl Recorder {
    /// Lo que lleva grabado, si está grabando.
    pub fn time(&self) -> Option<String> {
        let live = self.live.as_ref().filter(|live| live.path.is_some())?;
        let screen = matches!(live.op, Op::ScreenRecord | Op::ScreenGif);
        let begun = if screen { self.begun? } else { Duration::ZERO };
        Some(clock(live.since.elapsed().saturating_sub(begun).as_secs() as i64))
    }

    fn rate(&self, op: Op) -> u32 {
        self.rate[which(op)].unwrap_or(if op == Op::ScreenGif { 10 } else { 30 })
    }

    fn scale(&self, op: Op) -> u32 {
        self.scale[which(op)].unwrap_or(if op == Op::ScreenGif { 50 } else { 100 })
    }

    /// Solo para la pantalla, ya empezada.
    fn finish(&self, op: Op) -> Option<Finish> {
        let begun = self.begun.filter(|_| matches!(op, Op::ScreenRecord | Op::ScreenGif))?;
        Some(Finish {
            area: self.area,
            rate: self.rate(op),
            scale: self.scale(op),
            crf: [22, 28, 34][self.quality],
            gif: op == Op::ScreenGif,
            start: begun.as_secs_f64(),
            // La ventana tarda un poco en aparecer.
            end: self.back.map(|back| (back.as_secs_f64() - 0.3).max(0.0)),
        })
    }

    /// Lo que vale empieza ahora y naica se aparta para no salir.
    fn begin(&mut self, ctx: &egui::Context) {
        let Some(live) = &self.live else { return };
        // Lo que tarda en minimizarse.
        (self.begun, self.back, self.focused) = (Some(live.since.elapsed() + Duration::from_millis(500)), None, true);
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }

    /// En cada fotograma, se vea o no la herramienta.
    pub fn tick(&mut self, ctx: &egui::Context) {
        let ended = |e| (e == TryRecvError::Disconnected).then(|| tr("Unexpected error", "Error inesperado").to_owned());
        if let Some(shooting) = &self.shooting {
            match shooting.try_recv() {
                Ok(done) => {
                    self.shooting = None;
                    match done {
                        Ok(Some(path)) => {
                            let picture = image::open(&path).map(|picture| color_image(&picture.to_rgba8()));
                            self.shot = picture.ok().map(|picture| ctx.load_texture("shot", picture, TextureOptions::LINEAR));
                            self.saved = Some(path);
                        }
                        Ok(None) => {}
                        Err(e) => self.error = Some(e),
                    }
                }
                Err(e) => {
                    if let Some(e) = ended(e) {
                        (self.error, self.shooting) = (Some(e), None);
                    }
                }
            }
        }
        if let Some(starting) = &self.starting {
            match starting.try_recv() {
                Ok(Ok(live)) => (self.live, self.starting) = (Some(live), None),
                Ok(Err(e)) => (self.error, self.starting) = (Some(e), None),
                Err(e) => {
                    if let Some(e) = ended(e) {
                        (self.error, self.starting) = (Some(e), None);
                    }
                }
            }
        }
        if let Some(finishing) = &self.finishing {
            match finishing.try_recv() {
                Ok(done) => {
                    self.finishing = None;
                    match done {
                        Ok(path) => self.saved = path.or(self.saved.take()),
                        Err(e) => self.error = Some(e),
                    }
                }
                Err(e) => {
                    if let Some(e) = ended(e) {
                        (self.error, self.finishing) = (Some(e), None);
                    }
                }
            }
        }
        if let Some(live) = self.live.as_ref().filter(|_| self.begun.is_some()) {
            let focused = ctx.input(|i| i.focused);
            if focused && !self.focused {
                self.back = Some(live.since.elapsed());
            } else if !focused {
                self.back = None;
            }
            self.focused = focused;
        }
        if let Some(live) = &mut self.live {
            if let Some(image) = live.frame.lock().expect("nadie falla con esto tomado").as_ref() {
                self.texture = Some(ctx.load_texture("live", color_image(image), TextureOptions::LINEAR));
            }
            // Se desconectó la cámara, o se dejó de compartir desde el escritorio.
            let cut = live.screen.from.as_mut().is_some_and(|child| !matches!(child.try_wait(), Ok(None)));
            if cut || !matches!(live.child.try_wait(), Ok(None)) {
                if live.path.is_none() {
                    self.error = Some(live.problem());
                }
                self.stop(ctx);
            }
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    pub fn stop(&mut self, ctx: &egui::Context) {
        let Some(live) = self.live.take() else { return };
        self.texture = None;
        let finish = self.finish(live.op);
        // La pantalla sin «Empezar» no guarda nada.
        let cancel = matches!(live.op, Op::ScreenRecord | Op::ScreenGif) && finish.is_none();
        let (sender, finishing) = channel();
        self.finishing = Some(finishing);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let done = live.finish().and_then(|path| match (path, finish) {
                (Some(path), _) if cancel => std::fs::remove_file(path).map(|_| None).map_err(|e| e.to_string()),
                (Some(path), Some(finish)) => polish(path, finish).map(Some),
                (path, _) => Ok(path),
            });
            let _ = sender.send(done);
            drop(sender);
            ctx.request_repaint();
        });
    }

    /// Al mirar otra herramienta se sigue grabando, pero una cámara encendida solo para verse se apaga.
    pub fn leave(&mut self, ctx: &egui::Context) {
        if self.live.as_ref().is_some_and(|live| live.path.is_none()) {
            self.stop(ctx);
        }
        (self.cameras, self.error, self.saved, self.shot) = (None, None, None, None);
    }

    fn start(&mut self, op: Op, folder: Option<PathBuf>, ctx: &egui::Context) {
        (self.error, self.saved, self.texture) = (None, None, None);
        (self.begun, self.back) = (None, None);
        let device = self.cameras.as_ref().and_then(|all| all.get(self.camera)).map(|(device, _)| device.clone());
        let sound = match op {
            Op::Voice => 1,
            Op::ScreenGif => 0,
            _ => self.sound,
        };
        let (sender, starting) = channel();
        self.starting = Some(starting);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let work = || {
                let sound = if sound > 0 && op != Op::WebcamPhoto { Some(microphone(sound == 2)?) } else { None };
                let screen = match op {
                    Op::ScreenRecord | Op::ScreenGif => screen()?,
                    Op::Voice => Screen::default(),
                    _ => {
                        let device = device.ok_or(tr("There is no camera", "No hay ninguna cámara"))?;
                        Screen { input: camera(&device), ..Default::default() }
                    }
                };
                let extension = if op == Op::Voice { ".m4a" } else { ".mp4" };
                // Elegida ya la pantalla: si se cancela, no queda un archivo vacío.
                let path = if op == Op::WebcamPhoto { None } else { Some(new_file(op, folder.as_deref(), extension)?.1) };
                Live::start(op, screen, sound, path.clone(), &ctx).inspect_err(|_| drop(path.as_ref().map(std::fs::remove_file)))
            };
            if let Err(unsent) = sender.send(work())
                && let Ok(live) = unsent.0
            {
                // Se cerró mientras arrancaba.
                let _ = live.finish();
            }
            drop(sender);
            ctx.request_repaint();
        });
    }

    fn photo(&mut self, folder: Option<&Path>) {
        let Some(live) = &self.live else { return };
        let image = live.frame.lock().expect("nadie falla con esto tomado").clone();
        let Some(image) = image else { return };
        let save = || {
            let (mut file, path) = new_file(Op::WebcamPhoto, folder, ".png")?;
            file.write_all(&draw::png(&image)?).map_err(|e| e.to_string())?;
            Ok(path)
        };
        match save() {
            Ok(path) => (self.saved, self.error) = (Some(path), None),
            Err(e) => self.error = Some(e),
        }
    }

    fn screenshot(&mut self, ui: &mut Ui, folder: Option<&Path>, p: &Palette) {
        ui.add_enabled_ui(self.shooting.is_none(), |ui| {
            let waits: Vec<_> = [0, 3, 5, 10].map(|seconds| (seconds, format!("{seconds} s"))).into();
            theme::choices(ui, tr("Wait", "Esperar"), &mut self.delay, &waits);
        });
        ui.horizontal(|ui| {
            if self.shooting.is_some() {
                ui.spinner();
                ui.label(tr("Choose what to capture", "Elige qué capturar"));
            } else if main_button(ui, tr("Take a screenshot", "Hacer la captura"), p) {
                (self.error, self.saved, self.shot) = (None, None, None);
                let (sender, shooting) = channel();
                self.shooting = Some(shooting);
                let (ctx, folder, delay) = (ui.ctx().clone(), folder.map(Path::to_path_buf), self.delay);
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(delay));
                    let _ = sender.send(snapshot(folder.as_deref()));
                    ctx.request_repaint();
                });
            }
        });
    }

    /// Las opciones del vídeo o el GIF de la pantalla. Valen al detener, así que se pueden cambiar mientras se graba.
    fn screen_options(&mut self, ui: &mut Ui, op: Op, p: &Palette) {
        ui.horizontal_wrapped(|ui| {
            let mut rate = self.rate(op);
            let rates: Vec<_> = [5, 10, 15, 30].map(|n| (n, n.to_string())).into();
            theme::choices(ui, tr("Images per second", "Imágenes por segundo"), &mut rate, &rates);
            self.rate[which(op)] = Some(rate);
            ui.add_space(12.0);
            let mut scale = self.scale(op);
            let scales: Vec<_> = [100, 75, 50, 33].map(|n| (n, format!("{n} %"))).into();
            theme::choices(ui, tr("Size", "Tamaño"), &mut scale, &scales);
            self.scale[which(op)] = Some(scale);
            if op == Op::ScreenRecord {
                ui.add_space(12.0);
                let names = [(0, tr("High", "Alta")), (1, tr("Medium", "Media")), (2, tr("Small file", "Archivo pequeño"))];
                theme::choices(ui, tr("Quality", "Calidad"), &mut self.quality, &names);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if self.area.is_some() {
                ui.label(tr("Only the marked part is kept.", "Se guarda solo la parte marcada."));
                if ui.tap(tr("Whole screen", "Pantalla entera")).clicked() {
                    self.area = None;
                }
            } else {
                let text = tr(
                    "To keep only a part, drag over the preview before you start.",
                    "Para quedarte solo con una parte, arrastra sobre la vista previa antes de empezar.",
                );
                ui.label(RichText::new(text).size(13.0).color(p.muted));
            }
        });
    }

    /// Marca con el ratón la zona que se guarda.
    // shortcut: solo con ratón; con teclado se graba la pantalla entera. Si alguien lo pide, campos con la zona.
    fn mark(&mut self, ui: &Ui, response: &Response, p: &Palette) {
        let rect = response.rect;
        let at = |pos: Pos2| ((pos - rect.min) / rect.size()).to_pos2().clamp(Pos2::ZERO, pos2(1.0, 1.0));
        if response.drag_started() {
            self.corner = response.interact_pointer_pos().map(at);
        }
        if response.dragged()
            && let (Some(corner), Some(pointer)) = (self.corner, response.interact_pointer_pos())
        {
            self.area = Some(Rect::from_two_pos(corner, at(pointer)));
        }
        if response.drag_stopped() {
            self.corner = None;
            // Un clic no es una zona.
            if self.area.is_some_and(|area| area.width() < 0.02 || area.height() < 0.02) {
                self.area = None;
            }
        }
        if let Some(area) = self.area {
            let shown = Rect::from_min_max(rect.lerp_inside(area.min.to_vec2()), rect.lerp_inside(area.max.to_vec2()));
            ui.painter().rect_stroke(shown, 0.0, Stroke::new(2.0, p.accent), StrokeKind::Outside);
        }
    }

    /// `true` si se pide abrir la carpeta de lo guardado.
    pub fn show(&mut self, ui: &mut Ui, op: Op, folder: Option<&Path>, p: &Palette) -> Option<PathBuf> {
        let mut open = None;
        if op == Op::ScreenShot {
            self.screenshot(ui, folder, p);
        } else {
            self.recording(ui, op, folder, p);
        }
        if let Some(error) = &self.error {
            ui.label(RichText::new(error).color(p.error));
        }
        if let Some(path) = &self.saved {
            ui.horizontal(|ui| {
                if ui.tap(tr("Open folder", "Abrir carpeta")).clicked() {
                    open = path.parent().map(Path::to_path_buf);
                }
                ui.label(format!("{}: {}", tr("Saved", "Guardado"), files::name(path))).on_hover_text(path.display().to_string());
            });
        }
        if let Some(shot) = self.shot.as_ref().filter(|_| op == Op::ScreenShot) {
            ui.add(
                Image::from_texture(shot).max_width(ui.available_width()).max_height((ui.available_height() - 20.0).max(240.0)),
            );
        }
        if let Some(texture) = self.texture.clone().filter(|_| self.live.as_ref().is_some_and(|live| live.op == op)) {
            let marks = matches!(op, Op::ScreenRecord | Op::ScreenGif);
            let image = Image::from_texture(&texture)
                .max_width(ui.available_width())
                .max_height((ui.available_height() - 20.0).max(240.0))
                .sense(if marks { Sense::drag() } else { Sense::hover() });
            let response = ui.add(image);
            if marks {
                self.mark(ui, &response, p);
                response.on_hover_cursor(CursorIcon::Crosshair);
            }
        }
        open
    }

    fn recording(&mut self, ui: &mut Ui, op: Op, folder: Option<&Path>, p: &Palette) {
        let other = self.live.as_ref().is_some_and(|live| live.op != op);
        let busy = self.live.is_some() || self.starting.is_some() || self.finishing.is_some();
        if matches!(op, Op::WebcamRecord | Op::WebcamPhoto) && self.cameras.is_none() {
            self.cameras = Some(cameras());
        }
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                if let Some(all) = self.cameras.as_ref().filter(|all| all.len() > 1 && op != Op::Voice && op != Op::ScreenRecord)
                {
                    let label = theme::caption(ui, tr("Camera", "Cámara")).id;
                    let shown = all.get(self.camera).map_or("", |(_, name)| name);
                    let combo = ComboBox::from_id_salt("camera").selected_text(shown).show_ui(ui, |ui| {
                        for (i, (_, name)) in all.iter().enumerate() {
                            ui.tap_value(&mut self.camera, i, name);
                        }
                    });
                    combo.response.labelled_by(label);
                }
                if matches!(op, Op::ScreenRecord | Op::WebcamRecord) {
                    let names = [
                        (0, tr("None", "Ninguno")),
                        (1, tr("Microphone", "Micrófono")),
                        (2, tr("What the computer plays", "Lo que suena en el equipo")),
                    ];
                    let count = if cfg!(target_os = "linux") { 3 } else { 2 };
                    theme::choices(ui, tr("Sound", "Sonido"), &mut self.sound, &names[..count]);
                }
            });
        });
        if matches!(op, Op::ScreenRecord | Op::ScreenGif) {
            self.screen_options(ui, op, p);
            if self.live.as_ref().is_some_and(|live| live.op == op) {
                let text = if self.begun.is_none() {
                    tr(
                        "Nothing is kept yet. On Start, naica minimizes. To finish, stop sharing from the top bar of the desktop, or come back here and press Stop: the moment you come back is not kept.",
                        "Aún no se guarda nada. Al pulsar Empezar, naica se minimiza. Para terminar, deja de compartir desde la barra superior del escritorio, o vuelve aquí y pulsa Detener: el momento en que vuelves no se guarda.",
                    )
                } else {
                    tr("Recording. naica is not kept in the end.", "Grabando. La vuelta a naica no se guarda.")
                };
                ui.label(RichText::new(text).size(13.0).color(p.accent));
            }
        }
        let main = |ui: &mut Ui, label: &str| main_button(ui, label, p);
        ui.horizontal(|ui| {
            if self.starting.is_some() || self.finishing.is_some() {
                ui.spinner();
                if self.starting.is_some() && matches!(op, Op::ScreenRecord | Op::ScreenGif) {
                    ui.label(tr(
                        "Choose what to share in the desktop window",
                        "Elige qué compartir en la ventana del escritorio",
                    ));
                } else if self.finishing.is_some() {
                    ui.label(tr("Finishing the file…", "Terminando el archivo…"));
                }
            } else if other {
                ui.label(tr("Something else is being recorded.", "Se está grabando otra cosa."));
            } else if self.live.is_some() && matches!(op, Op::ScreenRecord | Op::ScreenGif) && self.begun.is_none() {
                if main(ui, tr("Start", "Empezar")) {
                    self.begin(ui.ctx());
                }
                if ui.tap(tr("Cancel", "Cancelar")).clicked() {
                    self.stop(ui.ctx());
                }
            } else if self.live.is_some() {
                if op == Op::WebcamPhoto && main(ui, tr("Take the photo", "Hacer la foto")) {
                    self.photo(folder);
                }
                let label =
                    if op == Op::WebcamPhoto { tr("Turn the camera off", "Apagar la cámara") } else { tr("Stop", "Detener") };
                if ui.tap(label).clicked() {
                    self.stop(ui.ctx());
                }
                if let Some(time) = self.time() {
                    ui.label(RichText::new(time).size(24.0).color(p.error));
                }
            } else {
                let label =
                    if op == Op::WebcamPhoto { tr("Turn the camera on", "Encender la cámara") } else { tr("Record", "Grabar") };
                if main(ui, label) {
                    self.start(op, folder.map(Path::to_path_buf), ui.ctx());
                }
            }
        });
    }
}

/// Al cerrar la ventana, lo grabado se termina bien.
impl Drop for Recorder {
    fn drop(&mut self) {
        if let Some(live) = self.live.take() {
            let _ = live.finish();
        }
        if let Some(finishing) = self.finishing.take() {
            let _ = finishing.recv();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Imagen y sonido de mentira: una prueba no debe encender la cámara ni el micrófono de nadie.
    fn fake(op: Op) -> (PathBuf, Result<Option<PathBuf>, String>, bool) {
        let path = std::env::temp_dir().join(format!(
            "naica-record-{op:?}-{}.{}",
            std::process::id(),
            if op == Op::Voice { "m4a" } else { "mp4" }
        ));
        let picture = if op == Op::Voice { Vec::new() } else { words("-re -f lavfi -i testsrc2=s=641x361:r=25") };
        let sound = (op != Op::WebcamPhoto).then(|| words("-re -f lavfi -i sine=440"));
        let to = (op != Op::WebcamPhoto).then(|| path.clone());
        let screen = Screen { input: picture, ..Default::default() };
        let live = Live::start(op, screen, sound, to, &egui::Context::default()).unwrap();
        let end = Instant::now() + Duration::from_secs(15);
        while live.frame.lock().unwrap().is_none() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(2500));
        let seen = live.frame.lock().unwrap().is_some();
        (path, live.finish(), seen)
    }

    #[test]
    fn what_is_recorded_can_be_opened() {
        std::thread::scope(|scope| {
            for op in [Op::ScreenRecord, Op::WebcamRecord, Op::Voice] {
                scope.spawn(move || {
                    let (path, done, seen) = fake(op);
                    assert_eq!(done, Ok(Some(path.clone())), "{op:?}");
                    let about = media::About::of(&path).unwrap();
                    assert!(seen && (2.0..12.0).contains(&about.seconds), "{op:?} {}", about.seconds);
                    std::fs::remove_file(path).unwrap();
                });
            }
        });
    }

    #[test]
    fn the_camera_for_a_photo_saves_nothing() {
        let (path, done, seen) = fake(Op::WebcamPhoto);
        assert!(seen && done == Ok(None) && !path.exists());
    }

    /// La pantalla llega de otro programa: al cortarlo, el archivo queda entero.
    #[test]
    #[cfg(target_os = "linux")] // Solo aquí llega así: del portal del escritorio.
    fn a_piped_screen_ends_well() {
        let path = std::env::temp_dir().join(format!("naica-record-pipe-{}.mp4", std::process::id()));
        let mut from = media::command("ffmpeg");
        from.args(words("-v error -re -f lavfi -i testsrc2=s=640x360:r=30 -f yuv4mpegpipe -pix_fmt yuv420p pipe:1"));
        let from = from.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let input = words("-thread_queue_size 64 -f yuv4mpegpipe -i pipe:0");
        let screen = Screen { input, from: Some(from), ..Default::default() };
        let sound = Some(words("-re -f lavfi -i sine=440"));
        let live = Live::start(Op::ScreenRecord, screen, sound, Some(path.clone()), &egui::Context::default()).unwrap();
        std::thread::sleep(Duration::from_secs(4));
        let start = Instant::now();
        assert_eq!(live.finish(), Ok(Some(path.clone())));
        assert!(start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
        let seconds = media::About::of(&path).unwrap().seconds;
        assert!(seconds > 2.0, "{seconds}");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn errors_are_told_and_leave_no_file() {
        let path = std::env::temp_dir().join(format!("naica-record-bad-{}.mp4", std::process::id()));
        let screen = Screen { input: words("-f lavfi -i noexiste"), ..Default::default() };
        let live = Live::start(Op::WebcamRecord, screen, None, Some(path.clone()), &egui::Context::default()).unwrap();
        assert!(live.finish().is_err() && !path.exists());
    }

    /// `cargo test -- --ignored`: necesita un escritorio con Wayland.
    #[test]
    #[ignore]
    #[cfg(target_os = "linux")]
    fn the_desktop_accepts_the_request() {
        assert!(portal::prepare().is_ok());
    }

    #[test]
    fn windows_devices_are_listed() {
        let text = "[dshow @ 0001] \"Integrated Camera\" (video)\r\n[dshow @ 0001]   Alternative name \"@device\"\r\n[dshow @ 0001] \"Mic (Realtek)\" (audio)";
        assert_eq!(
            (listed(text, "video"), listed(text, "audio")),
            (vec!["Integrated Camera".into()], vec!["Mic (Realtek)".into()])
        );
    }

    /// Lo grabado pasa a GIF con solo una zona, o a un vídeo más pequeño que sustituye al grabado.
    #[test]
    fn a_recording_becomes_a_gif_or_a_smaller_video() {
        let folder = std::env::temp_dir().join(format!("naica-polish-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let make = |name: &str| {
            let path = folder.join(name);
            let made = media::command("ffmpeg")
                .args(words("-v error -y -f lavfi -i testsrc2=s=320x240:r=30 -t 1 -pix_fmt yuv420p"))
                .arg(&path)
                .status()
                .unwrap();
            assert!(made.success());
            path
        };
        let area = Some(Rect::from_min_max(pos2(0.25, 0.25), pos2(0.75, 0.75)));
        let gif =
            polish(make("a.mp4"), Finish { area, rate: 10, scale: 50, crf: 22, gif: true, start: 0.2, end: Some(0.8) }).unwrap();
        assert_eq!(gif, folder.join("a.gif"));
        assert!(std::fs::read(&gif).unwrap().starts_with(b"GIF8"));
        assert!(!folder.join("a.mp4").exists());
        let video = make("b.mp4");
        let before = std::fs::metadata(&video).unwrap().len();
        let done = polish(video.clone(), Finish { area: None, rate: 10, scale: 50, crf: 34, gif: false, start: 0.0, end: None })
            .unwrap();
        assert_eq!(done, video);
        assert!(std::fs::metadata(&video).unwrap().len() < before);
        assert!(!folder.join("b.part.mp4").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
