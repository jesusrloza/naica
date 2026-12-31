//! Imágenes que entran y lo que sale de ellas: otra imagen, varias, iconos, un GIF o un texto.
use crate::design;
use crate::draw::{self, png};
use crate::forms::{Answer, Form};
use crate::images::{self, Opened};
use crate::lang::tr;
use crate::pixels::{self, blur, centered, noise, on_color, palette, rounded, stamp};
use crate::text;
use crate::tools::Op;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::imageops::{self, FilterType};
use image::{AnimationDecoder, Delay, ExtendedColorType, Frame, ImageFormat, Rgba, RgbaImage};
use std::io::Cursor;
use std::path::PathBuf;
use std::time::Duration;

pub struct Source {
    pub name: String,
    pub bytes: Vec<u8>,
    pub opened: Opened,
}

/// Cómo se llama y qué contiene.
pub type File = (String, Vec<u8>);

pub fn open(name: String, bytes: Vec<u8>) -> Result<Source, String> {
    let opened = images::open(&bytes).map_err(|e| format!("{name}: {e}"))?;
    Ok(Source { name, bytes, opened })
}

fn canvas(width: u32, height: u32, color: Option<[u8; 3]>) -> Result<RgbaImage, String> {
    if u64::from(width) * u64::from(height) > 268_000_000 || width == 0 || height == 0 {
        return Err(tr("The result is too large", "El resultado es demasiado grande").into());
    }
    Ok(RgbaImage::from_pixel(width, height, color.map_or(Rgba([0; 4]), |[r, g, b]| Rgba([r, g, b, 255]))))
}

fn scaled(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    if image.dimensions() == (width, height) {
        image.clone()
    } else {
        imageops::resize(image, width.max(1), height.max(1), FilterType::Lanczos3)
    }
}

/// Dentro de esas medidas, sin deformarla ni ampliarla.
fn inside(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let scale = (width as f32 / image.width() as f32).min(height as f32 / image.height() as f32).min(1.0);
    scaled(image, (image.width() as f32 * scale).round() as u32, (image.height() as f32 * scale).round() as u32)
}

/// Abre las que hacen falta. Para una hoja de contactos se reducen al momento: cien fotos enteras no caben en memoria.
pub fn gather(form: &Form, paths: &[PathBuf]) -> Result<Vec<Source>, String> {
    let mut points = 0;
    let mut out = Vec::new();
    for path in paths {
        let name = crate::files::name(path);
        let bytes = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
        let mut source = open(name, bytes)?;
        if form.op == Op::ContactSheet {
            let cell = form.whole(1, 32, 2000)? as u32;
            source.opened.picture = inside(&source.opened.picture, cell, cell);
            source.bytes = Vec::new();
        }
        points += u64::from(source.opened.picture.width()) * u64::from(source.opened.picture.height());
        if points > 500_000_000 {
            return Err(tr(
                "They are too many or too large to do at once",
                "Son demasiadas, o demasiado grandes, para hacerlas a la vez",
            )
            .into());
        }
        out.push(source);
    }
    Ok(out)
}

/// Un ICO con cada medida en PNG, que es lo que leen los navegadores y Windows desde Vista.
pub fn ico(image: &RgbaImage, sizes: &[u32]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let frames = sizes.iter().map(|size| {
        let small = square(image, *size);
        IcoFrame::as_png(small.as_raw(), *size, *size, ExtendedColorType::Rgba8)
    });
    let frames = frames.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    IcoEncoder::new(&mut out).encode_images(&frames).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Entera y centrada en un cuadrado, con transparencia donde falte.
fn square(image: &RgbaImage, size: u32) -> RgbaImage {
    let scale = size as f32 / image.width().max(image.height()) as f32;
    let small = scaled(image, (image.width() as f32 * scale).round() as u32, (image.height() as f32 * scale).round() as u32);
    let mut out = RgbaImage::new(size, size);
    pixels::over(
        &mut out,
        &small,
        i64::from((size - small.width().min(size)) / 2),
        i64::from((size - small.height().min(size)) / 2),
    );
    out
}

fn favicon(image: &RgbaImage) -> Result<Vec<File>, String> {
    let mut files = vec![("favicon.ico".to_owned(), ico(image, &[16, 32, 48])?)];
    for (name, size) in
        [("favicon-16x16", 16), ("favicon-32x32", 32), ("android-chrome-192x192", 192), ("android-chrome-512x512", 512)]
    {
        files.push((format!("{name}.png"), png(&square(image, size))?));
    }
    // iOS pinta de negro lo transparente.
    files.push(("apple-touch-icon.png".into(), png(&on_color(square(image, 180), [255; 3]))?));
    let manifest = r##"{
  "name": "",
  "icons": [
    { "src": "/android-chrome-192x192.png", "sizes": "192x192", "type": "image/png" },
    { "src": "/android-chrome-512x512.png", "sizes": "512x512", "type": "image/png" }
  ],
  "theme_color": "#ffffff",
  "background_color": "#ffffff",
  "display": "standalone"
}
"##;
    files.push(("site.webmanifest".into(), manifest.into()));
    let html = "<link rel=\"icon\" href=\"/favicon.ico\" sizes=\"48x48\">\n<link rel=\"icon\" type=\"image/png\" sizes=\"32x32\" href=\"/favicon-32x32.png\">\n<link rel=\"icon\" type=\"image/png\" sizes=\"16x16\" href=\"/favicon-16x16.png\">\n<link rel=\"apple-touch-icon\" href=\"/apple-touch-icon.png\">\n<link rel=\"manifest\" href=\"/site.webmanifest\">\n";
    files.push(("head.html".into(), html.into()));
    Ok(files)
}

fn app_icons(form: &Form, image: &RgbaImage) -> Result<(Vec<File>, RgbaImage), String> {
    let background = form.color(0)?;
    let room = 1024 - 2 * (1024.0 * form.number(1)? / 100.0) as u32;
    let mut whole = canvas(1024, 1024, Some(background))?;
    let picture = square(image, room.max(64));
    let edge = i64::from((1024 - picture.width()) / 2);
    pixels::over(&mut whole, &picture, edge, edge);
    let mut files = Vec::new();
    for size in [1024, 180, 167, 152, 120, 87, 80, 76, 60, 58, 40, 29, 20] {
        files.push((format!("ios/icon-{size}.png"), png(&scaled(&whole, size, size))?));
    }
    for (name, size) in [("mdpi", 48), ("hdpi", 72), ("xhdpi", 96), ("xxhdpi", 144), ("xxxhdpi", 192)] {
        files.push((
            format!("android/mipmap-{name}/ic_launcher.png"),
            png(&rounded(scaled(&whole, size, size), size as f32 * 0.18))?,
        ));
    }
    files.push(("android/play-store-512.png".into(), png(&scaled(&whole, 512, 512))?));
    for size in [16, 32, 64, 128, 256, 512, 1024] {
        files.push((format!("desktop/icon-{size}.png"), png(&rounded(scaled(&whole, size, size), size as f32 * 0.2))?));
    }
    files.push(("desktop/icon.ico".into(), ico(&rounded(whole.clone(), 200.0), &[16, 24, 32, 48, 64, 128, 256])?));
    Ok((files, whole))
}

fn frames(source: &Source) -> Result<Vec<Frame>, String> {
    let error = |e: image::ImageError| e.to_string();
    let bytes = Cursor::new(&source.bytes);
    match source.opened.format {
        ImageFormat::Gif => GifDecoder::new(bytes).map_err(error)?.into_frames().collect_frames().map_err(error),
        ImageFormat::WebP => {
            let webp = image::codecs::webp::WebPDecoder::new(bytes).map_err(error)?;
            if webp.has_animation() {
                webp.into_frames().collect_frames().map_err(error)
            } else {
                Ok(vec![Frame::new(source.opened.picture.clone())])
            }
        }
        _ => Ok(vec![Frame::new(source.opened.picture.clone())]),
    }
}

fn gif(form: &Form, sources: &[Source]) -> Result<Vec<u8>, String> {
    let first = &sources[0].opened.picture;
    let width = form.whole(1, 16, 4000)? as u32;
    let height = ((f64::from(first.height()) * f64::from(width) / f64::from(first.width())).round() as u32).clamp(1, 4000);
    let delay = Delay::from_saturating_duration(Duration::from_millis(form.whole(0, 20, 60_000)? as u64));
    let mut all = Vec::new();
    for source in sources {
        let parts = frames(source)?;
        // Un GIF que se añade conserva su ritmo.
        let moving = parts.len() > 1;
        all.extend(parts.into_iter().map(|frame| (if moving { frame.delay() } else { delay }, frame.into_buffer())));
    }
    if form.check(3) {
        let back: Vec<_> = all.iter().rev().skip(1).take(all.len().saturating_sub(2)).cloned().collect();
        all.extend(back);
    }
    let mut out = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut out, 10);
        if form.check(2) {
            encoder.set_repeat(Repeat::Infinite).map_err(|e| e.to_string())?;
        }
        for (delay, picture) in all {
            // Las que tienen otra forma van enteras y centradas.
            let mut frame = canvas(width, height, Some([255; 3]))?;
            let scale = (width as f32 / picture.width() as f32).min(height as f32 / picture.height() as f32);
            let small = scaled(
                &picture,
                (picture.width() as f32 * scale).round() as u32,
                (picture.height() as f32 * scale).round() as u32,
            );
            pixels::over(
                &mut frame,
                &small,
                i64::from(width.saturating_sub(small.width()) / 2),
                i64::from(height.saturating_sub(small.height()) / 2),
            );
            encoder.encode_frame(Frame::from_parts(frame, 0, 0, delay)).map_err(|e| e.to_string())?;
        }
    }
    Ok(out)
}

/// Cuántas filas del final de `a` se repiten al principio de `b`.
// shortcut: una barra fija arriba o abajo en cada captura lo confunde; si se usa mucho así, ignorar las franjas iguales.
fn overlap(a: &RgbaImage, b: &RgbaImage) -> u32 {
    const PARTS: usize = 48;
    let rows = |image: &RgbaImage| -> Vec<[f32; PARTS]> {
        let width = image.width() as usize;
        let row = |bytes: &[u8]| {
            let (mut sums, mut counts) = ([0.0; PARTS], [0.0f32; PARTS]);
            for (x, p) in bytes.as_chunks::<4>().0.iter().enumerate() {
                sums[x * PARTS / width] += f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2]);
                counts[x * PARTS / width] += 3.0;
            }
            std::array::from_fn(|i| sums[i] / counts[i].max(1.0))
        };
        image.chunks_exact(width * 4).map(row).collect()
    };
    let (a, b) = (rows(a), rows(b));
    let same = |x: &[f32; PARTS], y: &[f32; PARTS]| x.iter().zip(y).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max) < 6.0;
    let found = (8..=a.len().min(b.len())).rev().find(|size| {
        let (end, start) = (&a[a.len() - size..], &b[..*size]);
        // Dos franjas lisas se parecen siempre: tiene que haber algo dibujado.
        end.iter().zip(start).all(|(x, y)| same(x, y)) && end.iter().any(|row| !same(row, &end[0]))
    });
    found.unwrap_or(0) as u32
}

/// Una detrás de otra, hacia abajo o hacia la derecha.
fn join(form: &Form, sources: &[Source]) -> Result<RgbaImage, String> {
    let across = form.choice(0) == 1;
    // Todo se hace en vertical; en horizontal, con las imágenes giradas.
    let turned = |image: &RgbaImage| if across { imageops::rotate90(&imageops::flip_vertical(image)) } else { image.clone() };
    let mut parts: Vec<RgbaImage> = sources.iter().map(|source| turned(&source.opened.picture)).collect();
    let stitch = form.op == Op::Stitch;
    let (gap, color, same) =
        if stitch { (0, None, true) } else { (form.whole(1, 0, 2000)? as u32, Some(form.color(2)?), form.check(3)) };
    if same {
        let width = parts.iter().map(RgbaImage::width).min().unwrap_or(1);
        parts = parts
            .iter()
            .map(|part| {
                scaled(part, width, (f64::from(part.height()) * f64::from(width) / f64::from(part.width())).round() as u32)
            })
            .collect();
    }
    if stitch && form.check(1) {
        for i in 1..parts.len() {
            let cut = overlap(&parts[i - 1], &parts[i]).min(parts[i].height() - 1);
            parts[i] = imageops::crop_imm(&parts[i], 0, cut, parts[i].width(), parts[i].height() - cut).to_image();
        }
    }
    let width = parts.iter().map(RgbaImage::width).max().unwrap_or(1);
    let height =
        parts.iter().map(RgbaImage::height).fold(0u32, u32::saturating_add).saturating_add(gap * (parts.len() as u32 - 1));
    let mut out = canvas(width, height, color)?;
    let mut y = 0;
    for part in &parts {
        pixels::over(&mut out, part, i64::from((width - part.width()) / 2), y);
        y += i64::from(part.height() + gap);
    }
    Ok(turned(&out))
}

fn contact_sheet(form: &Form, sources: &[Source]) -> Result<RgbaImage, String> {
    let (columns, cell) = (form.whole(0, 1, 50)? as u32, form.whole(1, 32, 2000)? as u32);
    let (gap, names) = (form.whole(2, 0, 500)? as u32, form.check(4));
    let size = (cell as f32 / 14.0).max(9.0);
    let label = if names { (size * 1.8) as u32 } else { 0 };
    let columns = columns.min(sources.len() as u32);
    let rows = (sources.len() as u32).div_ceil(columns);
    let background = form.color(3)?;
    let mut out = canvas(columns * (cell + gap) + gap, rows * (cell + label + gap) + gap, Some(background))?;
    let ink = if background.iter().map(|c| u32::from(*c)).sum::<u32>() > 380 { "#222" } else { "#eee" };
    let mut body = String::new();
    for (i, source) in sources.iter().enumerate() {
        let (x, y) = (gap + i as u32 % columns * (cell + gap), gap + i as u32 / columns * (cell + label + gap));
        let small = inside(&source.opened.picture, cell, cell);
        pixels::over(&mut out, &small, i64::from(x + (cell - small.width()) / 2), i64::from(y + (cell - small.height()) / 2));
        let mut name = source.name.clone();
        while draw::width(&name, size) > cell as f32 && name.pop().is_some() {}
        body += &format!(r#"<text x="{}" y="{}">{}</text>"#, x + cell / 2, (y + cell) as f32 + size * 1.3, draw::escape(&name));
    }
    if names {
        stamp(&mut out, &format!(r#"<g font-size="{size}" fill="{ink}" text-anchor="middle">{body}</g>"#))?;
    }
    Ok(out)
}

fn sprites(form: &Form, sources: &[Source]) -> Result<(Vec<File>, RgbaImage), String> {
    let (columns, gap) = (form.whole(0, 1, 100)?.min(sources.len()) as u32, form.whole(1, 0, 200)? as u32);
    let pictures = || sources.iter().map(|source| &source.opened.picture);
    let width = pictures().map(RgbaImage::width).max().unwrap_or(1);
    let height = pictures().map(RgbaImage::height).max().unwrap_or(1);
    let side = |count: u32, size: u32| count.checked_mul(size + gap).map(|n| n - gap).unwrap_or(u32::MAX);
    let mut out = canvas(side(columns, width), side((sources.len() as u32).div_ceil(columns), height), None)?;
    let mut css = String::from(".sprite { display: inline-block; background: url(\"sprites.png\") no-repeat; }\n");
    let mut places = serde_json::Map::new();
    for (i, source) in sources.iter().enumerate() {
        let (x, y) = (i as u32 % columns * (width + gap), i as u32 / columns * (height + gap));
        let (w, h) = source.opened.picture.dimensions();
        pixels::over(&mut out, &source.opened.picture, x.into(), y.into());
        let mut name = text::slug(source.name.rsplit_once('.').map_or(&source.name, |(stem, _)| stem));
        if name.is_empty() || places.contains_key(&name) {
            name += &format!("-{}", i + 1);
        }
        css += &format!(".sprite-{name} {{ width: {w}px; height: {h}px; background-position: -{x}px -{y}px; }}\n");
        places.insert(name, serde_json::json!({"x": x, "y": y, "width": w, "height": h}));
    }
    let list = serde_json::to_vec_pretty(&places).map_err(|e| e.to_string())?;
    Ok((vec![("sprites.png".into(), png(&out)?), ("sprites.css".into(), css.into()), ("sprites.json".into(), list)], out))
}

fn compare(form: &Form, sources: &[Source]) -> Result<Answer, String> {
    let [first, second, ..] = sources else { return Err(tr("Add two images", "Añade dos imágenes").into()) };
    let (a, b) = (&first.opened.picture, &second.opened.picture);
    let b = &scaled(b, a.width(), a.height());
    let (width, height) = a.dimensions();
    let mut out = a.clone();
    match form.choice(0) {
        0 => {
            let cut = (f64::from(width) * form.number(1)? / 100.0) as u32;
            let line = (width / 400).max(1);
            for (x, y, p) in out.enumerate_pixels_mut().filter(|(x, ..)| *x >= cut) {
                *p = if x < cut + line { Rgba([255, 0, 128, 255]) } else { *b.get_pixel(x, y) };
            }
        }
        1 => {
            out = canvas(width.saturating_mul(2).saturating_add(width / 50), height, None)?;
            pixels::over(&mut out, a, 0, 0);
            pixels::over(&mut out, b, i64::from(width + width / 50), 0);
        }
        _ => {
            let tolerance = form.number(2)?.clamp(0.0, 255.0) as u8;
            for (p, other) in out.pixels_mut().zip(b.pixels()) {
                let far = (0..4).map(|i| p[i].abs_diff(other[i])).max().unwrap_or(0);
                // Lo igual queda como un fantasma, para saber dónde está cada diferencia.
                let ghost = (u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2])) / 5;
                *p = if far > tolerance {
                    Rgba([255, 255 - far, 128, 255])
                } else {
                    Rgba([ghost as u8, ghost as u8, ghost as u8, 255])
                };
            }
        }
    }
    Ok(Answer::Image(out))
}

/// Cuánto cambia, según el dibujo de las diferencias de `compare`: lo igual es gris, y lo distinto nunca lo es.
pub fn changed(differences: &RgbaImage) -> String {
    let count = differences.pixels().filter(|p| p[0] != p[2]).count();
    let part = count as f64 * 100.0 / f64::from(differences.width()) / f64::from(differences.height());
    let points = if count == 1 { tr("pixel", "píxel") } else { tr("pixels", "píxeles") };
    match count {
        0 => tr("No differences", "Sin diferencias").into(),
        _ if part < 0.01 => format!("< 0.01 % {} ({count} {points})", tr("different", "distinto")),
        _ => format!("{part:.2} % {} ({count} {points})", tr("different", "distinto")),
    }
}

fn ascii(form: &Form, image: &RgbaImage) -> Result<Answer, String> {
    let columns = form.whole(0, 10, 400)? as u32;
    // Una letra es el doble de alta que de ancha.
    let rows = ((f64::from(image.height()) * f64::from(columns) / f64::from(image.width()) / 2.0).round() as u32).clamp(1, 2000);
    let small = scaled(&on_color(image.clone(), if form.check(1) { [255; 3] } else { [0; 3] }), columns, rows);
    let letters: Vec<char> = if form.check(1) { "@%#*+=-:. " } else { " .:-=+*#%@" }.chars().collect();
    let letter = |p: &Rgba<u8>| {
        let light = 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]);
        letters[(light / 256.0 * letters.len() as f32) as usize]
    };
    let lines: Vec<String> = small.rows().map(|row| row.map(letter).collect::<String>().trim_end().to_owned()).collect();
    Ok(Answer::Text(lines.join("\n"), String::new()))
}

fn split(form: &Form, source: &Source) -> Result<(Vec<File>, RgbaImage), String> {
    let image = &source.opened.picture;
    let (rows, columns) = (form.whole(0, 1, 50)? as u32, form.whole(1, 1, 50)? as u32);
    if rows > image.height() || columns > image.width() {
        return Err(tr("There are more parts than pixels", "Hay más partes que píxeles").into());
    }
    let cut = |i: u32, count: u32, size: u32| (u64::from(size) * u64::from(i) / u64::from(count)) as u32;
    let mut files = Vec::new();
    let mut preview = image.clone();
    for row in 0..rows {
        for column in 0..columns {
            let (x, y) = (cut(column, columns, image.width()), cut(row, rows, image.height()));
            let (right, bottom) = (cut(column + 1, columns, image.width()), cut(row + 1, rows, image.height()));
            let part = imageops::crop_imm(image, x, y, right - x, bottom - y).to_image();
            let (bytes, extension) = images::save(part, &source.opened)?;
            files.push((format!("{}-{}.{extension}", row + 1, column + 1), bytes));
        }
    }
    let line = (image.width().max(image.height()) / 300).max(1);
    let near = |at: u32, count: u32, size: u32| (1..count).any(|i| at.abs_diff(cut(i, count, size)) < line);
    for (x, y, p) in preview.enumerate_pixels_mut() {
        if near(x, columns, image.width()) || near(y, rows, image.height()) {
            *p = Rgba([255, 0, 128, 255]);
        }
    }
    Ok((files, preview))
}

/// A la medida de una red: recortada, o entera sobre un fondo.
fn resize_for(form: &Form, image: &RgbaImage) -> Result<RgbaImage, String> {
    let (width, height) = design::SIZES[form.choice(0).min(design::SIZES.len() - 1)];
    if form.choice(1) == 0 {
        return Ok(scaled(&centered(image, width, height), width, height));
    }
    let mut out = if form.choice(1) == 1 {
        let back = scaled(&centered(image, width, height), width / 8, height / 8);
        on_color(scaled(&blur(&back, 6.0), width, height), [0; 3])
    } else {
        canvas(width, height, Some(form.color(2)?))?
    };
    let scale = (width as f32 / image.width() as f32).min(height as f32 / image.height() as f32);
    let small = scaled(image, (image.width() as f32 * scale).round() as u32, (image.height() as f32 * scale).round() as u32);
    pixels::over(
        &mut out,
        &small,
        (i64::from(width) - i64::from(small.width())) / 2,
        (i64::from(height) - i64::from(small.height())) / 2,
    );
    Ok(out)
}

fn profile(form: &Form, image: &RgbaImage) -> Result<RgbaImage, String> {
    let zoom = form.number(0)?.clamp(100.0, 400.0) / 100.0;
    let cut = centered(image, 1, 1);
    let side = ((f64::from(cut.width()) / zoom) as u32).max(1);
    // Hacia arriba, que es donde suele estar la cara.
    let part = imageops::crop_imm(&cut, (cut.width() - side) / 2, (cut.height() - side) / 3, side, side).to_image();
    let ring = (1024.0 * form.number(1)? / 100.0) as u32;
    let mut out = canvas(1024, 1024, Some(form.color(2)?))?;
    let picture = rounded(scaled(&part, 1024 - 2 * ring, 1024 - 2 * ring), if form.check(3) { f32::MAX } else { 0.0 });
    pixels::over(&mut out, &picture, ring.into(), ring.into());
    Ok(if form.check(3) { rounded(out, f32::MAX) } else { out })
}

/// Un marco dibujado alrededor de la imagen: ventana, teléfono o portátil.
pub fn mockup(form: &Form, image: &RgbaImage) -> Result<RgbaImage, String> {
    let (w, h) = (image.width() as f32, image.height() as f32);
    let device = matches!(form.op, Op::Phone | Op::Laptop);
    let (dark, back, pad) = (form.check(1), if device { 0 } else { 2 }, if device { 1 } else { 3 });
    form.color(back)?;
    // Las medidas salen del lado mayor, para que un marco pese igual en cualquier captura.
    let u = if form.op == Op::Phone { w / 40.0 } else { w / 100.0 };
    let edge = w.max(h) * form.number(pad)? as f32 / 100.0;
    let (bar, rim, radius) = match form.op {
        Op::Browser => (u * 5.6, 0.0, u * 1.2),
        Op::MacWindow => (u * 3.6, 0.0, u * 1.2),
        Op::WindowsWindow => (u * 3.4, 0.0, u * 0.9),
        Op::Phone => (0.0, u * 1.4, u * 5.5),
        _ => (0.0, u * 1.6, u * 1.8),
    };
    let base = if form.op == Op::Laptop { u * 3.0 } else { 0.0 };
    let wide = if form.op == Op::Laptop { u * 9.0 } else { 0.0 };
    let (full, tall) = (w + 2.0 * rim, h + bar + 2.0 * rim);
    let (width, height) = ((full + 2.0 * (edge + wide)).ceil(), (tall + base + 2.0 * edge).ceil());
    let mut out = canvas(width as u32, height as u32, None)?;
    let (x, y) = (edge + wide, edge);
    let (surface, ink, faint) = match (device, dark) {
        (true, _) => ("#111315", "#fff", "#2b2e31"),
        (_, true) => ("#26292c", "#e6e8ea", "#3a3e42"),
        _ => ("#eceef0", "#33373b", "#fff"),
    };
    let mut body = format!(r#"<rect width="{width}" height="{height}" fill="{}"/>"#, form.text(back));
    if form.check(pad + 1) {
        body = String::new();
    }
    body += &format!(
        r##"<filter id="s" x="-20%" y="-20%" width="140%" height="150%"><feGaussianBlur stdDeviation="{}"/></filter><rect x="{x}" y="{}" width="{full}" height="{tall}" rx="{radius}" fill="#000" opacity=".35" filter="url(#s)"/><rect x="{x}" y="{y}" width="{full}" height="{tall}" rx="{radius}" fill="{surface}"/>"##,
        u * 1.6,
        y + u * 1.2
    );
    let middle = y + bar / 2.0;
    let title = draw::escape(form.text(0));
    let size = u * 1.5;
    let baseline = middle + size * 0.35;
    match form.op {
        Op::Browser | Op::MacWindow => {
            for (i, color) in ["#ff5f57", "#febc2e", "#28c840"].iter().enumerate() {
                body += &format!(
                    r#"<circle cx="{}" cy="{middle}" r="{}" fill="{color}"/>"#,
                    x + u * (2.2 + 2.0 * i as f32),
                    u * 0.65
                );
            }
            if form.op == Op::Browser {
                body += &format!(
                    r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{faint}"/>"#,
                    x + u * 10.0,
                    middle - u * 1.6,
                    w - u * 14.0,
                    u * 3.2,
                    u * 1.6
                );
                body += &format!(r#"<text x="{}" y="{baseline}" font-size="{size}" fill="{ink}">{title}</text>"#, x + u * 12.0);
            } else {
                body += &format!(
                    r#"<text x="{}" y="{baseline}" font-size="{size}" fill="{ink}" text-anchor="middle">{title}</text>"#,
                    x + w / 2.0
                );
            }
        }
        Op::WindowsWindow => {
            body += &format!(r#"<text x="{}" y="{baseline}" font-size="{size}" fill="{ink}">{title}</text>"#, x + u * 1.6);
            let (r, end) = (u * 0.6, x + w);
            let [a, b, c] = [10.6, 6.6, 2.6].map(|far| end - u * far);
            body += &format!(
                r#"<path d="M{} {middle}h{}M{} {}h{}v{}h-{}zM{} {}l{} {}m0 -{}l-{} {}" fill="none" stroke="{ink}" stroke-width="{}"/>"#,
                a - r,
                r * 2.0,
                b - r,
                middle - r,
                r * 2.0,
                r * 2.0,
                r * 2.0,
                c - r,
                middle - r,
                r * 2.0,
                r * 2.0,
                r * 2.0,
                r * 2.0,
                r * 2.0,
                u * 0.14
            );
        }
        Op::Laptop => {
            let (left, top) = (x - wide, y + tall);
            let far = full + 2.0 * wide;
            body += &format!(
                r##"<path d="M{left} {top}h{far}v{}q0 {} -{} {}h-{}q-{} 0 -{} -{}z" fill="#c5c9cd"/><path d="M{} {top}h{}q0 {} -{} {}h-{}q-{} 0 -{} -{}z" fill="#9aa0a6"/>"##,
                base * 0.4,
                base * 0.6,
                base * 2.0,
                base * 0.6,
                far - base * 4.0,
                base * 2.0,
                base * 2.0,
                base * 0.6,
                left + far * 0.43,
                far * 0.14,
                base * 0.35,
                base * 0.35,
                base * 0.35,
                far * 0.14 - base * 0.7,
                base * 0.35,
                base * 0.35,
                base * 0.35
            );
        }
        _ => {}
    }
    stamp(&mut out, &body)?;
    let mut picture = image.clone();
    if device {
        picture = rounded(picture, (radius - rim).max(0.0));
    } else {
        // Solo las esquinas de abajo: se redondea una copia con la barra encima.
        let mut long = RgbaImage::from_pixel(image.width(), image.height() + radius as u32 + 1, Rgba([0, 0, 0, 255]));
        imageops::replace(&mut long, image, 0, i64::from(radius as u32 + 1));
        picture = imageops::crop_imm(&rounded(long, radius), 0, radius as u32 + 1, image.width(), image.height()).to_image();
    }
    pixels::over(&mut out, &picture, (x + rim).round() as i64, (y + bar + rim).round() as i64);
    if form.op == Op::Phone {
        stamp(
            &mut out,
            &format!(
                r##"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="#111315"/>"##,
                x + full / 2.0 - u * 5.0,
                y + rim + u * 1.1,
                u * 10.0,
                u * 2.8,
                u * 1.4
            ),
        )?;
    }
    Ok(out)
}

pub fn run(form: &Form, sources: &[Source]) -> Result<Answer, String> {
    let source = sources.first().ok_or_else(|| tr("Add an image", "Añade una imagen"))?;
    let image = &source.opened.picture;
    let files = |(files, preview)| Answer::Files(files, preview);
    Ok(match form.op {
        Op::Join | Op::Stitch => Answer::Image(join(form, sources)?),
        Op::ContactSheet => Answer::Image(contact_sheet(form, sources)?),
        Op::ImagesToPdf => crate::compose::images(form, sources)?,
        Op::Sprites => files(sprites(form, sources)?),
        Op::CompareImages => compare(form, sources)?,
        Op::GifMaker => {
            let bytes = gif(form, sources)?;
            Answer::Files(vec![("animation.gif".into(), bytes)], image.clone())
        }
        Op::SplitImage => files(split(form, source)?),
        Op::GifFrames => {
            let parts = frames(source)?;
            let width = parts.len().to_string().len();
            let made = parts.iter().enumerate().map(|(i, frame)| Ok((format!("{:0width$}.png", i + 1), png(frame.buffer())?)));
            Answer::Files(made.collect::<Result<_, String>>()?, image.clone())
        }
        Op::Favicon => files((favicon(image)?, square(image, 256))),
        Op::ToIco => {
            let sizes: Vec<u32> = [16, 24, 32, 48, 64, 128, 256]
                .into_iter()
                .filter(|size| *size as usize <= [48, 128, 256][form.choice(0).min(2)])
                .collect();
            files((vec![("icon.ico".into(), ico(image, &sizes)?)], square(image, 256)))
        }
        Op::AppIcons => files(app_icons(form, image)?),
        Op::AsciiArt => ascii(form, image)?,
        Op::ImageBase64 => {
            let kind = source.opened.format.to_mime_type();
            let kind = if source.opened.modern {
                if source.name.to_lowercase().ends_with("avif") { "image/avif" } else { "image/heic" }
            } else {
                kind
            };
            let data = format!("data:{kind};base64,{}", STANDARD.encode(&source.bytes));
            let text = match form.choice(0) {
                0 => data,
                1 => format!("<img src=\"{data}\" width=\"{}\" height=\"{}\" alt=\"\">", image.width(), image.height()),
                _ => format!("background-image: url(\"{data}\");"),
            };
            Answer::Text(text, String::new())
        }
        Op::ColorExtract => {
            let found = palette(image, form.whole(0, 2, 24)?);
            let row = |([r, g, b], part): ([u8; 3], f32)| {
                (format!("#{r:02X}{g:02X}{b:02X}"), format!("rgb({r}, {g}, {b}) · {:.0} %", part * 100.0))
            };
            Answer::Rows(found.into_iter().map(row).collect())
        }
        Op::ResizeFor => Answer::Image(resize_for(form, image)?),
        Op::Profile => Answer::Image(profile(form, image)?),
        Op::Browser | Op::MacWindow | Op::WindowsWindow | Op::Phone | Op::Laptop => Answer::Image(mockup(form, image)?),
        _ => Answer::Image(pixels::edit(form, image)?),
    })
}

/// Lo que se enseña: reducido, y con cuadros grises detrás de lo transparente.
pub fn preview(image: &RgbaImage, most: u32) -> RgbaImage {
    let mut small = if image.width().max(image.height()) > most {
        let scale = most as f32 / image.width().max(image.height()) as f32;
        imageops::thumbnail(
            image,
            ((image.width() as f32 * scale) as u32).max(1),
            ((image.height() as f32 * scale) as u32).max(1),
        )
    } else {
        image.clone()
    };
    for (x, y, p) in small.enumerate_pixels_mut().filter(|(.., p)| p[3] < 255) {
        let under = if (x / 10 + y / 10) % 2 == 0 { 235 } else { 205 };
        let alpha = u32::from(p[3]);
        *p = Rgba(
            [p[0], p[1], p[2]]
                .map(|c| ((u32::from(c) * alpha + under * (255 - alpha)) / 255) as u8)
                .into_iter()
                .chain([255])
                .collect::<Vec<_>>()
                .try_into()
                .expect("son cuatro"),
        );
    }
    small
}

/// Un punto al azar que siempre sale igual, para los dibujos con semilla.
pub fn random(seed: u32, i: u32) -> f32 {
    noise(i, seed, 7)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms;
    use crate::tools::{Kind, TOOLS};

    fn source(name: &str, image: &RgbaImage) -> Source {
        open(name.into(), png(image).unwrap()).unwrap()
    }

    fn go(op: Op, sources: &[Source], set: &[(usize, &str)]) -> Result<Answer, String> {
        let mut values = forms::defaults(op);
        set.iter().for_each(|(i, value)| values[*i] = (*value).into());
        run(&Form { op, values: &values }, sources)
    }

    fn image(op: Op, sources: &[Source], set: &[(usize, &str)]) -> RgbaImage {
        match go(op, sources, set).unwrap() {
            Answer::Image(image) => image,
            other => panic!("{other:?}"),
        }
    }

    /// Una «página» con filas distintas, de la que se hacen capturas.
    fn page(from: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(90, height, |x, y| {
            Rgba([(noise(x / 9, (y + from) / 3, 5) * 255.0) as u8, 90, ((y + from) % 251) as u8, 255])
        })
    }

    #[test]
    fn screenshots_lose_what_is_repeated() {
        let sources = [source("a.png", &page(0, 200)), source("b.png", &page(150, 200)), source("c.png", &page(350, 60))];
        assert_eq!(image(Op::Stitch, &sources, &[]), page(0, 410));
        assert_eq!(image(Op::Stitch, &sources, &[(1, "0")]).height(), 460);
        let turned: Vec<Source> =
            sources.iter().map(|s| source("x.png", &imageops::rotate90(&imageops::flip_vertical(&s.opened.picture)))).collect();
        assert_eq!(image(Op::Stitch, &turned, &[(0, "1")]), imageops::rotate90(&imageops::flip_vertical(&page(0, 410))));
        let blank = RgbaImage::from_pixel(40, 40, Rgba([255; 4]));
        assert_eq!(overlap(&blank, &blank), 0);
    }

    #[test]
    fn sheets_and_parts() {
        let sources: Vec<Source> = (0..5).map(|i| source(&format!("foto {i}.png"), &page(i, 60 + i))).collect();
        assert_eq!(image(Op::Join, &sources[..2], &[(0, "0"), (1, "10")]).dimensions(), (90, 131));
        assert_eq!(image(Op::Join, &sources[..2], &[(0, "1"), (1, "0"), (3, "0")]).dimensions(), (180, 61));
        assert_eq!(image(Op::ContactSheet, &sources, &[(0, "2"), (1, "100"), (2, "10"), (4, "0")]).dimensions(), (230, 340));
        let Answer::Files(files, sheet) = go(Op::Sprites, &sources, &[(0, "3"), (1, "2")]).unwrap() else { panic!() };
        assert_eq!((files.len(), sheet.dimensions()), (3, (274, 130)));
        assert!(
            String::from_utf8_lossy(&files[1].1)
                .contains(".sprite-foto-4 { width: 90px; height: 64px; background-position: -92px -66px; }")
        );
        let Answer::Files(parts, _) = go(Op::SplitImage, &sources, &[(0, "2"), (1, "4")]).unwrap() else { panic!() };
        let widths: u32 = parts[..4].iter().map(|(_, bytes)| image::load_from_memory(bytes).unwrap().width()).sum();
        assert_eq!((parts.len(), widths), (8, 90));
        assert!(go(Op::CompareImages, &sources[..1], &[]).is_err());
    }

    #[test]
    fn differences_stand_out_and_are_counted() {
        let mut other = RgbaImage::from_pixel(20, 10, Rgba([100, 100, 100, 255]));
        let first = source("a.png", &other);
        other.put_pixel(3, 4, Rgba([100, 120, 100, 255]));
        other.put_pixel(5, 5, Rgba([0, 0, 0, 255]));
        let both = [first, source("b.png", &other)];
        let seen = |tolerance| image(Op::CompareImages, &both, &[(0, "2"), (2, tolerance)]);
        assert_eq!(changed(&seen("8")), "1.00 % different (2 pixels)");
        assert_eq!(changed(&seen("20")), "0.50 % different (1 pixel)");
        assert_eq!(changed(&seen("255")), "No differences");
        assert_eq!(*seen("8").get_pixel(0, 0), Rgba([60, 60, 60, 255]));
    }

    #[test]
    fn icons_and_animations() {
        let one = [source("a.png", &page(0, 300))];
        let Answer::Files(files, _) = go(Op::Favicon, &one, &[]).unwrap() else { panic!() };
        // Cabecera del ICO: tres imágenes, y la primera de 16.
        assert_eq!(files[0].1[..8], [0, 0, 1, 0, 3, 0, 16, 16]);
        let Answer::Files(files, _) = go(Op::AppIcons, &one, &[]).unwrap() else { panic!() };
        for (name, bytes) in files.iter().filter(|(name, _)| name.starts_with("ios/")) {
            let size: u32 = name[9..name.len() - 4].parse().unwrap();
            let icon = image::load_from_memory(bytes).unwrap().to_rgba8();
            assert!(icon.dimensions() == (size, size) && icon.pixels().all(|p| p[3] == 255), "{name}");
        }
        let three = [source("a.png", &page(0, 90)), source("b.png", &page(50, 90)), source("c.png", &page(90, 40))];
        let Answer::Files(files, _) = go(Op::GifMaker, &three, &[(0, "200"), (1, "60"), (3, "1")]).unwrap() else { panic!() };
        let back = open("a.gif".into(), files[0].1.clone()).unwrap();
        assert_eq!((frames(&back).unwrap().len(), back.opened.picture.dimensions()), (4, (60, 60)));
        assert_eq!(frames(&back).unwrap()[0].delay().numer_denom_ms(), (200, 1));
        let Answer::Files(files, _) = go(Op::GifFrames, &[back], &[]).unwrap() else { panic!() };
        assert_eq!(files[3].0, "4.png");
    }

    #[test]
    fn everything_runs_with_what_it_brings() {
        let mut clear = page(0, 70);
        clear.put_pixel(3, 3, Rgba([0; 4]));
        let tiny = RgbaImage::from_pixel(1, 1, Rgba([9, 9, 9, 255]));
        let images = [clear, tiny, page(0, 400)];
        let sources = images.each_ref().map(|image| [source("á 1.png", image), source("b.png", &page(9, 50))]);
        let work: Vec<_> = TOOLS
            .iter()
            .filter(|tool| tool.op.kind() == Kind::Picture && !tool.op.opens_pdf() && !tool.op.opens_media())
            .flat_map(|tool| [0, 1, 2].map(|i| (tool, i)))
            .collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let each = || {
            while let Some((tool, i)) = work.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                let (image, sources) = (&images[*i], &sources[*i]);
                let text = |i: usize| forms::defaults(tool.op).get(i).is_some_and(String::is_empty);
                let set: Vec<(usize, &str)> = if matches!(tool.op, Op::Cover | Op::Heal) {
                    vec![(0, "0,0,5,5")]
                } else {
                    (0..2).filter(|i| text(*i) && tool.op != Op::Crop && tool.op != Op::Pixelate).map(|i| (i, "Hola ñ")).collect()
                };
                match go(tool.op, sources, &set) {
                    Ok(Answer::Image(out)) => drop(preview(&out, 100)),
                    Ok(_) => {}
                    Err(e) => assert!(image.width() == 1, "{}: {e}", tool.id),
                }
                // Con cualquier cosa escrita, un error y no una caída.
                for odd in ["", "-5", "abc", "99999", "#12", "0"] {
                    let values = vec![odd.to_owned(); forms::fields(tool.op).len()];
                    if !(odd == "99999" && image.width() > 90) {
                        let _ = run(&Form { op: tool.op, values: &values }, sources);
                    }
                }
            }
        };
        std::thread::scope(|scope| (0..8).for_each(|_| drop(scope.spawn(each))));
    }

    #[test]
    fn exact_sizes() {
        let one = [source("a.png", &page(0, 300))];
        for (i, size) in design::SIZES.iter().enumerate() {
            for mode in ["0", "1", "2"] {
                if i < 2 || mode == "0" {
                    assert_eq!(image(Op::ResizeFor, &one, &[(0, &i.to_string()), (1, mode)]).dimensions(), *size);
                }
            }
        }
    }
}
