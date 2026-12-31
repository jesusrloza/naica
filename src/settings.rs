//! Los ajustes de cada herramienta de texto, datos y desarrollo.
use crate::forms::{self, Input};
use crate::lang::tr;
use crate::theme::{self, Palette, Springy};
use crate::tools::{Chart, DataFormat, Dialect, Language, Op, Options, Panel, Unit};
use crate::{data, dev};
use eframe::egui::accesskit::Role;
use eframe::egui::{
    Color32, ComboBox, DragValue, Grid, Id, Margin, RichText, Sense, Slider, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo, vec2,
};

pub fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str, width: f32) {
    let label = theme::caption(ui, label);
    ui.add(TextEdit::singleline(value).hint_text(hint).desired_width(width).margin(Margin::symmetric(8, 7)))
        .labelled_by(label.id);
}

fn pick<T: PartialEq + Copy>(ui: &mut Ui, label: &str, value: &mut T, options: &[(T, &str)]) {
    theme::choices(ui, label, value, options);
}

fn number(ui: &mut Ui, label: &str, value: &mut usize, low: usize, high: usize) {
    let label = theme::caption(ui, label);
    ui.add(DragValue::new(value).range(low..=high)).labelled_by(label.id);
}

fn secret(ui: &mut Ui, label: &str, value: &mut String, width: f32) {
    let label = theme::caption(ui, label);
    ui.add(TextEdit::singleline(value).password(true).desired_width(width).margin(Margin::symmetric(8, 7))).labelled_by(label.id);
}

pub fn indent(ui: &mut Ui, o: &mut Options) {
    let options = [(2, tr("2 spaces", "2 espacios")), (4, tr("4 spaces", "4 espacios")), (0, tr("Tab", "Tabulador"))];
    pick(ui, tr("Indent", "Sangría"), &mut o.indent, &options);
}

fn dialect(ui: &mut Ui, o: &mut Options) {
    let options = [
        (Dialect::Postgres, "PostgreSQL"),
        (Dialect::MySql, "MySQL"),
        (Dialect::Sqlite, "SQLite"),
        (Dialect::SqlServer, "SQL Server"),
    ];
    pick(ui, "", &mut o.dialect, &options);
}

/// Una columna del CSV que se ha pegado.
fn column(ui: &mut Ui, label: &str, value: &mut String, none: &str, columns: &[String]) {
    theme::caption(ui, label);
    let shown = if value.is_empty() { none.to_owned() } else { value.clone() };
    ComboBox::from_id_salt(label).selected_text(shown).show_ui(ui, |ui| {
        ui.tap_value(value, String::new(), none);
        for name in columns {
            ui.tap_value(value, name.clone(), name);
        }
    });
}

fn csv(ui: &mut Ui, o: &mut Options) {
    let options =
        [(None, tr("Automatic", "Automático")), (Some(','), ","), (Some(';'), ";"), (Some('\t'), "Tab"), (Some('|'), "|")];
    pick(ui, tr("Separator", "Separador"), &mut o.input_delimiter, &options);
    ui.checkbox(&mut o.header, tr("The first row has the names", "La primera fila tiene los nombres"));
    ui.end_row();
}

pub fn show(ui: &mut Ui, op: Op, o: &mut Options, columns: &[String], p: &Palette) {
    let anyone = tr("(choose)", "(elige)");
    match op {
        Op::ExtractUrls
        | Op::ExtractEmails
        | Op::ExtractPhones
        | Op::ExtractNumbers
        | Op::ExtractHashtags
        | Op::ExtractMentions => {
            ui.checkbox(&mut o.unique, tr("Without repeats", "Sin repetir"));
        }
        Op::RepeatedPhrases => number(ui, tr("Words in the phrase", "Palabras de la frase"), &mut o.phrase, 2, 10),
        Op::Redact => {
            let hint = tr("names, addresses…", "nombres, direcciones…");
            field(
                ui,
                tr("Also these words, separated by commas", "También estas palabras, separadas por comas"),
                &mut o.find,
                hint,
                280.0,
            );
        }
        Op::Lorem => {
            number(ui, tr("How many", "Cuántos"), &mut o.count, 1, 1000);
            let units = [
                (Unit::Words, tr("Words", "Palabras")),
                (Unit::Sentences, tr("Sentences", "Oraciones")),
                (Unit::Paragraphs, tr("Paragraphs", "Párrafos")),
            ];
            pick(ui, "", &mut o.unit, &units);
        }
        Op::Diff => {
            ui.checkbox(&mut o.ignore_case, tr("Ignore case", "Ignorar mayúsculas"));
            ui.checkbox(&mut o.ignore_spaces, tr("Ignore spaces", "Ignorar espacios"));
        }
        Op::UnicodeEscape | Op::CodePoints | Op::Binary | Op::Ascii | Op::Octal | Op::Base32 | Op::Morse => {
            pick(
                ui,
                "",
                &mut o.decode,
                &[(false, tr("Text to code", "Texto a código")), (true, tr("Code to text", "Código a texto"))],
            );
        }
        Op::YamlToJson => {
            pick(ui, "", &mut o.decode, &[(false, tr("YAML to JSON", "YAML a JSON")), (true, tr("JSON to YAML", "JSON a YAML"))]);
            indent(ui, o);
        }
        Op::NumberBase => {
            for (label, value) in
                [(tr("From base", "De base"), &mut o.base), (tr("Also to base", "También a base"), &mut o.target)]
            {
                let label = theme::caption(ui, label);
                ui.add(DragValue::new(value).range(2..=36)).labelled_by(label.id);
            }
        }
        Op::Thread => number(ui, tr("Characters per post", "Caracteres por mensaje"), &mut o.limit, 30, 10_000),
        Op::JsonPath => {
            field(ui, "JSONPath", &mut o.query, "$.users[?@.age > 30].name", 380.0);
            indent(ui, o);
        }
        Op::JsonSchema | Op::JsonFlatten | Op::JsonUnflatten | Op::YamlFormat | Op::HtmlFormat | Op::CssFormat => indent(ui, o),
        Op::SqlFormat => {
            indent(ui, o);
            ui.checkbox(&mut o.uppercase, tr("Keywords in capitals", "Palabras clave en mayúsculas"));
        }
        Op::XmlFormat => {
            ui.checkbox(&mut o.minify, tr("On one line", "En una línea"));
            if !o.minify {
                indent(ui, o);
            }
        }
        Op::CsvAnalyze | Op::CsvClean | Op::CsvMissing | Op::CsvValidate | Op::CsvFormat => csv(ui, o),
        Op::CsvTable => {
            csv(ui, o);
            column(ui, tr("Sort by", "Ordenar por"), &mut o.column, tr("(as it comes)", "(como viene)"), columns);
            ui.checkbox(&mut o.descending, tr("Descending", "Descendente"));
            field(ui, tr("Only rows with", "Solo filas con"), &mut o.filter, tr("all", "todas"), 160.0);
        }
        Op::CsvChart => {
            csv(ui, o);
            let kinds = [
                (Chart::Bars, tr("Bars", "Barras")),
                (Chart::Line, tr("Line", "Línea")),
                (Chart::Points, tr("Points", "Puntos")),
                (Chart::Histogram, tr("Histogram", "Histograma")),
                (Chart::Pie, tr("Pie", "Pastel")),
            ];
            pick(ui, "", &mut o.chart, &kinds);
            ui.end_row();
            if o.chart != Chart::Histogram {
                column(ui, tr("Names", "Nombres"), &mut o.column, tr("(first column)", "(primera columna)"), columns);
            }
            column(ui, tr("Values", "Valores"), &mut o.values, tr("(count rows)", "(contar filas)"), columns);
        }
        Op::CsvDuplicates => {
            csv(ui, o);
            pick(ui, "", &mut o.remove, &[(false, tr("Show them", "Verlas")), (true, tr("Remove them", "Quitarlas"))]);
        }
        Op::CsvSplit => {
            csv(ui, o);
            column(ui, tr("Column", "Columna"), &mut o.column, anyone, columns);
            field(ui, tr("Split at", "Cortar en"), &mut o.separator, "", 60.0);
        }
        Op::CsvJoin => {
            csv(ui, o);
            field(
                ui,
                tr("Columns, separated by commas", "Columnas, separadas por comas"),
                &mut o.column,
                &columns.join(", "),
                240.0,
            );
            field(ui, tr("Join with", "Unir con"), &mut o.separator, "", 60.0);
        }
        Op::CsvToJson => {
            csv(ui, o);
            ui.checkbox(&mut o.typed, tr("Recognize numbers and true/false", "Reconocer números y true/false"));
            indent(ui, o);
        }
        Op::JsonToCsv | Op::CsvDelimiter => {
            if op == Op::CsvDelimiter {
                csv(ui, o);
            }
            let options = [(',', ","), (';', ";"), ('\t', "Tab"), ('|', "|")];
            pick(ui, tr("New separator", "Separador nuevo"), &mut o.output_delimiter, &options);
        }
        Op::ToSql => {
            dialect(ui, o);
            field(ui, tr("Table", "Tabla"), &mut o.table, "items", 120.0);
            ui.checkbox(&mut o.create, tr("With CREATE TABLE", "Con CREATE TABLE"));
        }
        Op::InClause => {
            dialect(ui, o);
            ui.checkbox(&mut o.typed, tr("Numbers without quotes", "Números sin comillas"));
        }
        Op::Mock => {
            let formats = [
                (DataFormat::Json, "JSON"),
                (DataFormat::Csv, "CSV"),
                (DataFormat::Sql, "SQL"),
                (DataFormat::TypeScript, "TypeScript"),
            ];
            pick(ui, "", &mut o.data, &formats);
            number(ui, tr("Rows", "Filas"), &mut o.count, 1, 10_000);
            if o.data == DataFormat::Sql {
                field(ui, tr("Table", "Tabla"), &mut o.table, "items", 120.0);
                dialect(ui, o);
            }
            ui.end_row();
            field(ui, tr("Columns", "Columnas"), &mut o.fields, "id, name, email", 480.0);
            ui.end_row();
            let help = tr("Rename with name:type. Types:", "Cambia el nombre con nombre:tipo. Tipos:");
            ui.label(RichText::new(format!("{help} {}", data::FIELDS)).size(13.0).color(p.muted));
        }
        Op::RegexTest | Op::RegexExtract | Op::RegexSplit => {
            field(ui, "Regex", &mut o.find, r"(\w+)@(\w+)", 300.0);
            if op == Op::RegexTest {
                field(ui, tr("Replace with", "Reemplazar por"), &mut o.replace, "$1", 160.0);
            }
            ui.checkbox(&mut o.ignore_case, tr("Ignore case", "Ignorar mayúsculas"));
        }
        Op::Commit | Op::Branch => {
            theme::caption(ui, tr("Kind", "Tipo"));
            ComboBox::from_id_salt("commit").selected_text(o.commit.as_str()).show_ui(ui, |ui| {
                for kind in dev::COMMITS {
                    ui.tap_value(&mut o.commit, kind.into(), kind);
                }
            });
            if op == Op::Commit {
                field(ui, tr("Part of the project", "Parte del proyecto"), &mut o.scope, tr("optional", "opcional"), 140.0);
                ui.checkbox(&mut o.breaking, tr("Breaks compatibility", "Rompe la compatibilidad"));
            }
        }
        Op::UrlClean => {
            let what = [(false, tr("All trackers", "Todos los rastreadores")), (true, tr("Only the UTM", "Solo los UTM"))];
            pick(ui, tr("Remove", "Quitar"), &mut o.utm_only, &what);
        }
        Op::SemverCompare => field(ui, tr("Range", "Rango"), &mut o.query, "^1.2.0 || >=3", 240.0),
        Op::UtmBuild => {
            let names = [
                tr("Source", "Origen"),
                tr("Medium", "Medio"),
                tr("Campaign", "Campaña"),
                tr("Term", "Término"),
                tr("Content", "Contenido"),
            ];
            for ((name, value), hint) in names.into_iter().zip(&mut o.utm).zip(["newsletter", "email", "2026", "", ""]) {
                field(ui, name, value, hint, 120.0);
            }
        }
        Op::RequestCode => {
            let languages = [
                (Language::Curl, "curl"),
                (Language::Fetch, "fetch"),
                (Language::Axios, "axios"),
                (Language::HttPie, "HTTPie"),
                (Language::Python, "Python"),
                (Language::Go, "Go"),
                (Language::Php, "PHP"),
            ];
            pick(ui, "", &mut o.language, &languages);
        }
        Op::SubnetSplit => {
            let label = ui.label(tr("Into networks of", "En redes de"));
            ui.add(DragValue::new(&mut o.prefix).range(0..=32).prefix("/")).labelled_by(label.id);
        }
        Op::Hex => {
            let label = ui.label(tr("From byte", "Desde el byte"));
            ui.add(DragValue::new(&mut o.offset).speed(16.0)).labelled_by(label.id);
            field(ui, tr("Find", "Buscar"), &mut o.find, tr("text, or 0x89 50", "texto, o 0x89 50"), 200.0);
        }
        Op::Scientific => {
            pick(ui, "", &mut o.degrees, &[(true, tr("Degrees", "Grados")), (false, tr("Radians", "Radianes"))]);
        }
        Op::EncryptFile | Op::DecryptFile => {
            secret(ui, tr("Password", "Contraseña"), &mut o.password, 200.0);
            if op == Op::EncryptFile {
                secret(ui, tr("Again", "Otra vez"), &mut o.again, 200.0);
            }
        }
        _ => {}
    }
}

/// Los campos de un formulario. Junto a una vista previa no caben dos columnas: el nombre va encima.
pub fn form(ui: &mut Ui, op: Op, values: &mut [String], stacked: bool) {
    let rows = |ui: &mut Ui| {
        let now = values.to_vec();
        for (i, (field, value)) in forms::fields(op).iter().zip(values).enumerate() {
            if !forms::shown(op, i, &now) {
                continue;
            }
            let help = field.help(op);
            let label = if matches!(field.input, Input::Check) {
                // En dos columnas, la casilla va bajo los demás campos.
                if stacked { ui.scope_id() } else { ui.label("").id }
            } else {
                theme::caption_help(ui, field.name(), help).id
            };
            input(ui, op, i, field, value, label, help);
            ui.end_row();
        }
    };
    if stacked {
        ui.vertical(rows).inner
    } else {
        Grid::new(("form", op)).num_columns(2).spacing([14.0, 8.0]).show(ui, rows).inner
    }
}

fn input(ui: &mut Ui, op: Op, i: usize, field: &forms::Field, value: &mut String, label: Id, help: Option<&str>) {
    let width = ui.available_width().min(320.0);
    let margin = Margin::symmetric(8, 7);
    // Una fecha vacía es la de hoy.
    let is_date = op.panel() == Panel::Dates || op.panel() == Panel::Papers && i == 3;
    let hint = match i {
        0 if op.opens_pdf() && op.has_areas() => tr("drag over the page", "arrastra en la página"),
        0 if op.has_areas() => tr("drag over the image", "arrastra en la imagen"),
        0 if op == Op::PdfOrganize => "3, 1, 2+90",
        _ if is_date && field.value.is_empty() => tr("today", "hoy"),
        _ => "",
    };
    let combo = |ui: &mut Ui, value: &mut String, names: &mut dyn Iterator<Item = &'static str>| {
        let names: Vec<_> = names.collect();
        let mut chosen = value.parse().unwrap_or(0);
        let shown = names.get(chosen).copied().unwrap_or("");
        let combo = ComboBox::from_id_salt((op, i)).selected_text(shown).width(width.min(200.0)).show_ui(ui, |ui| {
            for (n, name) in names.iter().enumerate() {
                ui.tap_value(&mut chosen, n, *name);
            }
        });
        combo.response.labelled_by(label);
        *value = chosen.to_string();
    };
    match &field.input {
        Input::Short => {
            drop(ui.add(TextEdit::singleline(value).hint_text(hint).desired_width(width).margin(margin)).labelled_by(label))
        }
        Input::Secret => {
            drop(ui.add(TextEdit::singleline(value).password(true).desired_width(width).margin(margin)).labelled_by(label))
        }
        Input::Lines => {
            let mut edit = TextEdit::multiline(value).hint_text(hint).desired_rows(3);
            let mut tall = 130.0;
            if op == Op::Playground {
                edit = edit.code_editor();
            }
            if op == Op::Latex {
                tall = (ui.available_height() - 8.0).max(260.0);
                edit = edit.code_editor().desired_rows(20);
            }
            let edit = edit.desired_width(ui.available_width().min(480.0));
            // Un texto largo no debe empujar el resultado fuera de la ventana.
            let area = eframe::egui::ScrollArea::vertical().id_salt((op, i)).min_scrolled_height(tall).max_height(tall);
            area.show(ui, |ui| ui.add(edit.margin(margin)).labelled_by(label));
        }
        Input::Color => {
            ui.horizontal(|ui| {
                ui.add(TextEdit::singleline(value).desired_width(90.0).margin(margin)).labelled_by(label);
                if let Ok(color) = Color32::from_hex(value) {
                    let mut rgb = [color.r(), color.g(), color.b()];
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        *value = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                    }
                }
                #[cfg(target_os = "linux")]
                pipette(ui, op, i, value);
            });
        }
        Input::Check => {
            let mut on = value == "1";
            ui.horizontal(|ui| {
                let check = ui.checkbox(&mut on, field.name());
                if let Some(help) = help {
                    theme::help(ui, &check.on_hover_text(help), help);
                }
            });
            *value = if on { "1" } else { "0" }.into();
        }
        Input::Picture => {
            ui.horizontal(|ui| {
                if ui.tap(tr("Choose…", "Elegir…")).labelled_by(label).clicked()
                    && let Some(path) = rfd::FileDialog::new().pick_file()
                {
                    *value = path.display().to_string();
                }
                if !value.is_empty() {
                    if ui.tap(tr("Remove", "Quitar")).clicked() {
                        value.clear();
                    }
                    ui.add(eframe::egui::Label::new(crate::files::name(std::path::Path::new(value))).truncate());
                }
            });
        }
        Input::Ink => ink(ui, value),
        Input::Choice(options) => combo(ui, value, &mut options.iter().map(|(english, spanish)| tr(english, spanish))),
        Input::Range(low, high) => {
            let mut n = forms::parse(value).unwrap_or(*low);
            // Con pocos números entre los dos, hacen falta decimales.
            let step = if high - low <= 10.0 { 0.01 } else { 1.0 };
            ui.spacing_mut().slider_width = 130.0;
            if ui
                .add(Slider::new(&mut n, *low..=*high).step_by(step).max_decimals(if step < 1.0 { 2 } else { 0 }))
                .labelled_by(label)
                .changed()
            {
                *value = ((n * 100.0).round() / 100.0).to_string();
            }
        }
        Input::Unit(units) => combo(ui, value, &mut units.iter().map(|unit| unit.0)),
    }
}

/// El color de cualquier punto de la pantalla. Lo pregunta el escritorio, y se espera aparte para no parar la ventana.
#[cfg(target_os = "linux")]
fn pipette(ui: &mut Ui, op: Op, i: usize, value: &mut String) {
    type Picked = Option<Result<[u8; 3], String>>;
    let id = Id::unique(("pipette", op, i));
    let label = tr("Pick a color from the screen", "Tomar un color de la pantalla");
    let picked = ui.data(|data| data.get_temp::<Picked>(id)).flatten();
    if let Some(Ok([r, g, b])) = picked {
        *value = format!("#{r:02X}{g:02X}{b:02X}");
        ui.data_mut(|data| data.insert_temp::<Picked>(id, None));
    }
    if crate::editor::button(ui, lucide_icons::Icon::Pipette, label, false, true) {
        let ctx = ui.ctx().clone();
        ctx.data_mut(|data| data.insert_temp::<Picked>(id, None));
        std::thread::spawn(move || {
            ctx.data_mut(|data| data.insert_temp::<Picked>(id, crate::record::portal::pick_color().transpose()));
            ctx.request_repaint();
        });
    }
    if let Some(Err(e)) = picked {
        ui.label(e);
    }
}

/// Un papel donde dibujar con el ratón, el dedo o un lápiz.
fn ink(ui: &mut Ui, value: &mut String) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width().min(320.0), 100.0), Sense::drag());
    ui.painter().rect_filled(rect, 6, Color32::WHITE);
    ui.painter().rect_stroke(rect, 6, Stroke::new(1.0, Color32::GRAY), StrokeKind::Inside);
    for stroke in crate::press::strokes(value) {
        let points: Vec<_> = stroke.into_iter().map(|(x, y)| rect.min + vec2(x, y)).collect();
        ui.painter().line(points, Stroke::new(2.0, Color32::from_rgb(27, 42, 107)));
    }
    if response.drag_started() && !value.is_empty() {
        value.push(';');
    }
    if let Some(at) = response.interact_pointer_pos().filter(|_| response.dragged()) {
        let at = rect.clamp(at) - rect.min;
        let next = format!("{:.1},{:.1}", at.x, at.y);
        if !value.ends_with(&next) {
            value.push(' ');
            value.push_str(&next);
        }
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Unknown, true, tr("Draw your signature", "Dibuja tu firma")));
    response.on_hover_cursor(eframe::egui::CursorIcon::Crosshair);
    if !value.is_empty() && ui.tap(tr("Clear", "Borrar")).clicked() {
        value.clear();
    }
}

/// Un ejemplo de lo que espera cada una.
pub fn hint(op: Op) -> &'static str {
    match op {
        Op::Cron => "*/15 9-18 * * MON-FRI",
        Op::Chmod => "755\nrwxr-xr-x\nu=rwx,go=rx",
        Op::Subnet | Op::SubnetSplit => "192.168.1.0/24",
        Op::RangeToCidr => "10.0.0.1 - 10.0.0.20",
        Op::Ipv6 => "2001:db8::1/64",
        Op::IpConvert => "192.168.1.1\n3232235777\n0xC0A80101",
        Op::SemverCompare => "1.2.0\n1.10.0\n2.0.0-beta.1",
        Op::SemverParse => "1.2.3-beta.1+build.5",
        Op::Gitignore => "node, python, macos",
        Op::Commit => tr("add dark theme\n\nMore detail, if needed", "añadir tema oscuro\n\nMás detalle, si hace falta"),
        Op::Branch => tr("PROJ-123 Add dark theme", "PROJ-123 Añadir tema oscuro"),
        Op::RequestCode => {
            "curl https://example.com -H 'Accept: application/json'\n\nPOST https://example.com\nContent-Type: application/json\n\n{\"a\": 1}"
        }
        Op::QueryBuild => "https://example.com/search\nq=naica\npage=2",
        Op::UrlParse | Op::UrlClean | Op::UtmBuild | Op::QueryParse => "https://example.com/?q=naica&utm_source=x",
        Op::GithubUrl => "https://github.com/rust-lang/rust/blob/main/README.md",
        Op::Statistics => "12 15 9 21 15",
        Op::NumberBase => "255\n0xFF\n0b1010",
        Op::InClause => "101\n102\n103",
        Op::Hashtags => tr("healthy life, recipes, minerals", "vida sana, recetas, minerales"),
        Op::CsvTable | Op::CsvChart => "name,total\nquartz,12\namber,7",
        Op::UserAgent => "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0",
        Op::Scientific => "sqrt(2) * 3^2\nradio = 5\npi * radio^2\nsin(30) + ans",
        Op::Timestamp => "1767225600\n2026-01-01T00:00:00Z\n2026-12-31 18:30",
        op if op.works_empty() => {
            tr("Search here, or leave it empty to see everything", "Busca aquí, o déjalo vacío para verlo todo")
        }
        _ => tr("Write or paste here, or drop a file", "Escribe o pega aquí, o suelta un archivo"),
    }
}
