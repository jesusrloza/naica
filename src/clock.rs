//! Fechas, husos horarios, cronómetro, temporizador y pomodoro.
use crate::calc::{Rows, show};
use crate::forms::{Answer, Form};
use crate::lang::tr;
use crate::theme::{Palette, Springy};
use crate::tools::{Op, plain};
use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, NaiveDateTime, SecondsFormat, TimeZone, Utc, Weekday};
use chrono_tz::{TZ_VARIANTS, Tz};
use eframe::egui::{self, DragValue, RichText, Ui, UserAttentionType, ViewportCommand};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// `3:41:31` o `5:15`.
pub fn clock(seconds: i64) -> String {
    let (sign, s) = if seconds < 0 { ("-", -seconds) } else { ("", seconds) };
    if s >= 3600 {
        format!("{sign}{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{sign}{}:{:02}", s / 60, s % 60)
    }
}

fn split(text: &str, two: [i64; 2]) -> Option<i64> {
    let parts = text.trim().split(':').map(|part| part.trim().parse::<u32>().ok().map(i64::from)).collect::<Option<Vec<_>>>()?;
    match parts[..] {
        [one] => one.checked_mul(two[0]),
        [a, b] if b < 60 => Some(a * two[0] + b * two[1]),
        [h, m, s] if m < 60 && s < 60 => Some(h * 3600 + m * 60 + s),
        _ => None,
    }
}

/// `52:30` son minutos y segundos.
pub fn seconds(text: &str) -> Option<i64> {
    split(text, [60, 1])
}

/// `9:15` son horas y minutos.
fn hours(text: &str) -> Option<i64> {
    split(text, [3600, 60])
}

fn date(form: &Form, i: usize) -> Result<NaiveDate, String> {
    if form.text(i).is_empty() { Ok(Local::now().date_naive()) } else { read_date(form.text(i)) }
}

fn read_date(text: &str) -> Result<NaiveDate, String> {
    // Solo año-mes-día: 03/04 es un día distinto según el país.
    let help = || format!("{}: {text}", tr("Write the date as 2026-12-31", "Escribe la fecha como 2026-12-31"));
    text.trim().parse::<NaiveDate>().ok().filter(|date| (1..=9999).contains(&date.year())).ok_or_else(help)
}

fn read_naive(text: &str) -> Option<NaiveDateTime> {
    let text = text.trim().replacen('T', " ", 1);
    let formats = ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M"];
    let found = formats.iter().find_map(|format| NaiveDateTime::parse_from_str(&text, format).ok());
    found.or_else(|| read_date(&text).ok()?.and_hms_opt(0, 0, 0))
}

/// Una fecha, un momento con su zona o segundos, milésimas… desde 1970.
fn moment(text: &str) -> Result<DateTime<Local>, String> {
    let text = text.trim();
    let bad = || format!("{}: {text}", tr("I do not understand this date", "No entiendo esta fecha"));
    if text.is_empty() {
        return Ok(Local::now());
    }
    if let Ok(n) = text.parse::<i64>() {
        // Por el tamaño se sabe la unidad: en segundos, once cifras ya serían el año 5138.
        let date = match n.unsigned_abs() {
            0..100_000_000_000 => DateTime::from_timestamp(n, 0),
            100_000_000_000..100_000_000_000_000 => DateTime::from_timestamp_millis(n),
            100_000_000_000_000..100_000_000_000_000_000 => DateTime::from_timestamp_micros(n),
            _ => Some(DateTime::from_timestamp_nanos(n)),
        };
        return date.map(|date| date.with_timezone(&Local)).ok_or_else(bad);
    }
    let zoned = DateTime::parse_from_rfc3339(text).or_else(|_| DateTime::parse_from_rfc2822(text));
    if let Ok(date) = zoned {
        return Ok(date.with_timezone(&Local));
    }
    read_naive(text).and_then(|naive| Local.from_local_datetime(&naive).earliest()).ok_or_else(bad)
}

pub fn weekday(day: Weekday) -> &'static str {
    let names = [
        ("Monday", "lunes"),
        ("Tuesday", "martes"),
        ("Wednesday", "miércoles"),
        ("Thursday", "jueves"),
        ("Friday", "viernes"),
        ("Saturday", "sábado"),
        ("Sunday", "domingo"),
    ];
    let (english, spanish) = names[day.num_days_from_monday() as usize];
    tr(english, spanish)
}

fn count(n: i64, one: (&'static str, &'static str), many: (&'static str, &'static str)) -> String {
    format!("{} {}", show(n as f64), if n == 1 { tr(one.0, one.1) } else { tr(many.0, many.1) })
}

fn days(n: i64) -> String {
    count(n, ("day", "día"), ("days", "días"))
}

/// Años, meses y días enteros entre dos fechas ordenadas.
fn calendar(from: NaiveDate, to: NaiveDate) -> (i64, i64, i64) {
    let mut months = (to.year() - from.year()) * 12 + to.month() as i32 - from.month() as i32;
    let after = |months: i32| from.checked_add_months(Months::new(months.max(0) as u32)).unwrap_or(to);
    // Con el día 29, 30 o 31, el mes se cumple cuando pasa ese día, aunque febrero no lo tenga.
    if to.day() < from.day() {
        months -= 1;
    }
    (i64::from(months / 12), i64::from(months % 12), (to - after(months)).num_days())
}

fn calendar_text(from: NaiveDate, to: NaiveDate) -> String {
    let (y, m, d) = calendar(from, to);
    let parts =
        [(y, count(y, ("year", "año"), ("years", "años"))), (m, count(m, ("month", "mes"), ("months", "meses"))), (d, days(d))];
    let parts: Vec<String> = parts.into_iter().filter(|(n, _)| *n > 0).map(|(_, text)| text).collect();
    if parts.is_empty() { days(0) } else { parts.join(", ") }
}

fn works(day: NaiveDate) -> bool {
    !matches!(day.weekday(), Weekday::Sat | Weekday::Sun)
}

/// Días de lunes a viernes entre dos fechas ordenadas, las dos incluidas.
fn working(from: NaiveDate, to: NaiveDate) -> i64 {
    let total = (to - from).num_days() + 1;
    let rest = from.iter_days().take((total % 7) as usize).filter(|day| works(*day)).count();
    total / 7 * 5 + rest as i64
}

fn relative(date: DateTime<Local>, now: DateTime<Local>) -> String {
    let seconds = (date - now).num_seconds();
    let far = seconds.abs();
    let (from, to) = (date.min(now).date_naive(), date.max(now).date_naive());
    let text = match far {
        0..60 => return tr("now", "ahora").into(),
        60..3600 => count(far / 60, ("minute", "minuto"), ("minutes", "minutos")),
        3600..86400 => count(far / 3600, ("hour", "hora"), ("hours", "horas")),
        86400..2_678_400 => days(far / 86400),
        _ => calendar_text(from, to),
    };
    match (seconds > 0, crate::lang::spanish()) {
        (true, true) => format!("dentro de {text}"),
        (true, false) => format!("in {text}"),
        (false, true) => format!("hace {text}"),
        (false, false) => format!("{text} ago"),
    }
}

/// `America/Mexico_City`, `mexico city` o `Ciudad de México`.
fn zone(name: &str) -> Result<Tz, String> {
    const SPANISH: [(&str, &str); 26] = [
        ("ciudad de mexico", "America/Mexico_City"),
        ("cdmx", "America/Mexico_City"),
        ("mexico", "America/Mexico_City"),
        ("guadalajara", "America/Mexico_City"),
        ("nueva york", "America/New_York"),
        ("miami", "America/New_York"),
        ("washington", "America/New_York"),
        ("boston", "America/New_York"),
        ("san francisco", "America/Los_Angeles"),
        ("seattle", "America/Los_Angeles"),
        ("houston", "America/Chicago"),
        ("dallas", "America/Chicago"),
        ("londres", "Europe/London"),
        ("barcelona", "Europe/Madrid"),
        ("roma", "Europe/Rome"),
        ("lisboa", "Europe/Lisbon"),
        ("atenas", "Europe/Athens"),
        ("moscu", "Europe/Moscow"),
        ("estambul", "Europe/Istanbul"),
        ("tokio", "Asia/Tokyo"),
        ("seul", "Asia/Seoul"),
        ("pekin", "Asia/Shanghai"),
        ("beijing", "Asia/Shanghai"),
        ("delhi", "Asia/Kolkata"),
        ("mumbai", "Asia/Kolkata"),
        ("la habana", "America/Havana"),
    ];
    let wanted = plain(name.trim()).replace('_', " ");
    if let Some((_, zone)) = SPANISH.iter().find(|row| row.0 == wanted) {
        return zone.parse().map_err(|_| name.into());
    }
    let same = |zone: &&Tz| {
        let full = zone.name().to_lowercase().replace('_', " ");
        full == wanted || full.rsplit('/').next() == Some(&wanted)
    };
    let help = || {
        format!(
            "{}: {name}",
            tr(
                "I do not know this place; try the capital or America/Bogota",
                "No conozco este sitio; prueba con la capital o America/Bogota"
            )
        )
    };
    TZ_VARIANTS.iter().find(same).copied().ok_or_else(help)
}

fn in_zones<Z: TimeZone>(at: &DateTime<Z>, names: impl Iterator<Item = String>, out: &mut Rows) -> Result<(), String> {
    for name in names {
        let there = at.with_timezone(&zone(&name)?);
        out.text(&name, format!("{} {}  (UTC{})", weekday(there.weekday()), there.format("%Y-%m-%d %H:%M"), there.format("%:z")));
    }
    Ok(())
}

pub fn run(form: &Form) -> Result<Answer, String> {
    let mut out = Rows::default();
    let order = |a: NaiveDate, b: NaiveDate| if a <= b { (a, b) } else { (b, a) };
    match form.op {
        Op::TimeMath => {
            let mut total = 0;
            let mut sign = 1;
            let spaced = form.text(0).replace('+', " + ").replace('-', " - ");
            for part in spaced.split_whitespace() {
                match part {
                    "+" => sign = 1,
                    "-" => sign = -1,
                    time => total += sign * hours(time).ok_or_else(|| form.bad(0))?,
                }
            }
            out.text(
                tr("Total (h:mm:ss)", "Total (h:mm:ss)"),
                if total.abs() < 3600 {
                    format!("{}0:{:02}:{:02}", if total < 0 { "-" } else { "" }, total.abs() / 60, total.abs() % 60)
                } else {
                    clock(total)
                },
            );
            out.text(tr("In hours", "En horas"), show(total as f64 / 3600.0))
                .text(tr("In minutes", "En minutos"), show(total as f64 / 60.0));
        }
        Op::DateDiff | Op::WorkingDays => {
            let (from, to) = order(date(form, 0)?, date(form, 1)?);
            let total = (to - from).num_days();
            let mut work = working(from, to);
            if form.op == Op::WorkingDays {
                let holidays = form.lines(2).map(read_date).collect::<Result<HashSet<_>, _>>()?;
                let holidays = holidays.iter().filter(|day| (from..=to).contains(*day) && works(**day)).count();
                work -= holidays as i64;
                out.text(tr("Working days, both dates included", "Días laborables, contando las dos fechas"), show(work as f64));
                out.text(tr("Holidays removed", "Festivos quitados"), holidays.to_string());
            }
            out.text(tr("Difference", "Diferencia"), days(total))
                .text(tr("In years, months and days", "En años, meses y días"), calendar_text(from, to));
            out.text(tr("In weeks", "En semanas"), format!("{} + {}", total / 7, days(total % 7)));
            if form.op == Op::DateDiff {
                out.text(tr("Monday to Friday, both dates included", "De lunes a viernes, contando las dos fechas"), days(work));
            }
        }
        Op::AddDays => {
            let from = date(form, 0)?;
            let n = form.number(1)?;
            if n.fract() != 0.0 || n.abs() > 1_000_000.0 {
                return Err(form.bad(1));
            }
            let (back, size) = (n < 0.0, n.abs() as u64);
            let add_days =
                |size| if back { from.checked_sub_days(Days::new(size)) } else { from.checked_add_days(Days::new(size)) };
            let add_months = |size: u64| {
                let months = Months::new(u32::try_from(size).ok()?);
                if back { from.checked_sub_months(months) } else { from.checked_add_months(months) }
            };
            let end = match form.choice(2) {
                0 => add_days(size),
                1 => {
                    let mut day = Some(from);
                    let mut left = size;
                    while let Some(now) = day.filter(|_| left > 0) {
                        day = if back { now.pred_opt() } else { now.succ_opt() };
                        left -= u64::from(day.is_some_and(works));
                    }
                    day
                }
                2 => add_days(size * 7),
                3 => add_months(size),
                _ => add_months(size * 12),
            };
            let end = end.ok_or_else(|| form.bad(1))?;
            out.text(tr("Date", "Fecha"), end.to_string()).text(tr("Day", "Día"), weekday(end.weekday()));
            out.text(tr("Difference", "Diferencia"), days((end - from).num_days()));
        }
        Op::Age => {
            let (born, on) = (date(form, 0)?, date(form, 1)?);
            if born > on {
                return Err(tr("The date of birth is later", "La fecha de nacimiento es posterior").into());
            }
            out.text(tr("Age", "Edad"), calendar_text(born, on)).text(tr("In days", "En días"), days((on - born).num_days()));
            out.text(tr("Born on a", "Nació en"), weekday(born.weekday()));
            // Quien nació un 29 de febrero cumple el 1 de marzo los demás años.
            let birthday = |year| born.with_year(year).or_else(|| NaiveDate::from_ymd_opt(year, 3, 1));
            if let Some(next) = birthday(on.year()).filter(|day| *day > on).or_else(|| birthday(on.year() + 1)) {
                out.text(
                    tr("Next birthday", "Próximo cumpleaños"),
                    format!("{next}, {} ({})", weekday(next.weekday()), days((next - on).num_days())),
                );
            }
        }
        Op::WeekNumber => {
            let day = date(form, 0)?;
            let week = day.iso_week();
            let monday = day - Days::new(day.weekday().num_days_from_monday().into());
            out.text(tr("Week", "Semana"), format!("{} ({}-W{:02})", week.week(), week.year(), week.week()));
            out.text(tr("Goes from", "Va de"), format!("{monday} {} {}", tr("to", "a"), monday + Days::new(6)));
            let last = NaiveDate::from_ymd_opt(day.year(), 12, 31).map_or(365, |last| last.ordinal());
            out.text(tr("Day of the year", "Día del año"), format!("{} / {last}", day.ordinal()));
            out.text(tr("Quarter", "Trimestre"), day.quarter().to_string()).text(tr("Day", "Día"), weekday(day.weekday()));
        }
        Op::RelativeTime | Op::Countdown => {
            let (when, now) = (moment(form.text(0))?, Local::now());
            let left = (when - now).num_seconds();
            if form.op == Op::Countdown {
                let text = format!("{}, {}", days(left.abs() / 86400), clock(left.abs() % 86400));
                out.text(if left >= 0 { tr("Left", "Faltan") } else { tr("It was", "Fue hace") }, text);
            } else {
                out.text(tr("It is", "Es"), relative(when, now));
            }
            out.text(tr("Date", "Fecha"), format!("{} {}", weekday(when.weekday()), when.format("%Y-%m-%d %H:%M")));
        }
        Op::Duration => {
            let time = |i: usize| hours(form.text(i)).ok_or_else(|| form.bad(i));
            let (from, to) = (time(0)?, time(1)?);
            let rest = if form.text(2).is_empty() { 0 } else { time(2)? };
            // Si acaba «antes» de empezar, es que pasó la medianoche.
            let total = to - from + if to < from { 86400 } else { 0 } - rest;
            if total < 0 {
                return Err(tr("The break is longer than the time", "El descanso es más largo que el tiempo").into());
            }
            out.text(tr("Duration", "Duración"), format!("{} h {} min", total / 3600, total / 60 % 60));
            out.text(tr("In hours", "En horas"), show(total as f64 / 3600.0))
                .text(tr("In minutes", "En minutos"), show(total as f64 / 60.0));
        }
        Op::Zones => {
            let from = zone(form.text(1))?;
            let at = if form.text(0).is_empty() {
                Utc::now().with_timezone(&from)
            } else {
                let naive = read_naive(form.text(0))
                    .ok_or_else(|| format!("{}: 2026-12-31 18:30", tr("Write it like this", "Escríbelo así")))?;
                let missing = || {
                    tr("That hour does not exist there: the clocks change", "Esa hora no existe allí: cambia el horario")
                        .to_owned()
                };
                from.from_local_datetime(&naive).earliest().ok_or_else(missing)?
            };
            in_zones(&at, std::iter::once(form.text(1).to_owned()).chain(form.lines(2).map(String::from)), &mut out)?;
        }
        Op::WorldClock => in_zones(&Utc::now(), form.lines(0).map(String::from), &mut out)?,
        _ => unreachable!("no es de fechas"),
    }
    out.done()
}

/// Todas las formas de escribir un momento. Una fecha por línea.
pub fn timestamps(text: &str) -> Result<String, String> {
    let one = |line: &str| {
        let at = moment(line)?;
        let utc = at.with_timezone(&Utc);
        let rows = [
            (tr("Unix, seconds", "Unix, segundos"), at.timestamp().to_string()),
            (tr("Unix, milliseconds", "Unix, milisegundos"), at.timestamp_millis().to_string()),
            ("ISO 8601, UTC", utc.to_rfc3339_opts(SecondsFormat::AutoSi, true)),
            (tr("ISO 8601, your zone", "ISO 8601, tu zona"), at.to_rfc3339_opts(SecondsFormat::AutoSi, false)),
            (tr("ISO week", "Semana ISO"), at.format("%G-W%V-%u").to_string()),
            ("RFC 2822", at.to_rfc2822()),
            ("HTTP", utc.format("%a, %d %b %Y %H:%M:%S GMT").to_string()),
            (tr("Day", "Día"), weekday(at.weekday()).into()),
            (tr("It is", "Es"), relative(at, Local::now())),
        ];
        Ok(format!("{line}\n{}", rows.map(|(name, value)| format!("  {name}: {value}")).join("\n")))
    };
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    if lines.is_empty() {
        return one("").map(|text| format!("{}{text}", tr("Now", "Ahora")));
    }
    lines.into_iter().map(one).collect::<Result<Vec<_>, String>>().map(|all| all.join("\n\n"))
}

/// Los que siguen contando aunque se mire otra herramienta.
pub struct Clocks {
    /// Desde cuándo corre el cronómetro, y lo que llevaba antes de la última pausa.
    since: Option<Instant>,
    before: Duration,
    laps: Vec<Duration>,
    timer: Timer,
    minutes: u32,
    seconds: u32,
    pomodoro: Timer,
    work: u32,
    rest: u32,
    working: bool,
    done: u32,
    pub message: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq)]
enum Timer {
    Stopped,
    Until(Instant),
    Paused(Duration),
}

impl Timer {
    fn left(self) -> Option<Duration> {
        match self {
            Timer::Stopped => None,
            Timer::Until(end) => Some(end.saturating_duration_since(Instant::now())),
            Timer::Paused(left) => Some(left),
        }
    }

    fn toggle(&mut self) {
        *self = match *self {
            Timer::Until(_) => Timer::Paused(self.left().unwrap_or_default()),
            Timer::Paused(left) => Timer::Until(Instant::now() + left),
            Timer::Stopped => Timer::Stopped,
        };
    }

    fn over(self) -> bool {
        matches!(self, Timer::Until(end) if end <= Instant::now())
    }
}

fn minutes(n: u32) -> Duration {
    Duration::from_secs(u64::from(n) * 60)
}

/// Un reloj de cuenta atrás enseña el segundo que aún no ha acabado.
fn round_up(left: Duration) -> i64 {
    left.as_millis().div_ceil(1000) as i64
}

impl Default for Clocks {
    fn default() -> Self {
        let stopped = Timer::Stopped;
        Clocks {
            since: None,
            before: Duration::ZERO,
            laps: Vec::new(),
            timer: stopped,
            minutes: 5,
            seconds: 0,
            pomodoro: stopped,
            work: 25,
            rest: 5,
            working: true,
            done: 0,
            message: None,
        }
    }
}

impl Clocks {
    /// En cada fotograma, se vea o no la herramienta.
    pub fn tick(&mut self, ctx: &egui::Context) {
        let ended = if self.timer.over() {
            self.timer = Timer::Stopped;
            Some(tr("The time is up", "Se acabó el tiempo"))
        } else if self.pomodoro.over() {
            self.done += u32::from(self.working);
            self.working = !self.working;
            self.pomodoro = Timer::Until(Instant::now() + minutes(if self.working { self.work } else { self.rest }));
            Some(if self.working { tr("Back to work", "A trabajar") } else { tr("Time to rest", "Toca descansar") })
        } else {
            None
        };
        if ended.is_some() {
            self.message = ended;
            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(UserAttentionType::Critical));
        }
        for timer in [self.timer, self.pomodoro] {
            if let (Timer::Until(_), Some(left)) = (timer, timer.left()) {
                ctx.request_repaint_after(left.min(Duration::from_millis(200)));
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, op: Op, p: &Palette) {
        let big = |ui: &mut Ui, text: String| ui.label(RichText::new(text).size(64.0).color(p.accent));
        let toggle =
            |timer: Timer| if matches!(timer, Timer::Until(_)) { tr("Pause", "Pausar") } else { tr("Continue", "Seguir") };
        match op {
            Op::Stopwatch => {
                let total = self.before + self.since.map_or(Duration::ZERO, |since| since.elapsed());
                let write = |time: Duration| format!("{}.{:02}", clock(time.as_secs() as i64), time.subsec_millis() / 10);
                big(ui, write(total));
                ui.horizontal(|ui| {
                    let label = if self.since.is_some() { tr("Pause", "Pausar") } else { tr("Start", "Empezar") };
                    if ui.tap(label).clicked() {
                        self.before = total;
                        self.since = if self.since.is_some() { None } else { Some(Instant::now()) };
                    }
                    if self.since.is_some() && ui.tap(tr("Lap", "Vuelta")).clicked() {
                        self.laps.push(total);
                    }
                    if total > Duration::ZERO && ui.tap(tr("Reset", "Reiniciar")).clicked() {
                        (self.since, self.before) = (None, Duration::ZERO);
                        self.laps.clear();
                    }
                });
                for (i, lap) in self.laps.iter().enumerate().rev() {
                    let before = i.checked_sub(1).map_or(Duration::ZERO, |i| self.laps[i]);
                    ui.label(RichText::new(format!("{:>3}   {}   {}", i + 1, write(*lap - before), write(*lap))).monospace());
                }
                if self.since.is_some() {
                    ui.ctx().request_repaint_after(Duration::from_millis(33));
                }
            }
            Op::Timer => {
                let whole = minutes(self.minutes) + Duration::from_secs(self.seconds.into());
                big(ui, clock(round_up(self.timer.left().unwrap_or(whole))));
                if self.timer == Timer::Stopped {
                    ui.horizontal(|ui| {
                        ui.add(DragValue::new(&mut self.minutes).range(0..=1440).suffix(" min"));
                        ui.add(DragValue::new(&mut self.seconds).range(0..=59).suffix(" s"));
                        for n in [1, 5, 10, 15, 30, 60] {
                            if ui.tap(format!("{n} min")).clicked() {
                                (self.minutes, self.seconds) = (n, 0);
                            }
                        }
                    });
                }
                ui.horizontal(|ui| {
                    if self.timer == Timer::Stopped {
                        if ui.tap_on(whole > Duration::ZERO, egui::Button::new(tr("Start", "Empezar"))).clicked() {
                            self.timer = Timer::Until(Instant::now() + whole);
                            self.message = None;
                        }
                    } else {
                        if ui.tap(toggle(self.timer)).clicked() {
                            self.timer.toggle();
                        }
                        if ui.tap(tr("Cancel", "Cancelar")).clicked() {
                            self.timer = Timer::Stopped;
                        }
                    }
                });
            }
            _ => {
                let state = if self.working { tr("Work", "Trabajo") } else { tr("Rest", "Descanso") };
                ui.label(format!("{state} · {}: {}", tr("Finished", "Terminados"), self.done));
                big(ui, clock(round_up(self.pomodoro.left().unwrap_or(minutes(self.work)))));
                ui.horizontal(|ui| {
                    ui.label(tr("Work", "Trabajo"));
                    ui.add(DragValue::new(&mut self.work).range(1..=180).suffix(" min"));
                    ui.label(tr("Rest", "Descanso"));
                    ui.add(DragValue::new(&mut self.rest).range(1..=60).suffix(" min"));
                });
                ui.horizontal(|ui| {
                    if self.pomodoro == Timer::Stopped {
                        if ui.tap(tr("Start", "Empezar")).clicked() {
                            self.pomodoro = Timer::Until(Instant::now() + minutes(self.work));
                            self.message = None;
                        }
                    } else {
                        if ui.tap(toggle(self.pomodoro)).clicked() {
                            self.pomodoro.toggle();
                        }
                        if ui.tap(tr("Skip", "Saltar")).clicked() {
                            self.pomodoro = Timer::Until(Instant::now());
                        }
                        if ui.tap(tr("Reset", "Reiniciar")).clicked() {
                            (self.pomodoro, self.working, self.done) = (Timer::Stopped, true, 0);
                        }
                    }
                });
            }
        }
    }
}

/// Hoy, para rellenar documentos.
pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::tests::go;

    fn at(text: &str) -> DateTime<Local> {
        Local.from_local_datetime(&read_naive(text).unwrap()).unwrap()
    }

    #[track_caller]
    fn has(op: Op, values: &[&str], parts: &[&str]) {
        let out = go(op, values).unwrap();
        for part in parts {
            assert!(out.contains(part), "{op:?}: falta «{part}» en\n{out}");
        }
    }

    #[test]
    fn dates() {
        has(Op::DateDiff, &["2024-01-31", "2026-03-01"], &["760 days", "2 years, 1 month, 1 day", "108 + 4 days"]);
        has(Op::DateDiff, &["2026-12-27", "2026-12-27"], &["Difference: 0 days"]);
        has(Op::WorkingDays, &["2026-12-21", "2026-12-31", "2026-12-25\n2026-12-26"], &["included: 8", "removed: 1"]);
        has(Op::AddDays, &["2026-01-31", "1", "3"], &["2026-02-28", "Saturday"]);
        has(Op::AddDays, &["2026-12-25", "1", "1"], &["2026-12-28"]);
        has(Op::AddDays, &["2026-12-28", "-1", "1"], &["2026-12-25"]);
        has(Op::Age, &["2000-02-29", "2026-02-28"], &["Age: 25 years, 11 months, 30 days", "2026-03-01"]);
        has(Op::WeekNumber, &["2027-01-01"], &["53 (2026-W53)", "2026-12-28 to 2027-01-03", "1 / 365"]);
        assert!(go(Op::Age, &["2030-01-01", "2026-01-01"]).is_err());
        assert!(go(Op::DateDiff, &["03/04/2026"]).is_err() && go(Op::AddDays, &["2026-01-01", "1.5"]).is_err());
    }

    #[test]
    fn working_days_match_counting_one_by_one() {
        let start = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        for from in start.iter_days().take(7) {
            for to in from.iter_days().take(30) {
                let slow = from.iter_days().take_while(|day| *day <= to).filter(|day| works(*day)).count();
                assert_eq!(working(from, to), slow as i64, "{from} {to}");
            }
        }
    }

    #[test]
    fn times() {
        has(Op::TimeMath, &["1:30 + 2:45 - 0:20"], &["3:55:00", "3.916667"]);
        has(Op::TimeMath, &["0:20-1:00"], &["-0:40:00"]);
        has(Op::Duration, &["22:00", "6:30", "0:30"], &["8 h 0 min"]);
        assert!(go(Op::Duration, &["9:75"]).is_err() && go(Op::Duration, &["9:00", "9:10", "1:00"]).is_err());
        assert_eq!([clock(12691), clock(315), clock(-5)], ["3:31:31", "5:15", "-0:05"]);
    }

    #[test]
    fn places() {
        let out = go(Op::Zones, &["2026-07-01 12:00", "Ciudad de México", "madrid\nAsia/Tokyo\nNueva York"]).unwrap();
        for part in ["2026-07-01 20:00  (UTC+02:00)", "Thursday 2026-07-02 03:00  (UTC+09:00)", "14:00  (UTC-04:00)"] {
            assert!(out.contains(part), "{part}\n{out}");
        }
        assert!(go(Op::Zones, &["2026-03-08 02:30", "New York"]).is_err() && go(Op::WorldClock, &["Narnia"]).is_err());
        for name in ["UTC", "Buenos Aires", "Sao Paulo", "Bogotá", "London"] {
            assert!(zone(name).is_ok(), "{name}");
        }
    }

    #[test]
    fn moments() {
        for text in [
            "1767225600",
            "1767225600000",
            "1767225600000000",
            "2026-01-01T00:00:00Z",
            "Thu, 1 Jan 2026 00:00:00 +0000",
            "2025-12-31T18:00:00-06:00",
        ] {
            let out = timestamps(text).unwrap();
            assert!(out.contains("UTC: 2026-01-01T00:00:00Z") && out.contains("seconds: 1767225600\n"), "{out}");
        }
        assert!(timestamps("").unwrap().starts_with("Now") && timestamps("ayer").is_err());
        let now = at("2026-12-27 12:00");
        assert_eq!(relative(at("2026-12-27 09:30"), now), "2 hours ago");
        assert_eq!(relative(at("2028-01-30"), now), "in 1 year, 1 month, 3 days");
    }

    #[test]
    fn timers_pause_and_continue() {
        let mut timer = Timer::Until(Instant::now() + minutes(5));
        timer.toggle();
        assert!(matches!(timer, Timer::Paused(left) if round_up(left) == 300));
        timer.toggle();
        assert!(!timer.over() && Timer::Until(Instant::now()).over());
    }
}
