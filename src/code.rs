//! Formatear y minificar SQL, YAML, XML, HTML y CSS.
use crate::lang::tr;
use crate::text::{json, pretty};
use crate::tools::{Op, Options};
use quick_xml::events::Event;
use serde_json::Value;

pub fn run(op: Op, text: &str, o: &Options) -> Result<String, String> {
    let indent = if o.indent == 0 { "\t".into() } else { " ".repeat(o.indent) };
    Ok(match op {
        Op::SqlFormat => {
            let indent = if o.indent == 0 { sqlformat::Indent::Tabs } else { sqlformat::Indent::Spaces(o.indent as u8) };
            let options = sqlformat::FormatOptions { indent, uppercase: o.uppercase.then_some(true), ..Default::default() };
            sqlformat::format(text, &sqlformat::QueryParams::None, &options)
        }
        Op::SqlMinify => sql_minify(text),
        Op::YamlFormat => yaml(&from_yaml(text)?, o),
        Op::YamlToJson if o.decode => yaml(&json(text)?, o),
        Op::YamlToJson => pretty(&from_yaml(text)?, o),
        Op::XmlFormat => xml(text, if o.minify { None } else { Some(&indent) })?,
        Op::XmlValidate => {
            xml(text, None)?;
            tr("Well-formed XML", "XML bien formado").into()
        }
        Op::HtmlFormat => html_format(text, &indent),
        Op::HtmlMinify => html_minify(text),
        Op::CssFormat => css(text, Some(&indent)),
        Op::CssMinify => css(text, None),
        _ => unreachable!("no es de código"),
    })
}

fn sql_minify(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let end = |close: &str, from: usize| rest[from..].find(close).map_or(rest.len(), |i| from + i + close.len());
        let size = if rest.starts_with("--") {
            let size = rest.find('\n').unwrap_or(rest.len());
            rest = &rest[size..];
            space(&mut out);
            continue;
        } else if rest.starts_with("/*") && !rest.starts_with("/*+") && !rest.starts_with("/*!") {
            rest = &rest[end("*/", 2)..];
            space(&mut out);
            continue;
        } else if rest.starts_with("/*") {
            // Una indicación para la base de datos, no un comentario.
            end("*/", 2)
        } else if matches!(c, '\'' | '"' | '`') {
            // Una comilla doblada cierra y vuelve a abrir, que da lo mismo.
            // shortcut: no entiende `\'` de MySQL; hacerlo cuando se pueda elegir el dialecto aquí.
            end(&c.to_string(), 1)
        } else if let Some(tag) = dollar_tag(rest) {
            end(tag, tag.len())
        } else if c.is_whitespace() {
            rest = rest.trim_start();
            space(&mut out);
            continue;
        } else {
            c.len_utf8()
        };
        if matches!(c, ',' | ')' | ';') && out.ends_with(' ') {
            out.pop();
        }
        out += &rest[..size];
        rest = &rest[size..];
        if matches!(c, ',' | '(') {
            rest = rest.trim_start();
        }
    }
    out.trim().into()
}

fn space(out: &mut String) {
    if !out.is_empty() && !out.ends_with(' ') {
        out.push(' ');
    }
}

/// `$$` o `$nombre$`, con que PostgreSQL rodea el código de una función.
fn dollar_tag(text: &str) -> Option<&str> {
    let end = text.strip_prefix('$')?.find('$')? + 2;
    let name = &text[1..end - 1];
    (name.chars().all(|c| c.is_alphanumeric() || c == '_') && !name.starts_with(|c: char| c.is_numeric())).then(|| &text[..end])
}

fn from_yaml(text: &str) -> Result<Value, String> {
    let mut docs: Vec<Value> = serde_saphyr::from_multiple(text).map_err(|e| e.to_string())?;
    match docs.len() {
        0 => Err(tr("It is empty", "Está vacío").into()),
        1 => Ok(docs.remove(0)),
        _ => Err(tr("It has several documents; use one at a time", "Tiene varios documentos; usa uno a la vez").into()),
    }
}

/// A mano, porque serde_json guarda los números con todas sus cifras y otra biblioteca los escribiría como texto.
fn yaml(value: &Value, o: &Options) -> String {
    fn text(text: &str) -> String {
        let special = text.is_empty()
            || text.trim() != text
            || text.starts_with([
                '-', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`', '=', '.', '+',
                '<', '~',
            ])
            || text.starts_with(|c: char| c.is_ascii_digit())
            || text.contains(": ")
            || text.contains(" #")
            || text.ends_with(':')
            || text.chars().any(char::is_control)
            || matches!(text.to_lowercase().as_str(), "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "y" | "n");
        // Una cadena JSON también es YAML.
        if special { Value::from(text).to_string() } else { text.into() }
    }
    fn simple(value: &Value) -> Option<String> {
        match value {
            Value::String(s) => Some(text(s)),
            Value::Array(list) if !list.is_empty() => None,
            Value::Object(map) if !map.is_empty() => None,
            other => Some(other.to_string()),
        }
    }
    fn write(value: &Value, level: usize, step: usize, out: &mut Vec<String>) {
        let pad = " ".repeat(level * step);
        match value {
            Value::Object(map) => {
                for (key, value) in map {
                    match simple(value) {
                        Some(value) => out.push(format!("{pad}{}: {value}", text(key))),
                        None => {
                            out.push(format!("{pad}{}:", text(key)));
                            write(value, level + 1, step, out);
                        }
                    }
                }
            }
            Value::Array(list) => {
                for value in list {
                    if let Some(value) = simple(value) {
                        out.push(format!("{pad}- {value}"));
                        continue;
                    }
                    // La primera línea del elemento va junto al guion.
                    let first = out.len();
                    write(value, level + 1, step, out);
                    let inner = " ".repeat((level + 1) * step);
                    let line = out[first][inner.len()..].to_owned();
                    out[first] = format!("{pad}-{}{line}", " ".repeat(step - 1));
                }
            }
            other => out.push(simple(other).unwrap_or_default()),
        }
    }
    let mut out = Vec::new();
    // YAML no admite tabuladores, y con uno solo el guion no cabría.
    write(value, 0, o.indent.max(2), &mut out);
    if let Some(value) = simple(value) { value } else { out.join("\n") }
}

struct Node<'a> {
    /// Desde la apertura hasta el cierre, tal como estaba.
    raw: &'a str,
    open: &'a str,
    close: &'a str,
    children: Vec<Node<'a>>,
    /// Tiene texto entre las etiquetas: cambiar sus espacios cambiaría el contenido.
    mixed: bool,
}

fn xml(text: &str, indent: Option<&str>) -> Result<String, String> {
    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().check_comments = true;
    let node = |raw, open| Node { raw, open, close: "", children: Vec::new(), mixed: false };
    let mut stack = vec![(0, node(text, ""))];
    let mut roots = 0;
    loop {
        let from = reader.buffer_position() as usize;
        let event = reader.read_event().map_err(|e| {
            let line = text[..text.floor_char_boundary(reader.error_position() as usize)].matches('\n').count() + 1;
            format!("{} {line}: {e}", tr("line", "línea"))
        })?;
        let raw = &text[from..reader.buffer_position() as usize];
        let top = stack.len() == 1;
        let Some((_, parent)) = stack.last_mut() else { break };
        match event {
            Event::Start(tag) => {
                roots += usize::from(top);
                tag.attributes().try_for_each(|attribute| attribute.map(drop)).map_err(|e| e.to_string())?;
                let keep = raw.contains("xml:space=\"preserve\"");
                let mut node = node(raw, raw);
                node.mixed = keep;
                stack.push((from, node));
            }
            Event::End(_) => {
                let Some((from, mut node)) = stack.pop() else { break };
                node.raw = &text[from..reader.buffer_position() as usize];
                node.close = raw;
                if let Some((_, parent)) = stack.last_mut() {
                    parent.children.push(node);
                }
            }
            Event::Empty(tag) => {
                roots += usize::from(top);
                tag.attributes().try_for_each(|attribute| attribute.map(drop)).map_err(|e| e.to_string())?;
                parent.children.push(node(raw, raw));
            }
            Event::Text(_) if raw.trim().is_empty() || raw == "\u{feff}" => {}
            Event::Text(_) | Event::CData(_) | Event::GeneralRef(_) => {
                if top {
                    return Err(tr("There is text outside the root element", "Hay texto fuera del elemento principal").into());
                }
                parent.mixed = true;
            }
            Event::Eof => break,
            _ => parent.children.push(node(raw.trim(), raw.trim())),
        }
    }
    if stack.len() > 1 {
        return Err(format!("{}: {}", tr("Never closed", "Sin cerrar"), stack[stack.len() - 1].1.open));
    }
    if roots != 1 {
        return Err(tr("It must have exactly one root element", "Debe tener justo un elemento principal").into());
    }
    fn write(node: &Node, level: usize, indent: Option<&str>, out: &mut String) {
        let mut line = |level: usize, text: &str| {
            if let Some(indent) = indent {
                if !out.is_empty() {
                    out.push('\n');
                }
                *out += &indent.repeat(level);
            }
            *out += text;
        };
        if node.mixed || node.children.is_empty() {
            return line(level, if node.mixed { node.raw.into() } else { format!("{}{}", node.open, node.close) }.as_str());
        }
        line(level, node.open);
        node.children.iter().for_each(|child| write(child, level + 1, indent, out));
        if let Some(indent) = indent {
            *out += &format!("\n{}", indent.repeat(level));
        }
        *out += node.close;
    }
    let mut out = String::new();
    stack[0].1.children.iter().for_each(|child| write(child, 0, indent, &mut out));
    Ok(out)
}

enum Html<'a> {
    Open(String, &'a str),
    Close(String, &'a str),
    Text(&'a str),
    Comment(&'a str),
    /// Lo que hay dentro de estas etiquetas no se toca.
    Raw(&'a str),
}

const VOID: [&str; 14] =
    ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr", "!doctype"];
/// Las que van en medio de una frase: un salto de línea junto a ellas se vería como un espacio.
const INLINE: [&str; 33] = [
    "a", "abbr", "b", "bdi", "bdo", "br", "button", "cite", "code", "data", "dfn", "em", "i", "img", "input", "kbd", "label",
    "mark", "q", "s", "samp", "select", "small", "span", "strong", "sub", "sup", "svg", "textarea", "time", "u", "var", "wbr",
];

fn html_tokens(text: &str) -> Vec<Html<'_>> {
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        if rest.starts_with("<!--") {
            let end = rest.find("-->").map_or(rest.len(), |i| i + 3);
            out.push(Html::Comment(&rest[..end]));
            rest = &rest[end..];
            continue;
        }
        let is_tag =
            rest.starts_with('<') && rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'));
        if !is_tag {
            let first = rest.chars().next().map_or(0, char::len_utf8);
            let end = rest[first..].find('<').map_or(rest.len(), |i| i + first);
            out.push(Html::Text(&rest[..end]));
            rest = &rest[end..];
            continue;
        }
        // Un `>` dentro de un atributo entre comillas no cierra la etiqueta.
        let mut quote = None;
        let end = rest.char_indices().find(|(_, c)| {
            match quote {
                Some(q) if q == *c => quote = None,
                None if matches!(c, '"' | '\'') => quote = Some(*c),
                None => return *c == '>',
                _ => {}
            }
            false
        });
        let end = end.map_or(rest.len(), |(i, _)| i + 1);
        let tag = &rest[..end];
        rest = &rest[end..];
        let closing = tag.starts_with("</");
        let name: String =
            tag[1..].trim_start_matches('/').chars().take_while(|c| !c.is_whitespace() && !matches!(c, '>' | '/')).collect();
        let name = name.to_lowercase();
        if closing {
            out.push(Html::Close(name, tag));
            continue;
        }
        let keep = matches!(name.as_str(), "script" | "style" | "pre" | "textarea");
        out.push(Html::Open(name.clone(), tag));
        if keep {
            let close = format!("</{name}");
            let end = rest.to_ascii_lowercase().find(&close).unwrap_or(rest.len());
            out.push(Html::Raw(&rest[..end]));
            rest = &rest[end..];
        }
    }
    out
}

/// Espacios seguidos como uno solo, que es como los muestra el navegador.
fn collapse(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        // El espacio duro no se junta.
        if c.is_ascii_whitespace() {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn html_minify(text: &str) -> String {
    let mut out = String::new();
    // Junto a una etiqueta de bloque el espacio no se ve; en medio de una frase, sí.
    let mut after_block = true;
    for token in html_tokens(text) {
        match token {
            Html::Comment(comment) if comment.starts_with("<!--[if") => out += comment,
            Html::Comment(_) => {}
            Html::Raw(raw) => out += raw,
            Html::Text(text) => {
                let text = collapse(text);
                out += if after_block || out.ends_with(' ') { text.trim_start_matches(' ') } else { &text };
                after_block &= text.trim_matches(' ').is_empty();
            }
            Html::Open(name, tag) | Html::Close(name, tag) => {
                after_block = !INLINE.contains(&name.as_str());
                if after_block && out.ends_with(' ') {
                    out.pop();
                }
                out += tag;
            }
        }
    }
    out.trim().into()
}

fn html_format(text: &str, indent: &str) -> String {
    fn flush(line: &mut String, level: usize, indent: &str, out: &mut Vec<String>) {
        if !line.trim().is_empty() {
            out.push(format!("{}{}", indent.repeat(level), line.trim()));
        }
        line.clear();
    }
    let (mut out, mut line, mut level) = (Vec::new(), String::new(), 0usize);
    for token in html_tokens(text) {
        match token {
            Html::Text(text) => line += &collapse(text),
            Html::Comment(comment) => {
                flush(&mut line, level, indent, &mut out);
                out.push(format!("{}{comment}", indent.repeat(level)));
            }
            Html::Raw(raw) => line += raw,
            Html::Open(name, tag) | Html::Close(name, tag) if INLINE.contains(&name.as_str()) => line += tag,
            Html::Open(name, tag) => {
                flush(&mut line, level, indent, &mut out);
                if matches!(name.as_str(), "script" | "style" | "pre") {
                    line += tag;
                    continue;
                }
                out.push(format!("{}{tag}", indent.repeat(level)));
                level += usize::from(!VOID.contains(&name.as_str()) && !tag.ends_with("/>"));
            }
            Html::Close(name, tag) => {
                if matches!(name.as_str(), "script" | "style" | "pre") {
                    line += tag;
                    flush(&mut line, level, indent, &mut out);
                    continue;
                }
                flush(&mut line, level, indent, &mut out);
                level = level.saturating_sub(1);
                // `<li>corto</li>` queda en una línea.
                let start = format!("{}<{name}", indent.repeat(level));
                let same = |line: &String| line.get(..start.len()).is_some_and(|begin| begin.eq_ignore_ascii_case(&start));
                let count = out.len();
                if count > 0 && same(&out[count - 1]) && !out[count - 1].contains("</") {
                    out[count - 1] += tag;
                } else if count > 1
                    && same(&out[count - 2])
                    && !out[count - 2].contains("</")
                    && !out[count - 1].contains('\n')
                    && out[count - 1].len() < 100
                {
                    let content = out.pop().unwrap_or_default();
                    out[count - 2] += &format!("{}{tag}", content.trim());
                } else {
                    out.push(format!("{}{tag}", indent.repeat(level)));
                }
            }
        }
    }
    flush(&mut line, level, indent, &mut out);
    out.join("\n")
}

pub fn html_to_text(text: &str) -> String {
    let (mut out, mut skip) = (String::new(), false);
    for token in html_tokens(text) {
        match token {
            Html::Text(text) => out += &collapse(text),
            Html::Raw(raw) if !skip => out += raw,
            Html::Open(name, _) | Html::Close(name, _) => {
                skip = matches!(name.as_str(), "script" | "style");
                if name == "br" || !INLINE.contains(&name.as_str()) {
                    out.push('\n');
                }
            }
            _ => {}
        }
    }
    let text = html_escape::decode_html_entities(&out).into_owned();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut kept: Vec<&str> = Vec::new();
    for line in lines {
        if !line.is_empty() || kept.last().is_some_and(|last| !last.is_empty()) {
            kept.push(line);
        }
    }
    kept.join("\n").trim().into()
}

/// Con sangría, bonito; sin ella, lo más corto posible.
fn css(text: &str, indent: Option<&str>) -> String {
    let (mut out, mut part, mut level) = (String::new(), String::new(), 0usize);
    let mut rest = text;
    let line = |out: &mut String, level: usize, text: &str| {
        if let Some(indent) = indent {
            if !out.is_empty() {
                out.push('\n');
            }
            *out += &indent.repeat(level);
        }
        *out += text;
    };
    while let Some(c) = rest.chars().next() {
        let size = if rest.starts_with("/*") {
            let end = rest[2..].find("*/").map_or(rest.len(), |i| i + 4);
            if indent.is_some() && part.trim().is_empty() {
                line(&mut out, level, &rest[..end]);
            } else if indent.is_some() || rest.starts_with("/*!") {
                part += &rest[..end];
            } else {
                part.push(' ');
            }
            rest = &rest[end..];
            continue;
        } else if matches!(c, '"' | '\'') {
            let mut escaped = false;
            let close = rest[1..].char_indices().find(|(_, d)| {
                let end = *d == c && !escaped;
                escaped = *d == '\\' && !escaped;
                end
            });
            close.map_or(rest.len(), |(i, _)| i + 2)
        } else if rest.get(..4).is_some_and(|start| start.eq_ignore_ascii_case("url(")) {
            // Una imagen incrustada lleva `;` y `,` dentro.
            rest.find(')').map_or(rest.len(), |i| i + 1)
        } else if matches!(c, '{' | '}' | ';') {
            let text = tidy(&part, c != '{', indent.is_none());
            part.clear();
            rest = &rest[1..];
            match c {
                '{' => {
                    if indent.is_some() && level == 0 && out.ends_with('}') {
                        out.push('\n');
                    }
                    line(&mut out, level, &if indent.is_some() { format!("{text} {{") } else { format!("{text}{{") });
                    level += 1;
                }
                ';' if !text.is_empty() => line(&mut out, level, &format!("{text};")),
                '}' => {
                    if !text.is_empty() {
                        line(&mut out, level, &if indent.is_some() { format!("{text};") } else { text });
                    } else if indent.is_none() && out.ends_with(';') {
                        out.pop();
                    }
                    level = level.saturating_sub(1);
                    line(&mut out, level, "}");
                }
                _ => {}
            }
            continue;
        } else {
            c.len_utf8()
        };
        part += &rest[..size];
        rest = &rest[size..];
    }
    let text = tidy(&part, true, indent.is_none());
    if !text.is_empty() {
        line(&mut out, level, &text);
    }
    out
}

/// Un selector o una propiedad en una sola línea. Los textos entre comillas se quedan como están.
fn tidy(part: &str, property: bool, short: bool) -> String {
    let mut out = String::new();
    let (mut quote, mut colon, mut inside) = (None, false, 0);
    let part = part.trim();
    let at_rule = part.starts_with('@');
    for c in part.chars() {
        if let Some(q) = quote {
            out.push(c);
            if c == q && !out.ends_with(&format!("\\{q}")) {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' => inside += 1,
            ')' => inside -= 1,
            _ => {}
        }
        if c.is_whitespace() {
            if !out.ends_with(' ') && !(short && out.ends_with(',')) && !out.is_empty() {
                out.push(' ');
            }
        } else if c == ',' {
            out.truncate(out.trim_end().len());
            out += if short { "," } else { ", " };
        } else if c == ':' && property && !at_rule && !colon && inside == 0 {
            // Solo la primera separa el nombre del valor; en un selector `a :hover` y `a:hover` no son lo mismo.
            colon = true;
            out.truncate(out.trim_end().len());
            out += if short { ":" } else { ": " };
        } else {
            if short && colon && out.ends_with(": ") {
                out.pop();
            }
            out.push(c);
        }
    }
    out.trim_end().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(op: Op, text: &str) -> String {
        run(op, text, &Options::default()).unwrap()
    }

    #[test]
    fn sql() {
        let text = "select a, 'x -- y''z' -- fin\nfrom t /* no */ where ( b = $f$ a  b $f$ )";
        assert_eq!(go(Op::SqlMinify, text), "select a,'x -- y''z' from t where (b = $f$ a  b $f$)");
        assert!(go(Op::SqlFormat, "select a from t where b = 1").contains("FROM\n  t"));
    }

    #[test]
    fn yaml_goes_and_returns() {
        let text =
            "a: 1\nb:\n  - x: 'no'\n    y: 1.10\n  - [1, 2]\n  - texto con ñ\nc: {}\nd: \"2026-01-01\"\ne: null\n'f: g': ' h'\n";
        let value = from_yaml(text).unwrap();
        for indent in [2, 4] {
            let out = yaml(&value, &Options { indent, ..Default::default() });
            assert_eq!(from_yaml(&out).unwrap(), value, "{out}");
        }
        let json = r#"{"n":12345678901234567890,"s":"1","l":[[1],[]],"m":"a\nb"}"#;
        let back = run(Op::YamlToJson, json, &Options { decode: true, ..Default::default() }).unwrap();
        let back = go(Op::YamlToJson, &back);
        assert_eq!(crate::text::json(&back).unwrap(), crate::text::json(json).unwrap());
        assert!(run(Op::YamlFormat, "a: [1", &Options::default()).is_err());
    }

    #[test]
    fn xml_documents() {
        let text = "<?xml version=\"1.0\"?><a x='1'><b>uno <i>dos</i> &amp; tres</b> <c/><!-- n --><d></d></a>";
        let out = go(Op::XmlFormat, text);
        assert_eq!(
            out,
            "<?xml version=\"1.0\"?>\n<a x='1'>\n  <b>uno <i>dos</i> &amp; tres</b>\n  <c/>\n  <!-- n -->\n  <d></d>\n</a>"
        );
        assert_eq!(xml(&out, None).unwrap(), text.replace("</b> <c", "</b><c"));
        for bad in ["<a><b></a></b>", "<a>", "<a/><b/>", "x<a/>", "<a x='1' x='2'/>", ""] {
            assert!(xml(bad, None).is_err(), "{bad}");
        }
    }

    #[test]
    fn html() {
        let text = "<!DOCTYPE html>\n<div  class=\"a > b\">\n <p>Hola   <b>tú</b> y\n yo</p>\n<!-- n --><pre> a\n  b</pre><br><script>if (a < b) { x() }</script></div>";
        assert_eq!(
            go(Op::HtmlMinify, text),
            "<!DOCTYPE html><div  class=\"a > b\"><p>Hola <b>tú</b> y yo</p><pre> a\n  b</pre><br><script>if (a < b) { x() }</script></div>"
        );
        let out = go(Op::HtmlFormat, text);
        assert!(out.contains("\n  <p>Hola <b>tú</b> y yo</p>\n") && out.contains("<pre> a\n  b</pre>"), "{out}");
        assert_eq!(html_to_text("<h1>A</h1><p>b&amp;c<br>d <i>e</i></p><style>x{}</style>"), "A\n\nb&c\nd e");
        assert_eq!(html_to_text("a < b"), "a < b");
    }

    #[test]
    fn styles() {
        let text = "/* n */ a :hover , b{ color : red ;background:url(data:image/png;base64,a,b)}\n@media (min-width: 10px){ .x::after{content:\"a ; } b\";margin:calc(1px + 2px)}}";
        assert_eq!(
            go(Op::CssMinify, text),
            "a :hover,b{color:red;background:url(data:image/png;base64,a,b)}@media (min-width: 10px){.x::after{content:\"a ; } b\";margin:calc(1px + 2px)}}"
        );
        let out = go(Op::CssFormat, text);
        assert!(
            out.contains("a :hover, b {\n  color: red;\n") && out.contains("\n  .x::after {\n    content: \"a ; } b\";"),
            "{out}"
        );
        assert_eq!(go(Op::CssMinify, &out), go(Op::CssMinify, text));
    }
}
