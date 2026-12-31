//! Texto para personas: extraer, revisar, tachar datos, comparar y preparar publicaciones.
use crate::code;
use crate::lang::tr;
use crate::text::{below, json};
use crate::tools::{Op, Options, Unit};
use regex::Regex;
use serde_json::Value;
use similar::{Algorithm, DiffOp, capture_diff_slices, group_diff_ops};
use std::collections::{HashMap, HashSet};

const EMAIL: &str = r"[\p{L}\d._%+-]+@[\p{L}\d-]+(?:\.[\p{L}\d-]+)*\.\p{L}{2,}";
const URL: &str = r#"(?i)\b(?:https?://|ftp://|www\.)[^\s<>"'`]+"#;
const PHONE: &str = r"(?:\+|\b00|\(|\b)\d(?:[ .()/-]{0,2}\d){6,14}\b";

pub fn run(op: Op, text: &str, o: &Options) -> Result<String, String> {
    Ok(match op {
        Op::ExtractUrls => list(o, find(URL, text).into_iter().map(|url| trim_url(url).into())),
        Op::ExtractEmails => list(o, find(EMAIL, text).into_iter().map(String::from)),
        Op::ExtractHashtags => list(o, tags(text, '#')),
        Op::ExtractMentions => list(o, tags(text, '@')),
        Op::ExtractNumbers => list(o, find(r"[-+]?\d+(?:[.,]\d+)*(?:[eE][-+]?\d+)?", text).into_iter().map(String::from)),
        Op::ExtractPhones => list(o, find(PHONE, text).into_iter().filter(|p| is_phone(p)).map(String::from)),
        Op::RepeatedWords => repeated_words(text),
        Op::RepeatedPhrases => repeated_phrases(text, o.phrase),
        Op::ShowSpaces => show_spaces(text),
        Op::StripHtml => code::html_to_text(text),
        Op::StraightQuotes => text
            .replace(['\u{201c}', '\u{201d}', '\u{201e}', '\u{201f}', '«', '»', '\u{2033}'], "\"")
            .replace(['\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}', '\u{2032}'], "'"),
        Op::Redact => redact(text, &o.find),
        Op::Diff => diff(text, o),
        Op::JsonDiff => json_diff(text, &o.second)?,
        Op::SocialCount => social(text),
        Op::Caption => caption(text),
        Op::LineBreaks => line_breaks(text),
        Op::Hashtags => hashtags(text),
        Op::Thread => thread(text, o.limit)?,
        _ => unreachable!("no es de prosa"),
    })
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("es fija")
}

fn find<'a>(pattern: &str, text: &'a str) -> Vec<&'a str> {
    regex(pattern).find_iter(text).map(|found| found.as_str()).collect()
}

fn list(o: &Options, items: impl IntoIterator<Item = String>) -> String {
    let mut seen = HashSet::new();
    let items: Vec<String> = items.into_iter().filter(|item| !o.unique || seen.insert(item.clone())).collect();
    if items.is_empty() { tr("Nothing found", "No hay ninguno").into() } else { items.join("\n") }
}

/// El punto o el paréntesis que cierra la frase no es del enlace, salvo que el enlace lo abra.
fn trim_url(mut url: &str) -> &str {
    loop {
        let cut = url.trim_end_matches(['.', ',', ';', ':', '!', '?', '»', '”', '*']);
        let cut =
            if cut.ends_with(')') && cut.matches(')').count() > cut.matches('(').count() { &cut[..cut.len() - 1] } else { cut };
        if cut == url {
            return url;
        }
        url = cut;
    }
}

/// `#esto` o `@esto`, pero no la parte de un correo ni de una dirección.
fn tags(text: &str, mark: char) -> Vec<String> {
    let pattern = if mark == '@' { r"(?:^|[^\w@/.])(@\w[\w.]*)" } else { r"(?:^|[^\w#/&])(#\w*\p{L}\w*)" };
    regex(pattern).captures_iter(text).map(|found| found[1].trim_end_matches('.').into()).collect()
}

fn is_phone(text: &str) -> bool {
    let digits = text.chars().filter(char::is_ascii_digit).count();
    // Una fecha como 2026-12-27 tiene ocho cifras.
    (7..=15).contains(&digits) && !regex(r"^\d{4}-\d{2}-\d{2}|^\d{1,2}[/.-]\d{1,2}[/.-]\d{4}$").is_match(text)
}

fn words(text: &str) -> Vec<String> {
    find(r"[\p{L}\p{M}\d]+(?:['’-][\p{L}\p{M}\d]+)*", text).into_iter().map(str::to_lowercase).collect()
}

fn ranking(counts: HashMap<String, usize>) -> Vec<(String, usize)> {
    let mut counts: Vec<_> = counts.into_iter().filter(|(_, n)| *n > 1).collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    counts
}

fn repeated_words(text: &str) -> String {
    let mut out = vec![tr("In a row:", "Seguidas:").to_owned()];
    for (i, line) in text.lines().enumerate() {
        let words = words(line);
        for pair in words.windows(2).filter(|pair| pair[0] == pair[1]) {
            out.push(format!("  {} {}: {} {}", tr("line", "línea"), i + 1, pair[0], pair[1]));
        }
    }
    if out.len() == 1 {
        out.push(format!("  {}", tr("none", "ninguna")));
    }
    let mut counts = HashMap::new();
    for word in words(text).into_iter().filter(|word| word.chars().count() > 3) {
        *counts.entry(word).or_insert(0) += 1;
    }
    out.push(tr("\nMost used, with more than 3 letters:", "\nMás usadas, de más de 3 letras:").into());
    out.extend(ranking(counts).into_iter().take(50).map(|(word, n)| format!("  {n} × {word}")));
    out.join("\n")
}

fn repeated_phrases(text: &str, length: usize) -> String {
    let mut counts = HashMap::new();
    // Una frase no pasa de una oración a la siguiente.
    for sentence in text.split(['.', '!', '?', ';', ':', '\n']) {
        for phrase in words(sentence).windows(length.max(2)) {
            *counts.entry(phrase.join(" ")).or_insert(0) += 1;
        }
    }
    let found = ranking(counts);
    if found.is_empty() {
        return tr("No phrase is repeated", "No se repite ninguna frase").into();
    }
    found.into_iter().take(100).map(|(phrase, n)| format!("{n} × {phrase}")).collect::<Vec<_>>().join("\n")
}

fn show_spaces(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            ' ' => out.push('·'),
            '\t' => out.push_str("[TAB]"),
            '\n' => out.push_str("¶\n"),
            '\r' => out.push_str("[CR]"),
            '\u{a0}' => out.push_str("[NBSP]"),
            c if is_invisible(c) => out.push_str(&format!("[U+{:04X}]", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn is_invisible(c: char) -> bool {
    c.is_control()
        || c.is_whitespace() && c != ' '
        || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

fn redact(text: &str, names: &str) -> String {
    let hide = |found: &str| "█".repeat(found.chars().count());
    let mut out = regex(EMAIL).replace_all(text, |found: &regex::Captures| hide(&found[0])).into_owned();
    let card = regex(r"\b\d(?:[ -]?\d){12,18}\b");
    out = card
        .replace_all(&out, |found: &regex::Captures| if luhn(&found[0]) { hide(&found[0]) } else { found[0].into() })
        .into_owned();
    let phone = regex(PHONE);
    out = phone
        .replace_all(&out, |found: &regex::Captures| if is_phone(&found[0]) { hide(&found[0]) } else { found[0].into() })
        .into_owned();
    for name in names.split(',').map(str::trim).filter(|name| !name.is_empty()) {
        let name = Regex::new(&format!("(?i){}", regex::escape(name))).expect("está escapada");
        out = name.replace_all(&out, |found: &regex::Captures| hide(&found[0])).into_owned();
    }
    out
}

/// Cifra de control de las tarjetas: distingue una de cualquier otro número largo.
fn luhn(text: &str) -> bool {
    let digits = text.chars().rev().filter_map(|c| c.to_digit(10));
    let sum: u32 = digits.enumerate().map(|(i, d)| if i % 2 == 0 { d } else { d * 2 / 10 + d * 2 % 10 }).sum();
    sum.is_multiple_of(10)
}

fn diff(text: &str, o: &Options) -> String {
    let (old, new): (Vec<_>, Vec<_>) = (text.lines().collect(), o.second.lines().collect());
    let key = |line: &&str| {
        let line = if o.ignore_spaces { line.split_whitespace().collect::<Vec<_>>().join(" ") } else { (*line).to_owned() };
        if o.ignore_case { line.to_lowercase() } else { line }
    };
    let keys = |lines: &[&str]| lines.iter().map(key).collect::<Vec<_>>();
    let ops = capture_diff_slices(Algorithm::Myers, &keys(&old), &keys(&new));
    let (mut added, mut removed, mut out) = (0, 0, Vec::new());
    for group in group_diff_ops(ops, 3) {
        let (Some(first), Some(last)) = (group.first(), group.last()) else { continue };
        if group.iter().all(|op| matches!(op, DiffOp::Equal { .. })) {
            continue;
        }
        let (a, b) = (first.old_range().start..last.old_range().end, first.new_range().start..last.new_range().end);
        out.push(format!("@@ -{},{} +{},{} @@", a.start + 1, a.len(), b.start + 1, b.len()));
        for op in group {
            if let DiffOp::Equal { .. } = op {
                out.extend(new[op.new_range()].iter().map(|line| format!("  {line}")));
                continue;
            }
            removed += op.old_range().len();
            added += op.new_range().len();
            out.extend(old[op.old_range()].iter().map(|line| format!("- {line}")));
            out.extend(new[op.new_range()].iter().map(|line| format!("+ {line}")));
        }
    }
    if out.is_empty() {
        return tr("They are the same", "Son iguales").into();
    }
    out.insert(0, format!("{added} {} · {removed} {}\n", tr("added", "añadidas"), tr("removed", "quitadas")));
    out.join("\n")
}

fn json_diff(old: &str, new: &str) -> Result<String, String> {
    fn walk(path: String, old: &Value, new: &Value, out: &mut Vec<String>) {
        match (old, new) {
            (Value::Object(a), Value::Object(b)) => {
                for (key, value) in a {
                    let path = format!("{path}.{key}");
                    match b.get(key) {
                        Some(other) => walk(path, value, other, out),
                        None => out.push(format!("- {path}: {value}")),
                    }
                }
                out.extend(
                    b.iter().filter(|(key, _)| !a.contains_key(*key)).map(|(key, value)| format!("+ {path}.{key}: {value}")),
                );
            }
            (Value::Array(a), Value::Array(b)) => {
                for (i, (x, y)) in a.iter().zip(b).enumerate() {
                    walk(format!("{path}[{i}]"), x, y, out);
                }
                let common = a.len().min(b.len());
                out.extend(a.iter().enumerate().skip(common).map(|(i, value)| format!("- {path}[{i}]: {value}")));
                out.extend(b.iter().enumerate().skip(common).map(|(i, value)| format!("+ {path}[{i}]: {value}")));
            }
            _ if old == new => {}
            _ => out.extend([format!("- {path}: {old}"), format!("+ {path}: {new}")]),
        }
    }
    let side = |text, name| json(text).map_err(|e| format!("{name}: {e}"));
    let old = side(old, tr("First", "Primero"))?;
    let new = side(new, tr("Second", "Segundo"))?;
    let mut out = Vec::new();
    walk("$".into(), &old, &new, &mut out);
    Ok(if out.is_empty() { tr("They are the same", "Son iguales").into() } else { out.join("\n") })
}

pub fn lorem(o: &Options) -> Result<String, String> {
    const WORDS: &str = "lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore et dolore \
        magna aliqua enim ad minim veniam quis nostrud exercitation ullamco laboris nisi aliquip ex ea commodo consequat duis aute \
        irure in reprehenderit voluptate velit esse cillum eu fugiat nulla pariatur excepteur sint occaecat cupidatat non proident \
        sunt culpa qui officia deserunt mollit anim id est laborum";
    let source: Vec<&str> = WORDS.split_whitespace().collect();
    let words = |n: usize| (0..n).map(|_| below(source.len()).map(|i| source[i])).collect::<Result<Vec<_>, _>>();
    let sentence = || -> Result<String, String> {
        let text = words(6 + below(9)?)?.join(" ");
        Ok(format!("{}{}.", text[..1].to_uppercase(), &text[1..]))
    };
    let several = |n: usize| (0..n).map(|_| sentence()).collect::<Result<Vec<_>, _>>();
    match o.unit {
        Unit::Words => words(o.count).map(|words| words.join(" ")),
        Unit::Sentences => several(o.count).map(|sentences| sentences.join(" ")),
        Unit::Paragraphs => {
            let all = (0..o.count).map(|_| several(3 + below(4)?).map(|s| s.join(" "))).collect::<Result<Vec<_>, _>>()?;
            Ok(all.join("\n\n"))
        }
    }
}

/// Como cuenta X: un enlace son 23 y los emojis y las letras chinas, japonesas o coreanas, 2.
fn weight(text: &str) -> usize {
    let mut rest = text.to_owned();
    let urls = find(URL, text);
    for url in &urls {
        rest = rest.replacen(trim_url(url), "", 1);
    }
    let light = |c: char| matches!(c as u32, 0..=4351 | 8192..=8205 | 8208..=8223 | 8242..=8247);
    // Las variantes y uniones de un emoji no cuentan aparte.
    let joined = |c: char| matches!(c, '\u{200d}' | '\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}');
    urls.len() * 23 + rest.chars().filter(|c| !joined(*c)).map(|c| if light(c) { 1 } else { 2 }).sum::<usize>()
}

fn social(text: &str) -> String {
    let count = text.chars().count();
    let mut out = vec![format!("{}: {count}\n", tr("Characters", "Caracteres"))];
    for (name, used, limit) in [
        ("X", weight(text), 280),
        ("Bluesky", count, 300),
        ("Threads", count, 500),
        ("Mastodon", count, 500),
        ("Instagram", count, 2_200),
        ("TikTok", count, 4_000),
        ("LinkedIn", count, 3_000),
        ("Facebook", count, 63_206),
        (tr("YouTube title", "Título de YouTube"), count, 100),
        (tr("YouTube description", "Descripción de YouTube"), count, 5_000),
        (tr("Search title", "Título en buscadores"), count, 60),
        (tr("Search description", "Descripción en buscadores"), count, 160),
    ] {
        let state = if used <= limit {
            format!("{} {}", tr("left:", "quedan"), limit - used)
        } else {
            format!("{} {}", tr("OVER by", "SOBRAN"), used - limit)
        };
        out.push(format!("{name:<26} {used:>6} / {limit:<6} {state}"));
    }
    // Un solo carácter fuera del alfabeto de los SMS reduce cada mensaje de 160 a 70.
    const GSM: &str = "@£$¥èéùìòÇ\nØø\rÅåΔ_ΦΓΛΩΠΨΣΘΞÆæßÉ !\"#¤%&'()*+,-./0123456789:;<=>?¡ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÑÜ§¿abcdefghijklmnopqrstuvwxyzäöñüà";
    const DOUBLE: &str = "^{}\\[~]|€";
    let simple = text.chars().all(|c| GSM.contains(c) || DOUBLE.contains(c));
    let (size, one, many) = if simple {
        (text.chars().map(|c| 1 + usize::from(DOUBLE.contains(c))).sum(), 160, 153)
    } else {
        (text.encode_utf16().count(), 70, 67)
    };
    let messages = if size <= one { 1 } else { size.div_ceil(many) };
    out.push(format!("{:<26} {size:>6} · {}: {messages}", "SMS", tr("messages", "mensajes")));
    out.join("\n")
}

/// Instagram y LinkedIn se comen las líneas vacías; una con un espacio en blanco braille se conserva.
fn line_breaks(text: &str) -> String {
    text.trim()
        .lines()
        .map(|line| if line.trim().is_empty() { "\u{2800}" } else { line.trim_end() })
        .collect::<Vec<_>>()
        .join("\n")
}

fn caption(text: &str) -> String {
    let mut seen = HashSet::new();
    let tags: Vec<String> = tags(text, '#').into_iter().filter(|tag| seen.insert(tag.to_lowercase())).collect();
    // Las etiquetas del final se juntan abajo; las que forman parte de una frase se quedan en ella.
    let only_tags = |line: &str| !line.trim().is_empty() && line.split_whitespace().all(|word| word.starts_with('#'));
    let body: Vec<&str> = text.lines().filter(|line| !only_tags(line)).collect();
    let body = regex(r"\n{3,}").replace_all(body.join("\n").trim(), "\n\n").into_owned();
    let loose: Vec<String> = tags.into_iter().filter(|tag| !body.contains(tag.as_str())).collect();
    let mut out = line_breaks(&body);
    if !loose.is_empty() {
        out += &format!("\n\u{2800}\n{}", loose.join(" "));
    }
    out
}

fn hashtags(text: &str) -> String {
    let mut seen = HashSet::new();
    let tag = |phrase: &str| {
        let letters = |word: &str| word.chars().filter(|c| c.is_alphanumeric() || *c == '_').collect::<String>();
        let words: Vec<String> = phrase.split_whitespace().map(letters).filter(|word| !word.is_empty()).collect();
        let upper = |word: &String| {
            let mut chars = word.chars();
            chars.next().map(|c| c.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
        };
        format!("#{}", words.iter().map(upper).collect::<String>())
    };
    // Con comas o saltos de línea, cada trozo es una etiqueta; si no, cada palabra.
    let phrases: Vec<&str> =
        if text.contains([',', '\n']) { text.split([',', '\n']).collect() } else { text.split_whitespace().collect() };
    let tags: Vec<String> = phrases.into_iter().map(tag).filter(|tag| tag.len() > 1 && seen.insert(tag.to_lowercase())).collect();
    tags.join(" ")
}

fn thread(text: &str, limit: usize) -> Result<String, String> {
    if limit < 30 {
        return Err(tr("Use at least 30 characters", "Usa al menos 30 caracteres").into());
    }
    // Sitio para « (12/34)».
    let room = limit - 10;
    let mut posts: Vec<String> = Vec::new();
    let mut post = String::new();
    let mut length = 0;
    for piece in text.trim().split_inclusive(char::is_whitespace) {
        let mut piece = piece;
        while length + piece.chars().count() > room {
            if length > 0 {
                // Mejor cortar al acabar una oración, si no deja el mensaje medio vacío.
                let end = post
                    .trim_end()
                    .rfind(['.', '!', '?', '\n'])
                    .map(|i| i + 1)
                    .filter(|i| *i > post.len() / 2 && *i < post.trim_end().len());
                let rest = end.map(|i| post.split_off(i)).unwrap_or_default();
                posts.push(std::mem::replace(&mut post, rest.trim_start().into()));
                length = post.chars().count();
                if length == 0 || length + piece.chars().count() <= room {
                    continue;
                }
                posts.push(std::mem::take(&mut post));
                length = 0;
            } else {
                // Una palabra más larga que un mensaje entero.
                let cut = piece.char_indices().nth(room).map_or(piece.len(), |(i, _)| i);
                posts.push(piece[..cut].into());
                piece = &piece[cut..];
            }
        }
        post += piece;
        length += piece.chars().count();
    }
    posts.push(post);
    let posts: Vec<&str> = posts.iter().map(|post| post.trim()).filter(|post| !post.is_empty()).collect();
    if let [only] = posts[..] {
        return Ok(only.into());
    }
    Ok(posts
        .iter()
        .enumerate()
        .map(|(i, post)| format!("{post} ({}/{})", i + 1, posts.len()))
        .collect::<Vec<_>>()
        .join("\n\n---\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(op: Op, text: &str, o: Options) -> String {
        run(op, text, &o).unwrap()
    }

    #[test]
    fn extracts() {
        let text = "Mira (https://a.com/x_(y)), www.b.org. Escribe a ana@c.com o al +52 81 1234 5678; ver #Uno, #dos y #Uno. \
            Gracias @luis. El 2026-12-27 costó 1,250.50 y -3e5 #123";
        for (op, expected) in [
            (Op::ExtractUrls, "https://a.com/x_(y)\nwww.b.org"),
            (Op::ExtractEmails, "ana@c.com"),
            (Op::ExtractHashtags, "#Uno\n#dos"),
            (Op::ExtractMentions, "@luis"),
            (Op::ExtractPhones, "+52 81 1234 5678"),
        ] {
            assert_eq!(go(op, text, Options::default()), expected, "{op:?}");
        }
        assert!(go(Op::ExtractNumbers, text, Options::default()).contains("1,250.50\n-3e5"));
        assert_eq!(go(Op::ExtractHashtags, "#a #a", Options { unique: false, ..Default::default() }), "#a\n#a");
    }

    #[test]
    fn repetitions() {
        let out = go(Op::RepeatedWords, "Era de de noche.\nNoche larga", Options::default());
        assert!(out.contains("1: de de") && out.contains("2 × noche"), "{out}");
        assert_eq!(
            go(Op::RepeatedPhrases, "por lo tanto a. Por lo tanto b", Options { phrase: 3, ..Default::default() }),
            "2 × por lo tanto"
        );
    }

    #[test]
    fn redacts_only_what_is_private() {
        let out = go(
            Op::Redact,
            "Ana: ana@c.com, 4111 1111 1111 1111, 81 1234 5678, pedido 1234567890123456, 2026-12-27",
            Options { find: "ana".into(), ..Default::default() },
        );
        assert!(!out.contains("4111") && !out.contains("81 1234") && !out.contains("c.com") && !out.contains("Ana"), "{out}");
        assert!(out.contains("2026-12-27") && out.contains("pedido"), "{out}");
    }

    #[test]
    fn differences() {
        let o = |second: &str| Options { second: second.into(), ..Default::default() };
        assert_eq!(go(Op::Diff, "a\nb\nc", o("a\nX\nc")), "1 added · 1 removed\n\n@@ -1,3 +1,3 @@\n  a\n- b\n+ X\n  c");
        assert_eq!(go(Op::Diff, "a  b", Options { ignore_spaces: true, ignore_case: true, ..o("A b") }), "They are the same");
        assert_eq!(
            go(Op::JsonDiff, r#"{"a":1,"b":[1,2]}"#, o(r#"{"b":[1,3],"a":1,"c":null}"#)),
            "- $.b[1]: 2\n+ $.b[1]: 3\n+ $.c: null"
        );
        assert!(run(Op::JsonDiff, "{}", &o("{")).unwrap_err().starts_with("Second"));
    }

    #[test]
    fn posts() {
        assert_eq!(weight("hola https://ejemplo.com/muy/largo 🌵"), 5 + 23 + 1 + 2);
        assert_eq!(go(Op::Hashtags, "vida sana, Vida Sana, ñandú", Options::default()), "#VidaSana #Ñandú");
        assert_eq!(go(Op::LineBreaks, "a\n\nb", Options::default()), "a\n\u{2800}\nb");
        assert_eq!(go(Op::Caption, "Hola #sol\n\n\n\n#mar #Mar #sol", Options::default()), "Hola #sol\n\u{2800}\n#mar");
        let text = "Una oración corta. ".repeat(40) + &"x".repeat(200);
        let out = go(Op::Thread, &text, Options { limit: 100, ..Default::default() });
        assert!(out.split("\n\n---\n\n").all(|post| post.chars().count() <= 100), "{out}");
        assert_eq!(out.matches('x').count(), 200);
        assert_eq!(out.matches("oración").count(), 40);
        assert!(go(Op::SocialCount, "ç", Options::default()).contains("SMS"));
    }

    #[test]
    fn invisible() {
        assert_eq!(go(Op::ShowSpaces, "a b\t\u{a0}\u{200b}\n", Options::default()), "a·b[TAB][NBSP][U+200B]¶\n");
        let o = Options { count: 3, unit: Unit::Paragraphs, ..Default::default() };
        assert_eq!(lorem(&o).unwrap().split("\n\n").count(), 3);
    }
}
