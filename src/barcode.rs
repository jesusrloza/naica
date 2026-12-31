//! Códigos QR y de barras: se dibujan en SVG, y los QR también se leen de una imagen.
use crate::draw;
use crate::forms::{Answer, Field, Form, Input};
use crate::images;
use crate::lang::tr;
use crate::tools::Op;
use barcoders::sym::{code39::Code39, code128::Code128, ean8::EAN8, ean13::EAN13};
use qrcodegen::{QrCode, QrCodeEcc};

pub const LEVEL: Field = Field::new(
    "Still readable if damaged",
    "Se lee aunque se dañe",
    "1",
    Input::Choice(&[
        ("up to 7 %", "hasta un 7 %"),
        ("up to 15 %", "hasta un 15 %"),
        ("up to 25 %", "hasta un 25 %"),
        ("up to 30 %", "hasta un 30 %"),
    ]),
);
pub const COLOR: Field = Field::new("Color", "Color", "#000000", Input::Color);

pub fn run(form: &Form) -> Result<Answer, String> {
    let svg = match form.op {
        Op::Qr => qr(form.text(0), form.choice(1), form.text(2))?,
        Op::WifiQr => {
            let safe = |i: usize| escaped(form.text(i), "\\;,:\"");
            if form.text(0).is_empty() {
                return Err(tr("Write the name of the network", "Escribe el nombre de la red").into());
            }
            let hidden = if form.check(3) { "H:true;" } else { "" };
            let text = match form.choice(2) {
                2 => format!("WIFI:T:nopass;S:{};{hidden};", safe(0)),
                kind => {
                    if kind == 0 && form.text(1).chars().count() < 8 {
                        return Err(tr(
                            "WPA passwords have at least 8 characters",
                            "Las contraseñas WPA tienen al menos 8 caracteres",
                        )
                        .into());
                    }
                    format!("WIFI:T:{};S:{};P:{};{hidden};", ["WPA", "WEP"][kind.min(1)], safe(0), safe(1))
                }
            };
            qr(&text, 1, form.text(4))?
        }
        Op::VcardQr => {
            let safe = |i: usize| escaped(form.text(i), "\\;,");
            if form.text(0).is_empty() && form.text(1).is_empty() {
                return Err(tr("Write a name", "Escribe un nombre").into());
            }
            let full = format!("{} {}", safe(0), safe(1));
            let mut lines = vec![
                "BEGIN:VCARD".into(),
                "VERSION:3.0".into(),
                format!("N:{};{};;;", safe(1), safe(0)),
                format!("FN:{}", full.trim()),
            ];
            for (i, name) in [(2, "TEL"), (3, "EMAIL"), (4, "ORG"), (5, "TITLE"), (6, "URL")] {
                if !form.text(i).is_empty() {
                    lines.push(format!("{name}:{}", safe(i)));
                }
            }
            lines.push("END:VCARD".into());
            qr(&lines.join("\r\n"), 1, form.text(7))?
        }
        Op::Barcode => {
            let text = form.text(0);
            let bad = || {
                tr("Use letters without accents, numbers and basic symbols", "Usa letras sin tildes, números y símbolos básicos")
                    .to_owned()
            };
            if text.is_empty() || !text.bytes().all(|b| (b' '..=b'~').contains(&b)) || text.len() > 80 {
                return Err(bad());
            }
            if form.choice(1) == 1 {
                bars(&Code39::new(text.to_uppercase()).map_err(|_| bad())?.encode(), &text.to_uppercase())
            } else {
                // El juego C escribe dos cifras en el sitio de una letra.
                let set = if text.len().is_multiple_of(2) && text.bytes().all(|b| b.is_ascii_digit()) {
                    '\u{0106}'
                } else {
                    '\u{0181}'
                };
                bars(&Code128::new(format!("{set}{text}")).map_err(|_| bad())?.encode(), text)
            }
        }
        Op::Ean | Op::Upc => {
            let text: String = form.text(0).chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
            let sizes = if form.op == Op::Ean { [12, 7] } else { [11, 11] };
            let digits = checked(&text, sizes).map_err(|e| e.unwrap_or_else(|| form.bad(0)))?;
            let error = |e| format!("{e:?}");
            let encoded = match digits.len() {
                8 => EAN8::new(&digits).map_err(error)?.encode(),
                // Un UPC es un EAN que empieza por cero.
                12 => EAN13::new(format!("0{digits}")).map_err(error)?.encode(),
                _ => EAN13::new(&digits).map_err(error)?.encode(),
            };
            bars(&encoded, &digits)
        }
        _ => unreachable!("no es un código"),
    };
    Ok(Answer::Picture(svg))
}

/// Una barra invertida delante de cada carácter especial.
fn escaped(text: &str, special: &str) -> String {
    text.chars().flat_map(|c| [special.contains(c).then_some('\\'), Some(c)]).flatten().collect()
}

/// Añade la cifra de control, o la comprueba si ya venía.
fn checked(text: &str, sizes: [usize; 2]) -> Result<String, Option<String>> {
    if !text.bytes().all(|b| b.is_ascii_digit()) || !sizes.iter().any(|size| text.len() == *size || text.len() == size + 1) {
        return Err(None);
    }
    let size = if sizes.contains(&text.len()) { text.len() } else { text.len() - 1 };
    let sum: u32 =
        text[..size].bytes().rev().enumerate().map(|(i, b)| u32::from(b - b'0') * if i % 2 == 0 { 3 } else { 1 }).sum();
    let all = format!("{}{}", &text[..size], (10 - sum % 10) % 10);
    if text.len() > size && all != text {
        return Err(Some(format!(
            "{}: {all}",
            tr("The last digit is wrong. It should be", "La última cifra está mal. Debería ser")
        )));
    }
    Ok(all)
}

fn qr(text: &str, level: usize, color: &str) -> Result<String, String> {
    if text.is_empty() {
        return Err(tr("Write what the code should say", "Escribe qué debe decir el código").into());
    }
    let digits = color.trim_start_matches('#');
    let value = u32::from_str_radix(digits, 16)
        .ok()
        .filter(|_| digits.len() == 6)
        .ok_or_else(|| tr("Write the color as #1A6B3B", "Escribe el color como #1A6B3B"))?;
    let [_, r, g, b] = value.to_be_bytes().map(u32::from);
    // Los lectores esperan un código oscuro sobre fondo claro.
    if (r * 299 + g * 587 + b * 114) / 1000 > 140 {
        return Err(tr(
            "That color is too light: many phones could not read it",
            "Ese color es demasiado claro: muchos teléfonos no podrían leerlo",
        )
        .into());
    }
    let level = [QrCodeEcc::Low, QrCodeEcc::Medium, QrCodeEcc::Quartile, QrCodeEcc::High][level.min(3)];
    let code = QrCode::encode_text(text, level).map_err(|_| tr("Too long for a QR code", "Demasiado largo para un QR"))?;
    let (size, mut path) = (code.size(), String::new());
    for y in 0..size {
        let mut x = 0;
        while x < size {
            let run = (x..size).take_while(|x| code.get_module(*x, y)).count() as i32;
            if run > 0 {
                path += &format!("M{} {}h{run}v1h-{run}z", x + 4, y + 4);
            }
            x += run.max(1);
        }
    }
    let side = size + 8;
    Ok(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {side} {side}" width="{0}" height="{0}" shape-rendering="crispEdges"><rect width="{side}" height="{side}" fill="#fff"/><path d="{path}" fill="#{digits}"/></svg>"##,
        side * 8
    ))
}

fn bars(encoded: &[u8], text: &str) -> String {
    const BAR: usize = 3;
    let mut path = String::new();
    let mut x = 0;
    for run in encoded.chunk_by(|a, b| a == b) {
        if run[0] == 1 {
            path += &format!("M{} 16h{}v110h-{}z", (x + 11) * BAR, run.len() * BAR, run.len() * BAR);
        }
        x += run.len();
    }
    let width = (x + 22) * BAR;
    // Un texto largo se encoge para caber.
    let size = (width as f32 * 0.9 / draw::width(text, 1.0)).min(24.0);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} 164" width="{width}" height="164"><rect width="{width}" height="164" fill="#fff"/><path d="{path}" shape-rendering="crispEdges"/><text x="{}" y="152" font-size="{size}" text-anchor="middle">{}</text></svg>"##,
        width / 2,
        draw::escape(text)
    )
}

/// Lo que dicen los QR de una imagen.
pub fn scan(bytes: &[u8]) -> Result<String, String> {
    let picture = image::DynamicImage::from(images::open(bytes)?.picture);
    let read = |picture: &image::DynamicImage| {
        let gray = picture.to_luma8();
        let (width, height) = (gray.width() as usize, gray.height() as usize);
        let mut ready =
            rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| gray.get_pixel(x as u32, y as u32).0[0]);
        let grids = ready.detect_grids().into_iter().filter_map(|grid| Some(grid.decode().ok()?.1));
        grids.collect::<Vec<_>>()
    };
    let mut found = read(&picture);
    // Una foto grande con ruido se lee mejor reducida.
    if found.is_empty() && picture.width().max(picture.height()) > 1000 {
        found = read(&picture.thumbnail(1000, 1000));
    }
    if found.is_empty() { Err(tr("No QR code found", "No encuentro ningún QR").into()) } else { Ok(found.join("\n\n")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::tests::go;

    fn read(svg: &str) -> String {
        scan(&draw::png(&draw::enlarged(svg, 1000.0).unwrap()).unwrap()).unwrap()
    }

    #[test]
    fn what_is_drawn_can_be_read() {
        for (level, text) in [("0", "https://example.com/ñ?a=1"), ("3", "corto"), ("1", &"largo ".repeat(100))] {
            assert_eq!(read(&go(Op::Qr, &[text, level, "#1A6B3B"]).unwrap()), text.trim());
        }
        assert_eq!(read(&go(Op::WifiQr, &["Mi;red", "cl:av\\e123"]).unwrap()), r"WIFI:T:WPA;S:Mi\;red;P:cl\:av\\e123;;");
        assert_eq!(read(&go(Op::WifiQr, &["libre", "", "2", "1"]).unwrap()), "WIFI:T:nopass;S:libre;H:true;;");
        let card = read(&go(Op::VcardQr, &["Ana", "López, M.", "+52 81"]).unwrap());
        assert!(card.contains("N:López\\, M.;Ana;;;\r\nFN:Ana López\\, M.\r\nTEL:+52 81\r\nEND"), "{card}");
        for bad in [&["", "1"][..], &["a", "1", "#FFFF00"], &["a", "1", "rojo"]] {
            assert!(go(Op::Qr, bad).is_err());
        }
        assert!(go(Op::WifiQr, &["x", "corta"]).is_err() && scan(b"no").is_err());
    }

    #[test]
    fn control_digits() {
        assert_eq!(checked("750105530001", [12, 7]).unwrap().len(), 13);
        assert_eq!(checked("400638133393", [12, 7]).unwrap(), "4006381333931");
        assert_eq!(checked("03600029145", [11, 11]).unwrap(), "036000291452");
        assert_eq!(checked("9638507", [12, 7]).unwrap(), "96385074");
        assert!(checked("4006381333932", [12, 7]).unwrap_err().unwrap().contains("4006381333931"));
        assert_eq!(checked("123", [12, 7]), Err(None));
        for (op, text) in [
            (Op::Ean, "4006381333931"),
            (Op::Ean, "96385074"),
            (Op::Upc, "03600029145"),
            (Op::Barcode, "NAICA-2026"),
            (Op::Barcode, "123456"),
        ] {
            assert!(go(op, &[text]).unwrap().contains("<path d=\"M33 16h"), "{text}");
        }
        assert!(go(Op::Barcode, &["ñ"]).is_err() && go(Op::Barcode, &["a_b", "1"]).is_err());
    }
}
