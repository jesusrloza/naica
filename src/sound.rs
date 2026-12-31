//! Sonidos que se generan aquí mismo: tonos, ruido, barridos, teclas de teléfono y metrónomo. Se oyen con ffplay, que
//! viene con ffmpeg; para guardarlos no hace falta nada.
use crate::forms::Form;
use crate::lang::tr;
use crate::media;
use crate::tools::Op;
use std::f64::consts::TAU;
use std::io::Write;
use std::process::{Child, Command, Stdio};

const RATE: usize = 48_000;
/// Subida y bajada del volumen: empezar de golpe hace un chasquido.
const SOFT: usize = RATE / 100;

/// Izquierda y derecha en cada muestra. Hay que pedirlas en orden.
type Maker = Box<dyn FnMut(usize) -> [f64; 2] + Send>;

pub struct Wave {
    make: Maker,
    /// Muestras; al escucharlo, los que no acaban siguen sonando.
    total: usize,
    endless: bool,
    at: usize,
}

impl Wave {
    fn next(&mut self, forever: bool) -> Option<[f64; 2]> {
        let goes_on = forever && self.endless;
        if self.at >= self.total && !goes_on {
            return None;
        }
        let end = if goes_on { usize::MAX } else { self.total - self.at };
        let volume = self.at.min(end).min(SOFT) as f64 / SOFT as f64;
        let sample = (self.make)(self.at).map(|n| (n * volume).clamp(-1.0, 1.0));
        self.at += 1;
        Some(sample)
    }
}

/// Números al azar deprisa; aquí no protegen nada.
fn noise() -> impl FnMut() -> f64 + Send {
    let mut state = getrandom::u64().unwrap_or(1) | 1;
    move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}

/// Redondea el salto de una onda cuadrada o de sierra, que si no suena a otras notas.
fn corner(at: f64, step: f64) -> f64 {
    if at < step {
        let t = at / step;
        t + t - t * t - 1.0
    } else if at > 1.0 - step {
        let t = (at - 1.0) / step;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

fn shape(kind: usize, at: f64, step: f64) -> f64 {
    let half = (at + 0.5).fract();
    match kind {
        0 => (at * TAU).sin(),
        1 => (if at < 0.5 { 1.0 } else { -1.0 }) + corner(at, step) - corner(half, step),
        2 => 1.0 - 4.0 * (half - 0.5).abs(),
        _ => 2.0 * at - 1.0 - corner(at, step),
    }
}

/// Las dos notas de cada tecla del teléfono.
fn key(c: char) -> Option<(f64, f64)> {
    let at = "123A456B789C*0#D".find(c.to_ascii_uppercase())?;
    Some(([697.0, 770.0, 852.0, 941.0][at / 4], [1209.0, 1336.0, 1477.0, 1633.0][at % 4]))
}

pub fn wave(form: &Form) -> Result<Wave, String> {
    let between = |i: usize, low: f64, high: f64| {
        let help = || format!("{} ({low} - {high})", form.bad(i));
        Some(form.number(i)?).filter(|n| (low..=high).contains(n)).ok_or_else(help)
    };
    let samples = |seconds: f64| (seconds * RATE as f64) as usize;
    let rate = RATE as f64;
    let mut endless = true;
    let (seconds, volume, mut make): (f64, f64, Maker) = match form.op {
        Op::Tone => {
            let (step, kind) = (between(0, 1.0, 20_000.0)? / rate, form.choice(1));
            let make = move |i: usize| [shape(kind, (i as f64 * step).fract(), step); 2];
            (between(2, 0.1, 600.0)?, between(3, 0.0, 100.0)?, Box::new(make))
        }
        Op::Noise => {
            let (kind, mut random) = (form.choice(0), noise());
            let mut last = [0.0; 3];
            let make = move |_| {
                let white = random();
                let n = match kind {
                    0 => white * 0.6,
                    // El filtro económico de Paul Kellet: tres decibelios menos por octava.
                    1 => {
                        last[0] = 0.99765 * last[0] + white * 0.099046;
                        last[1] = 0.963 * last[1] + white * 0.2965164;
                        last[2] = 0.57 * last[2] + white * 1.0526913;
                        (last[0] + last[1] + last[2] + white * 0.1848) * 0.12
                    }
                    _ => {
                        last[0] = (last[0] + 0.02 * white) / 1.02;
                        last[0] * 3.5
                    }
                };
                [n; 2]
            };
            (between(1, 0.1, 600.0)?, between(2, 0.0, 100.0)?, Box::new(make))
        }
        Op::Sweep => {
            endless = false;
            let (from, to) = (between(0, 1.0, 20_000.0)?, between(1, 1.0, 20_000.0)?);
            let (seconds, even) = (between(2, 0.1, 600.0)?, form.choice(3) == 1);
            let (total, mut phase) = (samples(seconds) as f64, 0.0);
            let make = move |i: usize| {
                let part = i as f64 / total;
                let now = if even { from + (to - from) * part } else { from * (to / from).powf(part) };
                phase = (phase + now / rate).fract();
                [(phase * TAU).sin(); 2]
            };
            (seconds, between(4, 0.0, 100.0)?, Box::new(make))
        }
        Op::Binaural => {
            let left = between(0, 20.0, 1500.0)?;
            let right = left + between(1, 0.1, 100.0)?;
            let make = move |i: usize| [left, right].map(|n| (i as f64 * n / rate).fract() * TAU).map(f64::sin);
            (between(2, 0.1, 600.0)?, between(3, 0.0, 100.0)?, Box::new(make))
        }
        Op::Dtmf => {
            endless = false;
            let keys = form.text(0).chars().filter(|c| !c.is_whitespace() && !matches!(c, '-' | '(' | ')' | '.' | '+'));
            let keys: Vec<_> = keys.map(|c| key(c).ok_or_else(|| form.bad(0))).collect::<Result<_, _>>()?;
            if keys.is_empty() || keys.len() > 200 {
                return Err(tr("Write between 1 and 200 keys", "Escribe entre 1 y 200 teclas").into());
            }
            let (long, gap) = (samples(between(1, 20.0, 2000.0)? / 1000.0), samples(between(2, 20.0, 2000.0)? / 1000.0));
            let seconds = (keys.len() * (long + gap)) as f64 / rate;
            let make = move |i: usize| {
                let (which, at) = (i / (long + gap), i % (long + gap));
                let Some((low, high)) = keys.get(which).filter(|_| at < long) else { return [0.0; 2] };
                let volume = at.min(long - at).min(SOFT / 4) as f64 / (SOFT / 4) as f64;
                let t = at as f64 / rate * TAU;
                [((t * low).sin() + (t * high).sin()) / 2.0 * volume; 2]
            };
            (seconds, between(3, 0.0, 100.0)?, Box::new(make))
        }
        _ => {
            let (beat, bar) = (rate * 60.0 / between(0, 20.0, 400.0)?, form.whole(1, 1, 16)?);
            let make = move |i: usize| {
                // Cada golpe se cuenta desde el principio, para no atrasarse nunca.
                let which = (i as f64 / beat) as usize;
                let at = (i as f64 - which as f64 * beat) / rate;
                let note = if which.is_multiple_of(bar) { 1600.0 } else { 1000.0 };
                [(at * note * TAU).sin() * (-at * 90.0).exp(); 2]
            };
            (between(2, 0.1, 600.0)?, between(3, 0.0, 100.0)?, Box::new(make))
        }
    };
    let volume = volume / 100.0;
    let make = Box::new(move |i| make(i).map(|n| n * volume));
    Ok(Wave { make, total: samples(seconds), endless, at: 0 })
}

/// WAV de 16 bits.
pub fn wav(mut wave: Wave) -> Vec<u8> {
    let bytes = wave.total as u32 * 4;
    let mut out = Vec::with_capacity(bytes as usize + 44);
    out.extend(b"RIFF");
    out.extend((bytes + 36).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    // Sin comprimir, dos canales.
    out.extend([1u16, 2].iter().flat_map(|n| n.to_le_bytes()));
    out.extend([RATE as u32, RATE as u32 * 4].iter().flat_map(|n| n.to_le_bytes()));
    out.extend([4u16, 16].iter().flat_map(|n| n.to_le_bytes()));
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    while let Some(sample) = wave.next(false) {
        out.extend(sample.iter().flat_map(|n| ((n * 32767.0).round() as i16).to_le_bytes()));
    }
    out
}

/// Lo que está sonando. Se calla al soltarlo.
#[derive(Default)]
pub struct Player(Option<Child>);

impl Player {
    pub fn playing(&mut self) -> bool {
        if self.0.as_mut().is_some_and(|child| !matches!(child.try_wait(), Ok(None))) {
            self.0 = None;
        }
        self.0.is_some()
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn play(&mut self, mut command: Command) -> Result<(), String> {
        self.stop();
        self.0 = Some(command.stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| media::missing(&e))?);
        Ok(())
    }

    pub fn play_wave(&mut self, mut wave: Wave) -> Result<(), String> {
        let mut command = media::command("ffplay");
        // Sin pararse a adivinar qué le llega: así empieza enseguida.
        command.args(["-nodisp", "-autoexit", "-v", "error", "-probesize", "32", "-analyzeduration", "0"]);
        command.args(["-protocol_whitelist", "pipe", "-f", "f32le", "-sample_rate", &RATE.to_string(), "-ch_layout", "stereo"]);
        self.play({
            command.args(["-i", "pipe:0"]).stdin(Stdio::piped());
            command
        })?;
        let mut to = self.0.as_mut().and_then(|child| child.stdin.take()).expect("se ha pedido");
        std::thread::spawn(move || {
            loop {
                let part: Vec<u8> = std::iter::from_fn(|| wave.next(true))
                    .take(2048)
                    .flat_map(|sample| sample.map(|n| (n as f32).to_le_bytes()).concat())
                    .collect();
                // Al callar el reproductor, ya no hay a quién escribir.
                if part.is_empty() || to.write_all(&part).is_err() {
                    return;
                }
            }
        });
        Ok(())
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::defaults;

    fn made(op: Op, changes: &[(usize, &str)]) -> Result<Vec<[f64; 2]>, String> {
        let mut values = defaults(op);
        changes.iter().for_each(|(i, value)| values[*i] = (*value).into());
        let mut wave = wave(&Form { op, values: &values })?;
        Ok(std::iter::from_fn(|| wave.next(false)).collect())
    }

    /// Cuánto hay de una nota (Goertzel, a lo bruto).
    fn power(samples: &[f64], note: f64) -> f64 {
        let (mut a, mut b) = (0.0, 0.0);
        for (i, n) in samples.iter().enumerate() {
            let t = i as f64 * note / RATE as f64 * TAU;
            (a, b) = (a + n * t.sin(), b + n * t.cos());
        }
        (a * a + b * b).sqrt() / samples.len() as f64 * 2.0
    }

    #[test]
    fn each_sound_has_its_notes() {
        for kind in ["0", "1", "2", "3"] {
            let all = made(Op::Tone, &[(0, "440"), (1, kind), (2, "1"), (3, "50")]).unwrap();
            let left: Vec<f64> = all.iter().map(|s| s[0]).collect();
            assert_eq!(left.len(), RATE);
            assert!(power(&left, 440.0) > 0.25 && power(&left, 500.0) < 0.02, "{kind}");
            assert!(left[0] == 0.0 && left[RATE - 1].abs() < 0.01 && left.iter().all(|n| n.abs() <= 0.65), "{kind}");
        }
        let all = made(Op::Binaural, &[(0, "200"), (1, "10"), (2, "2"), (3, "100")]).unwrap();
        let side = |i: usize| all.iter().map(|s| s[i]).collect::<Vec<_>>();
        assert!(power(&side(0), 200.0) > 0.9 && power(&side(1), 210.0) > 0.9 && power(&side(1), 200.0) < 0.05);
        let all = made(Op::Dtmf, &[(0, "5"), (1, "500"), (2, "20"), (3, "100")]).unwrap();
        let left: Vec<f64> = all[..RATE / 2].iter().map(|s| s[0]).collect();
        assert!(power(&left, 770.0) > 0.4 && power(&left, 1336.0) > 0.4 && power(&left, 697.0) < 0.05);
        assert!(made(Op::Dtmf, &[(0, "55x")]).is_err() && made(Op::Tone, &[(0, "0")]).is_err());
    }

    #[test]
    fn the_metronome_keeps_time() {
        let all = made(Op::Metronome, &[(0, "140"), (1, "3"), (2, "60"), (3, "100")]).unwrap();
        let mut beats = Vec::new();
        for (i, s) in all.iter().enumerate() {
            if s[0].abs() > 0.3 && beats.last().is_none_or(|last| i - last > RATE / 10) {
                beats.push(i);
            }
        }
        assert_eq!(beats.len(), 140);
        let late = beats[139] as f64 - 139.0 * RATE as f64 * 60.0 / 140.0;
        assert!(late.abs() < 100.0, "{late}");
    }

    #[test]
    fn darker_noises_have_less_treble() {
        let treble = |kind: &str| {
            let all = made(Op::Noise, &[(0, kind), (1, "2"), (2, "50")]).unwrap();
            let left: Vec<f64> = all.iter().map(|s| s[0]).collect();
            let jumps: f64 = left.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
            jumps / left.iter().map(|n| n * n).sum::<f64>()
        };
        let [white, pink, brown] = ["0", "1", "2"].map(treble);
        assert!(white > pink * 2.0 && pink > brown * 2.0, "{white} {pink} {brown}");
    }

    #[test]
    fn a_wav_says_what_it_holds() {
        let values = [("100", "1000", "0.5", "0", "80")].map(|v| [v.0, v.1, v.2, v.3, v.4].map(String::from).to_vec());
        let bytes = wav(wave(&Form { op: Op::Sweep, values: &values[0] }).unwrap());
        assert_eq!(bytes.len(), 44 + RATE / 2 * 4);
        assert_eq!(infer::get(&bytes).unwrap().extension(), "wav");
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize, bytes.len() - 8);
    }
}
