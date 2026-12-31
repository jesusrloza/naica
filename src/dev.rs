//! Regex, Git, versiones, redes, permisos y tablas de consulta.
use crate::lang::tr;
use crate::tools::{Op, Options};
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, TimeZone};
use regex::{Regex, RegexBuilder};
use semver::{Version, VersionReq};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub fn run(op: Op, text: &str, o: &Options) -> Result<String, String> {
    match op {
        Op::RegexTest => regex_test(text, o),
        Op::RegexEscape => Ok(regex::escape(text)),
        Op::RegexSplit => Ok(pattern(o)?.split(text).collect::<Vec<_>>().join("\n")),
        Op::RegexExtract => {
            let found = pattern(o)?;
            // Con grupos, interesan los grupos.
            let line = |found: regex::Captures| match found.len() {
                1 => found[0].to_owned(),
                n => (1..n).map(|i| found.get(i).map_or("", |group| group.as_str())).collect::<Vec<_>>().join("\t"),
            };
            Ok(found.captures_iter(text).map(line).collect::<Vec<_>>().join("\n"))
        }
        Op::RegexLibrary => Ok(filter(PATTERNS, text)),
        Op::Gitignore => gitignore(text),
        Op::Commit => commit(text, o),
        Op::Branch => branch(text, o),
        Op::SemverCompare => semver_compare(text, o),
        Op::SemverParse => semver_parse(text),
        Op::GitCommands => Ok(filter(GIT, text)),
        Op::Subnet => subnet(text),
        Op::SubnetSplit => subnet_split(text, o),
        Op::RangeToCidr => range_to_cidr(text),
        Op::Ipv6 => ipv6(text),
        Op::IpConvert => ip_convert(text),
        Op::Chmod => chmod(text),
        Op::HttpStatus => Ok(filter(STATUS, text)),
        Op::HttpHeaders => Ok(filter(HEADERS, text)),
        Op::Mime => Ok(filter(MIME, text)),
        Op::AsciiTable => Ok(ascii_table(text)),
        Op::Cron => cron(text, Local::now()),
        Op::UserAgent => Ok(user_agent(text)),
        _ => unreachable!("no es de desarrollo"),
    }
}

fn invalid(text: &str) -> String {
    format!("{}: {}", tr("Not valid", "No es válido"), text.trim())
}

/// Filas de `clave | inglés | español` que contienen lo buscado; sin buscar nada, todas.
fn filter(table: &'static str, query: &str) -> String {
    let query = query.trim().to_lowercase();
    let rows: Vec<(&str, &str)> = table
        .lines()
        .filter(|line| line.to_lowercase().contains(&query))
        .filter_map(|line| {
            // Con dos espacios, porque una regex lleva `|` dentro.
            let mut cells = line.split("  ");
            let (key, english) = (cells.next()?, cells.next()?);
            Some((key, tr(english, cells.next().unwrap_or(english))))
        })
        .collect();
    if rows.is_empty() {
        return tr("Nothing found", "No hay ninguno").into();
    }
    let width = rows.iter().map(|row| row.0.chars().count()).max().unwrap_or(0).min(44);
    rows.iter().map(|(key, about)| format!("{key:<width$}  {about}")).collect::<Vec<_>>().join("\n")
}

fn pattern(o: &Options) -> Result<Regex, String> {
    if o.find.is_empty() {
        return Err(tr("Write the regular expression", "Escribe la expresión regular").into());
    }
    RegexBuilder::new(&o.find).case_insensitive(o.ignore_case).multi_line(true).build().map_err(|e| e.to_string())
}

fn regex_test(text: &str, o: &Options) -> Result<String, String> {
    let regex = pattern(o)?;
    let names: Vec<Option<&str>> = regex.capture_names().collect();
    let mut out = Vec::new();
    let total = regex.find_iter(text).count();
    for (n, found) in regex.captures_iter(text).take(1000).enumerate() {
        let all = found.get_match();
        let before = &text[..all.start()];
        let line = before.matches('\n').count() + 1;
        let column = before.chars().rev().take_while(|c| *c != '\n').count() + 1;
        out.push(format!(
            "{}. {:?}   ({} {line}, {} {column})",
            n + 1,
            all.as_str(),
            tr("line", "línea"),
            tr("column", "columna")
        ));
        for (i, name) in names.iter().enumerate().skip(1) {
            let name = name.map_or(i.to_string(), |name| format!("{i} {name}"));
            out.push(format!("     {name}: {}", found.get(i).map_or("-".into(), |group| format!("{:?}", group.as_str()))));
        }
    }
    out.insert(0, format!("{}: {total}\n", tr("Matches", "Coincidencias")));
    if !o.replace.is_empty() {
        out.push(format!("\n{}:\n{}", tr("After replacing", "Al reemplazar"), regex.replace_all(text, &o.replace)));
    }
    Ok(out.join("\n"))
}

fn gitignore(text: &str) -> Result<String, String> {
    const TEMPLATES: [(&str, &str); 16] = [
        ("node", "node_modules/\ndist/\n*.log\n.env\n.env.*\n!.env.example\ncoverage/\n.npm/\n*.tsbuildinfo"),
        ("nextjs", ".next/\nout/\nnext-env.d.ts\n.vercel/"),
        (
            "python",
            "__pycache__/\n*.py[cod]\n.venv/\nvenv/\nbuild/\ndist/\n*.egg-info/\n.pytest_cache/\n.mypy_cache/\n.ruff_cache/\n.coverage\n.env",
        ),
        ("rust", "/target\n**/*.rs.bk"),
        ("go", "/bin/\n*.exe\n*.test\n*.out\nvendor/\ngo.work"),
        ("java", "*.class\n*.jar\n*.war\ntarget/\n.gradle/\nbuild/\nhs_err_pid*"),
        ("php", "/vendor/\n.env\n.phpunit.result.cache"),
        ("ruby", "*.gem\n/.bundle/\n/vendor/bundle\n/log/*\n/tmp/\n.env"),
        ("dotnet", "[Bb]in/\n[Oo]bj/\n.vs/\n*.user\nTestResults/"),
        ("c", "*.o\n*.a\n*.so\n*.exe\n*.out\nbuild/\nCMakeFiles/\nCMakeCache.txt"),
        ("terraform", ".terraform/\n*.tfstate\n*.tfstate.*\n*.tfvars\ncrash.log"),
        ("vscode", ".vscode/*\n!.vscode/extensions.json\n!.vscode/settings.json"),
        ("jetbrains", ".idea/\n*.iml"),
        ("macos", ".DS_Store\n._*"),
        ("windows", "Thumbs.db\nDesktop.ini\n$RECYCLE.BIN/"),
        ("linux", "*~\n.directory\n.Trash-*"),
    ];
    let known = || format!("{} {}", tr("Available:", "Disponibles:"), TEMPLATES.map(|t| t.0).join(", "));
    let mut out = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || c == ',').filter(|word| !word.is_empty()) {
        let wanted = match word.to_lowercase().trim_matches('.') {
            "js" | "javascript" | "typescript" | "ts" | "npm" | "bun" => "node".into(),
            "next" | "next.js" => "nextjs".into(),
            "py" => "python".into(),
            "c++" | "cpp" | "cmake" => "c".into(),
            "csharp" | "c#" | "net" => "dotnet".into(),
            "mac" => "macos".into(),
            "golang" => "go".into(),
            "intellij" => "jetbrains".into(),
            other => other.to_owned(),
        };
        let (name, lines) = TEMPLATES.iter().find(|t| t.0 == wanted).ok_or_else(|| format!("{}. {}", invalid(word), known()))?;
        let block = format!("# {name}\n{lines}");
        if !out.contains(&block) {
            out.push(block);
        }
    }
    Ok(if out.is_empty() { known() } else { out.join("\n\n") })
}

pub const COMMITS: [&str; 11] = ["feat", "fix", "docs", "style", "refactor", "perf", "test", "build", "ci", "chore", "revert"];

fn commit(text: &str, o: &Options) -> Result<String, String> {
    let (title, body) = text.trim().split_once('\n').unwrap_or((text.trim(), ""));
    let title = title.trim().trim_end_matches('.');
    let scope = if o.scope.trim().is_empty() { String::new() } else { format!("({})", o.scope.trim()) };
    let first = format!("{}{scope}{}: {title}", o.commit, if o.breaking { "!" } else { "" });
    let length = first.chars().count();
    if length > 100 {
        return Err(format!("{}: {length} / 72", tr("The first line is too long", "La primera línea es demasiado larga")));
    }
    let mut out = first;
    let body = body.trim();
    if o.breaking {
        let about = if body.is_empty() { title } else { body };
        out += &format!("\n\nBREAKING CHANGE: {about}");
    } else if !body.is_empty() {
        out += &format!("\n\n{body}");
    }
    Ok(out)
}

fn branch(text: &str, o: &Options) -> Result<String, String> {
    let first = text.lines().find(|line| !line.trim().is_empty()).unwrap_or("");
    // Una clave de tarea como PROJ-123 conserva sus mayúsculas.
    let ticket = Regex::new(r"\b[A-Z][A-Z0-9]+-\d+\b").expect("es fija").find(first).map(|found| found.as_str());
    let rest = ticket.map_or(first.to_owned(), |ticket| first.replacen(ticket, " ", 1));
    let mut slug = crate::text::slug(&rest);
    if slug.len() > 50 {
        let end = slug.floor_char_boundary(50);
        slug.truncate(slug[..end].rfind('-').unwrap_or(end));
    }
    let name: Vec<&str> = ticket.into_iter().chain((!slug.is_empty()).then_some(slug.as_str())).collect();
    if name.is_empty() {
        return Err(tr("Write what the branch is for", "Escribe para qué es la rama").into());
    }
    let kind = match o.commit.as_str() {
        "feat" => "feature",
        other => other,
    };
    Ok(format!("{kind}/{}", name.join("-")))
}

fn version(text: &str) -> Result<Version, String> {
    let clean = text.trim().trim_start_matches(['v', 'V', '=']);
    Version::parse(clean).map_err(|e| format!("{}: {e}", text.trim()))
}

/// Un rango de npm como los que entiende Cargo: `||` da varias opciones, y un número solo es exacto, no `^`.
fn npm_range(range: &str) -> Result<Vec<VersionReq>, String> {
    let one = |part: &str| {
        let part = part.trim();
        let joined = Regex::new(r"([<>=^~]+)\s+").expect("es fija").replace_all(part, "$1").into_owned();
        let text = if let Some((from, to)) = joined.split_once(" - ") {
            format!(">={}, <={}", from.trim(), to.trim())
        } else {
            let term = |term: &str| {
                let term = term.trim_start_matches(['v', ',']).trim_end_matches(',').replace(['x', 'X'], "*");
                let exact = term.starts_with(|c: char| c.is_ascii_digit())
                    && !term.contains('*')
                    && term.split(['-', '+']).next().is_some_and(|t| t.matches('.').count() == 2);
                // `1.2` en npm es `1.2.*`; en Cargo sería `^1.2`.
                let partial = term.starts_with(|c: char| c.is_ascii_digit()) && !exact && !term.contains('*');
                match (exact, partial) {
                    (true, _) => format!("={term}"),
                    (_, true) => format!("{term}.*"),
                    _ => term,
                }
            };
            joined.split_whitespace().map(term).collect::<Vec<_>>().join(", ")
        };
        VersionReq::parse(if text.is_empty() { "*" } else { &text }).map_err(|e| format!("{part}: {e}"))
    };
    range.split("||").map(one).collect()
}

fn semver_compare(text: &str, o: &Options) -> Result<String, String> {
    let words = text.split(|c: char| c.is_whitespace() || c == ',').filter(|word| !word.is_empty());
    let mut versions = words.map(version).collect::<Result<Vec<_>, _>>()?;
    versions.sort();
    let range = if o.query.trim().is_empty() { None } else { Some(npm_range(&o.query)?) };
    let Some(last) = versions.last().cloned() else { return Ok(String::new()) };
    let mut out = vec![tr("From lowest to highest:", "De menor a mayor:").to_owned()];
    for version in &versions {
        let state = range.as_ref().map_or("", |range| {
            if range.iter().any(|range| range.matches(version)) {
                tr("   in the range", "   en el rango")
            } else {
                tr("   out", "   fuera")
            }
        });
        out.push(format!("  {version}{state}"));
    }
    let (major, minor, patch) = (last.major, last.minor, last.patch);
    out.push(format!("\n{} {last}:", tr("After", "Después de")));
    // Terminar una versión previa no sube el número: 1.0.0-rc.1 pasa a 1.0.0.
    let next = if last.pre.is_empty() { patch.saturating_add(1) } else { patch };
    out.push(format!("  patch  {major}.{minor}.{next}"));
    out.push(format!("  minor  {major}.{}.0", minor.saturating_add(1)));
    out.push(format!("  major  {}.0.0", major.saturating_add(1)));
    Ok(out.join("\n"))
}

fn semver_parse(text: &str) -> Result<String, String> {
    let one = |line: &str| {
        let v = version(line)?;
        let or = |text: &str| if text.is_empty() { "-".to_owned() } else { text.into() };
        Ok(format!(
            "{v}\n  major: {}\n  minor: {}\n  patch: {}\n  pre-release: {}\n  build: {}",
            v.major,
            v.minor,
            v.patch,
            or(&v.pre),
            or(&v.build)
        ))
    };
    Ok(text.lines().filter(|line| !line.trim().is_empty()).map(one).collect::<Result<Vec<_>, String>>()?.join("\n\n"))
}

/// `10.0.0.5/24`, o con la máscara escrita: `10.0.0.5 255.255.255.0`.
fn network(text: &str) -> Result<(Ipv4Addr, u32), String> {
    let text = text.trim();
    let (ip, prefix) = text.split_once(['/', ' ']).unwrap_or((text, "32"));
    let ip: Ipv4Addr = ip.trim().parse().map_err(|_| invalid(text))?;
    let prefix = prefix.trim();
    let prefix = match prefix.parse::<Ipv4Addr>() {
        Ok(mask) if u32::from(mask).leading_ones() + u32::from(mask).trailing_zeros() == 32 => u32::from(mask).leading_ones(),
        Ok(_) => return Err(invalid(prefix)),
        Err(_) => prefix.parse().ok().filter(|n| *n <= 32).ok_or_else(|| invalid(text))?,
    };
    Ok((ip, prefix))
}

fn mask(prefix: u32) -> u32 {
    u32::MAX.checked_shl(32 - prefix).unwrap_or(0)
}

fn subnet(text: &str) -> Result<String, String> {
    let (ip, prefix) = network(text)?;
    let mask = mask(prefix);
    let first = u32::from(ip) & mask;
    let last = first | !mask;
    let total = u64::from(last - first) + 1;
    // En /31 y /32 no se reservan la primera y la última.
    let (from, to, hosts) = if prefix >= 31 { (first, last, total) } else { (first + 1, last - 1, total - 2) };
    let show = Ipv4Addr::from;
    let kind = if ip.is_private() {
        tr("private", "privada")
    } else if ip.is_loopback() {
        tr("this computer", "este equipo")
    } else if ip.is_link_local() {
        tr("link-local", "de enlace local")
    } else if ip.is_multicast() {
        tr("multicast", "multidifusión")
    } else {
        tr("public", "pública")
    };
    let rows = [
        (tr("Network", "Red"), format!("{}/{prefix}", show(first))),
        (tr("Mask", "Máscara"), show(mask).to_string()),
        (tr("Inverse mask", "Máscara inversa"), show(!mask).to_string()),
        (tr("Broadcast", "Difusión"), show(last).to_string()),
        (tr("Hosts", "Equipos"), format!("{} - {}", show(from), show(to))),
        (tr("How many", "Cuántos"), hosts.to_string()),
        (tr("Address", "Dirección"), format!("{ip} ({kind})")),
    ];
    Ok(rows.map(|(name, value)| format!("{name}: {value}")).join("\n"))
}

fn subnet_split(text: &str, o: &Options) -> Result<String, String> {
    let (ip, prefix) = network(text)?;
    if o.prefix < prefix {
        return Err(format!("{} /{prefix}", tr("Choose a number not lower than", "Elige un número no menor que")));
    }
    let count = 1u64 << (o.prefix - prefix);
    let size = 1u64 << (32 - o.prefix);
    let first = u64::from(u32::from(ip) & mask(prefix));
    let shown = count.min(4096);
    let line = |n: u64| {
        let from = first + n * size;
        format!(
            "{}/{}   {} - {}",
            Ipv4Addr::from(from as u32),
            o.prefix,
            Ipv4Addr::from(from as u32),
            Ipv4Addr::from((from + size - 1) as u32)
        )
    };
    let mut out =
        vec![format!("{count} {} · {size} {}\n", tr("networks", "redes"), tr("addresses each", "direcciones cada una"))];
    out.extend((0..shown).map(line));
    if shown < count {
        out.push(format!("… {}", tr("(only the first 4096)", "(solo las primeras 4096)")));
    }
    Ok(out.join("\n"))
}

fn range_to_cidr(text: &str) -> Result<String, String> {
    let ends: Vec<&str> = text.split(|c: char| c == '-' || c.is_whitespace()).filter(|part| !part.is_empty()).collect();
    let [from, to] = ends[..] else {
        return Err(tr("Write two addresses: 10.0.0.1 - 10.0.0.9", "Escribe dos direcciones: 10.0.0.1 - 10.0.0.9").into());
    };
    let parse = |text: &str| text.parse::<Ipv4Addr>().map(|ip| u64::from(u32::from(ip))).map_err(|_| invalid(text));
    let (mut from, to) = (parse(from)?, parse(to)?);
    if from > to {
        return Err(tr("The first one must be the lowest", "La primera debe ser la menor").into());
    }
    let mut out = Vec::new();
    while from <= to {
        // El bloque más grande que empieza justo aquí y no se pasa.
        let aligned = if from == 0 { 32 } else { from.trailing_zeros().min(32) };
        let bits = aligned.min((to - from + 1).ilog2());
        out.push(format!("{}/{}", Ipv4Addr::from(from as u32), 32 - bits));
        from += 1 << bits;
    }
    Ok(out.join("\n"))
}

fn ipv6(text: &str) -> Result<String, String> {
    let (ip, prefix) = text.trim().split_once('/').unwrap_or((text.trim(), "128"));
    let ip: Ipv6Addr = ip.trim().parse().map_err(|_| invalid(text))?;
    let prefix: u32 = prefix.trim().parse().ok().filter(|n| *n <= 128).ok_or_else(|| invalid(text))?;
    let mask = u128::MAX.checked_shl(128 - prefix).unwrap_or(0);
    let (first, last) = (ip.to_bits() & mask, ip.to_bits() | !mask);
    let first_part = ip.segments()[0];
    let kind = match ip {
        ip if ip.is_loopback() => tr("this computer", "este equipo"),
        ip if ip.is_unspecified() => tr("unspecified", "sin especificar"),
        ip if ip.is_multicast() => tr("multicast", "multidifusión"),
        ip if ip.to_ipv4_mapped().is_some() => tr("IPv4 inside IPv6", "IPv4 dentro de IPv6"),
        _ if first_part & 0xffc0 == 0xfe80 => tr("link-local", "de enlace local"),
        _ if first_part & 0xfe00 == 0xfc00 => tr("private", "privada"),
        _ if first_part == 0x2001 && ip.segments()[1] == 0xdb8 => tr("for documentation", "para documentación"),
        _ if first_part & 0xe000 == 0x2000 => tr("public", "pública"),
        _ => tr("reserved", "reservada"),
    };
    let full = ip.segments().map(|part| format!("{part:04x}")).join(":");
    let count = if prefix == 0 { "2^128".into() } else { (1u128 << (128 - prefix)).to_string() };
    let rows = [
        (tr("Short", "Corta"), ip.to_string()),
        (tr("Full", "Completa"), full),
        (tr("Network", "Red"), format!("{}/{prefix}", Ipv6Addr::from(first))),
        (tr("Last", "Última"), Ipv6Addr::from(last).to_string()),
        (tr("Addresses", "Direcciones"), count),
        (tr("Kind", "Tipo"), kind.into()),
    ];
    Ok(rows.map(|(name, value)| format!("{name}: {value}")).join("\n"))
}

fn ip_convert(text: &str) -> Result<String, String> {
    let text = text.trim();
    let number = || {
        let (digits, base) = text.strip_prefix("0x").map_or((text, 10), |digits| (digits, 16));
        u32::from_str_radix(digits, base).ok().map(Ipv4Addr::from)
    };
    let ip = match text.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip,
        Ok(IpAddr::V6(ip)) => ip.to_ipv4_mapped().ok_or_else(|| invalid(text))?,
        Err(_) => number().ok_or_else(|| invalid(text))?,
    };
    let value = u32::from(ip);
    let binary = ip.octets().map(|part| format!("{part:08b}")).join(".");
    Ok(format!(
        "IPv4: {ip}\n{}: {value}\nHexadecimal: 0x{value:08X}\n{}: {binary}\nIPv6: {}",
        tr("Integer", "Entero"),
        tr("Binary", "Binario"),
        ip.to_ipv6_mapped()
    ))
}

/// `755`, `rwxr-xr-x` o `u=rwx,go=rx`.
fn chmod(text: &str) -> Result<String, String> {
    let text = text.trim();
    let bad = || invalid(text);
    // `ls -l` pone delante el tipo de archivo.
    let letters = if text.len() == 10 && text.is_ascii() { &text[1..] } else { text };
    let mode = if text.len() <= 4 && !text.is_empty() && text.chars().all(|c| c.is_digit(8)) {
        u32::from_str_radix(text, 8).map_err(|_| bad())?
    } else if letters.len() == 9 && letters.chars().all(|c| "rwxsStT-".contains(c)) {
        let mut mode = 0;
        for (i, c) in letters.chars().enumerate() {
            let bit = 1 << (8 - i);
            let special = 1 << (11 - i / 3);
            mode |= match (c, i % 3, i / 3) {
                ('-', ..) => 0,
                ('r', 0, _) | ('w', 1, _) | ('x', 2, _) => bit,
                ('s', 2, 0 | 1) | ('t', 2, 2) => bit | special,
                ('S', 2, 0 | 1) | ('T', 2, 2) => special,
                _ => return Err(bad()),
            };
        }
        mode
    } else {
        let mut mode = 0;
        for part in text.split(',') {
            let (who, what) = part.trim().split_once('=').ok_or_else(bad)?;
            let bits = what
                .chars()
                .try_fold(0, |bits, c| {
                    Some(
                        bits | match c {
                            'r' => 4,
                            'w' => 2,
                            'x' => 1,
                            _ => return None,
                        },
                    )
                })
                .ok_or_else(bad)?;
            let who = if who.is_empty() || who == "a" { "ugo" } else { who };
            for c in who.chars() {
                let shift = match c {
                    'u' => 6,
                    'g' => 3,
                    'o' => 0,
                    _ => return Err(bad()),
                };
                mode = mode & !(7 << shift) | bits << shift;
            }
        }
        mode
    };
    let three = |shift: u32, special: u32, on: char| {
        let bits = mode >> shift & 7;
        let last = match (bits & 1 > 0, mode & special > 0) {
            (true, true) => on,
            (false, true) => on.to_ascii_uppercase(),
            (true, false) => 'x',
            (false, false) => '-',
        };
        [if bits & 4 > 0 { 'r' } else { '-' }, if bits & 2 > 0 { 'w' } else { '-' }, last].iter().collect::<String>()
    };
    let (user, group, other) = (three(6, 0o4000, 's'), three(3, 0o2000, 's'), three(0, 0o1000, 't'));
    let mut out = vec![format!("chmod {mode:03o}"), format!("{user}{group}{other}"), String::new()];
    for (who, shift) in [(tr("Owner", "Dueño"), 6), (tr("Group", "Grupo"), 3), (tr("Others", "Los demás"), 0)] {
        let bits = mode >> shift & 7;
        let can: Vec<&str> = [(4, tr("read", "leer")), (2, tr("write", "escribir")), (1, tr("run", "ejecutar"))]
            .iter()
            .filter(|(bit, _)| bits & bit > 0)
            .map(|row| row.1)
            .collect();
        out.push(format!("{who}: {}", if can.is_empty() { tr("nothing", "nada").into() } else { can.join(", ") }));
    }
    out.push(format!(
        "\numask {:03o} {}",
        !mode & 0o777,
        tr("gives these permissions to new folders", "da estos permisos a las carpetas nuevas")
    ));
    if mode & 0o002 > 0 {
        out.push(tr("Careful: anyone can change it.", "Cuidado: cualquiera puede cambiarlo.").into());
    }
    Ok(out.join("\n"))
}

fn ascii_table(query: &str) -> String {
    const CONTROL: &str = "NUL SOH STX ETX EOT ENQ ACK BEL BS TAB LF VT FF CR SO SI DLE DC1 DC2 DC3 DC4 NAK SYN ETB CAN EM SUB ESC FS GS RS US SPACE";
    let names: Vec<&str> = CONTROL.split(' ').collect();
    let query = query.trim();
    let mut out = vec![format!("{:<7}{:<5}{:<5}{:<5}{}", tr("Char", "Letra"), "Dec", "Hex", "Oct", tr("Binary", "Binario"))];
    for code in 0u8..128 {
        let name = names
            .get(usize::from(code))
            .map_or_else(|| if code == 127 { "DEL".into() } else { (code as char).to_string() }, |name| (*name).to_owned());
        let hex = format!("{code:02X}");
        if query.is_empty()
            || name == query
            || code.to_string() == query
            || hex.eq_ignore_ascii_case(query)
            || name.len() > 1 && name.eq_ignore_ascii_case(query)
        {
            out.push(format!("{name:<7}{code:<5}{hex:<5}{code:<5o}{code:08b}"));
        }
    }
    out.join("\n")
}

/// Los valores que admite un campo de cron.
fn cron_field(text: &str, low: u32, high: u32, names: &str) -> Result<Vec<bool>, String> {
    let bad = || invalid(text);
    let mut on = vec![false; high as usize + 1];
    let value = |text: &str| {
        let by_name =
            names.split(' ').position(|name| !name.is_empty() && name.eq_ignore_ascii_case(text)).map(|i| i as u32 + low);
        by_name.or_else(|| text.parse().ok()).filter(|n| (low..=high).contains(n)).ok_or_else(bad)
    };
    for part in text.split(',') {
        let (range, step) = part.split_once('/').map_or((part, None), |(range, step)| (range, Some(step)));
        let every = step.map_or(Ok(1), |step| step.parse::<usize>().ok().filter(|n| *n > 0).ok_or_else(bad))?;
        let (from, to) = match range.split_once('-') {
            _ if range == "*" => (low, high),
            Some((from, to)) => (value(from)?, value(to)?),
            // `5/10` es desde el 5 hasta el final.
            None => (value(range)?, if step.is_some() { high } else { value(range)? }),
        };
        if from > to {
            return Err(bad());
        }
        (from..=to).step_by(every).for_each(|n| on[n as usize] = true);
    }
    Ok(on)
}

fn cron(text: &str, now: DateTime<Local>) -> Result<String, String> {
    let text = text.trim();
    let expanded = match text.to_lowercase().as_str() {
        "@yearly" | "@annually" => "0 0 1 1 *",
        "@monthly" => "0 0 1 * *",
        "@weekly" => "0 0 * * 0",
        "@daily" | "@midnight" => "0 0 * * *",
        "@hourly" => "0 * * * *",
        _ => text,
    };
    let fields: Vec<&str> = expanded.split_whitespace().collect();
    let [minute, hour, day, month, weekday] = fields[..] else {
        return Err(tr(
            "It needs 5 fields: minute hour day month weekday",
            "Necesita 5 campos: minuto hora día mes día-de-la-semana",
        )
        .into());
    };
    let minutes = cron_field(minute, 0, 59, "")?;
    let hours = cron_field(hour, 0, 23, "")?;
    let days = cron_field(day, 1, 31, "")?;
    let months = cron_field(month, 1, 12, "JAN FEB MAR APR MAY JUN JUL AUG SEP OCT NOV DEC")?;
    let mut weekdays = cron_field(weekday, 0, 7, "SUN MON TUE WED THU FRI SAT")?;
    weekdays[0] |= weekdays[7];
    let matches_day = |date: NaiveDate| {
        let (by_day, by_week) = (days[date.day() as usize], weekdays[date.weekday().num_days_from_sunday() as usize]);
        // Rareza de cron: si se limitan los dos, basta con que se cumpla uno.
        let ok = if day.starts_with('*') || weekday.starts_with('*') { by_day && by_week } else { by_day || by_week };
        ok && months[date.month() as usize]
    };
    let list = |on: &[bool], text: &str, names: &[&str]| {
        if text == "*" {
            return tr("every", "todos").to_owned();
        }
        let name = |i: usize| names.get(i).map_or(i.to_string(), |name| (*name).into());
        on.iter().enumerate().filter(|(_, on)| **on).map(|(i, _)| name(i)).collect::<Vec<_>>().join(", ")
    };
    let week =
        tr("Sunday Monday Tuesday Wednesday Thursday Friday Saturday", "domingo lunes martes miércoles jueves viernes sábado");
    let week: Vec<&str> = week.split(' ').collect();
    let year = tr(
        "- January February March April May June July August September October November December",
        "- enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre",
    );
    let year: Vec<&str> = year.split(' ').collect();
    let mut out = vec![
        format!("{}: {}", tr("Minutes", "Minutos"), list(&minutes, minute, &[])),
        format!("{}: {}", tr("Hours", "Horas"), list(&hours, hour, &[])),
        format!("{}: {}", tr("Days of the month", "Días del mes"), list(&days, day, &[])),
        format!("{}: {}", tr("Months", "Meses"), list(&months, month, &year)),
        format!("{}: {}", tr("Days of the week", "Días de la semana"), list(&weekdays[..7], weekday, &week)),
    ];
    if !day.starts_with('*') && !weekday.starts_with('*') {
        out.push(
            tr(
                "It runs if either the day of the month or the day of the week matches.",
                "Se ejecuta si coincide el día del mes o el de la semana.",
            )
            .into(),
        );
    }
    out.push(format!("\n{}:", tr("Next runs, in your time zone", "Próximas ejecuciones, en tu zona horaria")));
    let mut found = 0;
    // El 29 de febrero puede tardar ocho años.
    'search: for ahead in 0..366 * 9 {
        let Some(date) = now.date_naive().checked_add_days(Days::new(ahead)).filter(|date| matches_day(*date)) else { continue };
        for (hour, minute) in (0..24)
            .filter(|h| hours[*h as usize])
            .flat_map(|h| (0..60).map(move |m| (h, m)))
            .filter(|(_, m)| minutes[*m as usize])
        {
            // Una hora que se salta por el cambio de horario no existe.
            let Some(at) = date.and_hms_opt(hour, minute, 0).and_then(|at| Local.from_local_datetime(&at).earliest()) else {
                continue;
            };
            if at > now {
                out.push(format!("  {} {}", week[at.weekday().num_days_from_sunday() as usize], at.format("%Y-%m-%d %H:%M")));
                found += 1;
                if found == 5 {
                    break 'search;
                }
            }
        }
    }
    if found == 0 {
        out.push(format!("  {}", tr("never", "nunca")));
    }
    Ok(out.join("\n"))
}

fn user_agent(text: &str) -> String {
    let after = |mark: &str| {
        let rest = &text[text.find(mark)? + mark.len()..];
        let version: String = rest.chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '_')).collect();
        Some(version.replace('_', "."))
    };
    // En este orden: casi todos dicen ser también Chrome o Safari.
    let browsers = [
        ("Edg/", "Edge"),
        ("EdgA/", "Edge"),
        ("OPR/", "Opera"),
        ("Vivaldi/", "Vivaldi"),
        ("SamsungBrowser/", "Samsung Internet"),
        ("Firefox/", "Firefox"),
        ("FxiOS/", "Firefox"),
        ("CriOS/", "Chrome"),
        ("Chrome/", "Chrome"),
        ("Version/", "Safari"),
        ("curl/", "curl"),
    ];
    let browser = browsers.iter().find_map(|(mark, name)| Some(format!("{name} {}", after(mark)?)));
    let engine = if text.contains("Gecko/") && text.contains("Firefox/") {
        "Gecko"
    } else if text.contains("Chrome/") {
        "Blink"
    } else if text.contains("AppleWebKit/") {
        "WebKit"
    } else {
        "-"
    };
    let system = if let Some(version) = after("Android ") {
        format!("Android {version}")
    } else if let Some(version) = after("iPhone OS ").or_else(|| after("CPU OS ")) {
        format!("iOS {version}")
    } else if let Some(version) = after("Windows NT ") {
        // Windows 11 también dice 10.0.
        if version == "10.0" { "Windows 10 / 11".into() } else { format!("Windows NT {version}") }
    } else if let Some(version) = after("Mac OS X ") {
        format!("macOS {version}")
    } else if text.contains("CrOS") {
        "ChromeOS".into()
    } else if text.contains("Linux") {
        "Linux".into()
    } else {
        "-".into()
    };
    let lower = text.to_lowercase();
    let device = if ["bot", "crawler", "spider", "slurp"].iter().any(|word| lower.contains(word)) {
        tr("bot", "bot")
    } else if text.contains("iPad") || text.contains("Android") && !text.contains("Mobile") {
        tr("tablet", "tableta")
    } else if text.contains("Mobile") || text.contains("iPhone") {
        tr("phone", "teléfono")
    } else {
        tr("computer", "computadora")
    };
    format!(
        "{}: {}\n{}: {engine}\n{}: {system}\n{}: {device}",
        tr("Browser", "Navegador"),
        browser.unwrap_or("-".into()),
        tr("Engine", "Motor"),
        tr("System", "Sistema"),
        tr("Device", "Dispositivo")
    )
}

const PATTERNS: &str = r#"[\w.%+-]+@[\w-]+(\.[\w-]+)*\.[A-Za-z]{2,}  Email  Correo
https?://[^\s<>"]+  Web address  Dirección web
\b(\d{1,3}\.){3}\d{1,3}\b  IPv4 address (does not check the 255 limit)  Dirección IPv4 (no comprueba el límite de 255)
\b\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])\b  Date, year-month-day  Fecha, año-mes-día
\b(0[1-9]|[12]\d|3[01])/(0[1-9]|1[0-2])/\d{4}\b  Date, day/month/year  Fecha, día/mes/año
\b([01]?\d|2[0-3]):[0-5]\d(:[0-5]\d)?\b  Time, 24 hours  Hora, de 24 horas
\+?\d[\d ()-]{7,}\d  Phone number  Teléfono
#([0-9A-Fa-f]{3}){1,2}\b  HEX color  Color HEX
[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}  UUID  UUID
^[a-z0-9]+(-[a-z0-9]+)*$  URL slug  Slug para URL
-?\d+(\.\d+)?  Number  Número
^\s*$  Empty line  Línea vacía
[ \t]+$  Spaces at the end of the line  Espacios al final de la línea
<[^>]+>  HTML tag  Etiqueta HTML
"([^"\\]|\\.)*"  Text in quotes  Texto entre comillas
\bv?\d+\.\d+\.\d+(-[\w.]+)?\b  Version number  Número de versión
[\u{1F300}-\u{1FAFF}]  Emoji  Emoji
\p{Lu}\w*  Word that starts with a capital letter  Palabra que empieza con mayúscula
\b[A-Z&Ñ]{3,4}\d{6}[A-Z\d]{3}\b  Mexican tax ID (RFC)  RFC de México
\b[A-Z]{4}\d{6}[HMX][A-Z]{5}[A-Z\d]\d\b  Mexican population ID (CURP)  CURP de México"#;

const GIT: &str = "git status  See what has changed  Ver qué ha cambiado
git add -p  Choose what to include, piece by piece  Elegir qué incluir, trozo a trozo
git commit -m \"...\"  Save what was added  Guardar lo añadido
git log --oneline --graph --all  History as a graph  Historial como gráfico
git diff  Changes not added yet  Cambios sin añadir
git diff --staged  Changes already added  Cambios ya añadidos
git show <commit>  See one commit  Ver un commit
git blame <file>  Who changed each line  Quién cambió cada línea
git switch <branch>  Go to a branch  Ir a una rama
git switch -c <branch>  Create a branch and go to it  Crear una rama e ir a ella
git branch -d <branch>  Delete a merged branch  Borrar una rama ya unida
git merge <branch>  Bring in another branch  Traer otra rama
git merge --abort  Undo: leave a merge with conflicts  Deshacer: salir de una unión con conflictos
git rebase <branch>  Put your commits on top of another branch  Poner tus commits encima de otra rama
git cherry-pick <commit>  Bring in a single commit  Traer un solo commit
git fetch  Download without touching your files  Descargar sin tocar tus archivos
git pull  Download and merge  Descargar y unir
git push -u origin <branch>  Upload a branch for the first time  Subir una rama por primera vez
git push --force-with-lease  Replace the remote branch, unless someone else pushed  Sustituir la rama remota, salvo que otro haya subido algo
git stash  Set changes aside  Apartar los cambios
git stash pop  Bring them back  Recuperarlos
git tag -a v1.0.0 -m \"...\"  Mark a version  Marcar una versión
git restore <file>  Undo: lose the changes in a file  Deshacer: perder los cambios de un archivo
git restore --staged <file>  Undo: take out of the next commit  Deshacer: sacar del próximo commit
git commit --amend  Undo: redo the last commit  Deshacer: rehacer el último commit
git reset --soft HEAD~1  Undo: last commit, keeping the changes  Deshacer: último commit, conservando los cambios
git reset --hard HEAD~1  Undo: last commit, losing the changes  Deshacer: último commit, perdiendo los cambios
git revert <commit>  Undo: a published commit, with a new one  Deshacer: un commit publicado, con otro nuevo
git reflog  Find commits that seem lost  Encontrar commits que parecen perdidos
git clean -nd  See which untracked files would be deleted  Ver qué archivos sin seguimiento se borrarían
git bisect start  Find which commit broke something  Buscar qué commit rompió algo";

const STATUS: &str = "100 Continue  Keep sending the request  Sigue enviando la petición
101 Switching Protocols  Changes protocol, for example to WebSocket  Cambia de protocolo, por ejemplo a WebSocket
103 Early Hints  Things to load while the answer arrives  Qué ir cargando mientras llega la respuesta
200 OK  It worked  Funcionó
201 Created  Something new was created  Se creó algo nuevo
202 Accepted  Accepted, it will be done later  Aceptado, se hará después
204 No Content  It worked and there is nothing to return  Funcionó y no hay nada que devolver
206 Partial Content  Only the part that was asked for  Solo la parte pedida
301 Moved Permanently  Moved forever  Movido para siempre
302 Found  Moved for now  Movido por ahora
303 See Other  Look at another address with GET  Mira otra dirección con GET
304 Not Modified  Your copy is still valid  Tu copia sigue siendo válida
307 Temporary Redirect  Moved for now; repeat with the same method  Movido por ahora; repite con el mismo método
308 Permanent Redirect  Moved forever; repeat with the same method  Movido para siempre; repite con el mismo método
400 Bad Request  The request is badly written  La petición está mal escrita
401 Unauthorized  You need to sign in  Hay que identificarse
402 Payment Required  Payment is needed  Hace falta pagar
403 Forbidden  You are not allowed  No tienes permiso
404 Not Found  It does not exist  No existe
405 Method Not Allowed  That method does not work here  Ese método no vale aquí
406 Not Acceptable  Not available in the format you ask for  No existe en el formato que pides
408 Request Timeout  You took too long  Tardaste demasiado
409 Conflict  It clashes with the current state  Choca con el estado actual
410 Gone  It existed and was removed  Existió y se quitó
411 Length Required  Content-Length is missing  Falta Content-Length
412 Precondition Failed  A condition of the request is not met  No se cumple una condición de la petición
413 Content Too Large  Too large  Demasiado grande
414 URI Too Long  The address is too long  La dirección es demasiado larga
415 Unsupported Media Type  Content type not accepted  Tipo de contenido no admitido
416 Range Not Satisfiable  That part does not exist  Esa parte no existe
418 I'm a teapot  An April Fools' joke  Una broma del día de los inocentes
421 Misdirected Request  That server does not handle it  Ese servidor no la atiende
422 Unprocessable Content  Well written, but the data is not valid  Bien escrita, pero los datos no valen
425 Too Early  Too soon, it could be repeated  Demasiado pronto, podría repetirse
426 Upgrade Required  Another protocol is needed  Hace falta otro protocolo
428 Precondition Required  A condition like If-Match is needed  Hace falta una condición como If-Match
429 Too Many Requests  Too many requests, wait  Demasiadas peticiones, espera
431 Request Header Fields Too Large  Headers too large  Cabeceras demasiado grandes
451 Unavailable For Legal Reasons  Blocked for legal reasons  Bloqueado por razones legales
500 Internal Server Error  The server failed  Falló el servidor
501 Not Implemented  The server cannot do that  El servidor no sabe hacerlo
502 Bad Gateway  The server behind answered badly  El servidor de detrás respondió mal
503 Service Unavailable  Overloaded or under maintenance  Saturado o en mantenimiento
504 Gateway Timeout  The server behind did not answer  El servidor de detrás no respondió
505 HTTP Version Not Supported  HTTP version not accepted  Versión de HTTP no admitida
507 Insufficient Storage  Out of space  Sin espacio
508 Loop Detected  It goes in circles  Da vueltas en círculo
511 Network Authentication Required  Sign in to the network first  Identifícate antes en la red";

const HEADERS: &str = "Accept  Request: formats you accept  Petición: formatos que aceptas
Accept-Encoding  Request: compressions you accept  Petición: compresiones que aceptas
Accept-Language  Request: preferred languages  Petición: idiomas preferidos
Authorization  Request: your credentials  Petición: tus credenciales
Cookie  Request: saved cookies  Petición: cookies guardadas
Host  Request: which site of the server  Petición: qué sitio del servidor
If-Match  Request: only if it is still this version  Petición: solo si sigue siendo esta versión
If-Modified-Since  Request: only if it changed since then  Petición: solo si cambió desde entonces
If-None-Match  Request: only if it is not this version  Petición: solo si no es esta versión
Origin  Request: site the request comes from  Petición: sitio del que sale
Range  Request: only a part  Petición: solo una parte
Referer  Request: page you come from  Petición: página de la que vienes
User-Agent  Request: which program you use  Petición: qué programa usas
X-Forwarded-For  Request: original IP, through a proxy  Petición: IP original, a través de un proxy
Accept-Ranges  Response: whether parts can be requested  Respuesta: si se pueden pedir partes
Access-Control-Allow-Origin  Response: which sites can read it (CORS)  Respuesta: qué sitios pueden leerla (CORS)
Access-Control-Allow-Methods  Response: methods allowed by CORS  Respuesta: métodos permitidos por CORS
Access-Control-Allow-Headers  Response: headers allowed by CORS  Respuesta: cabeceras permitidas por CORS
Age  Response: seconds it has been in a cache  Respuesta: segundos que lleva en una caché
Allow  Response: methods that work here  Respuesta: métodos que valen aquí
ETag  Response: identifier of this version  Respuesta: identificador de esta versión
Expires  Response: until when it is valid (old)  Respuesta: hasta cuándo vale (antigua)
Last-Modified  Response: when it last changed  Respuesta: cuándo cambió por última vez
Location  Response: where to go  Respuesta: a dónde ir
Retry-After  Response: when to try again  Respuesta: cuándo volver a intentarlo
Server  Response: which program answers  Respuesta: qué programa contesta
Set-Cookie  Response: save this cookie  Respuesta: guarda esta cookie
Vary  Response: which headers change the answer  Respuesta: qué cabeceras cambian la respuesta
WWW-Authenticate  Response: how to sign in  Respuesta: cómo identificarse
Content-Security-Policy  Security: what the page can load  Seguridad: qué puede cargar la página
Permissions-Policy  Security: which features it can use  Seguridad: qué funciones puede usar
Referrer-Policy  Security: how much Referer reveals  Seguridad: cuánto cuenta Referer
Strict-Transport-Security  Security: always use HTTPS  Seguridad: usar siempre HTTPS
X-Content-Type-Options  Security: do not guess the content type  Seguridad: no adivinar el tipo de contenido
X-Frame-Options  Security: who can put it in a frame  Seguridad: quién puede meterla en un marco
Cache-Control  Both: how long to keep it  Ambas: cuánto guardarla
Connection  Both: keep the connection or close it  Ambas: mantener la conexión o cerrarla
Content-Disposition  Both: show it or download it, and its name  Ambas: mostrarla o descargarla, y su nombre
Content-Encoding  Both: how it is compressed  Ambas: cómo va comprimida
Content-Length  Both: size in bytes  Ambas: tamaño en bytes
Content-Type  Both: what kind of content it is  Ambas: qué tipo de contenido es
Date  Both: when it was sent  Ambas: cuándo se envió
Transfer-Encoding  Both: sent in chunks  Ambas: se envía por trozos";

const MIME: &str = ".aac  audio/aac
.avif  image/avif
.bin  application/octet-stream
.bmp  image/bmp
.css  text/css
.csv  text/csv
.doc  application/msword
.docx  application/vnd.openxmlformats-officedocument.wordprocessingml.document
.epub  application/epub+zip
.flac  audio/flac
.gif  image/gif
.gz  application/gzip
.heic  image/heic
.html .htm  text/html
.ico  image/vnd.microsoft.icon
.ics  text/calendar
.jpg .jpeg  image/jpeg
.js .mjs  text/javascript
.json  application/json
.jsonld  application/ld+json
.m4a  audio/mp4
.md  text/markdown
.mkv  video/matroska
.mov  video/quicktime
.mp3  audio/mpeg
.mp4  video/mp4
.mpeg  video/mpeg
.odp  application/vnd.oasis.opendocument.presentation
.ods  application/vnd.oasis.opendocument.spreadsheet
.odt  application/vnd.oasis.opendocument.text
.oga .ogg .opus  audio/ogg
.ogv  video/ogg
.otf  font/otf
.pdf  application/pdf
.png  image/png
.ppt  application/vnd.ms-powerpoint
.pptx  application/vnd.openxmlformats-officedocument.presentationml.presentation
.rar  application/vnd.rar
.rtf  application/rtf
.svg  image/svg+xml
.tar  application/x-tar
.tif .tiff  image/tiff
.toml  application/toml
.ttf  font/ttf
.txt  text/plain
.wasm  application/wasm
.wav  audio/wav
.weba  audio/webm
.webm  video/webm
.webmanifest  application/manifest+json
.webp  image/webp
.woff  font/woff
.woff2  font/woff2
.xhtml  application/xhtml+xml
.xls  application/vnd.ms-excel
.xlsx  application/vnd.openxmlformats-officedocument.spreadsheetml.sheet
.xml  application/xml
.yaml .yml  application/yaml
.zip  application/zip
.7z  application/x-7z-compressed
.zst  application/zstd
(form)  application/x-www-form-urlencoded
(form + files)  multipart/form-data
(events)  text/event-stream";

#[cfg(test)]
mod tests {
    use super::*;

    fn go(op: Op, text: &str) -> String {
        run(op, text, &Options::default()).unwrap()
    }

    fn fails(op: Op, texts: &[&str]) {
        for text in texts {
            assert!(run(op, text, &Options::default()).is_err(), "{op:?} {text}");
        }
    }

    #[test]
    fn regex_tools() {
        let o = |find: &str| Options { find: find.into(), ..Default::default() };
        let out = run(Op::RegexTest, "x\nañ1 b2", &Options { replace: "$1".into(), ..o(r"(?<l>\w)(\d)") }).unwrap();
        assert!(
            out.contains("Matches: 2")
                && out.contains("(line 2, column 2)")
                && out.contains("1 l: \"ñ\"")
                && out.ends_with("x\nañ b"),
            "{out}"
        );
        assert_eq!(run(Op::RegexExtract, "a1 b2", &o(r"(\w)(\d)")).unwrap(), "a\t1\nb\t2");
        assert_eq!(run(Op::RegexSplit, "a1b2c", &o(r"\d")).unwrap(), "a\nb\nc");
        assert!(run(Op::RegexTest, "", &o("(")).is_err());
        for line in PATTERNS.lines() {
            Regex::new(line.split("  ").next().unwrap()).unwrap();
        }
    }

    #[test]
    fn tables_are_complete() {
        for table in [PATTERNS, GIT, STATUS, HEADERS] {
            for line in table.lines() {
                assert_eq!(line.split("  ").count(), 3, "{line}");
            }
        }
        assert!(MIME.lines().all(|line| line.split("  ").count() == 2));
        assert_eq!(go(Op::HttpStatus, "teapot").lines().count(), 1);
        assert!(go(Op::Mime, ".svg").contains("image/svg+xml") && go(Op::Mime, "image/png").starts_with(".png"));
        assert_eq!(go(Op::AsciiTable, "").lines().count(), 129);
        assert!(go(Op::AsciiTable, "A").contains("65"));
    }

    #[test]
    fn git_helpers() {
        assert!(go(Op::Gitignore, "rust, next.js").contains("/target\n") && go(Op::Gitignore, "").contains("python"));
        fails(Op::Gitignore, &["cobol"]);
        let o = Options { scope: "pdf".into(), breaking: true, ..Default::default() };
        assert_eq!(
            run(Op::Commit, "add merge.\n\nold API removed", &o).unwrap(),
            "feat(pdf)!: add merge\n\nBREAKING CHANGE: old API removed"
        );
        assert_eq!(go(Op::Branch, "PROJ-12 Añadir inicio de sesión"), "feature/PROJ-12-anadir-inicio-de-sesion");
        assert!(go(Op::Branch, &"palabra ".repeat(20)).len() < 60);
    }

    #[test]
    fn versions() {
        let check =
            |range: &str, version: &str| npm_range(range).unwrap().iter().any(|r| r.matches(&Version::parse(version).unwrap()));
        for (range, yes, no) in [
            ("^1.2.0", "1.9.0", "2.0.0"),
            ("1.2.3", "1.2.3", "1.2.4"),
            ("1.2", "1.2.9", "1.3.0"),
            ("1.x || >=3.0.0 <4", "3.5.0", "2.0.0"),
            ("1.0.0 - 2.0.0", "2.0.0", "2.0.1"),
            (">= 1.0.0", "1.0.0", "0.9.0"),
        ] {
            assert!(check(range, yes) && !check(range, no), "{range}");
        }
        let out = go(Op::SemverCompare, "1.10.0 v1.9.0 1.10.0-rc.1");
        assert!(out.contains("  1.9.0\n  1.10.0-rc.1\n  1.10.0\n") && out.contains("minor  1.11.0"), "{out}");
        assert!(go(Op::SemverParse, "1.2.3-b.1+x").contains("pre-release: b.1\n  build: x"));
        fails(Op::SemverParse, &["1.2"]);
    }

    #[test]
    fn networks() {
        let out = go(Op::Subnet, "192.168.1.77/26");
        assert!(
            out.contains("192.168.1.64/26") && out.contains("192.168.1.65 - 192.168.1.126") && out.contains(": 62\n"),
            "{out}"
        );
        assert_eq!(go(Op::Subnet, "10.0.0.1 255.255.255.0"), go(Op::Subnet, "10.0.0.1/24"));
        assert!(go(Op::Subnet, "0.0.0.0/0").contains("4294967294") && go(Op::Subnet, "1.1.1.1/31").contains(": 2\n"));
        fails(Op::Subnet, &["10.0.0.1/33", "10.0.0/8", "10.0.0.1 255.0.255.0"]);
        let split = run(Op::SubnetSplit, "10.0.0.0/24", &Options { prefix: 26, ..Default::default() }).unwrap();
        assert!(split.lines().count() == 6 && split.ends_with("10.0.0.192/26   10.0.0.192 - 10.0.0.255"), "{split}");
        assert_eq!(go(Op::RangeToCidr, "10.0.0.1 - 10.0.0.6"), "10.0.0.1/32\n10.0.0.2/31\n10.0.0.4/31\n10.0.0.6/32");
        assert_eq!(go(Op::RangeToCidr, "0.0.0.0-255.255.255.255"), "0.0.0.0/0");
        fails(Op::RangeToCidr, &["10.0.0.2 - 10.0.0.1", "10.0.0.1"]);
        assert!(go(Op::Ipv6, "2001:db8::1/64").contains("2001:0db8:0000:0000:0000:0000:0000:0001"));
        assert!(go(Op::Ipv6, "::/0").contains("2^128") && go(Op::IpConvert, "3232235777").contains("192.168.1.1"));
    }

    #[test]
    fn permissions() {
        assert!(go(Op::Chmod, "755").starts_with("chmod 755\nrwxr-xr-x\n"));
        assert!(go(Op::Chmod, "-rwsr-x--T").starts_with("chmod 5750\nrwsr-x--T\n"));
        assert!(go(Op::Chmod, "u=rw,go=r").starts_with("chmod 644\n"));
        fails(Op::Chmod, &["888", "rwz------", "u+x"]);
    }

    #[test]
    fn schedules() {
        let now = Local.with_ymd_and_hms(2026, 12, 27, 10, 7, 0).unwrap();
        let next =
            |text: &str| cron(text, now).unwrap().lines().rev().take(5).map(|line| line.trim().to_owned()).collect::<Vec<_>>();
        assert_eq!(next("*/15 * * * *")[4], "Sunday 2026-12-27 10:15");
        assert_eq!(next("30 9 * * MON-FRI")[4], "Monday 2026-12-28 09:30");
        assert!(next("0 0 29 2 *").contains(&"Tuesday 2028-02-29 00:00".into()));
        assert_eq!(next("0 0 1 * 7")[4], "Friday 2027-01-01 00:00");
        assert!(cron("0 0 31 2 *", now).unwrap().ends_with("never"));
        fails(Op::Cron, &["* * *", "60 * * * *", "*/0 * * * *", "5-1 * * * *"]);
    }

    #[test]
    fn browsers() {
        let out = go(
            Op::UserAgent,
            "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1",
        );
        assert_eq!(out, "Browser: Safari 18.1\nEngine: WebKit\nSystem: iOS 18.1\nDevice: phone");
        let out = go(
            Op::UserAgent,
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0",
        );
        assert!(out.contains("Edge 131") && out.contains("Windows 10 / 11"), "{out}");
    }
}
