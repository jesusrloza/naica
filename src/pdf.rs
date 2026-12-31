//! Páginas de PDF. Todas las herramientas se reducen a elegir páginas, en orden y con su giro, y montar un PDF nuevo.
use crate::lang::tr;
use crate::tools::{Op, Options};
use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pick {
    pub doc: usize,
    pub page: usize,
    pub turn: i64,
}

pub fn load(path: &Path) -> Result<Document, String> {
    let doc = Document::load(path).map_err(|e| e.to_string())?;
    check(&doc)?;
    Ok(doc)
}

pub fn check(doc: &Document) -> Result<(), String> {
    if doc.is_encrypted() {
        return Err(tr("It has a password; first use Remove password", "Tiene contraseña; usa antes Quitar contraseña").into());
    }
    if doc.get_pages().is_empty() { Err(tr("It has no pages", "No tiene páginas").into()) } else { Ok(()) }
}

/// Grupos de páginas desde cero: `1-3, 5, 8-` son tres. `5-1` va hacia atrás.
pub fn ranges(text: &str, total: usize) -> Result<Vec<Vec<usize>>, String> {
    let bad = |part: &str| format!("{} «{part}» ({total})", tr("Invalid pages:", "Páginas no válidas:"));
    let mut groups = Vec::new();
    for part in text.split(',').map(str::trim).filter(|part| !part.is_empty()) {
        let number = |text: &str, default: usize| match text.trim() {
            "" => Ok(default),
            text => text.parse::<usize>().ok().filter(|n| (1..=total).contains(n)).ok_or_else(|| bad(part)),
        };
        groups.push(match part.split_once('-') {
            Some((from, to)) => match (number(from, 1)? - 1, number(to, total)? - 1) {
                (from, to) if from <= to => (from..=to).collect(),
                (from, to) => (to..=from).rev().collect(),
            },
            None => vec![number(part, 0)? - 1],
        });
    }
    if groups.is_empty() {
        Err(tr("Write which pages, for example 1-3, 5", "Escribe qué páginas, por ejemplo 1-3, 5").into())
    } else {
        Ok(groups)
    }
}

/// Las páginas de cada PDF que hay que crear, según cuántas tiene cada documento de entrada.
pub fn plan(op: Op, totals: &[usize], o: &Options) -> Result<Vec<Vec<Pick>>, String> {
    let pick = |page| Pick { doc: 0, page, turn: 0 };
    let total = totals[0];
    let all = 0..total;
    let chosen = || ranges(&o.pages, total).map(|groups| groups.concat());
    let pages: Vec<usize> = match op {
        Op::Merge => {
            let of = |(doc, &total): (usize, &usize)| (0..total).map(move |page| Pick { doc, page, turn: 0 });
            return Ok(vec![totals.iter().enumerate().flat_map(of).collect()]);
        }
        Op::Interleave => {
            let &[front, back] = totals else {
                return Err(tr("Add exactly two PDFs: fronts and backs", "Añade justo dos PDF: anversos y reversos").into());
            };
            let mut picks = Vec::new();
            for page in 0..front.max(back) {
                if page < front {
                    picks.push(pick(page));
                }
                if page < back {
                    // Al escanear los reversos dando la vuelta al montón, salen del último al primero.
                    picks.push(Pick { doc: 1, page: if o.backwards { back - 1 - page } else { page }, turn: 0 });
                }
            }
            return Ok(vec![picks]);
        }
        Op::Split => {
            let groups = if o.pages.trim().is_empty() {
                all.collect::<Vec<_>>().chunks(o.every.max(1)).map(<[usize]>::to_vec).collect()
            } else {
                ranges(&o.pages, total)?
            };
            return Ok(groups.into_iter().map(|group| group.into_iter().map(pick).collect()).collect());
        }
        Op::Rotate => {
            let chosen: HashSet<usize> =
                if o.pages.trim().is_empty() { all.clone().collect() } else { chosen()?.into_iter().collect() };
            return Ok(vec![
                all.map(|page| Pick { turn: if chosen.contains(&page) { o.angle } else { 0 }, ..pick(page) }).collect(),
            ]);
        }
        Op::Extract => chosen()?,
        Op::Delete => {
            let chosen = chosen()?;
            all.filter(|page| !chosen.contains(page)).collect()
        }
        Op::Reorder => {
            let mut seen = HashSet::new();
            chosen()?.into_iter().chain(all).filter(|page| seen.insert(*page)).collect()
        }
        Op::Duplicate => {
            let chosen = chosen()?;
            all.flat_map(|page| std::iter::repeat_n(page, 1 + usize::from(chosen.contains(&page)))).collect()
        }
        Op::ReversePages => all.rev().collect(),
        Op::OddEven => all.skip(usize::from(o.even)).step_by(2).collect(),
        _ => unreachable!("no es de páginas"),
    };
    if pages.is_empty() {
        return Err(tr("No pages would be left", "No quedaría ninguna página").into());
    }
    Ok(vec![pages.into_iter().map(pick).collect()])
}

/// Mueve todos los números de objeto. `renumber_objects_with` de lopdf no toca las referencias a objetos que no existen, y
/// al unir dos PDF acabarían apuntando a algo del otro.
pub fn shift(object: &mut Object, by: u32) {
    match object {
        Object::Reference(id) => id.0 += by,
        Object::Array(items) => items.iter_mut().for_each(|item| shift(item, by)),
        Object::Dictionary(dict) => dict.iter_mut().for_each(|(_, value)| shift(value, by)),
        Object::Stream(stream) => stream.dict.iter_mut().for_each(|(_, value)| shift(value, by)),
        _ => {}
    }
}

/// Un atributo que la página puede heredar de los nodos que la agrupan.
pub fn inherited(objects: &BTreeMap<ObjectId, Object>, page: &Dictionary, key: &[u8]) -> Option<Object> {
    let mut node = page;
    // Con tope, por si un archivo dañado forma un círculo.
    for _ in 0..64 {
        if let Ok(value) = node.get(key) {
            return Some(value.clone());
        }
        node = objects.get(&node.get(b"Parent").ok()?.as_reference().ok()?)?.as_dict().ok()?;
    }
    None
}

pub fn assemble(docs: &[Document], picks: &[Pick]) -> Result<Document, String> {
    let broken = |e: lopdf::Error| e.to_string();
    let mut out = Document::with_version(docs.iter().map(|doc| doc.version.as_str()).max().unwrap_or("1.7"));
    let mut pages: Vec<Vec<ObjectId>> = Vec::new();
    let mut first_trailer = None;
    for doc in docs {
        let by = out.max_id;
        pages.push(doc.get_pages().into_values().map(|(id, generation)| (id + by, generation)).collect());
        let highest = doc.objects.keys().map(|id| id.0).max().unwrap_or_default().max(doc.max_id);
        for (id, object) in &doc.objects {
            let mut object = object.clone();
            shift(&mut object, by);
            out.objects.insert((id.0 + by, id.1), object);
        }
        out.max_id = by + highest;
        if first_trailer.is_none() {
            let mut trailer = Object::Dictionary(doc.trailer.clone());
            shift(&mut trailer, by);
            first_trailer = trailer.as_dict().cloned().ok();
        }
    }
    let trailer = first_trailer.unwrap_or_default();

    let used: HashSet<ObjectId> = picks.iter().map(|pick| pages[pick.doc][pick.page]).collect();
    let whole = docs.len() == 1 && used.len() == pages[0].len();
    let tree = out.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    let mut placed = HashSet::new();
    let mut ready = Vec::new();
    for pick in picks {
        let source = pages[pick.doc][pick.page];
        let mut page = out.get_dictionary(source).map_err(broken)?.clone();
        for key in [b"Resources".as_slice(), b"MediaBox", b"CropBox", b"Rotate"] {
            if let Some(value) = inherited(&out.objects, &page, key) {
                page.set(key, value);
            }
        }
        if pick.turn != 0 {
            let turned = page.get(b"Rotate").ok().and_then(|r| out.dereference(r).ok()?.1.as_i64().ok()).unwrap_or(0);
            page.set("Rotate", (turned + pick.turn).rem_euclid(360));
        }
        page.set("Parent", tree);
        let again = !placed.insert(source);
        let id = if again { out.new_object_id() } else { source };
        let notes = page.get(b"Annots").ok().and_then(|a| out.dereference(a).ok()?.1.as_array().ok().cloned());
        if let Some(mut notes) = notes.filter(|_| again || !whole) {
            for note in &mut notes {
                let Ok((_, Object::Dictionary(dict))) = out.dereference(note) else { continue };
                let mut dict = dict.clone();
                // El campo de un formulario enlaza con sus copias en otras páginas, que quizá se hayan quitado.
                if dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|name| name == b"Widget") {
                    dict.remove(b"Parent");
                }
                dict.set("P", id);
                *note = out.add_object(dict).into();
            }
            page.set("Annots", notes);
        }
        ready.push((id, page));
        kids.push(id.into());
    }
    for (id, page) in ready {
        out.set_object(id, page);
    }
    // Sin esto, un marcador o un enlace conservaría dentro del archivo el contenido de una página borrada.
    for id in pages.iter().flatten().filter(|id| !used.contains(id)) {
        out.objects.remove(id);
    }
    out.set_object(tree, dictionary! { "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids });

    let mut catalog = dictionary! { "Type" => "Catalog" };
    if whole {
        catalog =
            trailer.get(b"Root").and_then(Object::as_reference).and_then(|id| out.get_dictionary(id)).map_err(broken)?.clone();
        if picks.iter().map(|pick| pick.page).ne(0..pages[0].len()) {
            catalog.remove(b"PageLabels");
        }
    }
    catalog.set("Pages", tree);
    let root = out.add_object(catalog);
    out.trailer.set("Root", root);
    if let (1, Ok(info)) = (docs.len(), trailer.get(b"Info")) {
        out.trailer.set("Info", info.clone());
    }
    out.prune_objects();
    out.compress();
    Ok(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use lopdf::Stream;

    /// Un PDF con una página por texto; el tamaño y las letras se heredan, como en muchos PDF reales.
    pub fn sample(texts: &[&str]) -> Document {
        let mut doc = Document::with_version("1.5");
        let tree = doc.new_object_id();
        let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" });
        let mut kids: Vec<Object> = Vec::new();
        for text in texts {
            let content = format!("BT /F1 24 Tf 50 50 Td ({text}) Tj ET");
            let content = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
            kids.push(doc.add_object(dictionary! { "Type" => "Page", "Parent" => tree, "Contents" => content }).into());
        }
        let last = kids[kids.len() - 1].clone();
        let resources = dictionary! { "Font" => dictionary! { "F1" => font } };
        let size = vec![0.into(), 0.into(), 300.into(), 200.into()];
        doc.set_object(
            tree,
            dictionary! {
                "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids,
                "MediaBox" => size, "Resources" => resources, "Rotate" => 90,
            },
        );
        // Un enlace en el catálogo a la última página, para ver que no la conserva si se quita.
        let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree, "OpenAction" => vec![last, "Fit".into()] });
        doc.trailer.set("Root", root);
        doc
    }

    /// Guarda y vuelve a leer, como hará cualquier lector.
    fn read(mut doc: Document) -> (Vec<String>, Document) {
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        let doc = Document::load_mem(&bytes).unwrap();
        let texts = doc.get_pages().keys().map(|n| doc.extract_text(&[*n]).unwrap().trim().to_owned()).collect();
        (texts, doc)
    }

    fn after(op: Op, o: Options) -> Vec<String> {
        let docs = [sample(&["uno", "dos", "tres"])];
        read(assemble(&docs, &plan(op, &[3], &o).unwrap()[0]).unwrap()).0
    }

    fn pages(text: &str) -> Options {
        Options { pages: text.into(), ..Default::default() }
    }

    #[test]
    fn choose_pages() {
        assert_eq!(after(Op::Extract, pages("3, 1-2")), ["tres", "uno", "dos"]);
        assert_eq!(after(Op::Delete, pages("2")), ["uno", "tres"]);
        assert_eq!(after(Op::Reorder, pages("3")), ["tres", "uno", "dos"]);
        assert_eq!(after(Op::Duplicate, pages("2")), ["uno", "dos", "dos", "tres"]);
        assert_eq!(after(Op::ReversePages, pages("")), ["tres", "dos", "uno"]);
        assert_eq!(after(Op::OddEven, pages("")), ["uno", "tres"]);
        assert_eq!(after(Op::OddEven, Options { even: true, ..Default::default() }), ["dos"]);
    }

    #[test]
    fn merge_and_interleave() {
        let docs = [sample(&["a", "b"]), sample(&["2", "1"])];
        let picks = plan(Op::Merge, &[2, 2], &Options::default()).unwrap();
        assert_eq!(read(assemble(&docs, &picks[0]).unwrap()).0, ["a", "b", "2", "1"]);
        let picks = plan(Op::Interleave, &[2, 2], &Options { backwards: true, ..Default::default() }).unwrap();
        assert_eq!(read(assemble(&docs, &picks[0]).unwrap()).0, ["a", "1", "b", "2"]);
    }

    #[test]
    fn split() {
        let lengths = |o| plan(Op::Split, &[5], &o).unwrap().iter().map(Vec::len).collect::<Vec<_>>();
        assert_eq!(lengths(Options { every: 2, ..Default::default() }), [2, 2, 1]);
        assert_eq!(lengths(pages("1-3, 5")), [3, 1]);
    }

    #[test]
    fn rotation_adds_to_the_inherited_one() {
        let picks = plan(Op::Rotate, &[2], &Options { angle: 270, ..pages("2") }).unwrap();
        let (_, doc) = read(assemble(&[sample(&["a", "b"])], &picks[0]).unwrap());
        let angles: Vec<_> = doc
            .get_pages()
            .values()
            .map(|id| doc.get_dictionary(*id).unwrap().get(b"Rotate").unwrap().as_i64().unwrap())
            .collect();
        assert_eq!(angles, [90, 0]);
    }

    #[test]
    fn deleted_pages_leave_no_trace() {
        let picks = plan(Op::Delete, &[2], &pages("2")).unwrap();
        let (_, mut doc) = read(assemble(&[sample(&["visible", "SECRETO"])], &picks[0]).unwrap());
        doc.decompress();
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        let has = |text: &str| bytes.windows(text.len()).any(|w| w == text.as_bytes());
        assert!(has("visible") && !has("SECRETO"));
    }

    #[test]
    fn bad_ranges() {
        for text in ["", "0", "4", "a", "1-9", "-0", "1--2"] {
            assert!(ranges(text, 3).is_err(), "{text}");
        }
        assert_eq!(ranges("2-, 3-1", 3).unwrap(), [vec![1, 2], vec![2, 1, 0]]);
        assert!(plan(Op::Delete, &[2], &pages("1-2")).is_err());
    }
}
