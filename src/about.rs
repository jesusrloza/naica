//! Lo que un PDF lleva dentro: su texto, sus imágenes, sus letras y sus datos. Aquí no se cambia nada, salvo quitar los
//! metadatos.
use crate::forms::{Answer, Form};
use crate::lang::tr;
use crate::pdf::inherited;
use crate::press::{self, Given, Leaf, area, chosen};
use crate::render::{self, Line, Paper, dpi, paragraphs};
use crate::tools::{Format, Op, Options, Panel};
use crate::{draw, files, images, text};
use image::{Rgba, RgbaImage, imageops};
use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId, Permissions, Stream};
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub fn shows(op: Op) -> bool {
    let view = matches!(op, Op::PdfView | Op::PdfPresent | Op::PdfShot | Op::PdfCompare | Op::PdfImages);
    view || op.panel() == Panel::PdfText || op.panel() == Panel::PdfInside && op != Op::PdfClean
}

type Rows = Vec<(String, String)>;

fn row(rows: &mut Rows, name: &str, value: impl ToString) {
    let value = value.to_string();
    if !value.trim().is_empty() {
        rows.push((name.into(), value));
    }
}

pub fn run(form: &Form, inputs: &[Given], quick: bool) -> Result<Answer, String> {
    let given = &inputs[0];
    let nothing = || RgbaImage::new(1, 1);
    let open = || press::open(&given.bytes);
    let read = || {
        // Aquí se dice si tiene contraseña.
        open()?;
        let total = Paper::open(given.bytes.clone())?.len();
        let pages = chosen(form.text(0), total)?;
        let lines = render::each(&given.bytes, &pages, |paper, page| Ok(paper.lines(page)))?;
        if lines.iter().all(Vec::is_empty) {
            return Err(tr(
                "It has no text. It may be a scan, and naica does not read letters in images",
                "No tiene texto. Quizá sea un escaneo, y naica no lee letras en imágenes",
            )
            .to_owned());
        }
        Ok(lines)
    };
    let plain = |pages: &[Vec<Line>]| {
        let page = |lines: &Vec<Line>| {
            let one = |lines: &&[Line]| lines.iter().map(|line| line.text.trim()).collect::<Vec<_>>().join("\n");
            paragraphs(lines).iter().map(one).collect::<Vec<_>>().join("\n\n")
        };
        pages.iter().map(page).collect::<Vec<_>>().join("\n\n")
    };
    Ok(match form.op {
        Op::PdfView | Op::PdfPresent => {
            open()?;
            Answer::Image(nothing())
        }
        Op::PdfShot => {
            open()?;
            let (page, [x, y, w, h]) = area(form.text(0))?;
            let scale = dpi(form.whole(1, 36, 600)?);
            let paper = Paper::open(given.bytes.clone())?;
            if page >= paper.len() {
                return Err(form.bad(0));
            }
            if quick {
                return Ok(Answer::Files(Vec::new(), nothing()));
            }
            let whole = paper.draw(page, scale)?;
            let [x, y, w, h] = [x, y, w, h].map(|n| (n * scale).round() as u32);
            if x >= whole.width() || y >= whole.height() {
                return Err(form.bad(0));
            }
            let part = imageops::crop_imm(&whole, x, y, w.clamp(1, whole.width() - x), h.clamp(1, whole.height() - y)).to_image();
            Answer::Files(vec![(format!("page-{}.png", page + 1), draw::png(&part)?)], nothing())
        }
        Op::PdfImages => {
            let total = open()?.get_pages().len();
            let format = [Format::Jpg, Format::Png, Format::WebP][form.choice(0).min(2)];
            let (scale, quality) = (dpi(form.whole(1, 36, 600)?), form.whole(2, 10, 100)? as u8);
            let pages = chosen(form.text(3), total)?;
            if quick {
                return Ok(Answer::Files(Vec::new(), nothing()));
            }
            let digits = total.to_string().len();
            let made = render::each(&given.bytes, &pages, |paper, page| {
                let picture = image::DynamicImage::from(paper.draw(page, scale)?).to_rgb8();
                let (bytes, extension) = images::write(picture.into(), format, quality, None)?;
                Ok((format!("page-{:0digits$}.{extension}", page + 1), bytes))
            })?;
            Answer::Files(unique(made), nothing())
        }
        Op::PdfCompare => compare(inputs)?,
        Op::PdfText => Answer::Text(plain(&read()?), String::new()),
        Op::PdfHtml => Answer::Text(html(&given.name, &read()?), String::new()),
        Op::PdfWords => {
            let pages = read()?;
            let all = plain(&pages);
            let stats = text::run(Op::Stats, all.as_bytes(), &Options::default())?;
            let stats = String::from_utf8_lossy(&stats).into_owned();
            let mut rows: Rows =
                stats.lines().filter_map(|line| line.split_once(": ")).map(|(a, b)| (a.into(), b.into())).collect();
            // Dónde corta cada línea lo decide el PDF, no quien lo escribió.
            let skip =
                ["Bytes", tr("Lines", "Líneas"), tr("Blank lines", "Líneas vacías"), tr("Longest line", "Línea más larga")];
            rows.retain(|(name, _)| !skip.contains(&name.as_str()));
            row(&mut rows, tr("Pages", "Páginas"), pages.len());
            Answer::Rows(rows)
        }
        Op::PdfPictures => Answer::Files(pictures(&open()?)?, nothing()),
        Op::PdfAttachments => Answer::Files(attachments(&open()?)?, nothing()),
        Op::PdfInspect => Answer::Rows(inspect(given, &open()?)),
        Op::PdfWeight => Answer::Rows(weight(given, &open()?)),
        Op::PdfTree => Answer::Text(tree(&open()?), String::new()),
        Op::PdfSizes => Answer::Rows(sizes(&open()?)),
        Op::PdfVersion => Answer::Rows(version(given, &open()?)),
        Op::PdfFonts => Answer::Rows(fonts(&open()?)?),
        _ => Answer::Rows(colors(&open()?)),
    })
}

/// Dos archivos con el mismo nombre se pisarían.
fn unique(files: Vec<(String, Vec<u8>)>) -> Vec<(String, Vec<u8>)> {
    let mut used = HashSet::new();
    let name = |name: String| {
        // Windows y macOS no distinguen mayúsculas.
        if used.insert(name.to_lowercase()) {
            return name;
        }
        let (stem, extension) = name.rsplit_once('.').map_or((name.as_str(), String::new()), |(a, b)| (a, format!(".{b}")));
        let free = (2..).map(|n| format!("{stem} ({n}){extension}")).find(|name| used.insert(name.to_lowercase()));
        free.expect("siempre queda un número")
    };
    let (names, bytes): (Vec<String>, Vec<Vec<u8>>) = files.into_iter().unzip();
    names.into_iter().map(name).collect::<Vec<_>>().into_iter().zip(bytes).collect()
}

/// Dónde cambian los puntos de dos dibujos del mismo tamaño.
fn differs(a: Rgba<u8>, b: Rgba<u8>) -> bool {
    a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > 48)
}

fn compare(inputs: &[Given]) -> Result<Answer, String> {
    let [a, b] = inputs else { return Err(tr("Add exactly two PDFs", "Añade justo dos PDF").into()) };
    press::open(&a.bytes)?;
    press::open(&b.bytes)?;
    let totals = [Paper::open(a.bytes.clone())?.len(), Paper::open(b.bytes.clone())?.len()];
    let both = totals[0].min(totals[1]);
    let words = |text: String| text.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    let start = || Ok((Paper::open(a.bytes.clone())?, Paper::open(b.bytes.clone())?));
    let found = render::spread(both, start, |(a, b), page| {
        let same_size = a.size(page) == b.size(page);
        let looks = !same_size || {
            let (a, b) = (a.fit(page, 1000.0)?, b.fit(page, 1000.0)?);
            a.pixels().zip(b.pixels()).filter(|(a, b)| differs(**a, **b)).count() > 3
        };
        let (old, new) = (words(a.text(page)), words(b.text(page)));
        let diff = similar::TextDiff::from_slices(
            &old.iter().map(String::as_str).collect::<Vec<_>>(),
            &new.iter().map(String::as_str).collect::<Vec<_>>(),
        )
        .iter_all_changes()
        .fold((0, 0), |(gone, came), change| match change.tag() {
            similar::ChangeTag::Delete => (gone + 1, came),
            similar::ChangeTag::Insert => (gone, came + 1),
            similar::ChangeTag::Equal => (gone, came),
        });
        Ok((looks, diff))
    })?;
    let different: Vec<usize> = (0..both).filter(|&page| found[page].0 || found[page].1 != (0, 0)).collect();
    let mut rows = Rows::new();
    let which = different.iter().map(|page| (page + 1).to_string()).collect::<Vec<_>>().join(", ");
    let none = different.is_empty() && totals[0] == totals[1];
    let which = if none { tr("None: they look the same", "Ninguna: se ven igual").into() } else { which };
    row(&mut rows, tr("Pages that change", "Páginas que cambian"), which);
    if totals[0] != totals[1] {
        row(&mut rows, tr("Pages", "Páginas"), format!("{} / {}", totals[0], totals[1]));
    }
    for page in different.iter().take(50) {
        let (gone, came) = found[*page].1;
        let what = if (gone, came) == (0, 0) {
            tr("Same words, another look", "Mismas palabras, otro aspecto").to_owned()
        } else {
            format!("{gone} {}, {came} {}", tr("words removed", "palabras quitadas"), tr("added", "añadidas"))
        };
        row(&mut rows, &format!("{} {}", tr("Page", "Página"), page + 1), what);
    }
    Ok(Answer::Rows(rows))
}

/// La página del segundo, apagada, con lo que cambia en rojo.
pub fn difference(a: &Paper, b: &Paper, page: usize, most: f32) -> Result<RgbaImage, String> {
    if page >= a.len() || page >= b.len() {
        return if page < a.len() { a.fit(page, most) } else { b.fit(page, most) };
    }
    let (old, mut new) = (a.fit(page, most)?, b.fit(page, most)?);
    for (x, y, p) in new.enumerate_pixels_mut() {
        let before = old.get_pixel_checked(x, y).copied().unwrap_or(Rgba([255; 4]));
        let changed = differs(before, *p);
        // Donde había tinta y ya no la hay, también se marca.
        *p = if changed { Rgba([214, 40, 40, 255]) } else { Rgba(p.0.map(|c| 255 - (255 - c) / 3)) };
        p[3] = 255;
    }
    Ok(new)
}

fn html(name: &str, pages: &[Vec<Line>]) -> String {
    // El tamaño con más letras es el del texto corriente; lo bastante mayor es un título.
    let mut sizes: BTreeMap<i64, usize> = BTreeMap::new();
    for line in pages.iter().flatten() {
        *sizes.entry((line.size * 2.0).round() as i64).or_default() += line.text.len();
    }
    let body = sizes.iter().max_by_key(|(_, letters)| **letters).map_or(12.0, |(size, _)| *size as f64 / 2.0);
    let mut out = String::new();
    for lines in pages {
        out += "<section>\n";
        for part in paragraphs(lines) {
            let mut text = String::new();
            for line in part.iter().map(|line| line.text.trim()) {
                // Una palabra partida al final de la línea se vuelve a unir.
                if text.ends_with('-') && line.starts_with(char::is_lowercase) {
                    text.pop();
                } else if !text.is_empty() {
                    text.push(' ');
                }
                text += line;
            }
            let tag = match part[0].size / body {
                2.0.. => "h1",
                1.45.. => "h2",
                1.18.. => "h3",
                _ => "p",
            };
            out += &format!("<{tag}>{}</{tag}>\n", html_escape::encode_text(&text));
        }
        out += "</section>\n";
    }
    let title = html_escape::encode_text(name);
    format!(
        "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{title}</title>\n</head>\n<body>\n{out}</body>\n</html>\n"
    )
}

fn is(dict: &Dictionary, key: &[u8], value: &[u8]) -> bool {
    dict.get(key).and_then(Object::as_name).is_ok_and(|name| name == value)
}

fn pictures(doc: &Document) -> Result<Vec<(String, Vec<u8>)>, String> {
    let shades: HashSet<ObjectId> = doc
        .objects
        .values()
        .filter_map(|o| Some(o.as_stream().ok()?.dict.iter().filter(|(k, _)| *k == b"SMask" || *k == b"Mask")))
        .flatten()
        .filter_map(|(_, value)| value.as_reference().ok())
        .collect();
    let found: Vec<&Stream> = doc
        .objects
        .iter()
        .filter(|(id, object)| press::is_image(object) && !shades.contains(id))
        .filter_map(|(_, object)| object.as_stream().ok())
        .collect();
    if found.is_empty() {
        return Err(tr("It has no images", "No tiene imágenes").into());
    }
    let digits = found.len().to_string().len();
    let made = render::spread(
        found.len(),
        || Ok(()),
        |(), i| {
            let image = found[i];
            let name = format!("image-{:0digits$}", i + 1);
            let has = |key: &[u8]| image.dict.has(key);
            let space = image.dict.get(b"ColorSpace").map(|space| color_name(doc, space, 0)).unwrap_or_default();
            let simple = matches!(space.as_str(), "RGB" | "ICC RGB") || space == GRAY || space == format!("ICC {GRAY}");
            // Una foto que ya es un JPG sale tal cual, sin perder calidad.
            if image.filters().is_ok_and(|f| f == [b"DCTDecode"]) && simple && !has(b"SMask") && !has(b"Mask") && !has(b"Decode")
            {
                return Ok(Some((format!("{name}.jpg"), image.content.clone())));
            }
            // Una dañada no impide sacar las demás.
            let Ok(picture) = press::decoded(doc, image) else { return Ok(None) };
            Ok(Some((format!("{name}.png"), draw::png(&picture)?)))
        },
    )?;
    let made: Vec<_> = made.into_iter().flatten().collect();
    if made.is_empty() { Err(tr("Its images cannot be read", "No se pueden leer sus imágenes").into()) } else { Ok(made) }
}

/// Un nombre que viene de un archivo ajeno: sin carpetas ni nada que se salga de la elegida.
fn safe(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = last.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    let clean = clean.trim().trim_end_matches('.');
    if clean.trim_matches('.').is_empty() { "file".into() } else { clean.chars().take(120).collect() }
}

fn specs(doc: &Document) -> impl Iterator<Item = &Dictionary> {
    // La ficha puede ir suelta o dentro de otra cosa, como la anotación que la enseña.
    let dicts = doc.objects.values().filter_map(|object| object.as_dict().ok());
    let all = dicts.flat_map(|dict| std::iter::once(dict).chain(dict.get(b"FS").ok().and_then(|fs| fs.as_dict().ok())));
    all.filter(|dict| dict.has(b"EF"))
}

fn attachments(doc: &Document) -> Result<Vec<(String, Vec<u8>)>, String> {
    let get = |dict: &Dictionary, keys: [&[u8]; 2]| {
        keys.into_iter()
            .find_map(|key| dict.get(key).ok().and_then(|value| doc.dereference(value).ok()).map(|(_, value)| value.clone()))
    };
    let mut out = Vec::new();
    for spec in specs(doc) {
        let inside = spec.get(b"EF").ok().and_then(|ef| doc.dereference(ef).ok()).and_then(|(_, ef)| ef.as_dict().ok());
        let Some(Object::Stream(file)) = inside.and_then(|ef| get(ef, [b"UF", b"F"])) else { continue };
        let name = get(spec, [b"UF", b"F"]).and_then(|name| string(&name)).unwrap_or_default();
        // Con tope: unos pocos KB pueden inflarse hasta llenar la memoria.
        let bytes = file.get_plain_content_with_limit(2_000_000_000).map_err(|e| e.to_string())?;
        out.push((safe(&name), bytes));
    }
    if out.is_empty() { Err(tr("It has no attachments", "No tiene archivos adjuntos").into()) } else { Ok(unique(out)) }
}

/// El texto de una cadena de PDF, que puede ir en UTF-16.
pub fn string(object: &Object) -> Option<String> {
    lopdf::decode_text_string(object).ok()
}

/// `D:20260131093000+01'00'` es 2026-01-31 09:30.
fn date(text: &str) -> String {
    let n = text.trim_start_matches("D:");
    let digits = n.bytes().take_while(u8::is_ascii_digit).count();
    let part = |from: usize, to: usize| if digits >= to { &n[from..to] } else { "01" };
    match digits {
        ..4 => text.into(),
        4..12 => format!("{}-{}-{}", part(0, 4), part(4, 6), part(6, 8)),
        _ => format!("{}-{}-{} {}:{}", part(0, 4), part(4, 6), part(6, 8), part(8, 10), part(10, 12)),
    }
}

fn info(doc: &Document) -> Dictionary {
    let found = doc.trailer.get(b"Info").ok().and_then(|info| doc.dereference(info).ok()?.1.as_dict().ok().cloned());
    found.unwrap_or_default()
}

fn yes(is: bool) -> &'static str {
    if is { tr("Yes", "Sí") } else { "No" }
}

fn inspect(given: &Given, doc: &Document) -> Rows {
    let mut rows = Rows::new();
    let pages = doc.get_pages();
    row(&mut rows, tr("Pages", "Páginas"), pages.len());
    row(&mut rows, tr("Size", "Tamaño"), files::size(given.bytes.len() as u64));
    row(&mut rows, tr("Version", "Versión"), &doc.version);
    let info = info(doc);
    let read = |key: &[u8]| info.get(key).ok().and_then(|v| string(doc.dereference(v).ok()?.1)).unwrap_or_default();
    row(&mut rows, tr("Title", "Título"), read(b"Title"));
    row(&mut rows, tr("Author", "Autor"), read(b"Author"));
    row(&mut rows, tr("Subject", "Asunto"), read(b"Subject"));
    row(&mut rows, tr("Keywords", "Palabras clave"), read(b"Keywords"));
    row(&mut rows, tr("Written with", "Escrito con"), read(b"Creator"));
    row(&mut rows, tr("Converted with", "Convertido con"), read(b"Producer"));
    row(&mut rows, tr("Created", "Creado"), date(&read(b"CreationDate")));
    row(&mut rows, tr("Changed", "Modificado"), date(&read(b"ModDate")));
    if let Some(first) = pages.values().next() {
        row(&mut rows, tr("First page", "Primera página"), measure(Leaf::of(doc, *first).size()));
    }
    if let Some(state) = &doc.encryption_state {
        let allowed = state.permissions();
        let names = [
            (Permissions::PRINTABLE, tr("print", "imprimir")),
            (Permissions::COPYABLE, tr("copy", "copiar")),
            (Permissions::MODIFIABLE, tr("change", "cambiar")),
            (Permissions::ANNOTABLE, tr("comment", "comentar")),
        ];
        let names: Vec<&str> = names.into_iter().filter(|(flag, _)| allowed.contains(*flag)).map(|(_, name)| name).collect();
        let names = if names.is_empty() { tr("nothing", "nada").into() } else { names.join(", ") };
        row(&mut rows, tr("Restricted; it allows", "Con restricciones; permite"), names);
    }
    let (mut links, mut comments, mut fields) = (0, 0, 0);
    for page in pages.values() {
        for note in doc.get_page_annotations(*page).unwrap_or_default() {
            match note.get(b"Subtype").and_then(Object::as_name) {
                Ok(b"Link") => links += 1,
                Ok(b"Widget") => fields += 1,
                Ok(b"Popup") | Err(_) => {}
                Ok(_) => comments += 1,
            }
        }
    }
    row(&mut rows, tr("Links", "Enlaces"), links);
    row(&mut rows, tr("Notes and marks", "Notas y marcas"), comments);
    row(&mut rows, tr("Form fields", "Campos de formulario"), fields);
    row(&mut rows, tr("Attachments", "Adjuntos"), specs(doc).count());
    let dicts = || doc.objects.values().filter_map(|object| object.as_dict().ok());
    let marks = dicts().filter(|dict| dict.has(b"Title") && dict.has(b"Parent") && (dict.has(b"Dest") || dict.has(b"A"))).count();
    row(&mut rows, tr("Bookmarks", "Marcadores"), marks);
    row(&mut rows, tr("Digital signatures", "Firmas digitales"), dicts().filter(|dict| dict.has(b"ByteRange")).count());
    row(&mut rows, tr("Runs JavaScript", "Ejecuta JavaScript"), yes(dicts().any(|dict| dict.has(b"JS"))));
    let catalog = doc.catalog().ok();
    row(
        &mut rows,
        tr("Tagged for screen readers", "Etiquetado para lectores de pantalla"),
        yes(catalog.is_some_and(|c| c.has(b"StructTreeRoot"))),
    );
    let language = catalog.and_then(|c| string(doc.dereference(c.get(b"Lang").ok()?).ok()?.1)).unwrap_or_default();
    row(&mut rows, tr("Language", "Idioma"), language);
    rows
}

/// Quita quién, cuándo y con qué se hizo, también de las fotos de dentro.
pub fn clean(doc: &mut Document) {
    doc.trailer.remove(b"Info");
    // El identificador permite saber que dos archivos salieron del mismo.
    doc.trailer.remove(b"ID");
    for object in doc.objects.values_mut() {
        let dict = match object {
            Object::Dictionary(dict) => dict,
            Object::Stream(stream) => {
                if stream.filters().is_ok_and(|filters| filters == [b"DCTDecode"])
                    && let Ok(clean) = images::strip(&stream.content)
                {
                    stream.set_content(clean);
                }
                &mut stream.dict
            }
            _ => continue,
        };
        for key in ["Metadata", "PieceInfo", "LastModified"] {
            dict.remove(key.as_bytes());
        }
    }
}

fn weight(given: &Given, doc: &Document) -> Rows {
    let total = given.bytes.len();
    let mut kinds: HashSet<(ObjectId, usize)> = HashSet::new();
    for object in doc.objects.values() {
        let Ok(dict) = object.as_dict().or_else(|_| object.as_stream().map(|stream| &stream.dict)) else { continue };
        for (key, value) in dict {
            let kind = match key.as_slice() {
                b"FontFile" | b"FontFile2" | b"FontFile3" | b"ToUnicode" => 1,
                b"Contents" => 2,
                b"Metadata" => 3,
                b"EF" => 4,
                _ => continue,
            };
            match value {
                Object::Reference(id) => drop(kinds.insert((*id, kind))),
                Object::Array(ids) => kinds.extend(ids.iter().filter_map(|id| Some((id.as_reference().ok()?, kind)))),
                Object::Dictionary(files) => {
                    kinds.extend(files.iter().filter_map(|(_, id)| Some((id.as_reference().ok()?, kind))))
                }
                _ => {}
            }
        }
    }
    let kinds: BTreeMap<ObjectId, usize> = kinds.into_iter().collect();
    let mut parts = [0; 6];
    let mut large: Vec<(usize, String)> = Vec::new();
    for (id, object) in &doc.objects {
        let Ok(stream) = object.as_stream() else { continue };
        let bytes = stream.content.len();
        let kind = match kinds.get(id) {
            _ if press::is_image(object) => 0,
            Some(kind) => *kind,
            None if is(&stream.dict, b"Subtype", b"Form") => 2,
            None => 5,
        };
        parts[kind] += bytes;
        if kind == 0 {
            let side = |key: &[u8]| stream.dict.get(key).ok().and_then(|n| doc.dereference(n).ok()?.1.as_i64().ok()).unwrap_or(0);
            large.push((bytes, format!("{} {} × {}", tr("Image", "Imagen"), side(b"Width"), side(b"Height"))));
        }
    }
    // Lo que no está dentro de ningún bloque: índice, páginas y enlaces.
    parts[5] += total.saturating_sub(parts.iter().sum());
    let names = [
        tr("Images", "Imágenes"),
        tr("Fonts", "Letras"),
        tr("Text and drawings", "Texto y dibujos"),
        tr("Metadata", "Metadatos"),
        tr("Attachments", "Adjuntos"),
        tr("Structure and others", "Estructura y otros"),
    ];
    let mut parts: Vec<(usize, &str)> = parts.into_iter().zip(names).filter(|part| part.0 > 0).collect();
    parts.sort_by_key(|part| std::cmp::Reverse(part.0));
    let mut rows = Rows::new();
    row(&mut rows, tr("Size", "Tamaño"), files::size(total as u64));
    for (bytes, name) in parts {
        row(&mut rows, name, format!("{} · {:.1} %", files::size(bytes as u64), bytes as f64 / total.max(1) as f64 * 100.0));
    }
    large.sort_by_key(|image| std::cmp::Reverse(image.0));
    for (bytes, name) in large.into_iter().take(8) {
        row(&mut rows, &name, files::size(bytes as u64));
    }
    rows
}

/// Un objeto en una línea.
fn short(object: &Object) -> String {
    match object {
        Object::Null => "null".into(),
        Object::Boolean(b) => b.to_string(),
        Object::Integer(n) => n.to_string(),
        Object::Real(n) => n.to_string(),
        Object::Name(name) => format!("/{}", String::from_utf8_lossy(name)),
        Object::String(..) => format!("\"{}\"", string(object).unwrap_or_default().chars().take(60).collect::<String>()),
        Object::Array(items)
            if items.len() <= 6 && !items.iter().any(|i| matches!(i, Object::Reference(_) | Object::Dictionary(_))) =>
        {
            format!("[{}]", items.iter().map(short).collect::<Vec<_>>().join(" "))
        }
        Object::Array(items) => format!("[{}]", items.len()),
        Object::Dictionary(dict) => format!("<<{}>>", dict.len()),
        Object::Stream(stream) => format!("{} {}", tr("stream of", "bloque de"), files::size(stream.content.len() as u64)),
        Object::Reference((id, _)) => format!("#{id}"),
    }
}

fn tree(doc: &Document) -> String {
    const MOST: usize = 4000;
    fn enter(doc: &Document, name: &str, object: &Object, depth: usize, seen: &mut HashSet<ObjectId>, out: &mut Vec<String>) {
        if out.len() >= MOST {
            return;
        }
        let pad = "  ".repeat(depth);
        let (number, target) = match object {
            Object::Reference(id) => match doc.get_object(*id) {
                Ok(target) if seen.insert(*id) => (format!(" #{}", id.0), target),
                Ok(_) => return out.push(format!("{pad}{name}: #{} {}", id.0, tr("(above)", "(más arriba)"))),
                Err(_) => return out.push(format!("{pad}{name}: #{} {}", id.0, tr("(missing)", "(no está)"))),
            },
            object => (String::new(), object),
        };
        out.push(format!("{pad}{name}:{number} {}", short(target)));
        let dict = match target {
            Object::Dictionary(dict) => dict,
            Object::Stream(stream) => &stream.dict,
            Object::Array(items) if short(target) == format!("[{}]", items.len()) => {
                for (i, item) in items.iter().enumerate() {
                    enter(doc, &i.to_string(), item, depth + 1, seen, out);
                }
                return;
            }
            _ => return,
        };
        if depth > 24 {
            return;
        }
        // Hacia arriba no: se repetiría todo.
        for (key, value) in dict.iter().filter(|(key, _)| !matches!(key.as_slice(), b"Parent" | b"P" | b"Prev" | b"Length")) {
            enter(doc, &String::from_utf8_lossy(key), value, depth + 1, seen, out);
        }
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (key, value) in doc.trailer.iter().filter(|(key, _)| matches!(key.as_slice(), b"Root" | b"Info")) {
        enter(doc, &String::from_utf8_lossy(key), value, 0, &mut seen, &mut out);
    }
    if out.len() >= MOST {
        out.push(tr("… and more", "… y más").into());
    }
    out.join("\n")
}

fn measure((w, h): (f32, f32)) -> String {
    const PAPERS: [(&str, &str, f32, f32); 11] = [
        ("A0", "A0", 2383.9, 3370.4),
        ("A1", "A1", 1683.8, 2383.9),
        ("A2", "A2", 1190.6, 1683.8),
        ("A3", "A3", 841.9, 1190.6),
        ("A4", "A4", 595.3, 841.9),
        ("A5", "A5", 419.5, 595.3),
        ("A6", "A6", 297.6, 419.5),
        ("Letter", "Carta", 612.0, 792.0),
        ("Legal", "Oficio", 612.0, 1008.0),
        ("Tabloid", "Tabloide", 792.0, 1224.0),
        ("16:9 slides", "Diapositivas 16:9", 540.0, 960.0),
    ];
    let mm = |n: f32| n / 72.0 * 25.4;
    let (low, high) = (w.min(h), w.max(h));
    let known = PAPERS.iter().find(|paper| (paper.2 - low).abs() < 3.0 && (paper.3 - high).abs() < 3.0);
    let name = known.map(|(english, spanish, ..)| format!(" · {}", tr(english, spanish))).unwrap_or_default();
    let way = if (w - h).abs() < 1.0 {
        tr("square", "cuadrada")
    } else if w > h {
        tr("landscape", "apaisada")
    } else {
        tr("portrait", "vertical")
    };
    format!("{:.0} × {:.0} mm · {w:.0} × {h:.0} pt{name} · {way}", mm(w), mm(h))
}

fn sizes(doc: &Document) -> Rows {
    let pages: Vec<(usize, Leaf)> = doc.get_pages().into_values().map(|id| Leaf::of(doc, id)).enumerate().collect();
    let mut rows = Rows::new();
    row(&mut rows, tr("Pages", "Páginas"), pages.len());
    let same = |a: &(usize, Leaf), b: &(usize, Leaf)| {
        let ((aw, ah), (bw, bh)) = (a.1.size(), b.1.size());
        (aw - bw).abs() < 0.5 && (ah - bh).abs() < 0.5 && a.1.turn == b.1.turn
    };
    for group in pages.chunk_by(same) {
        let (first, last) = (group[0].0 + 1, group[group.len() - 1].0 + 1);
        let name = if first == last {
            format!("{} {first}", tr("Page", "Página"))
        } else {
            format!("{} {first}-{last}", tr("Pages", "Páginas"))
        };
        let turn = group[0].1.turn;
        let turned = if turn == 0 { String::new() } else { format!(" · {} {turn}°", tr("turned", "girada")) };
        row(&mut rows, &name, measure(group[0].1.size()) + &turned);
    }
    rows
}

fn version(given: &Given, doc: &Document) -> Rows {
    let mut rows = Rows::new();
    let head = &given.bytes[..given.bytes.len().min(1024)];
    let header = head.windows(5).position(|part| part == b"%PDF-").and_then(|at| head.get(at + 5..at + 8));
    let header = header.map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
    // La del catálogo manda si es posterior: así la cambian los programas que añaden al final.
    let catalog = doc.catalog().ok().and_then(|c| c.get(b"Version").ok()?.as_name().ok());
    let catalog = catalog.map(|name| String::from_utf8_lossy(name).into_owned()).unwrap_or_default();
    let real = header.clone().max(catalog);
    row(&mut rows, tr("Version", "Versión"), format!("PDF {real}"));
    let about = match real.as_str() {
        "1.0" => ("1993", tr("The first one", "La primera")),
        "1.1" => ("1996", tr("Links and passwords", "Enlaces y contraseñas")),
        "1.2" => ("1996", tr("Forms", "Formularios")),
        "1.3" => ("2000", tr("Digital signatures and JavaScript", "Firmas digitales y JavaScript")),
        "1.4" => ("2001", tr("Transparency and tags", "Transparencias y etiquetas")),
        "1.5" => ("2003", tr("Layers and better compression", "Capas y mejor compresión")),
        "1.6" => ("2004", tr("AES encryption and 3D", "Cifrado AES y 3D")),
        "1.7" => ("2006", tr("The ISO standard since 2008", "La norma ISO desde 2008")),
        "2.0" => ("2017", tr("256-bit AES encryption", "Cifrado AES de 256 bits")),
        _ => ("", ""),
    };
    row(&mut rows, tr("Year", "Año"), about.0);
    row(&mut rows, tr("It added", "Añadió"), about.1);
    if header != real {
        row(&mut rows, tr("The file starts as", "El archivo empieza como"), format!("PDF {header}"));
    }
    let fast = head.windows(11).any(|part| part == b"/Linearized");
    row(
        &mut rows,
        tr("Ready to open on the web before it finishes loading", "Preparado para abrirse en la web antes de cargar entero"),
        yes(fast),
    );
    let xmp = doc
        .catalog()
        .ok()
        .and_then(|c| doc.dereference(c.get(b"Metadata").ok()?).ok()?.1.as_stream().ok()?.get_plain_content().ok());
    let xmp = xmp.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
    let claims = |what: &str| {
        let found = regex::Regex::new(&format!(r#"{what}(?:>|=["'])\s*([0-9A-Za-z]+)"#)).expect("es fija");
        found.captures(&xmp).map(|found| found[1].to_owned())
    };
    if let Some(part) = claims("pdfaid:part") {
        row(
            &mut rows,
            tr("It says it is", "Dice que es"),
            format!("PDF/A-{part}{}", claims("pdfaid:conformance").unwrap_or_default().to_lowercase()),
        );
    }
    if let Some(part) = claims("pdfuaid:part") {
        row(&mut rows, tr("Accessible, it says", "Accesible, según dice"), format!("PDF/UA-{part}"));
    }
    rows
}

fn fonts(doc: &Document) -> Result<Rows, String> {
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    let mut read = |font: &Dictionary| {
        let kind = font.get(b"Subtype").and_then(Object::as_name).unwrap_or(b"?");
        // Las CID son una parte de otra, que es la que cuenta.
        if kind.starts_with(b"CIDFont") {
            return;
        }
        let below = font.get(b"DescendantFonts").ok().and_then(|below| doc.dereference(below).ok()?.1.as_array().ok()?.first());
        let below = below.and_then(|below| doc.dereference(below).ok()?.1.as_dict().ok()).unwrap_or(font);
        let about = below.get(b"FontDescriptor").ok().and_then(|about| doc.dereference(about).ok()?.1.as_dict().ok());
        let inside = kind == b"Type3" || about.is_some_and(|a| a.has(b"FontFile") || a.has(b"FontFile2") || a.has(b"FontFile3"));
        let name = font.get(b"BaseFont").and_then(Object::as_name).unwrap_or(b"");
        let name = String::from_utf8_lossy(name).into_owned();
        let part = name.split_once('+').filter(|(tag, _)| tag.len() == 6 && tag.bytes().all(|c| c.is_ascii_uppercase()));
        let state = match (inside, part) {
            (true, Some(_)) => tr("inside, only the letters used", "dentro, solo las letras usadas"),
            (true, None) => tr("inside, complete", "dentro, completa"),
            _ => tr("not inside: each computer shows its own", "no va dentro: cada equipo pone la suya"),
        };
        let shown = part.map_or(name.as_str(), |(_, name)| name).to_owned();
        let shown = if shown.is_empty() { tr("Without a name", "Sin nombre").into() } else { shown };
        let kind = match kind {
            b"Type0" if is(below, b"Subtype", b"CIDFontType2") => "TrueType".into(),
            b"Type0" => "OpenType CFF".into(),
            other => String::from_utf8_lossy(other).into_owned(),
        };
        found.insert(shown, format!("{kind} · {state}"));
    };
    for object in doc.objects.values() {
        if let Ok(dict) = object.as_dict()
            && is(dict, b"Type", b"Font")
        {
            read(dict);
        }
    }
    for page in doc.get_pages().into_values() {
        // Las escritas dentro de la propia página no son objetos sueltos.
        doc.get_page_fonts(page).unwrap_or_default().values().for_each(|font| read(font));
    }
    if found.is_empty() {
        return Err(tr("It has no fonts: there is no text", "No usa letras: no tiene texto").into());
    }
    let mut rows = Rows::new();
    row(&mut rows, tr("Fonts", "Letras"), found.len());
    rows.extend(found);
    Ok(rows)
}

const GRAY: &str = "Gray";

fn color_name(doc: &Document, space: &Object, depth: usize) -> String {
    let Ok((_, space)) = doc.dereference(space) else { return "?".into() };
    let plain = |name: &[u8]| match name {
        b"DeviceRGB" | b"RGB" => "RGB".to_owned(),
        b"DeviceGray" | b"G" => GRAY.into(),
        b"DeviceCMYK" | b"CMYK" => "CMYK".into(),
        other => String::from_utf8_lossy(other).into_owned(),
    };
    let Object::Array(parts) = space else { return space.as_name().map_or("?".into(), plain) };
    let kind = parts.first().and_then(|kind| kind.as_name().ok()).unwrap_or(b"?");
    // Uno puede estar hecho sobre otro, y un archivo dañado, sobre sí mismo.
    let base = |i: usize| {
        if depth < 4 { parts.get(i).map(|base| color_name(doc, base, depth + 1)).unwrap_or_default() } else { "?".into() }
    };
    match kind {
        b"ICCBased" => {
            let profile = parts.get(1).and_then(|p| doc.dereference(p).ok()?.1.as_stream().ok());
            let n = profile.and_then(|p| p.dict.get(b"N").ok()?.as_i64().ok()).unwrap_or(0);
            format!(
                "ICC {}",
                match n {
                    1 => GRAY,
                    3 => "RGB",
                    4 => "CMYK",
                    _ => "?",
                }
            )
        }
        b"CalRGB" => "CalRGB".into(),
        b"Separation" => format!(
            "{} «{}»",
            tr("Spot ink", "Tinta directa"),
            parts.get(1).and_then(|n| n.as_name().ok()).map(String::from_utf8_lossy).unwrap_or_default()
        ),
        b"DeviceN" => tr("Several spot inks", "Varias tintas directas").into(),
        b"Indexed" | b"I" => format!("{} {}", base(1), tr("with a palette", "con paleta")),
        other => plain(other),
    }
}

fn colors(doc: &Document) -> Rows {
    // Cuántas imágenes lo usan y en qué páginas aparece en letras y dibujos.
    let mut found: BTreeMap<String, (usize, BTreeSet<usize>)> = BTreeMap::new();
    for image in doc.objects.values().filter(|object| press::is_image(object)).filter_map(|object| object.as_stream().ok()) {
        if let Ok(space) = image.dict.get(b"ColorSpace") {
            found.entry(color_name(doc, space, 0)).or_default().0 += 1;
        }
    }
    for (i, page) in doc.get_pages().into_values().enumerate() {
        let resources = doc.get_dictionary(page).ok().and_then(|page| inherited(&doc.objects, page, b"Resources"));
        let resources = resources.and_then(|r| doc.dereference(&r).ok()?.1.as_dict().ok().cloned()).unwrap_or_default();
        let mut contents = vec![(doc.get_page_content(page), resources.clone())];
        // Los dibujos que la página pone dentro de sí, un nivel: es donde están casi siempre.
        let drawings =
            resources.get(b"XObject").ok().and_then(|x| doc.dereference(x).ok()?.1.as_dict().ok().cloned()).unwrap_or_default();
        for (_, drawing) in &drawings {
            if let Ok((_, Object::Stream(drawing))) = doc.dereference(drawing)
                && is(&drawing.dict, b"Subtype", b"Form")
            {
                let own = drawing.dict.get(b"Resources").ok().and_then(|r| doc.dereference(r).ok()?.1.as_dict().ok().cloned());
                contents.push((drawing.get_plain_content().unwrap_or_default(), own.unwrap_or_default()));
            }
        }
        for (bytes, resources) in contents {
            let spaces = resources
                .get(b"ColorSpace")
                .ok()
                .and_then(|s| doc.dereference(s).ok()?.1.as_dict().ok().cloned())
                .unwrap_or_default();
            for operation in Content::decode(&bytes).map(|content| content.operations).unwrap_or_default() {
                let name = match operation.operator.as_str() {
                    "rg" | "RG" => "RGB".into(),
                    "g" | "G" => GRAY.into(),
                    "k" | "K" => "CMYK".into(),
                    "cs" | "CS" => {
                        let Some(name) = operation.operands.first() else { continue };
                        name.as_name()
                            .ok()
                            .and_then(|key| spaces.get(key).ok())
                            .map_or_else(|| color_name(doc, name, 0), |s| color_name(doc, s, 0))
                    }
                    _ => continue,
                };
                found.entry(name).or_default().1.insert(i + 1);
            }
        }
    }
    let mut rows = Rows::new();
    let all: Vec<String> = found.keys().map(|name| name.replace(GRAY, tr(GRAY, "Gris"))).collect();
    let all = if all.is_empty() { tr("Only black", "Solo negro").into() } else { all.join(", ") };
    row(&mut rows, tr("Color spaces", "Espacios de color"), all);
    for (name, (images, pages)) in found {
        let mut parts = Vec::new();
        if images > 0 {
            parts.push(format!("{images} {}", if images == 1 { tr("image", "imagen") } else { tr("images", "imágenes") }));
        }
        if !pages.is_empty() {
            let shown = pages.iter().take(12).map(usize::to_string).collect::<Vec<_>>().join(", ");
            let more = if pages.len() > 12 { "…" } else { "" };
            parts.push(format!("{} {shown}{more}", tr("text and drawings on pages", "texto y dibujos en las páginas")));
        }
        row(&mut rows, &name.replace(GRAY, tr(GRAY, "Gris")), parts.join(" · "));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::tests::sample;
    use crate::press::tests::{given, go};
    use lopdf::dictionary;

    fn rows(op: Op, inputs: &[Given]) -> String {
        crate::forms::tests::text(&go(op, inputs, &[]).unwrap())
    }

    #[test]
    fn text_words_and_html() {
        let input = [given(sample(&["Hola mundo", "Tercer dia"]))];
        assert_eq!(rows(Op::PdfText, &input), "Hola mundo\n\nTercer dia");
        assert!(rows(Op::PdfWords, &input).contains(": 4"));
        assert!(rows(Op::PdfHtml, &input).contains("<p>Hola mundo</p>"));
        assert!(go(Op::PdfText, &[given(sample(&[""]))], &[]).is_err());
    }

    #[test]
    fn differences() {
        let (a, b) = (|| given(sample(&["uno", "dos tres"])), given(sample(&["uno", "dos seis", "mas"])));
        assert!(rows(Op::PdfCompare, &[a(), a()]).contains(tr("None", "Ninguna")));
        let found = rows(Op::PdfCompare, &[a(), b]);
        assert!(found.starts_with(&format!("{}: 2\n", tr("Pages that change", "Páginas que cambian"))), "{found}");
        assert!(found.contains("2 / 3") && found.contains(tr("1 words removed, 1", "1 palabras quitadas, 1")), "{found}");
        assert!(go(Op::PdfCompare, &[a()], &[]).is_err());
    }

    #[test]
    fn attachments_stay_in_their_folder() {
        let mut doc = sample(&["a"]);
        for name in ["../../.bashrc", "C:\\x\\nota.txt", "NOTA.txt", ".."] {
            let file = doc.add_object(Stream::new(dictionary! {}, b"hola".to_vec()));
            let spec =
                dictionary! { "Type" => "Filespec", "F" => Object::string_literal(name), "EF" => dictionary! { "F" => file } };
            doc.add_object(spec);
        }
        let Answer::Files(files, _) = go(Op::PdfAttachments, &[given(doc)], &[]).unwrap() else { panic!() };
        assert_eq!(files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), [".bashrc", "nota.txt", "NOTA (2).txt", "file"]);
        assert!(files.iter().all(|file| file.1 == b"hola"));
    }

    #[test]
    fn what_it_says_of_itself() {
        let mut doc = sample(&["a", "b"]);
        let made =
            dictionary! { "Author" => lopdf::text_string("Ñoño"), "CreationDate" => Object::string_literal("D:20260131093000Z") };
        let made = doc.add_object(made);
        doc.trailer.set("Info", made);
        let input = [given(doc)];
        let found = rows(Op::PdfInspect, &input);
        assert!(found.contains("Ñoño") && found.contains("2026-01-31 09:30"), "{found}");
        assert!(rows(Op::PdfSizes, &input).contains("71 × 106 mm"), "{}", rows(Op::PdfSizes, &input));
        assert!(rows(Op::PdfVersion, &input).contains("PDF 1.5"));
        assert!(rows(Op::PdfFonts, &input).contains("Helvetica: Type1"));
        assert!(rows(Op::PdfTree, &input).contains("/Helvetica"));
        assert!(rows(Op::PdfWeight, &input).contains('%'));
        let Answer::Files(files, _) = go(Op::PdfClean, &input, &[]).unwrap() else { panic!() };
        let clean = Given { name: "b.pdf".into(), bytes: std::sync::Arc::new(files[0].1.clone()) };
        let found = rows(Op::PdfInspect, &[clean]);
        assert!(!found.contains("Ñoño") && !found.contains("2026-01-31"), "{found}");
    }

    #[test]
    fn pages_become_images() {
        let Answer::Files(files, _) =
            go(Op::PdfImages, &[given(sample(&["a", "b", "c"]))], &[(0, "1"), (1, "72"), (3, "2-")]).unwrap()
        else {
            panic!()
        };
        assert_eq!(files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["page-2.png", "page-3.png"]);
        assert_eq!(image::load_from_memory(&files[0].1).unwrap().to_rgb8().dimensions(), (200, 300));
        assert_eq!(date("D:2024"), "2024-01-01");
        assert_eq!(date("ayer"), "ayer");
    }
}
