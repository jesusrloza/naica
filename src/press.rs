//! Lo que cambia un PDF por dentro: sellos, hojas, márgenes, anotaciones, censura, peso y contraseñas.
use crate::canvas::Page;
use crate::draw::{self, escape, width};
use crate::forms::{Answer, Form};
use crate::lang::tr;
use crate::pdf::{self, inherited, ranges};
use crate::render::{self, Paper, dpi};
use crate::tools::{Format, Op};
use crate::{about, images, studio};
use image::{Rgba, RgbaImage, imageops};
use lopdf::content::Content;
use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{
    Dictionary, Document, EncryptionState, EncryptionVersion, LoadOptions, Object, ObjectId, Permissions, Stream, dictionary,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Un PDF tal como se ha elegido.
pub struct Given {
    pub name: String,
    pub bytes: Arc<Vec<u8>>,
}

pub fn gather(paths: &[std::path::PathBuf]) -> Result<Vec<Given>, String> {
    let read = |path: &std::path::PathBuf| {
        let name = crate::files::name(path);
        let bytes = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
        Ok(Given { name, bytes: Arc::new(bytes) })
    };
    paths.iter().map(read).collect()
}

/// El número con que sigue el archivo siguiente.
pub fn after_bates(values: &[String], total: usize) -> Option<usize> {
    let form = Form { op: Op::PdfBates, values };
    Some(form.whole(1, 0, 999_999_999_999).ok()? + chosen(form.text(8), total).ok()?.len())
}

/// Las marcas que se pueden poner, en el orden del formulario. El nombre va escrito en cada línea.
pub const MARKS: &[(&str, &str)] = &[
    ("highlight", "resaltar"),
    ("underline", "subrayar"),
    ("strike", "tachar"),
    ("box", "recuadro"),
    ("text", "texto"),
    ("note", "nota"),
];

const MM: f32 = 72.0 / 25.4;
/// En el orden de `forms::PAPER`, en puntos.
const PAPERS: [(f32, f32); 5] = [(595.276, 841.89), (612.0, 792.0), (612.0, 1008.0), (841.89, 1190.55), (419.528, 595.276)];

pub fn paper(i: usize) -> (f32, f32) {
    PAPERS[i.min(PAPERS.len() - 1)]
}

/// Una transformación de PDF: `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
type Matrix = [f32; 6];

/// Primero `a` y luego `b`.
fn then(a: Matrix, b: Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

/// De una que solo gira, amplía y mueve, sin aplastar nada.
fn inverse(m: Matrix) -> Matrix {
    let d = m[0] * m[3] - m[1] * m[2];
    let [a, b, c, e] = [m[3] / d, -m[1] / d, -m[2] / d, m[0] / d];
    [a, b, c, e, -(m[4] * a + m[5] * c), -(m[4] * b + m[5] * e)]
}

fn at(m: Matrix, x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// El rectángulo que rodea a otro ya transformado: `[x0, y0, x1, y1]`.
fn bounds(m: Matrix, [x0, y0, x1, y1]: [f32; 4]) -> [f32; 4] {
    let corners = [at(m, x0, y0), at(m, x1, y0), at(m, x0, y1), at(m, x1, y1)];
    let least = |pick: fn(&(f32, f32)) -> f32| corners.iter().map(pick).fold(f32::INFINITY, f32::min);
    let most = |pick: fn(&(f32, f32)) -> f32| corners.iter().map(pick).fold(f32::NEG_INFINITY, f32::max);
    [least(|p| p.0), least(|p| p.1), most(|p| p.0), most(|p| p.1)]
}

fn show(m: Matrix) -> String {
    m.map(|n| format!("{n:.5}")).join(" ")
}

/// Con cuatro decimales sobra, y el archivo no se llena de cifras.
fn real(n: f32) -> Object {
    Object::Real((f64::from(n) * 1e4).round() / 1e4)
}

fn list(numbers: [f32; 4]) -> Object {
    numbers.map(real).to_vec().into()
}

/// La parte visible de una página y su giro.
#[derive(Clone, Copy)]
pub struct Leaf {
    pub area: [f32; 4],
    pub turn: i64,
}

impl Leaf {
    pub fn of(doc: &Document, page: ObjectId) -> Leaf {
        let read = |key: &[u8]| {
            let found = inherited(&doc.objects, doc.get_dictionary(page).ok()?, key)?;
            let found = doc.dereference(&found).ok()?.1.as_array().ok()?;
            let n: Vec<f32> = found.iter().filter_map(|n| doc.dereference(n).ok()?.1.as_float().ok()).collect();
            let &[a, b, c, d] = &n[..] else { return None };
            Some([a.min(c), b.min(d), a.max(c), b.max(d)]).filter(|[a, b, c, d]| c - a > 0.5 && d - b > 0.5)
        };
        let whole = read(b"MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
        let crop = read(b"CropBox").unwrap_or(whole);
        let both = [whole[0].max(crop[0]), whole[1].max(crop[1]), whole[2].min(crop[2]), whole[3].min(crop[3])];
        let turn = doc.get_dictionary(page).ok().and_then(|page| inherited(&doc.objects, page, b"Rotate"));
        let turn = turn.and_then(|turn| doc.dereference(&turn).ok()?.1.as_i64().ok()).unwrap_or(0).rem_euclid(360) / 90 * 90;
        Leaf { area: if both[2] > both[0] && both[3] > both[1] { both } else { whole }, turn }
    }

    /// Ancho y alto como se ve.
    pub fn size(&self) -> (f32, f32) {
        let [x0, y0, x1, y1] = self.area;
        if self.turn % 180 == 0 { (x1 - x0, y1 - y0) } else { (y1 - y0, x1 - x0) }
    }

    /// De la página como se ve, con el origen abajo a la izquierda, a sus coordenadas de dentro.
    fn upright(&self) -> Matrix {
        let [x0, y0, x1, y1] = self.area;
        match self.turn {
            90 => [0.0, 1.0, -1.0, 0.0, x1, y0],
            180 => [-1.0, 0.0, 0.0, -1.0, x1, y1],
            270 => [0.0, -1.0, 1.0, 0.0, x0, y1],
            _ => [1.0, 0.0, 0.0, 1.0, x0, y0],
        }
    }

    /// Un rectángulo medido desde arriba a la izquierda, como `x, y, ancho, alto`, en coordenadas de dentro.
    fn inside(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let high = self.size().1;
        bounds(self.upright(), [x, high - y - h, x + w, high - y])
    }
}

pub fn open(bytes: &[u8]) -> Result<Document, String> {
    let mut doc = Document::load_mem(bytes).map_err(|e| e.to_string())?;
    pdf::check(&doc)?;
    // Algunos archivos dicen tener menos objetos de los que tienen, y uno nuevo pisaría a otro.
    doc.max_id = doc.objects.keys().map(|id| id.0).max().unwrap_or(0).max(doc.max_id);
    Ok(doc)
}

fn pages(doc: &Document) -> Vec<ObjectId> {
    doc.get_pages().into_values().collect()
}

fn close(mut doc: Document) -> Result<Vec<u8>, String> {
    doc.prune_objects();
    doc.compress();
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// Las páginas que pide un campo, desde cero; vacío, todas.
pub fn chosen(text: &str, total: usize) -> Result<Vec<usize>, String> {
    if text.trim().is_empty() { Ok((0..total).collect()) } else { ranges(text, total).map(|groups| groups.concat()) }
}

/// Una página como dibujo que se puede poner en otra.
fn as_form(doc: &mut Document, page: ObjectId) -> Result<ObjectId, String> {
    let dict = doc.get_dictionary(page).map_err(|e| e.to_string())?;
    let mut form = dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => list(Leaf::of(doc, page).area) };
    form.set("Resources", inherited(&doc.objects, dict, b"Resources").unwrap_or_else(|| Dictionary::new().into()));
    if let Ok(group) = dict.get(b"Group") {
        form.set("Group", group.clone());
    }
    let content = doc.get_page_content(page);
    Ok(doc.add_object(Stream::new(form, content)))
}

/// Mete en el documento las páginas de otro, como dibujos.
fn bring(doc: &mut Document, bytes: &[u8]) -> Result<Vec<ObjectId>, String> {
    let other = Document::load_mem(bytes).map_err(|e| e.to_string())?;
    let by = doc.max_id;
    for (id, object) in &other.objects {
        let mut object = object.clone();
        pdf::shift(&mut object, by);
        doc.objects.insert((id.0 + by, id.1), object);
    }
    doc.max_id = by + other.objects.keys().map(|id| id.0).max().unwrap_or(0).max(other.max_id);
    pages(&other).into_iter().map(|id| as_form(doc, (id.0 + by, id.1))).collect()
}

/// Añade contenido a una página. Lo que ya tenía queda entre `q` y `Q`, para que su última posición no mueva lo nuevo.
fn write(doc: &mut Document, page: ObjectId, before: &str, after: &str) -> Result<(), String> {
    let mut parts: Vec<Object> = doc.get_page_contents(page).into_iter().map(Object::from).collect();
    parts.insert(0, doc.add_object(Stream::new(dictionary! {}, format!("{before}\nq\n").into_bytes())).into());
    parts.push(doc.add_object(Stream::new(dictionary! {}, format!("\nQ\n{after}\n").into_bytes())).into());
    doc.get_dictionary_mut(page).map_err(|e| e.to_string())?.set("Contents", parts);
    Ok(())
}

/// Da nombre a un dibujo en los recursos de una página, sin tocar los que comparta con otras.
fn named(doc: &mut Document, page: ObjectId, drawing: ObjectId) -> Result<String, String> {
    let name = format!("Naica{}", drawing.0);
    let read =
        |object: Option<&Object>| object.and_then(|o| doc.dereference(o).ok()?.1.as_dict().ok().cloned()).unwrap_or_default();
    let found = inherited(&doc.objects, doc.get_dictionary(page).map_err(|e| e.to_string())?, b"Resources");
    let mut resources = read(found.as_ref());
    let mut drawings = read(resources.get(b"XObject").ok());
    drawings.set(name.as_str(), drawing);
    resources.set("XObject", drawings);
    doc.get_dictionary_mut(page).map_err(|e| e.to_string())?.set("Resources", resources);
    Ok(name)
}

/// Pone un dibujo en una página, encima o debajo de lo que hay.
fn put(doc: &mut Document, page: ObjectId, drawing: ObjectId, m: Matrix, tag: &str, under: bool) -> Result<(), String> {
    let name = named(doc, page, drawing)?;
    let mut piece = format!("q {} cm /{name} Do Q", show(m));
    if !tag.is_empty() {
        // Los lectores de pantalla se saltan lo que no es contenido, y así naica sabe quitar sus marcas de agua.
        piece = format!("/Artifact <</Type /Pagination /Subtype /{tag}>> BDC {piece} EMC");
    }
    if under { write(doc, page, &piece, "") } else { write(doc, page, "", &piece) }
}

/// Dibuja un SVG del tamaño de la página, como se ve, en cada una.
fn stamp(doc: &mut Document, drawings: Vec<(ObjectId, String)>, tag: &str, under: bool) -> Result<(), String> {
    let mut different: Vec<String> = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    let mut places = Vec::new();
    for (page, svg) in drawings {
        let i = *known.entry(svg).or_insert_with_key(|svg| {
            different.push(svg.clone());
            different.len() - 1
        });
        places.push((page, i));
    }
    let forms = bring(doc, &draw::pdf(&different)?)?;
    for (page, i) in places {
        let m = Leaf::of(doc, page).upright();
        put(doc, page, forms[i], m, tag, under)?;
    }
    Ok(())
}

pub fn svg((w, h): (f32, f32), body: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{body}</svg>"#)
}

/// Un PDF con estas páginas y lo que lleva cada una encima. Si no se ha movido ninguna, el resto del archivo queda igual.
pub fn edited(sources: &[Arc<Vec<u8>>], pages_now: &[Page]) -> Result<Vec<u8>, String> {
    let mut docs = sources.iter().map(|bytes| open(bytes)).collect::<Result<Vec<_>, _>>()?;
    let same = docs.len() == 1
        && docs[0].get_pages().len() == pages_now.len()
        && pages_now.iter().enumerate().all(|(i, page)| page.source == Some((0, i)) && page.turn == 0);
    let mut doc = if same {
        docs.swap_remove(0)
    } else {
        let blank: Vec<String> = pages_now.iter().filter(|page| page.source.is_none()).map(|page| svg(page.size, "")).collect();
        let (from, mut next) = (docs.len(), 0);
        if !blank.is_empty() {
            docs.push(open(&draw::pdf(&blank)?)?);
        }
        let pick = |page: &Page| {
            let (doc, number) = page.source.unwrap_or_else(|| {
                next += 1;
                (from, next - 1)
            });
            pdf::Pick { doc, page: number, turn: page.turn }
        };
        pdf::assemble(&docs, &pages_now.iter().map(pick).collect::<Vec<_>>())?
    };
    doc.max_id = doc.objects.keys().map(|id| id.0).max().unwrap_or(0).max(doc.max_id);
    let drawn = pages(&doc).into_iter().zip(pages_now).filter(|(_, page)| !page.items.is_empty());
    let drawn = drawn.map(|(id, page)| (id, svg(page.seen(), &page.svg(false)))).collect();
    stamp(&mut doc, drawn, "", false)?;
    close(doc)
}

/// Un texto en una de las seis posiciones de `forms::PLACE`.
fn label(place: usize, text: &str, (w, h): (f32, f32), (size, color, edge): (f32, &str, f32)) -> String {
    let (x, anchor) = match place % 3 {
        0 => (w / 2.0, "middle"),
        1 => (w - edge, "end"),
        _ => (edge, "start"),
    };
    // La distancia es a la letra, no a su línea de base.
    let y = if place < 3 { h - edge - size * 0.2 } else { edge + size * 0.72 };
    format!(r#"<text x="{x}" y="{y}" font-size="{size}" fill="{color}" text-anchor="{anchor}">{}</text>"#, escape(text))
}

fn hex(form: &Form, i: usize) -> Result<String, String> {
    form.color(i).map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}"))
}

/// Una imagen de este equipo, para ponerla dentro de un SVG.
fn picture(path: &str) -> Result<(String, f32, f32), String> {
    let name = crate::files::name(std::path::Path::new(path));
    let bytes = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
    embed(&studio::open(name, bytes)?)
}

/// La imagen tal cual si se puede; si está girada o su formato no cabe en un PDF, vuelta a guardar.
pub fn embed(source: &studio::Source) -> Result<(String, f32, f32), String> {
    use base64::Engine;
    let opened = &source.opened;
    let (w, h) = opened.picture.dimensions();
    let kept = match opened.format {
        // Sin los datos de la cámara ni el lugar, que nadie espera dentro de un PDF.
        image::ImageFormat::Jpeg | image::ImageFormat::Png if !opened.turned => images::strip(&source.bytes).ok(),
        _ => None,
    };
    let bytes = match kept {
        Some(bytes) => bytes,
        None => images::save(opened.picture.clone(), opened)?.0,
    };
    let kind = image::guess_format(&bytes).map_err(|e| e.to_string())?.to_mime_type();
    Ok((format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)), w as f32, h as f32))
}

fn watermark(form: &Form, (w, h): (f32, f32), image: Option<&(String, f32, f32)>) -> Result<String, String> {
    let (share, angle) = (form.number(2)? as f32 / 100.0, form.number(3)? as f32);
    let opacity = form.number(5)? / 100.0;
    // Lo que cabe en esa dirección sin salirse de la página.
    let (sin, cos) = angle.to_radians().sin_cos();
    let room = (w / cos.abs().max(1e-3)).min(h / sin.abs().max(1e-3)) * share;
    let repeat = form.check(6);
    let long = if repeat { room / 3.0 } else { room };
    let (body, high) = match image {
        Some((uri, iw, ih)) => {
            let high = long * ih / iw;
            (format!(r#"<image href="{uri}" x="{}" y="{}" width="{long}" height="{high}"/>"#, -long / 2.0, -high / 2.0), high)
        }
        None => {
            let text = form.text(0);
            if text.is_empty() {
                return Err(tr("Write a text or choose an image", "Escribe un texto o elige una imagen").into());
            }
            let size = (long / width(text, 1.0).max(0.1)).min(h * 0.5);
            (
                format!(
                    r#"<text y="{}" font-size="{size}" fill="{}" text-anchor="middle">{}</text>"#,
                    size * 0.35,
                    hex(form, 4)?,
                    escape(text)
                ),
                size,
            )
        }
    };
    let mut out = String::new();
    if repeat {
        let (across, down) = (long * 1.35, (high * 1.8).max(long * 0.5));
        let far = w.hypot(h) / 2.0;
        let (columns, rows) = ((far / across).ceil().min(30.0) as i32, (far / down).ceil().min(30.0) as i32);
        for row in -rows..=rows {
            for column in -columns..=columns {
                let shift = if row % 2 == 0 { 0.0 } else { 0.5 };
                out += &format!(
                    r#"<g transform="translate({} {})">{body}</g>"#,
                    (column as f32 + shift) * across,
                    row as f32 * down
                );
            }
        }
    } else {
        out = body;
    }
    Ok(svg(
        (w, h),
        &format!(r#"<g opacity="{opacity}" transform="translate({} {}) rotate({})">{out}</g>"#, w / 2.0, h / 2.0, -angle),
    ))
}

fn stamped(form: &Form, given: &Given, doc: &mut Document) -> Result<(), String> {
    let ids = pages(doc);
    let total = ids.len();
    let last = crate::forms::fields(form.op).len() - 1;
    let which = chosen(form.text(last), total)?;
    if form.op == Op::PdfWatermark {
        let image = if form.text(1).is_empty() { None } else { Some(picture(form.text(1))?) };
        let drawings = which.iter().map(|&i| Ok((ids[i], watermark(form, Leaf::of(doc, ids[i]).size(), image.as_ref())?)));
        let drawings = drawings.collect::<Result<Vec<_>, String>>()?;
        return stamp(doc, drawings, "Watermark", form.check(7));
    }
    // Los tres últimos campos antes de las páginas son letra, color y distancia al borde.
    let color = hex(form, last - 2)?;
    let look =
        (form.number(last - 3)?.clamp(3.0, 100.0) as f32, color.as_str(), form.number(last - 1)?.clamp(0.0, 200.0) as f32 * MM);
    let first = if matches!(form.op, Op::PdfNumbers | Op::PdfBates) { form.whole(1, 0, 999_999_999_999)? } else { 1 };
    let today = crate::clock::today().to_string();
    let stem = given.name.rsplit_once('.').map_or(given.name.as_str(), |(stem, _)| stem);
    let mut drawings = Vec::new();
    for (n, &i) in which.iter().enumerate() {
        // Los números cuentan las páginas numeradas; el encabezado, las del documento.
        let (number, count) = if form.op == Op::PdfHeader { (i + 1, total) } else { (first + n, first + which.len() - 1) };
        let fill = |text: &str| {
            let text = text.replace("{n}", &number.to_string()).replace("{total}", &count.to_string());
            text.replace("{date}", &today).replace("{file}", stem)
        };
        let size = Leaf::of(doc, ids[i]).size();
        let body = match form.op {
            Op::PdfNumbers => label(form.choice(2), &fill(form.text(0)), size, look),
            Op::PdfDate => label(form.choice(1), &fill(form.text(0)), size, look),
            Op::PdfBates => {
                let digits = form.whole(2, 1, 12)?;
                label(form.choice(4), &format!("{}{number:0digits$}{}", form.text(0), form.text(3)), size, look)
            }
            _ => [(0, 5), (1, 3), (2, 4), (3, 2), (4, 0), (5, 1)]
                .into_iter()
                .filter(|(field, _)| !form.text(*field).is_empty())
                .map(|(field, place)| label(place, &fill(form.text(field)), size, look))
                .collect(),
        };
        drawings.push((ids[i], svg(size, &body)));
    }
    stamp(doc, drawings, if form.op == Op::PdfHeader { "Header" } else { "Footer" }, false)
}

/// Quita lo que el propio PDF dice que es una marca de agua, y los textos que se pidan.
fn unmark(form: &Form, doc: &mut Document) -> Result<(), String> {
    let wanted = crate::tools::plain(form.text(0));
    let mut removed = 0;
    let named = |object: Option<&Object>| {
        let text = object.map(|o| format!("{o:?}").to_lowercase()).unwrap_or_default();
        text.contains("watermark") || text.contains("marca de agua")
    };
    for page in pages(doc) {
        let bytes = doc.get_page_content(page);
        let mut content = Content::decode(&bytes).map_err(|e| e.to_string())?;
        let resources = inherited(&doc.objects, doc.get_dictionary(page).map_err(|e| e.to_string())?, b"Resources");
        let resources = resources.and_then(|r| doc.dereference(&r).ok()?.1.as_dict().ok().cloned()).unwrap_or_default();
        let within = |kind: &[u8], name: Option<&Object>| -> Option<Object> {
            let group = doc.dereference(resources.get(kind).ok()?).ok()?.1.as_dict().ok()?;
            Some(doc.dereference(group.get(name?.as_name().ok()?).ok()?).ok()?.1.clone())
        };
        let fonts = doc.get_page_fonts(page).unwrap_or_default();
        let mut font = None;
        // Cuántos bloques marcados hay abiertos dentro de uno que se quita.
        let mut hidden = 0;
        let before = removed;
        let mut kept = Vec::new();
        for operation in content.operations {
            let operator = operation.operator.as_str();
            match operator {
                "BDC" | "BMC" if hidden > 0 => hidden += 1,
                "BDC" => {
                    // Los atributos van escritos ahí mismo o en los recursos.
                    let about = operation.operands.get(1);
                    if named(about) || named(within(b"Properties", about).as_ref()) {
                        hidden = 1;
                        removed += 1;
                    }
                }
                _ => {}
            }
            if hidden > 0 {
                if operator == "EMC" {
                    hidden -= 1;
                }
                // Lo que cambia el estado se queda: si no, se descolocaría lo que sigue.
                if matches!(operator, "q" | "Q" | "BT" | "ET" | "cm" | "gs" | "Tf") {
                    kept.push(operation);
                }
                continue;
            }
            if operator == "Tf" {
                font = operation.operands.first().and_then(|name| fonts.get(name.as_name().ok()?)).copied();
            }
            if !wanted.is_empty() && matches!(operator, "Tj" | "TJ" | "'" | "\"") {
                let text = font.and_then(|font| shown(doc, font, &operation.operands)).unwrap_or_default();
                if crate::tools::plain(&text).contains(&wanted) {
                    removed += 1;
                    continue;
                }
            }
            if operator == "Do"
                && let Some(Object::Stream(drawing)) = within(b"XObject", operation.operands.first())
                && drawing.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|name| name == b"Form")
            {
                let layer = drawing.dict.get(b"OC").ok().and_then(|layer| doc.dereference(layer).ok()).map(|(_, layer)| layer);
                let private =
                    drawing.dict.get(b"PieceInfo").ok().and_then(|info| doc.dereference(info).ok()).map(|(_, info)| info);
                if named(layer) || named(private) {
                    removed += 1;
                    continue;
                }
            }
            kept.push(operation);
        }
        if removed > before {
            content = Content { operations: kept };
            let bytes = content.encode().map_err(|e| e.to_string())?;
            let id = doc.add_object(Stream::new(dictionary! {}, bytes));
            doc.get_dictionary_mut(page).map_err(|e| e.to_string())?.set("Contents", id);
        }
        removed += drop_notes(doc, page, |note| note.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Watermark"));
    }
    if removed == 0 {
        return Err(tr(
            "No watermark found. If it is a text, write it; if it is part of an image, it cannot be removed",
            "No se ha encontrado ninguna marca. Si es un texto, escríbelo; si es parte de una imagen, no se puede quitar",
        )
        .into());
    }
    Ok(())
}

fn shown(doc: &Document, font: &Dictionary, operands: &[Object]) -> Option<String> {
    let encoding = font.get_font_encoding(doc).ok()?;
    let mut out = String::new();
    for part in operands.iter().flat_map(|o| if let Object::Array(parts) = o { parts.iter().collect() } else { vec![o] }) {
        if let Object::String(bytes, _) = part {
            out += &Document::decode_text(&encoding, bytes).ok()?;
        }
    }
    Some(out)
}

fn notes(doc: &Document, page: ObjectId) -> Vec<Object> {
    let found = doc.get_dictionary(page).ok().and_then(|page| page.get(b"Annots").ok());
    found.and_then(|notes| doc.dereference(notes).ok()?.1.as_array().ok().cloned()).unwrap_or_default()
}

/// Quita de una página las anotaciones que cumplan algo, y dice cuántas.
fn drop_notes(doc: &mut Document, page: ObjectId, gone: impl Fn(&Dictionary) -> bool) -> usize {
    let all = notes(doc, page);
    let total = all.len();
    let kept: Vec<Object> =
        all.into_iter().filter(|note| !doc.dereference(note).is_ok_and(|(_, n)| n.as_dict().is_ok_and(&gone))).collect();
    let removed = total - kept.len();
    if removed > 0
        && let Ok(page) = doc.get_dictionary_mut(page)
    {
        page.set("Annots", kept);
    }
    removed
}

/// Pasa anotaciones y formularios a la propia página: se ven igual, y ya no se pueden cambiar.
fn flatten(doc: &mut Document) -> Result<usize, String> {
    let mut done = 0;
    for page in pages(doc) {
        let mut written = Vec::new();
        for note in notes(doc, page) {
            let Some(note) = doc.dereference(&note).ok().and_then(|(_, note)| note.as_dict().ok().cloned()) else { continue };
            let subtype = note.get(b"Subtype").and_then(Object::as_name).unwrap_or_default().to_vec();
            let flags = note.get(b"F").and_then(Object::as_i64).unwrap_or(0);
            // Un enlace sigue siendo un enlace; lo oculto y las ventanitas de las notas no se ven.
            if subtype == b"Link" || subtype == b"Popup" || flags & (2 | 32) != 0 {
                continue;
            }
            let Some(area) = numbers(doc, note.get(b"Rect").ok()) else { continue };
            let Some((look, drawing)) = appearance(doc, &note) else {
                if subtype == b"Widget"
                    && let Some(value) = field_value(doc, &note)
                {
                    written.push((area, value));
                }
                continue;
            };
            let bbox = numbers(doc, drawing.get(b"BBox").ok()).unwrap_or([0.0, 0.0, 1.0, 1.0]);
            let own = drawing.get(b"Matrix").ok().and_then(|m| doc.dereference(m).ok()?.1.as_array().ok().cloned());
            let own: Vec<f32> = own.unwrap_or_default().iter().filter_map(|n| n.as_float().ok()).collect();
            let own: Matrix = own.try_into().unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            // Como manda la norma: la caja del dibujo, ya girada, se ajusta al rectángulo de la anotación.
            let from = bounds(own, bbox);
            let fit = |low: usize, high: usize| {
                let wide = from[high] - from[low];
                if wide > 0.0 { (area[high] - area[low]) / wide } else { 1.0 }
            };
            let (sx, sy) = (fit(0, 2), fit(1, 3));
            put(doc, page, look, [sx, 0.0, 0.0, sy, area[0] - from[0] * sx, area[1] - from[1] * sy], "", false)?;
            done += 1;
        }
        if !written.is_empty() {
            let leaf = Leaf::of(doc, page);
            let (back, high) = (inverse(leaf.upright()), leaf.size().1);
            let body: String = written
                .iter()
                .map(|(area, value)| {
                    let [x0, y0, _, y1] = bounds(back, *area);
                    let size = ((y1 - y0) * 0.7).clamp(4.0, 12.0);
                    // Los campos de varias líneas empiezan arriba.
                    let top = if y1 - y0 > 30.0 { high - y1 + size * 1.1 } else { high - (y0 + y1) / 2.0 + size * 0.35 };
                    let line = |(i, line): (usize, &str)| {
                        let y = top + i as f32 * size * 1.2;
                        format!(r#"<text x="{}" y="{y}" font-size="{size}">{}</text>"#, x0 + 2.0, escape(line))
                    };
                    value.lines().enumerate().map(line).collect::<String>()
                })
                .collect();
            done += written.len();
            stamp(doc, vec![(page, svg(leaf.size(), &body))], "", false)?;
        }
        drop_notes(doc, page, |note| !note.get(b"Subtype").and_then(Object::as_name).is_ok_and(|name| name == b"Link"));
    }
    if let Ok(catalog) = doc.catalog_mut() {
        catalog.remove(b"AcroForm");
    }
    Ok(done)
}

pub fn numbers(doc: &Document, object: Option<&Object>) -> Option<[f32; 4]> {
    let found = doc.dereference(object?).ok()?.1.as_array().ok()?;
    let n: Vec<f32> = found.iter().filter_map(|n| doc.dereference(n).ok()?.1.as_float().ok()).collect();
    let &[a, b, c, d] = &n[..] else { return None };
    Some([a.min(c), b.min(d), a.max(c), b.max(d)])
}

/// El dibujo normal de una anotación; una casilla tiene uno por estado.
fn appearance(doc: &Document, note: &Dictionary) -> Option<(ObjectId, Dictionary)> {
    let looks = doc.dereference(note.get(b"AP").ok()?).ok()?.1.as_dict().ok()?;
    let mut normal = looks.get(b"N").ok()?;
    if let Ok((_, Object::Dictionary(states))) = doc.dereference(normal) {
        normal = states.get(note.get(b"AS").ok()?.as_name().ok()?).ok()?;
    }
    let id = normal.as_reference().ok()?;
    Some((id, doc.get_object(id).ok()?.as_stream().ok()?.dict.clone()))
}

/// Lo escrito en un campo de texto que no trae dibujo: el programa que lo llenó esperaba que lo pusiera el lector.
fn field_value(doc: &Document, note: &Dictionary) -> Option<String> {
    let kind = inherited(&doc.objects, note, b"FT")?;
    if !matches!(kind.as_name(), Ok(b"Tx" | b"Ch")) {
        return None;
    }
    let value = inherited(&doc.objects, note, b"V")?;
    about::string(doc.dereference(&value).ok()?.1).filter(|text| !text.trim().is_empty())
}

/// Páginas nuevas hechas con las de antes: `groups` dice cuáles van en cada hoja, en orden de lectura.
fn sheets(
    doc: &mut Document,
    groups: &[Vec<Option<usize>>],
    cols: usize,
    (w, h): (f32, f32),
    gap: f32,
    border: bool,
) -> Result<(), String> {
    // Lo que no es de la página, como los campos rellenos, se perdería al copiarla.
    flatten(doc)?;
    let ids = pages(doc);
    let rows = groups.first().map_or(1, |group| group.len().div_ceil(cols));
    let (cell_w, cell_h) = ((w - gap * (cols + 1) as f32) / cols as f32, (h - gap * (rows + 1) as f32) / rows as f32);
    if cell_w < 10.0 || cell_h < 10.0 {
        return Err(tr("The space leaves no room for the pages", "La separación no deja sitio para las páginas").into());
    }
    let mut forms: HashMap<usize, (ObjectId, Leaf)> = HashMap::new();
    let mut made = Vec::new();
    for group in groups {
        let (mut drawings, mut content) = (Dictionary::new(), String::new());
        for (n, page) in group.iter().enumerate().filter_map(|(n, page)| Some((n, (*page)?))) {
            let (id, leaf) = match forms.get(&page) {
                Some(known) => *known,
                None => *forms.entry(page).or_insert((as_form(doc, ids[page])?, Leaf::of(doc, ids[page]))),
            };
            let (pw, ph) = leaf.size();
            let scale = (cell_w / pw).min(cell_h / ph);
            let (column, row) = (n % cols, n / cols);
            let x = gap + (cell_w + gap) * column as f32 + (cell_w - pw * scale) / 2.0;
            let y = h - (gap + cell_h) * (row + 1) as f32 + (cell_h - ph * scale) / 2.0;
            let m = then(inverse(leaf.upright()), [scale, 0.0, 0.0, scale, x, y]);
            drawings.set(format!("P{}", id.0), id);
            content += &format!("q {} cm /P{} Do Q\n", show(m), id.0);
            if border {
                content += &format!("q 0.5 w 0.6 G {x:.3} {y:.3} {:.3} {:.3} re S Q\n", pw * scale, ph * scale);
            }
        }
        let content = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
        made.push(dictionary! {
            "Type" => "Page", "MediaBox" => list([0.0, 0.0, w, h]), "Contents" => content,
            "Resources" => dictionary! { "XObject" => drawings },
        });
    }
    let tree = doc.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    for mut page in made {
        page.set("Parent", tree);
        kids.push(doc.add_object(page).into());
    }
    doc.set_object(tree, dictionary! { "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids });
    // Marcadores y enlaces apuntaban a páginas que ya no existen.
    let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
    doc.trailer.set("Root", root);
    Ok(())
}

fn n_up(form: &Form, doc: &mut Document) -> Result<(), String> {
    let each = [2, 4, 6, 8, 9, 16][form.choice(0).min(5)];
    let (w, h) = paper(form.choice(1));
    let gap = form.number(2)?.clamp(0.0, 100.0) as f32 * MM;
    let (pw, ph) = Leaf::of(doc, pages(doc)[0]).size();
    // De pie o tumbada, y más filas o más columnas: como la primera página salga más grande.
    let options =
        [(w, h), (h, w)].into_iter().flat_map(|size| (1..=each).filter(|cols| each % cols == 0).map(move |cols| (size, cols)));
    let scale = |((w, h), cols): &((f32, f32), usize)| {
        let rows = each / cols;
        ((w - gap * (cols + 1) as f32) / *cols as f32 / pw).min((h - gap * (rows + 1) as f32) / rows as f32 / ph)
    };
    let (size, cols) = options.max_by(|a, b| scale(a).total_cmp(&scale(b))).expect("hay opciones");
    let all: Vec<Option<usize>> = (0..pages(doc).len()).map(Some).collect();
    let groups: Vec<_> =
        all.chunks(each).map(|part| part.iter().copied().chain(std::iter::repeat(None)).take(each).collect::<Vec<_>>()).collect();
    sheets(doc, &groups, cols, size, gap, form.check(3))
}

/// Las dos páginas de cada cara para que, dobladas por la mitad, queden en orden.
fn booklet(total: usize) -> Vec<Vec<Option<usize>>> {
    let full = total.next_multiple_of(4);
    let page = |n: usize| (n < total).then_some(n);
    (0..full / 2)
        .map(|side| {
            let (low, high) = (page(side), page(full - 1 - side));
            if side % 2 == 0 { vec![high, low] } else { vec![low, high] }
        })
        .collect()
}

/// Lo que quedaba fuera de la parte visible sigue sin verse aunque la página crezca.
fn clip([x0, y0, x1, y1]: [f32; 4]) -> String {
    format!("{x0:.3} {y0:.3} {:.3} {:.3} re W n", x1 - x0, y1 - y0)
}

fn set_box(doc: &mut Document, page: ObjectId, area: [f32; 4]) -> Result<(), String> {
    let page = doc.get_dictionary_mut(page).map_err(|e| e.to_string())?;
    for key in ["TrimBox", "BleedBox", "ArtBox"] {
        page.remove(key.as_bytes());
    }
    page.set("MediaBox", list(area));
    page.set("CropBox", list(area));
    Ok(())
}

fn crop(form: &Form, doc: &mut Document) -> Result<(), String> {
    let (_, [x, y, w, h]) = area(form.text(0))?;
    let ids = pages(doc);
    for i in chosen(form.text(1), ids.len())? {
        let leaf = Leaf::of(doc, ids[i]);
        let (wide, high) = leaf.size();
        let (right, bottom) = ((x + w).min(wide), (y + h).min(high));
        if right - x < 1.0 || bottom - y < 1.0 {
            return Err(format!("{} {}", tr("The area is outside page", "La zona queda fuera de la página"), i + 1));
        }
        set_box(doc, ids[i], leaf.inside([x, y, right - x, bottom - y]))?;
    }
    Ok(())
}

fn margins(form: &Form, doc: &mut Document) -> Result<(), String> {
    let mut mm = [0.0; 4];
    for (i, side) in mm.iter_mut().enumerate() {
        *side = form.number(i)?.clamp(-1000.0, 1000.0) as f32 * MM;
    }
    let [top, right, bottom, left] = mm;
    let ids = pages(doc);
    for i in chosen(form.text(4), ids.len())? {
        let leaf = Leaf::of(doc, ids[i]);
        let (w, h) = leaf.size();
        if w + left + right < 10.0 || h + top + bottom < 10.0 {
            return Err(tr("No page would be left", "No quedaría página").into());
        }
        let new = bounds(leaf.upright(), [-left, -bottom, w + right, h + top]);
        write(doc, ids[i], &format!("q {}", clip(leaf.area)), "Q")?;
        set_box(doc, ids[i], new)?;
    }
    Ok(())
}

fn resize(form: &Form, doc: &mut Document) -> Result<(), String> {
    let (w, h) = if form.choice(0) == 5 {
        let side =
            |i| form.number(i).ok().filter(|n| (10.0..=5000.0).contains(n)).map(|n| n as f32 * MM).ok_or_else(|| form.bad(i));
        (side(1)?, side(2)?)
    } else {
        paper(form.choice(0))
    };
    let ids = pages(doc);
    for i in chosen(form.text(3), ids.len())? {
        let leaf = Leaf::of(doc, ids[i]);
        let (pw, ph) = leaf.size();
        // Una página apaisada va a una hoja apaisada.
        let (w, h) = if (pw > ph) == (w > h) { (w, h) } else { (h, w) };
        let s = (w / pw).min(h / ph);
        let (w, h) = if leaf.turn % 180 == 0 { (w, h) } else { (h, w) };
        let [x0, y0, x1, y1] = leaf.area;
        let m = [s, 0.0, 0.0, s, (w - (x1 - x0) * s) / 2.0 - x0 * s, (h - (y1 - y0) * s) / 2.0 - y0 * s];
        write(doc, ids[i], &format!("q {} cm {}", show(m), clip(leaf.area)), "Q")?;
        set_box(doc, ids[i], [0.0, 0.0, w, h])?;
        // Enlaces y formularios van aparte del contenido: hay que moverlos con él.
        let moved: Vec<Object> = notes(doc, ids[i])
            .into_iter()
            .map(|note| {
                let Some(mut dict) = doc.dereference(&note).ok().and_then(|(_, note)| note.as_dict().ok().cloned()) else {
                    return note;
                };
                for key in [b"Rect".as_slice(), b"QuadPoints", b"Vertices", b"L", b"CL"] {
                    let points = dict.get(key).ok().and_then(|points| doc.dereference(points).ok()?.1.as_array().ok().cloned());
                    let Some(points) = points else { continue };
                    let n: Vec<f32> = points.iter().filter_map(|n| n.as_float().ok()).collect();
                    let n: Vec<Object> =
                        n.as_chunks::<2>().0.iter().map(|p| at(m, p[0], p[1])).flat_map(|(x, y)| [real(x), real(y)]).collect();
                    dict.set(key, n);
                }
                match note {
                    // En su sitio: el formulario apunta a ella.
                    Object::Reference(id) => {
                        doc.set_object(id, dict);
                        note
                    }
                    _ => dict.into(),
                }
            })
            .collect();
        if !moved.is_empty() {
            doc.get_dictionary_mut(ids[i]).map_err(|e| e.to_string())?.set("Annots", moved);
        }
    }
    Ok(())
}

/// `2: 72, 100, 200, 30`: página, y `x, y, ancho, alto` en puntos desde arriba a la izquierda. Sin página, la primera.
pub fn area(line: &str) -> Result<(usize, [f32; 4]), String> {
    if line.trim().is_empty() {
        return Err(tr("Drag over the page to mark an area", "Arrastra sobre la página para marcar una zona").into());
    }
    let read = || {
        let (page, rest) = line.split_once(':').unwrap_or(("1", line));
        let page = page.trim().parse::<usize>().ok()?.checked_sub(1)?;
        let n = rest
            .split(',')
            .map(|n| n.trim().parse::<f32>().ok().filter(|n| n.is_finite() && *n >= 0.0))
            .collect::<Option<Vec<_>>>()?;
        let area: [f32; 4] = n.try_into().ok()?;
        (area[2] > 0.0 && area[3] > 0.0).then_some((page, area))
    };
    read().ok_or_else(|| {
        format!("{}: «{}»", tr("Write page: x, y, width, height", "Escribe página: x, y, ancho, alto"), line.trim())
    })
}

fn existing(page: usize, total: usize) -> Result<usize, String> {
    if page < total {
        Ok(page)
    } else {
        Err(format!("{} {} ({total})", tr("There is no page", "No existe la página"), page + 1))
    }
}

fn sign(form: &Form, doc: &mut Document) -> Result<(), String> {
    let (page, [x, y, w, h]) = area(form.text(0))?;
    let ids = pages(doc);
    let page = ids[existing(page, ids.len())?];
    let color = hex(form, 4)?;
    let body = if !form.text(2).is_empty() {
        let (uri, ..) = picture(form.text(2))?;
        format!(r#"<image href="{uri}" x="{x}" y="{y}" width="{w}" height="{h}"/>"#)
    } else if !form.text(1).is_empty() {
        let strokes = strokes(form.text(1));
        let all = || strokes.iter().flatten();
        let (left, right) = (all().map(|p| p.0).fold(f32::MAX, f32::min), all().map(|p| p.0).fold(f32::MIN, f32::max));
        let (top, bottom) = (all().map(|p| p.1).fold(f32::MAX, f32::min), all().map(|p| p.1).fold(f32::MIN, f32::max));
        let scale = (w / (right - left).max(1.0)).min(h / (bottom - top).max(1.0));
        let (dx, dy) =
            (x + (w - (right - left) * scale) / 2.0 - left * scale, y + (h - (bottom - top) * scale) / 2.0 - top * scale);
        let line = |stroke: &Vec<(f32, f32)>| {
            let points: Vec<String> =
                stroke.iter().map(|(x, y)| format!("{:.2},{:.2}", x * scale + dx, y * scale + dy)).collect();
            points.join(" ")
        };
        let thick = (2.2 * scale).clamp(0.6, 4.0);
        let lines = strokes.iter().map(|stroke| format!(r#"<polyline points="{}"/>"#, line(stroke))).collect::<String>();
        format!(
            r#"<g fill="none" stroke="{color}" stroke-width="{thick}" stroke-linecap="round" stroke-linejoin="round">{lines}</g>"#
        )
    } else if !form.text(3).is_empty() {
        let name = form.text(3);
        let size = (w / width(name, 1.0).max(0.1)).min(h * 0.8);
        format!(
            r#"<text transform="translate({} {}) skewX(-14)" font-size="{size}" fill="{color}" text-anchor="middle">{}</text>"#,
            x + w / 2.0,
            y + h / 2.0 + size * 0.33,
            escape(name)
        )
    } else {
        return Err(tr(
            "Draw the signature, choose an image or write your name",
            "Dibuja la firma, elige una imagen o escribe tu nombre",
        )
        .into());
    };
    let size = Leaf::of(doc, page).size();
    stamp(doc, vec![(page, svg(size, &body))], "", false)
}

/// Los trazos de `Input::Ink`: puntos `x,y` separados por espacios, y cada trazo por `;`.
pub fn strokes(text: &str) -> Vec<Vec<(f32, f32)>> {
    let point = |text: &str| text.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
    let mut out: Vec<Vec<(f32, f32)>> =
        text.split(';').map(|stroke| stroke.split_whitespace().filter_map(point).collect()).collect();
    out.retain(|stroke| !stroke.is_empty());
    out
}

/// Cada línea es `zona | marca | color | texto`, como la escribe la mesa de trabajo al arrastrar.
fn annotate(form: &Form, doc: &mut Document) -> Result<(), String> {
    let ids = pages(doc);
    if form.lines(0).next().is_none() {
        area("")?;
    }
    for line in form.lines(0) {
        let mut parts = line.splitn(4, '|').map(str::trim);
        let (page, zone) = area(parts.next().unwrap_or(""))?;
        let page = ids[existing(page, ids.len())?];
        let kind = parts.next().unwrap_or("highlight").to_lowercase();
        let bad = || format!("{}: «{line}»", tr("Unknown mark", "Marca desconocida"));
        let kind = MARKS.iter().position(|(english, spanish)| kind == *english || kind == *spanish).ok_or_else(bad)?;
        let color = parts.next().unwrap_or("#FFD94A");
        let [r, g, b] =
            Form { op: Op::PdfAnnotate, values: &["".into(), "".into(), color.into()] }.color(2)?.map(|c| f32::from(c) / 255.0);
        let text = parts.next().unwrap_or("");
        mark(doc, page, kind, zone, [r, g, b], text)?;
    }
    Ok(())
}

/// Una anotación de verdad, que otros programas pueden mover o quitar, con su dibujo para los que no saben hacerlo.
fn mark(doc: &mut Document, page: ObjectId, kind: usize, zone: [f32; 4], [r, g, b]: [f32; 3], text: &str) -> Result<(), String> {
    let leaf = Leaf::of(doc, page);
    let [x, y, w, h] = if kind == 5 { [zone[0], zone[1], 20.0, 20.0] } else { zone };
    let rect = leaf.inside([x, y, w, h]);
    let color = format!("#{:02X}{:02X}{:02X}", (r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8);
    // El dibujo se hace derecho y se gira como la página. Su caja empieza en cero.
    let turned = Leaf { area: [0.0, 0.0, rect[2] - rect[0], rect[3] - rect[1]], turn: leaf.turn }.upright();
    let form = if kind < 4 {
        let drawn = match kind {
            0 => format!("/M gs {r:.3} {g:.3} {b:.3} rg 0 0 {w:.2} {h:.2} re f"),
            1 => format!("{r:.3} {g:.3} {b:.3} RG 1.2 w 0 0.8 m {w:.2} 0.8 l S"),
            2 => format!("{r:.3} {g:.3} {b:.3} RG 1.2 w 0 {0:.2} m {w:.2} {0:.2} l S", h * 0.42),
            _ => format!("{r:.3} {g:.3} {b:.3} RG 1.5 w 0.75 0.75 {:.2} {:.2} re S", (w - 1.5).max(0.1), (h - 1.5).max(0.1)),
        };
        let multiply = dictionary! { "Type" => "ExtGState", "BM" => "Multiply" };
        let resources = dictionary! { "ExtGState" => dictionary! { "M" => multiply } };
        doc.add_object(Stream::new(dictionary! { "Resources" => resources }, drawn.into_bytes()))
    } else {
        let body = if kind == 5 {
            format!(
                r##"<rect x="1" y="1" width="18" height="18" rx="3" fill="{color}" stroke="#333" stroke-width="1"/><path d="M5 7h10M5 10.5h10M5 14h6" stroke="#333" stroke-width="1.3"/>"##
            )
        } else {
            if text.is_empty() {
                return Err(tr("Write the text of the mark", "Escribe el texto de la marca").into());
            }
            // La letra más grande con que cabe entero.
            let mut size = 24.0_f32.min(h * 0.75).max(4.0);
            while size > 4.0 && crate::paper::wrap(text, size, w).len() as f32 * size * 1.25 > h {
                size -= 0.5;
            }
            let line = |(i, line): (usize, &String)| {
                format!(
                    r#"<text y="{}" font-size="{size}" fill="{color}">{}</text>"#,
                    size * (0.95 + 1.25 * i as f32),
                    escape(line)
                )
            };
            crate::paper::wrap(text, size, w).iter().enumerate().map(line).collect()
        };
        bring(doc, &draw::pdf(&[svg((w, h), &body)])?)?[0]
    };
    let dict = &mut doc.get_object_mut(form).and_then(Object::as_stream_mut).map_err(|e| e.to_string())?.dict;
    dict.set("Type", "XObject");
    dict.set("Subtype", "Form");
    dict.set("BBox", list([0.0, 0.0, w, h]));
    dict.set("Matrix", turned.map(real).to_vec());
    let subtype = ["Highlight", "Underline", "StrikeOut", "Square", "FreeText", "Text"][kind];
    let mut note = dictionary! {
        "Type" => "Annot", "Subtype" => subtype, "Rect" => list(rect), "P" => page, "F" => 4,
        "C" => vec![real(r), real(g), real(b)],
        "AP" => dictionary! { "N" => form },
    };
    if kind < 3 {
        let [x0, y0, x1, y1] = rect;
        note.set("QuadPoints", [x0, y1, x1, y1, x0, y0, x1, y0].map(real).to_vec());
    }
    if kind == 4 {
        note.set("DA", Object::string_literal(format!("{r:.3} {g:.3} {b:.3} rg /Helv 12 Tf")));
    }
    if !text.is_empty() {
        note.set("Contents", lopdf::text_string(text));
    }
    let mut all = notes(doc, page);
    all.push(doc.add_object(note).into());
    doc.get_dictionary_mut(page).map_err(|e| e.to_string())?.set("Annots", all);
    Ok(())
}

/// Las páginas con algo tapado pasan a ser una imagen: debajo del negro no queda nada que copiar.
fn redact(form: &Form, given: &Given) -> Result<Vec<u8>, String> {
    let mut doc = open(&given.bytes)?;
    let ids = pages(&doc);
    let mut areas: BTreeMap<usize, Vec<[f32; 4]>> = BTreeMap::new();
    for line in form.lines(0) {
        let (page, zone) = area(line)?;
        areas.entry(existing(page, ids.len())?).or_default().push(zone);
    }
    let words: Vec<&str> = form.lines(1).collect();
    let found = |paper: &Paper, page: usize| {
        let all = words.iter().flat_map(|word| paper.find(page, word));
        Ok((page, all.map(|r| [r.x0 as f32, r.y0 as f32, r.width() as f32, r.height() as f32]).collect::<Vec<_>>()))
    };
    if !words.is_empty() {
        for (page, more) in
            render::each(&given.bytes, &(0..ids.len()).collect::<Vec<_>>(), found)?.into_iter().filter(|f| !f.1.is_empty())
        {
            areas.entry(page).or_default().extend(more);
        }
        if areas.is_empty() {
            return Err(
                tr("Those words are not in the text of this PDF", "Esas palabras no están en el texto de este PDF").into()
            );
        }
    }
    if areas.is_empty() {
        area("")?;
    }
    let scale = dpi(200);
    let which: Vec<usize> = areas.keys().copied().collect();
    let pictures = render::each(&given.bytes, &which, |paper, page| {
        // Una página enorme, como un plano, se hace con menos detalle.
        let (w, h) = paper.size(page);
        let mut image = paper.draw(page, scale.min(9000.0 / w.max(h)))?;
        let scale = image.width() as f32 / w;
        for [x, y, w, h] in &areas[&page] {
            // Un punto más por cada lado: ni un borde de letra asoma.
            let clamp = |n: f32, most: u32| (n * scale).clamp(0.0, most as f32) as u32;
            let (left, right) = (clamp(x - 1.0, image.width()), clamp(x + w + 1.0, image.width()));
            let (top, bottom) = (clamp(y - 1.0, image.height()), clamp(y + h + 1.0, image.height()));
            for row in top..bottom {
                for column in left..right {
                    image.put_pixel(column, row, Rgba([0, 0, 0, 255]));
                }
            }
        }
        let size = image.dimensions();
        Ok((page, paper.size(page), size, images::write(image.into(), Format::Jpg, 88, None)?.0))
    })?;
    for (page, (w, h), (wide, high), bytes) in pictures {
        let image = dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => i64::from(wide), "Height" => i64::from(high),
            "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode",
        };
        let image = doc.add_object(Stream::new(image, bytes));
        let content = doc.add_object(Stream::new(dictionary! {}, format!("q {w:.3} 0 0 {h:.3} 0 0 cm /Im Do Q").into_bytes()));
        let parent = doc.get_dictionary(ids[page]).and_then(|page| page.get(b"Parent")).map_err(|e| e.to_string())?.clone();
        doc.set_object(
            ids[page],
            dictionary! {
                "Type" => "Page", "Parent" => parent, "MediaBox" => list([0.0, 0.0, w, h]), "CropBox" => list([0.0, 0.0, w, h]),
                "Rotate" => 0, "Contents" => content, "Resources" => dictionary! { "XObject" => dictionary! { "Im" => image } },
            },
        );
    }
    // Lo tapado también puede estar en el texto para lectores de pantalla, los formularios, los marcadores, el título
    // o un archivo adjunto.
    let catalog = doc.catalog_mut().map_err(|e| e.to_string())?;
    for key in ["StructTreeRoot", "MarkInfo", "AcroForm", "Outlines", "Names", "PieceInfo", "AF"] {
        catalog.remove(key.as_bytes());
    }
    about::clean(&mut doc);
    for page in ids {
        // Sin formulario, sus campos se quedarían a medias.
        drop_notes(&mut doc, page, |note| {
            note.get(b"Subtype").and_then(Object::as_name).is_ok_and(|name| name == b"FileAttachment" || name == b"Popup")
        });
    }
    close(doc)
}

/// Un objeto y todo aquello a lo que apunta, en un documento aparte.
fn alone(doc: &Document, object: &Object, out: &mut Document) {
    match object {
        Object::Reference(id) => {
            if !out.objects.contains_key(id)
                && let Ok(found) = doc.get_object(*id)
            {
                out.objects.insert(*id, found.clone());
                alone(doc, found, out);
            }
        }
        Object::Array(items) => items.iter().for_each(|item| alone(doc, item, out)),
        Object::Dictionary(dict) => dict.iter().for_each(|(_, value)| alone(doc, value, out)),
        Object::Stream(stream) => stream.dict.iter().for_each(|(_, value)| alone(doc, value, out)),
        _ => {}
    }
}

/// Una imagen de dentro del PDF, punto por punto: se pone sola en una página de su medida y se dibuja, y así vale
/// cualquier compresión y color que el visor entienda.
pub fn decoded(doc: &Document, image: &Stream) -> Result<RgbaImage, String> {
    let side = |key: &[u8]| image.dict.get(key).ok().and_then(|n| doc.dereference(n).ok()?.1.as_i64().ok()).unwrap_or(0);
    let (w, h) = (side(b"Width"), side(b"Height"));
    if !(1..=20_000).contains(&w) || !(1..=20_000).contains(&h) {
        return Err(tr("An image has an impossible size", "Una imagen tiene una medida imposible").into());
    }
    let mut small = Document::with_version("1.7");
    alone(doc, &Object::Stream(image.clone()), &mut small);
    small.max_id = doc.max_id;
    let id = small.add_object(image.clone());
    let content = small.add_object(Stream::new(dictionary! {}, format!("{w} 0 0 {h} 0 0 cm /Im Do").into_bytes()));
    let tree = small.new_object_id();
    let page = small.add_object(dictionary! {
        "Type" => "Page", "Parent" => tree, "Contents" => content, "MediaBox" => list([0.0, 0.0, w as f32, h as f32]),
        "Resources" => dictionary! { "XObject" => dictionary! { "Im" => id } },
    });
    small.set_object(tree, dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()] });
    let root = small.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
    small.trailer.set("Root", root);
    let mut bytes = Vec::new();
    small.save_to(&mut bytes).map_err(|e| e.to_string())?;
    Paper::open(Arc::new(bytes))?.clear(0, 1.0)
}

pub fn is_image(object: &Object) -> bool {
    object.as_stream().is_ok_and(|s| s.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|name| name == b"Image"))
}

/// La misma imagen en JPG y con menos puntos, si así pesa menos.
fn lighter(doc: &Document, image: &Stream, longest: f32, quality: u8) -> Option<Stream> {
    let has = |key: &[u8]| image.dict.get(key).is_ok();
    let mask = image.dict.get(b"ImageMask").and_then(Object::as_bool).unwrap_or(false);
    let bits = image.dict.get(b"BitsPerComponent").ok().and_then(|n| doc.dereference(n).ok()?.1.as_i64().ok()).unwrap_or(8);
    // Un escaneo en blanco y negro ya va comprimido mejor que en JPG, y estas máscaras no se pueden separar de su imagen.
    if mask || bits == 1 || has(b"Mask") || has(b"SMaskInData") || image.content.len() < 8_000 {
        return None;
    }
    let shade = image.dict.get(b"SMask").ok().cloned();
    if let Some(shade) = &shade
        && doc.dereference(shade).ok()?.1.as_stream().ok()?.dict.has(b"Matte")
    {
        return None;
    }
    let mut plain = image.clone();
    plain.dict.remove(b"SMask");
    let mut picture = decoded(doc, &plain).ok()?;
    let long = picture.width().max(picture.height()) as f32;
    if long > longest * 1.1 {
        let side = |n: u32| ((n as f32 * longest / long).round() as u32).max(1);
        picture = imageops::resize(&picture, side(picture.width()), side(picture.height()), imageops::FilterType::Triangle);
    }
    let gray = picture.pixels().all(|p| p[0].abs_diff(p[1]) < 4 && p[1].abs_diff(p[2]) < 4);
    let (wide, high) = picture.dimensions();
    let picture = image::DynamicImage::from(picture);
    let picture = if gray { image::DynamicImage::from(picture.to_luma8()) } else { picture.to_rgb8().into() };
    let mut bytes = Vec::new();
    picture.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality)).ok()?;
    if bytes.len() * 10 > image.content.len() * 9 {
        return None;
    }
    let mut dict = dictionary! {
        "Type" => "XObject", "Subtype" => "Image", "Width" => i64::from(wide), "Height" => i64::from(high),
        "ColorSpace" => if gray { "DeviceGray" } else { "DeviceRGB" }, "BitsPerComponent" => 8, "Filter" => "DCTDecode",
    };
    if let Some(shade) = shade {
        dict.set("SMask", shade);
    }
    // Ya va comprimida: volver a hacerlo solo tarda.
    Some(Stream::new(dict, bytes).with_compression(false))
}

fn compress(form: &Form, given: &Given) -> Result<Vec<u8>, String> {
    let mut doc = open(&given.bytes)?;
    if let Some((per_inch, quality)) = [None, Some((150.0, 75)), Some((96.0, 55))][form.choice(0).min(2)] {
        // Lo que una imagen usa solo como transparencia no es una foto.
        let shades: HashSet<ObjectId> =
            doc.objects.values().filter_map(|o| o.as_stream().ok()?.dict.get(b"SMask").ok()?.as_reference().ok()).collect();
        let images: Vec<ObjectId> =
            doc.objects.iter().filter(|(id, object)| is_image(object) && !shades.contains(id)).map(|(id, _)| *id).collect();
        // shortcut: se supone que cada imagen llena la página más grande; si alguna ocupa poco se queda con puntos de más.
        // Medir dónde se dibuja cada una, cuando haga falta comprimir más.
        let sides = pages(&doc).into_iter().map(|page| Leaf::of(&doc, page).size()).map(|(w, h)| w.max(h));
        let longest = sides.fold(1.0, f32::max) / 72.0 * per_inch;
        let made = render::spread(
            images.len(),
            || Ok(()),
            |(), i| {
                let image = doc.get_object(images[i]).and_then(Object::as_stream).map_err(|e| e.to_string())?;
                Ok(lighter(&doc, image, longest, quality))
            },
        )?;
        for (id, image) in images.iter().zip(made) {
            if let Some(image) = image {
                doc.set_object(*id, image);
            }
        }
    }
    doc.prune_objects();
    doc.compress();
    let mut bytes = Vec::new();
    doc.save_modern(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() >= given.bytes.len() {
        return Err(tr("It already takes as little as naica can manage", "Ya ocupa lo mínimo que naica consigue").into());
    }
    Ok(bytes)
}

fn locked(doc: &mut Document, open: &str, owner: &str, allowed: Permissions) -> Result<Vec<u8>, String> {
    let mut key = [0; 32];
    getrandom::fill(&mut key).map_err(|e| e.to_string())?;
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: owner,
        user_password: open,
        permissions: allowed,
    });
    let state = state.map_err(|e| e.to_string())?;
    doc.prune_objects();
    doc.compress();
    // Este cifrado, AES de 256 bits, llegó con PDF 2.0.
    doc.version = "2.0".into();
    doc.encrypt(&state).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn passwords(form: &Form, given: &Given) -> Result<Vec<u8>, String> {
    let twice = |i: usize| {
        let [first, again] = [i, i + 1].map(|i| form.values.get(i).map_or("", String::as_str));
        crate::crypt::password(first, Some(again)).map(|_| first)
    };
    let current =
        if matches!(form.op, Op::PdfUnlock | Op::PdfPassword) { form.values.first().map_or("", String::as_str) } else { "" };
    let wrong = |_| tr("Wrong password", "Contraseña incorrecta");
    let had = Document::load_mem(&given.bytes).map_err(|e| e.to_string())?;
    let (closed, limited) = (had.is_encrypted(), had.was_encrypted());
    let mut doc = if closed {
        if current.is_empty() {
            return Err(match form.op {
                Op::PdfUnlock | Op::PdfPassword => tr("Write its password", "Escribe su contraseña").into(),
                _ => tr("It already has a password; use Change password", "Ya tiene contraseña; usa Cambiar contraseña").into(),
            });
        }
        Document::load_mem_with_options(&given.bytes, LoadOptions::with_password(current)).map_err(wrong)?
    } else {
        had
    };
    pdf::check(&doc).map_err(|_| tr("Wrong password", "Contraseña incorrecta"))?;
    match form.op {
        Op::PdfUnlock if !closed && !limited => Err(tr("It has no password", "No tiene contraseña").into()),
        Op::PdfUnlock => close(doc),
        Op::PdfPassword if !closed => {
            Err(tr("It has no password; use Add password", "No tiene contraseña; usa Poner contraseña").into())
        }
        Op::PdfPassword => {
            let new = twice(1)?;
            locked(&mut doc, new, new, Permissions::all())
        }
        Op::PdfProtect => {
            let new = twice(0)?;
            locked(&mut doc, new, new, Permissions::all())
        }
        _ => {
            let owner = twice(0)?;
            // Los lectores de pantalla deben poder leerlo siempre.
            let mut allowed = Permissions::COPYABLE_FOR_ACCESSIBILITY;
            for (field, more) in [
                (2, Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY),
                (3, Permissions::COPYABLE),
                (4, Permissions::MODIFIABLE | Permissions::ASSEMBLABLE),
                (5, Permissions::ANNOTABLE | Permissions::FILLABLE),
            ] {
                if form.check(field) {
                    allowed |= more;
                }
            }
            locked(&mut doc, "", owner, allowed)
        }
    }
}

/// `3, 1, 2+90`: páginas en su orden nuevo, y cuánto se gira cada una. Vacío, como están.
pub fn order(text: &str, total: usize) -> Result<Vec<(usize, i64)>, String> {
    if text.trim().is_empty() {
        return Ok((0..total).map(|page| (page, 0)).collect());
    }
    let mut out = Vec::new();
    for part in text.split(',').map(str::trim).filter(|part| !part.is_empty()) {
        let (page, turn) = part.split_once('+').unwrap_or((part, "0"));
        let turn = turn.trim().parse().ok().filter(|turn| [0, 90, 180, 270].contains(turn));
        let turn = turn.ok_or_else(|| format!("{}: «{part}»", tr("Turn 90, 180 or 270", "Gira 90, 180 o 270")))?;
        out.extend(ranges(page, total)?.concat().into_iter().map(|page| (page, turn)));
    }
    Ok(out)
}

/// Un PDF nuevo en `Answer::Files`; la imagen la pone la mesa de trabajo, que sabe qué página se mira.
fn made(bytes: Vec<u8>) -> Answer {
    Answer::Files(vec![("document.pdf".into(), bytes)], RgbaImage::new(1, 1))
}

/// Con `quick`, solo lo que hace falta para enseñarlo: exportar cien páginas a cada cambio sería eterno.
pub fn run(form: &Form, inputs: &[Given], quick: bool) -> Result<Answer, String> {
    let given = inputs.first().ok_or_else(|| tr("Add a PDF", "Añade un PDF"))?;
    match form.op {
        Op::PdfRedact => return redact(form, given).map(made),
        Op::PdfCompress => return compress(form, given).map(made),
        op if op.panel() == crate::tools::Panel::PdfLock => return passwords(form, given).map(made),
        op if about::shows(op) => return about::run(form, inputs, quick),
        _ => {}
    }
    let mut doc = open(&given.bytes)?;
    match form.op {
        Op::PdfOrganize => {
            let order = order(form.text(0), doc.get_pages().len())?;
            if quick {
                return Ok(Answer::Files(Vec::new(), RgbaImage::new(1, 1)));
            }
            let picks: Vec<_> = order.into_iter().map(|(page, turn)| pdf::Pick { doc: 0, page, turn }).collect();
            let mut out = pdf::assemble(&[doc], &picks)?;
            let mut bytes = Vec::new();
            out.save_to(&mut bytes).map_err(|e| e.to_string())?;
            return Ok(made(bytes));
        }
        Op::PdfUnmark => unmark(form, &mut doc)?,
        Op::PdfNUp => n_up(form, &mut doc)?,
        Op::PdfBooklet => {
            let (w, h) = paper(form.choice(0));
            let groups = booklet(pages(&doc).len());
            sheets(&mut doc, &groups, 2, (h, w), form.number(1)?.clamp(0.0, 100.0) as f32 * MM, false)?;
        }
        Op::PdfCrop => crop(form, &mut doc)?,
        Op::PdfResize => resize(form, &mut doc)?,
        Op::PdfMargins => margins(form, &mut doc)?,
        Op::PdfSign => sign(form, &mut doc)?,
        Op::PdfAnnotate => annotate(form, &mut doc)?,
        Op::PdfFlatten => {
            if flatten(&mut doc)? == 0 {
                return Err(tr("It has no forms or notes to flatten", "No tiene formularios ni notas que aplanar").into());
            }
        }
        Op::PdfClean => about::clean(&mut doc),
        _ => stamped(form, given, &mut doc)?,
    }
    close(doc).map(made)
}

/// Lo que se enseña de una respuesta: una página, cuántas hay y lo que mide en puntos.
pub struct Look {
    pub image: RgbaImage,
    pub page: usize,
    pub total: usize,
    pub size: (f32, f32),
}

pub fn look(form: &Form, inputs: &[Given], answer: &Result<Answer, String>, page: usize, most: f32) -> Option<Look> {
    let first = || Paper::open(inputs.first()?.bytes.clone()).ok();
    let paper = match answer {
        Ok(_) if form.op == Op::PdfCompare => {
            let (a, b) = (first()?, Paper::open(inputs.get(1)?.bytes.clone()).ok()?);
            let total = a.len().max(b.len());
            let page = page.min(total - 1);
            return Some(Look { image: about::difference(&a, &b, page, most).ok()?, page, total, size: (0.0, 0.0) });
        }
        // Se elige sobre la página entera; y un error, como no haber marcado nada, tampoco la esconde.
        _ if matches!(form.op, Op::PdfCrop | Op::PdfShot) => first()?,
        Err(_) if form.op.has_areas() => first()?,
        Ok(Answer::Files(files, _)) if form.op != Op::PdfOrganize => match &files[..] {
            [(_, bytes)] => Paper::open(Arc::new(bytes.clone())).ok()?,
            _ => first()?,
        },
        Ok(Answer::Image(_)) => first()?,
        _ => return None,
    };
    let page = page.min(paper.len() - 1);
    Some(Look { image: paper.fit(page, most).ok()?, page, total: paper.len(), size: paper.size(page) })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::pdf::tests::sample;

    pub fn given(mut doc: Document) -> Given {
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        Given { name: "acta.pdf".into(), bytes: Arc::new(bytes) }
    }

    fn turned(texts: &[&str], turn: i64) -> Given {
        let mut doc = sample(texts);
        for page in pages(&doc) {
            doc.get_dictionary_mut(page).unwrap().set("Rotate", turn);
        }
        given(doc)
    }

    /// Los valores con que empieza, cambiando algunos.
    pub fn go(op: Op, inputs: &[Given], values: &[(usize, &str)]) -> Result<Answer, String> {
        let mut all = crate::forms::defaults(op);
        for (i, value) in values {
            all[*i] = (*value).into();
        }
        run(&Form { op, values: &all }, inputs, false)
    }

    fn pdf(op: Op, input: &Given, values: &[(usize, &str)]) -> Given {
        let Answer::Files(files, _) = go(op, std::slice::from_ref(input), values).unwrap() else { panic!("{op:?}") };
        assert_eq!(files.len(), 1);
        Given { name: "b.pdf".into(), bytes: Arc::new(files.into_iter().next().unwrap().1) }
    }

    fn paper(given: &Given) -> Paper {
        Paper::open(given.bytes.clone()).unwrap()
    }

    fn texts(given: &Given) -> Vec<String> {
        let paper = paper(given);
        (0..paper.len()).map(|page| paper.text(page).replace('\n', " ")).collect()
    }

    /// Dónde se ve un texto: el centro, en puntos desde arriba a la izquierda.
    fn seen(given: &Given, page: usize, text: &str) -> (f64, f64) {
        let found = paper(given).find(page, text);
        assert_eq!(found.len(), 1, "{text}: {:?}", texts(given));
        (found[0].center().x, found[0].center().y)
    }

    #[test]
    fn matrices() {
        let m = [0.0, 2.0, -2.0, 0.0, 7.0, 3.0];
        let (x, y) = at(then(m, inverse(m)), 5.0, 9.0);
        assert!((x - 5.0).abs() < 1e-4 && (y - 9.0).abs() < 1e-4);
        assert_eq!(at(then([1.0, 0.0, 0.0, 1.0, 10.0, 0.0], [2.0, 0.0, 0.0, 2.0, 0.0, 0.0]), 1.0, 1.0), (22.0, 2.0));
    }

    #[test]
    fn stamps_land_where_they_are_seen() {
        for turn in [0, 90, 180, 270] {
            let start = turned(&["hola", "adios"], turn);
            let (w, h) = paper(&start).size(0);
            assert_eq!((w, h), if turn % 180 == 0 { (300.0, 200.0) } else { (200.0, 300.0) });
            let out = pdf(Op::PdfNumbers, &start, &[(0, "pag {n} de {total}"), (2, "4"), (6, "2")]);
            assert_eq!(paper(&out).find(0, "pag").len(), 0);
            let (x, y) = seen(&out, 1, "pag 1 de 1");
            assert!(x > f64::from(w) * 0.6 && y < 50.0, "{turn}: {x} {y}");
            assert_eq!(seen(&out, 1, "adios"), seen(&start, 1, "adios"));
            // La firma va justo en la zona marcada.
            let out = pdf(Op::PdfSign, &start, &[(0, "1: 20, 150, 100, 30"), (3, "Ana")]);
            let (x, y) = seen(&out, 0, "Ana");
            assert!((x - 70.0).abs() < 8.0 && (y - 165.0).abs() < 8.0, "{turn}: {x} {y}");
        }
    }

    #[test]
    fn redacted_text_is_gone() {
        let mut doc = sample(&["publico", "secreto aqui"]);
        doc.trailer.set("Info", dictionary! { "Title" => lopdf::text_string("secreto") });
        for turn in [0, 90, 270] {
            for page in pages(&doc) {
                doc.get_dictionary_mut(page).unwrap().set("Rotate", turn);
            }
            let start = given(doc.clone());
            let place = seen(&start, 1, "secreto");
            let out = pdf(Op::PdfRedact, &start, &[(1, "SECRETO")]);
            assert_eq!(texts(&out), ["publico", ""]);
            let mut inside = Document::load_mem(&out.bytes).unwrap();
            inside.decompress();
            let mut raw = Vec::new();
            inside.save_to(&mut raw).unwrap();
            for word in ["secreto", "aqui"] {
                assert!(!raw.windows(word.len()).any(|part| part == word.as_bytes()), "{word}");
            }
            assert!(raw.windows(7).any(|part| part == b"publico"));
            let drawn = paper(&out).draw(1, 1.0).unwrap();
            assert!(drawn.get_pixel(place.0 as u32, place.1 as u32)[0] < 40, "{turn}");
            assert!(drawn.get_pixel(5, 5)[0] > 240);
        }
        assert!(go(Op::PdfRedact, &[given(doc.clone())], &[(1, "nada")]).is_err());
        assert!(go(Op::PdfRedact, &[given(doc)], &[]).is_err());
    }

    #[test]
    fn passwords_open_and_close() {
        let start = given(sample(&["hola"]));
        assert!(go(Op::PdfProtect, std::slice::from_ref(&start), &[(0, "uno"), (1, "dos")]).is_err());
        assert!(go(Op::PdfProtect, std::slice::from_ref(&start), &[]).is_err());
        let closed = pdf(Op::PdfProtect, &start, &[(0, "ñandú 1"), (1, "ñandú 1")]);
        assert!(!closed.bytes.windows(4).any(|part| part == b"hola"));
        assert!(Paper::open(closed.bytes.clone()).is_err() && open(&closed.bytes).is_err());
        assert!(go(Op::PdfUnlock, std::slice::from_ref(&closed), &[(0, "otra")]).is_err());
        assert!(go(Op::PdfUnlock, std::slice::from_ref(&closed), &[]).is_err());
        assert_eq!(texts(&pdf(Op::PdfUnlock, &closed, &[(0, "ñandú 1")])), ["hola"]);
        let again = pdf(Op::PdfPassword, &closed, &[(0, "ñandú 1"), (1, "b"), (2, "b")]);
        assert!(go(Op::PdfUnlock, std::slice::from_ref(&again), &[(0, "ñandú 1")]).is_err());
        assert_eq!(texts(&pdf(Op::PdfUnlock, &again, &[(0, "b")])), ["hola"]);
        // Se abre sin contraseña, pero dice qué no se debe hacer.
        let limited = pdf(Op::PdfRestrict, &start, &[(0, "c"), (1, "c"), (2, "1")]);
        assert_eq!(texts(&limited), ["hola"]);
        let allowed = Document::load_mem(&limited.bytes).unwrap().encryption_state.unwrap().permissions();
        assert!(allowed.contains(Permissions::PRINTABLE) && !allowed.contains(Permissions::COPYABLE));
        assert!(!Document::load_mem(&pdf(Op::PdfUnlock, &limited, &[]).bytes).unwrap().was_encrypted());
    }

    #[test]
    fn sheets_keep_the_reading_order() {
        assert_eq!(booklet(5).concat().iter().map(|p| p.map_or(0, |p| p + 1)).collect::<Vec<_>>(), [0, 1, 2, 0, 0, 3, 4, 5]);
        for turn in [0, 90] {
            let start = turned(&["uno", "dos", "tres", "cuatro", "cinco"], turn);
            let out = pdf(Op::PdfNUp, &start, &[(0, "1"), (3, "1")]);
            assert_eq!(texts(&out).len(), 2);
            let place = |text| seen(&out, 0, text);
            let (one, two, three, four) = (place("uno"), place("dos"), place("tres"), place("cuatro"));
            assert!(
                one.0 < two.0 && (one.1 - two.1).abs() < 1.0 && one.1 < three.1 && three.0 < four.0,
                "{one:?} {two:?} {three:?}"
            );
            let out = pdf(Op::PdfBooklet, &start, &[]);
            let all = texts(&out);
            assert_eq!(all.len(), 4);
            assert!(all[0] == "uno" && all[1] == "dos" && all[2] == "tres" && all[3].contains("cinco"), "{all:?}");
            assert!(seen(&out, 0, "uno").0 > f64::from(paper(&out).size(0).0) / 2.0);
        }
    }

    #[test]
    fn boxes_and_scale() {
        for turn in [0, 90, 180, 270] {
            let start = turned(&["hola"], turn);
            let (x, y) = seen(&start, 0, "hola");
            let mm = 72.0 / 25.4;
            let out = pdf(Op::PdfMargins, &start, &[(0, "10"), (1, "0"), (2, "0"), (3, "20")]);
            let (a, b) = seen(&out, 0, "hola");
            assert!((a - x - 20.0 * mm).abs() < 0.1 && (b - y - 10.0 * mm).abs() < 0.1, "{turn}: {a} {b}");
            let out = pdf(Op::PdfCrop, &start, &[(0, &format!("1: {}, {}, 80, 90", x.floor() - 40.0, y.floor() - 45.0))]);
            assert_eq!(paper(&out).size(0), (80.0, 90.0));
            let (a, b) = seen(&out, 0, "hola");
            assert!((a - 40.0).abs() < 1.1 && (b - 45.0).abs() < 1.1, "{turn}: {a} {b}");
            let noted = pdf(Op::PdfAnnotate, &start, &[(0, "1: 20, 30, 60, 20 | recuadro | #FF0000 |")]);
            let out = pdf(Op::PdfResize, &noted, &[(0, "5"), (1, "200"), (2, "300")]);
            let (w, h) = paper(&start).size(0);
            let (wide, high) = paper(&out).size(0);
            let scale = (wide / w).min(high / h);
            let (a, b) = seen(&out, 0, "hola");
            assert!((a - f64::from(wide) / 2.0 - (x - f64::from(w) / 2.0) * f64::from(scale)).abs() < 0.1, "{turn}: {a}");
            assert!((b - f64::from(high) / 2.0 - (y - f64::from(h) / 2.0) * f64::from(scale)).abs() < 0.1, "{turn}: {b}");
            // El recuadro se ha movido con lo que marca.
            let drawn = paper(&out).draw(0, 1.0).unwrap();
            let at = |x: f32, y: f32| ((x - w / 2.0) * scale + wide / 2.0, (y - h / 2.0) * scale + high / 2.0);
            let (left, middle) = at(20.75, 40.0);
            let p = drawn.get_pixel(left as u32, middle as u32);
            assert!(p[0] > 180 && p[1] < 120, "{turn}: {p:?}");
        }
    }

    #[test]
    fn watermarks_come_and_go() {
        for turn in [0, 90] {
            let start = turned(&["hola", "adios"], turn);
            let marked = pdf(Op::PdfWatermark, &start, &[(0, "BORRADOR"), (8, "1")]);
            assert_eq!(paper(&marked).find(0, "BORRADOR").len(), 1);
            assert_eq!(paper(&marked).find(1, "BORRADOR").len(), 0);
            assert_eq!(texts(&pdf(Op::PdfUnmark, &marked, &[])), ["hola", "adios"]);
        }
        let start = given(sample(&["COPIA", "adios"]));
        assert!(go(Op::PdfUnmark, std::slice::from_ref(&start), &[]).is_err());
        assert_eq!(texts(&pdf(Op::PdfUnmark, &start, &[(0, "copia")])), ["", "adios"]);
    }

    #[test]
    fn marks_flatten() {
        for turn in [0, 90, 180, 270] {
            let start = turned(&["hola"], turn);
            let lines = "1: 20, 100, 150, 40 | texto | #0000FF | aviso importante\n1: 10, 10, 60, 20 | highlight | #FFD94A |\n1: 90, 10, 5, 5 | nota | #FFD94A | ojo";
            let noted = pdf(Op::PdfAnnotate, &start, &[(0, lines)]);
            let doc = Document::load_mem(&noted.bytes).unwrap();
            assert_eq!(notes(&doc, pages(&doc)[0]).len(), 3);
            let flat = pdf(Op::PdfFlatten, &noted, &[]);
            let doc = Document::load_mem(&flat.bytes).unwrap();
            assert_eq!(notes(&doc, pages(&doc)[0]).len(), 0);
            for file in [&noted, &flat] {
                let (x, y) = seen(file, 0, "aviso importante");
                assert!((20.0..170.0).contains(&x) && (100.0..140.0).contains(&y), "{turn}: {x} {y}");
                let p = *paper(file).draw(0, 1.0).unwrap().get_pixel(40, 20);
                assert!(p[0] > 230 && p[2] < 120, "{turn}: {p:?}");
            }
        }
        assert!(go(Op::PdfFlatten, &[given(sample(&["a"]))], &[]).is_err());
        assert!(go(Op::PdfAnnotate, &[given(sample(&["a"]))], &[(0, "3: 1, 1, 9, 9 | box")]).is_err());
    }

    /// Un PDF con una foto muy grande para lo que ocupa.
    fn with_photo() -> Given {
        let picture = RgbaImage::from_fn(1800, 1200, |x, y| Rgba([(x / 8) as u8, (y / 5) as u8, ((x * y) % 251) as u8 / 4, 255]));
        let mut png = Vec::new();
        picture.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let source = studio::open("a.png".into(), png).unwrap();
        let (uri, ..) = embed(&source).unwrap();
        let page =
            svg((300.0, 200.0), &format!(r#"<image href="{uri}" width="300" height="200"/><text x="9" y="99">foto</text>"#));
        Given { name: "a.pdf".into(), bytes: Arc::new(draw::pdf(&[page]).unwrap()) }
    }

    #[test]
    fn compress_and_take_out_images() {
        let start = with_photo();
        let small = pdf(Op::PdfCompress, &start, &[(0, "2")]);
        assert!(small.bytes.len() * 4 < start.bytes.len(), "{} {}", small.bytes.len(), start.bytes.len());
        assert_eq!(texts(&small), ["foto"]);
        let (a, b) = (paper(&start).draw(0, 1.0).unwrap(), paper(&small).draw(0, 1.0).unwrap());
        let far = a.pixels().zip(b.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > 40)).count();
        assert!(far < 600, "{far}");
        let Answer::Files(files, _) = go(Op::PdfPictures, &[start], &[]).unwrap() else { panic!() };
        let picture = image::load_from_memory(&files[0].1).unwrap().to_rgb8();
        assert_eq!((files.len(), picture.dimensions()), (1, (1800, 1200)));
        assert_eq!(picture.get_pixel(800, 600).0, [100, 120, ((800 * 600) % 251) as u8 / 4]);
    }

    /// Escriban lo que escriban, un error se dice; nunca se cae.
    #[test]
    fn nothing_panics() {
        let inputs = [given(sample(&["a", "b"])), given(sample(&["a", "c", "d"]))];
        let odd = [
            "",
            "0",
            "-1",
            "a",
            "1e300",
            "999999999999",
            "9: 1, 1, 1, 1",
            "1: 0, 0, 1e30, 1e30",
            "2: 299, 199, 1, 1 | nota",
            "3, 1",
            "ñ;,",
        ];
        let ops: HashSet<Op> = crate::tools::TOOLS.iter().map(|tool| tool.op).filter(|op| op.opens_pdf()).collect();
        assert!(ops.len() > 35);
        let work = |op: &Op| {
            // Cifrar ya tiene su prueba, y estas no miran sus campos.
            let start = crate::forms::defaults(*op);
            for (i, text) in (0..start.len()).flat_map(|i| odd.map(|text| (i, text))) {
                for quick in [true, false] {
                    let mut values = start.clone();
                    values[i] = text.into();
                    let form = Form { op: *op, values: &values };
                    let answer = run(&form, &inputs, quick);
                    look(&form, &inputs, &answer, 5, 60.0);
                }
            }
        };
        std::thread::scope(|scope| {
            for op in &ops {
                scope.spawn(move || work(op));
            }
        });
    }
}
