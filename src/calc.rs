//! Calculadoras: unidades, matemáticas, dinero y vida diaria.
use crate::forms::{Answer, Form, parse};
use crate::lang::tr;
use crate::tools::Op;
use std::collections::HashMap;

/// Símbolo, otros nombres con que se escribe y cuánto vale en la unidad base.
pub struct Unit(pub &'static str, &'static [&'static str], f64);

pub const LENGTH: &[Unit] = &[
    Unit("mm", &["milimetros", "millimeters"], 0.001),
    Unit("cm", &["centimetros", "centimeters"], 0.01),
    Unit("m", &["metros", "metro", "meters", "meter"], 1.0),
    Unit("km", &["kilometros", "kilometers"], 1000.0),
    Unit("in", &["\"", "pulgadas", "pulgada", "inches", "inch"], 0.0254),
    Unit("ft", &["'", "pies", "pie", "feet", "foot"], 0.3048),
    Unit("yd", &["yardas", "yards", "yard"], 0.9144),
    Unit("mi", &["millas", "milla", "miles", "mile"], 1609.344),
    Unit("nmi", &["millas nauticas", "nautical miles"], 1852.0),
];
pub const WEIGHT: &[Unit] = &[
    Unit("mg", &["miligramos", "milligrams"], 0.001),
    Unit("g", &["gr", "gramos", "gramo", "grams", "gram"], 1.0),
    Unit("kg", &["kilos", "kilo", "kilogramos", "kilograms"], 1000.0),
    Unit("t", &["toneladas", "tonelada", "tonnes"], 1e6),
    Unit("oz", &["onzas", "onza", "ounces", "ounce"], 28.349523125),
    Unit("lb", &["lbs", "libras", "libra", "pounds", "pound"], 453.59237),
    Unit("st", &["stone"], 6350.29318),
    Unit("US ton", &["short ton"], 907184.74),
];
pub const SPEED: &[Unit] = &[
    Unit("m/s", &[], 1.0),
    Unit("km/h", &["kmh", "kph"], 1.0 / 3.6),
    Unit("mph", &["mi/h"], 0.44704),
    Unit("kn", &["nudos", "nudo", "knots", "knot"], 1852.0 / 3600.0),
    Unit("ft/s", &["fps"], 0.3048),
];
pub const AREA: &[Unit] = &[
    Unit("cm²", &["cm2"], 0.0001),
    Unit("m²", &["m2", "metros cuadrados", "square meters"], 1.0),
    Unit("ha", &["hectareas", "hectarea", "hectares"], 10_000.0),
    Unit("km²", &["km2"], 1e6),
    Unit("in²", &["in2", "sq in"], 0.00064516),
    Unit("ft²", &["ft2", "sq ft", "pies cuadrados", "square feet"], 0.09290304),
    Unit("ac", &["acres", "acre"], 4046.8564224),
    Unit("mi²", &["mi2", "sq mi"], 2_589_988.110336),
];
pub const VOLUME: &[Unit] = &[
    Unit("ml", &["cc", "cm3", "mililitros", "milliliters"], 0.001),
    Unit("l", &["litros", "litro", "liters", "liter"], 1.0),
    Unit("m³", &["m3"], 1000.0),
    Unit("tsp", &["cucharaditas", "cucharadita", "teaspoons"], 0.00492892159375),
    Unit("tbsp", &["cucharadas", "cucharada", "tablespoons"], 0.01478676478125),
    Unit("fl oz", &["onzas liquidas", "floz"], 0.0295735295625),
    Unit("cup", &["tazas", "taza", "cups"], 0.2365882365),
    Unit("pt", &["pintas", "pint", "pints"], 0.473176473),
    Unit("qt", &["quarts"], 0.946352946),
    Unit("gal", &["galones", "galon", "gallons", "gallon"], 3.785411784),
    Unit("UK gal", &["imperial gallon"], 4.54609),
];
pub const DATA: &[Unit] = &[
    Unit("bit", &["bits"], 0.125),
    Unit("B", &["bytes", "byte"], 1.0),
    Unit("kB", &["kb"], 1e3),
    Unit("MB", &["mb", "megas"], 1e6),
    Unit("GB", &["gb", "gigas"], 1e9),
    Unit("TB", &["tb", "teras"], 1e12),
    Unit("KiB", &["kib"], 1024.0),
    Unit("MiB", &["mib"], 1_048_576.0),
    Unit("GiB", &["gib"], 1_073_741_824.0),
    Unit("TiB", &["tib"], 1_099_511_627_776.0),
];
pub const CURRENCIES: &[(&str, &str)] = &[
    ("Mexican pesos", "Pesos mexicanos"),
    ("Pesos", "Pesos"),
    ("US dollars", "Dólares"),
    ("Euros", "Euros"),
    ("Soles", "Soles"),
    ("Pounds", "Libras"),
];

/// `1234567.891` como `1,234,567.891`.
fn separated(text: &str) -> String {
    let (sign, digits) = text.strip_prefix('-').map_or(("", text), |rest| ("-", rest));
    let (whole, decimals) = digits.split_once('.').map_or((digits, None), |(whole, decimals)| (whole, Some(decimals)));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    let decimals = decimals.map_or(String::new(), |decimals| format!(".{decimals}"));
    format!("{sign}{out}{decimals}")
}

pub fn show(n: f64) -> String {
    if n != 0.0 && !(1e-6..1e15).contains(&n.abs()) {
        return format!("{n:e}").replace("e-", " × 10^-").replace('e', " × 10^");
    }
    // Lo pequeño necesita más decimales para no perder cifras.
    let decimals = if n.abs() < 0.01 { 10 } else { 6 };
    let text = format!("{n:.decimals$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    separated(if text == "-0" { "0" } else { text })
}

pub fn money(n: f64) -> String {
    let text = format!("{n:.2}");
    separated(if text == "-0.00" { "0.00" } else { &text })
}

fn percent(n: f64) -> String {
    let text = format!("{n:.2}");
    format!("{} %", separated(text.trim_end_matches('0').trim_end_matches('.')))
}

/// Junta el resultado y avisa si algo se dividió entre cero.
#[derive(Default)]
pub struct Rows {
    rows: Vec<(String, String)>,
    broken: bool,
}

impl Rows {
    fn add(&mut self, name: &str, n: f64, write: fn(f64) -> String) -> &mut Self {
        self.broken |= !n.is_finite();
        self.text(name, write(n))
    }

    fn number(&mut self, name: &str, n: f64) -> &mut Self {
        self.add(name, n, show)
    }

    fn money(&mut self, name: &str, n: f64) -> &mut Self {
        self.add(name, n, money)
    }

    fn percent(&mut self, name: &str, n: f64) -> &mut Self {
        self.add(name, n, percent)
    }

    pub fn text(&mut self, name: &str, value: impl Into<String>) -> &mut Self {
        self.rows.push((name.into(), value.into()));
        self
    }

    pub fn done(&mut self) -> Result<Answer, String> {
        if self.broken {
            return Err(tr(
                "It cannot be calculated: a value is zero or too large",
                "No se puede calcular: algún valor es cero o demasiado grande",
            )
            .into());
        }
        Ok(Answer::Rows(std::mem::take(&mut self.rows)))
    }
}

fn check(ok: bool, english: &'static str, spanish: &'static str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(tr(english, spanish).into()) }
}

fn units(units: &[Unit], amount: f64, from: usize) -> Rows {
    let mut out = Rows::default();
    let from = &units[from.min(units.len() - 1)];
    for unit in units {
        if unit.0 != from.0 {
            out.number(unit.0, amount * from.2 / unit.2);
        }
    }
    out
}

fn temperature(degrees: f64, scale: usize) -> Result<Rows, String> {
    let celsius = match scale {
        0 => degrees,
        1 => (degrees - 32.0) / 1.8,
        _ => degrees - 273.15,
    };
    check(celsius >= -273.1500001, "Nothing can be colder than absolute zero", "Nada puede estar más frío que el cero absoluto")?;
    let mut out = Rows::default();
    for (i, name, value) in [(0, "°C", celsius), (1, "°F", celsius * 1.8 + 32.0), (2, "K", celsius + 273.15)] {
        if i != scale {
            out.number(name, value);
        }
    }
    Ok(out)
}

/// `180 lb`, `5 pies` o `20 °C`.
fn any_unit(text: &str) -> Result<Rows, String> {
    let split = text.find(|c: char| c.is_alphabetic() || matches!(c, '"' | '\'' | '°')).unwrap_or(text.len());
    let (amount, name) = (text[..split].trim(), text[split..].trim());
    let amount =
        parse(amount).ok_or_else(|| tr("Write an amount and a unit: 5 ft", "Escribe una cantidad y una unidad: 5 ft"))?;
    let plain = crate::tools::plain(name);
    if let Some(scale) = ["c", "f", "k"].iter().position(|scale| plain.trim_start_matches('°') == *scale) {
        return temperature(amount, scale);
    }
    let tables = [LENGTH, WEIGHT, SPEED, AREA, VOLUME, DATA];
    // Primero tal cual: `MB` y `mb`, o `t` y `T`, no son lo mismo.
    let find = |same: &dyn Fn(&Unit) -> bool| tables.iter().find_map(|table| Some((*table, table.iter().position(same)?)));
    let found =
        find(&|unit| unit.0 == name).or_else(|| find(&|unit| unit.0.to_lowercase() == plain || unit.1.contains(&plain.as_str())));
    let (table, at) = found.ok_or_else(|| format!("{}: {name}", tr("I do not know this unit", "No conozco esta unidad")))?;
    Ok(units(table, amount, at))
}

fn gcd(a: u128, b: u128) -> u128 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn factors(mut n: u64) -> Vec<(u64, u32)> {
    let mut out = Vec::new();
    let mut p = 2;
    while p * p <= n {
        let mut times = 0;
        while n.is_multiple_of(p) {
            n /= p;
            times += 1;
        }
        if times > 0 {
            out.push((p, times));
        }
        p += if p == 2 { 1 } else { 2 };
    }
    if n > 1 {
        out.push((n, 1));
    }
    out
}

fn is_prime(n: u64) -> bool {
    n > 1 && (2..).take_while(|p| p * p <= n).all(|p| !n.is_multiple_of(p))
}

/// Con todas sus cifras, multiplicando de mil millones en mil millones.
fn factorial(n: usize) -> String {
    const PART: u64 = 1_000_000_000;
    let mut parts = vec![1u64];
    for k in 2..=n as u64 {
        let mut carry = 0;
        for part in &mut parts {
            let now = *part * k + carry;
            *part = now % PART;
            carry = now / PART;
        }
        if carry > 0 {
            parts.push(carry);
        }
    }
    let first = parts.pop().unwrap_or(0).to_string();
    first + &parts.iter().rev().map(|part| format!("{part:09}")).collect::<String>()
}

fn roman(n: usize) -> String {
    const PARTS: [(usize, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut n = n;
    let mut out = String::new();
    for (value, letters) in PARTS {
        while n >= value {
            out += letters;
            n -= value;
        }
    }
    out
}

/// `1/2`, `1 1/2`, `0.25` o `3` como numerador y denominador.
fn fraction(text: &str) -> Option<(i128, i128)> {
    let text = text.trim();
    let whole = |text: &str| text.trim().parse::<i64>().ok().map(i128::from);
    let (top, bottom) = if let Some((top, bottom)) = text.split_once('/') {
        let bottom = whole(bottom).filter(|n| *n != 0)?;
        match top.trim().rsplit_once(' ') {
            Some((units, top)) => {
                let (units, top) = (whole(units)?, whole(top).filter(|n| *n >= 0)?);
                (units * bottom + if units < 0 { -top } else { top }, bottom)
            }
            None => (whole(top)?, bottom),
        }
    } else if let Some((units, decimals)) = text.split_once('.') {
        let bottom = 10i128.checked_pow(u32::try_from(decimals.len()).ok().filter(|n| *n <= 15)?)?;
        let digits: i128 = format!("{units}{decimals}").parse().ok()?;
        (digits, bottom)
    } else {
        (whole(text)?, 1)
    };
    Some((top, bottom))
}

fn fractions(text: &str) -> Result<Rows, String> {
    let bad = || format!("{}: 1/2 + 3/4", tr("Write it like this", "Escríbelo así"));
    let text = text.replace('×', "*").replace(['÷', ':'], "÷");
    // La operación va entre espacios; la barra sin ellos es de la fracción.
    let found =
        [" + ", " - ", " * ", " / ", " ÷ "].into_iter().find_map(|mark| text.split_once(mark).map(|(a, b)| (a, mark.trim(), b)));
    let ((a, b), (c, d), mark) = match found {
        Some((left, mark, right)) => (fraction(left).ok_or_else(bad)?, fraction(right).ok_or_else(bad)?, mark),
        None => (fraction(&text).ok_or_else(bad)?, (0, 1), "+"),
    };
    let times = |x: i128, y: i128| x.checked_mul(y);
    let result = match mark {
        "+" => times(a, d).zip(times(c, b)).and_then(|(x, y)| x.checked_add(y)).zip(times(b, d)),
        "-" => times(a, d).zip(times(c, b)).and_then(|(x, y)| x.checked_sub(y)).zip(times(b, d)),
        "*" => times(a, c).zip(times(b, d)),
        _ => times(a, d).zip(times(b, c)),
    };
    let (top, bottom) = result.ok_or_else(|| tr("Too large", "Demasiado grande"))?;
    check(bottom != 0, "It cannot be divided by zero", "No se puede dividir entre cero")?;
    let divisor = gcd(top.unsigned_abs(), bottom.unsigned_abs()) as i128 * bottom.signum();
    let (top, bottom) = (top / divisor, bottom / divisor);
    let mut out = Rows::default();
    out.text(tr("Result", "Resultado"), if bottom == 1 { top.to_string() } else { format!("{top}/{bottom}") });
    if bottom > 1 && top.abs() > bottom {
        out.text(tr("Mixed", "Mixta"), format!("{} {}/{bottom}", top / bottom, (top % bottom).abs()));
    }
    out.number(tr("Decimal", "Decimal"), top as f64 / bottom as f64);
    Ok(out)
}

fn hundreds_es(n: u64) -> String {
    const UNITS: [&str; 30] = [
        "cero",
        "uno",
        "dos",
        "tres",
        "cuatro",
        "cinco",
        "seis",
        "siete",
        "ocho",
        "nueve",
        "diez",
        "once",
        "doce",
        "trece",
        "catorce",
        "quince",
        "dieciséis",
        "diecisiete",
        "dieciocho",
        "diecinueve",
        "veinte",
        "veintiuno",
        "veintidós",
        "veintitrés",
        "veinticuatro",
        "veinticinco",
        "veintiséis",
        "veintisiete",
        "veintiocho",
        "veintinueve",
    ];
    const TENS: [&str; 10] = ["", "", "", "treinta", "cuarenta", "cincuenta", "sesenta", "setenta", "ochenta", "noventa"];
    const HUNDREDS: [&str; 10] = [
        "",
        "ciento",
        "doscientos",
        "trescientos",
        "cuatrocientos",
        "quinientos",
        "seiscientos",
        "setecientos",
        "ochocientos",
        "novecientos",
    ];
    let rest = |n: u64| match n {
        0..30 => UNITS[n as usize].to_owned(),
        n if n.is_multiple_of(10) => TENS[n as usize / 10].into(),
        n => format!("{} y {}", TENS[n as usize / 10], UNITS[n as usize % 10]),
    };
    match (n / 100, n % 100) {
        (0, n) => rest(n),
        (1, 0) => "cien".into(),
        (h, 0) => HUNDREDS[h as usize].into(),
        (h, n) => format!("{} {}", HUNDREDS[h as usize], rest(n)),
    }
}

/// «uno» pierde la o delante de un nombre: veintiún mil, un peso.
fn short_one(text: String) -> String {
    match text.strip_suffix("veintiuno") {
        Some(start) => format!("{start}veintiún"),
        None => text.strip_suffix("uno").map_or(text.clone(), |start| format!("{start}un")),
    }
}

/// Hasta mil billones menos uno.
fn words_es(n: u64) -> String {
    if n < 1000 {
        return hundreds_es(n);
    }
    let mut parts = Vec::new();
    let mut rest = n;
    for (size, one, many) in [(1_000_000_000_000, "billón", "billones"), (1_000_000, "millón", "millones")] {
        let count = rest / size;
        rest %= size;
        match count {
            0 => {}
            1 => parts.push(format!("un {one}")),
            count => parts.push(format!("{} {many}", short_one(words_es(count)))),
        }
    }
    match rest / 1000 {
        0 => {}
        1 => parts.push("mil".into()),
        count => parts.push(format!("{} mil", short_one(hundreds_es(count)))),
    }
    if !rest.is_multiple_of(1000) {
        parts.push(hundreds_es(rest % 1000));
    }
    parts.join(" ")
}

fn words_en(n: u64) -> String {
    const UNITS: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    match n {
        0..20 => UNITS[n as usize].into(),
        20..100 if n.is_multiple_of(10) => TENS[n as usize / 10].into(),
        20..100 => format!("{}-{}", TENS[n as usize / 10], UNITS[n as usize % 10]),
        _ => {
            let sizes = [
                (1_000_000_000_000, "trillion"),
                (1_000_000_000, "billion"),
                (1_000_000, "million"),
                (1000, "thousand"),
                (100, "hundred"),
            ];
            let (size, name) = sizes.into_iter().find(|(size, _)| n >= *size).unwrap_or((100, "hundred"));
            let rest = if n.is_multiple_of(size) { String::new() } else { format!(" {}", words_en(n % size)) };
            format!("{} {name}{rest}", words_en(n / size))
        }
    }
}

/// Parte entera y decimales de un número, sin pasar por coma flotante.
fn digits(form: &Form) -> Result<(bool, u64, String), String> {
    let n = form.number(0)?;
    check(n.abs() < 1e15, "Use a number below 1,000,000,000,000,000", "Usa un número menor que 1,000,000,000,000,000")?;
    // Escrito con exponente no hay cifras que leer; el resto se toma del texto.
    let text = format!("{}", n.abs());
    let (whole, decimals) = text.split_once('.').unwrap_or((&text, ""));
    Ok((n < 0.0, whole.parse().map_err(|_| form.bad(0))?, decimals.into()))
}

fn number_words(form: &Form) -> Result<Answer, String> {
    let (negative, whole, decimals) = digits(form)?;
    let spanish = form.choice(1) == 0;
    let say = if spanish { words_es } else { words_en };
    let mut out = if negative { if spanish { "menos " } else { "minus " } } else { "" }.to_owned() + &say(whole);
    if !decimals.is_empty() {
        out += if spanish { " punto" } else { " point" };
        decimals.bytes().for_each(|digit| out += &format!(" {}", say((digit - b'0').into())));
    }
    Ok(Answer::Text(out, String::new()))
}

fn amount_words(form: &Form) -> Result<Answer, String> {
    let n = form.number(0)?;
    check(
        (0.0..1e13).contains(&n),
        "Use an amount between 0 and 10,000,000,000,000",
        "Usa un importe entre 0 y 10,000,000,000,000",
    )?;
    let cents = (n * 100.0).round() as u64;
    let (whole, cents) = (cents / 100, cents % 100);
    let text = if form.choice(1) == 0 {
        let names = [
            ("peso", "pesos"),
            ("peso", "pesos"),
            ("dólar", "dólares"),
            ("euro", "euros"),
            ("sol", "soles"),
            ("libra", "libras"),
        ];
        let (one, many) = names[form.choice(2).min(5)];
        let mut words = short_one(words_es(whole));
        if one == "libra" {
            words = words_es(whole).replace("cientos", "cientas").replace("quinientos", "quinientas");
            words = words.strip_suffix("uno").map_or(words.clone(), |start| format!("{start}una"));
        }
        // «Un millón de pesos», pero «un millón cien pesos».
        let of = if whole > 0 && whole.is_multiple_of(1_000_000) { " de" } else { "" };
        let end = if form.choice(2) == 0 { " M.N." } else { "" };
        format!("{words}{of} {} {cents:02}/100{end}", if whole == 1 { one } else { many })
    } else {
        let names = [
            ("Mexican peso", "Mexican pesos"),
            ("peso", "pesos"),
            ("dollar", "dollars"),
            ("euro", "euros"),
            ("sol", "soles"),
            ("pound", "pounds"),
        ];
        let (one, many) = names[form.choice(2).min(5)];
        format!("{} {} and {cents:02}/100", words_en(whole), if whole == 1 { one } else { many })
    };
    Ok(Answer::Text(text.to_uppercase(), String::new()))
}

/// `Ana 250` o `A | 500 | 35`: las cantidades del final y lo que haya antes.
pub fn cells(line: &str) -> Vec<&str> {
    if line.contains(['|', ';', '\t']) {
        line.split(['|', ';', '\t']).map(str::trim).collect()
    } else {
        line.rsplitn(2, ' ').collect::<Vec<_>>().into_iter().rev().collect()
    }
}

/// Cuota de un préstamo y lo pagado en total.
fn payment(amount: f64, rate: f64, months: f64) -> f64 {
    let i = rate / 1200.0;
    if i == 0.0 { amount / months } else { amount * i / (1.0 - (1.0 + i).powf(-months)) }
}

/// Lo que suman `months` aportaciones iguales al final de cada mes.
fn growth(i: f64, months: f64) -> f64 {
    if i == 0.0 { months } else { ((1.0 + i).powf(months) - 1.0) / i }
}

pub fn run(form: &Form) -> Result<Answer, String> {
    let v = |i| form.number(i);
    let mut out = Rows::default();
    let total = tr("Total", "Total");
    match form.op {
        Op::AnyUnit => out = any_unit(form.text(0))?,
        Op::Length => out = units(LENGTH, v(0)?, form.choice(1)),
        Op::Weight => out = units(WEIGHT, v(0)?, form.choice(1)),
        Op::Speed => out = units(SPEED, v(0)?, form.choice(1)),
        Op::Area => out = units(AREA, v(0)?, form.choice(1)),
        Op::Volume => out = units(VOLUME, v(0)?, form.choice(1)),
        Op::DataSize => out = units(DATA, v(0)?, form.choice(1)),
        Op::Temperature => out = temperature(v(0)?, form.choice(1))?,
        Op::PxToRem => {
            let (px, base) = (v(0)?, v(1)?);
            out.number("rem", px / base).number("%", px / base * 100.0).number("pt", px * 0.75);
        }
        Op::Viewport => {
            let (px, w, h) = (v(0)?, v(1)?, v(2)?);
            out.number("vw", px / w * 100.0).number("vh", px / h * 100.0);
            out.number("vmin", px / w.min(h) * 100.0).number("vmax", px / w.max(h) * 100.0);
        }
        Op::Dpi => {
            let (w, h, inches, print) = (v(0)?, v(1)?, v(2)?, v(3)?);
            out.number(tr("Pixels per inch", "Píxeles por pulgada"), w.hypot(h) / inches);
            out.number(tr("Size of a pixel, mm", "Tamaño de un píxel, mm"), inches * 25.4 / w.hypot(h));
            out.number(tr("Printed width, cm", "Ancho impreso, cm"), w / print * 2.54);
            out.number(tr("Printed height, cm", "Alto impreso, cm"), h / print * 2.54);
        }
        Op::Resolution | Op::Aspect => {
            let (w, h) = (form.whole(0, 1, 1_000_000)?, form.whole(1, 1, 1_000_000)?);
            let divisor = gcd(w as u128, h as u128) as usize;
            let ratio = format!("{}:{}", w / divisor, h / divisor);
            let (width, height) = (w as f64, h as f64);
            if form.op == Op::Aspect {
                let (new_width, new_height) = (v(2)?, v(3)?);
                if new_width > 0.0 {
                    out.number(tr("Height", "Alto"), new_width * height / width);
                }
                if new_height > 0.0 {
                    out.number(tr("Width", "Ancho"), new_height * width / height);
                }
                out.text(tr("Ratio", "Proporción"), ratio);
            } else {
                out.number(tr("Megapixels", "Megapíxeles"), width * height / 1e6).text(tr("Ratio", "Proporción"), ratio);
                out.number(tr("Pixels", "Píxeles"), width * height);
            }
            out.number(tr("As a decimal", "En decimal"), width / height);
        }

        Op::Percentage => {
            let (a, b) = (v(0)?, v(1)?);
            let (x, y) = (show(a), show(b));
            out.number(&format!("{x} % {} {y}", tr("of", "de")), a * b / 100.0);
            out.percent(&format!("{x} {} {y}", tr("out of", "de un total de")), a / b * 100.0);
            out.number(&format!("{y} + {x} %"), b * (1.0 + a / 100.0)).number(&format!("{y} - {x} %"), b * (1.0 - a / 100.0));
        }
        Op::PercentChange => {
            let (before, after) = (v(0)?, v(1)?);
            out.percent(tr("Change", "Cambio"), (after - before) / before.abs() * 100.0);
            out.number(tr("Difference", "Diferencia"), after - before).number(tr("Times", "Veces"), after / before);
        }
        Op::Ratio => {
            let ratio = fraction(form.text(0))
                .zip(fraction(form.text(1)))
                .and_then(|((a, b), (c, d))| Some((a.checked_mul(d)?, c.checked_mul(b)?)));
            let (a, b) = ratio
                .filter(|(a, b)| *a > 0 && *b > 0)
                .ok_or_else(|| tr("Write two numbers above zero", "Escribe dos números mayores que cero"))?;
            let divisor = gcd(a as u128, b as u128) as i128;
            out.text(tr("Simplified", "Simplificada"), format!("{}:{}", a / divisor, b / divisor));
            out.text("n:1", format!("{}:1", show(a as f64 / b as f64))).text("1:n", format!("1:{}", show(b as f64 / a as f64)));
        }
        Op::Proportion => {
            let (a, b, c) = (v(0)?, v(1)?, v(2)?);
            out.number(tr("is to", "es a"), c * b / a).number(tr("Inverse proportion", "Proporción inversa"), a * b / c);
        }
        Op::Average => {
            let parts = form.text(0).split(|c: char| c.is_whitespace() || c == ';').filter(|part| !part.is_empty());
            let mut numbers =
                parts.map(parse).collect::<Option<Vec<f64>>>().filter(|n| !n.is_empty()).ok_or_else(|| form.bad(0))?;
            numbers.sort_by(f64::total_cmp);
            let count = numbers.len() as f64;
            let middle = numbers.len() / 2;
            let median = if numbers.len().is_multiple_of(2) {
                f64::midpoint(numbers[middle - 1], numbers[middle])
            } else {
                numbers[middle]
            };
            out.number(tr("Average", "Promedio"), numbers.iter().sum::<f64>() / count).number(tr("Median", "Mediana"), median);
            out.number(tr("Sum", "Suma"), numbers.iter().sum()).number(tr("Count", "Cantidad"), count);
            if numbers[0] > 0.0 {
                out.number(tr("Geometric mean", "Media geométrica"), (numbers.iter().map(|n| n.ln()).sum::<f64>() / count).exp());
            }
        }
        Op::Weighted => {
            let (mut sum, mut weights) = (0.0, 0.0);
            for line in form.lines(0) {
                let pair = cells(line);
                let [value, weight] = pair[..] else { return Err(form.bad(0)) };
                let (value, weight) =
                    parse(value).zip(parse(weight)).ok_or_else(|| format!("{}: {line}", tr("Not valid", "No es válido")))?;
                sum += value * weight;
                weights += weight;
            }
            out.number(tr("Average", "Promedio"), sum / weights).number(tr("Sum of weights", "Suma de los pesos"), weights);
        }
        Op::Prime => {
            // Hasta aquí se comprueba en un instante, dividiendo.
            let n = form.whole(0, 0, 1_000_000_000_000)? as u64;
            let prime = is_prime(n);
            out.text(&show(n as f64), if prime { tr("is prime", "es primo") } else { tr("is not prime", "no es primo") });
            if n > 1 && !prime {
                let factors = factors(n);
                let power = |(p, times): &(u64, u32)| if *times > 1 { format!("{p}^{times}") } else { p.to_string() };
                out.text(tr("Factors", "Factores"), factors.iter().map(power).collect::<Vec<_>>().join(" × "));
                out.text(tr("Divisors", "Divisores"), factors.iter().map(|(_, times)| times + 1).product::<u32>().to_string());
            }
            out.text(tr("Next prime", "Primo siguiente"), (n + 1..).find(|n| is_prime(*n)).unwrap_or(2).to_string());
            if let Some(before) = (2..n).rev().find(|n| is_prime(*n)) {
                out.text(tr("Previous prime", "Primo anterior"), before.to_string());
            }
        }
        Op::GcdLcm => {
            let parts = form.text(0).split(|c: char| c.is_whitespace() || matches!(c, ',' | ';')).filter(|part| !part.is_empty());
            let numbers: Option<Vec<u128>> =
                parts.map(|part| part.parse::<u64>().ok().filter(|n| *n > 0).map(u128::from)).collect();
            let numbers = numbers.filter(|n| !n.is_empty()).ok_or_else(|| form.bad(0))?;
            let divisor = numbers.iter().copied().fold(0, gcd);
            let multiple = numbers.iter().try_fold(1u128, |all, n| (all / gcd(all, *n)).checked_mul(*n));
            out.text(tr("Greatest common divisor", "Máximo común divisor"), separated(&divisor.to_string()));
            let multiple = multiple.map_or(tr("too large", "demasiado grande").into(), |n| separated(&n.to_string()));
            out.text(tr("Least common multiple", "Mínimo común múltiplo"), multiple);
        }
        Op::Factorial => {
            let all = factorial(form.whole(0, 0, 3000)?);
            let zeros = all.len() - all.trim_end_matches('0').len();
            let note = format!("{} {} · {zeros} {}", all.len(), tr("digits", "cifras"), tr("zeros at the end", "ceros al final"));
            return Ok(Answer::Text(all, note));
        }
        Op::Power => {
            let (base, exponent) = (v(0)?, v(1)?);
            out.number(tr("Power", "Potencia"), base.powf(exponent));
            if base > 0.0 && exponent != 0.0 {
                out.number(tr("Root", "Raíz"), base.powf(1.0 / exponent));
            }
        }
        Op::Logarithm => {
            let (n, base) = (v(0)?, v(1)?);
            check(
                n > 0.0 && base > 0.0 && base != 1.0,
                "Use positive numbers, and a base other than 1",
                "Usa números positivos, y una base distinta de 1",
            )?;
            // `ln(1000) / ln(10)` da 2,9999…; para estas bases hay funciones exactas.
            let log = if base == 10.0 {
                n.log10()
            } else if base == 2.0 {
                n.log2()
            } else {
                n.ln() / base.ln()
            };
            out.number(&format!("log {}", show(base)), log)
                .number("ln", n.ln())
                .number("log 10", n.log10())
                .number("log 2", n.log2());
        }
        Op::Modulo => {
            let (a, b) = (v(0)?, v(1)?);
            out.number(tr("Remainder, never negative", "Residuo, nunca negativo"), a.rem_euclid(b));
            out.number(tr("Remainder in C, Java and JavaScript", "Residuo en C, Java y JavaScript"), a % b);
            out.number(tr("Remainder in Python", "Residuo en Python"), a - b * (a / b).floor())
                .number(tr("Quotient", "Cociente"), (a / b).trunc());
        }
        Op::Quadratic => {
            let (a, b, c) = (v(0)?, v(1)?, v(2)?);
            check(a != 0.0, "With a = 0 it is not quadratic", "Con a = 0 no es de segundo grado")?;
            let inside = b * b - 4.0 * a * c;
            if inside >= 0.0 {
                // Así no se restan dos números casi iguales.
                let q = -0.5 * (b + if b < 0.0 { -inside.sqrt() } else { inside.sqrt() });
                let (mut x, mut y) = if q == 0.0 { (0.0, 0.0) } else { (q / a, c / q) };
                if x > y {
                    (x, y) = (y, x);
                }
                out.number("x1", x).number("x2", y);
            } else {
                let (real, imaginary) = (show(-b / (2.0 * a)), show(((-inside).sqrt() / (2.0 * a)).abs()));
                out.text("x1", format!("{real} - {imaginary}i")).text("x2", format!("{real} + {imaginary}i"));
            }
            out.number(tr("Discriminant", "Discriminante"), inside);
            out.text(tr("Vertex", "Vértice"), format!("({}, {})", show(-b / (2.0 * a)), show(c - b * b / (4.0 * a))));
        }
        Op::Fraction => out = fractions(form.text(0))?,
        Op::Roman => {
            let text = form.text(0).to_uppercase();
            if text.starts_with(|c: char| c.is_ascii_digit()) {
                out.text(tr("Roman numeral", "Número romano"), roman(form.whole(0, 1, 3999)?));
            } else {
                // Solo vale si al volver a escribirlo sale lo mismo: `IIII` no.
                let n = (1..4000).find(|n| roman(*n) == text).ok_or_else(|| form.bad(0))?;
                out.text(tr("Number", "Número"), n.to_string());
            }
        }
        Op::NumberWords => return number_words(form),
        Op::AmountWords => return amount_words(form),

        Op::Compound => {
            let (start, rate, years, monthly) = (v(0)?, v(1)? / 100.0, v(2)?, v(3)?);
            let times = [1.0, 2.0, 4.0, 12.0, 365.0][form.choice(4).min(4)];
            let grown = start * (1.0 + rate / times).powf(times * years);
            let i = (1.0 + rate / times).powf(times / 12.0) - 1.0;
            let end = grown + monthly * growth(i, years * 12.0);
            let put = start + monthly * years * 12.0;
            out.money(tr("At the end", "Al final"), end)
                .money(tr("You put in", "Pones"), put)
                .money(tr("Interest", "Intereses"), end - put);
            out.percent(tr("Effective yearly rate", "Tasa anual efectiva"), ((1.0 + rate / times).powf(times) - 1.0) * 100.0);
        }
        Op::SimpleInterest => {
            let interest = v(0)? * v(1)? / 100.0 * v(2)?;
            out.money(tr("Interest", "Intereses"), interest).money(total, v(0)? + interest);
        }
        Op::Cagr => {
            let (start, end, years) = (v(0)?, v(1)?, v(2)?);
            check(start > 0.0 && end >= 0.0, "Use positive amounts", "Usa cantidades positivas")?;
            out.percent(tr("Growth per year", "Crecimiento por año"), ((end / start).powf(1.0 / years) - 1.0) * 100.0);
            out.percent(tr("Total growth", "Crecimiento total"), (end / start - 1.0) * 100.0);
        }
        Op::Loan => {
            let (amount, rate, months) = (v(0)?, v(1)?, v(2)?);
            let monthly = payment(amount, rate, months);
            out.money(tr("Monthly payment", "Pago mensual"), monthly).money(tr("Total paid", "Pagas en total"), monthly * months);
            out.money(tr("Interest", "Intereses"), monthly * months - amount);
            out.money(tr("Interest in the first month", "Intereses del primer mes"), amount * rate / 1200.0);
        }
        Op::Mortgage => {
            let (price, down, rate, years, yearly) = (v(0)?, v(1)?, v(2)?, v(3)?, v(4)?);
            check(down < price, "The down payment must be lower than the price", "El enganche debe ser menor que el precio")?;
            let monthly = payment(price - down, rate, years * 12.0);
            out.money(tr("Monthly payment", "Pago mensual"), monthly + yearly / 12.0).money(tr("Loan", "Préstamo"), price - down);
            out.money(tr("Loan payment", "Pago del préstamo"), monthly);
            out.money(tr("Interest", "Intereses"), monthly * years * 12.0 - (price - down));
            out.percent(tr("Down payment", "Enganche"), down / price * 100.0);
        }
        Op::Sip => {
            let (monthly, i, months) = (v(0)?, v(1)? / 1200.0, v(2)? * 12.0);
            // Se aporta al empezar cada mes.
            let end = monthly * growth(i, months) * (1.0 + i);
            out.money(tr("At the end", "Al final"), end).money(tr("You put in", "Pones"), monthly * months);
            out.money(tr("Return", "Rendimiento"), end - monthly * months);
        }
        Op::Inflation => {
            let times = (1.0 + v(1)? / 100.0).powf(v(2)?);
            out.money(tr("It will cost", "Costará"), v(0)? * times);
            out.money(tr("Today's money will buy the same as", "El dinero de hoy comprará lo mismo que"), v(0)? / times);
            out.percent(tr("Total inflation", "Inflación total"), (times - 1.0) * 100.0);
        }
        Op::SavingsGoal => {
            let (goal, saved, months, i) = (v(0)?, v(1)?, v(2)?, v(3)? / 1200.0);
            let monthly = ((goal - saved * (1.0 + i).powf(months)) / growth(i, months)).max(0.0);
            out.money(tr("Save each month", "Ahorra cada mes"), monthly)
                .money(tr("You put in", "Pones"), saved + monthly * months);
        }
        Op::Rule72 => {
            let rate = v(0)?;
            out.number(tr("Years to double, more or less", "Años para duplicar, más o menos"), 72.0 / rate);
            out.number(tr("Exactly", "Exactamente"), 2f64.ln() / (1.0 + rate / 100.0).ln());
        }
        Op::Discount => {
            let end = v(0)? * (1.0 - v(1)? / 100.0) * (1.0 - v(2)? / 100.0);
            out.money(tr("You pay", "Pagas"), end).money(tr("You save", "Ahorras"), v(0)? - end);
            out.percent(tr("Real discount", "Descuento real"), (1.0 - end / v(0)?) * 100.0);
        }
        Op::Tip => {
            let tip = v(0)? * v(1)? / 100.0;
            let people = form.whole(2, 1, 1000)? as f64;
            out.money(tr("Each one pays", "Cada quien paga"), (v(0)? + tip) / people)
                .money(tr("Tip", "Propina"), tip)
                .money(total, v(0)? + tip);
        }
        Op::SplitBill => {
            let tip = 1.0 + v(1)? / 100.0;
            let mut all = 0.0;
            for line in form.lines(0) {
                let pair = cells(line);
                let bad = || format!("{}: {line}", tr("Not valid", "No es válido"));
                let [name, amount] = pair[..] else { return Err(bad()) };
                let amount = parse(amount).ok_or_else(bad)? * tip;
                all += amount;
                out.money(name, amount);
            }
            out.money(total, all);
        }
        Op::UnitPrice => {
            let mut products = Vec::new();
            for line in form.lines(0) {
                let row = cells(line);
                let bad = || format!("{}: {line}", tr("Not valid", "No es válido"));
                let [name, amount, price] = row[..] else { return Err(bad()) };
                let (amount, price) = parse(amount).zip(parse(price)).filter(|(amount, _)| *amount > 0.0).ok_or_else(bad)?;
                products.push((name, price / amount));
            }
            products.sort_by(|a, b| a.1.total_cmp(&b.1));
            let best = products.first().ok_or_else(|| form.bad(0))?.1;
            out.text(tr("Cheapest", "Más barato"), products[0].0);
            for (name, price) in products {
                let more = if price > best && best > 0.0 {
                    format!("   (+{})", percent((price / best - 1.0) * 100.0))
                } else {
                    String::new()
                };
                out.text(name, format!("{} {}{more}", show(price), tr("per unit", "por unidad")));
            }
        }
        Op::Vat => {
            let rate = v(1)? / 100.0;
            let net = if form.choice(2) == 0 { v(0)? } else { v(0)? / (1.0 + rate) };
            let (tax, net_name) = (net * rate, tr("Without tax", "Sin impuesto"));
            if form.choice(2) == 0 {
                out.money(total, net + tax).money(tr("Tax", "Impuesto"), tax).money(net_name, net);
            } else {
                out.money(net_name, net).money(tr("Tax", "Impuesto"), tax).money(total, net + tax);
            }
        }
        Op::Margin | Op::Markup => {
            let cost = v(0)?;
            let price = if form.op == Op::Margin { v(1)? } else { cost * (1.0 + v(1)? / 100.0) };
            if form.op == Op::Markup {
                out.money(tr("Selling price", "Precio de venta"), price);
            }
            out.percent(tr("Margin (of the price)", "Margen (sobre el precio)"), (price - cost) / price * 100.0);
            out.percent(tr("Markup (of the cost)", "Recargo (sobre el costo)"), (price - cost) / cost * 100.0);
            out.money(tr("Profit", "Ganancia"), price - cost);
        }
        Op::BreakEven => {
            let (fixed, price, cost) = (v(0)?, v(1)?, v(2)?);
            check(
                price > cost,
                "The price must be higher than the cost per unit",
                "El precio debe ser mayor que el costo por unidad",
            )?;
            let units = (fixed / (price - cost)).ceil();
            out.number(tr("Units to sell", "Unidades que vender"), units).money(tr("Sales", "Ventas"), units * price);
            out.money(tr("Each unit leaves", "Cada unidad deja"), price - cost);
        }
        Op::Revenue => {
            let (monthly, rate) = (v(0)? * v(1)?, v(2)? / 100.0);
            out.money(tr("In twelve months", "En doce meses"), monthly * growth(rate, 12.0))
                .money(tr("First month", "Primer mes"), monthly);
            out.money(tr("Month twelve", "Mes doce"), monthly * (1.0 + rate).powi(11));
        }
        Op::Commission => {
            let commission = v(0)? * v(1)? / 100.0;
            out.money(tr("Commission", "Comisión"), commission).money(total, commission + v(2)?);
        }
        Op::Salary => {
            let (pay, hours, days) = (v(0)?, v(2)?, v(3)?);
            let per_year = [hours * 52.0, days * 52.0, 52.0, 24.0, 12.0, 1.0];
            let yearly = pay * per_year[form.choice(1).min(5)];
            let names = [
                ("Hour", "Hora"),
                ("Day", "Día"),
                ("Week", "Semana"),
                ("Half month", "Quincena"),
                ("Month", "Mes"),
                ("Year", "Año"),
            ];
            for ((english, spanish), times) in names.into_iter().zip(per_year).rev() {
                out.money(tr(english, spanish), yearly / times);
            }
        }
        Op::Roi => {
            let (spent, got, years) = (v(0)?, v(1)?, v(2)?);
            out.percent("ROI", (got - spent) / spent * 100.0).money(tr("Profit", "Ganancia"), got - spent);
            if years > 0.0 && got > 0.0 {
                out.percent(tr("Per year", "Por año"), ((got / spent).powf(1.0 / years) - 1.0) * 100.0);
            }
        }
        Op::Roas => {
            out.number(tr("For each 1 spent, you get", "Por cada 1 que gastas, recibes"), v(0)? / v(1)?);
            out.percent("ROAS", v(0)? / v(1)? * 100.0)
                .money(tr("After paying for the ads", "Después de pagar los anuncios"), v(0)? - v(1)?);
        }
        Op::Conversion => {
            out.percent(tr("Conversion rate", "Tasa de conversión"), v(0)? / v(1)? * 100.0);
            out.number(tr("Visits for each conversion", "Visitas por cada conversión"), v(1)? / v(0)?);
        }
        Op::Ctr => {
            out.percent("CTR", v(0)? / v(1)? * 100.0)
                .number(tr("Impressions for each click", "Impresiones por cada clic"), v(1)? / v(0)?);
        }
        Op::Cpm => {
            out.money(tr("Cost per thousand impressions", "Costo por mil impresiones"), v(0)? / v(1)? * 1000.0);
        }
        Op::Cpc => {
            out.money(tr("Cost per click", "Costo por clic"), v(0)? / v(1)?);
        }
        Op::Freelance => {
            let (weeks, hours) = (52.0 - v(3)?, v(4)?);
            check(
                v(2)? < 100.0 && weeks > 0.0,
                "Taxes must be below 100 % and weeks off below 52",
                "Los impuestos deben ser menos del 100 % y las semanas libres menos de 52",
            )?;
            let needed = v(0)? / (1.0 - v(2)? / 100.0) + v(1)?;
            out.money(tr("Charge per hour", "Cobra por hora"), needed / weeks / hours);
            out.money(tr("Per 8-hour day", "Por día de 8 horas"), needed / weeks / hours * 8.0);
            out.money(tr("Bill per year", "Factura al año"), needed)
                .number(tr("Billable hours per year", "Horas facturables al año"), weeks * hours);
        }

        Op::Bmi => {
            let (kilos, meters) = if form.choice(0) == 0 { (v(1)?, v(2)? / 100.0) } else { (v(1)? * 0.45359237, v(2)? * 0.0254) };
            let bmi = kilos / meters / meters;
            let kind = match bmi {
                ..18.5 => tr("underweight", "bajo peso"),
                18.5..25.0 => tr("normal", "normal"),
                25.0..30.0 => tr("overweight", "sobrepeso"),
                _ => tr("obesity", "obesidad"),
            };
            out.number(tr("Body mass index", "Índice de masa corporal"), (bmi * 10.0).round() / 10.0)
                .text(tr("For adults", "En adultos"), kind);
            let unit = if form.choice(0) == 0 { 1.0 } else { 0.45359237 };
            let limit = |bmi: f64| show((bmi * meters * meters / unit * 10.0).round() / 10.0);
            out.text(
                tr("Normal weight at this height", "Peso normal con esta estatura"),
                format!("{} - {}", limit(18.5), limit(24.9)),
            );
        }
        Op::Calories => {
            // Mifflin-St Jeor.
            let rest = 10.0 * v(2)? + 6.25 * v(3)? - 5.0 * v(1)? + if form.choice(0) == 0 { -161.0 } else { 5.0 };
            check(rest > 0.0, "Check the values", "Revisa los valores")?;
            let day = rest * [1.2, 1.375, 1.55, 1.725, 1.9][form.choice(4).min(4)];
            out.number(tr("Calories a day to stay the same", "Calorías al día para mantenerte"), day.round());
            out.number(tr("At rest", "En reposo"), rest.round());
        }
        Op::Fuel => {
            let (distance, rate) = (v(0)?, v(1)?);
            let fuel = if form.choice(2) == 1 { distance * rate / 100.0 } else { distance / rate };
            out.money(tr("Cost", "Costo"), fuel * v(3)?);
            out.number(if form.choice(2) == 2 { tr("Gallons", "Galones") } else { tr("Liters", "Litros") }, fuel);
            out.money(
                if form.choice(2) == 2 { tr("Per mile", "Por milla") } else { tr("Per km", "Por km") },
                fuel * v(3)? / distance,
            );
        }
        Op::Electricity => {
            let day = v(0)? / 1000.0 * v(1)?;
            out.money(tr("Cost per month (30 days)", "Costo al mes (30 días)"), day * 30.0 * v(2)?);
            out.money(tr("Per day", "Al día"), day * v(2)?).money(tr("Per year", "Al año"), day * 365.0 * v(2)?);
            out.number(tr("kWh per month", "kWh al mes"), day * 30.0);
        }
        Op::Pace => {
            let km = v(0)?;
            let seconds = crate::clock::seconds(form.text(1)).filter(|n| *n > 0).ok_or_else(|| form.bad(1))? as f64;
            check(km > 0.0, "The distance must be above zero", "La distancia debe ser mayor que cero")?;
            let time = |seconds: f64| crate::clock::clock(seconds.round() as i64);
            out.text(tr("Per km", "Por km"), time(seconds / km)).text(tr("Per mile", "Por milla"), time(seconds / km * 1.609344));
            out.number(tr("km per hour", "km por hora"), km / seconds * 3600.0);
            for (name, distance) in [
                ("5 km", 5.0),
                ("10 km", 10.0),
                (tr("Half marathon", "Medio maratón"), 21.0975),
                (tr("Marathon", "Maratón"), 42.195),
            ] {
                out.text(&format!("{name}, {}", tr("at this pace", "a este ritmo")), time(seconds / km * distance));
            }
        }
        _ => unreachable!("no es de calcular"),
    }
    out.done()
}

/// La calculadora científica: una cuenta por línea, con variables.
pub fn sheet(text: &str, degrees: bool) -> String {
    let mut names = HashMap::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            out.push(String::new());
            continue;
        }
        let (name, sum) = match line.split_once('=') {
            Some((name, sum)) if name.trim().chars().all(|c| c.is_alphanumeric() || c == '_') && !name.trim().is_empty() => {
                (Some(name.trim().to_lowercase()), sum)
            }
            _ => (None, line.trim_end_matches('=')),
        };
        out.push(match evaluate(sum, degrees, &names) {
            Ok(value) => {
                names.insert("ans".into(), value);
                let left = name.clone().unwrap_or_else(|| line.trim_end_matches('=').trim_end().into());
                if let Some(name) = name {
                    names.insert(name, value);
                }
                format!("{left} = {}", show(value))
            }
            Err(e) => format!("{line}   ! {e}"),
        });
    }
    out.join("\n")
}

struct Reader<'a> {
    rest: &'a str,
    degrees: bool,
    names: &'a HashMap<String, f64>,
    depth: usize,
}

fn evaluate(text: &str, degrees: bool, names: &HashMap<String, f64>) -> Result<f64, String> {
    let text = text.replace(['×', '·'], "*").replace('÷', "/").replace('−', "-").replace("**", "^").replace('π', " pi ");
    let mut reader = Reader { rest: &text, degrees, names, depth: 0 };
    let value = reader.sum()?;
    reader.rest = reader.rest.trim_start();
    if !reader.rest.is_empty() {
        return Err(format!("{}: {}", tr("I do not understand", "No entiendo"), reader.rest));
    }
    if value.is_finite() {
        Ok(value)
    } else {
        Err(tr("It has no result, or it is too large", "No tiene resultado, o es demasiado grande").into())
    }
}

impl Reader<'_> {
    fn take(&mut self, mark: char) -> bool {
        let rest = self.rest.trim_start();
        let found = rest.strip_prefix(mark);
        self.rest = found.unwrap_or(rest);
        found.is_some()
    }

    fn sum(&mut self) -> Result<f64, String> {
        // Miles de paréntesis agotarían la pila.
        self.depth += 1;
        if self.depth > 100 {
            return Err(tr("Too many parentheses", "Demasiados paréntesis").into());
        }
        let mut value = self.product()?;
        loop {
            if self.take('+') {
                value += self.product()?;
            } else if self.take('-') {
                value -= self.product()?;
            } else {
                self.depth -= 1;
                return Ok(value);
            }
        }
    }

    fn product(&mut self) -> Result<f64, String> {
        let mut value = self.signed()?;
        loop {
            if self.take('*') {
                value *= self.signed()?;
            } else if self.take('/') {
                value /= self.signed()?;
            } else if self.rest.starts_with('%') {
                self.take('%');
                value %= self.signed()?;
            } else if self.rest.starts_with(|c: char| c == '(' || c.is_alphabetic()) {
                // `2pi` y `3(4 + 1)`.
                value *= self.power()?;
            } else {
                return Ok(value);
            }
        }
    }

    /// El signo va después de la potencia: -2^2 es -4.
    fn signed(&mut self) -> Result<f64, String> {
        let mut negative = false;
        loop {
            if self.take('-') {
                negative = !negative;
            } else if !self.take('+') {
                break;
            }
        }
        self.power().map(|value| if negative { -value } else { value })
    }

    fn power(&mut self) -> Result<f64, String> {
        let mut base = self.value()?;
        loop {
            if self.take('!') {
                base = if base >= 0.0 && base.fract() == 0.0 && base <= 170.0 {
                    (1..=base as u32).map(f64::from).product()
                } else {
                    f64::NAN
                };
            } else if self.rest.starts_with('%')
                && !self.rest[1..].trim_start().starts_with(|c: char| c.is_alphanumeric() || c == '(' || c == '.')
            {
                // `15%` es un porcentaje; `15 % 4`, un residuo.
                self.take('%');
                base /= 100.0;
            } else {
                break;
            }
        }
        if self.take('^') {
            self.depth += 1;
            if self.depth > 100 {
                return Err(tr("Too many parentheses", "Demasiados paréntesis").into());
            }
            base = base.powf(self.signed()?);
            self.depth -= 1;
        }
        self.take(' ');
        Ok(base)
    }

    fn value(&mut self) -> Result<f64, String> {
        if self.take('(') {
            let value = self.sum()?;
            // Se perdona el último paréntesis.
            if !self.take(')') && !self.rest.is_empty() {
                return Err(format!("{}: {}", tr("I do not understand", "No entiendo"), self.rest));
            }
            return Ok(value);
        }
        let rest = self.rest;
        let digits = |text: &str| text.bytes().take_while(|b| b.is_ascii_digit() || *b == b'.').count();
        let mut size = digits(rest);
        if size > 0 {
            // `2e3`, pero no la constante de `2e`.
            if let Some(exponent) = rest[size..].strip_prefix(['e', 'E']) {
                let sign = usize::from(exponent.starts_with(['-', '+']));
                let more = exponent[sign..].bytes().take_while(u8::is_ascii_digit).count();
                if more > 0 {
                    size += 1 + sign + more;
                }
            }
            self.rest = &rest[size..];
            return rest[..size].parse().map_err(|_| format!("{}: {}", tr("Not a number", "No es un número"), &rest[..size]));
        }
        let size = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
        if size == 0 {
            let what = if rest.is_empty() { tr("something is missing at the end", "falta algo al final") } else { rest };
            return Err(format!("{}: {what}", tr("I do not understand", "No entiendo")));
        }
        let name = rest[..size].to_lowercase();
        self.rest = &rest[size..];
        if let Some(value) = self.names.get(&name) {
            return Ok(*value);
        }
        match name.as_str() {
            "pi" => return Ok(std::f64::consts::PI),
            "e" => return Ok(std::f64::consts::E),
            "tau" => return Ok(std::f64::consts::TAU),
            _ => {}
        }
        if !self.take('(') {
            return Err(format!("{}: {name}", tr("I do not know", "No conozco")));
        }
        let mut values = vec![self.sum()?];
        while self.take(',') || self.take(';') {
            values.push(self.sum()?);
        }
        if !self.take(')') && !self.rest.is_empty() {
            return Err(format!("{}: {}", tr("I do not understand", "No entiendo"), self.rest));
        }
        self.function(&name, &values)
    }

    fn function(&self, name: &str, values: &[f64]) -> Result<f64, String> {
        let (into, back) = if self.degrees { (1f64.to_radians(), 1f64.to_degrees()) } else { (1.0, 1.0) };
        // En grados, sin(180) debe dar 0 y no 1.2e-16.
        let round = |n: f64| if n.abs() < 1e-15 { 0.0 } else { n };
        Ok(match (name, values) {
            ("sin" | "sen", [x]) => round((x * into).sin()),
            ("cos", [x]) => round((x * into).cos()),
            ("tan", [x]) => {
                if round((x * into).cos()) == 0.0 {
                    f64::NAN
                } else {
                    round((x * into).tan())
                }
            }
            ("asin" | "arcsin", [x]) => x.asin() * back,
            ("acos" | "arccos", [x]) => x.acos() * back,
            ("atan" | "arctan", [x]) => x.atan() * back,
            ("sinh", [x]) => x.sinh(),
            ("cosh", [x]) => x.cosh(),
            ("tanh", [x]) => x.tanh(),
            ("sqrt" | "raiz", [x]) => x.sqrt(),
            ("sqrt" | "raiz" | "root", [x, n]) => x.powf(1.0 / n),
            ("cbrt", [x]) => x.cbrt(),
            ("ln", [x]) => x.ln(),
            ("log" | "log10", [x]) => x.log10(),
            ("log2", [x]) => x.log2(),
            ("log", [x, base]) => x.ln() / base.ln(),
            ("exp", [x]) => x.exp(),
            ("abs", [x]) => x.abs(),
            ("round", [x]) => x.round(),
            ("floor", [x]) => x.floor(),
            ("ceil", [x]) => x.ceil(),
            ("mod", [a, b]) => a.rem_euclid(*b),
            ("hypot", [a, b]) => a.hypot(*b),
            ("ncr", [n, k]) if *k >= 0.0 && k <= n && *n <= 1000.0 => {
                (0..*k as u32).map(f64::from).fold(1.0, |all, i| all * (n - i) / (i + 1.0)).round()
            }
            ("npr", [n, k]) if *k >= 0.0 && k <= n && *n <= 1000.0 => (0..*k as u32).map(|i| n - f64::from(i)).product(),
            ("min", all) => all.iter().copied().fold(f64::INFINITY, f64::min),
            ("max", all) => all.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            ("sum" | "suma", all) => all.iter().sum(),
            ("avg" | "promedio", all) => all.iter().sum::<f64>() / all.len() as f64,
            _ => return Err(format!("{}: {name}", tr("I do not know", "No conozco"))),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::tests::go;

    #[track_caller]
    fn has(op: Op, values: &[&str], parts: &[&str]) {
        let out = go(op, values).unwrap();
        for part in parts {
            assert!(out.contains(part), "{op:?}: falta «{part}» en\n{out}");
        }
    }

    #[test]
    fn unit_tables() {
        has(Op::AnyUnit, &["180 lb"], &["kg: 81.646627"]);
        has(Op::AnyUnit, &["5 pies"], &["m: 1.524"]);
        has(Op::AnyUnit, &["-40 °C"], &["°F: -40", "K: 233.15"]);
        has(Op::AnyUnit, &["1 GB"], &["MiB: 953.674316", "bit: 8,000,000,000"]);
        has(Op::Volume, &["1", "9"], &["l: 3.785412", "cup: 16"]);
        has(Op::Speed, &["100", "1"], &["mph: 62.137119"]);
        has(Op::Area, &["1", "6"], &["m²: 4,046.856422"]);
        assert!(go(Op::Temperature, &["-300"]).is_err() && go(Op::AnyUnit, &["5 xx"]).is_err());
        has(Op::Dpi, &["1920", "1080", "24", "300"], &["91.787799", "16.256"]);
        has(Op::Aspect, &["1920", "1080", "1280"], &["Height: 720", "16:9"]);
        assert!(go(Op::PxToRem, &["24", "0"]).is_err());
    }

    #[test]
    fn maths() {
        has(Op::Percentage, &["15", "240"], &["15 % of 240: 36", "6.25 %", "240 + 15 %: 276"]);
        has(Op::PercentChange, &["80", "100"], &["Change: 25 %"]);
        has(Op::Ratio, &["1.5", "2"], &["3:4"]);
        has(Op::Proportion, &["3", "12", "5"], &["is to: 20"]);
        has(Op::Average, &["8 9 7,5 10"], &["Average: 8.625", "Median: 8.5"]);
        has(Op::Weighted, &["9 40\n8 60"], &["Average: 8.4"]);
        has(Op::Prime, &["360"], &["is not prime", "2^3 × 3^2 × 5", "Divisors: 24", "Next prime: 367", "Previous prime: 359"]);
        has(Op::Prime, &["2"], &["is prime"]);
        has(Op::GcdLcm, &["12 18 30"], &["divisor: 6", "multiple: 180"]);
        has(Op::Factorial, &["25"], &["15511210043330985984000000"]);
        assert_eq!(factorial(0), "1");
        has(Op::Logarithm, &["1000", "10"], &["log 10: 3\n"]);
        has(Op::Modulo, &["-17", "5"], &["never negative: 3", "JavaScript: -2", "Python: 3"]);
        has(Op::Quadratic, &["1", "-3", "2"], &["x1: 1\n", "x2: 2\n"]);
        has(Op::Quadratic, &["1", "2", "5"], &["-1 + 2i"]);
        has(Op::Quadratic, &["1", "0", "0"], &["x1: 0\n", "x2: 0\n"]);
        has(Op::Fraction, &["1/2 + 3/4"], &["Result: 5/4", "Mixed: 1 1/4", "Decimal: 1.25"]);
        has(Op::Fraction, &["1 1/2 / 0.75"], &["Result: 2\n"]);
        assert!(go(Op::Fraction, &["1/2 / 0"]).is_err() && go(Op::Quadratic, &["0"]).is_err());
        has(Op::Roman, &["2026"], &["MMXXVI"]);
        has(Op::Roman, &["mcmxciv"], &["1994"]);
        assert!(go(Op::Roman, &["IIII"]).is_err() && go(Op::Roman, &["4000"]).is_err());
    }

    #[test]
    fn numbers_in_words() {
        for (n, spanish, english) in [
            (0, "cero", "zero"),
            (21, "veintiuno", "twenty-one"),
            (100, "cien", "one hundred"),
            (101, "ciento uno", "one hundred one"),
            (1000, "mil", "one thousand"),
            (21_000, "veintiún mil", "twenty-one thousand"),
            (31_555, "treinta y un mil quinientos cincuenta y cinco", "thirty-one thousand five hundred fifty-five"),
            (1_000_000, "un millón", "one million"),
            (2_001_000_000, "dos mil un millones", "two billion one million"),
        ] {
            assert_eq!((words_es(n).as_str(), words_en(n).as_str()), (spanish, english));
        }
        assert_eq!(go(Op::NumberWords, &["-12.05"]).unwrap(), "menos doce punto cero cinco");
        assert_eq!(go(Op::AmountWords, &["1,234.5"]).unwrap(), "MIL DOSCIENTOS TREINTA Y CUATRO PESOS 50/100 M.N.");
        assert_eq!(go(Op::AmountWords, &["1000000", "0", "3"]).unwrap(), "UN MILLÓN DE EUROS 00/100");
        assert_eq!(go(Op::AmountWords, &["1", "0", "2"]).unwrap(), "UN DÓLAR 00/100");
        assert_eq!(go(Op::AmountWords, &["201", "0", "5"]).unwrap(), "DOSCIENTAS UNA LIBRAS 00/100");
        assert_eq!(go(Op::AmountWords, &["21.99", "1", "2"]).unwrap(), "TWENTY-ONE DOLLARS AND 99/100");
    }

    #[test]
    fn money_formulas() {
        has(Op::Compound, &["10000", "8", "10", "0", "3"], &["end: 22,196.40", "8.3 %"]);
        has(Op::Compound, &["0", "0", "1", "100", "3"], &["end: 1,200.00", "Interest: 0.00"]);
        has(Op::Cagr, &["10000", "18000", "5"], &["12.47 %"]);
        has(Op::Loan, &["100000", "12", "36"], &["payment: 3,321.43"]);
        has(Op::Loan, &["1200", "0", "12"], &["payment: 100.00", "Interest: 0.00"]);
        has(Op::Mortgage, &["2000000", "400000", "10", "20", "12000"], &["Loan payment: 15,440.35", "payment: 16,440.35"]);
        has(Op::Sip, &["2000", "10", "15"], &["end: 835,848.53"]);
        has(Op::SavingsGoal, &["50000", "5000", "24", "0"], &["month: 1,875.00"]);
        has(Op::Rule72, &["8"], &["9\n", "9.006468"]);
        has(Op::Discount, &["1200", "25", "10"], &["pay: 810.00", "32.5 %"]);
        has(Op::Tip, &["850", "15", "2"], &["pays: 488.75"]);
        has(Op::SplitBill, &["Ana Sofía 250\nLuis 400", "10"], &["Ana Sofía: 275.00", "Total: 715.00"]);
        has(Op::UnitPrice, &["A | 500 | 35\nB | 750 | 48"], &["Cheapest: B", "+9.38 %"]);
        has(Op::Vat, &["1160", "16", "1"], &["Without tax: 1,000.00", "Tax: 160.00"]);
        has(Op::Margin, &["60", "100"], &["price): 40 %", "cost): 66.67 %"]);
        has(Op::BreakEven, &["20000", "150", "70"], &["sell: 250"]);
        has(Op::Salary, &["20000", "4", "40", "5"], &["Year: 240,000.00", "Hour: 115.38"]);
        has(Op::Freelance, &[], &["hour: 426.09"]);
        assert!(go(Op::Roi, &["0", "1"]).is_err() && go(Op::Loan, &["1", "1", "0"]).is_err());
    }

    #[test]
    fn daily_life() {
        has(Op::Bmi, &["0", "70", "170"], &["index: 24.2", "normal", "53.5 - 72"]);
        has(Op::Calories, &["1", "30", "80", "180", "0"], &["At rest: 1,780", "2,136"]);
        has(Op::Fuel, &["350", "14", "0", "24"], &["Cost: 600.00", "Liters: 25"]);
        has(Op::Electricity, &["1200", "3", "2.5"], &["days): 270.00"]);
        has(Op::Pace, &["10", "52:30"], &["Per km: 5:15", "Marathon, at this pace: 3:41:31"]);
    }

    #[test]
    fn scientific() {
        let one = |text: &str, degrees| evaluate(text, degrees, &HashMap::new());
        for (text, expected) in [
            ("1 + 2 * 3", 7.0),
            ("-2^2", -4.0),
            ("2^3^2", 512.0),
            ("2^-1", 0.5),
            ("(1 + 2)(3)", 9.0),
            ("2pi", std::f64::consts::TAU),
            ("200 * 15%", 30.0),
            ("17 % 5", 2.0),
            ("5! / 3!", 20.0),
            ("sqrt(16) + cbrt(27)", 7.0),
            ("max(1, 5, 3)", 5.0),
            ("ncr(5, 2)", 10.0),
            ("2e3", 2000.0),
            ("6 ÷ 2 × 3", 9.0),
            ("log(8, 2)", 3.0),
        ] {
            assert!((one(text, false).unwrap() - expected).abs() < 1e-12, "{text}");
        }
        assert_eq!((one("sin(180)", true), one("cos(60)", true).map(|n| (n * 1e9).round())), (Ok(0.0), Ok(5e8)));
        for bad in ["", "1 +", "1/0", "sqrt(-1)", "x", "2 $", "tan(90)", "ncr(2, 5)"] {
            assert!(one(bad, true).is_err(), "{bad}");
        }
        assert!(one(&"(".repeat(100_000), false).is_err() && one(&"2^".repeat(100_000), false).is_err());
        assert_eq!(sheet("x = 3\n\nx * 2\nans + 1\ny", false), "x = 3\n\nx * 2 = 6\nans + 1 = 7\ny   ! I do not know: y");
    }

    #[test]
    fn writing_numbers() {
        assert_eq!(
            [show(0.1 + 0.2), show(-1234567.5), show(1e20), show(0.000012), show(-0.0)],
            ["0.3", "-1,234,567.5", "1 × 10^20", "0.000012", "0"]
        );
        assert_eq!([money(-0.001), money(1234.5)], ["0.00", "1,234.50"]);
    }
}
