//! Lo que se le hace a una sola imagen: recortar, girar, efectos, tapar y quitar el fondo.
use crate::draw;
use crate::forms::Form;
use crate::lang::tr;
use crate::paper::wrap;
use crate::tools::Op;
use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};
use std::collections::VecDeque;

type Rgb = [f32; 3];

/// Cambia cada punto; las filas se reparten entre los núcleos.
fn each(mut image: RgbaImage, change: impl Fn(u32, u32, [f32; 4]) -> [f32; 4] + Sync) -> RgbaImage {
    let width = image.width() as usize;
    if width == 0 {
        return image;
    }
    let rows = (image.height() as usize).div_ceil(std::thread::available_parallelism().map_or(4, usize::from)).max(1);
    std::thread::scope(|scope| {
        for (part, bytes) in image.chunks_mut(width * 4 * rows).enumerate() {
            let change = &change;
            scope.spawn(move || {
                for (i, pixel) in bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let new =
                        change((i % width) as u32, (part * rows + i / width) as u32, [0, 1, 2, 3].map(|c| f32::from(pixel[c])));
                    pixel.iter_mut().zip(new).for_each(|(to, from)| *to = from.round().clamp(0.0, 255.0) as u8);
                }
            });
        }
    });
    image
}

/// Lo mismo, sin tocar la transparencia.
fn colors(image: RgbaImage, change: impl Fn(Rgb) -> Rgb + Sync) -> RgbaImage {
    each(image, |_, _, [r, g, b, a]| {
        let [r, g, b] = change([r, g, b]);
        [r, g, b, a]
    })
}

fn luma([r, g, b]: Rgb) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn times(m: [[f32; 3]; 3], [r, g, b]: Rgb) -> Rgb {
    m.map(|row| row[0] * r + row[1] * g + row[2] * b)
}

/// De 0 a 1 entre dos valores, sin esquinas.
fn step(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Desenfoca sin que el color de lo transparente, que no se ve, manche los bordes.
pub fn blur(image: &RgbaImage, sigma: f32) -> RgbaImage {
    if sigma < 0.3 {
        return image.clone();
    }
    let premultiplied = each(image.clone(), |_, _, [r, g, b, a]| [r * a / 255.0, g * a / 255.0, b * a / 255.0, a]);
    each(imageops::fast_blur(&premultiplied, sigma), |_, _, [r, g, b, a]| {
        if a < 1.0 { [0.0; 4] } else { [r * 255.0 / a, g * 255.0 / a, b * 255.0 / a, a] }
    })
}

/// Ruido que siempre sale igual para el mismo punto, entre 0 y 1.
pub fn noise(x: u32, y: u32, seed: u32) -> f32 {
    let mut n = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    n = (n ^ n >> 15).wrapping_mul(0x2C1B_3C6D);
    n = (n ^ n >> 12).wrapping_mul(0x297A_2D39);
    (n ^ n >> 15) as f32 / u32::MAX as f32
}

/// El lado corto, para que un mismo ajuste se vea igual en una foto grande y en una pequeña.
fn side(image: &RgbaImage) -> f32 {
    image.width().min(image.height()) as f32
}

/// Un punto entre cuatro, con la transparencia ya multiplicada; fuera de la imagen no hay nada.
fn sample(image: &RgbaImage, x: f32, y: f32) -> [f32; 4] {
    let (left, top) = (x.floor(), y.floor());
    let mut out = [0.0; 4];
    for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let (px, py) = (left + dx, top + dy);
        if px < 0.0 || py < 0.0 || px >= image.width() as f32 || py >= image.height() as f32 {
            continue;
        }
        let weight = (1.0 - (x - px).abs()) * (1.0 - (y - py).abs());
        let p = image.get_pixel(px as u32, py as u32).0.map(f32::from);
        (0..3).for_each(|i| out[i] += p[i] * p[3] / 255.0 * weight);
        out[3] += p[3] * weight;
    }
    out
}

/// Gira, agranda e inclina, con un lienzo donde cabe todo.
fn transform(image: &RgbaImage, degrees: f32, scale: f32, skew: f32) -> Result<RgbaImage, String> {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let lean = skew.to_radians().tan();
    let m = [[cos * scale, (cos * lean - sin) * scale], [sin * scale, (sin * lean + cos) * scale]];
    let (w, h) = (image.width() as f32 / 2.0, image.height() as f32 / 2.0);
    let reach = |row: [f32; 2]| ((row[0] * w).abs() + (row[1] * h).abs()) * 2.0;
    let (width, height) = ((reach(m[0]) - 0.01).ceil().max(1.0), (reach(m[1]) - 0.01).ceil().max(1.0));
    if width * height > 268e6 {
        return Err(tr("The result is too large", "El resultado es demasiado grande").into());
    }
    let size = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    Ok(each(RgbaImage::new(width as u32, height as u32), |x, y, _| {
        let (x, y) = (x as f32 + 0.5 - width / 2.0, y as f32 + 0.5 - height / 2.0);
        let [r, g, b, a] =
            sample(image, (m[1][1] * x - m[0][1] * y) / size + w - 0.5, (m[0][0] * y - m[1][0] * x) / size + h - 0.5);
        if a < 0.5 { [0.0; 4] } else { [r * 255.0 / a, g * 255.0 / a, b * 255.0 / a, a] }
    }))
}

/// Pone un color debajo de lo transparente.
pub fn on_color(image: RgbaImage, [r, g, b]: [u8; 3]) -> RgbaImage {
    let under = [r, g, b].map(f32::from);
    each(image, |_, _, [r, g, b, a]| {
        let [r, g, b] = mix(under, [r, g, b], a / 255.0);
        [r, g, b, 255.0]
    })
}

/// Lo que queda dentro de un rectángulo con esquinas redondas, con el borde suave.
pub fn rounded(image: RgbaImage, radius: f32) -> RgbaImage {
    let (w, h) = (image.width() as f32 / 2.0, image.height() as f32 / 2.0);
    let radius = radius.min(w).min(h);
    each(image, |x, y, [r, g, b, a]| {
        let dx = ((x as f32 + 0.5 - w).abs() - (w - radius)).max(0.0);
        let dy = ((y as f32 + 0.5 - h).abs() - (h - radius)).max(0.0);
        [r, g, b, a * (radius + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0)]
    })
}

pub fn framed(image: &RgbaImage, thick: u32, color: [u8; 3]) -> RgbaImage {
    let [r, g, b] = color;
    let mut out = RgbaImage::from_pixel(image.width() + thick * 2, image.height() + thick * 2, Rgba([r, g, b, 255]));
    over(&mut out, image, thick.into(), thick.into());
    out
}

/// El mayor trozo centrado con esa proporción.
fn middle(image: &RgbaImage, width: u32, height: u32) -> [u32; 4] {
    let scale = (f64::from(image.width()) / f64::from(width)).min(f64::from(image.height()) / f64::from(height));
    let fit = |side: u32, most: u32| ((f64::from(side) * scale).round() as u32).clamp(1, most);
    let (w, h) = (fit(width, image.width()), fit(height, image.height()));
    [(image.width() - w) / 2, (image.height() - h) / 2, w, h]
}

pub fn centered(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let [x, y, w, h] = middle(image, width, height);
    imageops::crop_imm(image, x, y, w, h).to_image()
}

/// En el orden del formulario; la primera es libre.
pub const PROPORTIONS: [(u32, u32); 7] = [(0, 0), (1, 1), (4, 3), (3, 2), (16, 9), (9, 16), (4, 5)];

/// Lo marcado o, sin marcar nada, el mayor trozo con la proporción elegida.
pub fn crop_area(form: &Form, image: &RgbaImage) -> Result<[u32; 4], String> {
    match PROPORTIONS[form.choice(1).min(6)] {
        _ if !form.text(0).is_empty() => area(form.text(0), image),
        (0, _) => Ok([0, 0, image.width(), image.height()]),
        (w, h) => Ok(middle(image, w, h)),
    }
}

/// `x, y, ancho, alto` en puntos de la imagen; lo que se salga se recorta.
pub fn area(text: &str, image: &RgbaImage) -> Result<[u32; 4], String> {
    let bad = || format!("{}: {text}", tr("Write the area as x, y, width, height", "Escribe la zona como x, y, ancho, alto"));
    let parts: Option<Vec<u32>> = text.split([',', ' ']).filter(|part| !part.is_empty()).map(|part| part.parse().ok()).collect();
    let [x, y, w, h] = parts.ok_or_else(bad)?[..] else { return Err(bad()) };
    if x >= image.width() || y >= image.height() || w == 0 || h == 0 {
        return Err(format!("{}: {text}", tr("This area is outside the image", "Esta zona queda fuera de la imagen")));
    }
    Ok([x, y, w.min(image.width() - x), h.min(image.height() - y)])
}

fn areas(form: &Form, i: usize, image: &RgbaImage) -> Result<Vec<[u32; 4]>, String> {
    form.lines(i).map(|line| area(line, image)).collect()
}

/// Un aviso en vez de guardar como tapado algo que no lo está.
fn some_areas(form: &Form, image: &RgbaImage) -> Result<Vec<[u32; 4]>, String> {
    let areas = areas(form, 0, image)?;
    if areas.is_empty() {
        Err(tr("Drag over the image to mark what to cover", "Arrastra sobre la imagen para marcar qué tapar").into())
    } else {
        Ok(areas)
    }
}

pub fn blocks(image: &RgbaImage, size: u32) -> RgbaImage {
    let small =
        imageops::resize(image, image.width().div_ceil(size).max(1), image.height().div_ceil(size).max(1), FilterType::Triangle);
    RgbaImage::from_fn(image.width(), image.height(), |x, y| {
        *small.get_pixel((x / size).min(small.width() - 1), (y / size).min(small.height() - 1))
    })
}

/// Rellena los huecos con lo que hay alrededor: promedia lo conocido en copias cada vez más pequeñas y luego vuelve.
// shortcut: solo imita fondos lisos o suaves; para texturas haría falta copiar trozos parecidos de la imagen.
fn heal(image: &mut RgbaImage, areas: &[[u32; 4]]) {
    for &[x, y, w, h] in areas {
        let margin = w.max(h).max(8);
        let (left, top) = (x.saturating_sub(margin), y.saturating_sub(margin));
        let (right, bottom) = ((x + w + margin).min(image.width()), (y + h + margin).min(image.height()));
        let (width, height) = ((right - left) as usize, (bottom - top) as usize);
        let mut first = vec![[0.0f32; 5]; width * height];
        for (i, cell) in first.iter_mut().enumerate() {
            let (px, py) = (left + (i % width) as u32, top + (i / width) as u32);
            if !areas.iter().any(|[x, y, w, h]| (*x..x + w).contains(&px) && (*y..y + h).contains(&py)) {
                let [r, g, b, a] = image.get_pixel(px, py).0.map(f32::from);
                *cell = [r, g, b, a, 1.0];
            }
        }
        let mut levels = vec![(first, width, height)];
        while let Some((cells, width, height)) =
            levels.last().filter(|(cells, w, h)| w * h > 1 && cells.iter().any(|cell| cell[4] == 0.0))
        {
            let (w, h) = (width.div_ceil(2), height.div_ceil(2));
            let mut next = vec![[0.0f32; 5]; w * h];
            for (i, cell) in cells.iter().enumerate() {
                let to = &mut next[i / width / 2 * w + i % width / 2];
                (0..4).for_each(|c| to[c] += cell[c] * cell[4]);
                to[4] += cell[4];
            }
            next.iter_mut()
                .filter(|cell| cell[4] > 0.0)
                .for_each(|cell| *cell = [cell[0] / cell[4], cell[1] / cell[4], cell[2] / cell[4], cell[3] / cell[4], 1.0]);
            levels.push((next, w, h));
        }
        while levels.len() > 1 {
            let (small, sw, sh) = levels.pop().expect("hay más de uno");
            let (cells, width, _) = levels.last_mut().expect("queda uno");
            for (i, cell) in cells.iter_mut().enumerate().filter(|(_, cell)| cell[4] == 0.0) {
                let (fx, fy) = ((i % *width) as f32 / 2.0 - 0.25, (i / *width) as f32 / 2.0 - 0.25);
                let (x0, y0) = (fx.max(0.0) as usize, fy.max(0.0) as usize);
                let (tx, ty) = ((fx - x0 as f32).clamp(0.0, 1.0), (fy - y0 as f32).clamp(0.0, 1.0));
                let at = |x: usize, y: usize| small[y.min(sh - 1) * sw + x.min(sw - 1)];
                let corners = [
                    (at(x0, y0), (1.0 - tx) * (1.0 - ty)),
                    (at(x0 + 1, y0), tx * (1.0 - ty)),
                    (at(x0, y0 + 1), (1.0 - tx) * ty),
                    (at(x0 + 1, y0 + 1), tx * ty),
                ];
                let total: f32 = corners.iter().map(|(c, weight)| c[4] * weight).sum();
                if total > 0.0 {
                    (0..4).for_each(|c| {
                        cell[c] = corners.iter().map(|(corner, weight)| corner[c] * corner[4] * weight).sum::<f32>() / total
                    });
                    cell[4] = 1.0;
                }
            }
        }
        for (i, cell) in levels[0].0.iter().enumerate() {
            let (px, py) = (left + (i % width) as u32, top + (i / width) as u32);
            if (x..x + w).contains(&px) && (y..y + h).contains(&py) {
                image.put_pixel(px, py, Rgba([0, 1, 2, 3].map(|c| cell[c].round() as u8)));
            }
        }
    }
}

fn distance(a: Rgb, b: Rgb) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt() / 4.42
}

/// Quita lo que se parece al borde y está unido a él, como un bote de pintura desde fuera.
fn cut_out(image: &RgbaImage, tolerance: f32) -> RgbaImage {
    let (w, h) = image.dimensions();
    let color = |x: u32, y: u32| {
        let p = image.get_pixel(x, y).0;
        [p[0], p[1], p[2]].map(f32::from)
    };
    let mut gone = vec![false; w as usize * h as usize];
    let edge = (0..w).flat_map(|x| [(x, 0), (x, h - 1)]).chain((0..h).flat_map(|y| [(0, y), (w - 1, y)]));
    let mut next: VecDeque<_> = edge.map(|(x, y)| (x, y, color(x, y))).collect();
    // Los que más se repiten en el borde son fondo; un objeto que lo toca, no.
    let mut common: Vec<(Rgb, usize)> = Vec::new();
    for (_, _, c) in &next {
        match common.iter_mut().find(|(other, _)| distance(*other, *c) < 8.0) {
            Some((_, count)) => *count += 1,
            None => common.push((*c, 1)),
        }
    }
    let least = next.len() / 12;
    next.retain(|(_, _, c)| common.iter().any(|(other, count)| *count > least && distance(*other, *c) < 8.0));
    while let Some((x, y, from)) = next.pop_front() {
        let i = y as usize * w as usize + x as usize;
        if gone[i] || distance(color(x, y), from) > tolerance {
            continue;
        }
        gone[i] = true;
        let near = [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)];
        next.extend(
            near.into_iter()
                .filter(|(x, y)| *x < w && *y < h && !gone[*y as usize * w as usize + *x as usize])
                .map(|(x, y)| (x, y, from)),
        );
    }
    each(image.clone(), |x, y, [r, g, b, a]| {
        // Media de lo que queda alrededor, para que el borde no salga dentado.
        let (mut kept, mut count) = (0, 0);
        for py in y.saturating_sub(1)..(y + 2).min(h) {
            for px in x.saturating_sub(1)..(x + 2).min(w) {
                kept += u32::from(!gone[py as usize * w as usize + px as usize]);
                count += 1;
            }
        }
        let kept = kept as f32 / count as f32;
        [r, g, b, if gone[y as usize * w as usize + x as usize] { 0.0 } else { a * step(0.2, 0.8, kept) }]
    })
}

/// Colores que mejor resumen una imagen y la parte que ocupa cada uno, del más frecuente al menos.
pub fn palette(image: &RgbaImage, count: usize) -> Vec<([u8; 3], f32)> {
    let small = imageops::thumbnail(image, image.width().clamp(1, 128), image.height().clamp(1, 128));
    let points: Vec<Rgb> = small.pixels().filter(|p| p[3] > 127).map(|p| [p[0], p[1], p[2]].map(f32::from)).collect();
    let Some(first) = points.first() else { return Vec::new() };
    // Se empieza por colores alejados entre sí, para no perder uno llamativo pero pequeño.
    let mut centers = vec![*first];
    while centers.len() < count {
        let far = |p: &Rgb| centers.iter().map(|c| distance(*c, *p)).fold(f32::MAX, f32::min);
        match points.iter().map(|p| (far(p), p)).max_by(|a, b| a.0.total_cmp(&b.0)) {
            Some((far, p)) if far > 4.0 => centers.push(*p),
            _ => break,
        }
    }
    let mut sums = Vec::new();
    for _ in 0..16 {
        sums = vec![([0.0f32; 3], 0usize); centers.len()];
        for p in &points {
            let near =
                (0..centers.len()).min_by(|a, b| distance(centers[*a], *p).total_cmp(&distance(centers[*b], *p))).unwrap_or(0);
            (0..3).for_each(|c| sums[near].0[c] += p[c]);
            sums[near].1 += 1;
        }
        for (center, (sum, n)) in centers.iter_mut().zip(&sums).filter(|(_, (_, n))| *n > 0) {
            *center = sum.map(|c| c / *n as f32);
        }
    }
    let mut out: Vec<_> = centers
        .iter()
        .zip(sums)
        .filter(|(_, (_, n))| *n > 0)
        .map(|(c, (_, n))| (c.map(|c| c.round() as u8), n as f32 / points.len() as f32))
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

/// Cómo ve los colores quien no distingue el rojo, el verde o el azul. Machado y otros, 2009.
fn color_blind(image: RgbaImage, kind: usize) -> RgbaImage {
    const KINDS: [[[f32; 3]; 3]; 4] = [
        [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.011820, 0.042940, 0.968881]],
        [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]],
        [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.303900]],
        [[0.2126, 0.7152, 0.0722]; 3],
    ];
    let linear = |c: f32| if c <= 10.31475 { c / 255.0 / 12.92 } else { ((c / 255.0 + 0.055) / 1.055).powf(2.4) };
    let back = |c: f32| 255.0 * if c <= 0.0031308 { c.max(0.0) * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    colors(image, |c| times(KINDS[kind.min(3)], c.map(linear)).map(back))
}

/// Pone una imagen encima de otra. La de `image` trunca, y un fondo opaco dejaba de serlo: un JPG se guardaba como PNG.
pub fn over(under: &mut RgbaImage, above: &RgbaImage, x: i64, y: i64) {
    let (w, h) = (i64::from(under.width()), i64::from(under.height()));
    for (i, j, new) in above.enumerate_pixels() {
        let (x, y) = (x + i64::from(i), y + i64::from(j));
        if new[3] == 0 || !(0..w).contains(&x) || !(0..h).contains(&y) {
            continue;
        }
        let old = under.get_pixel_mut(x as u32, y as u32);
        let (a, b) = (u32::from(new[3]) * 255, u32::from(old[3]) * (255 - u32::from(new[3])));
        let whole = a + b;
        for c in 0..3 {
            old[c] = ((u32::from(new[c]) * a + u32::from(old[c]) * b + whole / 2) / whole) as u8;
        }
        old[3] = ((whole + 127) / 255) as u8;
    }
}

/// Dibuja un SVG encima, a la medida de la imagen.
pub fn stamp(image: &mut RgbaImage, body: &str) -> Result<(), String> {
    let (w, h) = image.dimensions();
    let drawn = draw::exact(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">{body}</svg>"#
    ))?;
    over(image, &drawn, 0, 0);
    Ok(())
}

/// Texto en varias líneas, centrado en `x`, con contorno. `y` es la primera línea base.
fn lines(text: &[String], x: f32, y: f32, size: f32, anchor: &str, color: &str, outline: &str) -> String {
    let row = |(i, line): (usize, &String)| {
        format!(
            r#"<text x="{x}" y="{}" font-size="{size}" text-anchor="{anchor}" fill="{color}" stroke="{outline}" stroke-width="{}" stroke-linejoin="round" paint-order="stroke">{}</text>"#,
            y + i as f32 * size * 1.15,
            if outline == "none" { 0.0 } else { size * 0.16 },
            draw::escape(line)
        )
    };
    text.iter().enumerate().map(row).collect()
}

fn write_on(form: &Form, mut image: RgbaImage) -> Result<RgbaImage, String> {
    let (w, h) = (image.width() as f32, image.height() as f32);
    let room = w * 0.94;
    match form.op {
        Op::Meme => {
            let size = side(&image) * form.number(2)? as f32 / 100.0;
            let top = wrap(&form.text(0).to_uppercase(), size, room);
            let bottom = wrap(&form.text(1).to_uppercase(), size, room);
            let start = h - h * 0.03 - size * 0.25 - (bottom.len().max(1) - 1) as f32 * size * 1.15;
            let body = lines(&top, w / 2.0, h * 0.03 + size * 0.85, size, "middle", "#fff", "#000")
                + &lines(&bottom, w / 2.0, start, size, "middle", "#fff", "#000");
            stamp(&mut image, &body)?;
        }
        Op::CaptionBar => {
            let size = side(&image) * form.number(1)? as f32 / 100.0;
            let text = wrap(form.text(0), size, room);
            let bar = (text.len() as f32 * size * 1.15 + size) as u32;
            let [r, g, b] = form.color(3)?;
            let above = form.choice(4) == 0;
            let mut out = RgbaImage::from_pixel(image.width(), image.height() + bar, Rgba([r, g, b, 255]));
            over(&mut out, &image, 0, if above { bar.into() } else { 0 });
            form.color(2)?;
            stamp(
                &mut out,
                &lines(&text, w / 2.0, size * 1.3 + if above { 0.0 } else { h }, size, "middle", form.text(2), "none"),
            )?;
            return Ok(out);
        }
        Op::TextOn => {
            let size = side(&image) * form.number(1)? as f32 / 100.0;
            let text = wrap(form.text(0), size, room);
            let tall = (text.len().max(1) - 1) as f32 * size * 1.15;
            let (column, row) = (form.choice(3) % 3, form.choice(3) / 3);
            let (x, anchor) = [(w * 0.03, "start"), (w / 2.0, "middle"), (w * 0.97, "end")][column];
            let y = [h * 0.03 + size * 0.85, h / 2.0 - tall / 2.0 + size * 0.35, h * 0.97 - tall - size * 0.25][row.min(2)];
            form.color(2)?;
            stamp(&mut image, &lines(&text, x, y, size, anchor, form.text(2), if form.check(4) { "#000" } else { "none" }))?;
        }
        _ => {
            let size = side(&image) * form.number(1)? as f32 / 100.0;
            let text = form.text(0);
            form.color(3)?;
            let mut body = String::new();
            let wide = draw::width(text, size);
            if form.choice(4) == 0 {
                // Repetida en diagonal, para que recortar una esquina no la quite.
                let (across, down) = (wide + size * 2.0, size * 4.0);
                let reach = w.hypot(h);
                let count = (reach / across).ceil() as i32 + 1;
                for row in -(reach / down / 2.0).ceil() as i32..=(reach / down / 2.0).ceil() as i32 {
                    for column in -count / 2 - 1..=count / 2 + 1 {
                        let shift = if row % 2 == 0 { 0.0 } else { across / 2.0 };
                        body += &format!(
                            r#"<text x="{}" y="{}">{}</text>"#,
                            column as f32 * across + shift,
                            row as f32 * down,
                            draw::escape(text)
                        );
                    }
                }
                body =
                    format!(r#"<g transform="translate({} {}) rotate(-30)" text-anchor="middle">{body}</g>"#, w / 2.0, h / 2.0);
            } else {
                let gap = side(&image) * 0.03;
                let (x, y) = [
                    (w - gap - wide, h - gap),
                    (gap, h - gap),
                    (w - gap - wide, gap + size),
                    (gap, gap + size),
                    ((w - wide) / 2.0, h / 2.0 + size * 0.35),
                ][form.choice(4).min(5) - 1];
                body = format!(r#"<text x="{x}" y="{y}">{}</text>"#, draw::escape(text));
            }
            stamp(
                &mut image,
                &format!(r#"<g font-size="{size}" fill="{}" opacity="{}">{body}</g>"#, form.text(3), form.number(2)? / 100.0),
            )?;
        }
    }
    Ok(image)
}

pub fn edit(form: &Form, image: &RgbaImage) -> Result<RgbaImage, String> {
    let v = |i: usize| form.number(i).map(|n| n as f32);
    let (w, h) = image.dimensions();
    let short = side(image);
    let copy = || image.clone();
    let gray = |image: &RgbaImage| -> Vec<f32> { image.pixels().map(|p| luma([p[0], p[1], p[2]].map(f32::from))).collect() };
    Ok(match form.op {
        Op::Crop => {
            let [x, y, w, h] = crop_area(form, image)?;
            imageops::crop_imm(image, x, y, w, h).to_image()
        }
        Op::Turn => {
            let turned = match form.choice(0) {
                1 => imageops::rotate90(image),
                2 => imageops::rotate180(image),
                3 => imageops::rotate270(image),
                _ => copy(),
            };
            let turned = if v(1)? == 0.0 { turned } else { transform(&turned, v(1)?, 1.0, 0.0)? };
            if form.check(2) { turned } else { on_color(turned, form.color(3)?) }
        }
        Op::Flip => match form.choice(0) {
            0 => imageops::flip_horizontal(image),
            1 => imageops::flip_vertical(image),
            _ => imageops::rotate180(image),
        },
        Op::Transform => transform(image, v(0)?, v(1)?.max(1.0) / 100.0, v(2)?)?,
        Op::Circle => {
            let square = centered(image, 1, 1);
            let ring = (square.width() as f32 * v(0)? / 100.0).round() as u32;
            if ring == 0 {
                rounded(square, f32::MAX)
            } else {
                let inner = rounded(square, f32::MAX);
                rounded(framed(&inner, ring, form.color(1)?), f32::MAX)
            }
        }
        Op::Rounded => rounded(copy(), short * v(0)? / 100.0),
        Op::Border => {
            let thick = (short * v(0)? / 100.0).round() as u32;
            rounded(framed(image, thick, form.color(1)?), short * v(2)? / 100.0)
        }

        Op::Adjust => {
            let (light, contrast, saturation, warm) = (v(0)? * 1.28, v(1)? / 100.0, 1.0 + v(2)? / 100.0, v(3)? * 0.4);
            // Con contraste al máximo queda casi en blanco y negro, no dividido entre cero.
            let contrast = if contrast >= 0.0 { 1.0 + contrast * 3.0 } else { 1.0 + contrast };
            colors(image.clone(), |c| {
                let c = c.map(|c| (c - 127.5) * contrast + 127.5 + light);
                let [r, g, b] = mix([luma(c); 3], c, saturation);
                [r + warm, g, b - warm]
            })
        }
        Op::Gray => {
            let amount = v(0)? / 100.0;
            colors(copy(), |c| mix(c, [luma(c); 3], amount))
        }
        Op::Sepia => {
            let amount = v(0)? / 100.0;
            colors(copy(), |c| {
                mix(
                    c,
                    times([[0.393, 0.769, 0.189], [0.349, 0.686, 0.168], [0.272, 0.534, 0.131]], c).map(|c| c.min(255.0)),
                    amount,
                )
            })
        }
        Op::Invert => colors(copy(), |c| c.map(|c| 255.0 - c)),
        Op::Duotone => {
            let (dark, light) = (form.color(0)?.map(f32::from), form.color(1)?.map(f32::from));
            colors(copy(), |c| mix(dark, light, luma(c) / 255.0))
        }
        Op::Colorize => {
            let (tint, amount) = (form.color(0)?.map(f32::from), v(1)? / 100.0);
            colors(copy(), |c| {
                let light = luma(c) / 127.5;
                mix(c, if light < 1.0 { tint.map(|t| t * light) } else { mix(tint, [255.0; 3], light - 1.0) }, amount)
            })
        }
        Op::Posterize => {
            let levels = v(0)?.max(2.0) - 1.0;
            colors(copy(), |c| c.map(|c| (c / 255.0 * levels).round() * 255.0 / levels))
        }
        Op::Threshold => {
            let level = v(0)? * 2.55;
            colors(copy(), |c| [if luma(c) >= level { 255.0 } else { 0.0 }; 3])
        }
        Op::Solarize => {
            let level = v(0)? * 2.55;
            colors(copy(), |c| c.map(|c| if c > level { 255.0 - c } else { c }))
        }
        Op::Gamma => {
            let power = 1.0 / v(0)?.max(0.1);
            colors(copy(), |c| c.map(|c| (c / 255.0).powf(power) * 255.0))
        }
        Op::Hue => {
            let (s, c) = v(0)?.to_radians().sin_cos();
            // La misma cuenta que `hue-rotate` en CSS.
            let m = [
                [0.213 + c * 0.787 - s * 0.213, 0.715 - c * 0.715 - s * 0.715, 0.072 - c * 0.072 + s * 0.928],
                [0.213 - c * 0.213 + s * 0.143, 0.715 + c * 0.285 + s * 0.140, 0.072 - c * 0.072 - s * 0.283],
                [0.213 - c * 0.213 - s * 0.787, 0.715 - c * 0.715 + s * 0.715, 0.072 + c * 0.928 + s * 0.072],
            ];
            colors(copy(), |c| times(m, c))
        }
        Op::Vignette => {
            let amount = v(0)? / 100.0;
            each(copy(), |x, y, [r, g, b, a]| {
                let far = ((x as f32 + 0.5) / w as f32 * 2.0 - 1.0).hypot((y as f32 + 0.5) / h as f32 * 2.0 - 1.0);
                let light = 1.0 - amount * step(0.5, 1.45, far);
                [r * light, g * light, b * light, a]
            })
        }
        Op::Grain => {
            let amount = v(0)? * 1.2;
            // El grano crece con la foto; si no, en una grande no se vería.
            let size = (short / 1200.0).round().max(1.0) as u32;
            each(copy(), |x, y, [r, g, b, a]| {
                let grain = (noise(x / size, y / size, 1) + noise(x / size, y / size, 2) - 1.0) * amount;
                [r + grain, g + grain, b + grain, a]
            })
        }
        Op::Blur => blur(image, short * v(0)? / 1000.0),
        Op::Sharpen => {
            let (soft, amount) = (blur(image, (short / 1000.0).max(0.8)), v(0)? / 50.0);
            each(copy(), |x, y, [r, g, b, a]| {
                let p = soft.get_pixel(x, y).0.map(f32::from);
                [r + (r - p[0]) * amount, g + (g - p[1]) * amount, b + (b - p[2]) * amount, a]
            })
        }
        Op::Emboss | Op::Edges => {
            let light = gray(&blur(image, short / 1500.0));
            let at =
                |x: i64, y: i64| light[(y.clamp(0, i64::from(h) - 1) * i64::from(w) + x.clamp(0, i64::from(w) - 1)) as usize];
            let (amount, emboss, white) = (v(0)? / 25.0, form.op == Op::Emboss, form.op == Op::Edges && form.check(1));
            each(copy(), |x, y, [.., a]| {
                let (x, y) = (i64::from(x), i64::from(y));
                let new = if emboss {
                    127.5
                        + (at(x + 1, y + 1) - at(x - 1, y - 1) + at(x + 1, y) - at(x - 1, y) + at(x, y + 1) - at(x, y - 1))
                            * amount
                } else {
                    let dx = at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1)
                        - at(x - 1, y - 1)
                        - 2.0 * at(x - 1, y)
                        - at(x - 1, y + 1);
                    let dy = at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1)
                        - at(x - 1, y - 1)
                        - 2.0 * at(x, y - 1)
                        - at(x + 1, y - 1);
                    let edge = dx.hypot(dy) * amount / 2.0;
                    if white { 255.0 - edge } else { edge }
                };
                [new, new, new, a]
            })
        }
        Op::Sketch => {
            let gray = colors(copy(), |c| [luma(c); 3]);
            let soft = blur(&colors(gray.clone(), |c| c.map(|c| 255.0 - c)), short * v(0)? / 2000.0);
            each(gray, |x, y, [l, _, _, a]| {
                let new = (l * 255.0 / (255.0 - f32::from(soft.get_pixel(x, y)[0])).max(1.0)).min(255.0);
                [new, new, new, a]
            })
        }
        Op::Halftone => {
            let cell = (short * v(0)? / 400.0).max(3.0);
            let light = gray(&blur(&on_color(copy(), [255; 3]), cell / 3.0));
            let (ink, paper) = (form.color(1)?.map(f32::from), form.color(2)?.map(f32::from));
            let half = std::f32::consts::FRAC_1_SQRT_2;
            each(copy(), |x, y, _| {
                let (x, y) = (x as f32, y as f32);
                // La trama va girada 45 grados, como en imprenta.
                let (u, v) = ((x + y) * half / cell, (y - x) * half / cell);
                let mut dark = 0.0f32;
                // El punto de la celda vecina puede llegar hasta aquí.
                for (du, dv) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                    let (cu, cv) = (u.floor() + du, v.floor() + dv);
                    let (cx, cy) = ((cu - cv) * half * cell, (cu + cv) * half * cell);
                    let (sx, sy) = (cx.clamp(0.0, w as f32 - 1.0) as usize, cy.clamp(0.0, h as f32 - 1.0) as usize);
                    let radius = (1.0 - light[sy * w as usize + sx] / 255.0).sqrt() * cell * 0.72;
                    dark = dark.max((radius - (x - cx).hypot(y - cy) + 0.5).clamp(0.0, 1.0));
                }
                let [r, g, b] = mix(paper, ink, dark);
                [r, g, b, 255.0]
            })
        }
        Op::PixelArt => {
            let block = (w as f32 / v(0)?.max(4.0)).ceil().max(1.0) as u32;
            let palette = palette(image, form.number(1)?.clamp(2.0, 64.0) as usize);
            let near = |c: Rgb| {
                palette
                    .iter()
                    .map(|(p, _)| p.map(f32::from))
                    .min_by(|a, b| distance(*a, c).total_cmp(&distance(*b, c)))
                    .unwrap_or(c)
            };
            colors(blocks(image, block), near)
        }

        Op::Cover => {
            let [r, g, b] = form.color(1)?;
            let mut out = copy();
            for [x, y, w, h] in some_areas(form, image)? {
                (y..y + h).for_each(|y| (x..x + w).for_each(|x| out.put_pixel(x, y, Rgba([r, g, b, 255]))));
            }
            out
        }
        Op::Pixelate => {
            let chosen = areas(form, 0, image)?;
            let size = (short * v(2)? / 100.0).max(2.0);
            let hidden = if form.choice(1) == 0 { blocks(image, size as u32) } else { blur(image, size) };
            if chosen.is_empty() {
                return Ok(hidden);
            }
            let mut out = copy();
            for [x, y, w, h] in chosen {
                imageops::replace(&mut out, &*imageops::crop_imm(&hidden, x, y, w, h), x.into(), y.into());
            }
            out
        }
        Op::Heal => {
            let mut out = copy();
            heal(&mut out, &some_areas(form, image)?);
            out
        }
        Op::CutOut => cut_out(image, v(0)?),
        Op::WhiteOut => {
            let tolerance = v(0)? * 2.55;
            colors_alpha(image, |c| {
                let away = 255.0 - c[0].min(c[1]).min(c[2]);
                let alpha = ((away - tolerance) / 40.0).clamp(0.0, 1.0);
                // Se quita el blanco que ya venía mezclado, que si no deja un halo.
                (if alpha > 0.0 { c.map(|c| 255.0 - (255.0 - c) / alpha.max(away / 255.0)) } else { c }, alpha)
            })
        }
        Op::GreenScreen => {
            let (key, tolerance) = (form.color(0)?.map(f32::from), v(1)?);
            let chroma = |c: Rgb| [(c[2] - luma(c)) / 1.8556, (c[0] - luma(c)) / 1.5748];
            let ([kb, kr], strongest) = (chroma(key), (0..3).max_by(|a, b| key[*a].total_cmp(&key[*b])).unwrap_or(1));
            colors_alpha(image, |mut c| {
                let [b, r] = chroma(c);
                let alpha = step(tolerance, tolerance * 1.6 + 1.0, (b - kb).hypot(r - kr));
                // El reflejo de la tela en el pelo y los bordes.
                let others = (0..3).filter(|i| *i != strongest).map(|i| c[i]).fold(0.0, f32::max);
                c[strongest] = c[strongest].min(others);
                (c, alpha)
            })
        }
        Op::Signature => {
            let ink = form.color(0)?.map(f32::from);
            let level = 100.0 - v(1)?;
            // El papel de una foto tiene sombras: cada trazo se compara con lo que lo rodea.
            let paper = gray(&blur(image, (short / 12.0).max(4.0)));
            each(copy(), |x, y, [r, g, b, a]| {
                let darker = paper[y as usize * w as usize + x as usize] - luma([r, g, b]);
                [ink[0], ink[1], ink[2], a * step(level * 0.4 + 4.0, level * 0.8 + 24.0, darker)]
            })
        }
        Op::ColorBlind => color_blind(copy(), form.choice(0)),
        Op::Watermark | Op::Meme | Op::CaptionBar | Op::TextOn => write_on(form, copy())?,
        Op::Viewer => copy(),
        _ => unreachable!("no edita una imagen"),
    })
}

fn colors_alpha(image: &RgbaImage, change: impl Fn(Rgb) -> (Rgb, f32) + Sync) -> RgbaImage {
    each(image.clone(), |_, _, [r, g, b, a]| {
        let ([r, g, b], alpha) = change([r, g, b]);
        [r, g, b, a * alpha]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms;

    fn apply(op: Op, image: &RgbaImage, set: &[(usize, &str)]) -> Result<RgbaImage, String> {
        let mut values = forms::defaults(op);
        set.iter().for_each(|(i, value)| values[*i] = (*value).into());
        edit(&Form { op, values: &values }, image)
    }

    fn plain(w: u32, h: u32, color: [u8; 4]) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba(color))
    }

    /// Un cuadrado rojo sobre un fondo.
    fn square(background: [u8; 4]) -> RgbaImage {
        RgbaImage::from_fn(60, 40, |x, y| {
            if (20..40).contains(&x) && (10..30).contains(&y) { Rgba([200, 20, 20, 255]) } else { Rgba(background) }
        })
    }

    #[test]
    fn shapes() {
        let image = square([255; 4]);
        assert_eq!(apply(Op::Crop, &image, &[(0, "20, 10, 20, 999")]).unwrap().dimensions(), (20, 30));
        assert_eq!(apply(Op::Crop, &image, &[(1, "1")]).unwrap().dimensions(), (40, 40));
        assert!(apply(Op::Crop, &image, &[(0, "60,0,5,5")]).is_err() && apply(Op::Crop, &image, &[(0, "a")]).is_err());
        assert_eq!(apply(Op::Turn, &image, &[(0, "1")]).unwrap().dimensions(), (40, 60));
        // Girar de verdad 90 grados da lo mismo que el atajo exacto.
        assert_eq!(transform(&image, 90.0, 1.0, 0.0).unwrap(), imageops::rotate90(&image));
        let tilted = apply(Op::Turn, &image, &[(1, "45")]).unwrap();
        assert!((70..73).contains(&tilted.width()) && tilted.get_pixel(0, 0)[3] == 0);
        assert_eq!(apply(Op::Transform, &image, &[(1, "50")]).unwrap().dimensions(), (30, 20));
        let circle = apply(Op::Circle, &image, &[]).unwrap();
        assert_eq!((circle.dimensions(), circle.get_pixel(0, 0)[3], circle.get_pixel(20, 20)[3]), ((40, 40), 0, 255));
        assert_eq!(apply(Op::Border, &image, &[(0, "10"), (2, "0")]).unwrap().dimensions(), (68, 48));
    }

    #[test]
    fn effects_do_what_they_say() {
        let one = |op, color: [u8; 4], set: &[(usize, &str)]| apply(op, &plain(9, 9, color), set).unwrap().get_pixel(4, 4).0;
        assert_eq!(one(Op::Invert, [10, 20, 30, 40], &[]), [245, 235, 225, 40]);
        assert_eq!(one(Op::Gray, [255, 0, 0, 255], &[]), [54, 54, 54, 255]);
        assert_eq!(one(Op::Adjust, [90, 120, 200, 255], &[]), [90, 120, 200, 255]);
        assert_eq!(one(Op::Adjust, [90, 90, 90, 255], &[(0, "100")]), [218, 218, 218, 255]);
        assert_eq!(one(Op::Hue, [200, 40, 90, 255], &[(0, "0")]), [200, 40, 90, 255]);
        assert_eq!(one(Op::Threshold, [130, 130, 130, 255], &[]), [255; 4]);
        assert_eq!(one(Op::Posterize, [100, 100, 100, 255], &[(0, "2")]), [0, 0, 0, 255]);
        assert_eq!(one(Op::Duotone, [0, 0, 0, 255], &[(0, "#102030")]), [16, 32, 48, 255]);
        assert_eq!(one(Op::Edges, [90, 90, 90, 255], &[(1, "0")]), [0, 0, 0, 255]);
        assert_eq!(one(Op::Gamma, [128, 0, 255, 255], &[(0, "1")]), [128, 0, 255, 255]);
        // Un gris se ve gris con cualquier daltonismo.
        assert!(
            ["0", "1", "2", "3"]
                .iter()
                .all(|kind| one(Op::ColorBlind, [120, 120, 120, 255], &[(0, kind)]) == [120, 120, 120, 255])
        );
        let [red, green] = [[200, 60, 40, 255], [120, 120, 40, 255]].map(|c| one(Op::ColorBlind, c, &[]));
        assert!(red[0].abs_diff(green[0]) < 40, "{red:?} {green:?}");
    }

    #[test]
    fn covered_means_gone() {
        let image = square([255; 4]);
        let covered = apply(Op::Cover, &image, &[(0, "20,10,20,20")]).unwrap();
        assert!(covered.pixels().all(|p| *p != Rgba([200, 20, 20, 255])));
        assert!(apply(Op::Cover, &image, &[]).is_err());
        let healed = apply(Op::Heal, &square([10, 200, 90, 255]), &[(0, "18,8,24,24")]).unwrap();
        assert!(healed.pixels().all(|p| *p == Rgba([10, 200, 90, 255])));
        // Tapado del todo no hay de dónde copiar, pero no se cae.
        assert!(apply(Op::Heal, &image, &[(0, "0,0,60,40")]).is_ok());
        let pixelated = apply(Op::Pixelate, &image, &[(0, "0,0,30,40"), (2, "20")]).unwrap();
        assert!(pixelated.get_pixel(35, 20) == image.get_pixel(35, 20) && pixelated != image);
    }

    #[test]
    fn an_opaque_picture_stays_opaque() {
        for alpha in 0..=255 {
            let mut out = RgbaImage::from_pixel(2, 2, Rgba([240, 100, 0, 255]));
            over(&mut out, &RgbaImage::from_pixel(2, 2, Rgba([40, 100, 200, alpha])), 1, -1);
            let mixed = out.get_pixel(1, 0);
            assert_eq!((mixed[1], mixed[3], out.get_pixel(0, 0).0), (100, 255, [240, 100, 0, 255]), "{alpha}");
            let mut clear = RgbaImage::new(1, 1);
            over(&mut clear, &RgbaImage::from_pixel(1, 1, Rgba([40, 100, 200, alpha])), 0, 0);
            assert_eq!(clear.get_pixel(0, 0).0, if alpha == 0 { [0; 4] } else { [40, 100, 200, alpha] });
        }
    }

    #[test]
    fn backgrounds_disappear() {
        for (op, background) in
            [(Op::CutOut, [90, 140, 200, 255]), (Op::WhiteOut, [250, 250, 250, 255]), (Op::GreenScreen, [0, 177, 64, 255])]
        {
            let out = apply(op, &square(background), &[]).unwrap();
            assert_eq!((out.get_pixel(2, 2)[3], out.get_pixel(30, 20).0), (0, [200, 20, 20, 255]), "{op:?}");
        }
        // Lo blanco de dentro no es fondo.
        let mut image = square([255; 4]);
        image.put_pixel(30, 20, Rgba([255; 4]));
        assert_eq!(apply(Op::CutOut, &image, &[]).unwrap().get_pixel(30, 20)[3], 255);
        let paper = RgbaImage::from_fn(200, 100, |x, y| {
            if y == 50 && x > 50 { Rgba([30, 30, 60, 255]) } else { Rgba([200 - (x / 4) as u8, 200, 200, 255]) }
        });
        let out = apply(Op::Signature, &paper, &[(0, "#0000FF")]).unwrap();
        assert_eq!((out.get_pixel(100, 50).0, out.get_pixel(100, 20)[3], out.get_pixel(190, 90)[3]), ([0, 0, 255, 255], 0, 0));
    }

    #[test]
    fn main_colors() {
        let found = palette(&square([10, 200, 90, 255]), 5);
        assert_eq!((found[0].0, found.len()), ([10, 200, 90], 2));
        assert!((found[1].1 - 1.0 / 6.0).abs() < 0.03, "{found:?}");
        assert!(palette(&plain(5, 5, [0; 4]), 3).is_empty());
    }
}
