//! Audio y vídeo, con el ffmpeg que haya instalado. Cada herramienta es un plan; el mismo sirve para verla, oírla y
//! guardarla.
use crate::calc::Rows;
use crate::clock;
use crate::forms::{Answer, Form};
use crate::lang::tr;
use crate::pixels;
use crate::tools::{Op, Panel};
use crate::{draw, files};
use image::{Rgba, RgbaImage};
use serde_json::Value;
use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::Duration;

pub const VIDEOS: &[&str] = &["mp4", "mov", "webm", "mkv", "avi", "m4v", "mpg", "mpeg", "ts", "3gp", "ogv", "wmv", "flv"];
pub const SOUNDS: &[&str] =
    &["mp3", "m4a", "m4b", "aac", "ogg", "oga", "opus", "flac", "wav", "aiff", "aif", "wma", "amr", "weba"];
/// En el orden en que se eligen al convertir.
const TO_SOUND: [&str; 6] = ["mp3", "m4a", "ogg", "opus", "flac", "wav"];
const TO_VIDEO: [&str; 5] = ["mp4", "webm", "mkv", "mov", "avi"];
const RATES: [&str; 4] = ["128k", "192k", "256k", "320k"];
/// H.264 no admite medidas impares.
const EVEN: &str = "crop=trunc(iw/2)*2:trunc(ih/2)*2";
/// Los 256 colores que mejor van a esas imágenes, para un GIF que no se vea a manchas.
pub const GIF_COLORS: &str = "split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4";
/// Al revés hay que guardar el audio entero en la memoria.
const LONGEST_REVERSE: f64 = 1800.0;

/// Milésimas hechas del trabajo en marcha; solo hay uno a la vez.
pub static PROGRESS: AtomicU32 = AtomicU32::new(0);

/// Lo que hay que pedirle a ffmpeg para crear un archivo.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Antes de cada archivo: desde dónde y hasta dónde.
    before: Vec<String>,
    /// Lo que se le hace al sonido, también para verlo y oírlo.
    pub sound: String,
    /// Lo que se le hace a la imagen, también para verla.
    picture: String,
    after: Vec<String>,
    /// Sin punto.
    pub extension: String,
    /// Lo que dura el resultado, para saber cuánto falta.
    pub seconds: f64,
    /// Sale una carpeta de imágenes.
    pub folder: bool,
}

/// Dónde deja Homebrew los programas, en Apple Silicon y en Intel. El ffmpeg completo tiene carpeta propia.
#[cfg(target_os = "macos")]
const HOMEBREW: [&str; 4] =
    ["/opt/homebrew/opt/ffmpeg-full/bin", "/usr/local/opt/ffmpeg-full/bin", "/opt/homebrew/bin", "/usr/local/bin"];

pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    // Sin que se asome una ventana de terminal.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    // Una app abierta desde Finder no recibe el PATH de la terminal, y ahí está lo de Homebrew.
    #[cfg(target_os = "macos")]
    {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let folders = HOMEBREW.iter().map(std::path::PathBuf::from).chain(std::env::split_paths(&path));
        if let Ok(path) = std::env::join_paths(folders) {
            command.env("PATH", path);
        }
    }
    command
}

pub fn missing(e: &io::Error) -> String {
    if e.kind() == io::ErrorKind::NotFound {
        tr("This needs ffmpeg, and it is not installed", "Para esto hace falta ffmpeg, y no está instalado").into()
    } else {
        e.to_string()
    }
}

/// Solo archivos: un vídeo puede ser en realidad una lista de direcciones de internet.
fn input(command: &mut Command, before: &[String], path: &Path) {
    command.args(["-protocol_whitelist", "file"]).args(before).arg("-i").arg(path);
}

/// Lo que escribe el programa por la salida normal y por la de errores. Con `total`, la normal cuenta cómo va.
fn execute(command: &mut Command, stop: &AtomicBool, total: Option<f64>) -> Result<(Vec<u8>, String), String> {
    let (ok, out, errors) = collect(command, stop, total)?;
    if ok { Ok((out, errors)) } else { Err(errors.trim().lines().last().unwrap_or("ffmpeg").to_owned()) }
}

/// Espera a un programa y recoge todo lo que dice: si ha ido bien, su salida y sus errores.
pub fn collect(command: &mut Command, stop: &AtomicBool, total: Option<f64>) -> Result<(bool, Vec<u8>, String), String> {
    let mut child =
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| missing(&e))?;
    let (out, mut errors) = (child.stdout.take().expect("se ha pedido"), child.stderr.take().expect("se ha pedido"));
    let out = std::thread::spawn(move || {
        let mut out = BufReader::new(out);
        let mut bytes = Vec::new();
        let Some(total) = total else {
            let _ = out.read_to_end(&mut bytes);
            return bytes;
        };
        for line in out.lines().map_while(Result::ok) {
            if let Some(done) = line.strip_prefix("out_time_us=").and_then(|time| time.parse::<f64>().ok()) {
                PROGRESS.store((done / 1e3 / total.max(0.01)).clamp(0.0, 1000.0) as u32, Relaxed);
            }
        }
        bytes
    });
    let errors = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = errors.read_to_end(&mut text);
        String::from_utf8_lossy(&text).into_owned()
    });
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if stop.load(Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(tr("Stopped", "Detenido").into());
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let (out, errors) = (out.join().unwrap_or_default(), errors.join().unwrap_or_default());
    Ok((status.success(), out, errors))
}

fn ffmpeg(level: &str) -> Command {
    let mut command = command("ffmpeg");
    command.args(["-nostdin", "-hide_banner", "-v", level, "-y"]);
    command
}

/// Lo que dice ffprobe de un archivo.
pub struct About {
    json: Value,
    pub seconds: f64,
}

impl About {
    pub fn of(path: &Path) -> Result<About, String> {
        let mut probe = command("ffprobe");
        probe.args(["-v", "error", "-of", "json", "-show_format", "-show_streams"]);
        input(&mut probe, &[], path);
        let (out, _) = execute(&mut probe, &AtomicBool::new(false), None)?;
        let json: Value = serde_json::from_slice(&out).map_err(|e| e.to_string())?;
        let mut seconds = number(&json["format"]["duration"]);
        if seconds <= 0.0 {
            // Lo grabado con un navegador no dice cuánto dura: hay que leerlo entero.
            let mut read = ffmpeg("error");
            input(&mut read, &[], path);
            read.args(["-map", "0", "-c", "copy", "-progress", "pipe:1", "-f", "null", "-"]);
            let (out, _) = execute(&mut read, &AtomicBool::new(false), None).unwrap_or_default();
            let out = String::from_utf8_lossy(&out);
            let last = out.lines().rev().find_map(|line| line.strip_prefix("out_time_us=")?.parse::<f64>().ok());
            seconds = last.unwrap_or(0.0) / 1e6;
        }
        Ok(About { json, seconds })
    }

    fn streams(&self, kind: &str) -> impl Iterator<Item = &Value> {
        self.json["streams"].as_array().into_iter().flatten().filter(move |stream| stream["codec_type"] == kind)
    }

    fn sound(&self) -> Result<&Value, String> {
        self.streams("audio").next().ok_or_else(|| tr("It has no sound", "No tiene sonido").into())
    }

    /// La imagen que se mueve; la portada de una canción no cuenta.
    fn video(&self) -> Result<&Value, String> {
        self.streams("video").find(|stream| !is_cover(stream)).ok_or_else(|| tr("It has no video", "No tiene vídeo").into())
    }
}

fn is_cover(stream: &Value) -> bool {
    stream["disposition"]["attached_pic"].as_u64() == Some(1)
}

/// ffprobe escribe unos números entre comillas y otros no.
fn number(value: &Value) -> f64 {
    value.as_f64().or_else(|| value.as_str()?.parse().ok()).filter(|n| n.is_finite()).unwrap_or(0.0)
}

/// `30000/1001`.
fn per_second(value: &Value) -> Option<f64> {
    let (a, b) = value.as_str()?.split_once('/')?;
    let rate = a.parse::<f64>().ok()? / b.parse::<f64>().ok()?;
    (rate.is_finite() && rate > 0.0).then_some(rate)
}

/// `83.5`, `1:23.5` o `1:02:03`, en segundos.
fn moment(text: &str) -> Option<f64> {
    let parts: Option<Vec<f64>> = text.split(':').map(|part| part.trim().replace(',', ".").parse().ok()).collect();
    let parts = parts.filter(|parts| parts.len() <= 3 && parts.iter().all(|n: &f64| n.is_finite() && *n >= 0.0))?;
    parts[1..].iter().all(|n| *n < 60.0).then(|| parts.iter().fold(0.0, |total, n| total * 60.0 + n))
}

/// Al revés que `moment`.
pub fn stamp(seconds: f64) -> String {
    let hundredths = (seconds * 100.0).round() as i64;
    let whole = clock::clock(hundredths / 100);
    if hundredths % 100 == 0 { whole } else { format!("{whole}.{:02}", hundredths % 100) }
}

/// Principio y final de los campos 0 y 1; sin final, hasta donde acabe.
pub fn cut(form: &Form, whole: f64) -> Result<(f64, f64), String> {
    let read = |i: usize, empty: f64| if form.text(i).is_empty() { Ok(empty) } else { moment(form.text(i)).ok_or(form.bad(i)) };
    let (from, to) = (read(0, 0.0)?, read(1, whole)?.min(whole));
    if from >= to {
        let text = tr("The start must be before the end; it lasts", "El inicio debe ir antes del final; dura");
        return Err(format!("{text} {}", stamp(whole)));
    }
    Ok((from, to))
}

/// Más rápido o más lento sin cambiar el tono. Cada paso de ffmpeg llega como mucho al doble o a la mitad.
fn tempo(mut times: f64) -> String {
    let mut steps = Vec::new();
    while !(0.5..=2.0).contains(&times) {
        let step = if times > 2.0 { 2.0 } else { 0.5 };
        steps.push(format!("atempo={step}"));
        times /= step;
    }
    steps.push(format!("atempo={times:.6}"));
    steps.join(",")
}

fn between(form: &Form, i: usize, low: f64, high: f64) -> Result<f64, String> {
    Some(form.number(i)?).filter(|n| (low..=high).contains(n)).ok_or_else(|| format!("{} ({low} - {high})", form.bad(i)))
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(String::from).collect()
}

/// Con qué se escribe cada tipo de audio. `rate` vacío: buena calidad.
fn sound_codec(extension: &str, stream: &Value, rate: &str) -> Vec<String> {
    let or = |usual: &str| if rate.is_empty() { usual.to_owned() } else { format!("-b:a {rate}") };
    // Un original de 24 bits no se queda en 16.
    let codec = stream["codec_name"].as_str().unwrap_or("");
    let fine =
        number(&stream["bits_per_raw_sample"]) > 16.0 || ["pcm_s24", "pcm_s32", "pcm_f"].iter().any(|c| codec.starts_with(c));
    let depth = if fine { 24 } else { 16 };
    words(&match extension {
        "mp3" => format!("-c:a libmp3lame {}", or("-q:a 2")),
        "ogg" | "oga" => format!("-c:a libvorbis {}", or("-q:a 6")),
        // Opus llega como mucho a 256 kbit/s por canal, y trabaja a 48 kHz.
        "opus" | "webm" => format!("-c:a libopus {}", or("-b:a 160k")),
        "flac" => format!("-c:a flac -sample_fmt {}", if fine { "s32" } else { "s16" }),
        "wav" => format!("-c:a pcm_s{depth}le"),
        "aiff" | "aif" => format!("-c:a pcm_s{depth}be"),
        "avi" => "-c:a libmp3lame -q:a 2".into(),
        _ => format!("-c:a aac {}", or("-b:a 192k")),
    })
}

/// Con qué se escribe la imagen de cada tipo de vídeo.
fn video_codec(extension: &str) -> Vec<String> {
    words(match extension {
        "webm" => "-c:v libvpx-vp9 -crf 31 -b:v 0 -row-mt 1 -cpu-used 4 -pix_fmt yuv420p",
        "avi" => "-c:v mpeg4 -q:v 3 -pix_fmt yuv420p",
        "mkv" => "-c:v libx264 -crf 20 -pix_fmt yuv420p",
        _ => "-c:v libx264 -crf 20 -pix_fmt yuv420p -movflags +faststart",
    })
}

fn extension_of(path: &Path) -> String {
    path.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

/// El mismo tipo que el original, si ffmpeg sabe escribirlo.
fn same_or(path: &Path, known: &[&str], other: &str) -> String {
    Some(extension_of(path)).filter(|extension| known.contains(&extension.as_str())).unwrap_or(other.into())
}

/// Lo que mide el volumen de un audio entero, para llevarlo después de una vez a donde se pide.
fn loudness(path: &Path, target: &str, stop: &AtomicBool) -> Result<String, String> {
    let mut measure = ffmpeg("info");
    input(&mut measure, &[], path);
    measure.args(["-map", "0:a:0", "-af", &format!("loudnorm={target}:print_format=json"), "-f", "null", "-"]);
    let (_, text) = execute(&mut measure, stop, None)?;
    let start = text.rfind('{').unwrap_or(text.len());
    let end = text.rfind('}').map_or(text.len(), |end| end + 1);
    let found: Value = serde_json::from_str(text.get(start..end).unwrap_or("")).unwrap_or_default();
    let get = |name: &str| found[name].as_str()?.parse::<f64>().ok().filter(|n| n.is_finite());
    let all = ["input_i", "input_tp", "input_lra", "input_thresh", "target_offset"].map(get);
    let [Some(i), Some(tp), Some(lra), Some(threshold), Some(offset)] = all else {
        return Err(tr("It is all silence", "Todo es silencio").into());
    };
    Ok(format!(
        "loudnorm={target}:measured_I={i}:measured_TP={tp}:measured_LRA={lra}:measured_thresh={threshold}:offset={offset}:linear=true"
    ))
}

pub fn plan(form: &Form, inputs: &[PathBuf], stop: &AtomicBool) -> Result<Plan, String> {
    let path = inputs.first().ok_or("")?;
    let about = About::of(path)?;
    if form.op == Op::AudioJoin {
        join(form, inputs, &about)
    } else if form.op.panel() == Panel::Audio && form.op != Op::ExtractAudio {
        sound_plan(form, path, &about, stop)
    } else {
        video_plan(form, path, &about)
    }
}

fn sound_plan(form: &Form, path: &Path, about: &About, stop: &AtomicBool) -> Result<Plan, String> {
    let stream = about.sound()?;
    let rate = number(&stream["sample_rate"]).max(8000.0);
    let mut plan = Plan { seconds: about.seconds, extension: same_or(path, SOUNDS, "m4a"), ..Default::default() };
    let faster = |times: f64| format!("asetrate={:.0},aresample={rate}", rate * times);
    let mut bits = "";
    match form.op {
        Op::AudioTrim => {
            let (from, to) = cut(form, about.seconds)?;
            plan.before = words(&format!("-ss {from} -t {}", to - from));
            plan.seconds = to - from;
        }
        Op::AudioVolume => {
            let gain = between(form, 0, -60.0, 60.0)?;
            plan.sound = format!("volume={gain}dB");
            if gain > 0.0 {
                // Sin esto, lo que no cabe suena roto.
                plan.sound += ",alimiter=limit=0.97:level=0";
            }
        }
        Op::AudioFade => {
            let (first, last) = (between(form, 0, 0.0, 600.0)?, between(form, 1, 0.0, 600.0)?);
            let start = (about.seconds - last).max(0.0);
            plan.sound = format!("afade=t=in:d={first},afade=t=out:st={start}:d={}", last.min(about.seconds));
        }
        Op::AudioSpeed => {
            let times = between(form, 0, 0.1, 10.0)?;
            plan.sound = faster(times);
            plan.seconds /= times;
        }
        Op::AudioTempo => {
            let times = between(form, 0, 0.1, 10.0)?;
            plan.sound = tempo(times);
            plan.seconds /= times;
        }
        Op::AudioPitch => {
            let times = 2f64.powf(between(form, 0, -24.0, 24.0)? / 12.0);
            plan.sound = format!("{},{}", faster(times), tempo(1.0 / times));
        }
        Op::AudioReverse => {
            if about.seconds > LONGEST_REVERSE {
                return Err(tr("It is too long; up to 30 minutes", "Es demasiado largo; hasta 30 minutos").into());
            }
            plan.sound = "areverse".into();
        }
        Op::AudioNormalize => {
            let target = ["I=-14:TP=-1:LRA=11", "I=-16:TP=-1.5:LRA=11", "I=-23:TP=-1:LRA=11"][form.choice(0).min(2)];
            plan.sound = format!("{},aresample={rate}", loudness(path, target, stop)?);
        }
        Op::AudioSilence => {
            let (level, long) = (between(form, 0, -90.0, -10.0)?, between(form, 1, 0.1, 60.0)?);
            plan.sound = format!(
                "silenceremove=start_periods=1:start_threshold={level}dB:stop_periods=-1:stop_duration={long}:stop_threshold={level}dB"
            );
        }
        Op::AudioMono => {
            let mix = ["0.5*c0+0.5*c1", "c0", "c1"][form.choice(0).min(2)];
            plan.sound = format!("aformat=channel_layouts=stereo,pan=mono|c0={mix}");
        }
        Op::AudioConvert => {
            plan.extension = TO_SOUND[form.choice(0).min(5)].into();
            bits = RATES[form.choice(1).min(3)];
        }
        // Verlos u oírlos sin cambiar nada.
        _ => {}
    }
    plan.after = words("-map 0:a:0");
    if !plan.sound.is_empty() {
        plan.after.extend(["-af".into(), plan.sound.clone()]);
    }
    plan.after.extend(sound_codec(&plan.extension, stream, bits));
    // La portada de una canción sigue con ella, donde cabe.
    if let Some(cover) = about.streams("video").find(|stream| is_cover(stream))
        && matches!(plan.extension.as_str(), "mp3" | "m4a" | "flac")
        && form.op != Op::AudioTrim
    {
        plan.after.extend(words(&format!("-map 0:{} -c:v copy -disposition:v:0 attached_pic", cover["index"])));
    } else {
        plan.after.push("-vn".into());
    }
    Ok(plan)
}

fn join(form: &Form, inputs: &[PathBuf], first: &About) -> Result<Plan, String> {
    if inputs.len() < 2 {
        return Err(tr("Add two or more files", "Añade dos o más archivos").into());
    }
    let cross = between(form, 0, 0.0, 30.0)?;
    let rate = number(&first.sound()?["sample_rate"]).max(8000.0);
    let mut seconds = 0.0;
    let mut graph = String::new();
    for (i, path) in inputs.iter().enumerate() {
        let of = |e: String| format!("{}: {e}", files::name(path));
        let about = About::of(path).map_err(of)?;
        about.sound().map_err(of)?;
        if cross > 0.0 && about.seconds <= cross * 2.0 {
            return Err(of(tr("it is too short for that overlap", "es demasiado corto para mezclarlo tanto").into()));
        }
        seconds += about.seconds;
        graph += &format!("[{i}:a:0]aresample={rate},aformat=sample_fmts=fltp:channel_layouts=stereo[s{i}];");
    }
    if cross > 0.0 {
        for i in 1..inputs.len() {
            let before = if i == 1 { "s0".to_owned() } else { format!("m{}", i - 1) };
            let after = if i + 1 == inputs.len() { "out".to_owned() } else { format!("m{i}") };
            graph += &format!("[{before}][s{i}]acrossfade=d={cross}[{after}];");
        }
        graph.pop();
        seconds -= cross * (inputs.len() - 1) as f64;
    } else {
        let all: String = (0..inputs.len()).map(|i| format!("[s{i}]")).collect();
        graph += &format!("{all}concat=n={}:v=0:a=1[out]", inputs.len());
    }
    let extension = TO_SOUND[form.choice(1).min(5)];
    let mut after = vec!["-filter_complex".into(), graph, "-map".into(), "[out]".into()];
    after.extend(sound_codec(extension, first.sound()?, ""));
    Ok(Plan { after, seconds, extension: extension.into(), ..Default::default() })
}

/// Lo que un tipo de vídeo admite tal cual, sin volver a comprimir.
fn fits(extension: &str, about: &About) -> bool {
    let (videos, sounds): (&[&str], &[&str]) = match extension {
        "mkv" => return true,
        "webm" => (&["vp8", "vp9", "av1"], &["opus", "vorbis"]),
        "mp4" | "mov" => (&["h264", "hevc", "av1"], &["aac", "mp3"]),
        _ => return false,
    };
    let known = |stream: &Value, names: &[&str]| stream["codec_name"].as_str().is_some_and(|name| names.contains(&name));
    about.video().is_ok_and(|stream| known(stream, videos)) && about.streams("audio").all(|stream| known(stream, sounds))
}

fn video_plan(form: &Form, path: &Path, about: &About) -> Result<Plan, String> {
    if form.op == Op::ExtractAudio {
        let stream = about.sound()?;
        let codec = stream["codec_name"].as_str().unwrap_or("");
        let choice = form.choice(0);
        // Tal cual está dentro del vídeo, en el tipo de archivo que le toca.
        let own = match codec {
            "aac" | "alac" => Some("m4a"),
            "mp3" | "opus" | "flac" => Some(codec),
            "vorbis" => Some("ogg"),
            _ => None,
        };
        let (extension, codec) = match own {
            Some(own) if choice == 0 => (own, words("-c:a copy")),
            _ => {
                let extension = TO_SOUND[choice.saturating_sub(1).min(5)];
                (extension, sound_codec(extension, stream, ""))
            }
        };
        let after = [words("-map 0:a:0 -vn"), codec].concat();
        return Ok(Plan { after, seconds: about.seconds, extension: extension.into(), ..Default::default() });
    }
    let stream = about.video()?;
    let first_sound = about.sound().ok();
    let mut plan = Plan { seconds: about.seconds, ..Default::default() };
    plan.extension = same_or(path, &["mp4", "mov", "mkv", "webm", "m4v"], "mp4");
    let mut codec = None;
    let mut sound = None;
    match form.op {
        Op::VideoGif => {
            let (start, seconds) = (between(form, 0, 0.0, 1e6)?, between(form, 1, 0.1, 60.0)?);
            let (width, rate) = (form.whole(2, 16, 4000)?, form.whole(3, 1, 50)?);
            if start >= about.seconds {
                return Err(format!("{} {}", tr("The video lasts", "El vídeo dura"), stamp(about.seconds)));
            }
            plan.before = words(&format!("-ss {start} -t {seconds}"));
            plan.seconds = seconds.min(about.seconds - start);
            plan.extension = "gif".into();
            plan.after = vec!["-vf".into(), format!("fps={rate},scale={width}:-2:flags=lanczos,{GIF_COLORS}")];
            plan.after.push("-an".into());
            return Ok(plan);
        }
        Op::VideoFrames => {
            let every = between(form, 0, 0.01, 3600.0)?;
            let count = about.seconds / every;
            if count > 5000.0 {
                return Err(
                    tr("More than 5000 images; use more seconds", "Saldrían más de 5000 imágenes; usa más segundos").into()
                );
            }
            plan.extension = ["jpg", "png"][form.choice(1).min(1)].into();
            plan.folder = true;
            // La primera, y otra en cuanto pasa ese tiempo.
            let pick = format!("select='isnan(prev_selected_t)+gte(t-prev_selected_t,{})'", every - 0.001);
            plan.after = ["-map", "0:v:0", "-an", "-vf", &pick, "-fps_mode", "passthrough", "-q:v", "2"].map(String::from).into();
            return Ok(plan);
        }
        Op::VideoTrim => {
            let (from, to) = cut(form, about.seconds)?;
            plan.before = words(&format!("-ss {from} -t {}", to - from));
            plan.seconds = to - from;
            if form.choice(2) == 1 {
                let after = "-map 0:v:0 -map 0:a? -c copy -avoid_negative_ts make_zero";
                plan.after = words(after);
                return Ok(plan);
            }
            sound = Some(String::new());
        }
        Op::VideoCrop => {
            let (w, h) = size(stream);
            let [x, y, w, h] = pixels::area(form.text(0), &RgbaImage::new(w, h)).map_err(|e| {
                if form.text(0).is_empty() { tr("Drag over the image", "Arrastra sobre la imagen").into() } else { e }
            })?;
            if w < 16 || h < 16 {
                return Err(tr("The area is too small", "La zona es demasiado pequeña").into());
            }
            plan.after = vec!["-vf".into(), format!("crop={}:{}:{x}:{y}", w / 2 * 2, h / 2 * 2)];
        }
        Op::VideoResize => {
            let filter = if form.text(1).is_empty() {
                fit(["2160", "1440", "1080", "720", "480", "360"][form.choice(0).min(5)], "")
            } else {
                format!("scale={}:-2", form.whole(1, 16, 7680)? / 2 * 2)
            };
            plan.after = vec!["-vf".into(), filter];
        }
        Op::VideoCompress => {
            if plan.extension != "mkv" {
                plan.extension = "mp4".into();
            }
            let crf = [23, 28, 34][form.choice(0).min(2)];
            let how = match form.choice(1) {
                0 => format!("-c:v libx264 -preset slow -crf {crf}"),
                // Sin esta etiqueta, los equipos de Apple no lo abren.
                1 => format!("-c:v libx265 -crf {} -tag:v hvc1 -x265-params log-level=error", crf + 2),
                _ => format!("-c:v libsvtav1 -preset 7 -crf {}", crf + 9),
            };
            let most = ["", "1080", "720", "480"][form.choice(2).min(3)];
            plan.after = vec!["-vf".into(), if most.is_empty() { EVEN.into() } else { fit(most, "min") }];
            codec = Some(words(&format!("{how} -pix_fmt yuv420p")));
            sound = Some("-c:a aac -b:a 128k".into());
        }
        Op::VideoMute => {
            plan.extension = same_or(path, VIDEOS, "mp4");
            plan.after = words("-map 0:v:0 -an -c copy");
            return Ok(plan);
        }
        Op::VideoRotate => {
            plan.picture = ["transpose=clock", "transpose=cclock", "hflip,vflip", "hflip", "vflip"][form.choice(0).min(4)].into();
            plan.after = vec!["-vf".into(), format!("{},{EVEN}", plan.picture)];
        }
        Op::VideoSpeed => {
            let times = between(form, 0, 0.1, 20.0)?;
            plan.seconds /= times;
            let rate = per_second(&stream["avg_frame_rate"]).map(|rate| format!(",fps={rate:.3}")).unwrap_or_default();
            plan.after = vec!["-vf".into(), format!("setpts=(PTS-STARTPTS)/{times}{rate},{EVEN}")];
            if form.check(1) {
                sound = Some("-an".into());
            } else if first_sound.is_some() {
                plan.after.extend(["-af".into(), tempo(times)]);
                sound = Some(String::new());
            }
        }
        Op::VideoConvert => {
            plan.extension = TO_VIDEO[form.choice(0).min(4)].into();
            if fits(&plan.extension, about) {
                plan.after = words("-map 0:v:0 -map 0:a? -c copy");
                if plan.extension == "mp4" && stream["codec_name"] == "hevc" {
                    plan.after.extend(words("-tag:v hvc1"));
                }
                return Ok(plan);
            }
            plan.after = vec!["-vf".into(), EVEN.into()];
            sound = Some(String::new());
        }
        _ => return Ok(plan),
    }
    if plan.after.is_empty() {
        plan.after = vec!["-vf".into(), EVEN.into()];
    }
    plan.after.extend(words("-map 0:v:0 -map 0:a?"));
    plan.after.extend(codec.unwrap_or_else(|| video_codec(&plan.extension)));
    // Si no se toca, el sonido se copia; pero no todo cabe en un tipo de archivo distinto.
    let same = plan.extension == extension_of(path);
    plan.after.extend(match (sound, first_sound) {
        (Some(how), _) if !how.is_empty() => words(&how),
        (None, _) if same => words("-c:a copy"),
        (_, Some(stream)) => sound_codec(&plan.extension, stream, ""),
        _ => Vec::new(),
    });
    Ok(plan)
}

/// El lado corto a esa medida, en vertical o en horizontal. Con `min`, sin agrandar.
fn fit(side: &str, limit: &str) -> String {
    let size = |own: &str| if limit.is_empty() { side.to_owned() } else { format!("trunc(min({side},{own})/2)*2") };
    format!("scale='if(gt(iw,ih),-2,{})':'if(gt(iw,ih),{},-2)'", size("iw"), size("ih"))
}

/// Como se ve, ya girado si el móvil lo grabó de lado.
fn size(stream: &Value) -> (u32, u32) {
    let (w, h) = (number(&stream["width"]) as u32, number(&stream["height"]) as u32);
    let turn =
        stream["side_data_list"].as_array().into_iter().flatten().map(|data| number(&data["rotation"])).find(|n| *n != 0.0);
    if turn.is_some_and(|turn| turn.abs() % 180.0 == 90.0) { (h, w) } else { (w, h) }
}

/// Crea el archivo. Las imágenes sueltas van numeradas dentro de la carpeta `to`.
pub fn make(plan: &Plan, inputs: &[PathBuf], to: &Path, stop: &AtomicBool) -> Result<(), String> {
    PROGRESS.store(0, Relaxed);
    let mut command = ffmpeg("error");
    command.args(["-progress", "pipe:1"]);
    inputs.iter().for_each(|path| input(&mut command, &plan.before, path));
    command.args(&plan.after);
    if plan.folder {
        // Un nombre de carpeta con «%» confundiría a ffmpeg.
        command.current_dir(to).arg(format!("%04d.{}", plan.extension));
    } else {
        command.arg(to);
    }
    let done = execute(&mut command, stop, Some(plan.seconds));
    PROGRESS.store(0, Relaxed);
    done.map(drop)
}

/// Para oírlo tal como quedará.
pub fn listen(plan: &Plan, path: &Path) -> Command {
    let mut play = command("ffplay");
    play.args(["-nodisp", "-autoexit", "-v", "error", "-vn", "-protocol_whitelist", "file"]).args(&plan.before);
    if !plan.sound.is_empty() {
        play.args(["-af", &plan.sound]);
    }
    play.arg("-i").arg(path);
    play
}

/// Un fotograma como los escribe ffmpeg en PPM: `P6`, ancho, alto, 255 y los colores.
pub fn frame(from: &mut impl BufRead) -> Option<RgbaImage> {
    let mut words = Vec::new();
    while words.len() < 4 {
        let mut line = String::new();
        if from.read_line(&mut line).ok()? == 0 {
            return None;
        }
        words.extend(line.split_whitespace().map(String::from));
    }
    let (w, h): (u32, u32) = (words[1].parse().ok()?, words[2].parse().ok()?);
    if words[0] != "P6" || words[3] != "255" || w > 16_384 || h > 16_384 {
        return None;
    }
    let mut rgb = vec![0; w as usize * h as usize * 3];
    from.read_exact(&mut rgb).ok()?;
    RgbaImage::from_raw(w, h, rgb.as_chunks::<3>().0.iter().flat_map(|[r, g, b]| [*r, *g, *b, 255]).collect())
}

/// Cómo se ve el vídeo en ese segundo.
fn still(path: &Path, at: f64, filter: &str) -> Result<RgbaImage, String> {
    let mut shot = ffmpeg("error");
    input(&mut shot, &words(&format!("-ss {at}")), path);
    shot.args(["-map", "0:v:0", "-frames:v", "1"]);
    if !filter.is_empty() {
        shot.args(["-vf", filter]);
    }
    shot.args(["-pix_fmt", "rgb24", "-f", "image2pipe", "-c:v", "ppm", "pipe:1"]);
    let (out, _) = execute(&mut shot, &AtomicBool::new(false), None)?;
    frame(&mut &out[..]).ok_or_else(|| tr("There is no image at that point", "No hay imagen en ese punto").into())
}

/// Un dibujo de todo el sonido.
fn drawn(path: &Path, plan: &Plan, filter: &str) -> Result<RgbaImage, String> {
    let mut draw = ffmpeg("error");
    input(&mut draw, &plan.before, path);
    let sound = if plan.sound.is_empty() { "anull" } else { &plan.sound };
    draw.args(["-filter_complex", &format!("[0:a:0]{sound},{filter}[out]"), "-map", "[out]"]);
    draw.args(["-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "pipe:1"]);
    let (out, _) = execute(&mut draw, &AtomicBool::new(false), None)?;
    let image = image::load_from_memory(&out).map_err(|_| tr("There is no sound left", "No queda ningún sonido"))?;
    Ok(image.to_rgba8())
}

fn waves(width: usize, height: usize, color: &str) -> String {
    format!("aformat=channel_layouts=mono,showwavespic=s={width}x{height}:scale=sqrt:colors=0x{color}")
}

/// Lo que se enseña mientras se eligen los ajustes, y lo que mide de verdad: puntos, o segundos si es sonido.
pub fn look(form: &Form, path: &Path, plan: &Plan, second: usize) -> Result<(RgbaImage, f64, (f32, f32)), String> {
    let about = About::of(path)?;
    if form.op.panel() == Panel::Audio || form.op == Op::ExtractAudio {
        // Para elegir un trozo hace falta verlo entero.
        let whole = Plan::default();
        let plan = if form.op == Op::AudioTrim { &whole } else { plan };
        let picture = drawn(path, plan, &waves(1000, 220, "5FB36B"))?;
        return Ok((picture, about.seconds, (about.seconds as f32, 0.0)));
    }
    let last = (about.seconds - 0.2).max(0.0);
    let picture = still(path, (second as f64).min(last), &plan.picture).or_else(|_| still(path, 0.0, &plan.picture))?;
    let size = (picture.width() as f32, picture.height() as f32);
    Ok((picture, about.seconds, size))
}

/// Las que no crean un audio o un vídeo: datos o imágenes.
pub fn run(form: &Form, inputs: &[PathBuf]) -> Result<Answer, String> {
    let path = inputs.first().ok_or("")?;
    let picture = |image: RgbaImage| Ok(Answer::Files(vec![("a.png".into(), draw::png(&image)?)], image));
    match form.op {
        Op::AudioInspect | Op::VideoInspect => inspect(path),
        Op::Waveform => {
            let [r, g, b] = form.color(2)?;
            let (w, h) = (form.whole(0, 16, 8000)?, form.whole(1, 16, 4000)?);
            let wave = drawn(path, &Plan::default(), &waves(w, h, &format!("{r:02X}{g:02X}{b:02X}")))?;
            if form.check(4) {
                return picture(wave);
            }
            let [r, g, b] = form.color(3)?;
            let mut image = RgbaImage::from_pixel(wave.width(), wave.height(), Rgba([r, g, b, 255]));
            pixels::over(&mut image, &wave, 0, 0);
            picture(image)
        }
        Op::Spectrogram => {
            let (w, h) = (form.whole(0, 64, 4000)?, form.whole(1, 64, 2000)?);
            let color = ["intensity", "viridis", "magma", "green"][form.choice(2).min(3)];
            let scale = if form.check(3) { "log" } else { "lin" };
            let filter = format!("showspectrumpic=s={w}x{h}:mode=combined:color={color}:fscale={scale}:legend=1");
            picture(drawn(path, &Plan::default(), &filter)?)
        }
        _ => {
            let about = About::of(path)?;
            about.video()?;
            let (across, down) = (form.whole(0, 1, 12)? as u32, form.whole(1, 1, 20)? as u32);
            let width = form.whole(2, 40, 1000)? as u32;
            let count = across * down;
            let shot = |i: usize| {
                // En mitad de cada tramo: el primero y el último instante suelen ser negros.
                let at = about.seconds * (i as f64 + 0.5) / f64::from(count);
                still(path, at, &format!("scale={width}:-2"))
            };
            let shots = crate::render::spread(count as usize, || Ok(()), |(), i| shot(i))?;
            let (height, gap) = (shots[0].height(), 6);
            let mut sheet =
                RgbaImage::from_pixel(across * (width + gap) + gap, down * (height + gap) + gap, Rgba([20, 26, 21, 255]));
            for (i, shot) in shots.iter().enumerate() {
                let (x, y) = (i as u32 % across * (width + gap) + gap, i as u32 / across * (height + gap) + gap);
                pixels::over(&mut sheet, shot, x.into(), y.into());
            }
            picture(sheet)
        }
    }
}

fn inspect(path: &Path) -> Result<Answer, String> {
    let about = About::of(path)?;
    let mut out = Rows::default();
    let format = &about.json["format"];
    let text = |value: &Value| value.as_str().unwrap_or("?").to_owned();
    let codec = |stream: &Value| match stream["codec_name"].as_str().unwrap_or("?") {
        "h264" => "H.264".to_owned(),
        "hevc" => "H.265".into(),
        name => name.to_uppercase(),
    };
    let speed = |value: &Value| Some(number(value)).filter(|n| *n > 0.0).map(|n| format!("{:.0} kbit/s", n / 1000.0));
    out.text(tr("Duration", "Duración"), stamp(about.seconds));
    out.text(tr("Size", "Tamaño"), files::size(number(&format["size"]) as u64));
    out.text(tr("Kind of file", "Tipo de archivo"), text(&format["format_long_name"]));
    if let Some(speed) = speed(&format["bit_rate"]) {
        out.text(tr("Data per second", "Datos por segundo"), speed);
    }
    for stream in about.streams("video") {
        let (w, h) = size(stream);
        let mut parts = vec![format!("{w} × {h}"), codec(stream)];
        if is_cover(stream) {
            out.text(tr("Cover", "Portada"), parts.join(" · "));
            continue;
        }
        parts.extend(per_second(&stream["avg_frame_rate"]).map(|rate| {
            format!("{} {}", crate::calc::show((rate * 100.0).round() / 100.0), tr("images per second", "imágenes por segundo"))
        }));
        parts.extend(speed(&stream["bit_rate"]));
        if matches!(stream["color_transfer"].as_str(), Some("smpte2084" | "arib-std-b67")) {
            parts.push("HDR".into());
        }
        out.text(tr("Video", "Vídeo"), parts.join(" · "));
    }
    for stream in about.streams("audio") {
        let channels = match number(&stream["channels"]) as u32 {
            1 => tr("mono", "mono").into(),
            2 => tr("stereo", "estéreo").into(),
            n => format!("{n} {}", tr("channels", "canales")),
        };
        let rate = format!("{} kHz", crate::calc::show(number(&stream["sample_rate"]) / 1000.0));
        let mut parts = vec![codec(stream), channels, rate];
        parts.extend(speed(&stream["bit_rate"]));
        parts.extend(stream["tags"]["language"].as_str().filter(|name| *name != "und").map(String::from));
        out.text(tr("Sound", "Sonido"), parts.join(" · "));
    }
    let subtitles = about.streams("subtitle").count();
    if subtitles > 0 {
        out.text(tr("Subtitles", "Subtítulos"), subtitles.to_string());
    }
    // Título, autor… y dónde se grabó, si lo dice.
    for (name, value) in format["tags"].as_object().into_iter().flatten() {
        if !matches!(name.as_str(), "major_brand" | "minor_version" | "compatible_brands" | "encoder") {
            out.text(name, text(value));
        }
    }
    out.done()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::defaults;
    use std::sync::OnceLock;

    /// Seis segundos: rojo tres y azul tres, con un tono de 440 Hz a la izquierda y 880 a la derecha. Y solo su sonido.
    fn samples() -> &'static [PathBuf; 3] {
        static MADE: OnceLock<[PathBuf; 3]> = OnceLock::new();
        MADE.get_or_init(|| {
            // Siempre la misma, para no ir dejando una por cada vez.
            let folder = std::env::temp_dir().join("naica-media-tests");
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            let all = ["á 100% v.mp4", "s.wav", "c.mp3"].map(|name| folder.join(name));
            let run = |args: &str, path: &Path| {
                let status = ffmpeg("error").args(args.split('|')).arg(path).status().expect("las pruebas necesitan ffmpeg");
                assert!(status.success(), "{args}");
            };
            run("-f|lavfi|-i|color=red:s=320x240:r=25:d=3[a];color=blue:s=320x240:r=25:d=3[b];[a][b]concat|-f|lavfi|-i|sine=440:d=6:r=48000[a];sine=880:d=6:r=48000[b];[a][b]join|-c:v|libx264|-pix_fmt|yuv420p|-c:a|aac|-metadata|title=Prueba ñ", &all[0]);
            run("-f|lavfi|-i|sine=440:d=2:r=44100[a];anullsrc=r=44100:cl=mono,atrim=0:2[b];sine=440:d=2:r=44100[c];[a][b][c]concat=n=3:v=0:a=1", &all[1]);
            run("-f|lavfi|-i|sine=440:d=4:r=44100|-f|lavfi|-i|color=green:s=90x90:d=1:r=1|-map|0:a|-map|1:v|-c:v|mjpeg|-disposition:v|attached_pic|-metadata|artist=Naica", &all[2]);
            all
        })
    }

    fn go(op: Op, inputs: &[PathBuf], changes: &[(usize, &str)]) -> Result<(PathBuf, About), String> {
        let mut values = defaults(op);
        changes.iter().for_each(|(i, value)| values[*i] = (*value).into());
        let stop = AtomicBool::new(false);
        let plan = plan(&Form { op, values: &values }, inputs, &stop)?;
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("out-{}.{}", NEXT.fetch_add(1, Relaxed), plan.extension);
        let to = samples()[0].with_file_name(name);
        if plan.folder {
            std::fs::create_dir(&to).unwrap();
        }
        make(&plan, inputs, &to, &stop).map_err(|e| format!("{op:?} {changes:?}: {e}"))?;
        let about = if plan.folder { About { json: Value::Null, seconds: 0.0 } } else { About::of(&to)? };
        if !plan.folder && op != Op::AudioSilence {
            assert!((about.seconds - plan.seconds).abs() < 0.35, "{op:?} {changes:?}: {} y no {}", about.seconds, plan.seconds);
        }
        Ok((to, about))
    }

    /// Las muestras de un lado, a 8 kHz.
    fn heard(path: &Path, side: &str) -> Vec<f64> {
        let mut read = ffmpeg("error");
        input(&mut read, &[], path);
        read.args(["-af", &format!("aformat=channel_layouts=stereo,pan=mono|c0={side},aresample=8000"), "-f", "s16le", "-"]);
        let (out, _) = execute(&mut read, &AtomicBool::new(false), None).unwrap();
        out.as_chunks::<2>().0.iter().map(|pair| f64::from(i16::from_le_bytes(*pair)) / 32768.0).collect()
    }

    /// La nota de un tono, contando las veces que cruza el cero.
    fn note(path: &Path, side: &str) -> f64 {
        let all = heard(path, side);
        let all = &all[all.len() / 10..all.len() / 4];
        all.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f64 / (all.len() as f64 / 8000.0)
    }

    fn loud(samples: &[f64]) -> f64 {
        (samples.iter().map(|n| n * n).sum::<f64>() / samples.len() as f64).sqrt()
    }

    fn near(a: f64, b: f64, by: f64) -> bool {
        (a - b).abs() <= by
    }

    #[test]
    fn times_are_read_and_written() {
        for (text, seconds) in [("83.5", 83.5), ("1:23,5", 83.5), ("1:02:03", 3723.0), ("0", 0.0)] {
            assert_eq!(moment(text), Some(seconds), "{text}");
            assert_eq!(moment(&stamp(seconds)), Some(seconds), "{text}");
        }
        for bad in ["", "a", "-1", "1:75", "1:2:3:4", "inf", "nan"] {
            assert_eq!(moment(bad), None, "{bad}");
        }
        assert_eq!([stamp(59.999), stamp(3.25)], ["1:00", "0:03.25"]);
    }

    #[test]
    fn sound_changes_as_asked() {
        let [_, wav, mp3] = samples();
        let one = |op, path: &PathBuf, changes: &[(usize, &str)]| go(op, std::slice::from_ref(path), changes).unwrap();
        let (path, about) = one(Op::AudioSpeed, mp3, &[(0, "2")]);
        assert!(near(note(&path, "c0"), 880.0, 12.0) && near(about.seconds, 2.0, 0.1));
        // La portada sigue ahí, y el autor también.
        assert!(about.streams("video").next().is_some_and(is_cover));
        assert_eq!(about.json["format"]["tags"]["artist"], "Naica");
        for times in ["0.25", "1.5", "4"] {
            let (path, about) = one(Op::AudioTempo, mp3, &[(0, times)]);
            assert!(near(note(&path, "c0"), 440.0, 12.0), "{times}: {}", note(&path, "c0"));
            assert!(near(about.seconds, 4.0 / times.parse::<f64>().unwrap(), 0.2), "{times}");
        }
        let (path, about) = one(Op::AudioPitch, mp3, &[(0, "12")]);
        assert!(near(note(&path, "c0"), 880.0, 15.0) && near(about.seconds, 4.0, 0.15));
        let (path, about) = one(Op::AudioSilence, wav, &[]);
        assert!(about.seconds > 3.8 && about.seconds < 5.1, "{}", about.seconds);
        assert_eq!(path.extension().unwrap(), "wav");
        let (path, _) = one(Op::AudioTrim, wav, &[(0, "1.5"), (1, "0:03")]);
        let all = heard(&path, "c0");
        assert!(near(all.len() as f64 / 8000.0, 1.5, 0.02) && loud(&all[..3000]) > 0.05 && loud(&all[5000..]) < 0.001);
        let (path, _) = one(Op::AudioFade, mp3, &[(0, "1"), (1, "1")]);
        let all = heard(&path, "c0");
        assert!(
            loud(&all[..800]) < loud(&all[16000..16800]) / 4.0 && loud(&all[all.len() - 800..]) < loud(&all[16000..16800]) / 4.0
        );
        let before = loud(&heard(mp3, "c0"));
        let (path, _) = one(Op::AudioVolume, mp3, &[(0, "-6")]);
        assert!(near(loud(&heard(&path, "c0")) / before, 0.5, 0.03));
        let (path, _) = one(Op::AudioVolume, mp3, &[(0, "30")]);
        assert!(heard(&path, "c0").iter().all(|n| n.abs() < 1.0));
        assert!(go(Op::AudioTrim, std::slice::from_ref(wav), &[(0, "9")]).is_err());
    }

    #[test]
    fn volume_reaches_the_target() {
        let (path, _) = go(Op::AudioNormalize, &samples()[2..], &[(0, "1")]).unwrap();
        let after = loudness(&path, "I=-16:TP=-1.5:LRA=11", &AtomicBool::new(false)).unwrap();
        let measured: f64 = after.split("measured_I=").nth(1).unwrap().split(':').next().unwrap().parse().unwrap();
        assert!(near(measured, -16.0, 1.0), "{measured}");
    }

    #[test]
    fn channels_and_formats() {
        let [video, wav, mp3] = samples();
        for (side, expected) in [("1", 440.0), ("2", 880.0)] {
            let (path, _) = go(Op::ExtractAudio, std::slice::from_ref(video), &[(0, "6")]).unwrap();
            assert_eq!(path.extension().unwrap(), "wav");
            let (path, about) = go(Op::AudioMono, &[path], &[(0, side)]).unwrap();
            assert!(near(note(&path, "c0"), expected, 12.0), "{side}");
            assert_eq!(about.sound().unwrap()["channels"], 1);
        }
        for (i, codec) in ["mp3", "aac", "vorbis", "opus", "flac", "pcm_s16le"].iter().enumerate() {
            let (_, about) = go(Op::AudioConvert, std::slice::from_ref(mp3), &[(0, &i.to_string())]).unwrap();
            assert_eq!(about.sound().unwrap()["codec_name"], *codec);
            assert_eq!(about.streams("video").count(), usize::from(matches!(*codec, "mp3" | "aac" | "flac")), "{codec}");
        }
        let (path, about) = go(Op::ExtractAudio, std::slice::from_ref(video), &[]).unwrap();
        assert_eq!(
            (path.extension().unwrap().to_str(), &about.sound().unwrap()["codec_name"]),
            (Some("m4a"), &Value::from("aac"))
        );
        // Tal cual: los mismos bytes por segundo que dentro del vídeo.
        let rate = |about: &About| number(&about.sound().unwrap()["bit_rate"]);
        assert!(near(rate(&about), rate(&About::of(video).unwrap()), 1.0));
        let both = [wav.clone(), mp3.clone()];
        assert!(near(go(Op::AudioJoin, &both, &[]).unwrap().1.seconds, 10.0, 0.2));
        assert!(near(go(Op::AudioJoin, &both, &[(0, "1")]).unwrap().1.seconds, 9.0, 0.2));
        assert!(near(go(Op::AudioJoin, &[both.clone(), both].concat(), &[(0, "1")]).unwrap().1.seconds, 17.0, 0.3));
        assert!(go(Op::AudioJoin, std::slice::from_ref(wav), &[]).is_err());
    }

    fn color(path: &Path, at: f64) -> [u8; 3] {
        let image = still(path, at, "").unwrap();
        let [r, g, b, _] = image.get_pixel(image.width() / 2, image.height() / 2).0;
        [r, g, b].map(|n| if n > 128 { 1 } else { 0 })
    }

    #[test]
    fn video_changes_as_asked() {
        let video = &samples()[..1];
        let dims = |about: &About| size(about.video().unwrap());
        let (path, about) = go(Op::VideoTrim, video, &[(0, "2"), (1, "5")]).unwrap();
        assert_eq!((color(&path, 0.5), color(&path, 1.5), about.streams("audio").count()), ([1, 0, 0], [0, 0, 1], 1));
        assert!(go(Op::VideoTrim, video, &[(1, "3"), (2, "1")]).is_ok());
        assert_eq!(dims(&go(Op::VideoCrop, video, &[(0, "10, 20, 101, 51")]).unwrap().1), (100, 50));
        assert!(go(Op::VideoCrop, video, &[]).is_err() && go(Op::VideoCrop, video, &[(0, "900,0,50,50")]).is_err());
        assert_eq!(dims(&go(Op::VideoResize, video, &[(0, "5")]).unwrap().1), (480, 360));
        assert_eq!(dims(&go(Op::VideoResize, video, &[(1, "161")]).unwrap().1), (160, 120));
        let (tall, about) = go(Op::VideoRotate, video, &[]).unwrap();
        assert_eq!(dims(&about), (240, 320));
        // En vertical, 480p es el ancho; y al comprimir no se agranda.
        assert_eq!(dims(&go(Op::VideoResize, std::slice::from_ref(&tall), &[(0, "4")]).unwrap().1), (480, 640));
        assert_eq!(dims(&go(Op::VideoCompress, &[tall], &[(2, "3")]).unwrap().1), (240, 320));
        let (path, about) = go(Op::VideoSpeed, video, &[(0, "2")]).unwrap();
        assert!(near(note(&path, "c0"), 440.0, 12.0) && near(about.seconds, 3.0, 0.15));
        assert_eq!(about.video().unwrap()["avg_frame_rate"], "25/1");
        assert_eq!(go(Op::VideoSpeed, video, &[(0, "3"), (1, "1")]).unwrap().1.streams("audio").count(), 0);
        let (quiet, about) = go(Op::VideoMute, video, &[]).unwrap();
        assert_eq!((about.streams("audio").count(), &about.video().unwrap()["codec_name"]), (0, &Value::from("h264")));
        // Sin sonido, todo lo demás sigue funcionando.
        assert!(go(Op::VideoSpeed, std::slice::from_ref(&quiet), &[]).is_ok());
        assert!(go(Op::ExtractAudio, &[quiet], &[]).is_err());
        let (path, _) = go(Op::VideoFrames, video, &[]).unwrap();
        assert_eq!(std::fs::read_dir(&path).unwrap().count(), 6);
        assert!(path.join("0001.jpg").is_file());
        let (path, _) = go(Op::VideoGif, video, &[(0, "2"), (1, "2"), (2, "100")]).unwrap();
        assert_eq!(infer::get_from_path(&path).unwrap().unwrap().extension(), "gif");
        assert!(go(Op::VideoGif, video, &[(0, "99")]).is_err());
    }

    #[test]
    fn video_goes_to_every_format() {
        let video = &samples()[..1];
        for (i, codec) in ["h264", "vp9", "h264", "h264", "mpeg4"].iter().enumerate() {
            let (path, about) = go(Op::VideoConvert, video, &[(0, &i.to_string())]).unwrap();
            assert_eq!(about.video().unwrap()["codec_name"], *codec);
            assert_eq!((about.streams("audio").count(), color(&path, 4.0)), (1, [0, 0, 1]), "{codec}");
            // Y de cada uno se puede volver, y cambiarlo.
            let (_, about) = go(Op::VideoConvert, std::slice::from_ref(&path), &[]).unwrap();
            assert_eq!(about.video().unwrap()["codec_name"], if i == 1 { "vp9" } else { "h264" }.replace("vp9", "h264"));
            assert!(go(Op::VideoRotate, &[path], &[]).is_ok(), "{codec}");
        }
        for (how, codec) in [("0", "h264"), ("1", "hevc"), ("2", "av1")] {
            let (_, about) = go(Op::VideoCompress, video, &[(1, how)]).unwrap();
            assert_eq!(about.video().unwrap()["codec_name"], codec);
        }
    }

    #[test]
    fn data_and_pictures() {
        let [video, wav, mp3] = samples();
        let run = |op, path: &PathBuf, changes: &[(usize, &str)]| {
            let mut values = defaults(op);
            changes.iter().for_each(|(i, value)| values[*i] = (*value).into());
            super::run(&Form { op, values: &values }, std::slice::from_ref(path))
        };
        let rows = crate::forms::tests::text(&run(Op::VideoInspect, video, &[]).unwrap());
        for part in ["0:06", "320 × 240", "25", "stereo", "48 kHz", "Prueba ñ"] {
            assert!(rows.contains(part), "{part}\n{rows}");
        }
        assert!(crate::forms::tests::text(&run(Op::AudioInspect, mp3, &[]).unwrap()).contains("Cover"));
        let image = |answer| if let Answer::Files(_, image) = answer { image } else { panic!() };
        let wave = image(run(Op::Waveform, wav, &[(0, "600"), (1, "100"), (2, "#FF0000"), (3, "#FFFFFF")]).unwrap());
        // El silencio de en medio queda en una línea.
        assert_eq!((wave.dimensions(), wave.get_pixel(300, 35).0), ((600, 100), [255; 4]));
        assert!(wave.get_pixel(100, 45).0[1] < 100, "{:?}", wave.get_pixel(100, 45));
        assert!(image(run(Op::Spectrogram, wav, &[]).unwrap()).width() >= 1200);
        let sheet = image(run(Op::Thumbnails, video, &[(0, "2"), (1, "1"), (2, "100")]).unwrap());
        assert_eq!(sheet.width(), 2 * 106 + 6);
        assert!(sheet.get_pixel(50, 40).0[0] > 200 && sheet.get_pixel(160, 40).0[2] > 200);
        assert!(run(Op::Thumbnails, wav, &[]).is_err());
    }

    /// Nada que se pueda escribir en un campo debe llegar a ffmpeg como otra orden, ni tirar la ventana.
    #[test]
    fn odd_values_are_refused() {
        let [video, _, mp3] = samples();
        for tool in crate::tools::TOOLS.iter().filter(|tool| tool.op.opens_media() && tool.op != Op::AudioNormalize) {
            let path = if tool.op.panel() == Panel::Audio && tool.op != Op::ExtractAudio { mp3 } else { video };
            for odd in ["", "-1", "ñ", "1e300", "0", "1,volume=3", "'; malo"] {
                let values = vec![odd.to_owned(); defaults(tool.op).len()];
                let form = Form { op: tool.op, values: &values };
                if let Ok(plan) = plan(&form, &[path.clone(), path.clone()], &AtomicBool::new(false)) {
                    let all = format!("{:?}", plan);
                    assert!(!all.contains("volume=3") && !all.contains("malo") && plan.seconds.is_finite(), "{all}");
                }
            }
        }
        assert!(About::of(Path::new("/no/existe.mp4")).is_err());
    }
}
