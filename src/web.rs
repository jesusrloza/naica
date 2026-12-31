//! Direcciones web y peticiones HTTP escritas como código. Nada de esto se conecta a ningún sitio.
use crate::lang::tr;
use crate::tools::{Language, Op, Options};
use base64::Engine;
use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};
use serde_json::Value;
use url::Url;

const QUERY: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'&')
    .add(b'+')
    .add(b'<')
    .add(b'=')
    .add(b'>')
    .add(b'?')
    .add(b'`')
    .add(b'\'');

/// Una página con todo dentro. Si el HTML ya es una página entera, el resto va detrás, que los navegadores lo aceptan.
pub fn page(html: &str, css: &str, script: &str) -> String {
    // Dentro de un texto de JavaScript, `</script>` cerraría la etiqueta antes de tiempo.
    let script = regex::Regex::new("(?i)</(script)").expect("está bien escrita").replace_all(script, r"<\/$1");
    let style = if css.trim().is_empty() { String::new() } else { format!("<style>\n{css}\n</style>\n") };
    let script = if script.trim().is_empty() { String::new() } else { format!("<script>\n{script}\n</script>\n") };
    let lower = html.to_lowercase();
    if lower.contains("<html") || lower.contains("<!doctype") {
        return format!("{html}\n{style}{script}");
    }
    let view = r#"<meta name="viewport" content="width=device-width, initial-scale=1">"#;
    format!(
        "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n{view}\n<title>naica</title>\n{style}</head>\n<body>\n{html}\n{script}</body>\n</html>\n"
    )
}

pub fn run(op: Op, text: &str, o: &Options) -> Result<String, String> {
    match op {
        Op::UrlParse => parse(text),
        Op::UrlClean => Ok(clean(text, o.utm_only)),
        Op::QueryBuild => build(text),
        Op::QueryParse => Ok(query(text)),
        Op::UtmBuild => utm(text, o),
        Op::GithubUrl => github(text),
        Op::RequestCode => request(text).map(|request| code(&request, o.language)),
        _ => unreachable!("no es de la web"),
    }
}

fn address(text: &str) -> Result<Url, String> {
    let text = text.trim();
    let whole = if text.contains("://") || text.starts_with("mailto:") { text.into() } else { format!("https://{text}") };
    Url::parse(&whole).map_err(|e| e.to_string())
}

fn decode(text: &str) -> String {
    percent_decode_str(&text.replace('+', " ")).decode_utf8_lossy().into_owned()
}

fn pairs(query: &str) -> Vec<(&str, &str)> {
    query.split('&').filter(|part| !part.is_empty()).map(|part| part.split_once('=').unwrap_or((part, ""))).collect()
}

fn parse(text: &str) -> Result<String, String> {
    let url = address(text)?;
    let mut out = vec![format!("{}: {}", tr("Scheme", "Protocolo"), url.scheme())];
    let mut add = |name: &str, value: Option<String>| {
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            out.push(format!("{name}: {value}"));
        }
    };
    add(tr("User", "Usuario"), Some(url.username().into()));
    add(tr("Password", "Contraseña"), url.password().map(String::from));
    add(tr("Host", "Servidor"), url.host_str().map(String::from));
    add(tr("Port", "Puerto"), url.port_or_known_default().map(|port| port.to_string()));
    add(tr("Path", "Ruta"), Some(percent_decode_str(url.path()).decode_utf8_lossy().into()));
    add(tr("Query", "Consulta"), url.query().map(String::from));
    add(tr("Fragment", "Fragmento"), url.fragment().map(String::from));
    if let Some(query) = url.query() {
        out.push(String::new());
        out.extend(pairs(query).into_iter().map(|(key, value)| format!("  {} = {}", decode(key), decode(value))));
    }
    Ok(out.join("\n"))
}

fn is_tracking(key: &str, only_utm: bool) -> bool {
    const KNOWN: [&str; 32] = [
        "fbclid",
        "gclid",
        "gclsrc",
        "dclid",
        "gbraid",
        "wbraid",
        "msclkid",
        "yclid",
        "ysclid",
        "twclid",
        "ttclid",
        "li_fat_id",
        "igshid",
        "igsh",
        "mc_cid",
        "mc_eid",
        "_hsenc",
        "_hsmi",
        "__hstc",
        "__hssc",
        "__hsfp",
        "hsctatracking",
        "mkt_tok",
        "vero_id",
        "vero_conv",
        "oly_anon_id",
        "oly_enc_id",
        "_openstat",
        "s_cid",
        "srsltid",
        "epik",
        "rb_clickid",
    ];
    let key = key.to_lowercase();
    key.starts_with("utm_") || !only_utm && KNOWN.contains(&key.as_str())
}

/// Sobre el texto, sin volver a escribir la dirección: lo que no se quita queda idéntico.
fn clean(text: &str, only_utm: bool) -> String {
    let one = |line: &str| {
        let (rest, fragment) = line.split_once('#').map_or((line, None), |(rest, fragment)| (rest, Some(fragment)));
        let mut out = match rest.split_once('?') {
            None => rest.to_owned(),
            Some((base, query)) => {
                let kept: Vec<&str> =
                    query.split('&').filter(|part| !is_tracking(part.split('=').next().unwrap_or(""), only_utm)).collect();
                if kept.is_empty() { base.into() } else { format!("{base}?{}", kept.join("&")) }
            }
        };
        if let Some(fragment) = fragment {
            out += &format!("#{fragment}");
        }
        out
    };
    text.lines().map(|line| one(line.trim())).collect::<Vec<_>>().join("\n")
}

fn encode(text: &str) -> String {
    utf8_percent_encode(text, QUERY).to_string()
}

fn build(text: &str) -> Result<String, String> {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty()).peekable();
    // La primera línea puede ser la dirección a la que añadirlos.
    let base = lines.next_if(|line| line.contains("://"));
    let pair = |line: &str| {
        let (key, value) = line
            .split_once(['=', ':'])
            .ok_or_else(|| format!("{}: {line}", tr("Write one name=value per line", "Escribe un nombre=valor por línea")))?;
        Ok(format!("{}={}", encode(key.trim()), encode(value.trim())))
    };
    let query = lines.map(pair).collect::<Result<Vec<_>, String>>()?.join("&");
    Ok(match base {
        Some(base) if query.is_empty() => base.into(),
        Some(base) => append(base, &query),
        None => format!("?{query}"),
    })
}

fn append(url: &str, query: &str) -> String {
    let (rest, fragment) = url.split_once('#').map_or((url, String::new()), |(rest, fragment)| (rest, format!("#{fragment}")));
    let link = if !rest.contains('?') {
        "?"
    } else if rest.ends_with(['?', '&']) {
        ""
    } else {
        "&"
    };
    format!("{rest}{link}{query}{fragment}")
}

fn query(text: &str) -> String {
    let text = text.trim().split('#').next().unwrap_or("");
    let query = text.split_once('?').map_or(text, |(_, query)| query);
    pairs(query).into_iter().map(|(key, value)| format!("{} = {}", decode(key), decode(value))).collect::<Vec<_>>().join("\n")
}

fn utm(text: &str, o: &Options) -> Result<String, String> {
    address(text)?;
    let names = ["utm_source", "utm_medium", "utm_campaign", "utm_term", "utm_content"];
    let query: Vec<String> = names
        .iter()
        .zip(&o.utm)
        .filter(|(_, value)| !value.trim().is_empty())
        .map(|(name, value)| format!("{name}={}", encode(value.trim())))
        .collect();
    let base = clean(text.trim(), true);
    Ok(if query.is_empty() { base } else { append(&base, &query.join("&")) })
}

fn github(text: &str) -> Result<String, String> {
    let bad = || tr("Not a GitHub repository address", "No es la dirección de un repositorio de GitHub").to_owned();
    let text = text.trim().replacen("git@github.com:", "https://github.com/", 1);
    let url = address(&text)?;
    let raw = url.host_str() == Some("raw.githubusercontent.com");
    if !raw && !matches!(url.host_str(), Some("github.com" | "www.github.com")) {
        return Err(bad());
    }
    let mut parts = url.path_segments().ok_or_else(bad)?.filter(|part| !part.is_empty());
    let (Some(owner), Some(name)) = (parts.next(), parts.next()) else { return Err(bad()) };
    let name = name.trim_end_matches(".git");
    let rest: Vec<&str> = parts.collect();
    let base = format!("https://github.com/{owner}/{name}");
    let mut out = vec![format!("{}: {owner}", tr("Owner", "Dueño")), format!("{}: {name}", tr("Repository", "Repositorio"))];
    let place = if raw { rest.split_first().map(|(branch, path)| ("blob", *branch, path)) } else { None };
    let place = place.or_else(|| match rest[..] {
        [kind @ ("blob" | "tree" | "raw" | "blame"), branch, ref path @ ..] => Some((kind, branch, path)),
        _ => None,
    });
    if let Some((kind, branch, path)) = place {
        // shortcut: una rama con `/` en su nombre se corta en la primera; solo GitHub sabe dónde acaba.
        out.push(format!("{}: {branch}", tr("Branch", "Rama")));
        if !path.is_empty() {
            let path = path.join("/");
            out.push(format!("{}: {path}", tr("Path", "Ruta")));
            if kind != "tree" {
                out.push(format!(
                    "{}: https://raw.githubusercontent.com/{owner}/{name}/{branch}/{path}",
                    tr("File only", "Solo el archivo")
                ));
            }
        }
        out.push(format!("ZIP: {base}/archive/refs/heads/{branch}.zip"));
    } else if let [kind @ ("issues" | "pull" | "commit" | "releases"), ref id @ ..] = rest[..] {
        out.push(format!("{kind}: {}", id.join("/")));
    }
    out.push(format!("HTTPS: git clone {base}.git"));
    out.push(format!("SSH: git clone git@github.com:{owner}/{name}.git"));
    Ok(out.join("\n"))
}

#[derive(Debug, Default, PartialEq)]
struct Request {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
}

/// Acepta un comando curl o la petición escrita tal cual: `POST https://…`, cabeceras, línea vacía y cuerpo.
fn request(text: &str) -> Result<Request, String> {
    let text = text.trim();
    let mut request = if text.starts_with("curl") { from_curl(text)? } else { from_text(text)? };
    if !request.url.contains("://") {
        request.url.insert_str(0, "https://");
    }
    address(&request.url)?;
    if request.method.is_empty() {
        request.method = if request.body.is_some() { "POST" } else { "GET" }.into();
    }
    if !request.method.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(format!("{}: {}", tr("Not valid", "No es válido"), request.method));
    }
    Ok(request)
}

fn from_text(text: &str) -> Result<Request, String> {
    let (head, body) = text.split_once("\n\n").map_or((text, None), |(head, body)| (head, Some(body.trim().to_owned())));
    let mut lines = head.lines();
    let first = lines.next().unwrap_or("").trim();
    let (method, url) = match first.split_once(' ') {
        Some((method, url)) => (method.to_uppercase(), url.split(" HTTP/").next().unwrap_or(url).trim().to_owned()),
        None => (String::new(), first.to_owned()),
    };
    let header = |line: &str| {
        let (name, value) =
            line.split_once(':').ok_or_else(|| format!("{}: {line}", tr("Not a header", "No es una cabecera")))?;
        Ok((name.trim().to_owned(), value.trim().to_owned()))
    };
    let headers = lines.filter(|line| !line.trim().is_empty()).map(header).collect::<Result<_, String>>()?;
    Ok(Request { method, url, headers, body: body.filter(|body| !body.is_empty()) })
}

/// Parte un comando como lo haría la terminal.
fn split_shell(text: &str) -> Result<Vec<String>, String> {
    let (mut out, mut word, mut open) = (Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('\n') | None => {}
                Some('\r') => drop(chars.next_if_eq(&'\n')),
                Some(next) => {
                    word.push(next);
                    open = true;
                }
            },
            '\'' | '"' => {
                open = true;
                // `$'…'`, que usan los navegadores al copiar como curl.
                let special = c == '\'' && word.ends_with('$');
                if special {
                    word.pop();
                }
                loop {
                    match chars.next() {
                        None => return Err(tr("A quote is never closed", "Hay una comilla sin cerrar").into()),
                        Some(end) if end == c => break,
                        Some('\\') if special => match chars.next() {
                            Some('n') => word.push('\n'),
                            Some('t') => word.push('\t'),
                            Some('r') => word.push('\r'),
                            Some('u') => {
                                let code: String = chars.by_ref().take(4).collect();
                                word.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
                            }
                            next => word.extend(next),
                        },
                        Some('\\') if c == '"' => match chars.next() {
                            Some('\n') | None => {}
                            Some(next @ ('"' | '\\' | '$' | '`')) => word.push(next),
                            Some(next) => word.extend(['\\', next]),
                        },
                        Some(other) => word.push(other),
                    }
                }
            }
            c if c.is_whitespace() => {
                if open {
                    out.push(std::mem::take(&mut word));
                }
                open = false;
            }
            c => {
                word.push(c);
                open = true;
            }
        }
    }
    if open {
        out.push(word);
    }
    Ok(out)
}

fn from_curl(text: &str) -> Result<Request, String> {
    let mut request = Request::default();
    let (mut data, mut get, mut json): (Vec<String>, _, _) = (Vec::new(), false, false);
    let mut words = split_shell(text)?.into_iter().skip(1);
    while let Some(word) = words.next() {
        // `--opcion=valor` y `-XPOST` llevan el valor pegado.
        let (flag, mut stuck) = match word.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag.to_owned(), Some(value.to_owned())),
            _ if word.starts_with('-')
                && !word.starts_with("--")
                && word.len() > 2
                && word.is_char_boundary(2)
                && "XHdubAeoFm".contains(&word[1..2]) =>
            {
                (word[..2].to_owned(), Some(word[2..].to_owned()))
            }
            _ => (word.clone(), None),
        };
        let mut value = || {
            stuck
                .take()
                .or_else(|| words.next())
                .ok_or_else(|| format!("{flag}: {}", tr("its value is missing", "falta su valor")))
        };
        match flag.as_str() {
            "-X" | "--request" => request.method = value()?.to_uppercase(),
            "--url" => request.url = value()?,
            "-H" | "--header" => {
                let header = value()?;
                if let Some((name, value)) = header.split_once(':') {
                    request.headers.push((name.trim().into(), value.trim().into()));
                }
            }
            "-A" | "--user-agent" => request.headers.push(("User-Agent".into(), value()?)),
            "-e" | "--referer" => request.headers.push(("Referer".into(), value()?)),
            "-b" | "--cookie" => request.headers.push(("Cookie".into(), value()?)),
            "-u" | "--user" => {
                let user = base64::engine::general_purpose::STANDARD.encode(value()?);
                request.headers.push(("Authorization".into(), format!("Basic {user}")));
            }
            "--json" => {
                data.push(value()?);
                json = true;
            }
            "-d" | "--data" | "--data-raw" | "--data-ascii" | "--data-binary" => {
                let value = value()?;
                if value.starts_with('@') && flag != "--data-raw" {
                    return Err(format!(
                        "{}: {value}",
                        tr("Files are not supported; paste their content", "No admite archivos; pega su contenido")
                    ));
                }
                data.push(value);
            }
            "--data-urlencode" => {
                let value = value()?;
                data.push(
                    value.split_once('=').map_or_else(|| encode(&value), |(name, value)| format!("{name}={}", encode(value))),
                );
            }
            "-F" | "--form" => {
                return Err(
                    tr("Forms with files (-F) are not supported yet", "Todavía no admite formularios con archivos (-F)").into()
                );
            }
            "-G" | "--get" => get = true,
            "-I" | "--head" => request.method = "HEAD".into(),
            // Estas llevan un valor que no cambia la petición.
            "-o" | "--output" | "-m" | "--max-time" | "--connect-timeout" | "--retry" | "-x" | "--proxy" | "-w"
            | "--write-out" | "--cacert" => drop(value()?),
            flag if flag.starts_with('-') => {}
            _ => request.url = word,
        }
    }
    if request.url.is_empty() {
        return Err(tr("There is no address", "No hay ninguna dirección").into());
    }
    if get && !data.is_empty() {
        request.url = append(&request.url, &data.join("&"));
        data.clear();
    }
    if !data.is_empty() {
        let kind = if json { "application/json" } else { "application/x-www-form-urlencoded" };
        if !request.headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("content-type")) {
            request.headers.push(("Content-Type".into(), kind.into()));
        }
        request.body = Some(data.join(if json { "" } else { "&" }));
    }
    Ok(request)
}

fn shell(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn code(r: &Request, language: Language) -> String {
    // Una cadena JSON vale también en JavaScript, Python y Go.
    let s = |text: &str| Value::from(text).to_string();
    let lower = r.method.to_lowercase();
    let headers =
        |line: &dyn Fn(&str, &str) -> String| r.headers.iter().map(|(name, value)| line(name, value)).collect::<Vec<_>>();
    match language {
        Language::Curl => {
            let mut parts = vec![format!("curl -X {} {}", r.method, shell(&r.url))];
            parts.extend(headers(&|name, value| format!("-H {}", shell(&format!("{name}: {value}")))));
            parts.extend(r.body.iter().map(|body| format!("--data-raw {}", shell(body))));
            parts.join(" \\\n  ")
        }
        Language::HttPie => {
            let mut parts = vec![format!("http {} {}", r.method, shell(&r.url))];
            parts.extend(headers(&|name, value| shell(&format!("{name}:{value}"))));
            parts.extend(r.body.iter().map(|body| format!("--raw {}", shell(body))));
            parts.join(" \\\n  ")
        }
        Language::Fetch => {
            let mut out = format!("const response = await fetch({}, {{\n  method: {},\n", s(&r.url), s(&r.method));
            if !r.headers.is_empty() {
                out += &format!(
                    "  headers: {{\n{}\n  }},\n",
                    headers(&|name, value| format!("    {}: {},", s(name), s(value))).join("\n")
                );
            }
            if let Some(body) = &r.body {
                out += &format!("  body: {},\n", s(body));
            }
            out + "});\nconst data = await response.text();"
        }
        Language::Axios => {
            let mut out = format!(
                "import axios from \"axios\";\n\nconst {{ data }} = await axios({{\n  method: {},\n  url: {},\n",
                s(&lower),
                s(&r.url)
            );
            if !r.headers.is_empty() {
                out += &format!(
                    "  headers: {{\n{}\n  }},\n",
                    headers(&|name, value| format!("    {}: {},", s(name), s(value))).join("\n")
                );
            }
            if let Some(body) = &r.body {
                out += &format!("  data: {},\n", s(body));
            }
            out + "});"
        }
        Language::Python => {
            let mut out = format!("import requests\n\nresponse = requests.request(\n    {},\n    {},\n", s(&r.method), s(&r.url));
            if !r.headers.is_empty() {
                out += &format!(
                    "    headers={{\n{}\n    }},\n",
                    headers(&|name, value| format!("        {}: {},", s(name), s(value))).join("\n")
                );
            }
            if let Some(body) = &r.body {
                out += &format!("    data={}.encode(),\n", s(body));
            }
            out + ")\nprint(response.text)"
        }
        Language::Go => {
            let body = r.body.as_ref().map_or("nil".into(), |body| format!("strings.NewReader({})", s(body)));
            let strings = if r.body.is_some() { "\n\t\"strings\"" } else { "" };
            let headers = headers(&|name, value| format!("\n\treq.Header.Set({}, {})", s(name), s(value))).concat();
            format!(
                "package main\n\nimport (\n\t\"fmt\"\n\t\"io\"\n\t\"net/http\"{strings}\n)\n\nfunc main() {{\n\treq, err := http.NewRequest({}, {}, {body})\n\t\
                 if err != nil {{\n\t\tpanic(err)\n\t}}{headers}\n\tres, err := http.DefaultClient.Do(req)\n\tif err != nil {{\n\t\tpanic(err)\n\t}}\n\t\
                 defer res.Body.Close()\n\tdata, err := io.ReadAll(res.Body)\n\tif err != nil {{\n\t\tpanic(err)\n\t}}\n\tfmt.Println(string(data))\n}}",
                s(&r.method),
                s(&r.url)
            )
        }
        Language::Php => {
            // Entre comillas simples PHP no busca variables.
            let p = |text: &str| format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"));
            let mut out = format!(
                "<?php\n$curl = curl_init({});\ncurl_setopt_array($curl, [\n    CURLOPT_RETURNTRANSFER => true,\n    CURLOPT_CUSTOMREQUEST => {},\n",
                p(&r.url),
                p(&r.method)
            );
            if !r.headers.is_empty() {
                out += &format!(
                    "    CURLOPT_HTTPHEADER => [\n{}\n    ],\n",
                    headers(&|name, value| format!("        {},", p(&format!("{name}: {value}")))).join("\n")
                );
            }
            if let Some(body) = &r.body {
                out += &format!("    CURLOPT_POSTFIELDS => {},\n", p(body));
            }
            out + "]);\n$response = curl_exec($curl);\ncurl_close($curl);\necho $response;"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_with_everything_inside() {
        let made = page("<p>ñ</p>", "p { color: red }", "alert('</SCRIPT>')");
        assert!(made.starts_with("<!doctype html>") && made.contains("<style>\np { color: red }\n</style>\n</head>"));
        assert!(made.contains(r"alert('<\/SCRIPT>')") && made.contains("<p>ñ</p>"));
        assert!(!page("a", "", " ").contains("<script>"));
        assert_eq!(page("<!DOCTYPE html><p>a", "b", ""), "<!DOCTYPE html><p>a\n<style>\nb\n</style>\n");
    }

    fn go(op: Op, text: &str) -> String {
        run(op, text, &Options::default()).unwrap()
    }

    #[test]
    fn addresses() {
        let out = go(Op::UrlParse, "https://ana:x@a.com:8080/b%20c?q=dos+m%C3%A1s&z#f");
        for line in ["Host: a.com", "Port: 8080", "Path: /b c", "Fragment: f", "  q = dos más", "  z = "] {
            assert!(out.contains(line), "{line}\n{out}");
        }
        let url = "https://a.com/?b=%7E1&utm_source=x&fbclid=y&c#d";
        assert_eq!(go(Op::UrlClean, url), "https://a.com/?b=%7E1&c#d");
        let only = Options { utm_only: true, ..Options::default() };
        assert_eq!(run(Op::UrlClean, url, &only).unwrap(), "https://a.com/?b=%7E1&fbclid=y&c#d");
        assert_eq!(go(Op::UrlClean, "https://a.com/?gclid=1"), "https://a.com/");
        assert_eq!(go(Op::QueryBuild, "https://a.com/?z=1#f\nq=a b&c\nñ: =+"), "https://a.com/?z=1&q=a%20b%26c&%C3%B1=%3D%2B#f");
        assert_eq!(go(Op::QueryParse, "?a=1+2&b=%C3%B1"), "a = 1 2\nb = ñ");
        let o = Options { utm: ["x".into(), "".into(), "fin de año".into(), "".into(), "".into()], ..Default::default() };
        assert_eq!(
            run(Op::UtmBuild, "a.com/?utm_source=viejo", &o).unwrap(),
            "a.com/?utm_source=x&utm_campaign=fin%20de%20a%C3%B1o"
        );
    }

    #[test]
    fn github_addresses() {
        let out = go(Op::GithubUrl, "https://github.com/a/b/blob/main/src/x.rs#L3");
        assert!(
            out.contains("https://raw.githubusercontent.com/a/b/main/src/x.rs") && out.contains("git@github.com:a/b.git"),
            "{out}"
        );
        assert!(go(Op::GithubUrl, "git@github.com:a/b.git").contains("Repository: b\n"));
        assert!(run(Op::GithubUrl, "https://gitlab.com/a/b", &Options::default()).is_err());
    }

    #[test]
    fn curl_goes_and_returns() {
        let text = "curl 'https://a.com/x?y=1' \\\n  -XPUT -H \"X-A: it's\" -u ana:1 --compressed -o f --data-raw $'{\"a\":\"\\u00f1\\'\\n\"}'";
        let request = request(text).unwrap();
        assert_eq!((request.method.as_str(), request.url.as_str()), ("PUT", "https://a.com/x?y=1"));
        assert_eq!(request.body.as_deref(), Some("{\"a\":\"ñ'\n\"}"));
        assert!(request.headers.contains(&("Authorization".into(), "Basic YW5hOjE=".into())));
        assert_eq!(super::request(&code(&request, Language::Curl)).unwrap(), request);
        for language in [Language::Fetch, Language::Axios, Language::Python, Language::Go, Language::Php, Language::HttPie] {
            assert!(code(&request, language).contains("https://a.com/x?y=1"), "{language:?}");
        }
    }

    #[test]
    fn plain_requests() {
        let request = super::request("post a.com/x\nAccept: */*\n\n{}").unwrap();
        assert_eq!(
            (request.method.as_str(), request.url.as_str(), request.body.as_deref()),
            ("POST", "https://a.com/x", Some("{}"))
        );
        assert_eq!(super::request("curl a.com -G -d x=1").unwrap().url, "https://a.com?x=1");
        assert_eq!(super::request("curl a.com -d x=1 -d y=2").unwrap().body.unwrap(), "x=1&y=2");
        for bad in ["curl", "curl 'a", "curl a.com -d @f", "GET a.com\nmala"] {
            assert!(super::request(bad).is_err(), "{bad}");
        }
    }
}
