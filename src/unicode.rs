//! Letras de adorno, caracteres por dentro y otras formas de escribir un texto.
use crate::lang::tr;
use crate::prose::is_invisible;
use crate::tools::{Op, Options};

/// Nombre y dónde empiezan las mayúsculas, las minúsculas y las cifras de cada alfabeto. Cero: no las tiene.
const STYLES: [(&str, &str, u32, u32, u32); 16] = [
    ("Bold", "Negrita", 0x1d400, 0x1d41a, 0x1d7ce),
    ("Italic", "Cursiva", 0x1d434, 0x1d44e, 0),
    ("Bold italic", "Negrita cursiva", 0x1d468, 0x1d482, 0),
    ("Script", "Caligrafía", 0x1d49c, 0x1d4b6, 0),
    ("Bold script", "Caligrafía negrita", 0x1d4d0, 0x1d4ea, 0),
    ("Gothic", "Gótica", 0x1d504, 0x1d51e, 0),
    ("Bold gothic", "Gótica negrita", 0x1d56c, 0x1d586, 0),
    ("Double", "Doble trazo", 0x1d538, 0x1d552, 0x1d7d8),
    ("Sans", "Palo seco", 0x1d5a0, 0x1d5ba, 0x1d7e2),
    ("Bold sans", "Palo seco negrita", 0x1d5d4, 0x1d5ee, 0x1d7ec),
    ("Italic sans", "Palo seco cursiva", 0x1d608, 0x1d622, 0),
    ("Bold italic sans", "Palo seco negrita cursiva", 0x1d63c, 0x1d656, 0),
    ("Typewriter", "Máquina de escribir", 0x1d670, 0x1d68a, 0x1d7f6),
    ("Wide", "Ancha", 0xff21, 0xff41, 0xff10),
    ("Bubbles", "Burbujas", 0x24b6, 0x24d0, 0),
    ("Squares", "Cuadros", 0x1f130, 0, 0),
];
/// Letras que Unicode ya tenía en otro sitio y dejó como huecos en los alfabetos de arriba.
const HOLES: [(u32, char); 24] = [
    (0x1d455, 'ℎ'),
    (0x1d49d, 'ℬ'),
    (0x1d4a0, 'ℰ'),
    (0x1d4a1, 'ℱ'),
    (0x1d4a3, 'ℋ'),
    (0x1d4a4, 'ℐ'),
    (0x1d4a7, 'ℒ'),
    (0x1d4a8, 'ℳ'),
    (0x1d4ad, 'ℛ'),
    (0x1d4ba, 'ℯ'),
    (0x1d4bc, 'ℊ'),
    (0x1d4c4, 'ℴ'),
    (0x1d506, 'ℭ'),
    (0x1d50b, 'ℌ'),
    (0x1d50c, 'ℑ'),
    (0x1d515, 'ℜ'),
    (0x1d51d, 'ℨ'),
    (0x1d53a, 'ℂ'),
    (0x1d53f, 'ℍ'),
    (0x1d545, 'ℕ'),
    (0x1d547, 'ℙ'),
    (0x1d548, 'ℚ'),
    (0x1d549, 'ℝ'),
    (0x1d551, 'ℤ'),
];
const PLAIN: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890.,?!'\"()[]{}<>&_";
const FLIPPED: &str = "ɐqɔpǝɟƃɥᴉɾʞlɯuodbɹsʇnʌʍxʎz∀ᗺƆᗡƎℲ⅁HIſʞ˥WNOԀΌᴚS⊥∩ΛMX⅄ZƖᄅƐㄣϛ9ㄥ860˙'¿¡,„)(][}{><⅋‾";
const SMALL: &str = "ᴀʙᴄᴅᴇꜰɢʜɪᴊᴋʟᴍɴᴏᴘǫʀsᴛᴜᴠᴡxʏᴢ";
const MORSE: [(char, &str); 50] = [
    ('A', ".-"),
    ('B', "-..."),
    ('C', "-.-."),
    ('D', "-.."),
    ('E', "."),
    ('F', "..-."),
    ('G', "--."),
    ('H', "...."),
    ('I', ".."),
    ('J', ".---"),
    ('K', "-.-"),
    ('L', ".-.."),
    ('M', "--"),
    ('N', "-."),
    ('Ñ', "--.--"),
    ('O', "---"),
    ('P', ".--."),
    ('Q', "--.-"),
    ('R', ".-."),
    ('S', "..."),
    ('T', "-"),
    ('U', "..-"),
    ('V', "...-"),
    ('W', ".--"),
    ('X', "-..-"),
    ('Y', "-.--"),
    ('Z', "--.."),
    ('0', "-----"),
    ('1', ".----"),
    ('2', "..---"),
    ('3', "...--"),
    ('4', "....-"),
    ('5', "....."),
    ('6', "-...."),
    ('7', "--..."),
    ('8', "---.."),
    ('9', "----."),
    ('.', ".-.-.-"),
    (',', "--..--"),
    ('?', "..--.."),
    ('\'', ".----."),
    ('!', "-.-.--"),
    ('/', "-..-."),
    ('(', "-.--."),
    (')', "-.--.-"),
    ('&', ".-..."),
    (':', "---..."),
    ('=', "-...-"),
    ('"', ".-..-."),
    ('@', ".--.-."),
];

pub fn run(op: Op, text: &str, o: &Options) -> Result<String, String> {
    Ok(match op {
        Op::Fancy => {
            let mut out: Vec<String> = Vec::new();
            for (i, (english, spanish, ..)) in STYLES.iter().enumerate() {
                out.push(format!("{}\n{}", tr(english, spanish), styled(text, i)));
            }
            out.push(format!("{}\n{}", tr("Small caps", "Versalitas"), small_caps(text)));
            out.push(format!("{}\n{}", tr("Strikethrough", "Tachado"), marked(text, '\u{336}')));
            out.push(format!("{}\n{}", tr("Underlined", "Subrayado"), marked(text, '\u{332}')));
            out.push(format!("{}\n{}", tr("Upside down", "Del revés"), flipped(text)));
            out.join("\n\n")
        }
        Op::BoldText => styled(text, 0),
        Op::ItalicText => styled(text, 1),
        Op::CursiveText => styled(text, 4),
        Op::Bubble => styled(text, 14),
        Op::Strikethrough => marked(text, '\u{336}'),
        Op::SmallCaps => small_caps(text),
        Op::UpsideDown => flipped(text),
        Op::PlainText => plain(text),
        Op::Inspect => inspect(text),
        Op::UnicodeEscape if o.decode => unescape(text)?,
        Op::UnicodeEscape => {
            let escape = |c: char| {
                let mut units = [0; 2];
                c.encode_utf16(&mut units).iter().map(|unit| format!("\\u{unit:04x}")).collect::<String>()
            };
            text.chars().map(|c| if c.is_ascii() { c.into() } else { escape(c) }).collect()
        }
        Op::CodePoints if o.decode => {
            let codes = text.split([' ', ',', '\n', '\t']).filter(|part| !part.is_empty()).map(|part| {
                let digits = part.trim_start_matches("U+").trim_start_matches("u+").trim_start_matches("0x");
                u32::from_str_radix(digits, 16).ok().and_then(char::from_u32).ok_or_else(|| invalid(part))
            });
            codes.collect::<Result<_, _>>()?
        }
        Op::CodePoints => text.chars().map(|c| format!("U+{:04X}", c as u32)).collect::<Vec<_>>().join(" "),
        Op::Binary => numbers(text, o.decode, 2, 8)?,
        Op::Ascii => numbers(text, o.decode, 10, 0)?,
        Op::Octal => numbers(text, o.decode, 8, 3)?,
        Op::Base32 if o.decode => {
            String::from_utf8(base32_decode(text)?).map_err(|_| tr("The result is not text", "El resultado no es texto"))?
        }
        Op::Base32 => base32(text.as_bytes()),
        Op::Rot13 => text.chars().map(rot13).collect(),
        Op::Morse if o.decode => from_morse(text)?,
        Op::Morse => to_morse(text),
        Op::NumberBase => number_base(text, o)?,
        _ => unreachable!("no es de letras"),
    })
}

fn invalid(part: &str) -> String {
    format!("{}: {part}", tr("Not valid", "No es válido"))
}

fn styled(text: &str, style: usize) -> String {
    let (.., upper, lower, digit) = STYLES[style];
    let change = |c: char| {
        // Sin minúsculas propias, usa las mayúsculas.
        let (base, first) = match c {
            'A'..='Z' => (upper, 'A'),
            'a'..='z' if lower == 0 => (upper, 'a'),
            'a'..='z' => (lower, 'a'),
            '0'..='9' if style == 14 => {
                return if c == '0' { '⓪' } else { char::from_u32(0x2460 + c as u32 - '1' as u32).unwrap_or(c) };
            }
            '0'..='9' if digit > 0 => (digit, '0'),
            _ => return c,
        };
        let code = base + c as u32 - first as u32;
        HOLES.iter().find(|hole| hole.0 == code).map_or_else(|| char::from_u32(code).unwrap_or(c), |hole| hole.1)
    };
    text.chars().map(change).collect()
}

fn marked(text: &str, mark: char) -> String {
    text.chars().flat_map(|c| [Some(c), (!c.is_control()).then_some(mark)]).flatten().collect()
}

fn small_caps(text: &str) -> String {
    let small = |c: char| if c.is_ascii_lowercase() { SMALL.chars().nth(c as usize - 'a' as usize).unwrap_or(c) } else { c };
    text.chars().map(small).collect()
}

fn flipped(text: &str) -> String {
    let flip = |c: char| PLAIN.chars().zip(FLIPPED.chars()).find(|(from, _)| *from == c).map_or(c, |(_, to)| to);
    text.lines().map(|line| line.chars().rev().map(flip).collect::<String>()).collect::<Vec<_>>().join("\n")
}

/// Deshace los alfabetos de adorno. Las tildes normales se quedan.
fn plain(text: &str) -> String {
    let back = |c: char| {
        let code = HOLES.iter().find(|hole| hole.1 == c).map_or(c as u32, |hole| hole.0);
        for (.., upper, lower, digit) in STYLES {
            for (base, first, size) in [(upper, 'A', 26), (lower, 'a', 26), (digit, '0', 10)] {
                if base > 0 && (base..base + size).contains(&code) {
                    return char::from_u32(first as u32 + code - base).unwrap_or(c);
                }
            }
        }
        match c {
            '⓪' => '0',
            '①'..='⑨' => char::from_u32('1' as u32 + c as u32 - '①' as u32).unwrap_or(c),
            's' | 'x' => c,
            _ => SMALL.chars().position(|small| small == c).map_or(c, |i| (b'a' + i as u8) as char),
        }
    };
    text.chars().filter(|c| !matches!(c, '\u{336}' | '\u{332}')).map(back).collect()
}

fn inspect(text: &str) -> String {
    let mut out = Vec::new();
    for c in text.chars().take(2000) {
        let kind = match c {
            '\u{300}'..='\u{36f}' => tr("combining mark", "marca que se combina"),
            c if c.is_control() => tr("control", "control"),
            c if is_invisible(c) => tr("invisible", "invisible"),
            c if c.is_whitespace() => tr("space", "espacio"),
            c if c.is_uppercase() => tr("uppercase letter", "letra mayúscula"),
            c if c.is_lowercase() => tr("lowercase letter", "letra minúscula"),
            c if c.is_alphabetic() => tr("letter", "letra"),
            c if c.is_numeric() => tr("number", "número"),
            _ => tr("symbol", "símbolo"),
        };
        let bytes = c.to_string().bytes().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ");
        let units = c.encode_utf16(&mut [0; 2]).iter().map(|unit| format!("{unit:04X}")).collect::<Vec<_>>().join(" ");
        let shown = if is_invisible(c) { ' ' } else { c };
        out.push(format!("{shown}  U+{:04X}  UTF-8: {bytes:<11}  UTF-16: {units:<9}  {kind}", c as u32));
    }
    out.join("\n")
}

fn unescape(text: &str) -> Result<String, String> {
    let pattern = regex::Regex::new(r"\\u\{([0-9a-fA-F]{1,6})\}|(?:\\u[0-9a-fA-F]{4})+").expect("es fija");
    let mut error = None;
    let out = pattern.replace_all(text, |found: &regex::Captures| {
        let decoded = if let Some(code) = found.get(1) {
            u32::from_str_radix(code.as_str(), 16).ok().and_then(char::from_u32).map(String::from)
        } else {
            // Un emoji son dos seguidos.
            let units = found[0].split("\\u").skip(1).filter_map(|unit| u16::from_str_radix(unit, 16).ok()).collect::<Vec<_>>();
            String::from_utf16(&units).ok()
        };
        decoded.unwrap_or_else(|| {
            error = Some(invalid(&found[0]));
            String::new()
        })
    });
    let out = out.into_owned();
    error.map_or(Ok(out), Err)
}

/// Los bytes de un texto como números, o al revés.
fn numbers(text: &str, decode: bool, base: u32, width: usize) -> Result<String, String> {
    if !decode {
        let byte = |byte: u8| match base {
            2 => format!("{byte:0width$b}"),
            8 => format!("{byte:0width$o}"),
            _ => byte.to_string(),
        };
        return Ok(text.bytes().map(byte).collect::<Vec<_>>().join(" "));
    }
    let mut parts: Vec<&str> = text.split([' ', ',', '\n', '\t']).filter(|part| !part.is_empty()).collect();
    // Binario escrito todo seguido.
    if let [all] = parts[..]
        && base == 2
        && all.is_ascii()
        && all.len().is_multiple_of(8)
    {
        parts = (0..all.len()).step_by(8).map(|i| &all[i..i + 8]).collect();
    }
    let bytes =
        parts.into_iter().map(|part| u8::from_str_radix(part, base).map_err(|_| invalid(part))).collect::<Result<Vec<_>, _>>()?;
    String::from_utf8(bytes).map_err(|_| tr("The result is not text", "El resultado no es texto").into())
}

const BASE32: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

fn base32(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(5) {
        let mut block = [0; 8];
        block[3..3 + chunk.len()].copy_from_slice(chunk);
        let block = u64::from_be_bytes(block);
        let digits = (chunk.len() * 8).div_ceil(5);
        out.extend((0..8).map(|i| if i < digits { BASE32[(block >> (35 - 5 * i)) as usize & 31] as char } else { '=' }));
    }
    out
}

pub fn base32_decode(text: &str) -> Result<Vec<u8>, String> {
    let (mut buffer, mut bits, mut out) = (0u32, 0, Vec::new());
    for c in text.chars().filter(|c| !c.is_whitespace() && !matches!(c, '=' | '-')) {
        let digit =
            BASE32.iter().position(|digit| *digit as char == c.to_ascii_uppercase()).ok_or_else(|| invalid(&c.to_string()))?;
        buffer = buffer << 5 | digit as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

fn rot13(c: char) -> char {
    let first = match c {
        'a'..='z' => b'a',
        'A'..='Z' => b'A',
        _ => return c,
    };
    ((c as u8 - first + 13) % 26 + first) as char
}

fn to_morse(text: &str) -> String {
    let letter = |c: char| {
        let c = match c.to_uppercase().next().unwrap_or(c) {
            'Á' => 'A',
            'É' => 'E',
            'Í' => 'I',
            'Ó' => 'O',
            'Ú' | 'Ü' => 'U',
            c => c,
        };
        MORSE.iter().find(|row| row.0 == c).map(|row| row.1)
    };
    let word = |word: &str| word.chars().filter_map(letter).collect::<Vec<_>>().join(" ");
    let line = |line: &str| line.split_whitespace().map(word).collect::<Vec<_>>().join(" / ");
    text.lines().map(line).collect::<Vec<_>>().join("\n")
}

fn from_morse(text: &str) -> Result<String, String> {
    let text = text.replace(['·', '•'], ".").replace(['–', '—', '−', '_'], "-");
    let letter = |code: &str| MORSE.iter().find(|row| row.1 == code).map(|row| row.0).ok_or_else(|| invalid(code));
    let word = |word: &str| word.split_whitespace().map(letter).collect::<Result<String, _>>();
    let line = |line: &str| line.split(['/', '|']).map(word).collect::<Result<Vec<_>, _>>().map(|words| words.join(" "));
    Ok(text.lines().map(line).collect::<Result<Vec<_>, _>>()?.join("\n"))
}

/// De cualquier tamaño: divide una y otra vez la lista de cifras, como a mano.
pub fn convert_base(digits: &str, from: u32, to: u32) -> Result<String, String> {
    let mut value = digits.chars().map(|c| c.to_digit(from).ok_or_else(|| invalid(digits))).collect::<Result<Vec<_>, _>>()?;
    if value.is_empty() || value.len() > 5000 {
        return Err(invalid(digits));
    }
    let mut out = Vec::new();
    while !value.is_empty() {
        let mut rest = 0;
        for digit in &mut value {
            let now = rest * from + *digit;
            *digit = now / to;
            rest = now % to;
        }
        out.push(char::from_digit(rest, to).unwrap_or('?').to_ascii_uppercase());
        let zeros = value.iter().take_while(|digit| **digit == 0).count();
        value.drain(..zeros);
    }
    Ok(out.into_iter().rev().collect())
}

fn number_base(text: &str, o: &Options) -> Result<String, String> {
    let mut out = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let (sign, digits) = line.strip_prefix('-').map_or(("", line), |rest| ("-", rest));
        let lower = digits.to_lowercase().replace(['_', ' '], "");
        // `0x`, `0b` y `0o` mandan sobre la base elegida, si no son cifras de ella.
        let prefixed = [("0x", 16), ("0b", 2), ("0o", 8)].into_iter().find_map(|(prefix, base)| {
            lower.strip_prefix(prefix).filter(|_| o.base <= 10 || base == o.base).map(|rest| (rest.to_owned(), base))
        });
        let (digits, from) = prefixed.unwrap_or((lower, o.base));
        out.push(format!("{line} ({} {from})", tr("base", "base")));
        let mut bases = vec![2, 8, 10, 16];
        if !bases.contains(&o.target) {
            bases.push(o.target);
        }
        for base in bases {
            out.push(format!("  {:<8} {sign}{}", format!("{} {base}", tr("base", "base")), convert_base(&digits, from, base)?));
        }
    }
    Ok(out.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(op: Op, text: &str, decode: bool) -> String {
        run(op, text, &Options { decode, ..Default::default() }).unwrap()
    }

    #[test]
    fn styles_go_and_return() {
        let text = "Hola, HERMOSA zona CRQPN eghio 2026: ñandú";
        for (style, (name, ..)) in STYLES.iter().enumerate() {
            let back = plain(&styled(text, style));
            assert_eq!(back.to_lowercase(), text.to_lowercase(), "{name}");
        }
        assert_eq!(styled("Hg", 3), "ℋℊ");
        assert_eq!(go(Op::BoldText, "Aa1", false), "𝐀𝐚𝟏");
        assert_eq!(plain(&go(Op::SmallCaps, "tapiz sexy", false)), "tapiz sexy");
        assert_eq!(plain(&go(Op::Strikethrough, "ñu", false)), "ñu");
        assert_eq!(PLAIN.chars().count(), FLIPPED.chars().count());
        assert_eq!(go(Op::UpsideDown, "hola?", false), "¿ɐloɥ");
    }

    #[test]
    fn encodings_go_and_return() {
        let text = "Año 🌵!";
        for op in [Op::UnicodeEscape, Op::CodePoints, Op::Binary, Op::Ascii, Op::Octal, Op::Base32] {
            assert_eq!(go(op, &go(op, text, false), true), text, "{op:?}");
        }
        assert_eq!(go(Op::Base32, "foobar", false), "MZXW6YTBOI======");
        assert_eq!(go(Op::Base32, "mzxw 6ytb", true), "fooba");
        assert_eq!(go(Op::Binary, "0110100001101001", true), "hi");
        assert_eq!(go(Op::Rot13, &go(Op::Rot13, text, false), false), text);
        assert_eq!(go(Op::UnicodeEscape, r"\u{1f335}\u00f1", true), "🌵ñ");
        assert_eq!(go(Op::Morse, "SOS ya", false), "... --- ... / -.-- .-");
        assert_eq!(go(Op::Morse, "... --- ... / -.-- .-", true), "SOS YA");
        for (op, bad) in [
            (Op::Morse, "......."),
            (Op::Base32, "1"),
            (Op::Ascii, "300"),
            (Op::UnicodeEscape, r"\ud83c"),
            (Op::CodePoints, "U+D800"),
        ] {
            assert!(run(op, bad, &Options { decode: true, ..Default::default() }).is_err(), "{bad}");
        }
    }

    #[test]
    fn bases() {
        assert_eq!(convert_base("255", 10, 16).unwrap(), "FF");
        assert_eq!(convert_base("0", 10, 2).unwrap(), "0");
        assert_eq!(convert_base("ffffffffffffffffffffffffffffffff", 16, 10).unwrap(), "340282366920938463463374607431768211455");
        assert!(convert_base("12", 2, 10).is_err());
        assert!(go(Op::NumberBase, "-0x1F", false).contains("-31"));
    }

    #[test]
    fn inside_a_character() {
        assert!(go(Op::Inspect, "é", false).contains("U+00E9  UTF-8: C3 A9"));
    }
}
