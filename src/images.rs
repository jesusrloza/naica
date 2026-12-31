//! Convertir imágenes, y leer o quitar sus metadatos.
use crate::lang::tr;
use crate::tools::{Format, Options, Resize};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage, imageops::FilterType};
use img_parts::png::PngChunk;
use img_parts::riff::{RiffChunk, RiffContent};
use img_parts::{Bytes, DynImage, ImageICC};
use std::io::Cursor;

pub const EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "heic", "heif", "avif"];

pub struct Converted {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
    pub width: u32,
    pub height: u32,
    /// Tenía movimiento y queda solo el primer fotograma.
    pub still: bool,
}

/// Una imagen abierta, con lo que hace falta para guardarla otra vez.
pub struct Opened {
    pub picture: RgbaImage,
    /// El del archivo; HEIC cuenta como AVIF, que usa la misma caja.
    pub format: ImageFormat,
    /// HEIC o AVIF.
    pub modern: bool,
    /// En el archivo está girada, y al abrirla se ha puesto derecha.
    pub turned: bool,
    profile: Option<Vec<u8>>,
}

/// Las marcas con que empiezan los HEIC y los AVIF. Un MP4 tiene la misma caja con otras.
fn is_modern(input: &[u8]) -> bool {
    const BRANDS: [&[u8]; 10] = [b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1", b"avif", b"avis"];
    input.get(4..8) == Some(b"ftyp") && input.get(8..12).is_some_and(|brand| BRANDS.contains(&brand))
}

/// La imagen ya derecha, su formato, su perfil de color y si en el archivo estaba girada.
type Decoded = (DynamicImage, ImageFormat, Option<Vec<u8>>, bool);

fn decode(input: &[u8]) -> Result<Decoded, String> {
    let error = |e: image::ImageError| e.to_string();
    if is_modern(input) {
        // Ya la da girada y en sRGB.
        let image = heifer::decode_srgb(input).map_err(|e| e.to_string())?;
        let picture = RgbaImage::from_raw(image.width, image.height, image.to_rgba8()).ok_or("HEIF")?;
        let opaque = picture.pixels().all(|p| p[3] == 255);
        let picture = DynamicImage::from(picture);
        return Ok((if opaque { picture.to_rgb8().into() } else { picture }, ImageFormat::Avif, None, false));
    }
    let reader = ImageReader::new(Cursor::new(input)).with_guessed_format().map_err(|e| e.to_string())?;
    let format = reader.format().ok_or_else(|| tr("Unknown image format", "Formato de imagen desconocido"))?;
    let mut decoder = reader.into_decoder().map_err(error)?;
    let profile = decoder.icc_profile().ok().flatten();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(error)?;
    picture.apply_orientation(orientation);
    Ok((picture, format, profile, orientation != Orientation::NoTransforms))
}

pub fn open(input: &[u8]) -> Result<Opened, String> {
    let (picture, format, profile, turned) = decode(input)?;
    Ok(Opened { turned, picture: picture.into_rgba8(), format, modern: format == ImageFormat::Avif, profile })
}

/// En el formato del que venía, si puede guardar el resultado.
pub fn save(picture: RgbaImage, from: &Opened) -> Result<(Vec<u8>, &'static str), String> {
    let opaque = picture.pixels().all(|p| p[3] == 255);
    let target = match from.format {
        ImageFormat::Jpeg | ImageFormat::Avif if opaque && picture.width().max(picture.height()) <= 65_535 => Format::Jpg,
        ImageFormat::WebP if picture.width().max(picture.height()) <= 16_383 => Format::WebP,
        _ => Format::Png,
    };
    let picture = if opaque { DynamicImage::from(picture).to_rgb8().into() } else { picture.into() };
    write(picture, target, 92, from.profile.clone())
}

pub fn write(
    mut picture: DynamicImage,
    target: Format,
    quality: u8,
    profile: Option<Vec<u8>>,
) -> Result<(Vec<u8>, &'static str), String> {
    let error = |e: image::ImageError| e.to_string();
    let mut bytes = Vec::new();
    let extension = match target {
        Format::Jpg => {
            picture = on_white(picture);
            picture.write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, quality)).map_err(error)?;
            "jpg"
        }
        Format::WebP => {
            // El codificador solo admite 8 bits por color.
            picture = if picture.color().has_alpha() { picture.to_rgba8().into() } else { picture.to_rgb8().into() };
            let encoder = webp::Encoder::from_image(&picture)?;
            bytes = encoder.encode_simple(false, f32::from(quality)).map_err(|e| format!("WebP: {e:?}"))?.to_vec();
            "webp"
        }
        Format::Png | Format::Same => {
            picture.write_with_encoder(PngEncoder::new(&mut bytes)).map_err(error)?;
            bytes = oxipng::optimize_from_memory(&bytes, &oxipng::Options::from_preset(2)).map_err(|e| e.to_string())?;
            "png"
        }
    };
    // El perfil de color de un teléfono: sin él, los colores salen apagados. Uno que no es RGB ya no describe el resultado.
    if let Some(profile) = profile.filter(|p| p.get(16..20) == Some(b"RGB ") && picture.color().has_color()) {
        let mut parts = DynImage::from_bytes(bytes.into()).map_err(|e| e.to_string())?.ok_or("ICC")?;
        parts.set_icc_profile(Some(profile.into()));
        bytes = encode(parts)?;
    }
    Ok((bytes, extension))
}

/// `None` si solo se pedía reducir su peso y no se ha conseguido.
pub fn convert(input: &[u8], o: &Options) -> Result<Option<Converted>, String> {
    let (mut picture, source, profile, _) = decode(input)?;
    let (target, same) = match (o.format, source) {
        (Format::Jpg, _) => (Format::Jpg, false),
        (Format::Png, _) => (Format::Png, false),
        (Format::WebP, _) => (Format::WebP, false),
        (Format::Same, ImageFormat::Jpeg) => (Format::Jpg, true),
        (Format::Same, ImageFormat::WebP) => (Format::WebP, true),
        (Format::Same, ImageFormat::Png) => (Format::Png, true),
        (Format::Same, ImageFormat::Avif) if !picture.color().has_alpha() => (Format::Jpg, false),
        (Format::Same, _) => (Format::Png, false),
    };
    let still = animated(input, source);
    if still && same {
        return Err(tr("It is animated and would lose its motion", "Es animada y perdería el movimiento").into());
    }

    let (width, height) = (picture.width(), picture.height());
    let (new_width, new_height) = new_size(width, height, o.resize);
    let limit = match target {
        Format::WebP => 16_383,
        _ => 65_535,
    };
    if new_width.max(new_height) > limit || u64::from(new_width) * u64::from(new_height) > 268_000_000 {
        return Err(format!("{}: {new_width} × {new_height}", tr("The result is too large", "El resultado es demasiado grande")));
    }
    let resized = (width, height) != (new_width, new_height);
    if resized {
        picture = picture.resize_exact(new_width, new_height, FilterType::Lanczos3);
    }

    let (bytes, extension) = write(picture, target, o.quality, profile)?;
    if same && !resized && bytes.len() >= input.len() {
        return Ok(None);
    }
    Ok(Some(Converted { bytes, extension, width: new_width, height: new_height, still }))
}

fn encode(image: DynImage) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    image.encoder().write_to(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn new_size(width: u32, height: u32, resize: Resize) -> (u32, u32) {
    let scale = match resize {
        Resize::No => return (width, height),
        Resize::Percent(percent) => f64::from(percent) / 100.0,
        // Encajar nunca amplía.
        Resize::Fit(w, h) => (f64::from(w) / f64::from(width)).min(f64::from(h) / f64::from(height)).min(1.0),
    };
    let side = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
    (side(width), side(height))
}

/// JPG no tiene transparencia: lo transparente queda blanco, no negro.
fn on_white(picture: DynamicImage) -> DynamicImage {
    if !picture.color().has_alpha() {
        return if picture.color().has_color() { picture.to_rgb8().into() } else { picture.to_luma8().into() };
    }
    let rgba = picture.to_rgba8();
    let mut rgb = image::RgbImage::new(rgba.width(), rgba.height());
    for (to, from) in rgb.pixels_mut().zip(rgba.pixels()) {
        let alpha = u32::from(from[3]);
        to.0 = [0, 1, 2].map(|i| ((u32::from(from[i]) * alpha + 255 * (255 - alpha) + 127) / 255) as u8);
    }
    rgb.into()
}

fn animated(input: &[u8], format: ImageFormat) -> bool {
    use image::AnimationDecoder;
    match format {
        ImageFormat::Gif => image::codecs::gif::GifDecoder::new(Cursor::new(input))
            .is_ok_and(|gif| gif.into_frames().take(2).filter(Result::is_ok).count() == 2),
        ImageFormat::Png => {
            image::codecs::png::PngDecoder::new(Cursor::new(input)).is_ok_and(|png| png.is_apng().unwrap_or(false))
        }
        ImageFormat::WebP => image::codecs::webp::WebPDecoder::new(Cursor::new(input)).is_ok_and(|webp| webp.has_animation()),
        _ => false,
    }
}

pub fn describe(input: &[u8]) -> Result<String, String> {
    let (format, width, height) = if is_modern(input) {
        let (picture, ..) = decode(input)?;
        (if input[8..].starts_with(b"avi") { "Avif" } else { "Heic" }.into(), picture.width(), picture.height())
    } else {
        let reader = ImageReader::new(Cursor::new(input)).with_guessed_format().map_err(|e| e.to_string())?;
        let format = reader.format().ok_or_else(|| tr("Unknown image format", "Formato de imagen desconocido"))?;
        let (width, height) = reader.into_dimensions().map_err(|e| e.to_string())?;
        (format!("{format:?}"), width, height)
    };
    let megapixels = f64::from(width) * f64::from(height) / 1e6;
    let divisor = gcd(width, height).max(1);
    let mut lines =
        vec![format!("{format} · {width} × {height} px · {megapixels:.1} MP · {}:{}", width / divisor, height / divisor)];
    let Ok(exif) = exif::Reader::new().read_from_container(&mut Cursor::new(input)) else {
        lines.push(tr("No EXIF data", "Sin datos EXIF").into());
        return Ok(lines.join("\n"));
    };
    let coordinate = |value, reference| {
        let exif::Value::Rational(parts) = &exif.get_field(value, exif::In::PRIMARY)?.value else { return None };
        let [degrees, minutes, seconds] = parts.get(..3)? else { return None };
        let number = degrees.to_f64() + minutes.to_f64() / 60.0 + seconds.to_f64() / 3600.0;
        let side = exif.get_field(reference, exif::In::PRIMARY)?.display_value().to_string();
        Some(if matches!(side.as_str(), "S" | "W") { -number } else { number })
    };
    if let (Some(latitude), Some(longitude)) = (
        coordinate(exif::Tag::GPSLatitude, exif::Tag::GPSLatitudeRef),
        coordinate(exif::Tag::GPSLongitude, exif::Tag::GPSLongitudeRef),
    ) {
        lines.push(format!("{}: {latitude:.6}, {longitude:.6}", tr("Location where it was taken", "Lugar donde se tomó")));
    }
    for field in exif.fields().filter(|field| field.ifd_num == exif::In::PRIMARY) {
        let mut value = field.display_value().with_unit(&exif).to_string();
        // Las notas del fabricante son miles de números.
        if value.chars().count() > 120 {
            value = value.chars().take(120).chain(['…']).collect();
        }
        lines.push(format!("{}: {value}", field.tag));
    }
    Ok(lines.join("\n"))
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Quita todo lo que no hace falta para ver la imagen, sin volver a comprimirla. Conserva el color y el giro.
pub fn strip(input: &[u8]) -> Result<Vec<u8>, String> {
    let unsupported = || tr("Only JPG, PNG and WebP", "Solo JPG, PNG y WebP").to_owned();
    if input.starts_with(&[0xff, 0xd8]) {
        return strip_jpeg(input).ok_or_else(|| tr("Damaged JPG", "JPG dañado").into());
    }
    let mut parts = DynImage::from_bytes(Bytes::copy_from_slice(input)).map_err(|e| e.to_string())?.ok_or_else(unsupported)?;
    match &mut parts {
        DynImage::Png(png) => {
            const KEEP: [&[u8; 4]; 17] = [
                b"tRNS", b"gAMA", b"cHRM", b"sRGB", b"iCCP", b"cICP", b"mDCV", b"cLLI", b"sBIT", b"bKGD", b"pHYs", b"hIST",
                b"acTL", b"fcTL", b"fdAT", b"mDCv", b"cLLi",
            ];
            let turn = png.chunk_by_type(*b"eXIf").and_then(|chunk| turn(chunk.contents()));
            png.chunks_mut().retain(|chunk| chunk.kind()[0].is_ascii_uppercase() || KEEP.contains(&&chunk.kind()));
            if let Some(exif) = turn {
                png.chunks_mut().insert(1, PngChunk::new(*b"eXIf", exif.into()));
            }
        }
        DynImage::WebP(webp) => {
            let turn = webp.chunk_by_id(*b"EXIF").and_then(|chunk| turn(chunk.content().data()?));
            const KEEP: [&[u8; 4]; 7] = [b"VP8X", b"VP8 ", b"VP8L", b"ALPH", b"ANIM", b"ANMF", b"ICCP"];
            let chunks = webp.chunks_mut();
            chunks.retain(|chunk| KEEP.contains(&&chunk.id()));
            if let Some(header) = chunks.iter_mut().find(|chunk| &chunk.id() == b"VP8X")
                && let Some(data) = header.content().data()
                && let Some(flags) = data.first()
            {
                // La cabecera dice si hay EXIF (8) y XMP (4).
                let flags = flags & !12 | if turn.is_some() { 8 } else { 0 };
                let data = [&[flags], &data[1..]].concat();
                *header.content_mut() = RiffContent::Data(data.into());
            }
            if let Some(exif) = turn {
                chunks.push(RiffChunk::new(*b"EXIF", RiffContent::Data(exif.into())));
            }
        }
        _ => return Err(unsupported()),
    }
    encode(parts)
}

/// EXIF mínimo que solo dice cómo girar la imagen, si hacía falta girarla.
fn turn(exif: &[u8]) -> Option<Vec<u8>> {
    let exif = exif.strip_prefix(b"Exif\0\0").unwrap_or(exif);
    let orientation = Orientation::from_exif_chunk(exif).filter(|o| *o != Orientation::NoTransforms)?;
    let mut out = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    out.extend([orientation.to_exif(), 0, 0, 0, 0, 0, 0, 0]);
    Some(out)
}

/// Recorre el JPG a mano porque img-parts conserva lo que haya tras el final de la imagen, y ahí los teléfonos guardan
/// otra foto o un vídeo con su propia ubicación.
fn strip_jpeg(input: &[u8]) -> Option<Vec<u8>> {
    let mut out = vec![0xff, 0xd8];
    let mut at = 2;
    let mut turned = None;
    loop {
        if *input.get(at)? != 0xff {
            return None;
        }
        while *input.get(at + 1)? == 0xff {
            at += 1;
        }
        let marker = input[at + 1];
        if marker == 0xd9 {
            out.extend([0xff, 0xd9]);
            return Some(out);
        }
        let size = usize::from(u16::from_be_bytes([*input.get(at + 2)?, *input.get(at + 3)?]));
        let content = input.get(at + 4..at + 2 + size)?;
        let keep = match marker {
            0xe0 => content.starts_with(b"JFIF\0"),
            0xe1 => {
                if let (None, Some(exif)) = (&turned, content.strip_prefix(b"Exif\0\0")) {
                    turned = turn(exif);
                    if let Some(exif) = &turned {
                        out.extend([0xff, 0xe1]);
                        out.extend((exif.len() as u16 + 8).to_be_bytes());
                        out.extend(b"Exif\0\0");
                        out.extend(exif);
                    }
                }
                false
            }
            0xe2 => content.starts_with(b"ICC_PROFILE\0"),
            // Adobe dice aquí cómo están guardados los colores.
            0xee => content.starts_with(b"Adobe"),
            0xe3..=0xef | 0xfe => false,
            _ => true,
        };
        let mut end = at + 2 + size;
        if marker == 0xda {
            // Los puntos de la imagen llegan hasta la siguiente marca de verdad.
            while !(*input.get(end)? == 0xff && !matches!(input.get(end + 1)?, 0 | 0xd0..=0xd7 | 0xff)) {
                end += 1;
            }
        }
        if keep {
            out.extend([0xff, marker]);
            out.extend(&input[at + 2..end]);
        }
        at = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use img_parts::ImageEXIF;

    fn picture() -> DynamicImage {
        RgbaImage::from_fn(60, 40, |x, y| Rgba([(x * 4) as u8, (y * 6) as u8, 90, if x < 30 { 0 } else { 255 }])).into()
    }

    fn encoded(format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let picture = if format == ImageFormat::Jpeg { picture().to_rgb8().into() } else { picture() };
        picture.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    /// EXIF con giro de 90°, cámara y un secreto.
    fn exif() -> Vec<u8> {
        let mut out =
            b"II*\0\x08\0\0\0\x02\0\x0f\x01\x02\0\x08\0\0\0\x26\0\0\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec();
        out.extend(b"SECRETO\0");
        out
    }

    fn with_exif(format: ImageFormat) -> Vec<u8> {
        let mut parts = DynImage::from_bytes(encoded(format).into()).unwrap().unwrap();
        parts.set_exif(Some(exif().into()));
        encode(parts).unwrap()
    }

    fn has_secret(bytes: &[u8]) -> bool {
        bytes.windows(7).any(|w| w == b"SECRETO")
    }

    #[test]
    fn every_format_to_every_format() {
        for from in
            [ImageFormat::Jpeg, ImageFormat::Png, ImageFormat::WebP, ImageFormat::Bmp, ImageFormat::Gif, ImageFormat::Tiff]
        {
            for (format, expected) in
                [(Format::Jpg, ImageFormat::Jpeg), (Format::Png, ImageFormat::Png), (Format::WebP, ImageFormat::WebP)]
            {
                let result = convert(&encoded(from), &Options { format, ..Default::default() }).unwrap().unwrap();
                assert_eq!(image::guess_format(&result.bytes).unwrap(), expected, "{from:?}");
                let result = image::load_from_memory(&result.bytes).unwrap();
                assert_eq!((result.width(), result.height()), (60, 40));
            }
        }
    }

    #[test]
    fn transparent_becomes_white() {
        let result =
            convert(&encoded(ImageFormat::Png), &Options { format: Format::Jpg, ..Default::default() }).unwrap().unwrap();
        let corner = image::load_from_memory(&result.bytes).unwrap().to_rgb8().get_pixel(2, 2).0;
        assert!(corner.iter().all(|c| *c > 245), "{corner:?}");
    }

    #[test]
    fn sizes() {
        assert_eq!(new_size(4000, 3000, Resize::Fit(1000, 1000)), (1000, 750));
        assert_eq!(new_size(100, 50, Resize::Fit(1000, 1000)), (100, 50));
        assert_eq!(new_size(3, 1, Resize::Percent(10)), (1, 1));
    }

    #[test]
    fn turned_photos_are_straightened_once() {
        for format in [ImageFormat::Jpeg, ImageFormat::Png, ImageFormat::WebP] {
            let result = convert(&with_exif(format), &Options { format: Format::Png, ..Default::default() }).unwrap().unwrap();
            assert_eq!((result.width, result.height), (40, 60), "{format:?}");
            assert!(!has_secret(&result.bytes));
        }
    }

    #[test]
    fn strip_removes_everything_but_the_turn() {
        for format in [ImageFormat::Jpeg, ImageFormat::Png, ImageFormat::WebP] {
            let input = with_exif(format);
            assert!(has_secret(&input) && describe(&input).unwrap().contains("SECRETO"));
            let output = strip(&input).unwrap();
            assert!(!has_secret(&output), "{format:?}");
            assert_eq!(image::load_from_memory(&input).unwrap(), image::load_from_memory(&output).unwrap());
            let mut decoder = ImageReader::new(Cursor::new(&output)).with_guessed_format().unwrap().into_decoder().unwrap();
            assert_eq!(decoder.orientation().unwrap(), Orientation::Rotate90, "{format:?}");
        }
    }

    #[test]
    fn strip_cuts_what_follows_a_jpeg() {
        let mut input = encoded(ImageFormat::Jpeg);
        let clean = input.len();
        input.extend(with_exif(ImageFormat::Jpeg));
        let output = strip(&input).unwrap();
        assert!(!has_secret(&output) && output.len() <= clean);
        assert!(strip(&input[..clean / 2]).is_err());
        assert!(strip(b"GIF89a").is_err());
    }

    #[test]
    fn compressing_never_makes_it_bigger() {
        let low = Options { quality: 20, format: Format::Jpg, ..Default::default() };
        let small = convert(&encoded(ImageFormat::Png), &low).unwrap().unwrap().bytes;
        assert!(convert(&small, &Options { quality: 100, ..Default::default() }).unwrap().is_none());
    }

    /// Azul a la izquierda y rojo a la derecha, hecho con ffmpeg.
    #[test]
    fn avif_is_read() {
        let input = include_bytes!("../assets/test.avif");
        let opened = open(input).unwrap();
        assert!(opened.modern && opened.picture.dimensions() == (64, 32));
        let [left, right] = [10, 54].map(|x| opened.picture.get_pixel(x, 16).0);
        assert!(left[2] > 240 && left[0] < 15 && right[0] > 240 && right[2] < 15, "{left:?} {right:?}");
        assert_eq!(convert(input, &Options::default()).unwrap().unwrap().extension, "jpg");
        assert!(describe(input).unwrap().starts_with("Avif · 64 × 32"));
        let see_through = RgbaImage::new(4, 4);
        assert_eq!((save(opened.picture.clone(), &opened).unwrap().1, save(see_through, &opened).unwrap().1), ("jpg", "png"));
        // Dañado: un error, no una caída.
        assert!(open(&input[..input.len() / 2]).is_err());
    }
}
