//! Herramientas de texto: entran bytes y salen bytes, sin interfaz.
use crate::lang::tr;
use crate::tools::{Op, Options, Panel, SortBy};
use crate::{calc, clock, code, data, dev, markdown, prose, svg, unicode, web};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode, percent_encode};
use regex::{NoExpand, Regex, RegexBuilder};
use serde::Serialize;
use serde_json::{Serializer, Value, ser::PrettyFormatter};
use sha1::{Digest, Sha1};
use sha2::{Sha256, Sha384, Sha512};
use std::collections::HashSet;
use std::fmt::Write;

/// Lo mismo que `encodeURIComponent` en JavaScript.
const URL: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

pub fn run(op: Op, input: &[u8], o: &Options) -> Result<Vec<u8>, String> {
    // Estas aceptan cualquier archivo; las demás, solo texto.
    match op {
        Op::Base64Encode => return Ok(STANDARD.encode(input).into_bytes()),
        Op::HexEncode => return Ok(hex(input).into_bytes()),
        Op::Hash => return hashes(input, &o.key).map(String::into_bytes),
        _ => {}
    }
    let text = std::str::from_utf8(input).map_err(|_| tr("This is not UTF-8 text", "Esto no es texto UTF-8"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let result = match op {
        Op::Base64Decode => return base64_decode(text),
        Op::HexDecode => return hex_decode(text),
        Op::UrlDecode => return Ok(percent_decode(text.as_bytes()).collect()),
        Op::UrlEncode => percent_encode(text.as_bytes(), URL).to_string(),
        Op::HtmlEncode => {
            text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
        }
        Op::HtmlDecode => html_escape::decode_html_entities(text).into_owned(),
        Op::JsonFormat => pretty(&json(text)?, o),
        Op::JsonMinify => json(text)?.to_string(),
        Op::JsonSort => {
            let mut value = json(text)?;
            value.sort_all_objects();
            pretty(&value, o)
        }
        Op::JsonValidate => match json(text)? {
            Value::Object(map) => format!("{} {}", tr("Valid JSON: object, keys:", "JSON válido: objeto, claves:"), map.len()),
            Value::Array(list) => format!("{} {}", tr("Valid JSON: array, items:", "JSON válido: lista, elementos:"), list.len()),
            _ => tr("Valid JSON: a single value", "JSON válido: un solo valor").into(),
        },
        Op::JsonEscape => Value::from(text).to_string(),
        Op::JsonUnescape => {
            let quoted = if text.trim().starts_with('"') { text.trim().into() } else { format!("\"{text}\"") };
            serde_json::from_str(&quoted).map_err(|e| e.to_string())?
        }
        Op::Stats => stats(text),
        Op::Clean => {
            let tidy = map_lines(text, |line| line.split_whitespace().collect::<Vec<_>>().join(" "));
            let unique = dedupe(&tidy, o.ignore_case);
            join(unique.into_iter().filter(|line| !line.is_empty()))
        }
        Op::Dedupe => join(dedupe(text, o.ignore_case)),
        Op::Sort => sort(text, o),
        Op::Reverse => join(text.lines().rev()),
        Op::DropEmpty => join(text.lines().filter(|line| !line.trim().is_empty())),
        Op::Shuffle => {
            let mut lines: Vec<_> = text.lines().collect();
            for i in (1..lines.len()).rev() {
                lines.swap(i, below(i + 1)?);
            }
            join(lines)
        }
        Op::Trim => map_lines(text, |line| line.trim().into()),
        Op::Spaces => {
            let spaces = Regex::new(r"[^\S\n]+").expect("es fija");
            spaces.replace_all(text, " ").into_owned()
        }
        Op::Numbers if o.remove => {
            let number = Regex::new(r"(?m)^\s*\d+[.):\t ]\s?").expect("es fija");
            number.replace_all(text, "").into_owned()
        }
        Op::Numbers => {
            let width = text.lines().count().to_string().len();
            join(text.lines().enumerate().map(|(i, line)| format!("{:>width$}. {line}", i + 1)))
        }
        Op::Replace => replace(text, o)?,
        Op::Upper => text.to_uppercase(),
        Op::Lower => text.to_lowercase(),
        Op::Title => capitalize(text, char::is_whitespace),
        Op::Sentence => sentence_case(text),
        Op::Camel => map_lines(text, |line| {
            let mut words = words(line).into_iter();
            words.next().unwrap_or_default() + &words.map(|w| first_upper(&w)).collect::<String>()
        }),
        Op::Pascal => map_lines(text, |line| words(line).iter().map(|w| first_upper(w)).collect()),
        Op::Snake => map_lines(text, |line| words(line).join("_")),
        Op::Kebab => map_lines(text, |line| words(line).join("-")),
        Op::Constant => map_lines(text, |line| words(line).join("_").to_uppercase()),
        Op::Dot => map_lines(text, |line| words(line).join(".")),
        Op::Path => map_lines(text, |line| words(line).join("/")),
        Op::Slug => map_lines(text, slug),
        Op::Timestamp => clock::timestamps(text)?,
        Op::Scientific => calc::sheet(text, o.degrees),
        _ => match op.panel() {
            Panel::Svg => svg::run(op, text)?,
            Panel::Extract | Panel::Diff | Panel::Social => prose::run(op, text, o)?,
            Panel::Text if matches!(op, Op::StripHtml | Op::StraightQuotes) => prose::run(op, text, o)?,
            Panel::Letters | Panel::Codes => unicode::run(op, text, o)?,
            Panel::Markdown => markdown::run(op, text)?,
            Panel::JsonTools | Panel::Csv | Panel::Sql => data::run(op, text, o)?,
            Panel::Format => code::run(op, text, o)?,
            Panel::Url | Panel::Requests => web::run(op, text, o)?,
            _ => dev::run(op, text, o)?,
        },
    };
    Ok(result.into_bytes())
}

/// Las que no necesitan entrada.
pub fn generate(op: Op, o: &Options) -> Result<String, String> {
    match op {
        Op::Lorem => return prose::lorem(o),
        Op::Mock => return data::mock(o),
        _ => {}
    }
    let mut lines = Vec::new();
    let alphabet: Vec<char> = o.alphabet.chars().collect();
    for _ in 0..o.count {
        lines.push(match op {
            Op::Uuid if o.v7 => uuid::Uuid::now_v7().to_string(),
            Op::Uuid => uuid::Uuid::new_v4().to_string(),
            Op::NanoId if alphabet.len() < 2 => {
                return Err(tr("Use at least two characters", "Usa al menos dos caracteres").into());
            }
            Op::NanoId => {
                (0..o.length).map(|_| below(alphabet.len()).map(|i| alphabet[i])).collect::<Result<String, String>>()?
            }
            _ => unreachable!("no genera nada"),
        });
    }
    Ok(lines.join("\n"))
}

/// Número al azar menor que `n`, sin favorecer a ninguno.
pub fn below(n: usize) -> Result<usize, String> {
    let n = n as u64;
    let limit = u64::MAX - u64::MAX % n;
    loop {
        let random = getrandom::u64().map_err(|e| e.to_string())?;
        if random < limit {
            return Ok((random % n) as usize);
        }
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

pub fn hex_decode(text: &str) -> Result<Vec<u8>, String> {
    let digits: String = text.chars().filter(|c| !c.is_whitespace() && !matches!(c, ':' | ',' | '-')).collect();
    let digits = digits.replace("0x", "").replace("\\x", "");
    if !digits.len().is_multiple_of(2) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(tr("Not valid hexadecimal", "No es hexadecimal válido").into());
    }
    Ok((0..digits.len()).step_by(2).map(|i| u8::from_str_radix(&digits[i..i + 2], 16).expect("ya comprobado")).collect())
}

/// Acepta también la variante de URL, saltos de línea, sin relleno y direcciones `data:`.
fn base64_decode(text: &str) -> Result<Vec<u8>, String> {
    let text = if text.trim_start().starts_with("data:") { text.split_once(',').map_or("", |(_, data)| data) } else { text };
    let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let clean = clean.trim_end_matches('=');
    let engine = if clean.contains(['-', '_']) { &URL_SAFE_NO_PAD } else { &STANDARD_NO_PAD };
    engine.decode(clean).map_err(|e| format!("{}: {e}", tr("Not valid Base64", "No es Base64 válido")))
}

fn hashes(input: &[u8], key: &str) -> Result<String, String> {
    let mut out = format!(
        "SHA-1    {}\nSHA-256  {}\nSHA-384  {}\nSHA-512  {}",
        hex(&Sha1::digest(input)),
        hex(&Sha256::digest(input)),
        hex(&Sha384::digest(input)),
        hex(&Sha512::digest(input))
    );
    if !key.is_empty() {
        let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).map_err(|e| e.to_string())?;
        mac.update(input);
        let _ = write!(out, "\n\nHMAC-SHA-256  {}", hex(&mac.finalize().into_bytes()));
        let mut mac = Hmac::<Sha512>::new_from_slice(key.as_bytes()).map_err(|e| e.to_string())?;
        mac.update(input);
        let _ = write!(out, "\nHMAC-SHA-512  {}", hex(&mac.finalize().into_bytes()));
    }
    Ok(out)
}

// shortcut: si un objeto repite una clave, queda la última; avisar de ello cuando haya un validador propio.
pub fn json(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

pub fn pretty(value: &Value, o: &Options) -> String {
    let indent = if o.indent == 0 { "\t".into() } else { " ".repeat(o.indent) };
    let mut out = Vec::new();
    value
        .serialize(&mut Serializer::with_formatter(&mut out, PrettyFormatter::with_indent(indent.as_bytes())))
        .expect("escribir en memoria no falla");
    String::from_utf8(out).expect("serde_json escribe UTF-8")
}

fn join<T: AsRef<str>>(lines: impl IntoIterator<Item = T>) -> String {
    lines.into_iter().map(|line| line.as_ref().to_owned()).collect::<Vec<_>>().join("\n")
}

fn map_lines(text: &str, change: impl Fn(&str) -> String) -> String {
    join(text.lines().map(change))
}

fn dedupe(text: &str, ignore_case: bool) -> Vec<&str> {
    let mut seen = HashSet::new();
    text.lines().filter(|line| seen.insert(if ignore_case { line.to_lowercase() } else { (*line).into() })).collect()
}

/// Letra latina sin tilde y en minúscula. Las demás pasan igual.
fn fold(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        out.push_str(match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' | 'ą' => "a",
            'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => "e",
            'í' | 'ì' | 'î' | 'ï' | 'ī' => "i",
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'ō' | 'ő' => "o",
            'ú' | 'ù' | 'û' | 'ü' | 'ū' | 'ű' | 'ů' => "u",
            'ñ' | 'ń' | 'ň' => "n",
            'ç' | 'ć' | 'č' => "c",
            'ý' | 'ÿ' => "y",
            'š' | 'ś' => "s",
            'ž' | 'ź' | 'ż' => "z",
            'ł' => "l",
            'ß' => "ss",
            'æ' => "ae",
            'œ' => "oe",
            // Tildes sueltas, como las escribe macOS.
            '\u{300}'..='\u{36f}' => "",
            other => {
                out.push(other);
                continue;
            }
        });
    }
    out
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub enum Piece {
    /// Cifras y número sin ceros delante: así `9` va antes que `10` sin límite de tamaño.
    Number(usize, String),
    Text(String),
}

pub fn natural(text: &str) -> Vec<Piece> {
    let chars: Vec<char> = text.chars().collect();
    chars
        .chunk_by(|a, b| a.is_ascii_digit() == b.is_ascii_digit())
        .map(|run| {
            let piece: String = run.iter().collect();
            if run[0].is_ascii_digit() {
                let number = piece.trim_start_matches('0');
                Piece::Number(number.len(), number.into())
            } else {
                Piece::Text(piece)
            }
        })
        .collect()
}

fn sort(text: &str, o: &Options) -> String {
    let mut lines: Vec<&str> = text.lines().collect();
    // Alfabético como en un diccionario: «Árbol» va con la A. Los empates los decide el texto exacto.
    match o.sort_by {
        SortBy::Alphabet => lines.sort_by_cached_key(|line| (fold(line), *line)),
        SortBy::Natural => lines.sort_by_cached_key(|line| (natural(&fold(line)), *line)),
        SortBy::Length => lines.sort_by_key(|line| line.chars().count()),
    }
    if o.descending {
        lines.reverse();
    }
    join(lines)
}

fn replace(text: &str, o: &Options) -> Result<String, String> {
    if o.find.is_empty() {
        return Ok(text.into());
    }
    let pattern = if o.regex { o.find.clone() } else { regex::escape(&o.find) };
    let regex = RegexBuilder::new(&pattern).case_insensitive(o.ignore_case).build().map_err(|e| e.to_string())?;
    let result = if o.regex { regex.replace_all(text, &o.replace) } else { regex.replace_all(text, NoExpand(&o.replace)) };
    Ok(result.into_owned())
}

fn stats(text: &str) -> String {
    let words = text.split_whitespace().filter(|word| word.contains(char::is_alphanumeric)).count();
    let characters = text.chars().count();
    let sentences = Regex::new(r"[.!?…]+(\s|$)").expect("es fija");
    let sentences = sentences.split(text).filter(|s| s.contains(char::is_alphanumeric)).count();
    let blank = text.lines().filter(|line| line.trim().is_empty()).count();
    let paragraphs =
        text.lines().collect::<Vec<_>>().split(|line| line.trim().is_empty()).filter(|lines| !lines.is_empty()).count();
    let time = |per_minute: usize| {
        let seconds = words * 60 / per_minute;
        format!("{} min {} s", seconds / 60, seconds % 60)
    };
    [
        (tr("Words", "Palabras"), words.to_string()),
        (tr("Characters", "Caracteres"), characters.to_string()),
        (
            tr("Characters without spaces", "Caracteres sin espacios"),
            text.chars().filter(|c| !c.is_whitespace()).count().to_string(),
        ),
        (tr("Bytes", "Bytes"), text.len().to_string()),
        (tr("Sentences", "Oraciones"), sentences.to_string()),
        (tr("Paragraphs", "Párrafos"), paragraphs.to_string()),
        (tr("Lines", "Líneas"), text.lines().count().to_string()),
        (tr("Blank lines", "Líneas vacías"), blank.to_string()),
        (
            tr("Longest line", "Línea más larga"),
            text.lines().map(|line| line.chars().count()).max().unwrap_or_default().to_string(),
        ),
        (tr("Reading time", "Tiempo de lectura"), time(220)),
        (tr("Speaking time", "Tiempo hablado"), time(130)),
    ]
    .map(|(name, value)| format!("{name}: {value}"))
    .join("\n")
}

/// Palabras en minúscula de una frase o de un nombre de código: `miVariable`, `HTTPServer`, `mi_variable`.
fn words(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut words = vec![String::new()];
    for (i, &c) in chars.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| chars[i]);
        let after = chars.get(i + 1);
        let starts = c.is_uppercase()
            && before.is_some_and(|b| {
                b.is_lowercase() || b.is_numeric() || b.is_uppercase() && after.is_some_and(|a| a.is_lowercase())
            });
        if !c.is_alphanumeric() || starts {
            words.push(String::new());
        }
        if c.is_alphanumeric() {
            words.last_mut().expect("nunca está vacía").extend(c.to_lowercase());
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

fn first_upper(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

fn capitalize(text: &str, starts_after: impl Fn(char) -> bool) -> String {
    let mut start = true;
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        if start && c.is_alphanumeric() {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            out.push(c);
        }
        start |= starts_after(c);
    }
    out
}

fn sentence_case(text: &str) -> String {
    capitalize(text, |c| matches!(c, '.' | '!' | '?' | '…' | '\n'))
}

pub fn slug(line: &str) -> String {
    let folded = fold(line);
    folded.split(|c: char| !c.is_alphanumeric()).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_text(op: Op, input: &str, o: &Options) -> String {
        String::from_utf8(run(op, input.as_bytes(), o).unwrap()).unwrap()
    }

    fn check(cases: &[(Op, &str, &str)]) {
        for (op, input, expected) in cases {
            assert_eq!(run_text(*op, input, &Options::default()), *expected, "{op:?} {input:?}");
        }
    }

    #[test]
    fn cases() {
        check(&[
            (Op::Camel, "Hola mundo cruel\nmi_variable", "holaMundoCruel\nmiVariable"),
            (Op::Pascal, "HTTPServer error", "HttpServerError"),
            (Op::Snake, "miVariable2Final", "mi_variable2_final"),
            (Op::Kebab, "  Dos -- palabras ", "dos-palabras"),
            (Op::Constant, "tamañoMáximo", "TAMAÑO_MÁXIMO"),
            (Op::Title, "el niño y la niña", "El Niño Y La Niña"),
            (Op::Sentence, "¿QUÉ TAL? bien. ¡adiós!", "¿Qué tal? Bien. ¡Adiós!"),
            (Op::Slug, "¡Año Nuevo, Vida Nueva!", "ano-nuevo-vida-nueva"),
        ]);
    }

    #[test]
    fn encodings_go_and_return() {
        let text = "ñandú & <b>\"100%\"</b> 'x' 🌵";
        let o = Options::default();
        for (encode, decode) in [
            (Op::Base64Encode, Op::Base64Decode),
            (Op::HexEncode, Op::HexDecode),
            (Op::UrlEncode, Op::UrlDecode),
            (Op::HtmlEncode, Op::HtmlDecode),
            (Op::JsonEscape, Op::JsonUnescape),
        ] {
            assert_eq!(run_text(decode, &run_text(encode, text, &o), &o), text, "{encode:?}");
        }
        check(&[
            (Op::Base64Decode, "data:text/plain;base64,aG9s\nYQ==", "hola"),
            (Op::Base64Decode, "Pz8_", "???"),
            (Op::HexDecode, "0x68 6F:6c61", "hola"),
            (Op::JsonUnescape, r"a\nb", "a\nb"),
        ]);
        for (op, bad) in [(Op::Base64Decode, "a"), (Op::HexDecode, "abc"), (Op::HexDecode, "ñ1")] {
            assert!(run(op, bad.as_bytes(), &o).is_err(), "{bad}");
        }
        assert_eq!(run(Op::Base64Encode, &[0xff, 0], &o).unwrap(), b"/wA=");
        assert!(run(Op::Upper, &[0xff, 0], &o).is_err());
    }

    #[test]
    fn json_keeps_numbers_and_order() {
        let input = r#"{"b":12345678901234567890123,"a":[1.10,{}]}"#;
        assert_eq!(run_text(Op::JsonMinify, input, &Options::default()), input);
        assert_eq!(
            run_text(Op::JsonSort, input, &Options::default()),
            "{\n  \"a\": [\n    1.10,\n    {}\n  ],\n  \"b\": 12345678901234567890123\n}"
        );
        let error = run(Op::JsonValidate, b"{\n \"a\": }", &Options::default()).unwrap_err();
        assert!(error.contains("line 2"), "{error}");
    }

    #[test]
    fn hashes_match_the_standard() {
        let text = run_text(Op::Hash, "abc", &Options { key: "key".into(), ..Default::default() });
        assert!(text.contains("a9993e364706816aba3e25717850c26c9cd0d89d"));
        assert!(text.contains("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        // Comprobado con: printf abc | openssl dgst -sha256 -hmac key
        assert!(text.contains("9c196e32dc0175f86f4b1cb89289d6619de6bee699e4c378e68309ed97a1a6ab"), "{text}");
    }

    #[test]
    fn lines() {
        check(&[
            (Op::Clean, "  a   b \n\na b\nc", "a b\nc"),
            (Op::Dedupe, "a\nb\na", "a\nb"),
            (Op::Sort, "zeta\nárbol\nBarco", "árbol\nBarco\nzeta"),
            (Op::Reverse, "1\n2", "2\n1"),
            (Op::DropEmpty, "a\n \n\nb", "a\nb"),
            (Op::Spaces, "a \t b\n  c", "a b\n c"),
            (Op::Numbers, "a\nb", "1. a\n2. b"),
        ]);
        let natural = Options { sort_by: SortBy::Natural, descending: true, ..Default::default() };
        assert_eq!(run_text(Op::Sort, "f9\nf10\nf010\nf1", &natural), "f10\nf010\nf9\nf1");
        let remove = Options { remove: true, ..Default::default() };
        assert_eq!(run_text(Op::Numbers, " 9. a\n10. b", &remove), "a\nb");
        let mut shuffled: Vec<_> = run_text(Op::Shuffle, "a\nb\nc", &natural).lines().map(String::from).collect();
        shuffled.sort();
        assert_eq!(shuffled, ["a", "b", "c"]);
    }

    #[test]
    fn find_and_replace() {
        let mut o = Options { find: "a.".into(), replace: "$0".into(), ..Default::default() };
        assert_eq!(run_text(Op::Replace, "a. ab", &o), "$0 ab");
        o = Options { find: "(A)(.)".into(), replace: "$2$1".into(), regex: true, ignore_case: true, ..o };
        assert_eq!(run_text(Op::Replace, "a. ab", &o), ".a ba");
        o.find = "(".into();
        assert!(run(Op::Replace, b"a", &o).is_err());
    }

    #[test]
    fn counts() {
        let text = run_text(Op::Stats, "Hola, señor. ¿Qué tal?\nBien\n\nAdiós", &Options::default());
        for expected in ["Words: 6", "Characters: 34", "Sentences: 3", "Paragraphs: 2", "Lines: 4", "Blank lines: 1"] {
            assert!(text.lines().any(|line| line == expected), "{expected}\n{text}");
        }
    }

    #[test]
    fn generators() {
        let o = Options { count: 50, length: 8, alphabet: "áb".into(), ..Default::default() };
        let ids = generate(Op::NanoId, &o).unwrap();
        assert!(
            ids.lines().count() == 50 && ids.lines().all(|id| id.chars().count() == 8 && id.chars().all(|c| "áb".contains(c)))
        );
        let ids: HashSet<String> = generate(Op::Uuid, &o).unwrap().lines().map(String::from).collect();
        assert_eq!(ids.len(), 50);
        assert!(generate(Op::NanoId, &Options { alphabet: "a".into(), ..o }).is_err());
    }
}
