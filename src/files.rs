//! Trabajos con archivos. Nunca se cambia un original: cada resultado va a un archivo o carpeta nuevos.
use crate::forms::{Answer, Form};
use crate::lang::tr;
use crate::tools::{self, Kind, Op, Options};
use crate::{barcode, crypt, design, draw, images, media, office, pdf, press, studio, text};
use sha1::{Digest, Sha1};
use sha2::{Sha256, Sha384, Sha512};
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

pub struct Line {
    pub ok: bool,
    pub text: String,
    /// Lo que se ha creado.
    pub saved: Option<PathBuf>,
}

type Report<'a> = &'a dyn Fn(Line);

pub fn name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// Para elegir un archivo de esas extensiones; ninguna, cualquiera.
pub fn dialog(extensions: &[&str]) -> rfd::FileDialog {
    if extensions.is_empty() {
        return rfd::FileDialog::new();
    }
    // GNOME distingue mayúsculas, y muchas cámaras escriben `.JPG`.
    let all: Vec<String> = extensions.iter().flat_map(|e| [(*e).to_owned(), e.to_uppercase()]).collect();
    rfd::FileDialog::new().add_filter(extensions.join(", "), &all)
}

fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

pub fn size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{:.1} KB", bytes as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1} MB", bytes as f64 / 1e6),
        _ => format!("{:.2} GB", bytes as f64 / 1e9),
    }
}

/// Prueba `nombre`, `nombre (2)`, `nombre (3)`… hasta que `create` no encuentre uno ocupado.
pub fn fresh<T>(
    folder: &Path,
    stem: &str,
    extension: &str,
    create: impl Fn(&Path) -> io::Result<T>,
) -> Result<(T, PathBuf), String> {
    for n in 1.. {
        let number = if n == 1 { String::new() } else { format!(" ({n})") };
        let path = folder.join(format!("{stem}{number}{extension}"));
        match create(&path) {
            Ok(made) => return Ok((made, path)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    unreachable!()
}

pub fn save(folder: &Path, stem: &str, extension: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let (mut file, path) = fresh(folder, stem, extension, |path| File::create_new(path))?;
    finish(file.write_all(bytes), &path)?;
    Ok(path)
}

/// No deja a medias un archivo que ha fallado, por ejemplo con el disco lleno.
fn finish(result: io::Result<()>, path: &Path) -> Result<(), String> {
    result.map_err(|e| {
        let _ = fs::remove_file(path);
        e.to_string()
    })
}

fn folder_for<'a>(input: &'a Path, o: &'a Options) -> &'a Path {
    o.folder.as_deref().or(input.parent()).unwrap_or(Path::new("."))
}

fn saved(path: PathBuf, detail: &str) -> Line {
    Line { ok: true, text: format!("{} · {detail}", name(&path)), saved: Some(path) }
}

pub fn run(op: Op, inputs: &[PathBuf], o: &Options, stop: &AtomicBool, report: Report) {
    let whole = match op {
        Op::Merge | Op::Interleave => Some(pages(op, inputs, o, report)),
        Op::ZipCreate => Some(zip(inputs, o, stop, report)),
        Op::Duplicates => Some(duplicates(inputs, stop, report)),
        Op::Rename => Some(rename(inputs, o, stop, report)),
        Op::Compare => Some(compare(inputs, report)),
        Op::FolderSizes | Op::FolderTypes => Some(folders(op, inputs, report)),
        Op::AudioJoin => Some(media(op, inputs, o, stop, report)),
        _ if op.uses_all() => Some(picture(op, inputs, o, report)),
        _ => None,
    };
    if let Some(result) = whole {
        if let Err(text) = result {
            report(Line { ok: false, text, saved: None });
        }
        return;
    }
    let mut o = o.clone();
    for input in inputs {
        if stop.load(Relaxed) {
            return;
        }
        // Un archivo que falla no detiene a los demás.
        match one(op, input, &o, stop, report) {
            // La numeración de un expediente sigue de un archivo al siguiente.
            Ok(()) if op == Op::PdfBates => {
                let next = pdf::load(input).ok().and_then(|doc| press::after_bates(&o.form, doc.get_pages().len()));
                if let (Some(next), Some(first)) = (next, o.form.get_mut(1)) {
                    *first = next.to_string();
                }
            }
            Ok(()) => {}
            Err(e) => report(Line { ok: false, text: format!("{}: {e}", name(input)), saved: None }),
        }
    }
}

fn one(op: Op, input: &Path, o: &Options, stop: &AtomicBool, report: Report) -> Result<(), String> {
    let read = || fs::read(input).map_err(|e| e.to_string());
    let info = |text: String| report(Line { ok: true, text, saved: None });
    match op {
        Op::Convert | Op::Modern => {
            let bytes = read()?;
            let Some(new) = images::convert(&bytes, o)? else {
                info(format!(
                    "{}: {}",
                    name(input),
                    tr("already small, nothing to save", "ya pesa poco, no hace falta guardarla")
                ));
                return Ok(());
            };
            let mut detail = format!(
                "{} × {} · {} {} {}",
                new.width,
                new.height,
                size(bytes.len() as u64),
                tr("to", "a"),
                size(new.bytes.len() as u64)
            );
            if new.still {
                detail += tr(" · first frame only", " · solo el primer fotograma");
            }
            report(saved(save(folder_for(input, o), &stem(input), &format!(".{}", new.extension), &new.bytes)?, &detail));
        }
        Op::ViewMetadata => info(format!("{}\n{}", name(input), images::describe(&read()?)?)),
        Op::StripMetadata => {
            let bytes = read()?;
            let clean = images::strip(&bytes)?;
            let extension = input.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
            let path = save(folder_for(input, o), &format!("{}-{}", stem(input), tr("clean", "limpia")), &extension, &clean)?;
            report(saved(path, &format!("{} {}", size(bytes.len().saturating_sub(clean.len()) as u64), tr("removed", "menos"))));
        }
        Op::Count => info(format!("{}: {} {}", name(input), pdf::load(input)?.get_pages().len(), tr("pages", "páginas"))),
        Op::QrScan => info(format!("{}\n{}", name(input), barcode::scan(&read()?)?)),
        Op::EncryptFile | Op::DecryptFile => encrypted(op, input, o, stop, report)?,
        Op::FontInspect => info(format!("{}\n{}", name(input), design::font(&read()?)?)),
        Op::WordToPdf | Op::SlidesToPdf | Op::SheetToPdf | Op::HtmlToPdf => {
            let bytes = if op == Op::HtmlToPdf { office::print(input, stop)? } else { office::convert(input, stop)? };
            let count = press::open(&bytes)?.get_pages().len();
            let path = save(folder_for(input, o), &stem(input), ".pdf", &bytes)?;
            let pages = if count == 1 { tr("page", "página") } else { tr("pages", "páginas") };
            report(saved(path, &format!("{count} {pages} · {}", size(bytes.len() as u64))));
        }
        Op::SvgToPng => {
            let width = Form { op, values: &o.form }.whole(0, 1, 16_000)? as u32;
            let svg = String::from_utf8(read()?).map_err(|_| tr("This is not UTF-8 text", "Esto no es texto UTF-8"))?;
            let image = draw::to_width(&svg, width)?;
            let path = save(folder_for(input, o), &stem(input), ".png", &draw::png(&image)?)?;
            report(saved(path, &format!("{} × {}", image.width(), image.height())));
        }
        _ if op.opens_media() => media(op, &[input.into()], o, stop, report)?,
        _ if op.kind() == Kind::Picture || op.opens_pdf() => picture(op, &[input.into()], o, report)?,
        Op::InspectFile => info(inspect(input)?),
        Op::Hex => info(hex(input, o)?),
        Op::FileHash => hash(input, &o.expected, stop, report)?,
        Op::ZipList | Op::ZipExtract => unzip(op, input, o, stop, report)?,
        _ => pages(op, &[input.into()], o, report)?,
    }
    Ok(())
}

/// Guarda lo que se ve en la mesa de trabajo, a tamaño completo.
fn picture(op: Op, inputs: &[PathBuf], o: &Options, report: Report) -> Result<(), String> {
    let form = Form { op, values: &o.form };
    let input = &inputs[0];
    let (answer, opened) = if op.opens_pdf() {
        (press::run(&form, &press::gather(inputs)?, false)?, None)
    } else if op.opens_media() {
        (media::run(&form, inputs)?, None)
    } else {
        let mut sources = studio::gather(&form, inputs)?;
        (studio::run(&form, &sources)?, Some(sources.swap_remove(0).opened))
    };
    let folder = folder_for(input, o);
    let named = format!("{}-{}", stem(input), text::slug(tools::name(op)));
    match answer {
        Answer::Image(image) => {
            let Some(opened) = opened else { return Ok(()) };
            let detail = format!("{} × {}", image.width(), image.height());
            let (bytes, extension) = images::save(image, &opened)?;
            let path = save(folder, &named, &format!(".{extension}"), &bytes)?;
            report(saved(path, &format!("{detail} · {}", size(bytes.len() as u64))));
        }
        Answer::Files(files, _) => {
            if let [(inside, bytes)] = &files[..] {
                let extension = inside.rsplit_once('.').map_or("", |(_, extension)| extension);
                let path = save(folder, &named, &format!(".{extension}"), bytes)?;
                let mut detail = size(bytes.len() as u64);
                if op == Op::PdfCompress {
                    let before = fs::metadata(input).map(|about| about.len()).unwrap_or_default();
                    detail = format!("{} {} {detail}", size(before), tr("to", "a"));
                }
                report(saved(path, &detail));
                return Ok(());
            }
            let ((), path) = fresh(folder, &named, "", |path| fs::create_dir(path))?;
            for (inside, bytes) in &files {
                let to = path.join(inside);
                fs::create_dir_all(to.parent().unwrap_or(&path))
                    .and_then(|()| fs::write(&to, bytes))
                    .map_err(|e| e.to_string())?;
            }
            report(saved(path, &format!("{} {}", files.len(), tr("files", "archivos"))));
        }
        _ => {}
    }
    Ok(())
}

/// Un audio o un vídeo nuevo, o los fotogramas en una carpeta.
fn media(op: Op, inputs: &[PathBuf], o: &Options, stop: &AtomicBool, report: Report) -> Result<(), String> {
    if matches!(op, Op::Waveform | Op::Spectrogram | Op::Thumbnails) {
        return picture(op, inputs, o, report);
    }
    let plan = media::plan(&Form { op, values: &o.form }, inputs, stop)?;
    let (folder, named) = (folder_for(&inputs[0], o), format!("{}-{}", stem(&inputs[0]), text::slug(tools::name(op))));
    if plan.folder {
        let ((), path) = fresh(folder, &named, "", |path| fs::create_dir(path))?;
        // La carpeta es nueva: todo lo que hay dentro es de este trabajo.
        media::make(&plan, inputs, &path, stop).inspect_err(|_| drop(fs::remove_dir_all(&path)))?;
        let count = fs::read_dir(&path).map(Iterator::count).unwrap_or_default();
        report(saved(path, &format!("{count} {}", tr("images", "imágenes"))));
        return Ok(());
    }
    let (_, path) = fresh(folder, &named, &format!(".{}", plan.extension), |path| File::create_new(path))?;
    let done = media::make(&plan, inputs, &path, stop).and_then(|()| match fs::metadata(&path).map(|about| about.len()) {
        Ok(total @ 1..) => Ok(total),
        _ => Err(tr("Nothing came out", "No ha salido nada").into()),
    });
    let total = done.inspect_err(|_| drop(fs::remove_file(&path)))?;
    let mut detail = size(total);
    if op == Op::VideoCompress {
        let before = fs::metadata(&inputs[0]).map(|about| about.len()).unwrap_or_default();
        detail = format!("{} {} {detail}", size(before), tr("to", "a"));
        if total >= before {
            detail += tr(" · it was already smaller", " · ya pesaba menos");
        }
    }
    report(saved(path, &detail));
    Ok(())
}

/// Una clave privada: solo la lee su dueño, o `ssh` la rechaza.
pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    // Las herramientas de claves esperan un salto de línea al final.
    let end: &[u8] = if bytes.ends_with(b"\n") { b"" } else { b"\n" };
    file.write_all(&[bytes, end].concat())
}

/// Deja de leer si se pide parar.
struct Stoppable<'a>(File, &'a AtomicBool);

impl Read for Stoppable<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.1.load(Relaxed) { Err(io::Error::other(tr("Stopped", "Detenido"))) } else { self.0.read(buffer) }
    }
}

fn encrypted(op: Op, input: &Path, o: &Options, stop: &AtomicBool, report: Report) -> Result<(), String> {
    let password = crypt::for_files(op, o)?;
    let from = Stoppable(File::open(input).map_err(|e| e.to_string())?, stop);
    // `foto.jpg` pasa a `foto.jpg.age`, y al volver recupera su extensión.
    let (stem, extension) = if op == Op::EncryptFile {
        (name(input), ".age".to_owned())
    } else {
        let closed = name(input);
        let open = PathBuf::from(
            closed.strip_suffix(".age").map_or_else(|| format!("{closed}-{}", tr("decrypted", "descifrado")), String::from),
        );
        (stem(&open), open.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default())
    };
    let (to, path) = fresh(folder_for(input, o), &stem, &extension, |path| File::create_new(path))?;
    let to = BufWriter::new(to);
    let done = if op == Op::EncryptFile { crypt::encrypt(password, from, to) } else { crypt::decrypt(password, from, to) };
    finish(done.map_err(io::Error::other), &path)?;
    let total = fs::metadata(&path).map(|about| about.len()).unwrap_or_default();
    report(saved(path, &size(total)));
    Ok(())
}

fn pages(op: Op, inputs: &[PathBuf], o: &Options, report: Report) -> Result<(), String> {
    let docs = inputs
        .iter()
        .map(|input| pdf::load(input).map_err(|e| if inputs.len() > 1 { format!("{}: {e}", name(input)) } else { e }))
        .collect::<Result<Vec<_>, _>>()?;
    let totals: Vec<usize> = docs.iter().map(|doc| doc.get_pages().len()).collect();
    let suffix = match op {
        Op::Merge => tr("merged", "unido"),
        Op::Interleave => tr("interleaved", "intercalado"),
        Op::Split => tr("part", "parte"),
        Op::Extract => tr("pages", "páginas"),
        Op::Rotate => tr("rotated", "girado"),
        Op::OddEven if o.even => tr("even", "pares"),
        Op::OddEven => tr("odd", "impares"),
        _ => tr("edited", "editado"),
    };
    let plans = pdf::plan(op, &totals, o)?;
    let width = plans.len().to_string().len();
    for (i, picks) in plans.iter().enumerate() {
        let number = if op == Op::Split { format!("-{:0width$}", i + 1) } else { String::new() };
        let mut bytes = Vec::new();
        pdf::assemble(&docs, picks)?.save_to(&mut bytes).map_err(|e| e.to_string())?;
        let path = save(folder_for(&inputs[0], o), &format!("{}-{suffix}{number}", stem(&inputs[0])), ".pdf", &bytes)?;
        report(saved(path, &format!("{} {}", picks.len(), tr("pages", "páginas"))));
    }
    Ok(())
}

/// Lee por partes, para que un archivo enorme no llene la memoria.
fn chunks(path: &Path, stop: &AtomicBool, mut each: impl FnMut(&[u8])) -> Result<(), String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut buffer = vec![0; 1 << 20];
    loop {
        if stop.load(Relaxed) {
            return Err(tr("Stopped", "Detenido").into());
        }
        match file.read(&mut buffer).map_err(|e| e.to_string())? {
            0 => return Ok(()),
            n => each(&buffer[..n]),
        }
    }
}

fn hash(input: &Path, expected: &str, stop: &AtomicBool, report: Report) -> Result<(), String> {
    let (mut a, mut b, mut c, mut d) = (Sha1::new(), Sha256::new(), Sha384::new(), Sha512::new());
    chunks(input, stop, |bytes| {
        a.update(bytes);
        b.update(bytes);
        c.update(bytes);
        d.update(bytes);
    })?;
    let hashes = [
        ("SHA-1", text::hex(&a.finalize())),
        ("SHA-256", text::hex(&b.finalize())),
        ("SHA-384", text::hex(&c.finalize())),
        ("SHA-512", text::hex(&d.finalize())),
    ];
    let mut lines = vec![name(input)];
    lines.extend(hashes.iter().map(|(kind, hash)| format!("{kind}  {hash}")));
    let expected = expected.trim();
    let mut ok = true;
    if !expected.is_empty() {
        let found = hashes.iter().find(|(_, hash)| hash.eq_ignore_ascii_case(expected));
        ok = found.is_some();
        lines.push(match found {
            Some((kind, _)) => format!("{} ({kind})", tr("It matches", "Coincide")),
            None => tr("It does NOT match the expected hash", "NO coincide con el hash esperado").into(),
        });
    }
    report(Line { ok, text: lines.join("\n"), saved: None });
    Ok(())
}

/// Todos los archivos de lo elegido, carpetas incluidas, con su ruta dentro del ZIP. No sigue enlaces dentro de una
/// carpeta: podrían formar un círculo o salirse de ella.
fn walk(inputs: &[PathBuf]) -> Result<Vec<(PathBuf, String)>, String> {
    fn enter(path: PathBuf, inside: String, out: &mut Vec<(PathBuf, String)>) -> io::Result<()> {
        if !path.is_dir() {
            out.push((path, inside));
            return Ok(());
        }
        let mut entries = fs::read_dir(&path)?.collect::<io::Result<Vec<_>>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries.into_iter().filter(|entry| entry.file_type().is_ok_and(|kind| !kind.is_symlink())) {
            enter(entry.path(), format!("{inside}/{}", entry.file_name().to_string_lossy()), out)?;
        }
        Ok(())
    }
    let mut out = Vec::new();
    let mut used = HashSet::new();
    for input in inputs {
        let mut inside = name(input);
        // Dos elegidos con el mismo nombre, de carpetas distintas.
        for n in 2.. {
            if used.insert(inside.clone()) {
                break;
            }
            let extension = input.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
            inside = format!("{} ({n}){extension}", stem(input));
        }
        enter(input.clone(), inside, &mut out).map_err(|e| format!("{}: {e}", name(input)))?;
    }
    Ok(out)
}

fn zip(inputs: &[PathBuf], o: &Options, stop: &AtomicBool, report: Report) -> Result<(), String> {
    // La lista se hace antes de crear el ZIP, que así no se mete a sí mismo.
    let files = walk(inputs)?;
    let stem = if let [input] = inputs { stem(input) } else { tr("files", "archivos").into() };
    let (file, path) = fresh(folder_for(&inputs[0], o), &stem, ".zip", |path| File::create_new(path))?;
    let write = || -> io::Result<()> {
        let mut zip = ZipWriter::new(BufWriter::new(file));
        for (from, inside) in &files {
            if stop.load(Relaxed) {
                return Err(io::Error::other(tr("Stopped", "Detenido")));
            }
            let context = |e: io::Error| io::Error::new(e.kind(), format!("{inside}: {e}"));
            let mut from = File::open(from).map_err(context)?;
            let about = from.metadata()?;
            let options = SimpleFileOptions::default().large_file(about.len() >= u64::from(u32::MAX));
            #[cfg(unix)]
            let options = options.unix_permissions(std::os::unix::fs::PermissionsExt::mode(&about.permissions()) & 0o777);
            zip.start_file(inside.as_str(), options)?;
            io::copy(&mut from, &mut zip).map_err(context)?;
        }
        zip.finish()?.flush()
    };
    finish(write(), &path)?;
    let total = fs::metadata(&path).map(|m| m.len()).unwrap_or_default();
    report(saved(path, &format!("{} {} · {}", files.len(), tr("files", "archivos"), size(total))));
    Ok(())
}

fn unzip(op: Op, input: &Path, o: &Options, stop: &AtomicBool, report: Report) -> Result<(), String> {
    let error = |e: zip::result::ZipError| e.to_string();
    let mut zip = ZipArchive::new(BufReader::new(File::open(input).map_err(|e| e.to_string())?)).map_err(error)?;
    let filter = o.filter.to_lowercase();
    let mut lines = vec![name(input)];
    let mut total = 0;
    let mut chosen = Vec::new();
    for i in 0..zip.len() {
        // Sin descifrar: también se pueden listar los que tienen contraseña.
        let entry = zip.by_index_raw(i).map_err(error)?;
        let name = entry.name().map_err(error)?;
        if entry.is_dir() || !name.to_lowercase().contains(&filter) {
            continue;
        }
        chosen.push(i);
        total += entry.size();
        lines.push(format!("{name}  {}", size(entry.size())));
    }
    if op == Op::ZipList {
        lines[0] += &format!(" · {} {} · {}", chosen.len(), tr("files", "archivos"), size(total));
        report(Line { ok: true, text: lines.join("\n"), saved: None });
        return Ok(());
    }
    if chosen.is_empty() {
        return Err(tr("No file matches", "Ningún archivo coincide").into());
    }
    let ((), folder) = fresh(folder_for(input, o), &stem(input), "", |path| fs::create_dir(path))?;
    let mut done = 0;
    for i in chosen {
        if stop.load(Relaxed) {
            break;
        }
        let failed = |name: &str, e: &str| report(Line { ok: false, text: format!("{name}: {e}"), saved: None });
        let mut entry = match zip.by_index(i) {
            Ok(entry) => entry,
            Err(e) => {
                failed(&format!("#{}", i + 1), &e.to_string());
                continue;
            }
        };
        let name = entry.name().map_err(error)?.into_owned();
        // Un ZIP malicioso puede traer rutas como `../../.bashrc` o enlaces para escribir fuera de la carpeta.
        let Some(inside) = entry.enclosed_name().filter(|_| !entry.is_symlink()) else {
            failed(&name, tr("skipped, unsafe path", "omitido, ruta no segura"));
            continue;
        };
        let path = folder.join(inside);
        let mut write = || -> io::Result<()> {
            fs::create_dir_all(path.parent().unwrap_or(&folder))?;
            let mut file = File::create_new(&path)?;
            io::copy(&mut entry, &mut file).inspect_err(|_| {
                let _ = fs::remove_file(&path);
            })?;
            #[cfg(unix)]
            if entry.unix_mode().is_some_and(|mode| mode & 0o100 != 0) {
                file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
            }
            Ok(())
        };
        match write() {
            Ok(()) => done += 1,
            Err(e) => failed(&name, &e.to_string()),
        }
    }
    report(saved(folder, &format!("{done} {}", tr("files", "archivos"))));
    Ok(())
}

fn duplicates(inputs: &[PathBuf], stop: &AtomicBool, report: Report) -> Result<(), String> {
    let mut by_size: BTreeMap<u64, Vec<PathBuf>> = BTreeMap::new();
    let mut seen = HashSet::new();
    for (path, _) in walk(inputs)? {
        // El mismo archivo elegido dos veces, suelto y en su carpeta, no es una copia.
        let real = path.canonicalize().map_err(|e| format!("{}: {e}", name(&path)))?;
        let length = path.metadata().map_err(|e| e.to_string())?.len();
        if length > 0 && seen.insert(real) {
            by_size.entry(length).or_default().push(path);
        }
    }
    let mut wasted = 0;
    let mut groups = 0;
    // Solo hay que leer los que miden lo mismo; primero, los que más ocupan.
    for (length, paths) in by_size.into_iter().rev().filter(|(_, paths)| paths.len() > 1) {
        let mut by_hash: BTreeMap<Vec<u8>, Vec<PathBuf>> = BTreeMap::new();
        for path in paths {
            let mut hash = Sha256::new();
            match chunks(&path, stop, |bytes| hash.update(bytes)) {
                Ok(()) => by_hash.entry(hash.finalize().to_vec()).or_default().push(path),
                Err(_) if stop.load(Relaxed) => return Ok(()),
                Err(e) => report(Line { ok: false, text: format!("{}: {e}", path.display()), saved: None }),
            }
        }
        for paths in by_hash.into_values().filter(|paths| paths.len() > 1) {
            groups += 1;
            wasted += length * (paths.len() as u64 - 1);
            let list = paths.iter().map(|path| path.display().to_string()).collect::<Vec<_>>().join("\n");
            report(Line { ok: true, text: format!("{} × {}\n{list}", paths.len(), size(length)), saved: None });
        }
    }
    let text = match groups {
        0 => tr("No duplicates", "No hay duplicados").into(),
        _ => format!("{} {groups} · {} {}", tr("Groups:", "Grupos:"), tr("extra space:", "espacio de más:"), size(wasted)),
    };
    report(Line { ok: true, text, saved: None });
    Ok(())
}

/// Nombre nuevo del archivo número `i`. `{name}` es el de antes, ya con el cambio pedido, y `{n}` el número.
pub fn new_name(input: &Path, i: usize, total: usize, o: &Options) -> String {
    let mut name = stem(input);
    if !o.find.is_empty() {
        name = name.replace(&o.find, &o.replace);
    }
    let width = total.to_string().len();
    // En este orden: un archivo llamado «{n}» conserva su nombre.
    let new = o.pattern.replace("{n}", &format!("{:0width$}", i + 1)).replace("{name}", &name);
    let extension = input.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    format!("{new}{extension}")
}

fn rename(inputs: &[PathBuf], o: &Options, stop: &AtomicBool, report: Report) -> Result<(), String> {
    let names: Vec<String> = inputs.iter().enumerate().map(|(i, input)| new_name(input, i, inputs.len(), o)).collect();
    let mut seen = HashSet::new();
    for name in &names {
        if name.contains(['/', '\\', ':', '\0']) || Path::new(name).file_name() != Some(OsStr::new(name)) || name.starts_with(' ')
        {
            return Err(format!("{}: {name}", tr("Invalid name", "Nombre no válido")));
        }
        if !seen.insert(name.to_lowercase()) {
            return Err(format!("{}: {name}", tr("Two files would get the same name", "Dos archivos tendrían el mismo nombre")));
        }
    }
    let ((), folder) = fresh(folder_for(&inputs[0], o), tr("renamed", "renombrados"), "", |path| fs::create_dir(path))?;
    let mut done = 0;
    for (input, new) in inputs.iter().zip(&names) {
        if stop.load(Relaxed) {
            break;
        }
        match fs::copy(input, folder.join(new)) {
            Ok(_) => done += 1,
            Err(e) => report(Line { ok: false, text: format!("{}: {e}", name(input)), saved: None }),
        }
    }
    report(saved(folder, &format!("{done} {}", tr("files", "archivos"))));
    Ok(())
}

fn compare(inputs: &[PathBuf], report: Report) -> Result<(), String> {
    let [a, b] = inputs else { return Err(tr("Add exactly two files", "Añade justo dos archivos").into()) };
    let open = |path: &Path| File::open(path).map(BufReader::new).map_err(|e| format!("{}: {e}", name(path)));
    let (mut left, mut right) = (open(a)?.bytes(), open(b)?.bytes());
    for at in 0u64.. {
        let (x, y) = (left.next().transpose(), right.next().transpose());
        match (x.map_err(|e| e.to_string())?, y.map_err(|e| e.to_string())?) {
            (None, None) => {
                report(Line { ok: true, text: tr("They are identical", "Son idénticos").into(), saved: None });
                break;
            }
            (x, y) if x == y => {}
            _ => {
                let text = format!("{} {}", tr("They differ from byte", "Se diferencian desde el byte"), at + 1);
                report(Line { ok: false, text, saved: None });
                break;
            }
        }
    }
    Ok(())
}

/// Qué es un archivo según su contenido, y si su extensión dice otra cosa.
fn inspect(input: &Path) -> Result<String, String> {
    let error = |e: io::Error| e.to_string();
    let about = input.metadata().map_err(error)?;
    let mut start = Vec::new();
    File::open(input).map_err(error)?.take(1 << 20).read_to_end(&mut start).map_err(error)?;
    let extension = input.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let kind = infer::get(&start);
    // Puede quedar cortada una letra al final de lo leído.
    let is_text = !start.contains(&0) && std::str::from_utf8(&start).map_or_else(|e| e.error_len().is_none(), |_| true);
    let shown = match kind {
        Some(kind) => format!("{} (.{})", kind.mime_type(), kind.extension()),
        None if start.is_empty() => tr("empty", "vacío").into(),
        None if is_text => tr("UTF-8 text", "texto UTF-8").into(),
        None => tr("unknown", "desconocido").into(),
    };
    let mut lines = vec![name(input), format!("{}: {shown}", tr("Content", "Contenido"))];
    // Un DOCX, un APK o un JAR son ZIP por dentro, y es normal.
    let same = |found: &str| match found {
        "jpg" => matches!(extension.as_str(), "jpg" | "jpeg"),
        "tif" => matches!(extension.as_str(), "tif" | "tiff"),
        "zip" => !matches!(extension.as_str(), "pdf" | "jpg" | "jpeg" | "png" | "mp4" | "mp3" | "txt" | "exe"),
        "exe" => matches!(extension.as_str(), "exe" | "dll" | "sys" | "scr"),
        "mp4" | "m4a" | "m4v" | "mov" => matches!(extension.as_str(), "mp4" | "m4a" | "m4v" | "mov"),
        "gz" => matches!(extension.as_str(), "gz" | "tgz" | "svgz"),
        found => found == extension,
    };
    if let Some(kind) = kind.filter(|kind| !extension.is_empty() && !same(kind.extension())) {
        lines.push(format!(
            "{} .{extension}, {} .{}",
            tr("Careful: it is named", "Cuidado: se llama"),
            tr("but it looks like", "pero parece"),
            kind.extension()
        ));
    }
    lines.push(format!("{}: {} ({} bytes)", tr("Size", "Tamaño"), size(about.len()), about.len()));
    if let Ok(when) = about.modified() {
        lines.push(format!(
            "{}: {}",
            tr("Modified", "Modificado"),
            chrono::DateTime::<chrono::Local>::from(when).format("%Y-%m-%d %H:%M:%S")
        ));
    }
    #[cfg(unix)]
    lines.push(format!(
        "{}: {:o}",
        tr("Permissions", "Permisos"),
        std::os::unix::fs::PermissionsExt::mode(&about.permissions()) & 0o7777
    ));
    lines.push(format!("{}: {}", tr("First bytes", "Primeros bytes"), text::hex(&start[..start.len().min(16)])));
    if images::EXTENSIONS.contains(&extension.as_str()) && about.len() < 200_000_000 {
        lines.extend(fs::read(input).ok().and_then(|bytes| images::describe(&bytes).ok()));
    }
    Ok(lines.join("\n"))
}

/// Una página de un archivo en hexadecimal: desde la posición elegida o desde donde aparece lo buscado.
fn hex(input: &Path, o: &Options) -> Result<String, String> {
    const PAGE: usize = 4096;
    let error = |e: io::Error| e.to_string();
    let mut file = File::open(input).map_err(error)?;
    let total = file.metadata().map_err(error)?.len();
    let mut from = o.offset;
    if !o.find.is_empty() {
        // `0x89 50` busca bytes; lo demás, texto.
        let wanted = match o.find.strip_prefix("0x") {
            Some(digits) => text::hex_decode(digits)?,
            None => o.find.clone().into_bytes(),
        };
        let missing = || format!("{}: {}", tr("Not found from here on", "No aparece de aquí en adelante"), o.find);
        if wanted.is_empty() {
            return Err(missing());
        }
        file.seek(SeekFrom::Start(from)).map_err(error)?;
        let mut window = Vec::new();
        from = loop {
            let read = Read::by_ref(&mut file).take(1 << 20).read_to_end(&mut window).map_err(error)?;
            if let Some(at) = window.windows(wanted.len()).position(|part| part == wanted) {
                break from + at as u64;
            }
            if read == 0 {
                return Err(missing());
            }
            // Se guarda el final, por si lo buscado quedó partido.
            let cut = window.len().saturating_sub(wanted.len() - 1);
            window.drain(..cut);
            from += cut as u64;
        };
    }
    let from = from.min(total) / 16 * 16;
    file.seek(SeekFrom::Start(from)).map_err(error)?;
    let mut page = Vec::new();
    file.take(PAGE as u64).read_to_end(&mut page).map_err(error)?;
    let mut lines = vec![format!("{} · {from} - {} / {total}", name(input), from + page.len() as u64)];
    for (i, row) in page.chunks(16).enumerate() {
        let bytes = row.iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().join(" ");
        let letters: String = row.iter().map(|b| if b.is_ascii_graphic() || *b == b' ' { *b as char } else { '.' }).collect();
        lines.push(format!("{:08x}  {bytes:<47}  {letters}", from + i as u64 * 16));
    }
    Ok(lines.join("\n"))
}

fn folders(op: Op, inputs: &[PathBuf], report: Report) -> Result<(), String> {
    let mut files = Vec::new();
    for (path, inside) in walk(inputs)? {
        files.push((path.metadata().map_err(|e| format!("{inside}: {e}"))?.len(), path, inside));
    }
    let total: u64 = files.iter().map(|file| file.0).sum();
    let part = |bytes: u64| 100.0 * bytes as f64 / total.max(1) as f64;
    let mut lines = vec![format!("{} {} · {}", files.len(), tr("files", "archivos"), size(total))];
    if op == Op::FolderSizes {
        files.sort_by_key(|file| std::cmp::Reverse(file.0));
        lines.extend(
            files.iter().take(100).map(|(bytes, _, inside)| format!("{:>10}  {:>5.1} %  {inside}", size(*bytes), part(*bytes))),
        );
    } else {
        let mut kinds: BTreeMap<String, (usize, u64)> = BTreeMap::new();
        for (bytes, path, _) in &files {
            let kind = path
                .extension()
                .map_or(tr("(none)", "(sin extensión)").into(), |e| format!(".{}", e.to_string_lossy().to_lowercase()));
            let row = kinds.entry(kind).or_default();
            *row = (row.0 + 1, row.1 + bytes);
        }
        let mut kinds: Vec<_> = kinds.into_iter().collect();
        kinds.sort_by_key(|(_, (_, bytes))| std::cmp::Reverse(*bytes));
        lines.extend(
            kinds
                .iter()
                .map(|(kind, (count, bytes))| format!("{kind:<16} {count:>7}  {:>10}  {:>5.1} %", size(*bytes), part(*bytes))),
        );
    }
    report(Line { ok: true, text: lines.join("\n"), saved: None });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Folder(PathBuf);

    impl Folder {
        fn new(test: &str) -> Self {
            let path = std::env::temp_dir().join(format!("naica-{test}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Folder(path)
        }

        fn file(&self, name: &str, content: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, content).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn work(op: Op, inputs: &[PathBuf], o: Options) -> Vec<Line> {
        let lines = RefCell::new(Vec::new());
        run(op, inputs, &o, &AtomicBool::new(false), &|line| lines.borrow_mut().push(line));
        lines.into_inner()
    }

    #[test]
    fn pictures_are_saved_next_to_the_original() {
        let t = Folder::new("picture");
        let picture = draw::png(&image::RgbaImage::from_pixel(40, 30, image::Rgba([200, 90, 30, 255]))).unwrap();
        let files = [t.file("uno.png", &picture), t.file("dos.png", &picture)];
        let go = |op, values: &[&str]| {
            let form = values.iter().map(|value| (*value).to_owned()).collect();
            work(op, &files, Options { form, ..Default::default() })
        };
        // Cada una por separado, y todas en una.
        let lines = go(Op::Invert, &[]);
        assert!(lines.len() == 2 && lines.iter().all(|line| line.ok), "{}", lines[0].text);
        let lines = go(Op::Join, &["0", "0", "#FFFFFF", "1"]);
        let joined = image::open(lines[0].saved.as_ref().unwrap()).unwrap();
        assert_eq!((lines.len(), joined.width(), joined.height()), (1, 40, 60));
        // Varios archivos van a una carpeta nueva.
        let lines = go(Op::SplitImage, &["2", "2"]);
        let folder = lines[0].saved.as_ref().unwrap();
        assert!(folder.join("1-1.png").is_file() && fs::read_dir(folder).unwrap().count() == 4);
        assert!(!go(Op::Cover, &["", "#000000"])[0].ok);
        assert_eq!(fs::read(&files[0]).unwrap(), picture);
    }

    #[test]
    fn encrypted_files_come_back() {
        let t = Folder::new("age");
        let content = vec![7u8; 200_000];
        let plain = t.file("foto.jpg", &content);
        let with = |password: &str, again: &str| Options { password: password.into(), again: again.into(), ..Default::default() };
        assert!(!work(Op::EncryptFile, std::slice::from_ref(&plain), with("a", "b"))[0].ok);
        let closed = work(Op::EncryptFile, std::slice::from_ref(&plain), with("clave", "clave"))[0].saved.clone().unwrap();
        assert_eq!(name(&closed), "foto.jpg.age");
        // El original sigue ahí, así que el descifrado va a otro nombre.
        let open = work(Op::DecryptFile, std::slice::from_ref(&closed), with("clave", ""))[0].saved.clone().unwrap();
        assert_eq!((name(&open).as_str(), fs::read(&open).unwrap() == content), ("foto (2).jpg", true));
        // Con otra contraseña, o con el final cortado, no queda nada a medias.
        let bytes = fs::read(&closed).unwrap();
        let cut = t.file("cortado.txt.age", &bytes[..bytes.len() - 50_000]);
        assert!(!work(Op::DecryptFile, &[closed], with("otra", ""))[0].ok);
        assert!(!work(Op::DecryptFile, &[cut], with("clave", ""))[0].ok);
        assert!(!t.0.join("foto (3).jpg").exists() && !t.0.join("cortado.txt").exists());
    }

    #[test]
    fn zip_goes_and_returns() {
        let t = Folder::new("zip");
        t.file("fotos/a.txt", b"hola");
        t.file("fotos/dentro/b.txt", b"adios");
        let other = t.file("otra/fotos", b"mismo nombre");
        let lines = work(Op::ZipCreate, &[t.0.join("fotos"), other], Options::default());
        let zip = lines[0].saved.clone().unwrap();
        let lines = work(Op::ZipExtract, std::slice::from_ref(&zip), Options::default());
        let out = lines.last().unwrap().saved.clone().unwrap();
        assert_eq!(fs::read(out.join("fotos/dentro/b.txt")).unwrap(), b"adios");
        assert_eq!(fs::read(out.join("fotos (2)")).unwrap(), b"mismo nombre");
        let again = work(Op::ZipExtract, &[zip], Options { filter: "B.TXT".into(), ..Default::default() });
        let again = again.last().unwrap();
        assert!(again.text.contains("(2)") && again.text.contains("1 "), "{}", again.text);
    }

    #[test]
    fn malicious_zip_stays_inside() {
        let t = Folder::new("slip");
        let path = t.0.join("malo.zip");
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        for name in ["../fuera.txt", "bien.txt"] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(b"x").unwrap();
        }
        zip.finish().unwrap();
        let lines = work(Op::ZipExtract, &[path], Options::default());
        assert!(!t.0.join("fuera.txt").exists() && t.0.join("malo/bien.txt").exists());
        assert_eq!(lines.iter().filter(|line| !line.ok).count(), 1);
    }

    #[test]
    fn originals_are_never_overwritten() {
        let t = Folder::new("originals");
        let mut png = io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(64, 64).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let input = t.file("a.png", png.get_ref());
        let o = Options { resize: crate::tools::Resize::Percent(50), ..Default::default() };
        let lines = work(Op::Convert, std::slice::from_ref(&input), o);
        assert_eq!(lines[0].saved.as_deref(), Some(t.0.join("a (2).png").as_path()), "{}", lines[0].text);
        assert_eq!(fs::read(&input).unwrap(), *png.get_ref());
    }

    #[test]
    fn duplicates_and_compare() {
        let t = Folder::new("duplicates");
        let a = t.file("a", b"igual");
        let b = t.file("x/b", b"igual");
        let c = t.file("c", b"otros");
        let lines = work(Op::Duplicates, &[t.0.clone(), a.clone()], Options::default());
        assert!(lines.len() == 2 && lines[0].text.starts_with("2 × 5 B"), "{}", lines[0].text);
        assert!(work(Op::Compare, &[a.clone(), b], Options::default())[0].ok);
        assert!(!work(Op::Compare, &[a, c], Options::default())[0].ok);
    }

    #[test]
    fn rename_copies() {
        let t = Folder::new("rename");
        let files = [t.file("IMG_1.jpg", b"1"), t.file("IMG_2.jpg", b"2")];
        let o = Options { pattern: "{n}-{name}".into(), find: "IMG_".into(), replace: "playa".into(), ..Default::default() };
        work(Op::Rename, &files, o.clone());
        assert_eq!(fs::read(t.0.join("renamed/2-playa2.jpg")).unwrap(), b"2");
        assert!(files[0].exists());
        for pattern in ["fija", "../{n}", "{n}/a"] {
            assert!(!work(Op::Rename, &files, Options { pattern: pattern.into(), ..o.clone() })[0].ok, "{pattern}");
        }
    }

    #[test]
    fn hash_of_a_file() {
        let t = Folder::new("hash");
        let file = [t.file("a", b"abc")];
        let expected =
            |expected: &str| work(Op::FileHash, &file, Options { expected: expected.into(), ..Default::default() })[0].ok;
        assert!(expected(" A9993E364706816ABA3E25717850C26C9CD0D89D ") && expected("") && !expected("a999"));
    }

    #[test]
    fn inside_a_file() {
        let t = Folder::new("inspect");
        let png = t.file("foto.jpg", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR");
        let text = &work(Op::InspectFile, &[png], Options::default())[0].text;
        assert!(text.contains("image/png") && text.contains("named .jpg, but it looks like .png"), "{text}");
        let plain = t.file("nota", "año".as_bytes());
        assert!(work(Op::InspectFile, &[plain], Options::default())[0].text.contains("UTF-8 text"));
        let mut long = vec![0; 3 << 20];
        // A caballo entre dos lecturas.
        long[(1 << 20) - 2..(1 << 20) + 2].copy_from_slice(b"AQUI");
        let long = [t.file("largo", &long)];
        let find = |find: &str| work(Op::Hex, &long, Options { find: find.into(), ..Default::default() });
        assert!(
            find("AQUI")[0].text.contains("000ffff0  00 00 00 00 00 00 00 00 00 00 00 00 00 00 41 51"),
            "{}",
            find("AQUI")[0].text
        );
        assert!(find("0x41 51")[0].ok && !find("NO")[0].ok);
    }

    #[test]
    fn inside_a_folder() {
        let t = Folder::new("folder");
        t.file("a.txt", b"1234567");
        t.file("b/c.TXT", b"1");
        t.file("d", b"12");
        let text = |op| work(op, std::slice::from_ref(&t.0), Options::default())[0].text.clone();
        assert!(
            text(Op::FolderTypes).contains("80.0 %") && text(Op::FolderTypes).contains(".txt                   2"),
            "{}",
            text(Op::FolderTypes)
        );
        assert!(text(Op::FolderSizes).lines().nth(1).unwrap().contains("a.txt"));
    }
}
