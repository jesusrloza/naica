//! Lo que sale al azar: números, colores, contraseñas y claves. Y los códigos de un solo uso.
use crate::calc::Rows;
use crate::forms::{Answer, Form};
use crate::lang::tr;
use crate::text::{below, hex};
use crate::tools::{Op, plain};
use crate::unicode::base32_decode;
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ed25519_dalek::SigningKey;
use ed25519_dalek::pkcs8::KeypairBytes;
use getrandom::SysRng;
use getrandom::rand_core::UnwrapErr;
use hmac::{Hmac, KeyInit, Mac};
use rsa::PrivateKey;
use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use ssh_key::private::{EcdsaKeypair, KeypairData, RsaKeypair};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

/// Los que se confunden al leerlos.
const LOOKALIKES: &str = "0O1lI";
const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const DIGITS: &str = "0123456789";

/// BIP-39, licencia MIT: 2048 palabras corrientes, distintas en sus cuatro primeras letras.
const WORDS: [&str; 2] = [include_str!("../assets/words/spanish.txt"), include_str!("../assets/words/english.txt")];

fn pick(set: &[char]) -> Result<char, String> {
    below(set.len()).map(|i| set[i])
}

fn chars(set: &[char], length: usize) -> Result<String, String> {
    (0..length).map(|_| pick(set)).collect()
}

fn shuffle<T>(list: &mut [T]) -> Result<(), String> {
    for i in (1..list.len()).rev() {
        list.swap(i, below(i + 1)?);
    }
    Ok(())
}

/// `count` distintos menores que `n`, sin recorrerlos todos (algoritmo de Floyd).
fn distinct(n: usize, count: usize) -> Result<Vec<usize>, String> {
    if count > n {
        return Err(format!("{} {n}", tr("There are only", "Solo hay")));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for last in n - count..n {
        let one = below(last + 1)?;
        let one = if seen.contains(&one) { last } else { one };
        seen.insert(one);
        out.push(one);
    }
    shuffle(&mut out)?;
    Ok(out)
}

/// Al azar, con al menos un carácter de cada grupo.
fn password(sets: &[Vec<char>], length: usize) -> Result<String, String> {
    let all = sets.concat();
    let mut out = sets.iter().map(|set| pick(set)).collect::<Result<Vec<_>, _>>()?;
    while out.len() < length {
        out.push(pick(&all)?);
    }
    shuffle(&mut out)?;
    Ok(out.into_iter().collect())
}

pub fn words(language: usize) -> Vec<String> {
    // La lista española trae las tildes como carácter aparte.
    WORDS[language.min(1)].lines().map(|word| plain(word).chars().filter(char::is_ascii).collect()).collect()
}

fn strength(options: usize, length: usize) -> String {
    let bits = (options as f64).log2() * length as f64;
    let kind = match bits {
        ..50.0 => tr("weak", "débil"),
        50.0..75.0 => tr("enough for a website", "suficiente para una web"),
        _ => tr("strong", "fuerte"),
    };
    format!("{bits:.0} bits: {kind}")
}

/// `2d6 + 1d20 - 1`: cada dado y el total.
fn dice(text: &str) -> Result<Rows, String> {
    let bad = || format!("{}: 2d6+1", tr("Write it like this", "Escríbelo así"));
    let clean: String = text.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    let (mut total, mut rolls) = (0i64, Vec::new());
    for part in clean.replace('-', "+-").split('+').skip_while(|part| part.is_empty()) {
        let (sign, part) = part.strip_prefix('-').map_or((1, part), |part| (-1, part));
        let Some((count, sides)) = part.split_once('d') else {
            total += sign * part.parse::<u32>().map(i64::from).map_err(|_| bad())?;
            continue;
        };
        let count = if count.is_empty() { 1 } else { count.parse::<usize>().map_err(|_| bad())? };
        let sides = sides.parse::<usize>().map_err(|_| bad())?;
        if !(1..=100).contains(&count) || !(2..=1_000_000).contains(&sides) {
            return Err(tr("From 1 to 100 dice with 2 to 1,000,000 sides", "De 1 a 100 dados de 2 a 1,000,000 de caras").into());
        }
        let rolled = (0..count).map(|_| below(sides).map(|n| n + 1)).collect::<Result<Vec<_>, _>>()?;
        total += sign * rolled.iter().sum::<usize>() as i64;
        rolls.push((format!("{count}d{sides}"), rolled.iter().map(usize::to_string).collect::<Vec<_>>().join("  ")));
    }
    if rolls.is_empty() {
        return Err(bad());
    }
    let mut out = Rows::default();
    out.text(tr("Total", "Total"), total.to_string());
    for (name, rolled) in rolls {
        out.text(&name, rolled);
    }
    Ok(out)
}

fn code<M: Mac + KeyInit>(key: &[u8], step: u64, digits: u32) -> Result<String, String> {
    let mut mac = <M as KeyInit>::new_from_slice(key).map_err(|e| e.to_string())?;
    mac.update(&step.to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let at = usize::from(hash[hash.len() - 1] & 15);
    let part = u32::from_be_bytes([hash[at] & 0x7f, hash[at + 1], hash[at + 2], hash[at + 3]]);
    Ok(format!("{:0width$}", part % 10u32.pow(digits), width = digits as usize))
}

/// RFC 6238, lo mismo que las aplicaciones de verificación en dos pasos.
fn totp(form: &Form, now: u64) -> Result<Rows, String> {
    let text = form.text(0);
    let (mut secret, mut algorithm) = (text.to_owned(), "SHA1".to_owned());
    let (mut digits, mut period) = (form.whole(1, 6, 9)?, form.whole(2, 1, 3600)?);
    if text.starts_with("otpauth://") {
        let address = url::Url::parse(text).map_err(|e| e.to_string())?;
        if address.host_str() != Some("totp") {
            return Err(tr("Only codes that change with time (totp)", "Solo códigos que cambian con el tiempo (totp)").into());
        }
        for (name, value) in address.query_pairs() {
            let number = || value.parse::<usize>().map_err(|_| form.bad(0));
            match &*name {
                "secret" => secret = value.into_owned(),
                "algorithm" => algorithm = value.to_uppercase().replace('-', ""),
                "digits" => digits = number()?.clamp(6, 9),
                "period" => period = number()?.clamp(1, 3600),
                _ => {}
            }
        }
    }
    let key = base32_decode(&secret)?;
    if key.is_empty() {
        return Err(tr("Paste the secret key that the website gave you", "Pega la clave secreta que te dio la web").into());
    }
    let (period, digits) = (period as u64, digits as u32);
    let at = |step| match algorithm.as_str() {
        "SHA1" => code::<Hmac<Sha1>>(&key, step, digits),
        "SHA256" => code::<Hmac<Sha256>>(&key, step, digits),
        "SHA512" => code::<Hmac<Sha512>>(&key, step, digits),
        other => Err(format!("{}: {other}", tr("Not supported", "No se admite"))),
    };
    let mut out = Rows::default();
    out.text(tr("Code", "Código"), at(now / period)?);
    out.text(tr("Changes in", "Cambia en"), format!("{} s", period - now % period))
        .text(tr("Next", "Siguiente"), at(now / period + 1)?);
    Ok(out)
}

fn key_pair(form: &Form) -> Result<Rows, String> {
    fn text(e: impl std::fmt::Display) -> String {
        e.to_string()
    }
    let mut rng = UnwrapErr(SysRng);
    let end = LineEnding::LF;
    let (kind, openssh) = (form.choice(0), form.choice(1) == 1);
    let (pem, data) = match kind {
        0 => {
            let mut seed = [0; 32];
            getrandom::fill(&mut seed).map_err(text)?;
            let key = SigningKey::from_bytes(&seed);
            // Sin la pública dentro: OpenSSL no lee el formato que la lleva.
            let bytes = KeypairBytes { secret_key: key.to_bytes(), public_key: None };
            let public = key.verifying_key().to_public_key_pem(end).map_err(text)?;
            ((bytes.to_pkcs8_pem(end).map_err(text)?, public), KeypairData::from(ssh_key::private::Ed25519Keypair::from(&key)))
        }
        1 => {
            let key = <p256::SecretKey as p256::elliptic_curve::Generate>::generate_from_rng(&mut rng);
            let public = key.public_key();
            let pem = (key.to_pkcs8_pem(end).map_err(text)?, public.to_public_key_pem(end).map_err(text)?);
            (pem, KeypairData::from(EcdsaKeypair::NistP256 { public: public.into(), private: key.into() }))
        }
        size => {
            let key = PrivateKey::new(&mut rng, [2048, 3072, 4096][(size - 2).min(2)]).map_err(text)?;
            let pem = (key.to_pkcs8_pem(end).map_err(text)?, key.to_public_key().to_public_key_pem(end).map_err(text)?);
            (pem, KeypairData::from(RsaKeypair::try_from(&key).map_err(text)?))
        }
    };
    let mut out = Rows::default();
    let (private_name, public_name) =
        (tr("Private key: do not share it", "Clave privada: no la compartas"), tr("Public key", "Clave pública"));
    if openssh {
        let comment: String = form.text(2).chars().filter(|c| !c.is_control()).collect();
        let key = ssh_key::PrivateKey::new(data, comment).map_err(text)?;
        out.text(private_name, key.to_openssh(end).map_err(text)?.as_str());
        out.text(public_name, key.public_key().to_openssh().map_err(text)?);
        out.text(tr("Fingerprint", "Huella"), key.fingerprint(ssh_key::HashAlg::Sha256).to_string());
    } else {
        out.text(private_name, pem.0.as_str()).text(public_name, pem.1);
    }
    Ok(out)
}

pub fn run(form: &Form) -> Result<Answer, String> {
    let set = |text: &str| text.chars().collect::<Vec<char>>();
    let many = |i: usize, one: &dyn Fn() -> Result<String, String>| {
        (0..form.whole(i, 1, 1000)?).map(|_| one()).collect::<Result<Vec<_>, String>>().map(|all| all.join("\n"))
    };
    let (text, note) = match form.op {
        Op::RandomNumber => {
            let whole = |i: usize| {
                form.number(i).ok().filter(|n| n.fract() == 0.0 && n.abs() <= 1e15).map(|n| n as i64).ok_or_else(|| form.bad(i))
            };
            let (a, b) = (whole(0)?, whole(1)?);
            let (low, size) = (a.min(b), (a - b).unsigned_abs() as usize + 1);
            let count = form.whole(2, 1, 1000)?;
            let picks =
                if form.check(3) { distinct(size, count)? } else { (0..count).map(|_| below(size)).collect::<Result<_, _>>()? };
            (picks.iter().map(|n| (low + *n as i64).to_string()).collect::<Vec<_>>().join("\n"), String::new())
        }
        Op::RandomColor => {
            let mut out = Rows::default();
            for _ in 0..form.whole(0, 1, 100)? {
                let n = below(1 << 24)?;
                out.text(&format!("#{n:06X}"), format!("rgb({}, {}, {})", n >> 16, n >> 8 & 255, n & 255));
            }
            return out.done();
        }
        Op::RandomName => {
            const FIRST: [[&str; 24]; 2] = [
                [
                    "Emma", "Liam", "Olivia", "Noah", "Ava", "James", "Grace", "Henry", "Chloe", "Jack", "Lily", "Samuel",
                    "Alice", "Leo", "Ruby", "Oscar", "Hannah", "Theo", "Zoe", "Adam", "Nora", "Max", "Julia", "Owen",
                ],
                [
                    "Sofía",
                    "Mateo",
                    "Valentina",
                    "Diego",
                    "Regina",
                    "Santiago",
                    "Camila",
                    "Emiliano",
                    "Lucía",
                    "Leonardo",
                    "Elena",
                    "Andrés",
                    "Mariana",
                    "Javier",
                    "Paula",
                    "Rodrigo",
                    "Daniela",
                    "Tomás",
                    "Carmen",
                    "Iván",
                    "Julia",
                    "Hugo",
                    "Alma",
                    "Bruno",
                ],
            ];
            const LAST: [[&str; 20]; 2] = [
                [
                    "Smith", "Johnson", "Brown", "Taylor", "Miller", "Wilson", "Moore", "Clark", "Walker", "Hall", "Young",
                    "King", "Wright", "Green", "Baker", "Carter", "Turner", "Parker", "Reed", "Cook",
                ],
                [
                    "García",
                    "Hernández",
                    "López",
                    "Martínez",
                    "Torres",
                    "Ramírez",
                    "Flores",
                    "Rivera",
                    "Gómez",
                    "Díaz",
                    "Cruz",
                    "Morales",
                    "Reyes",
                    "Ortiz",
                    "Castillo",
                    "Vega",
                    "Mendoza",
                    "Rojas",
                    "Navarro",
                    "Salinas",
                ],
            ];
            let language = usize::from(crate::lang::spanish());
            let one = || {
                let last = || below(20).map(|i| LAST[language][i]);
                let first = FIRST[language][below(24)?];
                Ok(if language == 1 { format!("{first} {} {}", last()?, last()?) } else { format!("{first} {}", last()?) })
            };
            (many(0, &one)?, String::new())
        }
        Op::Picker => {
            let options: Vec<&str> = form.lines(0).collect();
            if options.is_empty() {
                return Err(tr("Write the options", "Escribe las opciones").into());
            }
            let picks = distinct(options.len(), form.whole(1, 1, 1000)?)?;
            (picks.into_iter().map(|i| options[i]).collect::<Vec<_>>().join("\n"), String::new())
        }
        Op::Dice => return dice(form.text(0))?.done(),
        Op::Password => {
            let length = form.whole(0, 4, 256)?;
            let sets = [UPPER, LOWER, DIGITS, "!@#$%&*-_=+?"].into_iter().enumerate().filter(|(i, _)| form.check(i + 1));
            let sets: Vec<Vec<char>> =
                sets.map(|(_, set)| set.chars().filter(|c| !form.check(5) || !LOOKALIKES.contains(*c)).collect()).collect();
            if sets.is_empty() {
                return Err(tr("Choose at least one kind of character", "Elige al menos un tipo de carácter").into());
            }
            (many(6, &|| password(&sets, length))?, strength(sets.concat().len(), length))
        }
        Op::Passphrase => {
            let (count, words) = (form.whole(0, 2, 32)?, words(form.choice(2)));
            let one = || {
                let one = |_| {
                    let word = &words[below(words.len())?];
                    Ok(if form.check(3) { word[..1].to_uppercase() + &word[1..] } else { word.clone() })
                };
                // Un separador vacío o un espacio también valen, así que no se recorta.
                (0..count)
                    .map(one)
                    .collect::<Result<Vec<_>, String>>()
                    .map(|words| words.join(form.values.get(1).map_or("-", String::as_str)))
            };
            (many(4, &one)?, strength(words.len(), count))
        }
        Op::Pin => {
            let length = form.whole(0, 3, 64)?;
            (many(1, &|| chars(&set(DIGITS), length))?, String::new())
        }
        Op::RandomString => {
            let letters =
                [format!("{UPPER}{LOWER}{DIGITS}"), format!("{UPPER}{LOWER}"), format!("{LOWER}{DIGITS}"), DIGITS.into()];
            let (length, letters) = (form.whole(0, 1, 10_000)?, set(&letters[form.choice(1).min(3)]));
            (many(2, &|| chars(&letters, length))?, strength(letters.len(), length))
        }
        Op::Secret => {
            let length = form.whole(0, 1, 4096)?;
            let one = || {
                let mut bytes = vec![0; length];
                getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
                Ok(match form.choice(1) {
                    0 => URL_SAFE_NO_PAD.encode(&bytes),
                    1 => hex(&bytes),
                    _ => STANDARD.encode(&bytes),
                })
            };
            (many(2, &one)?, strength(256, length))
        }
        Op::Totp => {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?;
            return totp(form, now.as_secs())?.done();
        }
        Op::KeyPair => return key_pair(form)?.done(),
        _ => unreachable!("no es al azar"),
    };
    Ok(Answer::Text(text, note))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::tests::{go, text};

    #[test]
    fn passwords_follow_the_settings() {
        for bits in 0..32u8 {
            let on = |bit: u8| if bits & (1 << bit) == 0 { "0" } else { "1" };
            let Ok(all) = go(Op::Password, &["12", on(0), on(1), on(2), on(3), on(4), "3"]) else {
                assert_eq!(bits & 15, 0);
                continue;
            };
            for password in all.lines() {
                assert_eq!(password.len(), 12);
                assert_eq!(password.contains(|c: char| c.is_ascii_uppercase()), on(0) == "1");
                assert_eq!(password.contains(|c: char| c.is_ascii_lowercase()), on(1) == "1");
                assert_eq!(password.contains(|c: char| c.is_ascii_digit()), on(2) == "1");
                assert_eq!(password.contains(|c: char| c.is_ascii_punctuation()), on(3) == "1");
                assert!(on(4) == "0" || !password.contains(|c| LOOKALIKES.contains(c)));
            }
            assert_eq!(all.lines().collect::<HashSet<_>>().len(), 3);
        }
    }

    #[test]
    fn word_lists_are_whole() {
        for language in [0, 1] {
            let words = words(language);
            assert_eq!(words.iter().collect::<HashSet<_>>().len(), 2048);
            assert!(words.iter().all(|word| word.len() >= 3 && word.bytes().all(|b| b.is_ascii_lowercase())));
        }
        assert_eq!(go(Op::Passphrase, &["5", " "]).unwrap().split(' ').count(), 5);
    }

    #[test]
    fn random_picks() {
        let mut all = distinct(50, 50).unwrap();
        all.sort_unstable();
        assert_eq!(all, (0..50).collect::<Vec<_>>());
        assert!(distinct(3, 4).is_err());
        let numbers = go(Op::RandomNumber, &["-3", "3", "7", "1"]).unwrap();
        assert_eq!(numbers.lines().map(|n| n.parse::<i64>().unwrap()).collect::<HashSet<_>>(), (-3..=3).collect());
        assert_eq!(go(Op::Picker, &["a\n\nb", "2"]).unwrap().len(), 3);
        for _ in 0..50 {
            let total: i64 =
                go(Op::Dice, &["2d6 - 1"]).unwrap().lines().next().unwrap().rsplit(' ').next().unwrap().parse().unwrap();
            assert!((1..=11).contains(&total));
        }
        assert!(go(Op::Dice, &["7"]).is_err() && go(Op::Dice, &["2d"]).is_err() && go(Op::Dice, &["999d6"]).is_err());
        assert_eq!(go(Op::Secret, &["16", "1"]).unwrap().len(), 32);
    }

    /// Los ejemplos de la norma, RFC 6238.
    #[test]
    fn one_time_codes() {
        let secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        let at = |key: &str, now| {
            let values = [key.into(), "8".into(), "30".into()];
            totp(&Form { op: Op::Totp, values: &values }, now).and_then(|mut rows| rows.done()).map(|answer| text(&answer))
        };
        for (now, code) in [(59, "94287082"), (1111111109, "07081804"), (20000000000, "65353130")] {
            assert!(at(secret, now).unwrap().starts_with(&format!("Code: {code}\n")));
        }
        let long = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA";
        let address = format!("otpauth://totp/x:y?secret={long}&algorithm=SHA256&digits=8&issuer=x");
        assert!(at(&address, 59).unwrap().starts_with("Code: 46119246\n"));
        assert!(at("", 0).is_err() && at("189", 0).is_err() && at("otpauth://hotp/x?secret=AA", 0).is_err());
    }

    #[test]
    fn key_pairs_can_be_read_back() {
        use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey};
        for kind in ["0", "1", "2"] {
            let make = |format: &str| {
                let values = [kind.to_owned(), format.into(), "naica test".into()];
                let Ok(Answer::Rows(rows)) = run(&Form { op: Op::KeyPair, values: &values }) else { panic!("{kind}") };
                rows.into_iter().map(|row| row.1).collect::<Vec<_>>()
            };
            let ssh = make("1");
            let key = ssh_key::PrivateKey::from_openssh(&ssh[0]).unwrap();
            assert_eq!(key.public_key().to_openssh().unwrap(), ssh[1]);
            assert!(ssh[1].ends_with(" naica test"));
            let pem = make("0");
            match kind {
                "0" => {
                    let key = SigningKey::from_pkcs8_pem(&pem[0]).unwrap();
                    assert_eq!(key.verifying_key(), ed25519_dalek::VerifyingKey::from_public_key_pem(&pem[1]).unwrap());
                }
                "1" => assert_eq!(
                    p256::SecretKey::from_pkcs8_pem(&pem[0]).unwrap().public_key(),
                    p256::PublicKey::from_public_key_pem(&pem[1]).unwrap()
                ),
                _ => assert_eq!(
                    PrivateKey::from_pkcs8_pem(&pem[0]).unwrap().to_public_key(),
                    rsa::PublicKey::from_public_key_pem(&pem[1]).unwrap()
                ),
            }
        }
    }
}
