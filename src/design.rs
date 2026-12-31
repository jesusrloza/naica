//! Color, tipografía, CSS y dibujos que no parten de ninguna imagen. La vista previa del CSS es un SVG con lo mismo.
use crate::calc::{Rows, show};
use crate::draw::{self, escape};
use crate::forms::{Answer, Form};
use crate::lang::tr;
use crate::paper::wrap;
use crate::studio::random;
use crate::tools::Op;
use std::str::FromStr;

type Rgb = [u8; 3];

/// Las medidas que recomienda cada red, en el orden del formulario.
pub const SIZES: [(u32, u32); 11] = [
    (1080, 1350),
    (1080, 1080),
    (1080, 1920),
    (1600, 900),
    (1500, 500),
    (1200, 627),
    (1584, 396),
    (1280, 720),
    (2560, 1440),
    (1200, 630),
    (1000, 1500),
];

pub const RATIOS: &[(&str, &str)] = &[
    ("1.125 major second", "1.125 segunda mayor"),
    ("1.2 minor third", "1.2 tercera menor"),
    ("1.25 major third", "1.25 tercera mayor"),
    ("1.333 perfect fourth", "1.333 cuarta justa"),
    ("1.5 perfect fifth", "1.5 quinta justa"),
    ("1.618 golden ratio", "1.618 proporción áurea"),
];
const RATIO: [f64; 6] = [1.125, 1.2, 1.25, 1.333, 1.5, 1.618];

/// Como se escribe en CSS: sin separar los miles.
fn num(n: f64) -> String {
    ((n * 10_000.0).round() / 10_000.0).to_string()
}

fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn rgba([r, g, b]: Rgb, opacity: f64) -> String {
    format!("rgba({r}, {g}, {b}, {})", num(opacity / 100.0))
}

fn read(text: &str) -> Result<Rgb, String> {
    let bad = || format!("{}: {text}", tr("I do not understand this color", "No entiendo este color"));
    // También sin almohadilla: `2C6A3B`.
    let bare = matches!(text.len(), 3 | 6) && text.bytes().all(|b| b.is_ascii_hexdigit());
    let color = svgtypes::Color::from_str(&if bare { format!("#{text}") } else { text.to_owned() }).map_err(|_| bad())?;
    Ok([color.red, color.green, color.blue])
}

fn linear(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Luz, intensidad y tono (en grados), como los ve el ojo: OKLCH.
fn oklch(color: Rgb) -> [f64; 3] {
    let [r, g, b] = color.map(linear);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let light = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let (a, b) = (1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s);
    [light, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0)]
}

/// Si la pantalla no llega a ese color, se le baja la intensidad hasta que llegue.
fn from_oklch([light, chroma, hue]: [f64; 3]) -> Rgb {
    let convert = |chroma: f64| {
        let (a, b) = (chroma * hue.to_radians().cos(), chroma * hue.to_radians().sin());
        let l = (light + 0.3963377774 * a + 0.2158037573 * b).powi(3);
        let m = (light - 0.1055613458 * a - 0.0638541728 * b).powi(3);
        let s = (light - 0.0894841775 * a - 1.2914855480 * b).powi(3);
        [
            4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
        ]
    };
    let (mut low, mut high) = (0.0, chroma);
    let fits = |c: [f64; 3]| c.iter().all(|c| (-0.0005..=1.0005).contains(c));
    if !fits(convert(chroma)) {
        for _ in 0..20 {
            let middle = f64::midpoint(low, high);
            if fits(convert(middle)) { low = middle } else { high = middle }
        }
    } else {
        low = chroma;
    }
    convert(low).map(|c| {
        let c = c.clamp(0.0, 1.0);
        (255.0 * if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }).round() as u8
    })
}

/// Tono, saturación y luz de HSL, y saturación y valor de HSV.
fn hsl(color: Rgb) -> [f64; 5] {
    let [r, g, b] = color.map(|c| f64::from(c) / 255.0);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let (range, light) = (high - low, f64::midpoint(high, low));
    let hue = if range == 0.0 {
        0.0
    } else if high == r {
        ((g - b) / range).rem_euclid(6.0)
    } else if high == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    let saturation = if range == 0.0 { 0.0 } else { range / (1.0 - (2.0 * light - 1.0).abs()) };
    [hue * 60.0, saturation * 100.0, light * 100.0, if high == 0.0 { 0.0 } else { range / high * 100.0 }, high * 100.0]
}

/// De 1 a 21, según WCAG.
fn contrast(a: Rgb, b: Rgb) -> f64 {
    let light = |c: Rgb| {
        let [r, g, b] = c.map(linear);
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

fn svg(width: f64, height: f64, body: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}">{body}</svg>"#
    )
}

fn color_tools(form: &Form) -> Result<Answer, String> {
    let color = read(form.text(0))?;
    let [r, g, b] = color;
    let round = |n: f64| n.round();
    let [h, s, l, sv, v] = hsl(color);
    let [light, chroma, hue] = oklch(color);
    let key = 1.0 - f64::from(r.max(g).max(b)) / 255.0;
    let ink = |c: u8| if key >= 1.0 { 0.0 } else { round((1.0 - f64::from(c) / 255.0 - key) / (1.0 - key) * 100.0) };
    let mut out = Rows::default();
    out.text("HEX", hex(color)).text("RGB", format!("rgb({r}, {g}, {b})"));
    out.text("HSL", format!("hsl({}, {}%, {}%)", round(h), round(s), round(l)));
    out.text("HSV", format!("{}°, {} %, {} %", round(h), round(sv), round(v)));
    out.text("OKLCH", format!("oklch({:.3} {:.3} {:.1})", light, chroma, hue));
    out.text(tr("CMYK, approximate", "CMYK, aproximado"), format!("{} {} {} {}", ink(r), ink(g), ink(b), round(key * 100.0)));
    out.text(tr("Contrast with white", "Contraste con blanco"), format!("{:.2}", contrast(color, [255; 3])));
    out.text(tr("Contrast with black", "Contraste con negro"), format!("{:.2}", contrast(color, [0; 3])));
    out.done()
}

fn palette(form: &Form) -> Result<Answer, String> {
    let base = form.color(0)?;
    let [light, chroma, hue] = oklch(base);
    let turn = |degrees: f64| from_oklch([light, chroma, hue + degrees]);
    let list: Vec<(String, Rgb)> = match form.choice(1) {
        0 => [
            (50, 0.975),
            (100, 0.945),
            (200, 0.89),
            (300, 0.82),
            (400, 0.73),
            (500, 0.64),
            (600, 0.55),
            (700, 0.47),
            (800, 0.39),
            (900, 0.32),
            (950, 0.23),
        ]
        // Los extremos llevan menos color, o parecerían fosforescentes.
        .map(|(name, light): (u32, f64)| {
            (name.to_string(), from_oklch([light, chroma * (1.0 - ((light - 0.6).abs() * 1.9).powi(2)).max(0.15), hue]))
        })
        .into(),
        1 => vec![("1".into(), base), ("2".into(), turn(180.0))],
        2 => [-60.0, -30.0, 0.0, 30.0, 60.0].iter().enumerate().map(|(i, d)| ((i + 1).to_string(), turn(*d))).collect(),
        3 => (0..3).map(|i| ((i + 1).to_string(), turn(f64::from(i) * 120.0))).collect(),
        4 => (0..4).map(|i| ((i + 1).to_string(), turn(f64::from(i) * 90.0))).collect(),
        _ => vec![("1".into(), base), ("2".into(), turn(150.0)), ("3".into(), turn(210.0))],
    };
    let css = list.iter().map(|(name, color)| format!("  --color-{name}: {};\n", hex(*color))).collect::<String>();
    let wide = 480.0 / list.len() as f64;
    let block = |(i, (name, color)): (usize, &(String, Rgb))| {
        let x = i as f64 * wide;
        let ink = if contrast(*color, [255; 3]) > 4.5 { "#fff" } else { "#111" };
        format!(
            r#"<rect x="{x}" width="{}" height="160" fill="{}"/><text x="{}" y="145" font-size="{}" fill="{ink}" text-anchor="middle">{name}</text>"#,
            wide + 0.5,
            hex(*color),
            x + wide / 2.0,
            (wide / 3.0).min(16.0)
        )
    };
    Ok(Answer::Css(format!(":root {{\n{css}}}"), svg(480.0, 160.0, &list.iter().enumerate().map(block).collect::<String>())))
}

fn check_contrast(form: &Form) -> Result<Answer, String> {
    let (ink, paper) = (form.color(0)?, form.color(1)?);
    let value = contrast(ink, paper);
    let pass = |least: f64| if value >= least { tr("passes", "cumple") } else { tr("FAILS", "NO cumple") };
    let mut out = Rows::default();
    // Hacia abajo: 4.496 no es 4.5.
    out.text(tr("Contrast", "Contraste"), format!("{:.2} : 1", (value * 100.0).floor() / 100.0));
    out.text(tr("Normal text, AA (4.5)", "Texto normal, AA (4.5)"), pass(4.5))
        .text(tr("Normal text, AAA (7)", "Texto normal, AAA (7)"), pass(7.0));
    out.text(tr("Large text, AA (3)", "Texto grande, AA (3)"), pass(3.0))
        .text(tr("Icons and borders (3)", "Iconos y bordes (3)"), pass(3.0));
    if value < 4.5 {
        let [light, chroma, hue] = oklch(ink);
        let steps = (1..=100)
            .flat_map(|i| [light - f64::from(i) / 100.0, light + f64::from(i) / 100.0])
            .filter(|l| (0.0..=1.0).contains(l));
        if let Some(near) = steps.map(|l| from_oklch([l, chroma, hue])).find(|c| contrast(*c, paper) >= 4.5) {
            out.text(tr("Closest text color that passes", "Color de texto más parecido que cumple"), hex(near));
        }
    }
    out.done()
}

fn type_scale(form: &Form) -> Result<Answer, String> {
    let (base, ratio) = (form.number(0)?, RATIO[form.choice(1).min(5)]);
    if !(1.0..=200.0).contains(&base) {
        return Err(form.bad(0));
    }
    let names = [("h1", 5), ("h2", 4), ("h3", 3), ("h4", 2), ("h5", 1), ("p", 0), ("small", -1)];
    let mut css = String::new();
    let (mut body, mut y) = (String::new(), 10.0);
    for (name, step) in names {
        let size = base * ratio.powi(step);
        css += &format!(
            "{name} {{ font-size: {}rem; }} /* {} px */\n",
            num((size / 16.0 * 1000.0).round() / 1000.0),
            num((size * 10.0).round() / 10.0)
        );
        y += size * 1.1;
        body += &format!(r##"<text x="16" y="{y}" font-size="{size}" fill="#1b1f1d">{}</text>"##, escape(form.text(2)));
        y += size * 0.25;
    }
    Ok(Answer::Css(css, svg(520.0, y + 14.0, &format!(r##"<rect width="520" height="{}" fill="#fff"/>{body}"##, y + 14.0))))
}

fn font_pairs(form: &Form) -> Result<Answer, String> {
    // Todas libres, con licencia SIL OFL.
    const PAIRS: [[(&str, &str); 4]; 5] = [
        [
            ("Playfair Display", "Source Sans 3"),
            ("Fraunces", "Inter"),
            ("Cormorant Garamond", "Montserrat"),
            ("DM Serif Display", "DM Sans"),
        ],
        [("Space Grotesk", "Inter"), ("Sora", "Work Sans"), ("Archivo", "IBM Plex Sans"), ("Manrope", "Manrope")],
        [
            ("Lora", "Lato"),
            ("Merriweather", "Open Sans"),
            ("Libre Baskerville", "Source Serif 4"),
            ("Literata", "Atkinson Hyperlegible"),
        ],
        [("Baloo 2", "Nunito"), ("Fredoka", "Quicksand"), ("Bricolage Grotesque", "Figtree"), ("Righteous", "Poppins")],
        [
            ("JetBrains Mono", "Inter"),
            ("IBM Plex Mono", "IBM Plex Sans"),
            ("Space Mono", "Work Sans"),
            ("Fira Code", "Fira Sans"),
        ],
    ];
    let mut out = Rows::default();
    for (title, body) in PAIRS[form.choice(0).min(4)] {
        out.text(title, format!("{} {body}", tr("with", "con")));
    }
    out.done()
}

fn clamp(small: f64, large: f64, narrow: f64, wide: f64, root: f64) -> Result<String, String> {
    if narrow >= wide || root <= 0.0 {
        return Err(tr(
            "The narrow screen must be narrower than the wide one",
            "La pantalla estrecha debe ser menor que la ancha",
        )
        .into());
    }
    let slope = (large - small) / (wide - narrow);
    let start = small - slope * narrow;
    let rem = |n: f64| format!("{}rem", num((n / root * 10_000.0).round() / 10_000.0));
    let (sign, start) = if start < 0.0 { ("-", -start) } else { ("+", start) };
    let view = num((slope * 100.0 * 10_000.0).round() / 10_000.0);
    // En `clamp` el primero es el menor, aunque el texto encoja en pantallas grandes.
    Ok(format!("clamp({}, {view}vw {sign} {}, {})", rem(small.min(large)), rem(start), rem(small.max(large))))
}

fn type_numbers(form: &Form) -> Result<Answer, String> {
    let v = |i| form.number(i);
    let mut out = Rows::default();
    match form.op {
        Op::Spacing => {
            let base = v(0)?;
            for i in 1..=form.whole(1, 1, 50)? {
                let size = base * i as f64;
                out.text(&format!("{i} ×"), format!("{} px · {} rem", show(size), show(size / 16.0)));
            }
        }
        Op::GridCalc => {
            let (width, columns, gutter, margin) = (v(0)?, form.whole(1, 1, 48)?, v(2)?, v(3)?);
            let column = (width - 2.0 * margin - gutter * (columns as f64 - 1.0)) / columns as f64;
            if column <= 0.0 {
                return Err(tr("There is no room for the columns", "No queda sitio para las columnas").into());
            }
            out.text(tr("Each column", "Cada columna"), format!("{} px", show(column)));
            for n in 2..=columns {
                out.text(
                    &format!("{n} {}", tr("columns", "columnas")),
                    format!("{} px", show(column * n as f64 + gutter * (n as f64 - 1.0))),
                );
            }
            out.text("CSS", format!("grid-template-columns: repeat({columns}, 1fr); gap: {}px;", num(gutter)));
        }
        Op::Golden => {
            let (n, golden) = (v(0)?, f64::midpoint(1.0, 5f64.sqrt()));
            out.text(tr("Longer side", "Lado mayor"), show(n * golden)).text(tr("Shorter side", "Lado menor"), show(n / golden));
            out.text(tr("Divided in two", "Partido en dos"), format!("{} + {}", show(n / golden), show(n - n / golden)));
        }
        Op::Clamp => {
            out.text("CSS", format!("font-size: {};", clamp(v(0)?, v(1)?, v(2)?, v(3)?, v(4)?)?));
        }
        _ => {
            let (small, large, narrow, wide, ratio) = (v(0)?, v(1)?, v(2)?, v(3)?, RATIO[form.choice(4).min(5)]);
            // En pantallas pequeñas los títulos crecen menos.
            let gentle = 1.0 + (ratio - 1.0) * 0.75;
            for (name, step) in [("h1", 5), ("h2", 4), ("h3", 3), ("h4", 2), ("h5", 1), ("p", 0), ("small", -1)] {
                out.text(
                    name,
                    format!("font-size: {};", clamp(small * gentle.powi(step), large * ratio.powi(step), narrow, wide, 16.0)?),
                );
            }
        }
    }
    out.done()
}

/// Los colores de una lista, repartidos por igual.
fn stops(form: &Form, i: usize) -> Result<Vec<Rgb>, String> {
    let colors = form.lines(i).map(read).collect::<Result<Vec<_>, _>>()?;
    if colors.len() < 2 {
        Err(tr("Write two colors or more, one per line", "Escribe dos colores o más, uno por línea").into())
    } else {
        Ok(colors)
    }
}

fn part(i: usize, count: usize) -> f64 {
    (i as f64 / (count - 1).max(1) as f64 * 1000.0).round() / 10.0
}

/// Un degradado de SVG con el mismo ángulo que en CSS, donde 0 es hacia arriba.
fn linear_gradient(id: &str, degrees: f64, w: f64, h: f64, colors: &[Rgb]) -> String {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let reach = ((w * sin).abs() + (h * cos).abs()) / 2.0;
    let stops: String = colors
        .iter()
        .enumerate()
        .map(|(i, c)| format!(r#"<stop offset="{}%" stop-color="{}"/>"#, part(i, colors.len()), hex(*c)))
        .collect();
    let (x, y) = (w / 2.0, h / 2.0);
    format!(
        r#"<linearGradient id="{id}" gradientUnits="userSpaceOnUse" x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}">{stops}</linearGradient>"#,
        x - sin * reach,
        y + cos * reach,
        x + sin * reach,
        y - cos * reach
    )
}

pub const PATTERNS: &[(&str, &str)] = &[
    ("Dots", "Puntos"),
    ("Grid", "Cuadrícula"),
    ("Stripes", "Rayas"),
    ("Checks", "Tablero"),
    ("Zigzag", "Zigzag"),
    ("Crosses", "Cruces"),
];

/// Un motivo que se repite: su SVG, de lado `s`.
fn tile(kind: usize, s: f64, ink: &str) -> String {
    let thin = (s / 12.0).max(1.0);
    match kind {
        0 => format!(r#"<circle cx="{0}" cy="{0}" r="{1}" fill="{ink}"/>"#, s / 2.0, s / 6.0),
        1 => format!(r#"<path d="M0 0H{s}V{thin}H{thin}V{s}H0z" fill="{ink}"/>"#),
        2 => format!(r#"<path d="M0 0H{0}L0 {0}zM{s} 0V{0}L{0} {s}H0z" fill="{ink}"/>"#, s / 2.0),
        3 => format!(r#"<path d="M0 0H{0}V{s}H{s}V{0}H0z" fill="{ink}"/>"#, s / 2.0),
        4 => format!(
            r#"<path d="M0 {1}L{0} {2}L{s} {1}" fill="none" stroke="{ink}" stroke-width="{3}" stroke-linecap="square"/>"#,
            s / 2.0,
            s * 0.7,
            s * 0.3,
            thin * 1.5
        ),
        _ => format!(
            r#"<path d="M{0} {1}V{2}M{1} {0}H{2}" stroke="{ink}" stroke-width="{3}"/>"#,
            s / 2.0,
            s * 0.3,
            s * 0.7,
            thin * 1.5
        ),
    }
}

fn patterned(w: f64, h: f64, kind: usize, s: f64, ink: &str, paper: &str) -> String {
    let body = format!(
        r#"<pattern id="p" width="{s}" height="{s}" patternUnits="userSpaceOnUse">{}</pattern><rect width="{w}" height="{h}" fill="{paper}"/><rect width="{w}" height="{h}" fill="url(#p)"/>"#,
        tile(kind, s, ink)
    );
    svg(w, h, &body)
}

/// Ruido de SVG, que también entienden los navegadores. Se repite cada 400 puntos sin que se note la costura.
fn grain(w: f64, h: f64, size: f64, opacity: f64) -> String {
    format!(
        r#"<filter id="n" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency="{}" numOctaves="3" stitchTiles="stitch"/><feColorMatrix type="saturate" values="0"/></filter><rect width="{w}" height="{h}" filter="url(#n)" opacity="{}"/>"#,
        num(size),
        num(opacity / 100.0)
    )
}

/// Un rectángulo con sombra, como `box-shadow`.
struct Shadow {
    x: f64,
    y: f64,
    blur: f64,
    spread: f64,
    color: String,
    opacity: f64,
}

fn shadowed(id: &str, [x, y, w, h]: [f64; 4], radius: f64, s: &Shadow) -> String {
    format!(
        r#"<filter id="{id}" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="{}"/></filter><rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{}" opacity="{}" filter="url(#{id})"/>"#,
        s.blur / 2.0,
        x + s.x - s.spread,
        y + s.y - s.spread,
        (w + s.spread * 2.0).max(0.0),
        (h + s.spread * 2.0).max(0.0),
        (radius + s.spread).max(0.0),
        s.color,
        s.opacity / 100.0
    )
}

/// La sombra hacia dentro: el borde de fuera, desenfocado y recortado a la caja.
fn sunken(id: &str, [x, y, w, h]: [f64; 4], radius: f64, s: &Shadow) -> String {
    let (left, top, right, bottom) = (x + s.x + s.spread, y + s.y + s.spread, x + w + s.x - s.spread, y + h + s.y - s.spread);
    format!(
        r#"<filter id="{id}" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="{}"/></filter><clipPath id="c{id}"><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}"/></clipPath><g clip-path="url(#c{id})"><path fill-rule="evenodd" d="M{} {}h{}v{}h-{}zM{left} {top}V{bottom}H{right}V{top}z" fill="{}" opacity="{}" filter="url(#{id})"/></g>"#,
        s.blur / 2.0,
        x - w,
        y - h,
        w * 3.0,
        h * 3.0,
        w * 3.0,
        s.color,
        s.opacity / 100.0
    )
}

/// Una caja con cada esquina a su medida: ancho y alto de cada curva, en el orden de CSS.
fn corners([x, y, w, h]: [f64; 4], across: [f64; 4], down: [f64; 4]) -> String {
    let ([a, b, c, d], [e, f, g, i]) = (across, down);
    let (right, bottom) = (x + w, y + h);
    format!(
        "M{} {y}H{}A{b} {f} 0 0 1 {right} {}V{}A{c} {g} 0 0 1 {} {bottom}H{}A{d} {i} 0 0 1 {x} {}V{}A{a} {e} 0 0 1 {} {y}z",
        x + a,
        right - b,
        y + f,
        bottom - g,
        right - c,
        x + d,
        bottom - i,
        y + e,
        x + a
    )
}

const BOX: [f64; 4] = [140.0, 80.0, 200.0, 140.0];

fn css(form: &Form) -> Result<Answer, String> {
    let v = |i| form.number(i);
    let page = |color: &str, body: &str| svg(480.0, 300.0, &format!(r#"<rect width="480" height="300" fill="{color}"/>{body}"#));
    let [x, y, w, h] = BOX;
    let (css, preview) = match form.op {
        Op::Gradient => {
            let (colors, angle) = (stops(form, 2)?, v(1)?);
            let list: Vec<String> =
                colors.iter().enumerate().map(|(i, c)| format!("{} {}%", hex(*c), num(part(i, colors.len())))).collect();
            if form.choice(0) == 0 {
                let body =
                    linear_gradient("g", angle, 480.0, 300.0, &colors) + r#"<rect width="480" height="300" fill="url(#g)"/>"#;
                (format!("background: linear-gradient({}deg, {});", num(angle), list.join(", ")), svg(480.0, 300.0, &body))
            } else {
                let inside: String = colors
                    .iter()
                    .enumerate()
                    .map(|(i, c)| format!(r#"<stop offset="{}%" stop-color="{}"/>"#, part(i, colors.len()), hex(*c)))
                    .collect();
                let body = format!(
                    r#"<radialGradient id="g" gradientUnits="userSpaceOnUse" cx="240" cy="150" r="{:.2}">{inside}</radialGradient><rect width="480" height="300" fill="url(#g)"/>"#,
                    240f64.hypot(150.0)
                );
                (format!("background: radial-gradient(circle at center, {});", list.join(", ")), svg(480.0, 300.0, &body))
            }
        }
        Op::BoxShadow => {
            let color = form.color(4)?;
            let shadow = Shadow { x: v(0)?, y: v(1)?, blur: v(2)?.max(0.0), spread: v(3)?, color: hex(color), opacity: v(5)? };
            let inset = form.check(6);
            let css = format!(
                "box-shadow: {}{}px {}px {}px {}px {};",
                if inset { "inset " } else { "" },
                num(shadow.x),
                num(shadow.y),
                num(shadow.blur),
                num(shadow.spread),
                rgba(color, shadow.opacity)
            );
            let card = format!(r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="16" fill="#fff"/>"##);
            (
                css,
                page(
                    "#eef2ef",
                    &if inset { card + &sunken("s", BOX, 16.0, &shadow) } else { shadowed("s", BOX, 16.0, &shadow) + &card },
                ),
            )
        }
        Op::Radius => {
            let all = [v(0)?.max(0.0), v(1)?.max(0.0), v(2)?.max(0.0), v(3)?.max(0.0)];
            let list = if all.iter().all(|r| *r == all[0]) {
                format!("{}px", num(all[0]))
            } else {
                all.map(|r| format!("{}px", num(r))).join(" ")
            };
            // Si dos curvas no caben en un lado, el navegador encoge todas por igual.
            let fit = [(all[0] + all[1], w), (all[2] + all[3], w), (all[0] + all[3], h), (all[1] + all[2], h)]
                .iter()
                .map(|(sum, side)| if *sum > *side { side / sum } else { 1.0 })
                .fold(1.0, f64::min);
            let drawn = all.map(|r| r * fit);
            (
                format!("border-radius: {list};"),
                page("#eef2ef", &format!(r##"<path d="{}" fill="#2c6a3b"/>"##, corners(BOX, drawn, drawn))),
            )
        }
        Op::TextShadow => {
            let color = form.color(4)?;
            let (dx, dy, blur, opacity) = (v(1)?, v(2)?, v(3)?.max(0.0), v(5)?);
            let size = (440.0 / f64::from(draw::width(form.text(0), 1.0)).max(1.0)).min(90.0);
            let text = |x: f64, y: f64, more: &str| {
                format!(r#"<text x="{x}" y="{y}" font-size="{size}" text-anchor="middle" {more}>{}</text>"#, escape(form.text(0)))
            };
            let filter = format!(
                r#"<filter id="s" x="-50%" y="-100%" width="200%" height="300%"><feGaussianBlur stdDeviation="{}"/></filter>"#,
                blur / 2.0
            );
            let body = filter
                + &text(
                    240.0 + dx,
                    180.0 + dy,
                    &format!(r#"fill="{}" opacity="{}" filter="url(#s)""#, hex(color), opacity / 100.0),
                )
                + &text(240.0, 180.0, r##"fill="#1b1f1d""##);
            (
                format!("text-shadow: {}px {}px {}px {};", num(dx), num(dy), num(blur), rgba(color, opacity)),
                page("#eef2ef", &body),
            )
        }
        Op::Glass => {
            let (blur, opacity, color, radius) = (v(0)?.max(0.0), v(1)?, form.color(2)?, v(3)?.max(0.0));
            let css = format!(
                "background: {};\nborder: 1px solid {};\nborder-radius: {}px;\nbackdrop-filter: blur({blur}px);\n-webkit-backdrop-filter: blur({blur}px);",
                rgba(color, opacity),
                rgba(color, (opacity + 20.0).min(100.0)),
                num(radius)
            );
            let scene = r##"<rect width="480" height="300" fill="#1f6f8b"/><circle cx="130" cy="90" r="80" fill="#f0a04b"/><circle cx="350" cy="220" r="95" fill="#e4577a"/><path d="M0 250L200 120L300 300H0z" fill="#8fd694"/>"##;
            let card = format!(r#"x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}""#);
            let body = format!(
                r#"<filter id="b" x="0" y="0" width="100%" height="100%"><feGaussianBlur stdDeviation="{blur}"/></filter><clipPath id="c"><rect {card}/></clipPath>{scene}<g clip-path="url(#c)"><g filter="url(#b)">{scene}</g></g><rect {card} fill="{0}" fill-opacity="{1}" stroke="{0}" stroke-opacity="{2}"/>"#,
                hex(color),
                opacity / 100.0,
                (opacity + 20.0).min(100.0) / 100.0
            );
            (css, svg(480.0, 300.0, &body))
        }
        Op::Neumorphism => {
            let (color, size, radius, pressed) = (form.color(0)?, v(1)?.clamp(1.0, 60.0), v(2)?.max(0.0), form.check(3));
            let [light, chroma, hue] = oklch(color);
            let (dark, bright) =
                (from_oklch([light * 0.84, chroma, hue]), from_oklch([(light * 1.1).min(1.0), chroma * 0.6, hue]));
            let inset = if pressed { "inset " } else { "" };
            let css = format!(
                "background: {};\nborder-radius: {}px;\nbox-shadow: {inset}{2}px {2}px {3}px {4}, {inset}-{2}px -{2}px {3}px {5};",
                hex(color),
                num(radius),
                num(size),
                num(size * 2.0),
                hex(dark),
                hex(bright)
            );
            let shadow = |away: f64, color: Rgb| Shadow {
                x: away,
                y: away,
                blur: size * 2.0,
                spread: 0.0,
                color: hex(color),
                opacity: 100.0,
            };
            let card = format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}" fill="{}"/>"#, hex(color));
            let draw = if pressed { sunken } else { shadowed };
            let shades = draw("a", BOX, radius, &shadow(size, dark)) + &draw("b", BOX, radius, &shadow(-size, bright));
            (css, page(&hex(color), &if pressed { card + &shades } else { shades + &card }))
        }
        Op::NeoBrutal => {
            let (color, line, away, radius) = (form.color(0)?, v(1)?.max(0.0), v(2)?, v(3)?.max(0.0));
            let css = format!(
                "background: {};\ncolor: #000;\nborder: {}px solid #000;\nborder-radius: {}px;\nbox-shadow: {3}px {3}px 0 #000;",
                hex(color),
                num(line),
                num(radius),
                num(away)
            );
            let body = format!(
                r##"<rect x="{}" y="{}" width="{w}" height="{h}" rx="{radius}"/><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}"/><rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{}"/>"##,
                x + away,
                y + away,
                x + line,
                y + line,
                (w - 2.0 * line).max(0.0),
                (h - 2.0 * line).max(0.0),
                (radius - line).max(0.0),
                hex(color)
            );
            (css, page("#fff", &body))
        }
        Op::CssButton => {
            let (back, ink, radius, pad) = (form.color(1)?, form.color(2)?, v(3)?.max(0.0), v(4)?.clamp(0.0, 60.0));
            let [light, chroma, hue] = oklch(back);
            let over = from_oklch([light - 0.07, chroma, hue]);
            let css = format!(
                ".button {{\n  padding: {}px {}px;\n  border: 0;\n  border-radius: {}px;\n  background: {};\n  color: {};\n  font: 600 1rem/1.2 system-ui, sans-serif;\n  cursor: pointer;\n  transition: background 0.15s;\n}}\n.button:hover {{ background: {}; }}\n.button:active {{ transform: translateY(1px); }}\n.button:focus-visible {{ outline: 3px solid {3}; outline-offset: 3px; }}",
                num(pad),
                num(pad * 1.7),
                num(radius),
                hex(back),
                hex(ink),
                hex(over)
            );
            let wide = f64::from(draw::width(form.text(0), 16.0)) + pad * 3.4;
            let tall = 19.2 + pad * 2.0;
            let button = |x: f64, color: Rgb| {
                format!(
                    r#"<rect x="{}" y="{}" width="{wide}" height="{tall}" rx="{}" fill="{}"/><text x="{x}" y="156" font-size="16" text-anchor="middle" fill="{}">{}</text>"#,
                    x - wide / 2.0,
                    150.0 - tall / 2.0,
                    radius.min(tall / 2.0),
                    hex(color),
                    hex(ink),
                    escape(form.text(0))
                )
            };
            let words = format!(
                r##"<text x="130" y="230" font-size="12" text-anchor="middle" fill="#5c6660">{}</text><text x="350" y="230" font-size="12" text-anchor="middle" fill="#5c6660">{}</text>"##,
                tr("normal", "normal"),
                tr("with the mouse over it", "con el ratón encima")
            );
            (css, page("#eef2ef", &(button(130.0, back) + &button(350.0, over) + &words)))
        }
        Op::Blob => {
            let (seed, wild, color) = (form.whole(0, 0, 1_000_000)? as u32, v(1)?.clamp(0.0, 100.0), form.color(2)?);
            let [a, b, c, d] = std::array::from_fn(|n| (50.0 + (f64::from(random(seed, n as u32)) - 0.5) * wild * 0.9).round());
            // Cada pareja de esquinas llena su lado: así no quedan tramos rectos.
            let css = format!(
                "width: 300px;\nheight: 300px;\nbackground: {};\nborder-radius: {a}% {}% {b}% {}% / {c}% {d}% {}% {}%;",
                hex(color),
                100.0 - a,
                100.0 - b,
                100.0 - d,
                100.0 - c
            );
            let area = [115.0, 25.0, 250.0, 250.0];
            let curve =
                corners(area, [a, 100.0 - a, b, 100.0 - b].map(|n| n * 2.5), [c, d, 100.0 - d, 100.0 - c].map(|n| n * 2.5));
            (css, page("#eef2ef", &format!(r#"<path d="{curve}" fill="{}"/>"#, hex(color))))
        }
        Op::CssNoise => {
            let (opacity, size, color) = (v(0)?.clamp(0.0, 100.0), v(1)?.clamp(0.01, 5.0), form.color(2)?);
            let image = svg(400.0, 400.0, &grain(400.0, 400.0, size, opacity));
            (
                format!("background-color: {};\nbackground-image: url(\"{}\");", hex(color), crate::svg::data_uri(&image)),
                page(&hex(color), &grain(480.0, 300.0, size, opacity)),
            )
        }
        _ => {
            let (kind, size, ink, paper) = (form.choice(0), v(1)?.clamp(4.0, 400.0), hex(form.color(2)?), hex(form.color(3)?));
            let image = svg(size, size, &tile(kind, size, &ink));
            let css = format!(
                "background-color: {paper};\nbackground-image: url(\"{}\");\nbackground-size: {1}px {1}px;",
                crate::svg::data_uri(&image),
                num(size)
            );
            (css, patterned(480.0, 300.0, kind, size, &ink, &paper))
        }
    };
    Ok(Answer::Css(css, preview))
}

/// Un cartel con título para una red.
fn social(form: &Form) -> Result<String, String> {
    let (width, height) = SIZES[form.choice(0).min(SIZES.len() - 1)];
    let (w, h) = (f64::from(width), f64::from(height));
    let (one, two, ink) = (form.color(4)?, form.color(5)?, hex(form.color(6)?));
    // YouTube solo enseña el centro del encabezado en un teléfono.
    let room =
        if (width, height) == (2560, 1440) { [507.0, 509.0, 1546.0, 423.0] } else { [w * 0.08, h * 0.08, w * 0.84, h * 0.84] };
    let [left, top, wide, tall] = room;
    let footer = if form.text(3).is_empty() { 0.0 } else { tall * 0.09 };
    let mut size = (wide * tall).sqrt() * 0.17;
    // Se encoge hasta que cabe.
    let (title, under, small) = loop {
        let small = size * 0.42;
        let title = wrap(form.text(1), size as f32, wide as f32);
        let under = wrap(form.text(2), small as f32, wide as f32);
        let need = title.len() as f64 * size * 1.12 + under.len() as f64 * small * 1.35 + small;
        if need <= tall - footer * 2.0 || size < 8.0 {
            break (title, under, small);
        }
        size *= 0.93;
    };
    let middle = form.choice(7) == 1;
    let (x, anchor) = if middle { (left + wide / 2.0, "middle") } else { (left, "start") };
    let used =
        title.len() as f64 * size * 1.12 + if under.is_empty() { 0.0 } else { small * 0.6 + under.len() as f64 * small * 1.35 };
    let mut y = top + (tall - footer - used) / 2.0;
    let mut body = linear_gradient("g", 135.0, w, h, &[one, two])
        + &format!(r#"<rect width="{w}" height="{h}" fill="url(#g)"/><g fill="{ink}" text-anchor="{anchor}">"#);
    for line in &title {
        y += size * 1.12;
        body += &format!(r#"<text x="{x}" y="{}" font-size="{size}">{}</text>"#, y - size * 0.27, escape(line));
    }
    y += small * 0.6;
    for line in &under {
        y += small * 1.35;
        body += &format!(r#"<text x="{x}" y="{}" font-size="{small}" opacity=".85">{}</text>"#, y - small * 0.4, escape(line));
    }
    if footer > 0.0 {
        let fit = (wide / f64::from(draw::width(form.text(3), 1.0)).max(0.1)).min(footer * 0.5);
        body += &format!(
            r#"<text x="{x}" y="{}" font-size="{fit}" opacity=".85">{}</text>"#,
            top + tall - footer * 0.2,
            escape(form.text(3))
        );
    }
    Ok(svg(w, h, &(body + "</g>")))
}

fn background(form: &Form, w: f64, h: f64) -> Result<String, String> {
    let (one, two, seed) = (form.color(2)?, form.color(3)?, form.whole(5, 0, 1_000_000)? as u32);
    let r = |i: u32| f64::from(random(seed, i));
    let mut body =
        linear_gradient("g", 135.0, w, h, &[one, two]) + &format!(r#"<rect width="{w}" height="{h}" fill="url(#g)"/>"#);
    let pale = hex(from_oklch({
        let [light, chroma, hue] = oklch(two);
        [(light + 0.16).min(0.97), chroma, hue]
    }));
    match form.choice(4) {
        1 => {
            for layer in 0..4u32 {
                let y = h * (0.45 + 0.14 * f64::from(layer));
                let mut path = format!("M0 {h}V{:.1}", y);
                let step = w / 3.0;
                for i in 0..3u32 {
                    let lift = |n: u32| (r(layer * 20 + i * 3 + n) - 0.5) * h * 0.24;
                    let x = f64::from(i) * step;
                    // El tercer punto queda a la altura de salida: cada tramo enlaza con el siguiente.
                    path += &format!(
                        "C{:.1} {:.1} {:.1} {:.1} {:.1} {y:.1}",
                        x + step / 3.0,
                        y + lift(0),
                        x + step * 2.0 / 3.0,
                        y - lift(0),
                        x + step
                    );
                }
                body += &format!(r#"<path d="{path}V{h}z" fill="{pale}" opacity="{}"/>"#, 0.14 + 0.07 * f64::from(layer));
            }
        }
        2 => (0..14).for_each(|i| {
            body += &format!(
                r#"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="{pale}" opacity="{:.2}"/>"#,
                r(i * 4) * w,
                r(i * 4 + 1) * h,
                (0.04 + r(i * 4 + 2) * 0.2) * w.min(h),
                0.08 + r(i * 4 + 3) * 0.2
            );
        }),
        3 => (0..9).for_each(|i| {
            let (x, thick) = ((r(i * 3) * 1.6 - 0.5) * w, (0.02 + r(i * 3 + 1) * 0.1) * w);
            body += &format!(
                r#"<path d="M{:.1} {h}L{:.1} 0h{thick:.1}L{:.1} {h}z" fill="{pale}" opacity="{:.2}"/>"#,
                x,
                x + h * 0.6,
                x + thick,
                0.08 + r(i * 3 + 2) * 0.2
            );
        }),
        _ => {}
    }
    Ok(svg(w, h, &body))
}

/// Colores para el código: palabras, textos, números y comentarios.
fn highlight(line: &str, inside: &mut bool, dark: bool) -> String {
    const WORDS: &str = " as async await break case catch class const continue def default delete do elif else enum export extends false finally fn for from func function if impl import in interface let loop match mod mut new nil none null pass private pub public return select self static struct super switch then this throw trait true try type use var void where while with yield from where insert into values update set create table end and or not ";
    let [word, string, number, comment] =
        if dark { ["#e58fb8", "#a8d8a0", "#f0b97a", "#8b9891"] } else { ["#a8265f", "#2c6a3b", "#a65a00", "#6b7770"] };
    let paint = |color: &str, text: &str| format!(r#"<tspan fill="{color}">{}</tspan>"#, escape(text));
    let mut out = String::new();
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        let lone = c == '#' && !rest[1..].starts_with(|c: char| c.is_ascii_hexdigit() || c == '[' || c == '!')
            || rest.starts_with("//")
            || rest.starts_with("-- ");
        let (size, color) = if *inside || rest.starts_with("/*") {
            let from = if *inside { 0 } else { 2 };
            let end = rest[from..].find("*/").map(|i| from + i + 2);
            *inside = end.is_none();
            (end.unwrap_or(rest.len()), comment)
        } else if lone {
            (rest.len(), comment)
        } else if matches!(c, '"' | '\'' | '`') {
            let mut escaped = false;
            let end = rest[1..].char_indices().find(|(_, other)| {
                let end = *other == c && !escaped;
                escaped = *other == '\\' && !escaped;
                end
            });
            // Un apóstrofo suelto no abre un texto.
            end.map_or((1, ""), |(i, _)| (i + 2, string))
        } else if c.is_ascii_digit() {
            (rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '.').unwrap_or(rest.len()), number)
        } else if c.is_alphabetic() || c == '_' {
            let size = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
            (size, if WORDS.contains(&format!(" {} ", rest[..size].to_lowercase())) { word } else { "" })
        } else {
            (c.len_utf8(), "")
        };
        out += &if color.is_empty() { escape(&rest[..size]) } else { paint(color, &rest[..size]) };
        rest = &rest[size..];
    }
    out
}

fn code_image(form: &Form) -> Result<String, String> {
    let code = form.values.first().map_or("", String::as_str).replace('\t', "    ");
    let lines: Vec<&str> = code.trim_matches('\n').lines().collect();
    if lines.is_empty() {
        return Err(tr("Paste some code", "Pega algo de código").into());
    }
    if lines.len() > 300 {
        return Err(tr("Use up to 300 lines", "Usa hasta 300 líneas").into());
    }
    form.color(4)?;
    let dark = form.choice(2) == 0;
    let (paper, ink, faint) = if dark { ("#18221a", "#e8f3e8", "#66756b") } else { ("#fbfdfa", "#17241b", "#9aa79f") };
    const LETTER: f64 = 16.0 * 0.602;
    let gutter = if form.check(3) { (lines.len().to_string().len() as f64 + 2.0) * LETTER } else { 0.0 };
    // Las letras anchas, como las chinas, ocupan dos sitios.
    let longest =
        lines.iter().map(|line| line.chars().map(|c| if c as u32 > 0x1100 { 2 } else { 1 }).sum::<usize>()).max().unwrap_or(0);
    let wide = (longest as f64 * LETTER + gutter + 56.0).max(360.0);
    let tall = lines.len() as f64 * 24.0 + 78.0;
    let edge = 48.0;
    let mut body = format!(r#"<rect width="{}" height="{}" fill="{}"/>"#, wide + edge * 2.0, tall + edge * 2.0, form.text(4));
    body += &shadowed(
        "s",
        [edge, edge, wide, tall],
        14.0,
        &Shadow { x: 0.0, y: 14.0, blur: 36.0, spread: 0.0, color: "#000".into(), opacity: 35.0 },
    );
    body += &format!(r#"<rect x="{edge}" y="{edge}" width="{wide}" height="{tall}" rx="14" fill="{paper}"/>"#);
    for (i, color) in ["#ff5f57", "#febc2e", "#28c840"].iter().enumerate() {
        body += &format!(r#"<circle cx="{}" cy="{}" r="6.5" fill="{color}"/>"#, edge + 24.0 + 21.0 * i as f64, edge + 24.0);
    }
    body += &format!(
        r#"<text x="{}" y="{}" font-size="13" fill="{faint}" text-anchor="middle">{}</text><g font-family="Hack" font-size="16" fill="{ink}" xml:space="preserve">"#,
        edge + wide / 2.0,
        edge + 29.0,
        escape(form.text(1))
    );
    let mut inside = false;
    for (i, line) in lines.iter().enumerate() {
        let y = edge + 72.0 + i as f64 * 24.0;
        if form.check(3) {
            body += &format!(
                r#"<text x="{}" y="{y}" fill="{faint}" text-anchor="end">{}</text>"#,
                edge + 28.0 + gutter - LETTER * 2.0,
                i + 1
            );
        }
        body += &format!(r#"<text x="{}" y="{y}">{}</text>"#, edge + 28.0 + gutter, highlight(line, &mut inside, dark));
    }
    Ok(svg(wide + edge * 2.0, tall + edge * 2.0, &(body + "</g>")))
}

pub fn run(form: &Form) -> Result<Answer, String> {
    let v = |i| form.number(i);
    let size = || Ok::<_, String>((form.whole(0, 1, 8000)? as f64, form.whole(1, 1, 8000)? as f64));
    Ok(Answer::Picture(match form.op {
        Op::ColorTools => return color_tools(form),
        Op::PaletteMaker => return palette(form),
        Op::Contrast => return check_contrast(form),
        Op::TypeScale => return type_scale(form),
        Op::FontPairs => return font_pairs(form),
        Op::Spacing | Op::GridCalc | Op::Golden | Op::Clamp | Op::ResponsiveFont => return type_numbers(form),
        Op::SocialImage => social(form)?,
        Op::CodeImage => code_image(form)?,
        Op::Placeholder => {
            let (w, h) = size()?;
            form.color(3)?;
            form.color(4)?;
            let own = format!("{w} × {h}");
            let text = if form.text(2).is_empty() { &own } else { form.text(2) };
            let letter = (w * 0.8 / f64::from(draw::width(text, 1.0)).max(0.1)).min(h * 0.4).min(w.min(h) * 0.2);
            svg(
                w,
                h,
                &format!(
                    r#"<rect width="{w}" height="{h}" fill="{}"/><text x="{}" y="{}" font-size="{letter}" fill="{}" text-anchor="middle">{}</text>"#,
                    form.text(3),
                    w / 2.0,
                    h / 2.0 + letter * 0.35,
                    form.text(4),
                    escape(text)
                ),
            )
        }
        Op::TextFavicon => {
            form.color(1)?;
            form.color(2)?;
            let radius = [96.0, 256.0, 0.0][form.choice(3).min(2)];
            let letter = (400.0 / f64::from(draw::width(form.text(0), 1.0)).max(0.1)).min(380.0);
            svg(
                512.0,
                512.0,
                &format!(
                    r#"<rect width="512" height="512" rx="{radius}" fill="{}"/><text x="256" y="{}" font-size="{letter}" fill="{}" text-anchor="middle">{}</text>"#,
                    form.text(1),
                    256.0 + letter * 0.35,
                    form.text(2),
                    escape(form.text(0))
                ),
            )
        }
        Op::Background => {
            let (w, h) = size()?;
            background(form, w, h)?
        }
        Op::Mesh => {
            let ((w, h), colors, seed) = (size()?, stops(form, 2)?, form.whole(3, 0, 1_000_000)? as u32);
            let mut body = format!(
                r#"<filter id="b" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="{}"/></filter><rect width="{w}" height="{h}" fill="{}"/><g filter="url(#b)">"#,
                w.max(h) * 0.09,
                hex(colors[0])
            );
            for i in 0..(colors.len() as u32 * 2 + 2) {
                let r = |n: u32| f64::from(random(seed, i * 3 + n));
                body += &format!(
                    r#"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="{}"/>"#,
                    r(0) * w,
                    r(1) * h,
                    (0.16 + r(2) * 0.2) * w.max(h),
                    hex(colors[(i as usize + 1) % colors.len()])
                );
            }
            svg(w, h, &(body + "</g>"))
        }
        Op::PatternImage => {
            let (w, h) = size()?;
            patterned(w, h, form.choice(2), v(3)?.clamp(4.0, 1000.0), &hex(form.color(4)?), &hex(form.color(5)?))
        }
        Op::NoiseImage => {
            let (w, h) = size()?;
            let body = format!(r#"<rect width="{w}" height="{h}" fill="{}"/>"#, hex(form.color(2)?))
                + &grain(w, h, v(4)?.clamp(0.01, 5.0), v(3)?.clamp(0.0, 100.0));
            svg(w, h, &body)
        }
        _ => return css(form),
    }))
}

/// Qué letra es y qué trae, de un archivo TTF, OTF o TTC.
pub fn font(bytes: &[u8]) -> Result<String, String> {
    let count = ttf_parser::fonts_in_collection(bytes).unwrap_or(1);
    let mut out = Vec::new();
    for i in 0..count.min(32) {
        let face = ttf_parser::Face::parse(bytes, i)
            .map_err(|_| tr("This is not a TTF, OTF or TTC font", "Esto no es una letra TTF, OTF o TTC"))?;
        // Primero en inglés, que es el que traen todas.
        let name = |id: u16| {
            let all: Vec<_> = face.names().into_iter().filter(|name| name.name_id == id && name.is_unicode()).collect();
            all.iter()
                .find(|name| name.language_id == 0x409)
                .or(all.first())
                .and_then(|name| name.to_string())
                .filter(|text| !text.is_empty())
        };
        let mut rows = Vec::new();
        for (id, label) in [
            (4, tr("Name", "Nombre")),
            (1, tr("Family", "Familia")),
            (2, tr("Style", "Estilo")),
            (5, tr("Version", "Versión")),
            (9, tr("Designer", "Diseño")),
            (13, tr("License", "Licencia")),
            (14, tr("License address", "Dirección de la licencia")),
        ] {
            if let Some(text) = name(id) {
                rows.push(format!("{label}: {}", text.lines().next().unwrap_or("").chars().take(300).collect::<String>()));
            }
        }
        rows.push(format!("{}: {}", tr("Weight", "Grosor"), face.weight().to_number()));
        rows.push(format!("{}: {}", tr("Glyphs", "Dibujos"), face.number_of_glyphs()));
        rows.push(format!(
            "{}: {}",
            tr("Fixed width", "Ancho fijo"),
            if face.is_monospaced() { tr("yes", "sí") } else { tr("no", "no") }
        ));
        let axes: Vec<String> = face
            .variation_axes()
            .into_iter()
            .map(|axis| format!("{} {} - {}", axis.tag, axis.min_value, axis.max_value))
            .collect();
        if !axes.is_empty() {
            rows.push(format!("{}: {}", tr("Variable", "Variable"), axes.join(", ")));
        }
        let missing: String = "áéíóúüñÁÉÍÓÚÜÑ¿¡€".chars().filter(|c| face.glyph_index(*c).is_none()).collect();
        rows.push(format!(
            "{}: {}",
            tr("Spanish", "Español"),
            if missing.is_empty() { tr("complete", "completo").into() } else { format!("{} {missing}", tr("without", "sin")) }
        ));
        out.push(rows.join("\n"));
    }
    Ok(out.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::tests::go;
    use crate::tools::{Panel, TOOLS};

    #[test]
    fn colors_convert_and_come_back() {
        for color in [[44, 106, 59], [0, 0, 0], [255, 255, 255], [255, 0, 0], [12, 200, 250]] {
            assert_eq!(from_oklch(oklch(color)), color);
        }
        let out = go(Op::ColorTools, &["hsl(136, 41%, 29%)"]).unwrap();
        assert!(out.contains("RGB: rgb(44, 104, 60)") && out.contains("HSL: hsl(136, 41%, 29%)"), "{out}");
        assert!(go(Op::ColorTools, &["rojo"]).is_err() && go(Op::ColorTools, &["2C6A3B"]).unwrap().contains("#2C6A3B"));
        // Rojo puro en OKLCH, según la norma de CSS.
        let [l, c, h] = oklch([255, 0, 0]);
        assert!((l - 0.628).abs() < 0.001 && (c - 0.2577).abs() < 0.001 && (h - 29.23).abs() < 0.05, "{l} {c} {h}");
    }

    #[test]
    fn contrast_follows_the_norm() {
        assert!((contrast([0; 3], [255; 3]) - 21.0).abs() < 1e-9 && (contrast([119; 3], [255; 3]) - 4.478).abs() < 0.001);
        let out = go(Op::Contrast, &["#777777", "#FFFFFF"]).unwrap();
        assert!(out.contains("AA (4.5): FAILS") && out.contains("Closest"), "{out}");
        let near = read(out.lines().last().unwrap().rsplit(' ').next().unwrap()).unwrap();
        assert!(contrast(near, [255; 3]) >= 4.5);
    }

    #[test]
    fn sizes_that_follow_the_screen() {
        assert_eq!(clamp(16.0, 24.0, 360.0, 1280.0, 16.0).unwrap(), "clamp(1rem, 0.8696vw + 0.8043rem, 1.5rem)");
        assert_eq!(clamp(16.0, 48.0, 400.0, 800.0, 16.0).unwrap(), "clamp(1rem, 8vw - 1rem, 3rem)");
        assert!(clamp(1.0, 2.0, 5.0, 5.0, 16.0).is_err());
        assert!(go(Op::GridCalc, &["1200", "12", "24", "24"]).unwrap().contains("Each column: 74 px"));
        assert!(go(Op::Golden, &["1000"]).unwrap().contains("1,618.033989"));
        assert!(go(Op::TypeScale, &["16", "2"]).unwrap().contains("h1 { font-size: 3.052rem; } /* 48.8 px */"));
    }

    #[test]
    fn css_is_what_was_asked() {
        assert_eq!(
            go(Op::Gradient, &["0", "90", "#fff\nred\n#000"]).unwrap().lines().next().unwrap(),
            "background: linear-gradient(90deg, #FFFFFF 0%, #FF0000 50%, #000000 100%);"
        );
        assert_eq!(
            go(Op::BoxShadow, &["1", "2", "3", "-4", "#102030", "50", "1"]).unwrap().lines().next().unwrap(),
            "box-shadow: inset 1px 2px 3px -4px rgba(16, 32, 48, 0.5);"
        );
        let glass = go(Op::Glass, &["12", "25", "#FFFFFF", "20"]).unwrap();
        assert!(
            glass.contains("\nbackdrop-filter: blur(12px);\n-webkit-backdrop-filter: blur(12px);")
                && glass.contains("solid rgba(255, 255, 255, 0.45)"),
            "{glass}"
        );
        assert!(go(Op::Radius, &["5", "5", "5", "5"]).unwrap().starts_with("border-radius: 5px;"));
    }

    /// Lo que hace cada una se puede dibujar, y a la medida pedida.
    #[test]
    fn everything_can_be_drawn() {
        for tool in TOOLS.iter().filter(|tool| {
            matches!(tool.panel, Panel::Css | Panel::Backgrounds | Panel::Color | Panel::Posts | Panel::Mockup | Panel::Icons)
                || matches!(tool.op, Op::Spacing | Op::GridCalc | Op::Golden | Op::Clamp | Op::ResponsiveFont)
        }) {
            let values = crate::forms::defaults(tool.op);
            if tool.op.kind() != crate::tools::Kind::Form {
                continue;
            }
            match crate::forms::run(&Form { op: tool.op, values: &values }) {
                Ok(Answer::Css(_, svg) | Answer::Picture(svg)) => {
                    drop(draw::to_width(&svg, 60).unwrap_or_else(|e| panic!("{}: {e}", tool.id)))
                }
                Ok(_) => {}
                Err(e) => assert!(values[0].is_empty(), "{}: {e}", tool.id),
            }
        }
        for (i, size) in SIZES.iter().enumerate() {
            let svg =
                go(Op::SocialImage, &[&i.to_string(), &"Un título larguísimo ".repeat(12), "Y algo más", "@naica"]).unwrap();
            assert_eq!(draw::exact(&svg).unwrap().dimensions(), *size);
        }
        assert_eq!(draw::exact(&go(Op::Placeholder, &["37", "21"]).unwrap()).unwrap().dimensions(), (37, 21));
    }

    #[test]
    fn code_keeps_its_letters() {
        let mut inside = false;
        let line = "let x = \"a\\\"b\"; // don't <3";
        let out = highlight(line, &mut inside, true);
        let plain = regex::Regex::new("<[^>]*>").unwrap().replace_all(&out, "").into_owned();
        assert_eq!(html_escape::decode_html_entities(&plain), line);
        assert!(!inside && highlight("/* a", &mut inside, true).contains("tspan") && inside);
        assert!(!highlight("b */ c", &mut inside, true).is_empty() && !inside);
    }

    #[test]
    fn fonts() {
        let out = font(include_bytes!("../assets/AtkinsonHyperlegibleNext.ttf")).unwrap();
        assert!(out.contains("Atkinson Hyperlegible Next") && out.contains("Spanish: complete"), "{out}");
        assert!(font(b"no").is_err());
    }
}
