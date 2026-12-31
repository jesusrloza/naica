//! Resultados que se entienden mejor dibujados que como texto: tabla, árbol, gráfico, Markdown y diferencias.
use crate::data::{self, Table};
use crate::lang::tr;
use crate::text;
use crate::theme::{Palette, Springy};
use crate::tools::{Chart, Op, Options};
use eframe::egui::{
    Align2, Button, CollapsingHeader, Color32, FontId, Frame, Label, Margin, Mesh, RichText, ScrollArea, Sense, Stroke, Ui, pos2,
    vec2,
};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use egui_extras::{Column, TableBuilder};
use egui_plot::{Bar, BarChart, HoverPosition, Line, Plot, PlotPoints, Points};
use serde_json::Value;

pub enum View {
    Text,
    Table(Table),
    Tree(Value),
    Chart(Vec<(String, f64)>),
    Markdown(CommonMarkCache),
    Diff,
}

impl View {
    pub fn new(op: Op, text: &str, o: &Options) -> View {
        let view = match op {
            _ if text.is_empty() => None,
            Op::CsvTable => data::read(text, o).ok().map(View::Table),
            Op::CsvChart => data::read(text, o).and_then(|table| data::chart(&table, o)).ok().map(View::Chart),
            Op::JsonTree => text::json(text).ok().map(View::Tree),
            Op::MarkdownPreview => Some(View::Markdown(CommonMarkCache::default())),
            Op::Diff | Op::JsonDiff => Some(View::Diff),
            _ => None,
        };
        view.unwrap_or(View::Text)
    }

    pub fn show(&mut self, ui: &mut Ui, text: &str, o: &mut Options, p: &Palette, height: f32) {
        let frame =
            Frame::new().fill(p.field).stroke(Stroke::new(1.0, p.border)).corner_radius(12).inner_margin(Margin::same(12));
        let height = height - 26.0;
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(height);
            match self {
                View::Text => {}
                View::Table(data) => table(ui, data, o, height),
                View::Tree(value) => {
                    ScrollArea::both()
                        .id_salt("tree")
                        .max_height(height)
                        .auto_shrink(false)
                        .show(ui, |ui| tree(ui, "$", value, 0));
                }
                View::Chart(points) => chart(ui, points, o.chart, p, height),
                View::Markdown(cache) => {
                    ScrollArea::vertical().id_salt("markdown").max_height(height).auto_shrink(false).show(ui, |ui| {
                        // egui no engorda la negrita, solo le cambia el color.
                        let visuals = ui.visuals_mut();
                        visuals.override_text_color = None;
                        visuals.widgets.noninteractive.fg_stroke.color = p.text;
                        visuals.widgets.active.fg_stroke.color = p.accent;
                        CommonMarkViewer::new().show(ui, cache, text);
                    });
                }
                View::Diff => {
                    let lines: Vec<&str> = text.lines().collect();
                    ScrollArea::both().id_salt("diff").max_height(height).auto_shrink(false).show_rows(
                        ui,
                        18.0,
                        lines.len(),
                        |ui, rows| {
                            for line in &lines[rows] {
                                // El signo va escrito: el color solo lo refuerza.
                                let color = match line.as_bytes().first() {
                                    Some(b'+') => p.accent,
                                    Some(b'-') => p.error,
                                    Some(b'@') => p.muted,
                                    _ => p.text,
                                };
                                ui.add(Label::new(RichText::new(*line).monospace().color(color)).extend());
                            }
                        },
                    );
                }
            }
        });
    }
}

fn table(ui: &mut Ui, data: &Table, o: &mut Options, height: f32) {
    ui.label(format!("{} {}", data.rows.len(), tr("rows", "filas")));
    // Con una fila fija de altura solo se dibujan las que se ven.
    ScrollArea::horizontal().id_salt("table").show(ui, |ui| {
        let columns = Column::initial(140.0).at_least(50.0).clip(true).resizable(true);
        let builder = TableBuilder::new(ui).striped(true).max_scroll_height(height - 70.0).columns(columns, data.header.len());
        let builder = builder.header(30.0, |mut row| {
            for name in &data.header {
                row.col(|ui| {
                    let chosen = o.column == *name;
                    let mark = if !chosen {
                        ""
                    } else if o.descending {
                        "  (Z-A)"
                    } else {
                        "  (A-Z)"
                    };
                    let button = Button::new(RichText::new(format!("{name}{mark}")).strong()).frame(false).truncate();
                    if ui.tap_on(true, button).on_hover_text(tr("Sort by this column", "Ordenar por esta columna")).clicked() {
                        o.descending = chosen && !o.descending;
                        o.column = name.clone();
                    }
                });
            }
        });
        builder.body(|body| {
            body.rows(24.0, data.rows.len(), |mut row| {
                let cells = &data.rows[row.index()];
                for cell in cells {
                    row.col(|ui| {
                        ui.add(Label::new(cell).truncate());
                    });
                }
            });
        });
    });
}

fn tree(ui: &mut Ui, name: &str, value: &Value, depth: usize) {
    const MOST: usize = 1000;
    let (size, marks) = match value {
        Value::Object(map) => (map.len(), ["{", "}"]),
        Value::Array(list) => (list.len(), ["[", "]"]),
        _ => {
            ui.label(RichText::new(format!("{name}: {value}")).monospace());
            return;
        }
    };
    let title = RichText::new(format!("{name}  {}{size}{}", marks[0], marks[1])).monospace();
    CollapsingHeader::new(title).id_salt(name).default_open(depth < 2 && size <= 100).show(ui, |ui| {
        match value {
            Value::Object(map) => map.iter().take(MOST).for_each(|(key, value)| tree(ui, key, value, depth + 1)),
            Value::Array(list) => {
                list.iter().take(MOST).enumerate().for_each(|(i, value)| tree(ui, &i.to_string(), value, depth + 1))
            }
            _ => {}
        }
        if size > MOST {
            ui.label(format!("… {} {}", size - MOST, tr("more", "más")));
        }
    });
}

fn short(name: &str) -> String {
    if name.chars().count() > 14 { name.chars().take(13).chain(['…']).collect() } else { name.into() }
}

fn chart(ui: &mut Ui, points: &[(String, f64)], kind: Chart, p: &Palette, height: f32) {
    if kind == Chart::Pie {
        return pie(ui, points, p, height);
    }
    // Con nombres que son números, los puntos van en su sitio; si no, uno tras otro.
    let numbers: Option<Vec<f64>> =
        points.iter().map(|(name, _)| name.trim().parse().ok().filter(|n: &f64| n.is_finite())).collect();
    let numbers = numbers.filter(|_| kind == Chart::Points);
    let named = numbers.is_none() && kind != Chart::Histogram;
    let xy = |i: usize| [numbers.as_ref().map_or(i as f64, |numbers| numbers[i]), points[i].1];
    let series = || PlotPoints::from((0..points.len()).map(xy).collect::<Vec<_>>());
    let names: Vec<String> = points.iter().map(|point| point.0.clone()).collect();
    let labels = points.to_vec();
    let label = move |at: &HoverPosition| match at {
        HoverPosition::NearDataPoint { index, .. } => labels.get(*index).map(|(name, value)| format!("{name}\n{value}")),
        HoverPosition::Elsewhere { .. } => None,
    };
    let mut plot = Plot::new(("chart", kind as u8))
        .height(height)
        .allow_scroll(false)
        .show_background(false)
        .show_grid([!named, true])
        .grid_color(p.border)
        .label_formatter(label);
    if named {
        plot = plot.x_axis_formatter(move |mark, _| {
            let whole = mark.value.fract().abs() < 1e-6 && mark.value >= 0.0;
            names.get(mark.value.round() as usize).filter(|_| whole).map_or(String::new(), |name| short(name))
        });
    }
    if matches!(kind, Chart::Bars | Chart::Histogram) {
        plot = plot.include_y(0.0);
    }
    plot.show(ui, |ui| match kind {
        Chart::Line => {
            ui.line(Line::new("", series()).color(p.accent).width(2.0));
            if points.len() <= 60 {
                ui.points(Points::new("", series()).color(p.accent).radius(4.0));
            }
        }
        Chart::Points => ui.points(Points::new("", series()).color(p.accent).radius(4.0)),
        _ => {
            let bar =
                |(i, (name, value)): (usize, &(String, f64))| Bar::new(i as f64, *value).width(0.7).fill(p.accent).name(name);
            let bars = if kind == Chart::Histogram {
                histogram(points).into_iter().map(|bar| bar.fill(p.accent)).collect()
            } else {
                points.iter().enumerate().map(bar).collect()
            };
            let label = |bar: &Bar, _: &BarChart| format!("{}\n{}", bar.name, bar.value);
            ui.bar_chart(BarChart::new("", bars).color(p.accent).element_formatter(Box::new(label)));
        }
    });
}

/// Cuántos valores caen en cada tramo.
fn histogram(points: &[(String, f64)]) -> Vec<Bar> {
    let (low, high) = points.iter().fold((f64::MAX, f64::MIN), |(low, high), (_, n)| (low.min(*n), high.max(*n)));
    let count = if low == high { 1 } else { ((points.len() as f64).sqrt().ceil() as usize).clamp(5, 40) };
    let width = if low == high { 1.0 } else { (high - low) / count as f64 };
    let mut totals = vec![0u32; count];
    for (_, n) in points {
        totals[(((n - low) / width) as usize).min(count - 1)] += 1;
    }
    let bar = |(i, total): (usize, u32)| {
        let from = low + width * i as f64;
        // Un poco más estrecha, para que se distingan.
        Bar::new(from + width / 2.0, total.into()).width(width * 0.96).name(format!("{from:.2} - {:.2}", from + width))
    };
    totals.into_iter().enumerate().map(bar).collect()
}

/// Las cinco mayores partes y el resto junto.
fn slices(points: &[(String, f64)]) -> Vec<(String, f64)> {
    let mut parts: Vec<(String, f64)> = Vec::new();
    for (name, value) in points {
        match parts.iter_mut().find(|part| part.0 == *name) {
            Some(part) => part.1 += value,
            None => parts.push((name.clone(), *value)),
        }
    }
    parts.sort_by(|a, b| b.1.total_cmp(&a.1));
    if parts.len() > 6 {
        let rest = parts.split_off(5);
        parts.push((format!("{} ({})", tr("Others", "Otros"), rest.len()), rest.iter().map(|part| part.1).sum()));
    }
    parts
}

fn pie(ui: &mut Ui, points: &[(String, f64)], p: &Palette, height: f32) {
    let parts = slices(points);
    let total: f64 = parts.iter().map(|part| part.1).sum();
    if points.iter().any(|point| point.1 < 0.0) || total <= 0.0 {
        ui.label(tr("A pie cannot show negative values", "Un pastel no puede mostrar valores negativos"));
        return;
    }
    // Se distinguen también con daltonismo, y cada una lleva su nombre al lado.
    let colors: [u32; 5] = if p.dark {
        [0x338ced, 0xe76624, 0x00a888, 0xd28e05, 0xe24d8b]
    } else {
        [0x257de0, 0xf47230, 0x00b894, 0xf2a600, 0xee7fac]
    };
    let color = |i: usize| colors.get(i).map_or(p.muted, |c| Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, *c as u8));
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let radius = (height / 2.0 - 6.0).min(rect.width() / 4.0);
    let center = pos2(rect.left() + radius + 6.0, rect.center().y);
    let at = |turn: f64| {
        center + radius * vec2((turn * std::f64::consts::TAU).sin() as f32, -(turn * std::f64::consts::TAU).cos() as f32)
    };
    let mut turn = 0.0;
    for (i, (_, value)) in parts.iter().enumerate() {
        let size = value / total;
        let mut mesh = Mesh::default();
        mesh.colored_vertex(center, color(i));
        for step in 0..=60u32 {
            mesh.colored_vertex(at(turn + size * f64::from(step) / 60.0), color(i));
            if step > 0 {
                mesh.add_triangle(0, step, step + 1);
            }
        }
        ui.painter().add(mesh);
        turn += size;
    }
    let mut y = (rect.center().y - parts.len() as f32 * 13.0).max(rect.top());
    let x = center.x + radius + 28.0;
    let mut turn = 0.0;
    for (i, (name, value)) in parts.iter().enumerate() {
        if parts.len() > 1 {
            ui.painter().line_segment([center, at(turn)], Stroke::new(2.0, p.surface));
        }
        turn += value / total;
        ui.painter().circle_filled(pos2(x, y + 10.0), 6.0, color(i));
        let label = format!("{} · {value} · {:.1} %", name.chars().take(40).collect::<String>(), 100.0 * value / total);
        ui.painter().text(pos2(x + 14.0, y + 10.0), Align2::LEFT_CENTER, label, FontId::proportional(14.5), p.text);
        y += 26.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_values() {
        let points: Vec<(String, f64)> = (0..100).map(|n| (format!("{}", n % 10), f64::from(n))).collect();
        assert_eq!(histogram(&points).iter().map(|bar| bar.value).sum::<f64>(), 100.0);
        assert_eq!(histogram(&[("a".into(), 5.0), ("b".into(), 5.0)]).len(), 1);
        let parts = slices(&points);
        assert_eq!((parts.len(), parts.iter().map(|part| part.1).sum::<f64>()), (6, 4950.0));
    }
}
