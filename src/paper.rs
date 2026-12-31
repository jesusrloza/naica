//! Facturas, recibos, cotizaciones y otros documentos: mismos datos, distinto papel.
use crate::calc::money;
use crate::draw::{escape, width};
use crate::forms::{Answer, Field, Form, Input, parse};
use crate::lang::tr;
use crate::tools::Op;

pub const FIELDS: &[Field] = &[
    Field::new("From: name, address, tax ID…", "De: nombre, dirección, RFC…", "", Input::Lines),
    Field::new("To: name, address…", "Para: nombre, dirección…", "", Input::Lines),
    Field::new("Number", "Número", "001", Input::Short),
    Field::new("Date", "Fecha", "", Input::Short),
    Field::new("Due, or valid until", "Vence, o válido hasta", "", Input::Short),
    Field::new(
        "Description | quantity | price, one per line",
        "Descripción | cantidad | precio, uno por línea",
        "",
        Input::Lines,
    ),
    Field::new("Discount, %", "Descuento, %", "0", Input::Short),
    Field::new("Tax, %", "Impuesto, %", "16", Input::Short),
    Field::new("Currency", "Moneda", "$", Input::Short),
    Field::new("Notes", "Notas", "", Input::Lines),
    Field::new("Color", "Color", "#1A6B3B", Input::Color),
    Field::new("Paper", "Papel", "0", Input::Choice(&[("Letter", "Carta"), ("A4", "A4")])),
];

const MARGIN: f32 = 50.0;

struct Item {
    description: String,
    quantity: f64,
    price: f64,
}

/// Centavos justos, para que las líneas sumen lo que dice el total.
fn cents(n: f64) -> f64 {
    (n * 100.0).round() / 100.0
}

fn items(form: &Form) -> Result<Vec<Item>, String> {
    let mut out = Vec::new();
    for line in form.lines(5) {
        let bad = || {
            format!(
                "{}: {line}",
                tr("Not valid. Write description | quantity | price", "No es válido. Escribe descripción | cantidad | precio")
            )
        };
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        let number = |text: &str| parse(text).ok_or_else(bad);
        let (quantity, price) = match parts[..] {
            [_] => (1.0, 0.0),
            // En una lista de envío lo que se cuenta son cosas; en lo demás, dinero.
            [_, one] if form.op == Op::PackingSlip => (number(one)?, 0.0),
            [_, one] => (1.0, number(one)?),
            [_, quantity, price] => (number(quantity)?, number(price)?),
            _ => return Err(bad()),
        };
        out.push(Item { description: parts[0].into(), quantity, price });
    }
    Ok(out)
}

struct Totals {
    subtotal: f64,
    discount: f64,
    tax: f64,
    total: f64,
}

fn totals(items: &[Item], discount: f64, tax: f64) -> Totals {
    let subtotal = cents(items.iter().map(|item| cents(item.quantity * item.price)).sum());
    let discount = cents(subtotal * discount / 100.0);
    let tax = cents((subtotal - discount) * tax / 100.0);
    Totals { subtotal, discount, tax, total: cents(subtotal - discount + tax) }
}

/// Parte un texto en líneas que caben; una palabra más ancha que la columna se corta.
pub fn wrap(text: &str, size: f32, room: f32) -> Vec<String> {
    let mut out = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let joined = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if width(&joined, size) <= room {
                line = joined;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            for c in word.chars() {
                line.push(c);
                if width(&line, size) > room && line.chars().count() > 1 {
                    line.pop();
                    out.push(std::mem::replace(&mut line, c.into()));
                }
            }
        }
        out.push(line);
    }
    out
}

/// Lo que cambia de un documento a otro.
struct Look {
    title: &'static str,
    from: &'static str,
    to: &'static str,
    /// Cómo se llama la segunda fecha; vacío, no lleva.
    due: &'static str,
    quantity: &'static str,
    price: &'static str,
    total: &'static str,
    /// Lo que se imprime siempre al pie.
    legal: &'static str,
}

fn look(op: Op) -> Look {
    let look = Look {
        title: tr("Invoice", "Factura"),
        from: tr("From", "De"),
        to: tr("Bill to", "Para"),
        due: tr("Due", "Vence"),
        quantity: tr("Quantity", "Cantidad"),
        price: tr("Price", "Precio"),
        total: tr("Total", "Total"),
        legal: "",
    };
    match op {
        Op::Receipt => Look {
            title: tr("Receipt", "Recibo"),
            to: tr("Received from", "Recibido de"),
            due: "",
            total: tr("Total paid", "Total pagado"),
            ..look
        },
        Op::Quote => Look {
            title: tr("Quote", "Cotización"),
            to: tr("Prepared for", "Preparada para"),
            due: tr("Valid until", "Válida hasta"),
            ..look
        },
        Op::Bill => Look { title: tr("Bill", "Cuenta"), total: tr("To pay", "Por pagar"), ..look },
        Op::Expenses => Look {
            title: tr("Expense report", "Informe de gastos"),
            from: tr("Submitted by", "Presentado por"),
            to: tr("Submitted to", "Presentado a"),
            due: "",
            total: tr("To reimburse", "Por reembolsar"),
            ..look
        },
        Op::PackingSlip => Look { title: tr("Packing slip", "Lista de envío"), to: tr("Ship to", "Enviar a"), due: "", ..look },
        Op::HoursInvoice => Look { quantity: tr("Hours", "Horas"), price: tr("Per hour", "Por hora"), ..look },
        Op::PurchaseOrder => Look {
            title: tr("Purchase order", "Orden de compra"),
            from: tr("Buyer", "Comprador"),
            to: tr("Supplier", "Proveedor"),
            due: tr("Deliver by", "Entregar antes del"),
            ..look
        },
        Op::Proforma => Look {
            title: tr("Proforma invoice", "Factura proforma"),
            due: tr("Valid until", "Válida hasta"),
            legal: tr("This is not a tax invoice.", "Este documento no es una factura fiscal."),
            ..look
        },
        Op::CreditNote => {
            Look { title: tr("Credit note", "Nota de crédito"), due: "", total: tr("Credit", "Total a favor"), ..look }
        }
        _ => look,
    }
}

/// Lo que se va escribiendo en la página actual, y las anteriores.
struct Sheet<'a> {
    pages: Vec<String>,
    now: String,
    y: f32,
    size: (f32, f32),
    color: &'a str,
}

impl Sheet<'_> {
    fn text(&mut self, x: f32, size: f32, color: &str, anchor: &str, text: &str) {
        let y = self.y;
        self.now +=
            &format!(r#"<text x="{x}" y="{y}" font-size="{size}" fill="{color}" text-anchor="{anchor}">{}</text>"#, escape(text));
    }

    fn left(&mut self, x: f32, size: f32, text: &str) {
        self.text(x, size, INK, "start", text);
    }

    fn right(&mut self, x: f32, size: f32, text: &str) {
        self.text(x, size, INK, "end", text);
    }

    fn line(&mut self, from: f32, color: &str, thick: f32) {
        let (y, to) = (self.y, self.size.0 - MARGIN);
        self.now += &format!(r#"<path d="M{from} {y}H{to}" stroke="{color}" stroke-width="{thick}"/>"#);
    }

    /// Pasa de página si no quedan `height` puntos. Dice si lo ha hecho.
    fn room(&mut self, height: f32) -> bool {
        let full = self.y + height > self.size.1 - MARGIN - 20.0;
        if full {
            self.pages.push(std::mem::take(&mut self.now));
            self.y = MARGIN + 10.0;
        }
        full
    }
}

const INK: &str = "#1b1f1d";
const FAINT: &str = "#5c6660";

pub fn run(form: &Form) -> Result<Answer, String> {
    let color = form.text(10);
    if !(color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|b| b.is_ascii_hexdigit())) {
        return Err(tr("Write the color as #1A6B3B", "Escribe el color como #1A6B3B").into());
    }
    let (items, look) = (items(form)?, look(form.op));
    let (discount, tax) = (form.number(6)?, form.number(7)?);
    let sums = totals(&items, discount, tax);
    let priced = form.op != Op::PackingSlip;
    let amount = |n: f64| {
        let sign = if n < 0.0 { "-" } else { "" };
        // `$` va pegado; `EUR`, separado.
        let space = if form.text(8).chars().count() > 1 { " " } else { "" };
        format!("{sign}{}{space}{}", form.text(8), money(n.abs()))
    };
    let size = if form.choice(11) == 0 { (612.0, 792.0) } else { (595.0, 842.0) };
    let right = size.0 - MARGIN;
    let middle = size.0 / 2.0 + 10.0;
    let mut s = Sheet { pages: Vec::new(), now: String::new(), y: MARGIN + 22.0, size, color };

    s.text(MARGIN, 26.0, s.color, "start", look.title);
    if !form.text(2).is_empty() {
        s.right(right, 13.0, &format!("{} {}", tr("No.", "N.º"), form.text(2)));
    }
    s.y += 20.0;
    let today = crate::clock::today().to_string();
    let date = if form.text(3).is_empty() { &today } else { form.text(3) };
    s.text(right, 10.5, FAINT, "end", &format!("{}: {date}", tr("Date", "Fecha")));
    if !look.due.is_empty() && !form.text(4).is_empty() {
        s.y += 15.0;
        s.text(right, 10.5, FAINT, "end", &format!("{}: {}", look.due, form.text(4)));
    }
    s.y += 16.0;
    s.line(MARGIN, color, 2.0);
    s.y += 24.0;

    // Los dos bloques van a la par: la página sigue debajo del más largo.
    let top = s.y;
    let mut bottom = top;
    for (x, name, field) in [(MARGIN, look.from, 0), (middle, look.to, 1)] {
        s.y = top;
        s.text(x, 10.0, FAINT, "start", name);
        // Con doscientas líneas de dirección no quedaría sitio para nada más.
        for (i, line) in wrap(form.text(field), 11.0, middle - MARGIN - 20.0).iter().take(12).enumerate() {
            s.y += if i == 0 { 17.0 } else { 14.5 };
            s.left(x, if i == 0 { 13.0 } else { 11.0 }, line);
        }
        bottom = bottom.max(s.y);
    }
    s.y = bottom + 34.0;

    let columns = [right - 170.0, right - 85.0, right];
    let room = if priced { columns[0] - 65.0 } else { right - 90.0 } - MARGIN;
    let head = |s: &mut Sheet| {
        s.text(MARGIN, 10.0, FAINT, "start", tr("Description", "Descripción"));
        if priced {
            for (x, name) in columns.into_iter().zip([look.quantity, look.price, tr("Amount", "Importe")]) {
                s.text(x, 10.0, FAINT, "end", name);
            }
        } else {
            s.text(right, 10.0, FAINT, "end", look.quantity);
        }
        s.y += 8.0;
        s.line(MARGIN, s.color, 1.0);
        s.y += 18.0;
    };
    head(&mut s);
    for item in &items {
        let lines = wrap(&item.description, 11.0, room);
        if s.room(lines.len().min(40) as f32 * 14.5 + 8.0) {
            head(&mut s);
        }
        let quantity = crate::calc::show(item.quantity);
        if priced {
            for (x, text) in columns.into_iter().zip([quantity, amount(item.price), amount(cents(item.quantity * item.price))]) {
                s.right(x, 11.0, &text);
            }
        } else {
            s.right(right, 11.0, &quantity);
        }
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                s.y += 14.5;
                s.room(0.0);
            }
            s.left(MARGIN, 11.0, line);
        }
        s.y += 8.0;
        s.line(MARGIN, "#d9dfdb", 0.6);
        s.y += 17.0;
    }

    s.y += 8.0;
    if priced {
        s.room(90.0);
        let mut rows = Vec::new();
        if discount != 0.0 || tax != 0.0 {
            rows.push((tr("Subtotal", "Subtotal").to_owned(), sums.subtotal));
        }
        if discount != 0.0 {
            rows.push((format!("{} {} %", tr("Discount", "Descuento"), crate::calc::show(discount)), -sums.discount));
        }
        if tax != 0.0 {
            rows.push((format!("{} {} %", tr("Tax", "Impuesto"), crate::calc::show(tax)), sums.tax));
        }
        for (name, value) in rows {
            s.text(columns[1], 11.0, FAINT, "end", &name);
            s.right(right, 11.0, &amount(value));
            s.y += 17.0;
        }
        s.y += 6.0;
        s.text(columns[1], 13.0, s.color, "end", look.total);
        s.right(right, 15.0, &amount(sums.total));
        s.y += 34.0;
    }
    let notes = [form.text(9), look.legal].into_iter().filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n");
    for (i, line) in wrap(&notes, 10.5, right - MARGIN).iter().enumerate() {
        if i == 0 {
            s.room(40.0);
            s.text(MARGIN, 10.0, FAINT, "start", tr("Notes", "Notas"));
            s.y += 16.0;
        }
        s.room(0.0);
        s.left(MARGIN, 10.5, line);
        s.y += 14.0;
    }
    s.pages.push(s.now);

    let count = s.pages.len();
    let (w, h) = size;
    let page = |(i, body): (usize, String)| {
        let foot = if count > 1 {
            format!(
                r#"<text x="{}" y="{}" font-size="9" fill="{FAINT}" text-anchor="middle">{} / {count}</text>"#,
                w / 2.0,
                h - 30.0,
                i + 1
            )
        } else {
            String::new()
        };
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}"><rect width="{w}" height="{h}" fill="#fff"/>{body}{foot}</svg>"##
        )
    };
    Ok(Answer::Pages(s.pages.into_iter().enumerate().map(page).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw;
    use crate::forms;
    use crate::tools::{Panel, of};

    fn pages(op: Op, items: &str) -> Result<Vec<String>, String> {
        let mut values = forms::defaults(op);
        (values[0], values[1]) = ("Naica & Co\nCalle 1".into(), "Ana <López>".into());
        (values[5], values[6]) = (items.into(), "10".into());
        values[9] = "Gracias\npor todo".into();
        match forms::run(&Form { op, values: &values })? {
            Answer::Pages(pages) => Ok(pages),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn money_adds_up() {
        let item = |quantity, price| Item { description: String::new(), quantity, price };
        let sums = totals(&[item(3.0, 33.335), item(1.0, 0.1), item(1.0, 0.2)], 10.0, 16.0);
        assert_eq!((sums.subtotal, sums.discount, sums.tax, sums.total), (100.31, 10.03, 14.44, 104.72));
    }

    #[test]
    fn every_document_becomes_a_pdf() {
        for tool in of(Panel::Papers) {
            let pages = pages(tool.op, "Diseño de logotipo | 2 | 1,500.50\nEnvío | 90").unwrap();
            assert_eq!(pages.len(), 1);
            assert!(pages[0].contains("Naica &amp; Co") && pages[0].contains(look(tool.op).title), "{}", pages[0]);
            assert_eq!(pages[0].contains("$3,001.00"), tool.op != Op::PackingSlip);
            assert!(draw::pdf(&pages).unwrap().starts_with(b"%PDF"));
        }
        let invoice = &pages(Op::Invoice, "Diseño | 2 | 1,500.50\nEnvío | 90").unwrap()[0];
        for part in ["$3,091.00", "-$309.10", "$445.10", "$3,227.00"] {
            assert!(invoice.contains(part), "{part}");
        }
        assert!(pages(Op::Invoice, "a | b | c").is_err() && pages(Op::Invoice, "a | 1 | 2 | 3").is_err());
    }

    #[test]
    fn long_documents_use_more_pages() {
        let long = "Una descripción bastante larga que no cabe en una sola línea de la tabla | 1 | 1\n".repeat(80);
        let pages = pages(Op::Invoice, &long).unwrap();
        assert!((3..8).contains(&pages.len()), "{}", pages.len());
        assert_eq!(pages.iter().map(|page| page.matches("Una descripción").count()).sum::<usize>(), 80);
        // Nada se escribe fuera del papel.
        let y = regex::Regex::new(r#" y="([\d.]+)""#).unwrap();
        assert!(pages.iter().all(|page| y.captures_iter(page).all(|found| found[1].parse::<f32>().unwrap() < 792.0)));
    }

    #[test]
    fn wrapping() {
        let lines = wrap(&format!("uno dos {}", "x".repeat(100)), 11.0, 100.0);
        assert!(lines.len() > 3 && lines.iter().all(|line| width(line, 11.0) <= 100.0), "{lines:?}");
        assert_eq!(lines.concat().replace(' ', "").len(), 106);
    }
}
