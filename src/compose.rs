//! PDF nuevos: de un texto, de Markdown o de imágenes.
use crate::draw::{self, escape, width};
use crate::forms::{Answer, Form};
use crate::lang::tr;
use crate::markdown;
use crate::paper::wrap;
use crate::press::{embed, paper, svg};
use crate::studio::Source;
use crate::tools::Op;
use image::RgbaImage;
use pulldown_cmark::{Event, Parser, Tag, TagEnd};

const INK: &str = "#1b1f1d";
const FAINT: &str = "#5c6660";
const LINK: &str = "#1f5fa8";
const MM: f32 = 72.0 / 25.4;
/// Lo que ocupa cada letra de Hack.
const FIXED: f32 = 0.602;

#[derive(Clone, Copy, Default, PartialEq)]
struct Style {
    bold: bool,
    italic: bool,
    code: bool,
    link: bool,
    gone: bool,
}

type Run = (String, Style);

fn wide(text: &str, style: Style, size: f32) -> f32 {
    if style.code { text.chars().count() as f32 * size * 0.92 * FIXED } else { width(text, size) }
}

struct Sheet {
    pages: Vec<String>,
    now: String,
    y: f32,
    size: (f32, f32),
    margin: f32,
}

impl Sheet {
    fn new(form: &Form) -> Result<Sheet, String> {
        let margin = form.number(3)?.clamp(0.0, 60.0) as f32 * MM;
        Ok(Sheet { pages: Vec::new(), now: String::new(), y: margin, size: paper(form.choice(1)), margin })
    }

    /// Baja, y pasa de página si no cabe.
    fn down(&mut self, height: f32) {
        if self.y + height > self.size.1 - self.margin && self.y > self.margin {
            self.turn();
        }
        self.y += height;
    }

    fn turn(&mut self) {
        let body = std::mem::take(&mut self.now);
        // Con su hoja blanca, para que se vea igual sobre una ventana oscura.
        self.pages.push(svg(self.size, &format!(r##"<rect width="100%" height="100%" fill="#ffffff"/>{body}"##)));
        self.y = self.margin;
    }

    fn done(mut self) -> Answer {
        self.turn();
        Answer::Pages(self.pages)
    }

    fn room(&self) -> f32 {
        self.size.0 - 2.0 * self.margin
    }

    /// Un renglón ya partido, con la línea de base en `y`.
    fn line(&mut self, x: f32, y: f32, size: f32, color: &str, runs: &[Run]) {
        let mut x = x;
        for (text, style) in runs {
            let length = wide(text, *style, size);
            let color = if style.link { LINK } else { color };
            let (font, real) = if style.code { (r#" font-family="Hack""#, size * 0.92) } else { ("", size) };
            // La letra que lleva naica solo tiene un grosor y no tiene cursiva: se engrosa y se inclina.
            let bold = if style.bold { format!(r#" stroke="{color}" stroke-width="{}""#, size * 0.035) } else { String::new() };
            let slant = if style.italic { " skewX(-12)" } else { "" };
            self.now += &format!(
                r#"<text xml:space="preserve" transform="translate({x} {y}){slant}" font-size="{real}" fill="{color}"{font}{bold}>{}</text>"#,
                escape(text)
            );
            for (on, height) in [(style.link, -0.12), (style.gone, 0.28)] {
                if on {
                    self.now += &format!(
                        r#"<path d="M{x} {}h{length}" stroke="{color}" stroke-width="{}"/>"#,
                        y - size * height,
                        size * 0.05
                    );
                }
            }
            x += length;
        }
    }
}

/// Parte en renglones sin perder de qué estilo es cada palabra.
fn broken(runs: &[Run], room: f32, size: f32) -> Vec<Vec<Run>> {
    let mut lines: Vec<Vec<Run>> = vec![Vec::new()];
    let mut used = 0.0;
    let add = |lines: &mut Vec<Vec<Run>>, text: &str, style: Style| {
        let line = lines.last_mut().expect("siempre hay uno");
        match line.last_mut() {
            Some((before, same)) if *same == style => before.push_str(text),
            _ => line.push((text.into(), style)),
        }
    };
    for (text, style) in runs {
        for (i, part) in text.split('\n').enumerate() {
            if i > 0 {
                lines.push(Vec::new());
                used = 0.0;
            }
            for word in part.split_inclusive(' ') {
                let length = wide(word.trim_end(), *style, size);
                if used > 0.0 && used + length > room {
                    lines.push(Vec::new());
                    used = 0.0;
                }
                if length <= room {
                    add(&mut lines, word, *style);
                    used += wide(word, *style, size);
                    continue;
                }
                // Más larga que el renglón entero, como una dirección web.
                for c in word.chars() {
                    let one = wide(c.encode_utf8(&mut [0; 4]), *style, size);
                    if used > 0.0 && used + one > room {
                        lines.push(Vec::new());
                        used = 0.0;
                    }
                    add(&mut lines, c.encode_utf8(&mut [0; 4]), *style);
                    used += one;
                }
            }
        }
    }
    lines
}

pub fn run(form: &Form) -> Result<Answer, String> {
    let text = form.values.first().map_or("", |text| text.trim_end()).replace('\t', "    ");
    if text.trim().is_empty() {
        return Err(tr("Write or paste the text, or drop a file", "Escribe o pega el texto, o suelta un archivo").into());
    }
    let size = form.number(2)?.clamp(4.0, 60.0) as f32;
    let mut sheet = Sheet::new(form)?;
    if form.op == Op::MarkdownToPdf {
        markdown(&mut sheet, &text, size);
        return Ok(sheet.done());
    }
    let (fixed, room) = (form.check(4), sheet.room());
    let style = Style { code: fixed, ..Style::default() };
    for paragraph in text.split('\n') {
        // Con ancho fijo, los espacios del principio y los de en medio cuentan.
        let lines = if fixed {
            let most = ((room / wide("x", style, size)) as usize).max(1);
            let chars: Vec<char> = paragraph.chars().collect();
            chars.chunks(most).map(|part| part.iter().collect()).collect()
        } else {
            wrap(paragraph, size, room)
        };
        for line in if lines.is_empty() { vec![String::new()] } else { lines } {
            sheet.down(size * 1.4);
            let (x, y) = (sheet.margin, sheet.y - size * 0.4);
            if !line.is_empty() {
                sheet.line(x, y, size, INK, &[(line, style)]);
            }
        }
    }
    Ok(sheet.done())
}

fn markdown(sheet: &mut Sheet, text: &str, size: f32) {
    let left = sheet.margin;
    let (mut runs, mut style): (Vec<Run>, Style) = (Vec::new(), Style::default());
    // Por cada lista abierta, el número que sigue, si va numerada.
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut quotes = 0;
    let mut heading = None;
    let mut code = false;
    // La señal del punto de lista, que se pone con su primer renglón.
    let mut bullet: Option<String> = None;
    let mut table: Vec<Vec<Vec<Run>>> = Vec::new();
    let mut in_table = false;
    let place = |lists: usize, quotes: usize| left + (lists as f32 * 1.7 + quotes as f32 * 1.3) * size;
    let flush = |sheet: &mut Sheet, runs: &mut Vec<Run>, bullet: &mut Option<String>, lists: usize, quotes: usize, real: f32| {
        if runs.iter().all(|run| run.0.trim().is_empty()) && bullet.is_none() {
            runs.clear();
            return;
        }
        // Muy anidado no quedaría sitio.
        let x = place(lists, quotes).min(sheet.size.0 * 0.6);
        let color = if quotes > 0 { FAINT } else { INK };
        for (i, line) in broken(runs, sheet.size.0 - left - x, real).iter().enumerate() {
            sheet.down(real * 1.4);
            let y = sheet.y - real * 0.4;
            if i == 0
                && let Some(sign) = bullet.take()
            {
                let back = width(&sign, real) + real * 0.45;
                sheet.line(x - back, y, real, color, &[(sign, Style::default())]);
            }
            if quotes > 0 {
                let bar = left + size * 0.4;
                sheet.now +=
                    &format!(r##"<path d="M{bar} {}V{}" stroke="#c4cec8" stroke-width="2"/>"##, sheet.y - real * 1.4, sheet.y);
            }
            sheet.line(x, y, real, color, line);
        }
        runs.clear();
    };
    for event in Parser::new_ext(text, markdown::extensions()) {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                let real = size * [2.0, 1.6, 1.3, 1.15, 1.0, 1.0][level as usize - 1];
                heading = Some(real);
                style.bold = true;
                if sheet.y > sheet.margin {
                    sheet.y += real * 0.6;
                }
                // Un título no se queda solo al final de la página.
                if sheet.y + real * 1.4 + size * 3.5 > sheet.size.1 - sheet.margin {
                    sheet.turn();
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                flush(sheet, &mut runs, &mut bullet, 0, quotes, heading.take().unwrap_or(size));
                style.bold = false;
                sheet.y += size * 0.35;
            }
            Event::End(TagEnd::Paragraph) => {
                flush(sheet, &mut runs, &mut bullet, lists.len(), quotes, size);
                sheet.y += size * if lists.is_empty() { 0.7 } else { 0.25 };
            }
            Event::Start(Tag::List(first)) => {
                flush(sheet, &mut runs, &mut bullet, lists.len(), quotes, size);
                lists.push(first);
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
                if lists.is_empty() {
                    sheet.y += size * 0.5;
                }
            }
            Event::Start(Tag::Item) => {
                bullet = Some(match lists.last_mut() {
                    Some(Some(n)) => {
                        *n += 1;
                        format!("{}.", *n - 1)
                    }
                    _ => "•".into(),
                });
            }
            Event::End(TagEnd::Item) => flush(sheet, &mut runs, &mut bullet, lists.len(), quotes, size),
            Event::TaskListMarker(done) => bullet = Some(if done { "[x]" } else { "[ ]" }.into()),
            Event::Start(Tag::BlockQuote(_)) => quotes += 1,
            Event::End(TagEnd::BlockQuote(_)) => quotes -= 1,
            Event::Start(Tag::CodeBlock(_)) => {
                flush(sheet, &mut runs, &mut bullet, lists.len(), quotes, size);
                code = true;
            }
            Event::End(TagEnd::CodeBlock) => {
                code = false;
                let (small, style) = (size * 0.92, Style { code: true, ..Style::default() });
                let x = place(lists.len(), quotes).min(sheet.size.0 * 0.6);
                let most = (((sheet.size.0 - left - x - size) / wide("x", style, small)) as usize).max(1);
                let all: String = std::mem::take(&mut runs).into_iter().map(|run| run.0).collect();
                for line in all.trim_end_matches('\n').split('\n') {
                    let chars: Vec<char> = line.chars().collect();
                    let parts: Vec<String> = chars.chunks(most).map(|part| part.iter().collect()).collect();
                    for part in if parts.is_empty() { vec![String::new()] } else { parts } {
                        sheet.down(small * 1.4);
                        let (y, high) = (sheet.y - small * 1.4, small * 1.4 + 0.3);
                        sheet.now += &format!(
                            r##"<rect x="{x}" y="{y}" width="{}" height="{high}" fill="#eef2ef"/>"##,
                            sheet.size.0 - left - x
                        );
                        if !part.is_empty() {
                            sheet.line(x + size * 0.5, sheet.y - small * 0.42, small, INK, &[(part, style)]);
                        }
                    }
                }
                sheet.y += size * 0.8;
            }
            Event::Start(Tag::Table(_)) => {
                table.clear();
                in_table = true;
            }
            Event::Start(Tag::TableHead) => {
                style.bold = true;
                table.push(Vec::new());
            }
            Event::End(TagEnd::TableHead) => style.bold = false,
            Event::Start(Tag::TableRow) => table.push(Vec::new()),
            Event::End(TagEnd::TableCell) => table.last_mut().expect("hay fila").push(std::mem::take(&mut runs)),
            Event::End(TagEnd::Table) => {
                in_table = false;
                draw_table(sheet, &table, size);
                sheet.y += size * 0.9;
            }
            Event::Start(Tag::Strong) => style.bold = true,
            Event::End(TagEnd::Strong) => style.bold = heading.is_some() || in_table && table.len() == 1,
            Event::Start(Tag::Emphasis) => style.italic = true,
            Event::End(TagEnd::Emphasis) => style.italic = false,
            Event::Start(Tag::Strikethrough) => style.gone = true,
            Event::End(TagEnd::Strikethrough) => style.gone = false,
            Event::Start(Tag::Link { .. }) => style.link = true,
            Event::End(TagEnd::Link) => style.link = false,
            // Una imagen está en otro archivo, o en internet: queda su descripción.
            Event::Start(Tag::Image { .. }) => runs.push((format!("[{}: ", tr("image", "imagen")), style)),
            Event::End(TagEnd::Image) => runs.push(("]".into(), style)),
            Event::Code(text) => runs.push((text.into_string(), Style { code: true, ..style })),
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                runs.push((text.into_string(), Style { code: code || style.code, ..style }));
            }
            Event::FootnoteReference(name) => runs.push((format!("[{name}]"), style)),
            Event::Start(Tag::FootnoteDefinition(name)) => runs.push((format!("[{name}] "), style)),
            Event::SoftBreak => runs.push((" ".into(), style)),
            Event::HardBreak => runs.push(("\n".into(), style)),
            Event::Rule => {
                sheet.down(size * 1.2);
                let (x, y) = (sheet.margin, sheet.y - size * 0.6);
                sheet.now += &format!(r##"<path d="M{x} {y}h{}" stroke="#c4cec8" stroke-width="1"/>"##, sheet.room());
            }
            _ => {}
        }
    }
    flush(sheet, &mut runs, &mut bullet, lists.len(), quotes, size);
}

fn draw_table(sheet: &mut Sheet, table: &[Vec<Vec<Run>>], size: f32) {
    let columns = table.iter().map(Vec::len).max().unwrap_or(0);
    if columns == 0 {
        return;
    }
    let pad = size * 0.45;
    let length = |cell: &Vec<Run>| cell.iter().map(|(text, style)| wide(text, *style, size)).sum::<f32>();
    let natural =
        |column: usize| table.iter().filter_map(|row| row.get(column)).map(length).fold(size * 2.0, f32::max) + 2.0 * pad + 1.0;
    let mut widths: Vec<f32> = (0..columns).map(natural).collect();
    let room = sheet.room();
    if widths.iter().sum::<f32>() > room {
        // Las estrechas se quedan como están; las anchas se reparten lo que sobra.
        let fair = room / columns as f32;
        let small: f32 = widths.iter().filter(|w| **w <= fair).sum();
        let large: f32 = widths.iter().filter(|w| **w > fair).sum();
        widths.iter_mut().filter(|w| **w > fair).for_each(|w| *w *= (room - small) / large);
    }
    for (i, row) in table.iter().enumerate() {
        let cells: Vec<Vec<Vec<Run>>> =
            row.iter().zip(&widths).map(|(cell, w)| broken(cell, (w - 2.0 * pad).max(size), size)).collect();
        let high = cells.iter().map(Vec::len).max().unwrap_or(1) as f32 * size * 1.35 + pad;
        sheet.down(high);
        let (top, mut x) = (sheet.y - high, sheet.margin);
        for (cell, w) in cells.iter().zip(&widths) {
            for (n, line) in cell.iter().enumerate() {
                sheet.line(x + pad, top + pad * 0.5 + size * (1.0 + 1.35 * n as f32), size, INK, line);
            }
            x += w;
        }
        let color = if i == 0 { INK } else { "#c4cec8" };
        sheet.now += &format!(
            r#"<path d="M{} {}h{}" stroke="{color}" stroke-width="0.8"/>"#,
            sheet.margin,
            sheet.y,
            widths.iter().sum::<f32>()
        );
    }
}

/// Cada imagen en su página.
pub fn images(form: &Form, sources: &[Source]) -> Result<Answer, String> {
    let margin = form.number(1)?.clamp(0.0, 200.0) as f32 * MM;
    let page = |source: &Source| {
        let (uri, w, h) = embed(source)?;
        let (wide, high) = match form.choice(0) {
            // A 96 por pulgada, sin pasar de lo que mide un A3: una foto del teléfono no hace una página de un metro.
            0 => {
                let scale = 0.75_f32.min(1190.0 / w.max(h));
                (w * scale + 2.0 * margin, h * scale + 2.0 * margin)
            }
            n => {
                let (short, long) = paper(n - 1);
                if w > h { (long, short) } else { (short, long) }
            }
        };
        let (x, y) = (wide - 2.0 * margin, high - 2.0 * margin);
        if x < 10.0 || y < 10.0 {
            return Err(form.bad(1));
        }
        Ok(svg((wide, high), &format!(r#"<image href="{uri}" x="{margin}" y="{margin}" width="{x}" height="{y}"/>"#)))
    };
    let pages = sources.iter().map(page).collect::<Result<Vec<_>, String>>()?;
    Ok(Answer::Files(vec![("images.pdf".into(), draw::pdf(&pages)?)], RgbaImage::new(1, 1)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Paper;
    use std::sync::Arc;

    fn made(op: Op, text: &str) -> Vec<String> {
        let mut values = crate::forms::defaults(op);
        values[0] = text.into();
        let Answer::Pages(pages) = run(&Form { op, values: &values }).unwrap() else { panic!() };
        let paper = Paper::open(Arc::new(draw::pdf(&pages).unwrap())).unwrap();
        (0..paper.len()).map(|page| paper.text(page)).collect()
    }

    #[test]
    fn text_reaches_the_paper() {
        let pages = made(Op::TextToPdf, &(1..=100).map(|n| format!("línea {n}")).collect::<Vec<_>>().join("\n"));
        assert_eq!(pages.len(), 3);
        assert_eq!(pages.join("\n").lines().filter(|line| line.starts_with("línea ")).count(), 100);
        let text = "# Título\n\nUn **texto** con *énfasis*, `código` y [enlace](https://a.b).\n\n1. uno\n2. dos\n   - tres\n\n> cita\n\n```\nfn x() {\n    y\n}\n```\n\n| a | Total |\n|-|-|\n| 1 | 2 |\n";
        let all = made(Op::MarkdownToPdf, text).join("\n");
        for part in ["Título", "Un texto con énfasis, código y enlace.", "1.", "uno", "tres", "cita", "fn x() {", "Total", "2"]
        {
            assert!(all.contains(part), "{part}: {all}");
        }
    }

    #[test]
    fn long_words_break() {
        let run = |text: &str| (text.to_owned(), Style::default());
        let lines = broken(&[run(&"x".repeat(300)), run(" y")], 200.0, 12.0);
        assert!(lines.len() > 5);
        assert!(
            lines.iter().all(|line| line.iter().map(|(text, style)| wide(text.trim_end(), *style, 12.0)).sum::<f32>() <= 200.0)
        );
    }
}
