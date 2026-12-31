//! JSON avanzado, CSV, estadística, SQL y datos de prueba.
use crate::lang::tr;
use crate::text::{below, json, natural, pretty};
use crate::tools::{Chart, DataFormat, Dialect, Op, Options};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

pub fn run(op: Op, text: &str, o: &Options) -> Result<String, String> {
    match op {
        Op::JsonTree => json(text).map(|value| pretty(&value, o)),
        Op::JsonSchema => {
            let mut schema = schema(&json(text)?);
            if let Value::Object(map) = &mut schema {
                map.shift_insert(0, "$schema".into(), "https://json-schema.org/draft/2020-12/schema".into());
            }
            Ok(pretty(&schema, o))
        }
        Op::JsonFlatten => {
            let mut flat = Map::new();
            flatten("", &json(text)?, &mut flat);
            Ok(pretty(&Value::Object(flat), o))
        }
        Op::JsonUnflatten => unflatten(&json(text)?).map(|value| pretty(&value, o)),
        Op::JsonPath => {
            let path = serde_json_path::JsonPath::parse(if o.query.trim().is_empty() { "$" } else { o.query.trim() })
                .map_err(|e| e.to_string())?;
            let value = json(text)?;
            Ok(pretty(&Value::Array(path.query(&value).all().into_iter().cloned().collect()), o))
        }
        Op::JsonToTypeScript => Ok(typescript(&json(text)?)),
        Op::Statistics => statistics(text),
        Op::JsonToCsv => write(&table_from_json(&json(text)?)?, o.output_delimiter),
        Op::ToSql => {
            let is_json = text.trim_start().starts_with(['[', '{']);
            let table = if is_json { table_from_json(&json(text)?)? } else { read(text, o)? };
            to_sql(&table, o)
        }
        Op::InClause => in_clause(text, o),
        _ => csv(op, text, o),
    }
}

/// Una tabla: la primera fila son los nombres de las columnas.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// El separador que parte más líneas en el mismo número de columnas.
fn guess(text: &str) -> char {
    let score = |delimiter: &char| {
        let mut reader =
            csv::ReaderBuilder::new().delimiter(*delimiter as u8).flexible(true).has_headers(false).from_reader(text.as_bytes());
        let widths: Vec<usize> = reader.records().take(20).filter_map(|record| Some(record.ok()?.len())).collect();
        let first = widths.first().copied().unwrap_or(0);
        if first < 2 {
            0
        } else {
            widths.iter().filter(|width| **width == first).count() * 100 / widths.len() * 100 + first.min(99)
        }
    };
    [',', ';', '\t', '|'].into_iter().rev().max_by_key(score).unwrap_or(',')
}

fn records(text: &str, o: &Options) -> Result<Vec<Vec<String>>, String> {
    let delimiter = o.input_delimiter.unwrap_or_else(|| guess(text));
    let mut reader =
        csv::ReaderBuilder::new().delimiter(delimiter as u8).flexible(true).has_headers(false).from_reader(text.as_bytes());
    let record =
        |record: csv::Result<csv::StringRecord>| record.map(|r| r.iter().map(String::from).collect()).map_err(|e| e.to_string());
    reader.records().map(record).collect()
}

pub fn read(text: &str, o: &Options) -> Result<Table, String> {
    let mut rows = records(text, o)?;
    if rows.is_empty() {
        return Err(tr("There are no rows", "No hay filas").into());
    }
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut header = if o.header { rows.remove(0) } else { Vec::new() };
    for i in header.len()..width {
        header.push(format!("{}{}", tr("column", "columna"), i + 1));
    }
    rows.iter_mut().for_each(|row| row.resize(width, String::new()));
    Ok(Table { header, rows })
}

/// Los nombres de las columnas, sin leerlo entero.
pub fn columns(text: &str, o: &Options) -> Vec<String> {
    let start = text.lines().take(20).collect::<Vec<_>>().join("\n");
    read(&start, o).map(|table| table.header).unwrap_or_default()
}

pub fn write(table: &Table, delimiter: char) -> Result<String, String> {
    let mut writer = csv::WriterBuilder::new().delimiter(delimiter as u8).from_writer(Vec::new());
    for row in std::iter::once(&table.header).chain(&table.rows) {
        writer.write_record(row).map_err(|e| e.to_string())?;
    }
    let bytes = writer.into_inner().map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&bytes).trim_end().into())
}

/// Una columna por su nombre o por su número, desde 1.
pub fn column(table: &Table, name: &str) -> Result<usize, String> {
    let name = name.trim();
    let by_name = table.header.iter().position(|column| column.trim().eq_ignore_ascii_case(name));
    let by_number = || name.parse::<usize>().ok().filter(|n| (1..=table.header.len()).contains(n)).map(|n| n - 1);
    by_name.or_else(by_number).ok_or_else(|| {
        format!(
            "{} «{name}». {} {}",
            tr("There is no column", "No hay columna"),
            tr("There are:", "Hay:"),
            table.header.join(", ")
        )
    })
}

/// Número escrito sin adornos; `007` o `1e999` son texto.
fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    let digits = text.trim_start_matches('-');
    let plain = digits.starts_with(|c: char| c.is_ascii_digit())
        && !(digits.len() > 1 && digits.starts_with('0') && !digits.starts_with("0."));
    text.parse().ok().filter(|n: &f64| plain && n.is_finite())
}

fn typed(text: &str) -> Value {
    match text.trim() {
        "" => Value::Null,
        "true" | "TRUE" | "True" => true.into(),
        "false" | "FALSE" | "False" => false.into(),
        // Leído como JSON conserva todas las cifras.
        clean if number(clean).is_some() => serde_json::from_str(clean).unwrap_or_else(|_| text.into()),
        _ => text.into(),
    }
}

fn csv(op: Op, text: &str, o: &Options) -> Result<String, String> {
    if op == Op::CsvValidate {
        return validate(text, o);
    }
    let mut table = read(text, o)?;
    let rows = table.rows.len();
    match op {
        Op::CsvTable => {
            let filter = o.filter.to_lowercase();
            table.rows.retain(|row| row.iter().any(|cell| cell.to_lowercase().contains(&filter)));
            if !o.column.trim().is_empty() {
                let column = column(&table, &o.column)?;
                table.rows.sort_by(|a, b| match (number(&a[column]), number(&b[column])) {
                    (Some(x), Some(y)) => x.total_cmp(&y),
                    (x, y) => y
                        .is_some()
                        .cmp(&x.is_some())
                        .then_with(|| natural(&a[column].to_lowercase()).cmp(&natural(&b[column].to_lowercase()))),
                });
                if o.descending {
                    table.rows.reverse();
                }
            }
        }
        // La dibuja la ventana; aquí solo se comprueban las columnas.
        Op::CsvChart => {
            chart(&table, o)?;
        }
        Op::CsvAnalyze => return Ok(analyze(&table)),
        Op::CsvClean => {
            let trim = |cell: &mut String| *cell = cell.split_whitespace().collect::<Vec<_>>().join(" ");
            table.header.iter_mut().chain(table.rows.iter_mut().flatten()).for_each(trim);
            let mut seen = HashSet::new();
            table.rows.retain(|row| row.iter().any(|cell| !cell.is_empty()) && seen.insert(row.clone()));
        }
        Op::CsvDuplicates if o.remove => {
            let mut seen = HashSet::new();
            table.rows.retain(|row| seen.insert(row.clone()));
        }
        Op::CsvDuplicates => {
            let mut lines: Vec<(&Vec<String>, Vec<usize>)> = Vec::new();
            let mut places = HashMap::new();
            for (i, row) in table.rows.iter().enumerate() {
                let place = *places.entry(row).or_insert_with(|| {
                    lines.push((row, Vec::new()));
                    lines.len() - 1
                });
                lines[place].1.push(i + 1 + usize::from(o.header));
            }
            let extra = rows - lines.len();
            let mut out = vec![format!("{}: {extra} / {rows}", tr("Repeated rows", "Filas repetidas"))];
            for (row, at) in lines.iter().filter(|(_, at)| at.len() > 1) {
                let at = at.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
                out.push(format!("{} × {}   ({} {at})", at.split(", ").count(), row.join(" | "), tr("rows", "filas")));
            }
            return Ok(out.join("\n"));
        }
        Op::CsvMissing => {
            let mut out = vec![format!("{}: {rows}", tr("Rows", "Filas"))];
            for (i, name) in table.header.iter().enumerate() {
                let empty = table.rows.iter().filter(|row| row[i].trim().is_empty()).count();
                out.push(format!(
                    "{name}: {empty} {} ({:.1} %)",
                    tr("empty", "vacías"),
                    100.0 * empty as f64 / rows.max(1) as f64
                ));
            }
            return Ok(out.join("\n"));
        }
        Op::CsvSplit => {
            let at = column(&table, &o.column)?;
            if o.separator.is_empty() {
                return Err(tr("Write the separator", "Escribe el separador").into());
            }
            let parts: Vec<Vec<String>> =
                table.rows.iter().map(|row| row[at].split(&o.separator).map(|part| part.trim().into()).collect()).collect();
            let width = parts.iter().map(Vec::len).max().unwrap_or(1);
            let name = table.header.remove(at);
            table.header.splice(at..at, (1..=width).map(|n| format!("{name} {n}")));
            for (row, mut parts) in table.rows.iter_mut().zip(parts) {
                parts.resize(width, String::new());
                row.splice(at..=at, parts);
            }
        }
        Op::CsvJoin => {
            let columns = o.column.split(',').map(|name| column(&table, name)).collect::<Result<Vec<_>, _>>()?;
            let first = *columns.first().ok_or_else(|| tr("Write the columns", "Escribe las columnas"))?;
            for row in std::iter::once(&mut table.header).chain(table.rows.iter_mut()) {
                let joined = columns
                    .iter()
                    .map(|i| row[*i].as_str())
                    .filter(|cell| !cell.is_empty())
                    .collect::<Vec<_>>()
                    .join(&o.separator);
                row[first] = joined;
                let mut i = 0;
                row.retain(|_| {
                    i += 1;
                    i - 1 == first || !columns.contains(&(i - 1))
                });
            }
        }
        Op::CsvToJson => {
            let cell = |cell: &String| if o.typed { typed(cell) } else { cell.as_str().into() };
            let object = |row: &Vec<String>| Value::Object(table.header.iter().cloned().zip(row.iter().map(cell)).collect());
            return Ok(pretty(&Value::Array(table.rows.iter().map(object).collect()), o));
        }
        Op::CsvDelimiter | Op::CsvFormat => {}
        _ => unreachable!("no es de datos"),
    }
    if !o.header {
        // Los nombres eran inventados.
        table.header = if table.rows.is_empty() { Vec::new() } else { table.rows.remove(0) };
    }
    write(&table, if op == Op::CsvDelimiter { o.output_delimiter } else { o.input_delimiter.unwrap_or_else(|| guess(text)) })
}

fn validate(text: &str, o: &Options) -> Result<String, String> {
    let rows = records(text, o)?;
    let Some(first) = rows.first() else { return Err(tr("There are no rows", "No hay filas").into()) };
    let mut problems = Vec::new();
    for (i, row) in rows.iter().enumerate().filter(|(_, row)| row.len() != first.len()) {
        problems.push(format!(
            "{} {}: {} {}, {} {}",
            tr("row", "fila"),
            i + 1,
            row.len(),
            tr("cells", "celdas"),
            tr("expected", "se esperaban"),
            first.len()
        ));
    }
    if o.header {
        let mut seen = HashSet::new();
        for (i, name) in first.iter().enumerate() {
            if name.trim().is_empty() {
                problems.push(format!("{} {}: {}", tr("column", "columna"), i + 1, tr("has no name", "no tiene nombre")));
            } else if !seen.insert(name.trim().to_lowercase()) {
                problems.push(format!("{}: {name}", tr("repeated column", "columna repetida")));
            }
        }
    }
    if !text.matches('"').count().is_multiple_of(2) {
        problems.push(tr("a quote is never closed", "hay una comilla sin cerrar").into());
    }
    if problems.is_empty() {
        let (rows, columns) = (rows.len() - usize::from(o.header), first.len());
        return Ok(format!(
            "{}: {rows} {}, {columns} {}",
            tr("Valid CSV", "CSV válido"),
            tr("rows", "filas"),
            tr("columns", "columnas")
        ));
    }
    Err(problems.join("\n"))
}

/// Valor en la posición `p` (de 0 a 1) de una lista ordenada, como PERCENTIL.INC de las hojas de cálculo.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    let at = p * (sorted.len() - 1) as f64;
    let (low, high) = (sorted[at.floor() as usize], sorted[at.ceil() as usize]);
    low + (high - low) * at.fract()
}

fn show(n: f64) -> String {
    let text = format!("{n:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

fn analyze(table: &Table) -> String {
    let mut out =
        vec![format!("{} {} · {} {}", table.rows.len(), tr("rows", "filas"), table.header.len(), tr("columns", "columnas"))];
    for (i, name) in table.header.iter().enumerate() {
        let cells: Vec<&str> = table.rows.iter().map(|row| row[i].trim()).filter(|cell| !cell.is_empty()).collect();
        let mut numbers: Vec<f64> = cells.iter().filter_map(|cell| number(cell)).collect();
        let empty = table.rows.len() - cells.len();
        let unique = cells.iter().collect::<HashSet<_>>().len();
        let is_number = !cells.is_empty() && numbers.len() == cells.len();
        let kind = if is_number { tr("number", "número") } else { tr("text", "texto") };
        out.push(format!("\n{name} · {kind}\n  {}: {unique} · {}: {empty}", tr("different", "distintos"), tr("empty", "vacías")));
        if is_number {
            numbers.sort_by(f64::total_cmp);
            let mean = numbers.iter().sum::<f64>() / numbers.len() as f64;
            let (q1, q3) = (percentile(&numbers, 0.25), percentile(&numbers, 0.75));
            let far = 1.5 * (q3 - q1);
            let outliers: Vec<String> =
                numbers.iter().filter(|n| **n < q1 - far || **n > q3 + far).take(10).map(|n| show(*n)).collect();
            out.push(format!(
                "  {}: {} · {}: {} · {}: {} · {}: {}",
                tr("min", "mín"),
                show(numbers[0]),
                tr("mean", "media"),
                show(mean),
                tr("median", "mediana"),
                show(percentile(&numbers, 0.5)),
                tr("max", "máx"),
                show(numbers[numbers.len() - 1])
            ));
            if !outliers.is_empty() {
                out.push(format!("  {}: {}", tr("far from the rest", "lejos del resto"), outliers.join(", ")));
            }
        } else {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            cells.iter().for_each(|cell| *counts.entry(cell).or_default() += 1);
            let mut counts: Vec<_> = counts.into_iter().collect();
            counts.sort_by_key(|count| std::cmp::Reverse(count.1));
            let top: Vec<String> = counts.iter().take(3).map(|(cell, n)| format!("{cell} ({n})")).collect();
            out.push(format!("  {}: {}", tr("most common", "más comunes"), top.join(", ")));
        }
    }
    out.join("\n")
}

fn statistics(text: &str) -> Result<String, String> {
    let parts = text.split(|c: char| c.is_whitespace() || matches!(c, ';' | ',')).filter(|part| !part.is_empty());
    let numbers = parts.map(|part| {
        part.parse()
            .ok()
            .filter(|n: &f64| n.is_finite())
            .ok_or_else(|| format!("{}: {part}", tr("Not a number", "No es un número")))
    });
    let mut numbers = numbers.collect::<Result<Vec<f64>, _>>()?;
    if numbers.is_empty() {
        return Err(tr("Write some numbers", "Escribe algunos números").into());
    }
    numbers.sort_by(f64::total_cmp);
    let count = numbers.len() as f64;
    let sum: f64 = numbers.iter().sum();
    let mean = sum / count;
    let squares: f64 = numbers.iter().map(|n| (n - mean).powi(2)).sum();
    let runs: Vec<&[f64]> = numbers.chunk_by(|a, b| a == b).collect();
    let most = runs.iter().map(|run| run.len()).max().unwrap_or(1);
    let mode = if most == 1 {
        tr("none", "ninguna").into()
    } else {
        runs.iter().filter(|run| run.len() == most).map(|run| show(run[0])).collect::<Vec<_>>().join(", ")
    };
    let at = |p| show(percentile(&numbers, p));
    let sample = |value: f64| if numbers.len() > 1 { show(value) } else { "-".into() };
    let rows = [
        (tr("Count", "Cantidad"), numbers.len().to_string()),
        (tr("Sum", "Suma"), show(sum)),
        (tr("Mean", "Media"), show(mean)),
        (tr("Median", "Mediana"), at(0.5)),
        (tr("Mode", "Moda"), mode),
        (tr("Minimum", "Mínimo"), show(numbers[0])),
        (tr("Maximum", "Máximo"), show(numbers[numbers.len() - 1])),
        (tr("Range", "Rango"), show(numbers[numbers.len() - 1] - numbers[0])),
        (tr("Standard deviation (sample)", "Desviación estándar (muestra)"), sample((squares / (count - 1.0)).sqrt())),
        (tr("Standard deviation (population)", "Desviación estándar (población)"), show((squares / count).sqrt())),
        (tr("Variance (sample)", "Varianza (muestra)"), sample(squares / (count - 1.0))),
        (tr("Variance (population)", "Varianza (población)"), show(squares / count)),
        ("P10", at(0.10)),
        ("P25 (Q1)", at(0.25)),
        ("P75 (Q3)", at(0.75)),
        ("P90", at(0.90)),
        ("P99", at(0.99)),
        (tr("Interquartile range", "Rango intercuartil"), show(percentile(&numbers, 0.75) - percentile(&numbers, 0.25))),
    ];
    Ok(rows.map(|(name, value)| format!("{name}: {value}")).join("\n"))
}

/// Nombre y valor de cada punto. Sin columna de valores, cuenta cuántas veces sale cada nombre.
pub fn chart(table: &Table, o: &Options) -> Result<Vec<(String, f64)>, String> {
    let names = if o.column.trim().is_empty() { 0 } else { column(table, &o.column)? };
    // Un histograma sin valores elegidos usa la columna de nombres.
    if o.values.trim().is_empty() && o.chart != Chart::Histogram {
        let mut points: Vec<(String, f64)> = Vec::new();
        let mut places = HashMap::new();
        for row in &table.rows {
            let place = *places.entry(&row[names]).or_insert_with(|| {
                points.push((row[names].clone(), 0.0));
                points.len() - 1
            });
            points[place].1 += 1.0;
        }
        return Ok(points);
    }
    let values = if o.values.trim().is_empty() { names } else { column(table, &o.values)? };
    let points: Vec<_> = table.rows.iter().filter_map(|row| Some((row[names].clone(), number(&row[values])?))).collect();
    if points.is_empty() {
        return Err(format!("{}: {}", tr("There are no numbers in", "No hay números en"), table.header[values]));
    }
    Ok(points)
}

fn schema(value: &Value) -> Value {
    let of = |kind: &str| Map::from_iter([("type".to_owned(), Value::from(kind))]);
    Value::Object(match value {
        Value::Null => of("null"),
        Value::Bool(_) => of("boolean"),
        Value::Number(n) if n.is_i64() || n.is_u64() => of("integer"),
        Value::Number(_) => of("number"),
        Value::String(_) => of("string"),
        Value::Array(items) => {
            let mut out = of("array");
            let mut kinds: Vec<Value> = Vec::new();
            // Una lista de objetos se describe como uno solo, con lo que tienen todos.
            let objects: Vec<&Map<String, Value>> = items.iter().filter_map(Value::as_object).collect();
            if !objects.is_empty() {
                kinds.push(object_schema(&objects));
            }
            for item in items.iter().filter(|item| !item.is_object()).map(schema) {
                if !kinds.contains(&item) {
                    kinds.push(item);
                }
            }
            match kinds.len() {
                0 => {}
                1 => drop(out.insert("items".into(), kinds.remove(0))),
                _ => drop(out.insert("items".into(), serde_json::json!({ "anyOf": kinds }))),
            }
            out
        }
        Value::Object(map) => return object_schema(&[map]),
    })
}

/// Los valores que tiene cada clave en varios objetos, y si está en todos.
fn keys<'a>(objects: &[&'a Map<String, Value>]) -> Vec<(&'a String, Vec<&'a Value>, bool)> {
    let mut out: Vec<(&String, Vec<&Value>, bool)> = Vec::new();
    for (key, value) in objects.iter().flat_map(|object| object.iter()) {
        match out.iter_mut().find(|row| row.0 == key) {
            Some(row) => row.1.push(value),
            None => out.push((key, vec![value], false)),
        }
    }
    out.iter_mut().for_each(|row| row.2 = row.1.len() == objects.len());
    out
}

fn object_schema(objects: &[&Map<String, Value>]) -> Value {
    let (mut properties, mut required) = (Map::new(), Vec::new());
    for (key, values, always) in keys(objects) {
        // Se aprovecha la descripción de una lista, que ya junta los tipos distintos.
        let list = schema(&Value::Array(values.into_iter().cloned().collect()));
        properties.insert(key.clone(), list["items"].clone());
        if always {
            required.push(key.as_str());
        }
    }
    serde_json::json!({ "type": "object", "properties": properties, "required": required })
}

fn typescript(value: &Value) -> String {
    fn name_for(key: &str, used: &mut HashSet<String>) -> String {
        let mut name = String::new();
        let mut upper = true;
        for c in key.chars() {
            if c.is_alphanumeric() {
                name.extend(if upper { c.to_uppercase().collect::<Vec<_>>() } else { vec![c] });
            }
            upper = !c.is_alphanumeric();
        }
        if name.is_empty() || name.starts_with(|c: char| c.is_numeric()) {
            name.insert_str(0, "Type");
        }
        let base = name.clone();
        for n in 2.. {
            if used.insert(name.clone()) {
                break;
            }
            name = format!("{base}{n}");
        }
        name
    }
    fn kind(key: &str, values: &[&Value], out: &mut Vec<String>, used: &mut HashSet<String>) -> String {
        let mut kinds: Vec<String> = Vec::new();
        let mut add = |kind: String| {
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        };
        for value in values {
            match value {
                Value::Null => add("null".into()),
                Value::Bool(_) => add("boolean".into()),
                Value::Number(_) => add("number".into()),
                Value::String(_) => add("string".into()),
                Value::Array(_) | Value::Object(_) => {}
            }
        }
        let lists: Vec<&Vec<Value>> = values.iter().filter_map(|value| value.as_array()).collect();
        if !lists.is_empty() {
            let items: Vec<&Value> = lists.into_iter().flatten().collect();
            let singular = key.strip_suffix('s').filter(|short| short.len() > 1).unwrap_or(key);
            let item = if items.is_empty() { "unknown".into() } else { kind(singular, &items, out, used) };
            add(if item.contains(' ') { format!("({item})[]") } else { format!("{item}[]") });
        }
        let objects: Vec<&Map<String, Value>> = values.iter().filter_map(|value| value.as_object()).collect();
        if !objects.is_empty() {
            let name = name_for(key, used);
            let place = out.len();
            out.push(String::new());
            let mut text = format!("export interface {name} {{\n");
            for (key, values, always) in keys(&objects) {
                let simple = !key.is_empty()
                    && !key.starts_with(|c: char| c.is_numeric())
                    && key.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '$'));
                let shown = if simple { key.clone() } else { Value::from(key.as_str()).to_string() };
                text += &format!("  {shown}{}: {};\n", if always { "" } else { "?" }, kind(key, &values, out, used));
            }
            out[place] = text + "}";
            add(name);
        }
        kinds.join(" | ")
    }
    let (mut out, mut used) = (Vec::new(), HashSet::from(["Root".to_owned()]));
    if value.is_object() {
        used.clear();
        kind("root", &[value], &mut out, &mut used);
    } else {
        let root = kind("item", &[value], &mut out, &mut used);
        out.insert(0, format!("export type Root = {root};"));
    }
    out.join("\n\n")
}

fn flatten(path: &str, value: &Value, out: &mut Map<String, Value>) {
    let inside = |key: &str| if path.is_empty() { key.to_owned() } else { format!("{path}.{key}") };
    match value {
        Value::Object(map) if !map.is_empty() => map.iter().for_each(|(key, value)| flatten(&inside(key), value, out)),
        Value::Array(list) if !list.is_empty() => {
            list.iter().enumerate().for_each(|(i, value)| flatten(&inside(&i.to_string()), value, out))
        }
        _ => drop(out.insert(path.into(), value.clone())),
    }
}

fn unflatten(value: &Value) -> Result<Value, String> {
    let Value::Object(flat) = value else { return Err(tr("It must be an object", "Debe ser un objeto").into()) };
    let mut root = Value::Object(Map::new());
    for (path, value) in flat {
        let mut place = &mut root;
        for key in path.split('.') {
            if place.is_null() {
                *place = Value::Object(Map::new());
            }
            let Value::Object(map) = place else { return Err(format!("{}: {path}", tr("Two keys clash", "Dos claves chocan"))) };
            place = map.entry(key).or_insert(Value::Null);
        }
        if !place.is_null() {
            return Err(format!("{}: {path}", tr("Two keys clash", "Dos claves chocan")));
        }
        *place = value.clone();
    }
    // Un objeto con las claves 0, 1, 2… era una lista.
    fn lists(value: &mut Value) {
        if let Value::Object(map) = value {
            map.values_mut().for_each(lists);
            let mut items: Vec<(usize, Value)> =
                map.iter().filter_map(|(key, value)| Some((key.parse().ok()?, value.clone()))).collect();
            items.sort_by_key(|item| item.0);
            if !map.is_empty() && items.len() == map.len() && items.iter().enumerate().all(|(i, item)| i == item.0) {
                *value = Value::Array(items.into_iter().map(|item| item.1).collect());
            }
        }
    }
    lists(&mut root);
    Ok(root)
}

fn table_from_json(value: &Value) -> Result<Table, String> {
    let one;
    let items = match value {
        Value::Array(items) => items,
        Value::Object(_) => {
            one = vec![value.clone()];
            &one
        }
        _ => return Err(tr("It must be a list of objects", "Debe ser una lista de objetos").into()),
    };
    let mut table = Table::default();
    let mut flat = Vec::new();
    for item in items {
        let mut row = Map::new();
        if !item.is_object() {
            return Err(tr("It must be a list of objects", "Debe ser una lista de objetos").into());
        }
        flatten("", item, &mut row);
        table.header.extend(row.keys().filter(|key| !table.header.contains(key)).cloned().collect::<Vec<_>>());
        flat.push(row);
    }
    let cell = |value: Option<&Value>| match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    };
    table.rows = flat.iter().map(|row| table.header.iter().map(|key| cell(row.get(key))).collect()).collect();
    Ok(table)
}

fn quote_name(name: &str, dialect: Dialect) -> String {
    match dialect {
        Dialect::MySql => format!("`{}`", name.replace('`', "``")),
        Dialect::SqlServer => format!("[{}]", name.replace(']', "]]")),
        Dialect::Postgres | Dialect::Sqlite => format!("\"{}\"", name.replace('"', "\"\"")),
    }
}

fn quote_text(text: &str, dialect: Dialect) -> String {
    let text = text.replace('\'', "''");
    match dialect {
        // MySQL también lee la barra invertida como escape.
        Dialect::MySql => format!("'{}'", text.replace('\\', "\\\\")),
        Dialect::SqlServer if !text.is_ascii() => format!("N'{text}'"),
        _ => format!("'{text}'"),
    }
}

fn to_sql(table: &Table, o: &Options) -> Result<String, String> {
    if o.table.trim().is_empty() {
        return Err(tr("Write the table name", "Escribe el nombre de la tabla").into());
    }
    let name = quote_name(o.table.trim(), o.dialect);
    let columns: Vec<String> = table.header.iter().map(|column| quote_name(column, o.dialect)).collect();
    // Una columna es de números solo si lo son todas sus celdas: si no, `007` perdería los ceros.
    let is_number: Vec<bool> = (0..columns.len())
        .map(|i| {
            let mut cells = table.rows.iter().map(|row| row[i].trim()).filter(|cell| !cell.is_empty()).peekable();
            cells.peek().is_some() && cells.all(|cell| number(cell).is_some())
        })
        .collect();
    let mut out = Vec::new();
    if o.create {
        let kind = |i: usize| {
            let whole = table.rows.iter().all(|row| row[i].trim().is_empty() || row[i].trim().parse::<i64>().is_ok());
            match (is_number[i], whole, o.dialect) {
                (true, true, Dialect::Sqlite) => "INTEGER",
                (true, true, _) => "BIGINT",
                (true, false, Dialect::Postgres) => "DOUBLE PRECISION",
                (true, false, Dialect::MySql) => "DOUBLE",
                (true, false, Dialect::Sqlite) => "REAL",
                (true, false, Dialect::SqlServer) => "FLOAT",
                (false, _, Dialect::SqlServer) => "NVARCHAR(MAX)",
                (false, ..) => "TEXT",
            }
        };
        let lines: Vec<String> = columns.iter().enumerate().map(|(i, column)| format!("  {column} {}", kind(i))).collect();
        out.push(format!("CREATE TABLE {name} (\n{}\n);", lines.join(",\n")));
    }
    // SQL Server no admite más de mil filas por instrucción.
    for rows in table.rows.chunks(500) {
        let cell = |(i, cell): (usize, &String)| match cell.trim() {
            "" => "NULL".into(),
            clean if is_number[i] => clean.to_owned(),
            _ => quote_text(cell, o.dialect),
        };
        let rows: Vec<String> =
            rows.iter().map(|row| format!("  ({})", row.iter().enumerate().map(cell).collect::<Vec<_>>().join(", "))).collect();
        out.push(format!("INSERT INTO {name} ({}) VALUES\n{};", columns.join(", "), rows.join(",\n")));
    }
    Ok(out.join("\n\n"))
}

fn in_clause(text: &str, o: &Options) -> Result<String, String> {
    let mut seen = HashSet::new();
    let items = text.split(['\n', ',']).map(|item| item.trim().trim_matches(['\'', '"'])).filter(|item| !item.is_empty());
    let items: Vec<&str> = items.filter(|item| seen.insert(*item)).collect();
    if items.is_empty() {
        return Err(tr("Write one value per line", "Escribe un valor por línea").into());
    }
    let numbers = o.typed && items.iter().all(|item| number(item).is_some());
    let items: Vec<String> =
        items.into_iter().map(|item| if numbers { item.into() } else { quote_text(item, o.dialect) }).collect();
    Ok(format!("IN ({})", items.join(", ")))
}

/// Los tipos de dato que sabe inventar.
pub const FIELDS: &str =
    "id, uuid, name, email, phone, city, country, company, date, datetime, integer, price, boolean, word, sentence, url, ip";

pub fn mock(o: &Options) -> Result<String, String> {
    const NAMES: [&str; 16] = [
        "Ana", "Luis", "María", "Diego", "Sofía", "Jorge", "Elena", "Pablo", "Emma", "Noah", "Olivia", "Liam", "Ava", "Ethan",
        "Mia", "Lucas",
    ];
    const LAST: [&str; 12] =
        ["García", "López", "Torres", "Ramírez", "Castillo", "Vega", "Smith", "Brown", "Miller", "Davis", "Wilson", "Moore"];
    const CITIES: [(&str, &str); 10] = [
        ("Monterrey", "México"),
        ("Bogotá", "Colombia"),
        ("Lima", "Perú"),
        ("Madrid", "España"),
        ("Santiago", "Chile"),
        ("Toronto", "Canada"),
        ("Dublin", "Ireland"),
        ("Berlin", "Germany"),
        ("Osaka", "Japan"),
        ("Nairobi", "Kenya"),
    ];
    const WORDS: [&str; 12] =
        ["cuarzo", "river", "luna", "stone", "nube", "paper", "faro", "cloud", "trigo", "amber", "coral", "maple"];
    let fields: Vec<(String, String)> = o
        .fields
        .split(',')
        .map(str::trim)
        .filter(|field| !field.is_empty())
        .map(|field| {
            let (name, kind) = field.split_once(':').unwrap_or((field, field));
            (name.trim().into(), kind.trim().to_lowercase())
        })
        .collect();
    if let Some((_, bad)) = fields.iter().find(|(_, kind)| !FIELDS.split(", ").any(|known| known == kind)) {
        return Err(format!("{} «{bad}». {} {FIELDS}", tr("I cannot make up", "No sé inventar"), tr("I can:", "Sé:")));
    }
    if fields.is_empty() {
        return Err(format!("{} {FIELDS}", tr("Write the columns:", "Escribe las columnas:")));
    }
    let today = chrono::Local::now().date_naive();
    let mut rows = Vec::new();
    for n in 1..=o.count {
        let (first, last, (city, country)) = (NAMES[below(NAMES.len())?], LAST[below(LAST.len())?], CITIES[below(CITIES.len())?]);
        let user = crate::text::slug(&format!("{first} {last}")).replace('-', ".");
        let mut row = Map::new();
        for (name, kind) in &fields {
            let day = today - chrono::Days::new(below(1500)? as u64);
            let value: Value = match kind.as_str() {
                "id" => n.into(),
                "uuid" => uuid::Uuid::new_v4().to_string().into(),
                "name" => format!("{first} {last}").into(),
                // Dominio reservado para ejemplos: nunca será el correo de nadie.
                "email" => format!("{user}{n}@example.com").into(),
                "phone" => format!("+1 555 01{:02}", below(100)?).into(),
                "city" => city.into(),
                "country" => country.into(),
                "company" => format!("{last} {}", ["Labs", "Group", "Studio", "Foods"][below(4)?]).into(),
                "date" => day.to_string().into(),
                "datetime" => format!("{day}T{:02}:{:02}:{:02}Z", below(24)?, below(60)?, below(60)?).into(),
                "integer" => below(1001)?.into(),
                "price" => serde_json::from_str(&format!("{}.{:02}", 1 + below(500)?, below(100)?)).map_err(|e| e.to_string())?,
                "boolean" => (below(2)? == 1).into(),
                "word" => WORDS[below(WORDS.len())?].into(),
                "sentence" => format!("{} {} {}.", WORDS[below(12)?], WORDS[below(12)?], WORDS[below(12)?]).into(),
                "url" => format!("https://example.com/{}/{n}", WORDS[below(12)?]).into(),
                // Bloque reservado para documentación.
                _ => format!("192.0.2.{}", below(256)?).into(),
            };
            row.insert(name.clone(), value);
        }
        rows.push(Value::Object(row));
    }
    let rows = Value::Array(rows);
    match o.data {
        DataFormat::Json => Ok(pretty(&rows, o)),
        DataFormat::Csv => write(&table_from_json(&rows)?, ','),
        DataFormat::Sql => to_sql(&table_from_json(&rows)?, o),
        DataFormat::TypeScript => Ok(format!("{}\n\nexport const data: Root = {};", typescript(&rows), pretty(&rows, o))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(op: Op, text: &str, o: Options) -> String {
        run(op, text, &o).unwrap()
    }

    fn d() -> Options {
        Options::default()
    }

    #[test]
    fn delimiters() {
        assert_eq!(guess("a;b;c\n1,5;2;3"), ';');
        assert_eq!(guess("a\tb\n1\t2"), '\t');
        assert_eq!(guess("sola\nuna"), ',');
        let out = go(Op::CsvDelimiter, "a\tb\n\"x,y\"\t2", Options { output_delimiter: ',', ..d() });
        assert_eq!(out, "a,b\n\"x,y\",2");
    }

    #[test]
    fn csv_and_json_go_and_return() {
        let csv = "id,código,ok,n\n1,007,true,12345678901234567890.5\n2,,false,";
        let json = go(Op::CsvToJson, csv, Options { indent: 0, ..d() });
        assert!(
            json.contains(r#""código": "007""#) && json.contains("12345678901234567890.5") && json.contains("null"),
            "{json}"
        );
        assert_eq!(go(Op::JsonToCsv, &json, d()), csv);
        assert_eq!(go(Op::JsonToCsv, r#"[{"a":{"b":1}},{"c":[2,3]}]"#, d()), "a.b,c.0,c.1\n1,,\n,2,3");
        assert!(run(Op::JsonToCsv, "[1]", &d()).is_err());
    }

    #[test]
    fn table_tools() {
        let csv = "n,v\nb,10\na,9\nb,10\nc,";
        assert_eq!(go(Op::CsvTable, csv, Options { column: "v".into(), ..d() }), "n,v\na,9\nb,10\nb,10\nc,");
        assert_eq!(go(Op::CsvTable, csv, Options { filter: "A".into(), ..d() }), "n,v\na,9");
        assert_eq!(go(Op::CsvDuplicates, csv, Options { remove: true, ..d() }), "n,v\nb,10\na,9\nc,");
        assert!(go(Op::CsvDuplicates, csv, d()).contains("2 × b | 10   (rows 2, 4)"));
        assert!(go(Op::CsvMissing, csv, d()).contains("v: 1 empty (25.0 %)"));
        assert_eq!(go(Op::CsvClean, " a , b\n x  y ,1\n,\nx y,1", d()), "a,b\nx y,1");
        let split = Options { column: "n".into(), separator: "-".into(), ..d() };
        assert_eq!(go(Op::CsvSplit, "id,n\n1,a-b\n2,c", split), "id,n 1,n 2\n1,a,b\n2,c,");
        let join = Options { column: "a, c".into(), separator: " ".into(), ..d() };
        assert_eq!(go(Op::CsvJoin, "a,b,c\n1,2,3", join), "a c,b\n1 3,2");
        assert_eq!(go(Op::CsvFormat, "1,2\n3,4", Options { header: false, ..d() }), "1,2\n3,4");
        assert!(run(Op::CsvSplit, csv, &Options { column: "zz".into(), ..d() }).unwrap_err().contains("n, v"));
    }

    #[test]
    fn csv_problems() {
        let error = run(Op::CsvValidate, "a,a\n1\n2,3", &d()).unwrap_err();
        assert!(error.contains("row 2: 1") && error.contains("repeated"), "{error}");
        assert_eq!(go(Op::CsvValidate, "a,b\n1,2", d()), "Valid CSV: 1 rows, 2 columns");
        assert!(go(Op::CsvAnalyze, "a\n1\n2\n3\n2\n99", d()).contains("far from the rest: 99"));
    }

    #[test]
    fn numbers() {
        let out = go(Op::Statistics, "2, 4 4\n4 5 5 7 9", d());
        for line in
            ["Mean: 5", "Median: 4.5", "Mode: 4", "Standard deviation (population): 2", "Standard deviation (sample): 2.13809"]
        {
            assert!(out.contains(line), "{line}\n{out}");
        }
        assert!(run(Op::Statistics, "1 dos", &d()).is_err());
        assert!(go(Op::Statistics, "5", d()).contains("(sample): -"));
    }

    #[test]
    fn json_shapes() {
        let nested = r#"{"a":{"b":[1,{"c":null}]},"d":[]}"#;
        let flat = go(Op::JsonFlatten, nested, d());
        assert!(flat.contains(r#""a.b.1.c": null"#), "{flat}");
        assert_eq!(json(&go(Op::JsonUnflatten, &flat, d())).unwrap(), json(nested).unwrap());
        assert!(run(Op::JsonUnflatten, r#"{"a":1,"a.b":2}"#, &d()).is_err());
        let path = Options { query: "$.x[?@.n > 1].s".into(), ..d() };
        assert_eq!(
            json(&go(Op::JsonPath, r#"{"x":[{"n":1,"s":"a"},{"n":2.5,"s":"b"}]}"#, path)).unwrap(),
            json(r#"["b"]"#).unwrap()
        );
        let schema = json(&go(Op::JsonSchema, r#"[{"a":1,"b":"x"},{"a":2.5}]"#, d())).unwrap();
        assert_eq!(schema["items"]["required"], json(r#"["a"]"#).unwrap());
        assert_eq!(schema["items"]["properties"]["b"]["type"], "string");
    }

    #[test]
    fn typescript_types() {
        let out = go(Op::JsonToTypeScript, r#"{"users":[{"id":1,"full name":null},{"id":2,"x":[]}],"n":[1,"a"]}"#, d());
        for part in [
            "interface Root {\n  users: User[];\n  n: (number | string)[];",
            "\"full name\"?: null;",
            "x?: unknown[];",
            "id: number;",
        ] {
            assert!(out.contains(part), "{part}\n{out}");
        }
        assert!(go(Op::JsonToTypeScript, "[1]", d()).contains("type Root = number[];"));
    }

    #[test]
    fn sql() {
        let o = |dialect| Options { dialect, table: "t".into(), create: true, ..d() };
        let out = go(Op::ToSql, "id,n\n1,O'Neil\n2,", o(Dialect::Postgres));
        assert_eq!(
            out,
            "CREATE TABLE \"t\" (\n  \"id\" BIGINT,\n  \"n\" TEXT\n);\n\nINSERT INTO \"t\" (\"id\", \"n\") VALUES\n  (1, 'O''Neil'),\n  (2, NULL);"
        );
        assert!(go(Op::ToSql, r#"[{"a":"\\' OR 1"}]"#, o(Dialect::MySql)).contains(r"('\\'' OR 1')"));
        assert!(go(Op::ToSql, "z\n01\n2", o(Dialect::Sqlite)).contains("('01')"));
        assert_eq!(go(Op::InClause, "1\n2\n2", d()), "IN (1, 2)");
        assert_eq!(go(Op::InClause, "1\na'b", d()), "IN ('1', 'a''b')");
    }

    #[test]
    fn made_up_data() {
        let o = |data| Options { data, count: 5, fields: FIELDS.into(), table: "t".into(), ..d() };
        let rows = json(&mock(&o(DataFormat::Json)).unwrap()).unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 5);
        assert!(rows[0]["email"].as_str().unwrap().ends_with("@example.com") && rows[4]["id"] == 5);
        assert_eq!(mock(&o(DataFormat::Csv)).unwrap().lines().count(), 6);
        assert!(mock(&o(DataFormat::Sql)).unwrap().contains("INSERT INTO"));
        assert!(mock(&o(DataFormat::TypeScript)).unwrap().contains("const data: Root = ["));
        assert!(mock(&Options { fields: "x:nada".into(), ..d() }).is_err());
    }

    #[test]
    fn chart_points() {
        let table = read("c,n\na,1\nb,x\na,3", &d()).unwrap();
        assert_eq!(chart(&table, &d()).unwrap(), [("a".into(), 2.0), ("b".into(), 1.0)]);
        assert_eq!(chart(&table, &Options { values: "n".into(), ..d() }).unwrap(), [("a".into(), 1.0), ("a".into(), 3.0)]);
    }
}
