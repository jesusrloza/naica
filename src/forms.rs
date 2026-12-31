//! Herramientas de «campos y resultado»: qué se pregunta en cada una y cómo se lee lo escrito.
use crate::calc::{self, Unit};
use crate::lang::tr;
use crate::tools::{Op, Panel};
use crate::{barcode, clock, crypt, design, paper, secrets};
use image::RgbaImage;
use std::str::FromStr;
use std::sync::Arc;

pub enum Input {
    Short,
    Lines,
    Secret,
    /// `#1A6B3B`.
    Color,
    Check,
    Choice(&'static [(&'static str, &'static str)]),
    Unit(&'static [Unit]),
    /// La ruta de una imagen, con un botón para elegirla.
    Picture,
    /// Un dibujo a mano: los trazos de `press::strokes`.
    Ink,
    /// Un número entre dos, con su barra.
    Range(f64, f64),
}

pub struct Field {
    english: &'static str,
    spanish: &'static str,
    /// Con qué empieza.
    pub value: &'static str,
    pub input: Input,
}

impl Field {
    pub const fn new(english: &'static str, spanish: &'static str, value: &'static str, input: Input) -> Field {
        Field { english, spanish, value, input }
    }

    pub fn name(&self) -> &'static str {
        tr(self.english, self.spanish)
    }

    /// Qué hace un campo cuyo nombre no basta, para leerlo antes de tener nada que probar.
    pub fn help(&self, op: Op) -> Option<&'static str> {
        Some(match (op, self.english) {
            (Op::CompareImages, "Show") => tr(
                "One over the other: a line you move uncovers the second image. Side by side: both at once. Differences: marks in color what changed.",
                "Una sobre otra: una línea que mueves destapa la segunda imagen. Lado a lado: las dos a la vez. Diferencias: marca en color lo que cambió.",
            ),
            (Op::CompareImages, "Tolerance") => tr(
                "How much a pixel must change to be marked, from 0 to 255. Low: even tiny changes, like the noise of a JPG. High: only clear changes.",
                "Cuánto debe cambiar un píxel para marcarlo, de 0 a 255. Baja: hasta los cambios mínimos, como el ruido de un JPG. Alta: solo los claros.",
            ),
            (Op::WhiteOut, _) => tr(
                "How far from pure white a color can be and still be removed. Raise it if a gray halo is left.",
                "Cuánto puede alejarse un color del blanco puro y aún quitarse. Súbela si queda un halo gris.",
            ),
            (Op::Signature, "Sensitivity") => tr(
                "How faint a stroke can be and still count as ink. Lower it if shadows of the paper show up.",
                "Lo tenue que puede ser un trazo para contar como tinta. Bájala si salen sombras del papel.",
            ),
            (_, "Fineness") => tr(
                "The size of the grain: low, big soft spots; high, fine grain.",
                "El tamaño del grano: baja, manchas grandes y suaves; alta, grano fino.",
            ),
            (_, "Variant") => tr(
                "Each number is another arrangement with the same colors. Write it down to make the same one again.",
                "Cada número es otra disposición con los mismos colores. Apúntalo para repetir la misma.",
            ),
            (Op::TypeScale, "Ratio") => tr(
                "How much bigger each size is than the one before: 1.2 is gentle, 1.618 is strong.",
                "Cuánto crece cada tamaño respecto al anterior: 1,2 es suave; 1,618, marcado.",
            ),
            (Op::BoxShadow, "Spread") => tr(
                "How much bigger than the box the shadow is before it blurs. Negative, smaller.",
                "Cuánto más grande que la caja es la sombra antes de difuminarse. Negativa, más pequeña.",
            ),
            (_, "Points per inch") => tr(
                "How sharp each page comes out: 72 for the screen, 150 to read, 300 to print. More points, bigger files.",
                "Lo nítida que sale cada página: 72 para la pantalla, 150 para leer, 300 para imprimir. Más puntos, archivos más grandes.",
            ),
            (Op::AudioVolume, _) => tr(
                "Positive, louder; negative, quieter. Every 6 dB is about double or half. Too much and it distorts.",
                "Positivo, más fuerte; negativo, más bajo. Cada 6 dB es más o menos el doble o la mitad. Si te pasas, se distorsiona.",
            ),
            (Op::AudioSilence, "Quieter than, dB") => tr(
                "What counts as silence: −50 dB is almost nothing; −30 dB also takes soft background noise.",
                "Lo que cuenta como silencio: −50 dB es casi nada; −30 dB también se lleva el ruido de fondo suave.",
            ),
            (Op::AudioPitch, _) => tr(
                "12 semitones are an octave. Positive, higher; negative, lower. The speed stays the same.",
                "12 semitonos son una octava. Positivo, más agudo; negativo, más grave. La velocidad no cambia.",
            ),
            (Op::Binaural, "Difference between ears, Hz") => tr(
                "Each ear hears a slightly different tone, and you hear a beat as fast as the difference. Use headphones.",
                "Cada oído oye un tono un poco distinto, y se oye un pulso tan rápido como la diferencia. Usa auriculares.",
            ),
            (Op::Threshold, _) => tr(
                "What is lighter than this turns white, and the rest black.",
                "Lo más claro que esto queda blanco, y lo demás negro.",
            ),
            (Op::Solarize, _) => tr("Tones lighter than this are inverted.", "Los tonos más claros que esto se invierten."),
            (Op::Posterize, _) => {
                tr("Fewer tones, a flatter look, like a poster.", "Menos tonos, un aspecto más plano, de cartel.")
            }
            (Op::AudioJoin, "Mix the end with the next, seconds") => tr(
                "Each one fades out while the next fades in. With 0 they play one after the other.",
                "Cada una se apaga mientras entra la siguiente. Con 0 van una tras otra.",
            ),
            (Op::Spectrogram, "More room for low notes") => {
                tr("Low notes take more height, as the ear hears them.", "Los graves ocupan más alto, como los oye el oído.")
            }
            (Op::PdfWatermark, "Behind the content") => tr(
                "Under the text and pictures. If the page has a solid background, it can hide the mark.",
                "Debajo del texto y las imágenes. Si la página tiene un fondo lleno, puede taparla.",
            ),
            (Op::Stitch, "Remove what is repeated") => tr(
                "For screenshots of a page scrolled bit by bit: what shows in two in a row is kept once.",
                "Para capturas de una página desplazada poco a poco: lo que sale en dos seguidas queda una vez.",
            ),
            (Op::Turn, "Straighten, degrees") => {
                tr("Small turns to level a crooked photo.", "Giros pequeños para nivelar una foto torcida.")
            }
            (Op::Compound, "Compounded") => tr(
                "How often the interest joins the amount and starts earning too. More often, a little more.",
                "Cada cuánto el interés se suma y empieza a rendir también. Más a menudo, un poco más.",
            ),
            (Op::Markup, "Markup, %") => tr(
                "What you add on top of the cost. It is not the margin: a 50 % markup is a 33 % margin.",
                "Lo que sumas al costo. No es el margen: un recargo del 50 % es un margen del 33 %.",
            ),
            (Op::JwtSign, "Algorithm") => tr(
                "All three sign with the same key that checks; a longer number, a longer signature.",
                "Los tres firman con la misma clave que comprueba; un número mayor, una firma más larga.",
            ),
            (_, "Still readable if damaged") => tr(
                "More, a denser code that still reads with a scratch or a logo on top.",
                "Más, un código más denso que se lee aunque esté rayado o lleve un logo encima.",
            ),
            _ => return None,
        })
    }
}

/// Con lo que empieza el editor de LaTeX.
const SAMPLE: &str = r"\documentclass{article}
\usepackage[utf8]{inputenc}
\usepackage{amsmath}

\title{Naica}
\author{}
\date{}

\begin{document}
\maketitle

\section{Área}
\[ \int_0^1 x^2 \, dx = \frac{1}{3} \]

\begin{itemize}
  \item Uno
  \item Dos
\end{itemize}
\end{document}
";

#[derive(Debug, PartialEq)]
pub enum Answer {
    /// Nombre y valor; el primero es el que se busca.
    Rows(Vec<(String, String)>),
    /// Un texto para copiar entero, y algo que decir de él.
    Text(String, String),
    /// Un dibujo SVG.
    Picture(String),
    /// Las páginas de un documento, en SVG.
    Pages(Vec<String>),
    /// Un PDF ya hecho, sus primeras páginas dibujadas y cuántas tiene.
    Pdf {
        bytes: Arc<Vec<u8>>,
        pages: Vec<RgbaImage>,
        total: usize,
    },
    /// CSS, y un dibujo de cómo se ve.
    Css(String, String),
    Image(RgbaImage),
    /// Archivos con su nombre, y algo que enseñar de ellos.
    Files(Vec<(String, Vec<u8>)>, RgbaImage),
}

const fn f(english: &'static str, spanish: &'static str, value: &'static str, input: Input) -> Field {
    Field::new(english, spanish, value, input)
}

const fn n(english: &'static str, spanish: &'static str, value: &'static str) -> Field {
    f(english, spanish, value, Input::Short)
}

const HOW_MANY: Field = n("How many", "Cuántos", "1");
const COMMENT: Field = n("Comment", "Comentario", "");
const AMOUNT: Field = f("Amount, %", "Cantidad, %", "100", Input::Range(0.0, 100.0));
const DARK: Field = f("Dark", "Oscura", "0", Input::Check);
const BEHIND: Field = f("Background", "Fondo", "#CFE3D4", Input::Color);
const PADDING: Field = f("Margin, %", "Margen, %", "8", Input::Range(0.0, 30.0));
const CLEAR: Field = f("Transparent background", "Fondo transparente", "0", Input::Check);
const WIDTH: Field = n("Width", "Ancho", "800");
const HEIGHT: Field = n("Height", "Alto", "600");
const WIDE: Field = n("Width", "Ancho", "1920");
const HIGH: Field = n("Height", "Alto", "1080");
const VARIANT: Field = f("Variant", "Variante", "1", Input::Range(1.0, 500.0));
const PAGES: Field = n("Pages; empty, all", "Páginas; vacío, todas", "");
const PAPER: &[(&str, &str)] = &[("A4", "A4"), ("Letter", "Carta"), ("Legal", "Oficio"), ("A3", "A3"), ("A5", "A5")];
const PLACE: Field = f(
    "Where",
    "Dónde",
    "0",
    Input::Choice(&[
        ("Bottom center", "Abajo en el centro"),
        ("Bottom right", "Abajo a la derecha"),
        ("Bottom left", "Abajo a la izquierda"),
        ("Top center", "Arriba en el centro"),
        ("Top right", "Arriba a la derecha"),
        ("Top left", "Arriba a la izquierda"),
    ]),
);
const LETTER: Field = f("Letter size", "Tamaño de letra", "10", Input::Range(5.0, 40.0));
const INK: Field = f("Color", "Color", "#222222", Input::Color);
const EDGE: Field = f("Distance to the edge, mm", "Distancia al borde, mm", "10", Input::Range(2.0, 50.0));
const DPI: Field = f("Points per inch", "Puntos por pulgada", "150", Input::Range(36.0, 600.0));
const GAP: Field = f("Space, mm", "Separación, mm", "5", Input::Range(0.0, 30.0));
const START: Field = n("Start", "Inicio", "0");
const END: Field = n("End; empty, to the end", "Final; vacío, hasta el final", "");
const TIMES: Field = f("Times faster", "Veces más rápido", "1.5", Input::Range(0.25, 4.0));
/// En el orden de `media::TO_SOUND`.
const TO_SOUND: &[(&str, &str)] =
    &[("MP3", "MP3"), ("M4A", "M4A"), ("OGG", "OGG"), ("Opus", "Opus"), ("FLAC", "FLAC"), ("WAV", "WAV")];
const LASTS: Field = n("Seconds, when saving", "Segundos, al guardar", "30");
/// Bajo al empezar: un tono fuerte con auriculares hace daño.
const VOLUME: Field = f("Volume, %", "Volumen, %", "20", Input::Range(0.0, 100.0));
/// En el orden de `design::SIZES`.
const NETWORK: Field = f(
    "For",
    "Para",
    "0",
    Input::Choice(&[
        ("Instagram post", "Publicación de Instagram"),
        ("Square", "Cuadrada"),
        ("Instagram story", "Historia de Instagram"),
        ("X post", "Publicación de X"),
        ("X header", "Encabezado de X"),
        ("LinkedIn post", "Publicación de LinkedIn"),
        ("LinkedIn banner", "Portada de LinkedIn"),
        ("YouTube thumbnail", "Miniatura de YouTube"),
        ("YouTube banner", "Portada de YouTube"),
        ("Link preview", "Vista previa de enlace"),
        ("Pinterest pin", "Pin de Pinterest"),
    ]),
);

/// Los documentos comparten lo escrito: una cotización pasa a factura sin volver a llenarla.
pub fn key(op: Op) -> Op {
    if op.panel() == Panel::Papers { Op::Invoice } else { op }
}

#[rustfmt::skip]
pub fn fields(op: Op) -> &'static [Field] {
    use Input::{Check, Choice, Color, Ink, Lines, Picture, Range, Secret, Unit};
    match op {
        Op::Waveform => const { &[n("Width", "Ancho", "1600"), n("Height", "Alto", "400"), f("Color", "Color", "#2C8A4B", Color), f("Background", "Fondo", "#FFFFFF", Color), CLEAR] },
        Op::Spectrogram => const { &[n("Width", "Ancho", "1200"), n("Height", "Alto", "512"), f("Colors", "Colores", "2", Choice(&[("Rainbow", "Arcoíris"), ("Green and yellow", "Verde y amarillo"), ("Purple and orange", "Morado y naranja"), ("Green", "Verde")])), f("More room for low notes", "Más sitio para los graves", "0", Check)] },
        Op::AudioTrim => const { &[START, END] },
        Op::AudioJoin => const { &[n("Mix the end with the next, seconds", "Mezclar el final con el siguiente, segundos", "0"), f("Format", "Formato", "0", Choice(TO_SOUND))] },
        Op::AudioConvert => const { &[f("Format", "Formato", "0", Choice(TO_SOUND)), f("Quality", "Calidad", "1", Choice(&[("128 kbit/s", "128 kbit/s"), ("192 kbit/s", "192 kbit/s"), ("256 kbit/s", "256 kbit/s"), ("320 kbit/s", "320 kbit/s")]))] },
        Op::ExtractAudio => const { &[f("Format", "Formato", "0", Choice(&[("As it is, without loss", "Tal cual, sin pérdida"), ("MP3", "MP3"), ("M4A", "M4A"), ("OGG", "OGG"), ("Opus", "Opus"), ("FLAC", "FLAC"), ("WAV", "WAV")]))] },
        Op::AudioVolume => const { &[f("Change, dB", "Cambio, dB", "6", Range(-30.0, 30.0))] },
        Op::AudioNormalize => const { &[f("For", "Para", "0", Choice(&[("Music and social media (-14 LUFS)", "Música y redes (-14 LUFS)"), ("Podcast (-16 LUFS)", "Pódcast (-16 LUFS)"), ("Television (-23 LUFS)", "Televisión (-23 LUFS)")]))] },
        Op::AudioFade => const { &[n("Fade in, seconds", "Entrada, segundos", "2"), n("Fade out, seconds", "Salida, segundos", "3")] },
        Op::AudioTempo | Op::AudioSpeed => const { &[TIMES] },
        Op::AudioPitch => const { &[f("Semitones", "Semitonos", "2", Range(-12.0, 12.0))] },
        Op::AudioSilence => const { &[f("Quieter than, dB", "Más bajo que, dB", "-45", Range(-80.0, -20.0)), n("Longer than, seconds", "Más largo que, segundos", "0.5")] },
        Op::AudioMono => const { &[f("Keep", "Usar", "0", Choice(&[("Both sides mixed", "Los dos lados mezclados"), ("Only the left", "Solo el izquierdo"), ("Only the right", "Solo el derecho")]))] },
        Op::VideoTrim => const { &[START, END, f("Cut", "Corte", "0", Choice(&[("Exact", "Exacto"), ("Fast, without loss", "Rápido, sin pérdida")]))] },
        Op::VideoCrop => const { &[n("Area", "Zona", "")] },
        Op::VideoCompress => const { &[f("Quality", "Calidad", "1", Choice(&[("High", "Alta"), ("Medium", "Media"), ("Low", "Baja")])), f("Format", "Formato", "0", Choice(&[("H.264, opens everywhere", "H.264, se abre en todas partes"), ("H.265, smaller", "H.265, más pequeño"), ("AV1, smallest", "AV1, el más pequeño")])), f("Reduce to", "Reducir a", "0", Choice(&[("Same size", "Mismo tamaño"), ("1080p", "1080p"), ("720p", "720p"), ("480p", "480p")]))] },
        Op::VideoResize => const { &[f("Size", "Tamaño", "3", Choice(&[("2160p (4K)", "2160p (4K)"), ("1440p", "1440p"), ("1080p", "1080p"), ("720p", "720p"), ("480p", "480p"), ("360p", "360p")])), n("Or this width, in points", "O este ancho, en puntos", "")] },
        Op::VideoConvert => const { &[f("Format", "Formato", "0", Choice(&[("MP4", "MP4"), ("WebM", "WebM"), ("MKV", "MKV"), ("MOV", "MOV"), ("AVI", "AVI")]))] },
        Op::VideoRotate => const { &[f("Turn", "Giro", "0", Choice(&[("Right, 90°", "A la derecha, 90°"), ("Left, 90°", "A la izquierda, 90°"), ("Half turn", "Media vuelta"), ("Left to right (mirror)", "De izquierda a derecha (espejo)"), ("Upside down (mirror)", "De arriba abajo (espejo)")]))] },
        Op::VideoSpeed => const { &[TIMES, f("Without sound", "Sin sonido", "0", Check)] },
        Op::VideoFrames => const { &[n("One every, seconds", "Uno cada, segundos", "1"), f("Format", "Formato", "0", Choice(&[("JPG", "JPG"), ("PNG", "PNG")]))] },
        Op::Thumbnails => const { &[f("Columns", "Columnas", "4", Range(1.0, 12.0)), f("Rows", "Filas", "4", Range(1.0, 20.0)), f("Width of each one", "Ancho de cada una", "320", Range(80.0, 1000.0))] },
        Op::Tone => const { &[n("Frequency, Hz", "Frecuencia, Hz", "440"), f("Shape", "Forma", "0", Choice(&[("Sine", "Senoidal"), ("Square", "Cuadrada"), ("Triangle", "Triangular"), ("Sawtooth", "De sierra")])), LASTS, VOLUME] },
        Op::Noise => const { &[f("Kind", "Tipo", "1", Choice(&[("White", "Blanco"), ("Pink", "Rosa"), ("Brown", "Marrón")])), LASTS, VOLUME] },
        Op::Sweep => const { &[n("From, Hz", "Desde, Hz", "20"), n("To, Hz", "Hasta, Hz", "20000"), n("Seconds", "Segundos", "10"), f("Changes", "Cambia", "0", Choice(&[("By octaves", "Por octavas"), ("Evenly", "Por igual")])), VOLUME] },
        Op::Binaural => const { &[n("Base, Hz", "Base, Hz", "200"), n("Difference between ears, Hz", "Diferencia entre oídos, Hz", "10"), LASTS, VOLUME] },
        Op::Dtmf => const { &[n("Keys", "Teclas", "0123456789"), n("Each key, ms", "Cada tecla, ms", "150"), n("Pause, ms", "Pausa, ms", "80"), VOLUME] },
        Op::Metronome => const { &[f("Beats per minute", "Pulsos por minuto", "100", Range(20.0, 300.0)), f("Beats per bar", "Pulsos por compás", "4", Range(1.0, 12.0)), LASTS, VOLUME] },
        Op::AnyUnit => const { &[n("Amount and unit", "Cantidad y unidad", "180 lb")] },
        Op::Length => const { &[n("Amount", "Cantidad", "1"), f("Unit", "Unidad", "2", Unit(calc::LENGTH))] },
        Op::Weight => const { &[n("Amount", "Cantidad", "1"), f("Unit", "Unidad", "2", Unit(calc::WEIGHT))] },
        Op::Temperature => const { &[n("Degrees", "Grados", "20"), f("Scale", "Escala", "0", Choice(&[("Celsius", "Celsius"), ("Fahrenheit", "Fahrenheit"), ("Kelvin", "Kelvin")]))] },
        Op::Speed => const { &[n("Amount", "Cantidad", "100"), f("Unit", "Unidad", "1", Unit(calc::SPEED))] },
        Op::Area => const { &[n("Amount", "Cantidad", "1"), f("Unit", "Unidad", "1", Unit(calc::AREA))] },
        Op::Volume => const { &[n("Amount", "Cantidad", "1"), f("Unit", "Unidad", "1", Unit(calc::VOLUME))] },
        Op::DataSize => const { &[n("Amount", "Cantidad", "1"), f("Unit", "Unidad", "4", Unit(calc::DATA))] },
        Op::PxToRem => const { &[n("Pixels", "Píxeles", "24"), n("Base size", "Tamaño base", "16")] },
        Op::Viewport => const { &[n("Pixels", "Píxeles", "320"), n("Screen width", "Ancho de la pantalla", "1440"), n("Screen height", "Alto de la pantalla", "900")] },
        Op::Dpi => const { &[n("Width in pixels", "Ancho en píxeles", "1920"), n("Height in pixels", "Alto en píxeles", "1080"), n("Screen diagonal, in inches", "Diagonal de la pantalla, en pulgadas", "24"), n("Print at, in DPI", "Imprimir a, en DPI", "300")] },
        Op::Resolution => const { &[n("Width", "Ancho", "1920"), n("Height", "Alto", "1080")] },
        Op::Aspect => const { &[n("Width", "Ancho", "1920"), n("Height", "Alto", "1080"), n("New width", "Ancho nuevo", "1280"), n("or new height", "o alto nuevo", "")] },

        Op::Percentage => const { &[n("Percentage or part", "Porcentaje o parte", "15"), n("Total", "Total", "240")] },
        Op::PercentChange => const { &[n("Before", "Antes", "80"), n("After", "Después", "100")] },
        Op::Ratio => const { &[n("First", "Primero", "1920"), n("Second", "Segundo", "1080")] },
        Op::Proportion => const { &[n("If", "Si", "3"), n("is to", "es a", "12"), n("then", "entonces", "5")] },
        Op::Average => const { &[f("Numbers", "Números", "8 9 7.5 10", Lines)] },
        Op::Weighted => const { &[f("Value and weight, one per line", "Valor y peso, uno por línea", "9 40\n8 60", Lines)] },
        Op::Prime => const { &[n("Whole number", "Número entero", "360")] },
        Op::GcdLcm => const { &[n("Whole numbers", "Números enteros", "12 18 30")] },
        Op::Factorial => const { &[n("Whole number", "Número entero", "20")] },
        Op::Power => const { &[n("Base", "Base", "2"), n("Exponent", "Exponente", "10")] },
        Op::Logarithm => const { &[n("Number", "Número", "1000"), n("Base", "Base", "10")] },
        Op::Modulo => const { &[n("Dividend", "Dividendo", "-17"), n("Divisor", "Divisor", "5")] },
        Op::Quadratic => const { &[n("a (x²)", "a (x²)", "1"), n("b (x)", "b (x)", "-3"), n("c", "c", "2")] },
        Op::Fraction => const { &[n("Operation", "Operación", "1/2 + 3/4")] },
        Op::Roman => const { &[n("Number or Roman numeral", "Número o número romano", "2026")] },
        Op::NumberWords => const { &[n("Number", "Número", "1234.56"), f("Language", "Idioma", "0", Choice(&[("Spanish", "Español"), ("English", "Inglés")]))] },
        Op::AmountWords => const { &[n("Amount", "Importe", "1234.56"), f("Language", "Idioma", "0", Choice(&[("Spanish", "Español"), ("English", "Inglés")])), f("Currency", "Moneda", "0", Choice(calc::CURRENCIES))] },

        Op::Compound => const { &[n("Initial amount", "Cantidad inicial", "10000"), n("Yearly interest, %", "Interés anual, %", "8"), n("Years", "Años", "10"), n("Added each month", "Aportación al mes", "0"), f("Compounded", "Se capitaliza", "3", Choice(&[("every year", "cada año"), ("every six months", "cada semestre"), ("every quarter", "cada trimestre"), ("every month", "cada mes"), ("every day", "cada día")]))] },
        Op::SimpleInterest => const { &[n("Amount", "Cantidad", "10000"), n("Yearly interest, %", "Interés anual, %", "8"), n("Years", "Años", "3")] },
        Op::Cagr => const { &[n("Initial value", "Valor inicial", "10000"), n("Final value", "Valor final", "18000"), n("Years", "Años", "5")] },
        Op::Loan => const { &[n("Amount", "Cantidad", "100000"), n("Yearly interest, %", "Interés anual, %", "12"), n("Months", "Meses", "36")] },
        Op::Mortgage => const { &[n("Price of the home", "Precio de la vivienda", "2000000"), n("Down payment", "Enganche", "400000"), n("Yearly interest, %", "Interés anual, %", "10"), n("Years", "Años", "20"), n("Yearly taxes and insurance", "Impuestos y seguros al año", "0")] },
        Op::Sip => const { &[n("Added each month", "Aportación al mes", "2000"), n("Yearly return, %", "Rendimiento anual, %", "10"), n("Years", "Años", "15")] },
        Op::Inflation => const { &[n("Amount today", "Cantidad hoy", "1000"), n("Yearly inflation, %", "Inflación anual, %", "4.5"), n("Years", "Años", "10")] },
        Op::SavingsGoal => const { &[n("Goal", "Meta", "50000"), n("Already saved", "Ya ahorrado", "5000"), n("Months", "Meses", "24"), n("Yearly interest, %", "Interés anual, %", "0")] },
        Op::Rule72 => const { &[n("Yearly interest, %", "Interés anual, %", "8")] },
        Op::Discount => const { &[n("Price", "Precio", "1200"), n("Discount, %", "Descuento, %", "25"), n("Extra discount, %", "Descuento adicional, %", "0")] },
        Op::Tip => const { &[n("Bill", "Cuenta", "850"), n("Tip, %", "Propina, %", "15"), n("People", "Personas", "2")] },
        Op::SplitBill => const { &[f("Who and how much, one per line", "Quién y cuánto, uno por línea", "Ana 250\nLuis 400", Lines), n("Tip, %", "Propina, %", "10")] },
        Op::UnitPrice => const { &[f("Product | amount | price, one per line", "Producto | cantidad | precio, uno por línea", "A | 500 | 35\nB | 750 | 48", Lines)] },
        Op::Vat => const { &[n("Amount", "Importe", "1000"), n("Tax, %", "Impuesto, %", "16"), f("The amount", "El importe", "0", Choice(&[("does not include tax", "no incluye el impuesto"), ("already includes tax", "ya incluye el impuesto")]))] },
        Op::Margin => const { &[n("Cost", "Costo", "60"), n("Selling price", "Precio de venta", "100")] },
        Op::Markup => const { &[n("Cost", "Costo", "60"), n("Markup, %", "Recargo, %", "50")] },
        Op::BreakEven => const { &[n("Fixed costs", "Costos fijos", "20000"), n("Price per unit", "Precio por unidad", "150"), n("Cost per unit", "Costo por unidad", "70")] },
        Op::Revenue => const { &[n("Price", "Precio", "200"), n("Sales per month", "Ventas al mes", "150"), n("Monthly growth, %", "Crecimiento al mes, %", "0")] },
        Op::Commission => const { &[n("Sales", "Ventas", "50000"), n("Commission, %", "Comisión, %", "5"), n("Base salary", "Sueldo base", "0")] },
        Op::Salary => const { &[n("Pay", "Sueldo", "20000"), f("Per", "Por", "4", Choice(&[("hour", "hora"), ("day", "día"), ("week", "semana"), ("half month", "quincena"), ("month", "mes"), ("year", "año")])), n("Hours per week", "Horas por semana", "40"), n("Days per week", "Días por semana", "5")] },
        Op::Roi => const { &[n("Invested", "Invertido", "10000"), n("Received", "Recibido", "13500"), n("Years", "Años", "1")] },
        Op::Roas => const { &[n("Revenue from ads", "Ingresos por anuncios", "12000"), n("Spent on ads", "Gasto en anuncios", "3000")] },
        Op::Conversion => const { &[n("Conversions", "Conversiones", "45"), n("Visits", "Visitas", "1500")] },
        Op::Ctr => const { &[n("Clicks", "Clics", "320"), n("Impressions", "Impresiones", "25000")] },
        Op::Cpm => const { &[n("Cost", "Costo", "500"), n("Impressions", "Impresiones", "40000")] },
        Op::Cpc => const { &[n("Cost", "Costo", "500"), n("Clicks", "Clics", "250")] },
        Op::Freelance => const { &[n("What you want to earn a year", "Lo que quieres ganar al año", "360000"), n("Yearly expenses", "Gastos al año", "40000"), n("Taxes, %", "Impuestos, %", "20"), n("Weeks off", "Semanas libres", "6"), n("Billable hours per week", "Horas facturables por semana", "25")] },

        Op::TimeMath => const { &[n("Times to add or subtract", "Tiempos que sumar o restar", "1:30 + 2:45 - 0:20")] },
        Op::DateDiff => const { &[n("From", "Desde", ""), n("To", "Hasta", "2030-01-01")] },
        Op::Zones => const { &[n("Date and time", "Fecha y hora", ""), n("In", "En", "Mexico City"), f("To these places, one per line", "A estos sitios, uno por línea", "Madrid\nNew York\nTokyo", Lines)] },
        Op::WorldClock => const { &[f("Places, one per line", "Sitios, uno por línea", "Mexico City\nNew York\nMadrid\nTokyo", Lines)] },
        Op::WeekNumber => const { &[n("Date", "Fecha", "")] },
        Op::RelativeTime => const { &[n("Date, or date and time", "Fecha, o fecha y hora", "2030-01-01")] },
        Op::Duration => const { &[n("From", "Desde", "9:15"), n("To", "Hasta", "17:40"), n("Break", "Descanso", "0:30")] },
        Op::WorkingDays => const { &[n("From", "Desde", ""), n("To", "Hasta", "2030-01-01"), f("Holidays, one per line", "Días festivos, uno por línea", "", Lines)] },
        Op::AddDays => const { &[n("Date", "Fecha", ""), n("Add", "Sumar", "30"), f("Of these", "De esto", "0", Choice(&[("days", "días"), ("working days", "días laborables"), ("weeks", "semanas"), ("months", "meses"), ("years", "años")]))] },
        Op::Age => const { &[n("Date of birth", "Fecha de nacimiento", "1990-05-20"), n("On", "El día", "")] },
        Op::Countdown => const { &[n("Date, or date and time", "Fecha, o fecha y hora", "2030-01-01")] },

        Op::Bmi => const { &[f("Units", "Unidades", "0", Choice(&[("kg and cm", "kg y cm"), ("pounds and inches", "libras y pulgadas")])), n("Weight", "Peso", "70"), n("Height", "Estatura", "170")] },
        Op::Calories => const { &[f("Sex", "Sexo", "0", Choice(&[("Female", "Mujer"), ("Male", "Hombre")])), n("Age", "Edad", "30"), n("Weight, kg", "Peso, kg", "65"), n("Height, cm", "Estatura, cm", "165"), f("Activity", "Actividad", "1", Choice(&[("very little", "muy poca"), ("1 to 3 days a week", "de 1 a 3 días por semana"), ("3 to 5 days a week", "de 3 a 5 días por semana"), ("6 or 7 days a week", "6 o 7 días por semana"), ("very intense", "muy intensa")]))] },
        Op::Fuel => const { &[n("Distance", "Distancia", "350"), n("Consumption", "Consumo", "14"), f("Measured in", "Medido en", "0", Choice(&[("km per liter", "km por litro"), ("liters per 100 km", "litros por 100 km"), ("miles per US gallon", "millas por galón de EE. UU.")])), n("Price per liter or gallon", "Precio por litro o galón", "24")] },
        Op::Electricity => const { &[n("Power, in watts", "Potencia, en vatios", "1200"), n("Hours a day", "Horas al día", "3"), n("Price per kWh", "Precio por kWh", "2.5")] },
        Op::Pace => const { &[n("Distance, km", "Distancia, km", "10"), n("Time", "Tiempo", "52:30")] },

        Op::RandomNumber => const { &[n("From", "Desde", "1"), n("To", "Hasta", "100"), HOW_MANY, f("Without repeats", "Sin repetir", "0", Check)] },
        Op::RandomColor => const { &[n("How many", "Cuántos", "5")] },
        Op::RandomName => const { &[n("How many", "Cuántos", "5")] },
        Op::Picker => const { &[f("Options, one per line", "Opciones, una por línea", "", Lines), HOW_MANY] },
        Op::Dice => const { &[n("Dice", "Dados", "2d6+1")] },

        Op::Password => const { &[n("Length", "Largo", "20"), f("Capitals", "Mayúsculas", "1", Check), f("Lower case", "Minúsculas", "1", Check), f("Numbers", "Números", "1", Check), f("Symbols", "Símbolos", "1", Check), f("Without look-alikes (0 O 1 l I)", "Sin los que se confunden (0 O 1 l I)", "1", Check), HOW_MANY] },
        Op::Passphrase => const { &[n("Words", "Palabras", "6"), n("Between words", "Entre palabras", "-"), f("Language", "Idioma", "0", Choice(&[("Spanish, without accents", "Español, sin tildes"), ("English", "Inglés")])), f("Capital letter in each word", "Mayúscula en cada palabra", "0", Check), HOW_MANY] },
        Op::Pin => const { &[n("Digits", "Cifras", "6"), HOW_MANY] },
        Op::RandomString => const { &[n("Length", "Largo", "32"), f("Characters", "Caracteres", "0", Choice(&[("Letters and numbers", "Letras y números"), ("Letters", "Letras"), ("Lower case and numbers", "Minúsculas y números"), ("Numbers", "Números")])), HOW_MANY] },
        Op::Secret => const { &[n("Bytes", "Bytes", "32"), f("Written as", "Escrito en", "0", Choice(&[("Base64 for URL", "Base64 para URL"), ("Hexadecimal", "Hexadecimal"), ("Base64", "Base64")])), HOW_MANY] },
        Op::Totp => const { &[f("Secret key or otpauth:// address", "Clave secreta o dirección otpauth://", "", Secret), n("Digits", "Cifras", "6"), n("Seconds", "Segundos", "30")] },
        Op::KeyPair => const { &[f("Kind", "Tipo", "0", Choice(&[("Ed25519", "Ed25519"), ("P-256", "P-256"), ("RSA 2048", "RSA 2048"), ("RSA 3072", "RSA 3072"), ("RSA 4096", "RSA 4096")])), f("Format", "Formato", "0", Choice(&[("PEM", "PEM"), ("OpenSSH", "OpenSSH")])), COMMENT] },

        Op::EncryptText => const { &[f("Text", "Texto", "", Lines), f("Password", "Contraseña", "", Secret), f("Password again", "Otra vez la contraseña", "", Secret)] },
        Op::DecryptText => const { &[f("Encrypted text", "Texto cifrado", "", Lines), f("Password", "Contraseña", "", Secret)] },
        Op::JwtDecode => const { &[f("Token", "Token", "", Lines), f("Key, to check the signature", "Clave, para comprobar la firma", "", Secret)] },
        Op::JwtSign => const { &[f("Content, in JSON", "Contenido, en JSON", "{\"sub\": \"1234\", \"name\": \"Ana\"}", Lines), f("Key", "Clave", "", Secret), f("Algorithm", "Algoritmo", "0", Choice(&[("HS256", "HS256"), ("HS384", "HS384"), ("HS512", "HS512")])), n("Expires in hours; 0, never", "Caduca en horas; 0, nunca", "24")] },

        Op::Qr => const { &[f("Text or address", "Texto o dirección", "https://example.com", Lines), barcode::LEVEL, barcode::COLOR] },
        Op::WifiQr => const { &[n("Network name", "Nombre de la red", ""), f("Password", "Contraseña", "", Secret), f("Security", "Seguridad", "0", Choice(&[("WPA / WPA2 / WPA3", "WPA / WPA2 / WPA3"), ("WEP", "WEP"), ("None", "Ninguna")])), f("Hidden network", "Red oculta", "0", Check), barcode::COLOR] },
        Op::VcardQr => const { &[n("First name", "Nombre", ""), n("Last name", "Apellidos", ""), n("Phone", "Teléfono", ""), n("Email", "Correo", ""), n("Company", "Empresa", ""), n("Job title", "Puesto", ""), n("Website", "Sitio web", ""), barcode::COLOR] },
        Op::Barcode => const { &[n("Text", "Texto", "NAICA-2026"), f("Kind", "Tipo", "0", Choice(&[("Code 128", "Code 128"), ("Code 39", "Code 39")]))] },
        Op::Ean => const { &[n("12 or 13 digits, or 7 or 8", "12 o 13 cifras, o 7 u 8", "750105530001")] },
        Op::Upc => const { &[n("11 or 12 digits", "11 o 12 cifras", "03600029145")] },

        Op::Crop => const { &[n("Area", "Zona", ""), f("Proportion", "Proporción", "0", Choice(&[("Free", "Libre"), ("1:1", "1:1"), ("4:3", "4:3"), ("3:2", "3:2"), ("16:9", "16:9"), ("9:16", "9:16"), ("4:5", "4:5")]))] },
        Op::Turn => const { &[f("Turn", "Giro", "1", Choice(&[("None", "Ninguno"), ("Right", "Derecha"), ("Half turn", "Media vuelta"), ("Left", "Izquierda")])), f("Straighten, degrees", "Enderezar, grados", "0", Range(-45.0, 45.0)), f("Transparent corners", "Esquinas transparentes", "1", Check), f("Color of the corners", "Color de las esquinas", "#FFFFFF", Color)] },
        Op::Flip => const { &[f("Direction", "Sentido", "0", Choice(&[("Left and right", "Izquierda y derecha"), ("Up and down", "Arriba y abajo"), ("Both", "Los dos")]))] },
        Op::Transform => const { &[f("Turn, degrees", "Girar, grados", "0", Range(-180.0, 180.0)), f("Size, %", "Tamaño, %", "100", Range(10.0, 300.0)), f("Slant, degrees", "Inclinar, grados", "0", Range(-60.0, 60.0))] },
        Op::Circle => const { &[f("Ring, %", "Aro, %", "0", Range(0.0, 20.0)), f("Color", "Color", "#2C6A3B", Color)] },
        Op::Rounded => const { &[f("Radius, %", "Radio, %", "12", Range(0.0, 50.0))] },
        Op::Border => const { &[f("Thickness, %", "Grosor, %", "5", Range(0.0, 40.0)), f("Color", "Color", "#FFFFFF", Color), f("Rounded corners, %", "Esquinas redondas, %", "0", Range(0.0, 50.0))] },

        Op::Adjust => const { &[f("Brightness", "Brillo", "0", Range(-100.0, 100.0)), f("Contrast", "Contraste", "0", Range(-100.0, 100.0)), f("Saturation", "Saturación", "0", Range(-100.0, 100.0)), f("Warmth", "Calidez", "0", Range(-100.0, 100.0))] },
        Op::Gray => const { &[AMOUNT] },
        Op::Sepia => const { &[AMOUNT] },
        Op::Duotone => const { &[f("Shadows", "Sombras", "#16324F", Color), f("Lights", "Luces", "#F2D479", Color)] },
        Op::Colorize => const { &[f("Color", "Color", "#2C6A3B", Color), AMOUNT] },
        Op::Hue => const { &[f("Degrees", "Grados", "90", Range(-180.0, 180.0))] },
        Op::Gamma => const { &[f("Gamma, above 1 is lighter", "Gamma, más de 1 aclara", "1.5", Range(0.2, 5.0))] },
        Op::Blur => const { &[f("Amount", "Cantidad", "15", Range(0.0, 100.0))] },
        Op::Sharpen => const { &[f("Amount", "Cantidad", "50", Range(0.0, 200.0))] },
        Op::Vignette => const { &[f("Amount", "Cantidad", "60", Range(0.0, 100.0))] },
        Op::Grain => const { &[f("Amount", "Cantidad", "25", Range(0.0, 100.0))] },
        Op::Posterize => const { &[f("Tones per color", "Tonos por color", "4", Range(2.0, 16.0))] },
        Op::Threshold => const { &[f("Level, %", "Nivel, %", "50", Range(0.0, 100.0))] },
        Op::Solarize => const { &[f("Level, %", "Nivel, %", "50", Range(0.0, 100.0))] },
        Op::Emboss => const { &[f("Amount", "Cantidad", "25", Range(1.0, 100.0))] },
        Op::Edges => const { &[f("Amount", "Cantidad", "40", Range(1.0, 100.0)), f("On white", "Sobre blanco", "1", Check)] },
        Op::Sketch => const { &[f("Softness of the stroke", "Suavidad del trazo", "30", Range(1.0, 100.0))] },
        Op::Halftone => const { &[f("Size of the dots", "Tamaño de los puntos", "8", Range(2.0, 40.0)), f("Ink", "Tinta", "#1B1F1D", Color), f("Paper", "Papel", "#FFFFFF", Color)] },
        Op::PixelArt => const { &[f("Squares across", "Cuadros a lo ancho", "64", Range(8.0, 256.0)), f("Colors", "Colores", "16", Range(2.0, 64.0))] },

        Op::Cover => const { &[f("Areas", "Zonas", "", Lines), f("Color", "Color", "#000000", Color)] },
        Op::Pixelate => const { &[f("Areas; empty, the whole image", "Zonas; vacío, toda la imagen", "", Lines), f("How", "Cómo", "0", Choice(&[("Squares", "Cuadros"), ("Blur", "Desenfoque")])), f("Size, %", "Tamaño, %", "4", Range(1.0, 25.0))] },
        Op::Heal => const { &[f("Areas", "Zonas", "", Lines)] },
        Op::Watermark => const { &[n("Text", "Texto", "naica"), f("Size, %", "Tamaño, %", "6", Range(1.0, 40.0)), f("Opacity, %", "Opacidad, %", "35", Range(1.0, 100.0)), f("Color", "Color", "#FFFFFF", Color), f("Place", "Sitio", "0", Choice(&[("Repeated", "Repetida"), ("Bottom right", "Abajo a la derecha"), ("Bottom left", "Abajo a la izquierda"), ("Top right", "Arriba a la derecha"), ("Top left", "Arriba a la izquierda"), ("Center", "En el centro")]))] },
        Op::CutOut => const { &[f("Tolerance", "Tolerancia", "12", Range(0.0, 60.0))] },
        Op::WhiteOut => const { &[f("Tolerance, %", "Tolerancia, %", "5", Range(0.0, 50.0))] },
        Op::GreenScreen => const { &[f("Color of the screen", "Color de la tela", "#00B140", Color), f("Tolerance", "Tolerancia", "40", Range(1.0, 120.0))] },
        Op::Signature => const { &[f("Ink", "Tinta", "#14213D", Color), f("Sensitivity", "Sensibilidad", "60", Range(0.0, 100.0))] },

        Op::Join => const { &[f("Direction", "Sentido", "1", Choice(&[("Down", "Hacia abajo"), ("Across", "Hacia la derecha")])), f("Gap", "Separación", "0", Range(0.0, 200.0)), f("Color", "Color", "#FFFFFF", Color), f("All with the same size", "Todas del mismo tamaño", "1", Check)] },
        Op::Stitch => const { &[f("Direction", "Sentido", "0", Choice(&[("Down", "Hacia abajo"), ("Across", "Hacia la derecha")])), f("Remove what is repeated", "Quitar lo que se repite", "1", Check)] },
        Op::ContactSheet => const { &[f("Columns", "Columnas", "4", Range(1.0, 20.0)), f("Size of each one", "Tamaño de cada una", "400", Range(50.0, 1500.0)), f("Gap", "Separación", "24", Range(0.0, 200.0)), f("Background", "Fondo", "#FFFFFF", Color), f("With names", "Con nombres", "1", Check)] },
        Op::Sprites => const { &[f("Columns", "Columnas", "8", Range(1.0, 50.0)), f("Gap", "Separación", "2", Range(0.0, 100.0))] },
        Op::SplitImage => const { &[f("Rows", "Filas", "3", Range(1.0, 20.0)), f("Columns", "Columnas", "3", Range(1.0, 20.0))] },
        Op::CompareImages => const { &[f("Show", "Mostrar", "0", Choice(&[("One over the other", "Una sobre otra"), ("Side by side", "Lado a lado"), ("Differences", "Diferencias")])), f("Dividing line, %", "Línea divisoria, %", "50", Range(0.0, 100.0)), f("Tolerance", "Tolerancia", "8", Range(0.0, 255.0))] },
        Op::ColorBlind => const { &[f("Kind", "Tipo", "0", Choice(&[("Green (deuteranopia)", "Verde (deuteranopia)"), ("Red (protanopia)", "Rojo (protanopia)"), ("Blue (tritanopia)", "Azul (tritanopia)"), ("No color", "Sin color")]))] },

        Op::Browser => const { &[n("Address", "Dirección", "example.com"), DARK, BEHIND, PADDING, CLEAR] },
        Op::MacWindow | Op::WindowsWindow => const { &[n("Title", "Título", ""), DARK, BEHIND, PADDING, CLEAR] },
        Op::Phone | Op::Laptop => const { &[BEHIND, PADDING, CLEAR] },
        Op::Meme => const { &[n("Text above", "Texto de arriba", ""), n("Text below", "Texto de abajo", ""), f("Size, %", "Tamaño, %", "12", Range(2.0, 40.0))] },
        Op::CaptionBar => const { &[f("Text", "Texto", "", Lines), f("Size, %", "Tamaño, %", "6", Range(1.0, 30.0)), f("Color of the text", "Color del texto", "#1B1F1D", Color), f("Background", "Fondo", "#FFFFFF", Color), f("Place", "Sitio", "1", Choice(&[("Above", "Encima"), ("Below", "Debajo")]))] },
        Op::TextOn => const { &[f("Text", "Texto", "", Lines), f("Size, %", "Tamaño, %", "10", Range(1.0, 50.0)), f("Color", "Color", "#FFFFFF", Color), f("Place", "Sitio", "7", Choice(&[("Top left", "Arriba a la izquierda"), ("Top", "Arriba"), ("Top right", "Arriba a la derecha"), ("Left", "Izquierda"), ("Center", "En el centro"), ("Right", "Derecha"), ("Bottom left", "Abajo a la izquierda"), ("Bottom", "Abajo"), ("Bottom right", "Abajo a la derecha")])), f("Outline", "Contorno", "1", Check)] },
        Op::CodeImage => const { &[f("Code", "Código", "fn main() {\n    // naica\n    println!(\"Hola\");\n}", Lines), n("Title", "Título", ""), f("Theme", "Tema", "0", Choice(&[("Dark", "Oscuro"), ("Light", "Claro")])), f("Line numbers", "Números de línea", "0", Check), f("Background", "Fondo", "#7DB88F", Color)] },
        Op::Placeholder => const { &[WIDTH, HEIGHT, n("Text; empty, the size", "Texto; vacío, la medida", ""), f("Background", "Fondo", "#D5DDD7", Color), f("Color of the text", "Color del texto", "#5C6660", Color)] },
        Op::AsciiArt => const { &[f("Letters across", "Letras a lo ancho", "100", Range(10.0, 300.0)), f("For a light background", "Para un fondo claro", "0", Check)] },
        Op::ImageBase64 => const { &[f("As", "Como", "0", Choice(&[("Data address", "Dirección de datos"), ("HTML", "HTML"), ("CSS", "CSS")]))] },
        Op::TextFavicon => const { &[n("Letters or emoji", "Letras o emoji", "N"), f("Background", "Fondo", "#2C6A3B", Color), f("Color of the text", "Color del texto", "#FFFFFF", Color), f("Shape", "Forma", "0", Choice(&[("Rounded", "Redondeada"), ("Circle", "Círculo"), ("Square", "Cuadrada")]))] },
        Op::ToIco => const { &[f("Up to", "Hasta", "2", Choice(&[("48 px", "48 px"), ("128 px", "128 px"), ("256 px", "256 px")]))] },
        Op::AppIcons => const { &[f("Background", "Fondo", "#FFFFFF", Color), f("Margin, %", "Margen, %", "10", Range(0.0, 40.0))] },
        Op::GifMaker => const { &[f("Milliseconds per image", "Milisegundos por imagen", "500", Range(20.0, 3000.0)), f("Width", "Ancho", "480", Range(50.0, 1600.0)), f("Repeat forever", "Repetir siempre", "1", Check), f("Back and forth", "Ida y vuelta", "0", Check)] },
        Op::VideoGif => const { &[n("Start, in seconds", "Inicio, en segundos", "0"), n("Seconds", "Segundos", "5"), f("Width", "Ancho", "480", Range(50.0, 1600.0)), f("Images per second", "Imágenes por segundo", "12", Range(1.0, 30.0))] },

        Op::SocialImage => const { &[NETWORK, f("Title", "Título", "Título de la imagen", Lines), f("Text", "Texto", "", Lines), n("Signature", "Firma", ""), f("Color", "Color", "#2C6A3B", Color), f("Second color", "Segundo color", "#12331D", Color), f("Color of the text", "Color del texto", "#FFFFFF", Color), f("Align", "Alinear", "0", Choice(&[("Left", "A la izquierda"), ("Center", "En el centro")]))] },
        Op::ResizeFor => const { &[NETWORK, f("If it does not fit", "Si no encaja", "0", Choice(&[("Crop", "Recortar"), ("Blurred background", "Fondo desenfocado"), ("Colored background", "Fondo de color")])), f("Background", "Fondo", "#FFFFFF", Color)] },
        Op::Profile => const { &[f("Zoom, %", "Acercar, %", "100", Range(100.0, 400.0)), f("Ring, %", "Aro, %", "0", Range(0.0, 20.0)), f("Color", "Color", "#2C6A3B", Color), f("Circle", "Círculo", "1", Check)] },

        Op::Background => const { &[WIDE, HIGH, f("Color", "Color", "#12331D", Color), f("Second color", "Segundo color", "#4E9A63", Color), f("Drawing", "Dibujo", "1", Choice(&[("Only the gradient", "Solo el degradado"), ("Waves", "Olas"), ("Circles", "Círculos"), ("Rays", "Rayos")])), VARIANT] },
        Op::Mesh => const { &[WIDE, HIGH, f("Colors, one per line", "Colores, uno por línea", "#12331D\n#4E9A63\n#F2D479\n#E4577A", Lines), VARIANT] },
        Op::PatternImage => const { &[WIDE, HIGH, f("Drawing", "Dibujo", "0", Choice(design::PATTERNS)), f("Size", "Tamaño", "60", Range(4.0, 400.0)), f("Color", "Color", "#2C6A3B", Color), f("Background", "Fondo", "#EEF2EF", Color)] },
        Op::NoiseImage => const { &[WIDE, HIGH, f("Color", "Color", "#4E9A63", Color), f("Opacity, %", "Opacidad, %", "30", Range(0.0, 100.0)), f("Fineness", "Finura", "0.8", Range(0.01, 2.0))] },

        Op::ColorTools => const { &[f("Color", "Color", "#2C6A3B", Color)] },
        Op::PaletteMaker => const { &[f("Color", "Color", "#2C6A3B", Color), f("Palette", "Paleta", "0", Choice(&[("Shades", "Tonos"), ("Opposite", "Opuestos"), ("Neighbors", "Vecinos"), ("Three", "Tres"), ("Four", "Cuatro"), ("Split opposite", "Opuestos partidos")]))] },
        Op::ColorExtract => const { &[f("Colors", "Colores", "6", Range(2.0, 24.0))] },
        Op::Contrast => const { &[f("Text", "Texto", "#5C6660", Color), f("Background", "Fondo", "#EEF2EF", Color)] },
        Op::TypeScale => const { &[n("Base size, px", "Tamaño base, px", "16"), f("Ratio", "Proporción", "2", Choice(design::RATIOS)), n("Sample", "Muestra", "Cueva de cristal")] },
        Op::FontPairs => const { &[f("Style", "Estilo", "0", Choice(&[("Elegant", "Elegante"), ("Modern", "Moderno"), ("For reading", "Para leer"), ("Friendly", "Amable"), ("Technical", "Técnico")]))] },
        Op::Spacing => const { &[n("Base, px", "Base, px", "8"), n("Steps", "Pasos", "12")] },
        Op::GridCalc => const { &[n("Width, px", "Ancho, px", "1200"), n("Columns", "Columnas", "12"), n("Gap, px", "Separación, px", "24"), n("Side margin, px", "Margen lateral, px", "24")] },
        Op::Golden => const { &[n("Size", "Medida", "1000")] },
        Op::Clamp => const { &[n("Smallest size, px", "Tamaño menor, px", "16"), n("Largest size, px", "Tamaño mayor, px", "24"), n("Narrow screen, px", "Pantalla estrecha, px", "360"), n("Wide screen, px", "Pantalla ancha, px", "1280"), n("1 rem, px", "1 rem, px", "16")] },
        Op::ResponsiveFont => const { &[n("Text on a narrow screen, px", "Texto en pantalla estrecha, px", "16"), n("Text on a wide screen, px", "Texto en pantalla ancha, px", "18"), n("Narrow screen, px", "Pantalla estrecha, px", "360"), n("Wide screen, px", "Pantalla ancha, px", "1280"), f("Ratio", "Proporción", "2", Choice(design::RATIOS))] },

        Op::Gradient => const { &[f("Kind", "Tipo", "0", Choice(&[("Straight", "Recto"), ("Radial", "Radial")])), f("Angle", "Ángulo", "135", Range(0.0, 360.0)), f("Colors, one per line", "Colores, uno por línea", "#12331D\n#4E9A63\n#F2D479", Lines)] },
        Op::BoxShadow => const { &[f("To the right", "A la derecha", "0", Range(-60.0, 60.0)), f("Down", "Hacia abajo", "12", Range(-60.0, 60.0)), f("Blur", "Desenfoque", "32", Range(0.0, 100.0)), f("Spread", "Extensión", "-8", Range(-50.0, 50.0)), f("Color", "Color", "#000000", Color), f("Opacity, %", "Opacidad, %", "35", Range(0.0, 100.0)), f("Inside", "Hacia dentro", "0", Check)] },
        Op::Radius => const { &[f("Top left", "Arriba a la izquierda", "48", Range(0.0, 200.0)), f("Top right", "Arriba a la derecha", "12", Range(0.0, 200.0)), f("Bottom right", "Abajo a la derecha", "48", Range(0.0, 200.0)), f("Bottom left", "Abajo a la izquierda", "12", Range(0.0, 200.0))] },
        Op::TextShadow => const { &[n("Text", "Texto", "Naica"), f("To the right", "A la derecha", "3", Range(-40.0, 40.0)), f("Down", "Hacia abajo", "4", Range(-40.0, 40.0)), f("Blur", "Desenfoque", "6", Range(0.0, 60.0)), f("Color", "Color", "#000000", Color), f("Opacity, %", "Opacidad, %", "40", Range(0.0, 100.0))] },
        Op::Glass => const { &[f("Blur", "Desenfoque", "12", Range(0.0, 40.0)), f("Opacity, %", "Opacidad, %", "25", Range(0.0, 100.0)), f("Color", "Color", "#FFFFFF", Color), f("Corners", "Esquinas", "20", Range(0.0, 70.0))] },
        Op::Neumorphism => const { &[f("Color", "Color", "#DDE5DF", Color), f("Relief", "Relieve", "10", Range(1.0, 40.0)), f("Corners", "Esquinas", "28", Range(0.0, 70.0)), f("Pressed", "Hundido", "0", Check)] },
        Op::NeoBrutal => const { &[f("Color", "Color", "#F2D479", Color), f("Border", "Borde", "3", Range(0.0, 12.0)), f("Shadow", "Sombra", "8", Range(0.0, 30.0)), f("Corners", "Esquinas", "0", Range(0.0, 60.0))] },
        Op::CssButton => const { &[n("Text", "Texto", "Guardar"), f("Color", "Color", "#2C6A3B", Color), f("Color of the text", "Color del texto", "#FFFFFF", Color), f("Corners", "Esquinas", "10", Range(0.0, 40.0)), f("Size", "Tamaño", "12", Range(0.0, 40.0))] },
        Op::Blob => const { &[VARIANT, f("Irregular, %", "Irregular, %", "60", Range(0.0, 100.0)), f("Color", "Color", "#4E9A63", Color)] },
        Op::CssNoise => const { &[f("Opacity, %", "Opacidad, %", "30", Range(0.0, 100.0)), f("Fineness", "Finura", "0.8", Range(0.01, 2.0)), f("Color", "Color", "#4E9A63", Color)] },
        Op::CssPattern => const { &[f("Drawing", "Dibujo", "0", Choice(design::PATTERNS)), f("Size", "Tamaño", "24", Range(4.0, 120.0)), f("Color", "Color", "#2C6A3B", Color), f("Background", "Fondo", "#EEF2EF", Color)] },
        Op::SvgToPng => const { &[f("Width", "Ancho", "1024", Range(16.0, 8000.0))] },

        Op::PdfOrganize => const { &[n("Order", "Orden", "")] },
        Op::PdfShot => const { &[n("Area", "Zona", ""), f("Points per inch", "Puntos por pulgada", "200", Range(36.0, 600.0))] },
        Op::PdfImages => const { &[f("Format", "Formato", "0", Choice(&[("JPG", "JPG"), ("PNG", "PNG"), ("WebP", "WebP")])), DPI, f("Quality", "Calidad", "85", Range(10.0, 100.0)), PAGES] },
        Op::PdfText | Op::PdfHtml | Op::PdfWords => const { &[PAGES] },
        Op::PdfWatermark => const { &[n("Text", "Texto", "CONFIDENTIAL"), f("Or an image", "O una imagen", "", Picture), f("Size, %", "Tamaño, %", "70", Range(5.0, 100.0)), f("Angle", "Ángulo", "45", Range(-90.0, 90.0)), f("Color", "Color", "#808080", Color), f("Opacity, %", "Opacidad, %", "25", Range(1.0, 100.0)), f("Repeat it", "Repetirla", "0", Check), f("Behind the content", "Detrás del contenido", "0", Check), PAGES] },
        Op::PdfUnmark => const { &[n("Also remove this text", "Quitar también este texto", "")] },
        Op::PdfNumbers => const { &[n("Text", "Texto", "{n} / {total}"), n("First number", "Primer número", "1"), PLACE, LETTER, INK, EDGE, PAGES] },
        Op::PdfHeader => const { &[n("Top left", "Arriba a la izquierda", ""), n("Top center", "Arriba en el centro", "{file}"), n("Top right", "Arriba a la derecha", ""), n("Bottom left", "Abajo a la izquierda", "{date}"), n("Bottom center", "Abajo en el centro", ""), n("Bottom right", "Abajo a la derecha", "{n} / {total}"), LETTER, INK, EDGE, PAGES] },
        Op::PdfDate => const { &[n("Text", "Texto", "{date}"), f("Where", "Dónde", "4", PLACE.input), LETTER, INK, EDGE, PAGES] },
        Op::PdfBates => const { &[n("Before the number", "Antes del número", "ABC-"), n("First number", "Primer número", "1"), f("Digits", "Cifras", "6", Range(1.0, 12.0)), n("After the number", "Después del número", ""), f("Where", "Dónde", "1", PLACE.input), LETTER, INK, EDGE, PAGES] },
        Op::PdfNUp => const { &[f("Pages per sheet", "Páginas por hoja", "0", Choice(&[("2", "2"), ("4", "4"), ("6", "6"), ("8", "8"), ("9", "9"), ("16", "16")])), f("Paper", "Papel", "0", Choice(PAPER)), GAP, f("Border", "Borde", "0", Check)] },
        Op::PdfBooklet => const { &[f("Paper", "Papel", "0", Choice(PAPER)), GAP] },
        Op::PdfCrop => const { &[n("Area", "Zona", ""), PAGES] },
        Op::PdfResize => const { &[f("Paper", "Papel", "0", Choice(&[("A4", "A4"), ("Letter", "Carta"), ("Legal", "Oficio"), ("A3", "A3"), ("A5", "A5"), ("Other", "Otro")])), n("Width of other, mm", "Ancho de otro, mm", "150"), n("Height of other, mm", "Alto de otro, mm", "200"), PAGES] },
        Op::PdfMargins => const { &[f("Top, mm", "Arriba, mm", "10", Range(-50.0, 100.0)), f("Right, mm", "Derecha, mm", "10", Range(-50.0, 100.0)), f("Bottom, mm", "Abajo, mm", "10", Range(-50.0, 100.0)), f("Left, mm", "Izquierda, mm", "10", Range(-50.0, 100.0)), PAGES] },
        Op::PdfUnlock => const { &[f("Password", "Contraseña", "", Secret)] },
        Op::PdfProtect => const { &[f("New password", "Contraseña nueva", "", Secret), f("Again", "Otra vez", "", Secret)] },
        Op::PdfPassword => const { &[f("Current password", "Contraseña actual", "", Secret), f("New password", "Contraseña nueva", "", Secret), f("Again", "Otra vez", "", Secret)] },
        Op::PdfRestrict => const { &[f("Password to change this", "Contraseña para cambiar esto", "", Secret), f("Again", "Otra vez", "", Secret), f("Allow printing", "Permitir imprimir", "0", Check), f("Allow copying", "Permitir copiar", "0", Check), f("Allow changes", "Permitir cambios", "0", Check), f("Allow comments and forms", "Permitir comentarios y formularios", "0", Check)] },
        Op::PdfCompress => const { &[f("Images", "Imágenes", "1", Choice(&[("Untouched", "Sin tocar"), ("Good, 150 per inch", "Buenas, 150 por pulgada"), ("Small, 96 per inch", "Pequeñas, 96 por pulgada")]))] },
        Op::PdfSign => const { &[n("Area", "Zona", ""), f("Draw it", "Dibújala", "", Ink), f("Or an image", "O una imagen", "", Picture), n("Or your name", "O tu nombre", ""), f("Color", "Color", "#1B2A6B", Color)] },
        Op::PdfAnnotate => const { &[f("Marks", "Marcas", "", Lines), f("Next mark", "Marca siguiente", "0", Choice(crate::press::MARKS)), f("Color", "Color", "#FFD94A", Color), n("Text", "Texto", "")] },
        Op::PdfRedact => const { &[f("Areas", "Zonas", "", Lines), f("Words to cover, one per line", "Palabras que tapar, una por línea", "", Lines)] },
        Op::Playground => const { &[f("HTML", "HTML", "<h1>Naica</h1>\n<button>Hola</button>\n<p></p>", Lines), f("CSS", "CSS", "body {\n  font-family: sans-serif;\n}", Lines), f("JavaScript", "JavaScript", "const p = document.querySelector('p');\ndocument.querySelector('button').onclick = () => {\n  p.textContent = new Date().toLocaleTimeString();\n};", Lines)] },
        Op::Latex => const { &[f("Document", "Documento", SAMPLE, Lines)] },
        Op::ShotEdit => const { &[f("Color", "Color", "#F2A65A", Color), f("Second color", "Segundo color", "#2C8A4B", Color), f("Padding, %", "Margen, %", "8", Range(0.0, 40.0)), f("Rounded corners, %", "Esquinas redondas, %", "2", Range(0.0, 50.0)), f("Shadow, %", "Sombra, %", "45", Range(0.0, 100.0))] },
        Op::ImagesToPdf => const { &[f("Page", "Página", "0", Choice(&[("Like each image", "Como cada imagen"), ("A4", "A4"), ("Letter", "Carta")])), f("Margin, mm", "Margen, mm", "0", Range(0.0, 50.0))] },
        Op::TextToPdf => const { &[f("Text", "Texto", "", Lines), f("Paper", "Papel", "0", Choice(PAPER)), f("Letter size", "Tamaño de letra", "11", Range(6.0, 30.0)), f("Margin, mm", "Margen, mm", "20", Range(5.0, 50.0)), f("Fixed width letter", "Letra de ancho fijo", "0", Check)] },
        Op::MarkdownToPdf => const { &[f("Markdown", "Markdown", "", Lines), f("Paper", "Papel", "0", Choice(PAPER)), f("Letter size", "Tamaño de letra", "11", Range(6.0, 30.0)), f("Margin, mm", "Margen, mm", "20", Range(5.0, 50.0))] },

        op if op.panel() == Panel::Papers => paper::FIELDS,
        _ => &[],
    }
}

/// Lo escrito en los campos de una herramienta.
pub struct Form<'a> {
    pub op: Op,
    pub values: &'a [String],
}

impl Form<'_> {
    pub fn text(&self, i: usize) -> &str {
        self.values.get(i).map_or("", |value| value.trim())
    }

    pub fn choice(&self, i: usize) -> usize {
        self.text(i).parse().unwrap_or(0)
    }

    pub fn check(&self, i: usize) -> bool {
        self.text(i) == "1"
    }

    /// Vacío cuenta como cero.
    pub fn number(&self, i: usize) -> Result<f64, String> {
        let text = self.text(i);
        if text.is_empty() {
            return Ok(0.0);
        }
        parse(text).ok_or_else(|| self.bad(i))
    }

    /// Como se escribe en CSS: `#2C6A3B`, `rgb(…)`, `red`.
    pub fn color(&self, i: usize) -> Result<[u8; 3], String> {
        let color = svgtypes::Color::from_str(self.text(i)).map_err(|_| self.bad(i))?;
        Ok([color.red, color.green, color.blue])
    }

    /// Entero entre dos límites.
    pub fn whole(&self, i: usize, low: usize, high: usize) -> Result<usize, String> {
        let n = parse(self.text(i)).filter(|n| n.fract() == 0.0 && (low as f64..=high as f64).contains(n));
        n.map(|n| n as usize).ok_or_else(|| format!("{}: {low} - {high}", fields(self.op)[i].name()))
    }

    pub fn lines(&self, i: usize) -> impl Iterator<Item = &str> {
        self.text(i).lines().map(str::trim).filter(|line| !line.is_empty())
    }

    pub fn bad(&self, i: usize) -> String {
        format!("{}: «{}» {}", fields(self.op)[i].name(), self.text(i), tr("is not valid", "no es válido"))
    }
}

/// Acepta `1,234.56`, `1.234,56`, `1 234` y `$`. Una sola coma con tres cifras detrás separa miles, como en `1,234`.
pub fn parse(text: &str) -> Option<f64> {
    let clean: String = text.chars().filter(|c| !c.is_whitespace() && !matches!(c, '$' | '€' | '%' | '_' | '\'')).collect();
    let digits = clean.trim_start_matches(['-', '+']);
    let (commas, dots) = (digits.matches(',').count(), digits.matches('.').count());
    let thousands = |mark: char| {
        let mut parts = digits.split(['.', ',']);
        let first = parts.next().unwrap_or("");
        // Los grupos anteriores al decimal deben ser de tres.
        let groups =
            digits.split(mark).skip(1).all(|group| group.len() >= 3 && group.as_bytes()[..3].iter().all(u8::is_ascii_digit));
        groups && (1..=3).contains(&first.len()) && first != "0"
    };
    let number = match (commas, dots) {
        (0, 0 | 1) => clean,
        (_, 0) if thousands(',') && digits.split(',').skip(1).all(|group| group.len() == 3) => clean.replace(',', ""),
        (1, 0) => clean.replace(',', "."),
        (0, _) if thousands('.') && digits.split('.').skip(1).all(|group| group.len() == 3) => clean.replace('.', ""),
        (_, 1) if clean.rfind(',') < clean.find('.') && thousands(',') => clean.replace(',', ""),
        (1, _) if clean.rfind('.') < clean.find(',') && thousands('.') => clean.replace('.', "").replace(',', "."),
        _ => return None,
    };
    let number = number.strip_prefix('+').unwrap_or(&number);
    // `inf`, `nan` y `1e999` no son cantidades.
    if number.starts_with(|c: char| c.is_ascii_alphabetic()) || number.starts_with("-i") || number.starts_with("-n") {
        return None;
    }
    number.parse().ok().filter(|n: &f64| n.is_finite())
}

pub fn run(form: &Form) -> Result<Answer, String> {
    match form.op.panel() {
        Panel::Dates => clock::run(form),
        Panel::Random | Panel::Passwords => secrets::run(form),
        Panel::Encrypt | Panel::Jwt => crypt::run(form),
        Panel::Qr => barcode::run(form),
        Panel::Papers => paper::run(form),
        Panel::PdfMake => crate::compose::run(form),
        Panel::Play => Ok(Answer::Text(crate::web::page(form.text(0), form.text(1), form.text(2)), String::new())),
        Panel::Office => crate::office::latex(form.values.first().map_or("", String::as_str)),
        Panel::Mockup | Panel::Icons | Panel::Posts | Panel::Backgrounds | Panel::Color | Panel::Css => design::run(form),
        // Las medidas de maquetación vienen de diseño; píxeles a rem y a vw, de las unidades.
        Panel::Measures if !matches!(form.op, Op::PxToRem | Op::Viewport) => design::run(form),
        _ => calc::run(form),
    }
}

/// Si un campo pinta algo con lo que ya está elegido: un control que no cambia nada confunde.
pub fn shown(op: Op, i: usize, values: &[String]) -> bool {
    let v = |j: usize| values.get(j).map_or("", String::as_str);
    let zero = |j: usize| v(j).trim().parse::<f64>().is_ok_and(|n| n == 0.0);
    let on = |j: usize| v(j) == "1";
    match (op, i) {
        // La línea divisoria, solo con una imagen sobre otra; la tolerancia, al buscar diferencias.
        (Op::CompareImages, 1) => v(0) == "0",
        (Op::CompareImages, 2) => v(0) == "2",
        // FLAC y WAV no pierden nada, y PNG tampoco: no hay calidad que elegir.
        (Op::AudioConvert, 1) => !matches!(v(0), "4" | "5"),
        (Op::PdfImages, 2) => v(0) != "1",
        // Las esquinas vacías solo aparecen al enderezar.
        (Op::Turn, 2) => !zero(1),
        (Op::Turn, 3) => !zero(1) && !on(2),
        // El color se ve en la separación, o a los lados si los tamaños no se igualan.
        (Op::Join, 2) => !zero(1) || !on(3),
        (Op::ResizeFor, 2) => v(1) == "2",
        (Op::Background, 5) => v(4) != "0",
        (Op::Gradient, 1) => v(0) == "0",
        (Op::PdfResize, 1 | 2) => v(0) == "5",
        (Op::WifiQr, 1) => v(2) != "2",
        // PEM no guarda comentario.
        (Op::KeyPair, 2) => v(1) == "1",
        (Op::Circle, 1) => !zero(0),
        (Op::Profile, 2) => !zero(1),
        (Op::Waveform, 3) => !on(4),
        (Op::Browser | Op::MacWindow | Op::WindowsWindow, 2) => !on(4),
        (Op::Phone | Op::Laptop, 0) => !on(2),
        _ => true,
    }
}

/// Los valores con que empieza.
pub fn defaults(op: Op) -> Vec<String> {
    fields(op).iter().map(|field| field.value.into()).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Lo mismo que muestra la ventana, como texto.
    pub fn text(answer: &Answer) -> String {
        match answer {
            Answer::Rows(rows) => rows.iter().map(|(name, value)| format!("{name}: {value}")).collect::<Vec<_>>().join("\n"),
            Answer::Text(text, _) | Answer::Picture(text) | Answer::Css(text, _) => text.clone(),
            Answer::Image(_) | Answer::Files(..) | Answer::Pdf { .. } => String::new(),
            Answer::Pages(pages) => pages.join("\n"),
        }
    }

    /// Calcula con unos valores y lo demás como viene.
    pub fn go(op: Op, values: &[&str]) -> Result<String, String> {
        let mut all = defaults(op);
        for (value, new) in all.iter_mut().zip(values) {
            *value = (*new).into();
        }
        run(&Form { op, values: &all }).map(|answer| text(&answer))
    }

    /// Lo que no pinta nada con lo elegido no se enseña, y cada regla apunta a un campo que existe.
    #[test]
    fn only_what_matters_is_shown() {
        let with = |op: Op, changes: &[(usize, &str)]| {
            let mut all = defaults(op);
            for (i, value) in changes {
                all[*i] = (*value).into();
            }
            (0..all.len()).filter(|&i| shown(op, i, &all)).collect::<Vec<_>>()
        };
        assert_eq!(with(Op::CompareImages, &[]), [0, 1]);
        assert_eq!(with(Op::CompareImages, &[(0, "2")]), [0, 2]);
        assert_eq!(with(Op::AudioConvert, &[(0, "4")]), [0]);
        assert_eq!(with(Op::Turn, &[]), [0, 1]);
        assert_eq!(with(Op::Turn, &[(1, "3"), (2, "0")]), [0, 1, 2, 3]);
        assert_eq!(with(Op::PdfResize, &[(0, "5")]), [0, 1, 2, 3]);
        assert_eq!(with(Op::KeyPair, &[]), [0, 1]);
        // Cada explicación encuentra su campo: si se renombra uno, esto lo dice.
        let mut ops: Vec<Op> = crate::tools::TOOLS.iter().map(|tool| tool.op).collect();
        ops.dedup();
        let helped: std::collections::HashSet<_> =
            ops.iter().flat_map(|&op| fields(op).iter().filter_map(move |field| field.help(op))).collect();
        assert_eq!(helped.len(), 25);
    }

    /// Escriban lo que escriban, un error se dice; nunca se cae.
    #[test]
    fn nothing_panics() {
        let odd = [
            "",
            "0",
            "-1",
            "a",
            "ñ|ñ|ñ",
            "1|1|1|1",
            "1e300",
            "-1e15",
            "999999999999999",
            "0.0000001",
            "1/0",
            "9999-12-31",
            "0001-01-01",
            "::",
            "99:99",
            "2d",
            "\u{0}\u{301}🌵",
            "#ñññññ",
        ];
        for tool in crate::tools::TOOLS.iter().filter(|tool| tool.op.kind() == crate::tools::Kind::Form) {
            // Cifrar y crear claves tardan a propósito, y LaTeX es otro programa; tienen sus pruebas.
            if matches!(tool.op, Op::EncryptText | Op::KeyPair | Op::Latex) {
                continue;
            }
            let start = defaults(tool.op);
            for text in odd {
                let _ = run(&Form { op: tool.op, values: &vec![text.into(); start.len()] });
                for i in 0..start.len() {
                    let mut values = start.clone();
                    values[i] = text.into();
                    let _ = run(&Form { op: tool.op, values: &values });
                }
            }
        }
    }

    #[test]
    fn numbers_as_people_write_them() {
        for (text, expected) in [
            ("1,234.56", 1234.56),
            ("1.234,56", 1234.56),
            ("1,234", 1234.0),
            ("1,5", 1.5),
            ("0,125", 0.125),
            ("1.234.567", 1234567.0),
            ("1,234,567.8", 1234567.8),
            ("$ 1 200", 1200.0),
            ("-3.5", -3.5),
            ("+2", 2.0),
            ("15%", 15.0),
            ("1.234", 1.234),
            ("1e3", 1000.0),
        ] {
            assert_eq!(parse(text), Some(expected), "{text}");
        }
        for bad in ["", "abc", "1,23,4", "1.2.3", "inf", "-inf", "nan", "1e999", "1,2.3,4", "--1"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
