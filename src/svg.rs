//! Limpiar, describir y copiar como código un SVG.
use crate::draw;
use crate::lang::tr;
use crate::tools::Op;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use quick_xml::events::attributes::Attribute;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::QName;
use regex::Regex;
use std::collections::BTreeMap;

pub fn run(op: Op, text: &str) -> Result<String, String> {
    match op {
        Op::SvgOptimize => optimize(text),
        Op::SvgInspect => inspect(text),
        _ => {
            draw::check(text)?;
            let small = optimize(text)?;
            let uri = data_uri(&small);
            Ok(format!(
                "CSS\nbackground-image: url(\"{uri}\");\n\nHTML\n<img src=\"{uri}\" alt=\"\">\n\nBase64\ndata:image/svg+xml;base64,{}\n\n{}\n{small}",
                STANDARD.encode(&small),
                tr("Inline", "Dentro de la página")
            ))
        }
    }
}

/// Como dirección, sin pasar por Base64: ocupa menos. Se puede poner entre comillas dobles.
pub fn data_uri(svg: &str) -> String {
    let mut out = String::from("data:image/svg+xml,");
    for c in svg.chars() {
        match c {
            '"' => out.push('\''),
            '%' | '#' | '<' | '>' | '\'' | '{' | '}' | '&' | '\\' | '^' | '`' | '|' => out += &format!("%{:02X}", c as u32),
            '\n' | '\r' | '\t' => out.push(' '),
            c if c.is_ascii() => out.push(c),
            c => c.encode_utf8(&mut [0; 4]).bytes().for_each(|b| out += &format!("%{b:02X}")),
        }
    }
    out
}

/// Lo que dejan Inkscape, Illustrator y otros, y que nadie ve.
fn is_editor(name: &str) -> bool {
    let editors = ["inkscape", "sodipodi", "sketch", "serif", "figma", "rdf", "cc", "dc"];
    name.split_once(':').is_some_and(|(prefix, rest)| editors.contains(&prefix) || prefix == "xmlns" && editors.contains(&rest))
}

/// Solo acorta decimales, sin quitar cifras delante: en un arco compacto, `01.5` son dos marcas y un número.
fn round(text: &str, long: &Regex, places: usize) -> String {
    long.replace_all(text, |found: &regex::Captures| {
        let digits = &found[1];
        let rounded = format!("{:.places$}", format!("0.{digits}").parse::<f64>().unwrap_or(0.0));
        // Redondear hacia arriba cambiaría la parte entera: se queda en lo más cerca sin tocarla.
        let digits = if rounded.starts_with('1') { &"999999"[..places] } else { &rounded[2..] };
        let short = digits.trim_end_matches('0');
        format!(".{}", if short.is_empty() { "0" } else { short })
    })
    .into_owned()
}

fn optimize(text: &str) -> Result<String, String> {
    let before = draw::check(text)?;
    // Con un lienzo diminuto, tres decimales no bastan.
    shorter(text, &before, 3).or_else(|_| shorter(text, &before, 6))
}

fn shorter(text: &str, before: &image::RgbaImage, places: usize) -> Result<String, String> {
    if text.contains("<!ENTITY") {
        return Err(
            tr("It uses its own XML entities: nothing was changed", "Usa entidades XML propias: no se ha cambiado nada").into()
        );
    }
    let long = Regex::new(&format!(r"\.(\d{{{},}})", places + 1)).expect("es fija");
    let numeric = ["d", "points", "x", "y", "x1", "x2", "y1", "y2", "cx", "cy", "r", "rx", "ry", "width", "height", "transform"];
    let mut reader = quick_xml::Reader::from_str(text);
    let mut writer = quick_xml::Writer::new(Vec::new());
    let error = |e: &dyn std::fmt::Display| format!("SVG: {e}");
    // Etiquetas abiertas donde un espacio sí importa.
    let mut keep = 0;
    loop {
        let event = reader.read_event().map_err(|e| error(&e))?;
        let clean = |tag: &BytesStart| -> Result<BytesStart<'static>, String> {
            let mut out = BytesStart::new(tag.name().as_ref().to_owned());
            for attribute in tag.attributes() {
                let attribute = attribute.map_err(|e| error(&e))?;
                let name = attribute.key.as_ref().to_owned();
                let value = attribute.value.clone().into_owned();
                if is_editor(&name) {
                    continue;
                }
                let value =
                    if name == "d" || name == "points" { value.split_whitespace().collect::<Vec<_>>().join(" ") } else { value };
                let value = if numeric.contains(&name.as_str()) { round(&value, &long, places) } else { value };
                // Ya venía escapado, así que va tal cual.
                out.push_attribute(Attribute { key: QName(&name), value: value.into() });
            }
            Ok(out)
        };
        let is_text = |name: &str| matches!(name, "text" | "tspan" | "style" | "script" | "textPath");
        let event = match event {
            Event::Eof => break,
            Event::Comment(_) | Event::Decl(_) | Event::DocType(_) | Event::PI(_) => continue,
            Event::Start(tag) if is_editor(tag.name().as_ref()) || tag.name().as_ref() == "metadata" => {
                reader.read_to_end(tag.name()).map_err(|e| error(&e))?;
                continue;
            }
            Event::Empty(tag) if is_editor(tag.name().as_ref()) || tag.name().as_ref() == "metadata" => continue,
            Event::Start(tag) => {
                keep += i32::from(is_text(tag.name().as_ref()));
                Event::Start(clean(&tag)?)
            }
            Event::Empty(tag) => Event::Empty(clean(&tag)?),
            Event::End(tag) => {
                keep -= i32::from(is_text(tag.name().as_ref()));
                Event::End(tag)
            }
            Event::Text(text) if keep == 0 && text.trim().is_empty() => continue,
            other => other,
        };
        writer.write_event(event).map_err(|e| error(&e))?;
    }
    let out = String::from_utf8(writer.into_inner()).map_err(|e| e.to_string())?;
    // Se dibujan los dos: si no se ven igual, no vale.
    let after = draw::check(&out)?;
    // El color de lo que no se ve no cuenta.
    let seen =
        |p: &image::Rgba<u8>| [0, 1, 2, 3].map(|i| if i == 3 { p[3] } else { (u32::from(p[i]) * u32::from(p[3]) / 255) as u8 });
    let far = |(a, b)| seen(a).into_iter().zip(seen(b)).map(|(a, b)| a.abs_diff(b)).max();
    let far = before.pixels().zip(after.pixels()).filter_map(far).max().unwrap_or(0);
    if before.dimensions() != after.dimensions() || far > 24 {
        return Err(tr(
            "Making it smaller would change how it looks: nothing was changed",
            "Reducirlo cambiaría cómo se ve: no se ha cambiado nada",
        )
        .into());
    }
    Ok(if out.len() < text.len() { out } else { text.into() })
}

fn inspect(text: &str) -> Result<String, String> {
    let (width, height) = draw::size(text)?;
    let mut tags = BTreeMap::new();
    let mut colors = BTreeMap::new();
    let mut root = Vec::new();
    let mut warnings = Vec::new();
    let mut reader = quick_xml::Reader::from_str(text);
    let color = Regex::new(r"#[0-9a-fA-F]{3,8}\b|rgba?\([^)]*\)").expect("es fija");
    loop {
        match reader.read_event().map_err(|e| format!("SVG: {e}"))? {
            Event::Eof => break,
            Event::Start(tag) | Event::Empty(tag) => {
                let name = tag.name().as_ref().to_owned();
                for attribute in tag.attributes().flatten() {
                    let (key, value) = (attribute.key.as_ref().to_owned(), attribute.value.clone());
                    if name == "svg" && matches!(key.as_str(), "width" | "height" | "viewBox") && root.len() < 3 {
                        root.push(format!("{key}: {value}"));
                    }
                    if key.starts_with("on") || value.trim_start().starts_with("javascript:") {
                        warnings.push(format!("{name} {key}"));
                    }
                    if key.ends_with("href") && value.starts_with("http") {
                        warnings.push(value.chars().take(120).collect());
                    }
                    color.find_iter(&value).for_each(|found| *colors.entry(found.as_str().to_lowercase()).or_insert(0) += 1);
                }
                if name == "script" || name == "foreignObject" {
                    warnings.push(name.clone());
                }
                *tags.entry(name).or_insert(0) += 1;
            }
            _ => {}
        }
    }
    let list = |map: &BTreeMap<String, i32>| map.iter().map(|(name, n)| format!("  {name}: {n}")).collect::<Vec<_>>().join("\n");
    let mut out = format!("{} × {} px · {}\n{}", width, height, crate::files::size(text.len() as u64), root.join("\n"));
    out += &format!("\n\n{}\n{}", tr("Elements", "Elementos"), list(&tags));
    if !colors.is_empty() {
        out += &format!("\n\n{}\n{}", tr("Colors", "Colores"), list(&colors));
    }
    if !warnings.is_empty() {
        out += &format!(
            "\n\n{}\n  {}",
            tr("Careful: it runs code or loads things from outside", "Cuidado: ejecuta código o carga cosas de fuera"),
            warnings.join("\n  ")
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INKSCAPE: &str = r##"<?xml version="1.0"?>
<!-- Hecho a mano -->
<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" viewBox="0 0 40 40" width="40" height="40" inkscape:version="1.2">
  <metadata><a>nada</a></metadata>
  <inkscape:grid a="1"/>
  <path inkscape:label="x" d="M 10.123456 10
     a5 5 0 01.50009.5 L 30.99999 30.00001 z" fill="#ff0000" onclick="alert('1')"/>
  <text x="2" y="38" font-size="8">a &amp; <tspan>b</tspan> c</text>
</svg>"##;

    #[test]
    fn smaller_but_the_same() {
        let out = optimize(INKSCAPE).unwrap();
        assert!(
            out.len() < INKSCAPE.len() && !out.contains("inkscape") && !out.contains("nada") && !out.contains("mano"),
            "{out}"
        );
        assert!(
            out.contains(r#"d="M 10.123 10 a5 5 0 01.5.5 L 30.999 30.0 z""#) && out.contains("a &amp; <tspan>b</tspan> c"),
            "{out}"
        );
        assert_eq!(optimize(&out).unwrap(), out);
        assert!(optimize("<svg").is_err() && optimize("hola").is_err() && optimize("<a/>").is_err());
    }

    #[test]
    fn code_can_be_used() {
        let out = run(Op::SvgCode, INKSCAPE).unwrap();
        let uri = out.lines().nth(1).unwrap().split('"').nth(1).unwrap();
        let back = percent_encoding::percent_decode_str(uri.strip_prefix("data:image/svg+xml,").unwrap())
            .decode_utf8()
            .unwrap()
            .replace("alert('1')", "");
        assert!(draw::check(&back).is_ok(), "{back}");
    }

    #[test]
    fn warns_of_code() {
        let out = inspect(INKSCAPE).unwrap();
        assert!(
            out.starts_with("40 × 40 px")
                && out.contains("  path: 1")
                && out.contains("  #ff0000: 1")
                && out.contains("path onclick"),
            "{out}"
        );
    }
}
