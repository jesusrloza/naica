//! Cifrar con contraseña, en el formato de `age`, y leer, comprobar y firmar JWT.
use crate::forms::{Answer, Form};
use crate::lang::tr;
use crate::tools::{Op, Options};
use age::secrecy::SecretString;
use age::{DecryptError, Decryptor, Encryptor, armor::ArmoredReader, scrypt};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Local, Utc};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Map, Value, json};
use sha2::{Sha256, Sha384, Sha512};
use std::io::{BufReader, Read, Write};
use std::iter;

/// Comprueba la contraseña antes de gastar tiempo en nada. Si se cifra con un error de dedo, no hay forma de volver.
pub fn password(first: &str, again: Option<&str>) -> Result<SecretString, String> {
    if first.is_empty() {
        return Err(tr("Write the password", "Escribe la contraseña").into());
    }
    if again.is_some_and(|again| again != first) {
        return Err(tr("The two passwords are different", "Las dos contraseñas son distintas").into());
    }
    Ok(SecretString::from(first.to_owned()))
}

pub fn for_files(op: Op, o: &Options) -> Result<SecretString, String> {
    password(&o.password, (op == Op::EncryptFile).then_some(&o.again))
}

fn explain(e: DecryptError) -> String {
    match e {
        DecryptError::DecryptionFailed | DecryptError::NoMatchingKeys => {
            tr("Wrong password, or damaged content", "Contraseña incorrecta, o contenido dañado").into()
        }
        DecryptError::InvalidHeader | DecryptError::Io(_) => {
            tr("This was not encrypted with naica or age", "Esto no se cifró con naica ni con age").into()
        }
        other => other.to_string(),
    }
}

/// Lee y escribe por partes: un archivo enorme no llena la memoria.
pub fn encrypt(password: SecretString, mut from: impl Read, to: impl Write) -> Result<(), String> {
    let mut writer = Encryptor::with_user_passphrase(password).wrap_output(to).map_err(|e| e.to_string())?;
    std::io::copy(&mut from, &mut writer).map_err(|e| e.to_string())?;
    writer.finish().and_then(|mut to| to.flush()).map_err(|e| e.to_string())
}

pub fn decrypt(password: SecretString, from: impl Read, mut to: impl Write) -> Result<(), String> {
    let decryptor = Decryptor::new_buffered(ArmoredReader::new(BufReader::new(from))).map_err(explain)?;
    let mut identity = scrypt::Identity::new(password);
    // El límite de `age`. El de la biblioteca depende de lo ocupado que esté el equipo, y a veces rechazaba lo propio.
    identity.set_max_work_factor(22);
    let mut reader = decryptor.decrypt(iter::once(&identity as _)).map_err(explain)?;
    std::io::copy(&mut reader, &mut to).map_err(|e| format!("{}: {e}", tr("Damaged content", "Contenido dañado")))?;
    to.flush().map_err(|e| e.to_string())
}

pub fn run(form: &Form) -> Result<Answer, String> {
    let text = form.values.first().map_or("", String::as_str);
    if text.trim().is_empty() {
        return Err(tr("Write or paste the text", "Escribe o pega el texto").into());
    }
    let out = match form.op {
        Op::EncryptText => {
            let recipient = scrypt::Recipient::new(password(&form.values[1], Some(&form.values[2]))?);
            age::encrypt_and_armor(&recipient, text.as_bytes()).map_err(|e| e.to_string())?
        }
        Op::DecryptText => {
            let mut out = Vec::new();
            decrypt(password(&form.values[1], None)?, text.trim().as_bytes(), &mut out)?;
            String::from_utf8(out).map_err(|_| tr("The result is not text", "El resultado no es texto"))?
        }
        Op::JwtDecode => return jwt_decode(form.text(0), form.text(1)).map(|text| Answer::Text(text, String::new())),
        _ => jwt_sign(form)?,
    };
    Ok(Answer::Text(out, String::new()))
}

fn sign(algorithm: &str, key: &[u8], text: &str) -> Option<Vec<u8>> {
    fn mac<M: Mac + KeyInit>(key: &[u8], text: &str) -> Option<Vec<u8>> {
        let mut mac = <M as KeyInit>::new_from_slice(key).ok()?;
        mac.update(text.as_bytes());
        Some(mac.finalize().into_bytes().to_vec())
    }
    match algorithm {
        "HS256" => mac::<Hmac<Sha256>>(key, text),
        "HS384" => mac::<Hmac<Sha384>>(key, text),
        "HS512" => mac::<Hmac<Sha512>>(key, text),
        _ => None,
    }
}

fn jwt_decode(token: &str, key: &str) -> Result<String, String> {
    let token = token.trim().trim_start_matches("Bearer ").trim();
    let bad = || {
        tr("It is not a JWT: it needs three parts separated by dots", "No es un JWT: necesita tres partes separadas por puntos")
            .to_owned()
    };
    let parts: Vec<&str> = token.split('.').collect();
    let [header, payload, signature] = parts[..] else { return Err(bad()) };
    let read = |part: &str| {
        let bytes = URL_SAFE_NO_PAD.decode(part.trim_end_matches('=')).map_err(|_| bad())?;
        serde_json::from_slice::<Value>(&bytes).map_err(|_| bad())
    };
    let (head, body) = (read(header)?, read(payload)?);
    let pretty = |value: &Value| serde_json::to_string_pretty(value).unwrap_or_default();
    let mut out =
        format!("{}\n{}\n\n{}\n{}\n", tr("Header", "Cabecera"), pretty(&head), tr("Content", "Contenido"), pretty(&body));

    let now = Utc::now().timestamp();
    let names = [("iat", "Issued", "Emitido"), ("nbf", "Valid from", "Válido desde"), ("exp", "Expires", "Caduca")];
    for (name, english, spanish) in names {
        let Some(seconds) = body.get(name).and_then(Value::as_f64) else { continue };
        let Some(date) = DateTime::from_timestamp(seconds as i64, 0) else { continue };
        let state = match name {
            "exp" if seconds as i64 <= now => tr("  (already expired)", "  (ya caducó)"),
            "nbf" if seconds as i64 > now => tr("  (not valid yet)", "  (todavía no vale)"),
            _ => "",
        };
        out += &format!("\n{}: {}{state}", tr(english, spanish), date.with_timezone(&Local).format("%Y-%m-%d %H:%M:%S %:z"));
    }

    let algorithm = head.get("alg").and_then(Value::as_str).unwrap_or("");
    let given = URL_SAFE_NO_PAD.decode(signature.trim_end_matches('=')).unwrap_or_default();
    let state = match sign(algorithm, key.as_bytes(), &format!("{header}.{payload}")) {
        _ if algorithm.eq_ignore_ascii_case("none") => {
            tr("this token has none: anyone can have written it", "este token no lleva: puede haberlo escrito cualquiera")
        }
        None => tr(
            "NOT checked: naica only checks HS256, HS384 and HS512",
            "SIN comprobar: naica solo comprueba HS256, HS384 y HS512",
        ),
        Some(_) if key.is_empty() => tr("NOT checked: write the key", "SIN comprobar: escribe la clave"),
        // La clave es de quien mira el token: aquí no hay a quien ocultarle cuánto tarda la comparación.
        Some(own) if own == given => tr("correct", "correcta"),
        Some(_) => tr("WRONG: other key, or changed content", "INCORRECTA: otra clave, o contenido cambiado"),
    };
    Ok(format!("{out}\n{} {algorithm}: {state}", tr("Signature", "Firma")).trim().into())
}

fn jwt_sign(form: &Form) -> Result<String, String> {
    let mut body: Map<String, Value> = serde_json::from_str(form.text(0))
        .map_err(|e| format!("{}: {e}", tr("The content must be a JSON object", "El contenido debe ser un objeto JSON")))?;
    let key = form.text(1);
    if key.is_empty() {
        return Err(tr("Write the key", "Escribe la clave").into());
    }
    let hours = form.number(3)?;
    if !(0.0..=1e6).contains(&hours) {
        return Err(form.bad(3));
    }
    if hours > 0.0 {
        let now = Utc::now().timestamp();
        body.insert("iat".into(), now.into());
        body.insert("exp".into(), (now + (hours * 3600.0) as i64).into());
    }
    let algorithm = ["HS256", "HS384", "HS512"][form.choice(2).min(2)];
    let part = |value: Value| URL_SAFE_NO_PAD.encode(value.to_string());
    let text = format!("{}.{}", part(json!({"alg": algorithm, "typ": "JWT"})), part(body.into()));
    let signature = sign(algorithm, key.as_bytes(), &text).ok_or("HMAC")?;
    Ok(format!("{text}.{}", URL_SAFE_NO_PAD.encode(signature)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::tests::go;

    #[test]
    fn text_comes_back_only_with_the_password() {
        let closed = go(Op::EncryptText, &[" ñandú\n", "clave", "clave"]).unwrap();
        assert!(closed.starts_with("-----BEGIN AGE ENCRYPTED FILE-----") && !closed.contains("ñandú"));
        assert_eq!(go(Op::DecryptText, &[&closed, "clave"]).unwrap(), " ñandú\n");
        assert!(go(Op::DecryptText, &[&closed, "otra"]).unwrap_err().starts_with("Wrong password"));
        assert!(go(Op::DecryptText, &["hola", "clave"]).unwrap_err().contains("not encrypted"));
        assert!(go(Op::EncryptText, &["a", "clave", "clabe"]).is_err() && go(Op::EncryptText, &["a", "", ""]).is_err());
    }

    /// El ejemplo de jwt.io.
    const TOKEN: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6IkpvaG4gRG9lIiwiaWF0IjoxNTE2MjM5MDIyfQ.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c";

    #[test]
    fn tokens() {
        let out = go(Op::JwtDecode, &[TOKEN, "your-256-bit-secret"]).unwrap();
        assert!(
            out.contains("\"name\": \"John Doe\"") && out.contains("Issued: 2018-01-1") && out.ends_with("HS256: correct"),
            "{out}"
        );
        assert!(go(Op::JwtDecode, &[TOKEN, "otra"]).unwrap().contains("WRONG"));
        assert!(go(Op::JwtDecode, &[TOKEN]).unwrap().contains("NOT checked"));
        assert!(go(Op::JwtDecode, &["a.b"]).is_err() && go(Op::JwtDecode, &["a.b.c"]).is_err());
        for algorithm in ["0", "1", "2"] {
            let token = go(Op::JwtSign, &["{\"a\": 1.10}", "clave", algorithm, "1"]).unwrap();
            let out = go(Op::JwtDecode, &[&token, "clave"]).unwrap();
            assert!(
                out.contains("1.10") && out.contains("Expires") && !out.contains("expired") && out.ends_with(": correct"),
                "{out}"
            );
        }
        assert!(go(Op::JwtSign, &["[1]", "clave"]).is_err());
        let none = format!("{}.{}.", URL_SAFE_NO_PAD.encode("{\"alg\":\"none\"}"), URL_SAFE_NO_PAD.encode("{\"exp\":1}"));
        let out = go(Op::JwtDecode, &[&none, "x"]).unwrap();
        assert!(out.contains("already expired") && out.contains("anyone"), "{out}");
    }
}
