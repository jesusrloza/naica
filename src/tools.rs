//! Catálogo: cada herramienta que se puede buscar, y el panel y los ajustes con que se abre.
use crate::lang::tr;
use lucide_icons::Icon;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    Convert,
    Edit,
    Crop,
    Effects,
    Hide,
    Combine,
    Look,
    Mockup,
    Icons,
    Heic,
    Posts,
    Backgrounds,
    Metadata,
    Color,
    Measures,
    Css,
    Svg,
    Pdf,
    PdfEditor,
    PdfView,
    PdfText,
    PdfInside,
    PdfStamp,
    PdfSheet,
    PdfLock,
    PdfFinish,
    PdfMake,
    Office,
    Play,
    Audio,
    Video,
    Record,
    Sound,
    Text,
    Case,
    Extract,
    Diff,
    Letters,
    Social,
    Markdown,
    Json,
    JsonTools,
    Csv,
    Sql,
    Format,
    Regex,
    Encode,
    Codes,
    Hashes,
    Git,
    Url,
    Requests,
    Network,
    Reference,
    Units,
    Math,
    Money,
    Marketing,
    Dates,
    Daily,
    Random,
    Passwords,
    Encrypt,
    Jwt,
    Qr,
    Papers,
    Files,
    Inside,
    System,
}

impl Panel {
    /// En el orden de la barra lateral, con la categoría de cada uno.
    pub const ALL: [(Panel, Icon, &str, &str, &str, &str); 69] = [
        (Panel::Convert, Icon::Images, "Images", "Imágenes", "Convert and resize", "Convertir y reducir"),
        (Panel::Edit, Icon::Brush, "Images", "Imágenes", "Edit images", "Editar imágenes"),
        (Panel::Crop, Icon::Crop, "Images", "Imágenes", "Crop and turn", "Recortar y girar"),
        (Panel::Effects, Icon::WandSparkles, "Images", "Imágenes", "Effects", "Efectos"),
        (Panel::Hide, Icon::Eraser, "Images", "Imágenes", "Cover and erase", "Tapar y borrar"),
        (Panel::Combine, Icon::LayoutGrid, "Images", "Imágenes", "Join and split", "Juntar y dividir"),
        (Panel::Look, Icon::Eye, "Images", "Imágenes", "View and compare", "Ver y comparar"),
        (Panel::Mockup, Icon::AppWindow, "Images", "Imágenes", "Frames and text", "Marcos y texto"),
        (Panel::Icons, Icon::Clapperboard, "Images", "Imágenes", "Icons and GIF", "Iconos y GIF"),
        (Panel::Heic, Icon::Smartphone, "Images", "Imágenes", "HEIC and AVIF", "HEIC y AVIF"),
        (Panel::Posts, Icon::Share2, "Images", "Imágenes", "Images for social media", "Imágenes para redes"),
        (Panel::Backgrounds, Icon::Wallpaper, "Images", "Imágenes", "Backgrounds", "Fondos"),
        (Panel::Metadata, Icon::ScanSearch, "Images", "Imágenes", "Metadata", "Metadatos"),
        (Panel::Color, Icon::Palette, "Design", "Diseño", "Color and type", "Color y tipografía"),
        (Panel::Measures, Icon::Grid3x3, "Design", "Diseño", "Measures and grid", "Medidas y cuadrícula"),
        (Panel::Css, Icon::Paintbrush, "Design", "Diseño", "CSS generators", "Generadores de CSS"),
        (Panel::Svg, Icon::Spline, "Design", "Diseño", "SVG", "SVG"),
        (Panel::Pdf, Icon::FileText, "PDF", "PDF", "Pages", "Páginas"),
        (Panel::PdfEditor, Icon::FilePenLine, "PDF", "PDF", "Edit PDF", "Editar PDF"),
        (Panel::PdfView, Icon::BookOpen, "PDF", "PDF", "View and export", "Ver y exportar"),
        (Panel::PdfText, Icon::TextSelect, "PDF", "PDF", "Text and images", "Texto e imágenes"),
        (Panel::PdfInside, Icon::FileSearch, "PDF", "PDF", "Inspect", "Inspeccionar"),
        (Panel::PdfStamp, Icon::Stamp, "PDF", "PDF", "Stamp", "Estampar"),
        (Panel::PdfSheet, Icon::Columns2, "PDF", "PDF", "Sheet and margins", "Hoja y márgenes"),
        (Panel::PdfLock, Icon::FileLock, "PDF", "PDF", "Passwords and permissions", "Contraseñas y permisos"),
        (Panel::PdfFinish, Icon::Signature, "PDF", "PDF", "Sign and compress", "Firmar y comprimir"),
        (Panel::PdfMake, Icon::FilePlus, "PDF", "PDF", "Create a PDF", "Crear un PDF"),
        (Panel::Office, Icon::FileType, "PDF", "PDF", "Office, HTML and LaTeX", "Office, HTML y LaTeX"),
        (Panel::Audio, Icon::Music, "Audio and video", "Audio y vídeo", "Audio", "Audio"),
        (Panel::Video, Icon::Film, "Audio and video", "Audio y vídeo", "Video", "Vídeo"),
        (Panel::Record, Icon::Mic, "Audio and video", "Audio y vídeo", "Record", "Grabar"),
        (Panel::Sound, Icon::AudioLines, "Audio and video", "Audio y vídeo", "Make sounds", "Generar sonidos"),
        (Panel::Text, Icon::AlignLeft, "Text", "Texto", "Clean and count", "Limpiar y contar"),
        (Panel::Case, Icon::CaseSensitive, "Text", "Texto", "Upper and lower case", "Mayúsculas y nombres"),
        (Panel::Extract, Icon::ListFilter, "Text", "Texto", "Extract and review", "Extraer y revisar"),
        (Panel::Diff, Icon::GitCompare, "Text", "Texto", "Compare", "Comparar"),
        (Panel::Letters, Icon::Sparkles, "Text", "Texto", "Fancy letters", "Letras de adorno"),
        (Panel::Social, Icon::Hash, "Text", "Texto", "Social media", "Redes sociales"),
        (Panel::Markdown, Icon::BookOpenText, "Text", "Texto", "Markdown", "Markdown"),
        (Panel::Json, Icon::Braces, "Data", "Datos", "JSON", "JSON"),
        (Panel::JsonTools, Icon::ListTree, "Data", "Datos", "Explore JSON", "Explorar JSON"),
        (Panel::Csv, Icon::Table, "Data", "Datos", "CSV and statistics", "CSV y estadística"),
        (Panel::Sql, Icon::Database, "Data", "Datos", "SQL and test data", "SQL y datos de prueba"),
        (Panel::Format, Icon::Code, "Code", "Código", "Format code", "Formatear código"),
        (Panel::Play, Icon::Play, "Code", "Código", "Try a web page", "Probar una página web"),
        (Panel::Regex, Icon::Regex, "Code", "Código", "Regular expressions", "Expresiones regulares"),
        (Panel::Encode, Icon::Binary, "Code", "Código", "Encode and decode", "Codificar y decodificar"),
        (Panel::Codes, Icon::Radio, "Code", "Código", "Binary, Morse and Unicode", "Binario, Morse y Unicode"),
        (Panel::Hashes, Icon::Fingerprint, "Code", "Código", "Hashes and IDs", "Hashes e identificadores"),
        (Panel::Git, Icon::GitBranch, "Code", "Código", "Git and versions", "Git y versiones"),
        (Panel::Url, Icon::Link, "Web and network", "Web y red", "Web addresses", "Direcciones web"),
        (Panel::Requests, Icon::Send, "Web and network", "Web y red", "Requests as code", "Peticiones como código"),
        (Panel::Network, Icon::Network, "Web and network", "Web y red", "Networks and permissions", "Redes y permisos"),
        (Panel::Reference, Icon::BookMarked, "Web and network", "Web y red", "Quick reference", "Consultas rápidas"),
        (Panel::Units, Icon::Ruler, "Calculate", "Calcular", "Units and screens", "Unidades y pantallas"),
        (Panel::Math, Icon::Calculator, "Calculate", "Calcular", "Mathematics", "Matemáticas"),
        (Panel::Money, Icon::Coins, "Calculate", "Calcular", "Money and business", "Dinero y negocio"),
        (Panel::Marketing, Icon::Megaphone, "Calculate", "Calcular", "Marketing", "Marketing"),
        (Panel::Dates, Icon::CalendarClock, "Calculate", "Calcular", "Dates and clocks", "Fechas y relojes"),
        (Panel::Daily, Icon::House, "Calculate", "Calcular", "Daily life", "Vida diaria"),
        (Panel::Random, Icon::Dices, "Calculate", "Calcular", "Random", "Al azar"),
        (Panel::Passwords, Icon::KeyRound, "Security", "Seguridad", "Passwords and keys", "Contraseñas y claves"),
        (Panel::Encrypt, Icon::Lock, "Security", "Seguridad", "Encrypt", "Cifrar"),
        (Panel::Jwt, Icon::BadgeCheck, "Security", "Seguridad", "JWT", "JWT"),
        (Panel::Qr, Icon::QrCode, "Business", "Negocio", "QR and barcodes", "QR y códigos de barras"),
        (Panel::Papers, Icon::ReceiptText, "Business", "Negocio", "Business documents", "Documentos de negocio"),
        (Panel::Files, Icon::FolderArchive, "Files and computer", "Archivos y equipo", "ZIP and files", "ZIP y archivos"),
        (Panel::Inside, Icon::FileSearch, "Files and computer", "Archivos y equipo", "Inside a file", "Archivos por dentro"),
        (Panel::System, Icon::Monitor, "Files and computer", "Archivos y equipo", "This computer", "Este equipo"),
    ];

    /// Su categoría y su nombre: «Imágenes › Iconos y GIF».
    pub fn path(self) -> String {
        let row = Self::ALL.iter().find(|row| row.0 == self).expect("están todos");
        format!("{} › {}", tr(row.2, row.3), tr(row.4, row.5))
    }

    pub fn title(self) -> &'static str {
        Self::ALL.iter().find(|row| row.0 == self).map(|row| tr(row.4, row.5)).expect("están todos")
    }
}

/// El icono de una categoría, por su nombre en inglés.
pub fn group_icon(group: &str) -> Icon {
    match group {
        "Images" => Icon::Images,
        "Design" => Icon::Palette,
        "PDF" => Icon::FileText,
        "Audio and video" => Icon::Clapperboard,
        "Text" => Icon::Type,
        "Data" => Icon::ChartColumn,
        "Code" => Icon::Terminal,
        "Web and network" => Icon::Globe,
        "Calculate" => Icon::Sigma,
        "Security" => Icon::ShieldCheck,
        "Business" => Icon::Briefcase,
        _ => Icon::Folder,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[rustfmt::skip]
pub enum Op {
    PdfView,
    PdfPresent,
    PdfOrganize,
    PdfShot,
    PdfCompare,
    PdfImages,
    PdfText,
    PdfHtml,
    PdfWords,
    PdfPictures,
    PdfAttachments,
    PdfInspect,
    PdfClean,
    PdfWeight,
    PdfTree,
    PdfSizes,
    PdfVersion,
    PdfFonts,
    PdfColors,
    PdfWatermark,
    PdfUnmark,
    PdfNumbers,
    PdfHeader,
    PdfDate,
    PdfBates,
    PdfNUp,
    PdfBooklet,
    PdfCrop,
    PdfResize,
    PdfMargins,
    PdfUnlock,
    PdfProtect,
    PdfPassword,
    PdfRestrict,
    PdfCompress,
    PdfSign,
    PdfAnnotate,
    PdfRedact,
    PdfFlatten,
    ImagesToPdf,
    TextToPdf,
    MarkdownToPdf,
    Convert,
    ViewMetadata, StripMetadata,
    Merge, Split, Extract, Delete, Reorder, Rotate, Duplicate, ReversePages, OddEven, Interleave, Count,
    JsonFormat, JsonMinify, JsonValidate, JsonSort, JsonEscape, JsonUnescape,
    Base64Encode, Base64Decode, UrlEncode, UrlDecode, HtmlEncode, HtmlDecode, HexEncode, HexDecode,
    Hash, FileHash, Uuid, NanoId,
    Stats, Clean, Dedupe, Sort, Reverse, DropEmpty, Shuffle, Trim, Spaces, Numbers, Replace,
    Upper, Lower, Title, Sentence, Camel, Pascal, Snake, Kebab, Constant, Dot, Path, Slug,
    ZipCreate, ZipExtract, ZipList, Duplicates, Rename, Compare,
    ExtractUrls, ExtractEmails, ExtractPhones, ExtractNumbers, ExtractHashtags, ExtractMentions, RepeatedWords, RepeatedPhrases, ShowSpaces, StripHtml, StraightQuotes, Redact, Lorem,
    Diff, JsonDiff,
    Fancy, BoldText, ItalicText, CursiveText, Strikethrough, UpsideDown, SmallCaps, Bubble, PlainText, Inspect, UnicodeEscape, CodePoints,
    SocialCount, Caption, LineBreaks, Hashtags, Thread,
    MarkdownPreview, MarkdownToHtml, HtmlToMarkdown, MarkdownToc, MarkdownLinks, MarkdownFormat,
    JsonTree, JsonPath, JsonSchema, JsonToTypeScript, JsonFlatten, JsonUnflatten,
    CsvTable, CsvChart, CsvAnalyze, CsvClean, CsvDuplicates, CsvMissing, CsvSplit, CsvJoin, CsvToJson, JsonToCsv, CsvDelimiter, CsvValidate, CsvFormat, Statistics,
    ToSql, InClause, Mock,
    SqlFormat, SqlMinify, YamlFormat, YamlToJson, XmlFormat, XmlValidate, HtmlFormat, HtmlMinify, CssFormat, CssMinify,
    RegexTest, RegexExtract, RegexSplit, RegexEscape, RegexLibrary,
    Binary, Ascii, Octal, Base32, Rot13, Morse, NumberBase,
    Commit, Branch, Gitignore, SemverCompare, SemverParse, GitCommands,
    UrlParse, UrlClean, UtmBuild, QueryBuild, QueryParse, GithubUrl,
    RequestCode,
    Subnet, SubnetSplit, RangeToCidr, Ipv6, IpConvert, Chmod,
    HttpStatus, HttpHeaders, Mime, AsciiTable, Cron, UserAgent, Keyboard,
    AnyUnit, Length, Weight, Temperature, Speed, Area, Volume, DataSize, PxToRem, Viewport, Dpi, Resolution, Aspect,
    Scientific, Percentage, PercentChange, Ratio, Proportion, Average, Weighted, Prime, GcdLcm, Factorial, Power, Logarithm, Modulo, Quadratic, Fraction, Roman, NumberWords, AmountWords,
    Compound, SimpleInterest, Cagr, Loan, Mortgage, Sip, Inflation, SavingsGoal, Rule72, Discount, Tip, SplitBill, UnitPrice, Vat, Margin, Markup, BreakEven, Revenue, Commission, Salary, Roi, Roas, Conversion, Ctr, Cpm, Cpc, Freelance,
    Timestamp, TimeMath, DateDiff, Zones, WorldClock, WeekNumber, RelativeTime, Duration, WorkingDays, AddDays, Age, Countdown, Stopwatch, Timer, Pomodoro,
    Bmi, Calories, Fuel, Electricity, Pace,
    RandomNumber, RandomColor, RandomName, Picker, Dice,
    Password, Passphrase, Pin, RandomString, Secret, Totp, KeyPair,
    EncryptFile, DecryptFile, EncryptText, DecryptText,
    JwtDecode, JwtSign,
    Qr, WifiQr, VcardQr, QrScan, Barcode, Ean, Upc,
    Invoice, Receipt, Quote, Bill, Expenses, PackingSlip, HoursInvoice, PurchaseOrder, Proforma, CreditNote,
    InspectFile, Hex, FolderSizes, FolderTypes,
    Crop, Turn, Flip, Transform, Circle, Rounded, Border, Adjust, Gray, Sepia, Invert, Duotone, Colorize, Hue, Gamma, Blur,
    Sharpen, Vignette, Grain, Posterize, Threshold, Solarize, Emboss, Edges, Sketch, Halftone, PixelArt, Cover, Pixelate,
    Watermark, Heal, CutOut, WhiteOut, GreenScreen, Signature, Join, Stitch, ContactSheet, Sprites, SplitImage, Viewer,
    CompareImages, ColorBlind, Browser, MacWindow, WindowsWindow, Phone, Laptop, Meme, CaptionBar, TextOn, CodeImage,
    Placeholder, AsciiArt, ImageBase64, Favicon, TextFavicon, ToIco, AppIcons, GifMaker,  GifFrames, Modern,
    SocialImage, ResizeFor, Profile, Background, Mesh, PatternImage, NoiseImage, ColorTools, PaletteMaker, ColorExtract,
    Contrast, TypeScale, FontPairs, FontInspect, Spacing, GridCalc, Golden, Clamp, ResponsiveFont, Gradient, BoxShadow,
    Radius, TextShadow, Glass, Neumorphism, NeoBrutal, CssButton, Blob, CssNoise, CssPattern, SvgOptimize, SvgCode,
    SvgInspect, SvgToPng,
    PhotoEdit, ShotEdit, PdfEdit, PdfStudio, Latex, WordToPdf, SlidesToPdf, SheetToPdf, HtmlToPdf, Playground, Computer,
    AudioInspect, Waveform, Spectrogram, AudioTrim, AudioJoin, AudioConvert, ExtractAudio, AudioVolume, AudioNormalize, AudioFade, AudioTempo, AudioSpeed, AudioPitch, AudioReverse, AudioSilence, AudioMono, VideoInspect, VideoTrim, VideoCrop, VideoCompress, VideoResize, VideoConvert, VideoRotate, VideoSpeed, VideoMute, VideoFrames, Thumbnails, VideoGif, ScreenRecord, ScreenGif, ScreenShot, WebcamRecord, WebcamPhoto, Voice, Tone, Noise, Sweep, Binaural, Dtmf, Metronome,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Generator,
    Files,
    Keyboard,
    /// Campos que rellenar y un resultado.
    Form,
    /// Relojes que siguen en marcha.
    Clock,
    /// Imágenes, ajustes y cómo va quedando.
    Picture,
    /// Pantalla, cámara y voz.
    Record,
    /// Campos y un sonido que escuchar.
    Sound,
    /// Una hoja donde poner cosas.
    Editor,
    /// Los datos de este equipo.
    Computer,
}

impl Op {
    pub fn kind(self) -> Kind {
        match (self, self.panel()) {
            (Op::Uuid | Op::NanoId | Op::Lorem | Op::Mock, _) => Kind::Generator,
            (Op::Keyboard, _) => Kind::Keyboard,
            (Op::Computer, _) => Kind::Computer,
            (Op::Timestamp | Op::Scientific, _) => Kind::Text,
            (Op::Stopwatch | Op::Timer | Op::Pomodoro, _) => Kind::Clock,
            (Op::EncryptFile | Op::DecryptFile | Op::QrScan, _) => Kind::Files,
            (Op::SvgToPng | Op::FontInspect | Op::Modern, _) => Kind::Files,
            (Op::SocialImage | Op::CodeImage | Op::Placeholder | Op::TextFavicon, _) => Kind::Form,
            (Op::ColorExtract | Op::ImageBase64, _) => Kind::Picture,
            (_, Panel::Crop | Panel::Effects | Panel::Hide | Panel::Combine | Panel::Look) => Kind::Picture,
            (_, Panel::Mockup | Panel::Icons | Panel::Posts) => Kind::Picture,
            // Aquí no hay nada que ver antes de guardar.
            (Op::PdfPictures | Op::PdfAttachments | Op::PdfClean | Op::PdfCompress | Op::PdfFlatten, _) => Kind::Files,
            (_, Panel::PdfLock) => Kind::Files,
            (_, Panel::Edit | Panel::PdfEditor) => Kind::Editor,
            (Op::WordToPdf | Op::SlidesToPdf | Op::SheetToPdf | Op::HtmlToPdf, _) => Kind::Files,
            (_, Panel::Record) => Kind::Record,
            (_, Panel::Sound) => Kind::Sound,
            _ if self.opens_pdf() || self.opens_media() || self == Op::ImagesToPdf => Kind::Picture,
            _ if !crate::forms::fields(self).is_empty() => Kind::Form,
            (Op::FileHash, _) | (_, Panel::Convert | Panel::Metadata | Panel::Pdf | Panel::Files | Panel::Inside) => Kind::Files,
            _ => Kind::Text,
        }
    }

    pub fn panel(self) -> Panel {
        TOOLS.iter().find(|tool| tool.op == self).map(|tool| tool.panel).expect("todas están en el catálogo")
    }

    /// De los paneles que ven o cambian un PDF entero, no solo el orden de sus páginas.
    pub fn opens_pdf(self) -> bool {
        let looks = matches!(self.panel(), Panel::PdfView | Panel::PdfText | Panel::PdfInside) || self == Op::PdfOrganize;
        looks || matches!(self.panel(), Panel::PdfStamp | Panel::PdfSheet | Panel::PdfLock | Panel::PdfFinish)
    }

    /// De los paneles que trabajan con ffmpeg.
    pub fn opens_media(self) -> bool {
        matches!(self.panel(), Panel::Audio | Panel::Video)
    }

    /// Extensiones que admite; vacío, cualquiera.
    pub fn extensions(self) -> &'static [&'static str] {
        match (self, self.panel()) {
            (_, Panel::Convert) | (Op::ViewMetadata | Op::QrScan, _) => crate::images::EXTENSIONS,
            (Op::ExtractAudio, _) | (_, Panel::Video) => crate::media::VIDEOS,
            (_, Panel::Audio) => crate::media::SOUNDS,
            (Op::GifFrames, _) => &["gif", "webp"],
            (_, Panel::Edit) => crate::images::EXTENSIONS,
            (_, Panel::PdfEditor) => &["pdf"],
            (Op::WordToPdf, _) => crate::office::LETTERS,
            (Op::SlidesToPdf, _) => crate::office::SLIDES,
            (Op::SheetToPdf, _) => crate::office::SHEETS,
            (Op::HtmlToPdf, _) => &["html", "htm"],
            (Op::SvgToPng, _) => &["svg"],
            (Op::FontInspect, _) => &["ttf", "otf", "ttc"],
            (Op::Modern, _) => &["heic", "heif", "avif"],
            _ if self.opens_pdf() => &["pdf"],
            _ if self.kind() == Kind::Picture => crate::images::EXTENSIONS,
            (Op::StripMetadata, _) => &["jpg", "jpeg", "png", "webp"],
            (_, Panel::Pdf) => &["pdf"],
            (Op::ZipExtract | Op::ZipList, _) => &["zip"],
            _ => &[],
        }
    }

    /// Solo cuentan algo: no guardan ningún archivo.
    pub fn only_shows(self) -> bool {
        let counts =
            matches!(self, Op::ViewMetadata | Op::ZipList | Op::Count | Op::FileHash | Op::Duplicates | Op::Compare | Op::QrScan);
        let looks = matches!(self, Op::Viewer | Op::ColorExtract | Op::AsciiArt | Op::ImageBase64 | Op::FontInspect);
        let pdf = matches!(self, Op::PdfView | Op::PdfPresent | Op::PdfCompare | Op::PdfText | Op::PdfHtml | Op::PdfWords);
        let inside = matches!(self.panel(), Panel::Inside | Panel::PdfInside) && self != Op::PdfClean;
        counts || looks || pdf || inside || matches!(self, Op::AudioInspect | Op::VideoInspect)
    }

    /// Tablas de consulta: sin escribir nada se ven enteras.
    pub fn works_empty(self) -> bool {
        let tables = matches!(self, Op::HttpStatus | Op::HttpHeaders | Op::Mime | Op::AsciiTable);
        tables || matches!(self, Op::RegexLibrary | Op::Gitignore | Op::GitCommands | Op::Timestamp)
    }

    /// Con un botón: lo que sale es al azar o tarda, y no debe cambiar mientras se escribe.
    pub fn on_demand(self) -> bool {
        let random = matches!(self.panel(), Panel::Random | Panel::Passwords) && !matches!(self, Op::Totp | Op::Lorem);
        random || matches!(self, Op::EncryptText | Op::DecryptText | Op::Latex)
    }

    /// Su resultado cambia con la hora.
    pub fn ticks(self) -> bool {
        matches!(self, Op::Totp | Op::WorldClock | Op::Countdown | Op::RelativeTime)
    }

    /// Una sola imagen, o archivo, hecha con todas las de la lista.
    pub fn uses_all(self) -> bool {
        let sheets = matches!(self, Op::Join | Op::Stitch | Op::ContactSheet | Op::Sprites);
        sheets || matches!(self, Op::CompareImages | Op::GifMaker | Op::PdfCompare | Op::ImagesToPdf | Op::AudioJoin)
    }

    /// Se marcan zonas sobre la imagen; van en el primer campo.
    pub fn has_areas(self) -> bool {
        let pdf = matches!(self, Op::PdfRedact | Op::PdfAnnotate);
        pdf || self.has_one_area() || matches!(self, Op::Cover | Op::Pixelate | Op::Heal)
    }

    /// Solo cabe una: la siguiente sustituye a la anterior.
    pub fn has_one_area(self) -> bool {
        matches!(self, Op::Crop | Op::PdfCrop | Op::PdfShot | Op::PdfSign | Op::VideoCrop)
    }

    pub fn takes_folders(self) -> bool {
        matches!(self, Op::ZipCreate | Op::Duplicates | Op::FolderSizes | Op::FolderTypes)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Same,
    Jpg,
    Png,
    WebP,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resize {
    No,
    Percent(u32),
    Fit(u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortBy {
    Alphabet,
    Natural,
    Length,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Words,
    Sentences,
    Paragraphs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    Postgres,
    MySql,
    Sqlite,
    SqlServer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataFormat {
    Csv,
    Json,
    Sql,
    TypeScript,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Curl,
    Fetch,
    Axios,
    Python,
    Go,
    Php,
    HttPie,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chart {
    Bars,
    Line,
    Points,
    Histogram,
    Pie,
}

/// Los ajustes de todos los paneles. Cada herramienta mira solo los suyos.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// Dónde guardar; si no, junto al original.
    pub folder: Option<PathBuf>,
    pub format: Format,
    pub quality: u8,
    pub resize: Resize,
    pub pages: String,
    pub every: usize,
    pub angle: i64,
    pub even: bool,
    pub backwards: bool,
    /// Espacios por nivel; 0 = tabulador.
    pub indent: usize,
    pub key: String,
    pub expected: String,
    pub count: usize,
    pub v7: bool,
    pub length: usize,
    pub alphabet: String,
    pub ignore_case: bool,
    pub sort_by: SortBy,
    pub descending: bool,
    pub remove: bool,
    pub find: String,
    pub replace: String,
    pub regex: bool,
    pub filter: String,
    pub pattern: String,
    /// El segundo texto, al comparar.
    pub second: String,
    pub ignore_spaces: bool,
    pub unique: bool,
    /// Palabras por frase.
    pub phrase: usize,
    pub unit: Unit,
    pub limit: usize,
    /// Al revés: de código a texto.
    pub decode: bool,
    pub base: u32,
    pub target: u32,
    /// JSONPath, o rango de versiones.
    pub query: String,
    /// La primera fila son los nombres.
    pub header: bool,
    /// Sin elegir, se adivina.
    pub input_delimiter: Option<char>,
    pub output_delimiter: char,
    pub column: String,
    pub values: String,
    pub separator: String,
    /// Números y sí o no, en vez de todo texto.
    pub typed: bool,
    pub chart: Chart,
    pub dialect: Dialect,
    pub table: String,
    pub create: bool,
    pub data: DataFormat,
    pub fields: String,
    pub uppercase: bool,
    pub minify: bool,
    pub language: Language,
    /// Origen, medio, campaña, término y contenido.
    pub utm: [String; 5],
    pub commit: String,
    pub scope: String,
    pub breaking: bool,
    pub prefix: u32,
    pub offset: u64,
    pub degrees: bool,
    /// Al limpiar un enlace, quitar solo lo de las campañas (utm_…).
    pub utm_only: bool,
    /// Para cifrar archivos, y repetida.
    pub password: String,
    pub again: String,
    /// Los campos del formulario, para los trabajos con archivos.
    pub form: Vec<String>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            folder: None,
            format: Format::Same,
            quality: 80,
            resize: Resize::No,
            pages: String::new(),
            every: 1,
            angle: 90,
            even: false,
            backwards: false,
            indent: 2,
            key: String::new(),
            expected: String::new(),
            count: 1,
            v7: false,
            length: 21,
            alphabet: "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_-".into(),
            ignore_case: false,
            sort_by: SortBy::Alphabet,
            descending: false,
            remove: false,
            find: String::new(),
            replace: String::new(),
            regex: false,
            filter: String::new(),
            pattern: "{name}-{n}".into(),
            second: String::new(),
            ignore_spaces: false,
            unique: true,
            phrase: 3,
            unit: Unit::Paragraphs,
            limit: 280,
            decode: false,
            base: 10,
            target: 16,
            query: String::new(),
            header: true,
            input_delimiter: None,
            output_delimiter: ',',
            column: String::new(),
            values: String::new(),
            separator: " ".into(),
            typed: true,
            chart: Chart::Bars,
            dialect: Dialect::Postgres,
            table: "items".into(),
            create: false,
            data: DataFormat::Json,
            fields: "id, name, email, city, date, price".into(),
            uppercase: true,
            minify: false,
            language: Language::Fetch,
            utm: Default::default(),
            commit: "feat".into(),
            scope: String::new(),
            breaking: false,
            prefix: 26,
            offset: 0,
            degrees: true,
            utm_only: false,
            password: String::new(),
            again: String::new(),
            form: Vec::new(),
        }
    }
}

pub struct Tool {
    pub id: &'static str,
    english: &'static str,
    spanish: &'static str,
    pub panel: Panel,
    pub op: Op,
}

impl Tool {
    pub fn name(&self) -> &'static str {
        tr(self.english, self.spanish)
    }

    /// Ajustes con que se abre: «JPG a PNG» es convertir con el formato ya elegido.
    pub fn preset(&self, o: &mut Options) {
        if matches!(self.panel, Panel::Convert | Panel::Heic) {
            o.resize = if self.id.ends_with("resize") { Resize::Fit(1920, 1920) } else { Resize::No };
            o.format = match self.id.rsplit('-').next() {
                Some("jpg") => Format::Jpg,
                Some("png") => Format::Png,
                Some("webp" | "optimizer" | "convert") => Format::WebP,
                _ => Format::Same,
            };
        }
        match self.id {
            "tsv-to-csv" => (o.input_delimiter, o.output_delimiter) = (Some('\t'), ','),
            "csv-to-tsv" => (o.input_delimiter, o.output_delimiter) = (None, '\t'),
            "mock-json" => o.data = DataFormat::Json,
            "mock-csv" => o.data = DataFormat::Csv,
            "curl-converter" | "fetch-generator" => o.language = Language::Fetch,
            "curl-generator" => o.language = Language::Curl,
            "axios-generator" => o.language = Language::Axios,
            "httpie-generator" => o.language = Language::HttPie,
            "url-cleaner" => o.utm_only = false,
            "utm-cleaner" => o.utm_only = true,
            _ => {}
        }
    }

    /// Campos que ya vienen elegidos al abrir un formulario: una clave SSH es un par de claves en otro formato.
    pub fn choices(&self) -> &'static [(usize, &'static str)] {
        match self.id {
            "pdf-to-jpg" => &[(0, "0")],
            "pdf-to-png" => &[(0, "1")],
            "pdf-to-webp" => &[(0, "2")],
            "random-hex" => &[(1, "1")],
            "random-base64" => &[(1, "2")],
            "secret-generator" => &[(1, "0")],
            "key-pair-generator" => &[(1, "0")],
            "ssh-key-generator" => &[(0, "0"), (1, "1")],
            "rsa-key-generator" => &[(0, "3"), (1, "0")],
            "screenshot-stitch-vertical" => &[(0, "0")],
            "screenshot-stitch-horizontal" => &[(0, "1")],
            "instagram-post-image" => &[(0, "0")],
            "instagram-story-image" => &[(0, "2")],
            "x-post-image" => &[(0, "3")],
            "x-header-image" => &[(0, "4")],
            "linkedin-post-image" => &[(0, "5")],
            "linkedin-banner-image" => &[(0, "6")],
            "youtube-thumbnail-image" => &[(0, "7")],
            "youtube-banner-image" => &[(0, "8")],
            "og-image-maker" => &[(0, "9")],
            _ => &[],
        }
    }

    /// `wide`: también por el nombre de su panel y de su categoría.
    fn matches(&self, words: &[String], wide: bool) -> bool {
        let mut text = format!("{} {} {}", self.english, self.spanish, self.id);
        if wide && let Some(row) = Panel::ALL.iter().find(|row| row.0 == self.panel) {
            text += &format!(" {} {} {} {}", row.2, row.3, row.4, row.5);
        }
        let text = plain(&text);
        words.iter().all(|word| text.contains(word.as_str()))
    }
}

/// Minúsculas y sin tildes, para que «paginas» encuentre «páginas».
pub fn plain(text: &str) -> String {
    let base = |c| match c {
        'á' => 'a',
        'é' => 'e',
        'í' => 'i',
        'ó' => 'o',
        'ú' | 'ü' => 'u',
        'ñ' => 'n',
        c => c,
    };
    text.to_lowercase().chars().map(base).collect()
}

/// Busca en los dos idiomas a la vez.
pub fn search(query: &str) -> Vec<&'static Tool> {
    let words: Vec<String> = plain(query).split_whitespace().map(String::from).collect();
    // Primero las que lo llevan en su nombre; luego las de un panel o una categoría que se llama así.
    let (named, rest): (Vec<_>, Vec<_>) =
        TOOLS.iter().filter(|tool| tool.matches(&words, true)).partition(|tool| tool.matches(&words, false));
    // Una fila por herramienta: «Contador de palabras» y «Contar y analizar» abren lo mismo.
    let mut seen = std::collections::HashSet::new();
    [named, rest].concat().into_iter().filter(|tool| seen.insert(tool.op)).collect()
}

/// Cuántas herramientas distintas hay: las demás filas son otras formas de llamarlas.
pub fn count() -> usize {
    TOOLS.iter().map(|tool| tool.op).collect::<std::collections::HashSet<_>>().len()
}

/// Cómo se llama una herramienta, para los archivos que guarda.
pub fn name(op: Op) -> &'static str {
    TOOLS.iter().find(|tool| tool.op == op).map_or("naica", Tool::name)
}

/// Las distintas de un panel; la primera fila de cada una le da nombre.
pub fn of(panel: Panel) -> Vec<&'static Tool> {
    let mut tools: Vec<&Tool> = Vec::new();
    for tool in TOOLS.iter().filter(|tool| tool.panel == panel) {
        if tools.iter().all(|other| other.op != tool.op) {
            tools.push(tool);
        }
    }
    tools
}

const fn t(id: &'static str, english: &'static str, spanish: &'static str, panel: Panel, op: Op) -> Tool {
    Tool { id, english, spanish, panel, op }
}

#[rustfmt::skip]
pub static TOOLS: &[Tool] = &[
    t("image-convert", "Image converter", "Convertir imágenes", Panel::Convert, Op::Convert),
    t("image-compress", "Image compressor", "Comprimir imágenes", Panel::Convert, Op::Convert),
    t("image-resize", "Image resizer", "Cambiar tamaño de imagen", Panel::Convert, Op::Convert),
    t("image-optimizer", "Image optimizer for the web", "Optimizar imágenes para la web", Panel::Convert, Op::Convert),
    t("batch-convert", "Batch image converter", "Convertir muchas imágenes", Panel::Convert, Op::Convert),
    t("batch-compress", "Batch image compressor", "Comprimir muchas imágenes", Panel::Convert, Op::Convert),
    t("batch-resize", "Batch image resizer", "Cambiar tamaño de muchas imágenes", Panel::Convert, Op::Convert),
    t("batch-images", "Batch image processor", "Procesar muchas imágenes", Panel::Convert, Op::Convert),
    t("jpg-to-png", "JPG to PNG", "JPG a PNG", Panel::Convert, Op::Convert),
    t("png-to-jpg", "PNG to JPG", "PNG a JPG", Panel::Convert, Op::Convert),
    t("jpg-to-webp", "JPG to WebP", "JPG a WebP", Panel::Convert, Op::Convert),
    t("png-to-webp", "PNG to WebP", "PNG a WebP", Panel::Convert, Op::Convert),
    t("webp-to-jpg", "WebP to JPG", "WebP a JPG", Panel::Convert, Op::Convert),
    t("webp-to-png", "WebP to PNG", "WebP a PNG", Panel::Convert, Op::Convert),
    t("bmp-to-png", "BMP to PNG", "BMP a PNG", Panel::Convert, Op::Convert),
    t("gif-to-png", "GIF to PNG", "GIF a PNG", Panel::Convert, Op::Convert),
    t("image-metadata", "View metadata", "Ver metadatos", Panel::Metadata, Op::ViewMetadata),
    t("exif-viewer", "EXIF viewer: camera and location", "Ver EXIF: cámara y ubicación", Panel::Metadata, Op::ViewMetadata),
    t("image-dimensions", "Image dimensions", "Medidas de una imagen", Panel::Metadata, Op::ViewMetadata),
    t("remove-metadata", "Remove metadata", "Quitar metadatos", Panel::Metadata, Op::StripMetadata),
    t("exif-remover", "EXIF remover: camera and location", "Quitar EXIF: cámara y ubicación", Panel::Metadata, Op::StripMetadata),
    t("pdf-organizer", "Organize pages", "Organizar páginas", Panel::Pdf, Op::PdfOrganize),
    t("pdf-merge", "Merge PDF", "Unir PDF", Panel::Pdf, Op::Merge),
    t("pdf-split", "Split PDF", "Dividir PDF", Panel::Pdf, Op::Split),
    t("pdf-extract", "Extract pages", "Extraer páginas", Panel::Pdf, Op::Extract),
    t("pdf-delete-pages", "Delete pages", "Borrar páginas", Panel::Pdf, Op::Delete),
    t("pdf-delete-blank", "Remove pages by range", "Quitar rangos de páginas", Panel::Pdf, Op::Delete),
    t("pdf-reorder", "Reorder pages", "Ordenar páginas", Panel::Pdf, Op::Reorder),
    t("pdf-rotate", "Rotate pages", "Girar páginas", Panel::Pdf, Op::Rotate),
    t("pdf-duplicate", "Duplicate pages", "Duplicar páginas", Panel::Pdf, Op::Duplicate),
    t("pdf-reverse", "Reverse pages", "Invertir páginas", Panel::Pdf, Op::ReversePages),
    t("pdf-extract-odd-even", "Odd or even pages", "Páginas pares o impares", Panel::Pdf, Op::OddEven),
    t("pdf-interleave", "Merge fronts and backs", "Unir anversos y reversos", Panel::Pdf, Op::Interleave),
    t("pdf-page-counter", "Count pages", "Contar páginas", Panel::Pdf, Op::Count),
    t("pdf-viewer", "PDF viewer", "Visor de PDF", Panel::PdfView, Op::PdfView),
    t("pdf-presentation", "Present a PDF", "Presentar un PDF", Panel::PdfView, Op::PdfPresent),
    t("pdf-screenshot", "Part of a page as an image", "Zona de una página como imagen", Panel::PdfView, Op::PdfShot),
    t("pdf-compare", "Compare two PDFs", "Comparar dos PDF", Panel::PdfView, Op::PdfCompare),
    t("pdf-to-images", "PDF to images", "PDF a imágenes", Panel::PdfView, Op::PdfImages),
    t("pdf-to-jpg", "PDF to JPG", "PDF a JPG", Panel::PdfView, Op::PdfImages),
    t("pdf-to-png", "PDF to PNG", "PDF a PNG", Panel::PdfView, Op::PdfImages),
    t("pdf-to-webp", "PDF to WebP", "PDF a WebP", Panel::PdfView, Op::PdfImages),
    t("pdf-to-text", "PDF to text", "PDF a texto", Panel::PdfText, Op::PdfText),
    t("pdf-to-html", "PDF to HTML", "PDF a HTML", Panel::PdfText, Op::PdfHtml),
    t("pdf-word-counter", "Count words of a PDF", "Contar palabras de un PDF", Panel::PdfText, Op::PdfWords),
    t("pdf-images", "Extract images from a PDF", "Extraer imágenes de un PDF", Panel::PdfText, Op::PdfPictures),
    t("pdf-attachments", "Extract attachments", "Extraer adjuntos", Panel::PdfText, Op::PdfAttachments),
    t("pdf-inspector", "Inspect a PDF", "Inspeccionar un PDF", Panel::PdfInside, Op::PdfInspect),
    t("pdf-remove-metadata", "Remove metadata from a PDF", "Quitar metadatos de un PDF", Panel::PdfInside, Op::PdfClean),
    t("pdf-size-analyzer", "What takes up space", "Qué ocupa espacio", Panel::PdfInside, Op::PdfWeight),
    t("pdf-structure", "Structure of a PDF", "Estructura de un PDF", Panel::PdfInside, Op::PdfTree),
    t("pdf-page-dimensions", "Page dimensions", "Medidas de las páginas", Panel::PdfInside, Op::PdfSizes),
    t("pdf-version", "PDF version", "Versión de PDF", Panel::PdfInside, Op::PdfVersion),
    t("pdf-fonts", "Fonts of a PDF", "Letras de un PDF", Panel::PdfInside, Op::PdfFonts),
    t("pdf-color-space", "Color spaces of a PDF", "Espacios de color de un PDF", Panel::PdfInside, Op::PdfColors),
    t("pdf-watermark", "Watermark on a PDF", "Marca de agua en un PDF", Panel::PdfStamp, Op::PdfWatermark),
    t("pdf-watermark-remover", "Remove watermark", "Quitar marca de agua", Panel::PdfStamp, Op::PdfUnmark),
    t("pdf-page-numbers", "Page numbers", "Números de página", Panel::PdfStamp, Op::PdfNumbers),
    t("pdf-header-footer", "Header and footer", "Encabezado y pie", Panel::PdfStamp, Op::PdfHeader),
    t("pdf-add-date", "Add the date", "Poner la fecha", Panel::PdfStamp, Op::PdfDate),
    t("pdf-bates", "Bates numbering", "Numeración Bates", Panel::PdfStamp, Op::PdfBates),
    t("pdf-n-up", "Several pages per sheet", "Varias páginas por hoja", Panel::PdfSheet, Op::PdfNUp),
    t("pdf-booklet", "Booklet", "Folleto", Panel::PdfSheet, Op::PdfBooklet),
    t("pdf-crop", "Crop a PDF", "Recortar un PDF", Panel::PdfSheet, Op::PdfCrop),
    t("pdf-resize", "Change paper size", "Cambiar el tamaño de papel", Panel::PdfSheet, Op::PdfResize),
    t("pdf-margins", "Add margins", "Añadir márgenes", Panel::PdfSheet, Op::PdfMargins),
    t("pdf-unlock", "Remove password", "Quitar contraseña", Panel::PdfLock, Op::PdfUnlock),
    t("pdf-protect", "Add password", "Poner contraseña", Panel::PdfLock, Op::PdfProtect),
    t("pdf-change-password", "Change password", "Cambiar contraseña", Panel::PdfLock, Op::PdfPassword),
    t("pdf-restrict", "Restrict printing and copying", "Restringir imprimir y copiar", Panel::PdfLock, Op::PdfRestrict),
    t("pdf-compress", "Compress a PDF", "Comprimir un PDF", Panel::PdfFinish, Op::PdfCompress),
    t("pdf-sign", "Sign a PDF", "Firmar un PDF", Panel::PdfFinish, Op::PdfSign),
    t("pdf-annotate", "Annotate a PDF", "Anotar un PDF", Panel::PdfFinish, Op::PdfAnnotate),
    t("pdf-redact", "Redact a PDF", "Censurar un PDF", Panel::PdfFinish, Op::PdfRedact),
    t("pdf-flatten", "Flatten a PDF", "Aplanar un PDF", Panel::PdfFinish, Op::PdfFlatten),
    t("photo-editor", "Photo editor", "Editor de fotos", Panel::Edit, Op::PhotoEdit),
    t("screenshot-studio", "Polish a screenshot", "Arreglar una captura", Panel::Edit, Op::ShotEdit),
    t("pdf-editor", "Edit a PDF", "Editar un PDF", Panel::PdfEditor, Op::PdfEdit),
    t("pdf-studio", "Edit and join several PDFs", "Editar y juntar varios PDF", Panel::PdfEditor, Op::PdfStudio),
    t("docx-to-pdf", "Word to PDF", "Word a PDF", Panel::Office, Op::WordToPdf),
    t("pptx-to-pdf", "PowerPoint to PDF", "PowerPoint a PDF", Panel::Office, Op::SlidesToPdf),
    t("xlsx-to-pdf", "Excel to PDF", "Excel a PDF", Panel::Office, Op::SheetToPdf),
    t("html-to-pdf", "HTML to PDF", "HTML a PDF", Panel::Office, Op::HtmlToPdf),
    t("latex-editor", "LaTeX editor", "Editor de LaTeX", Panel::Office, Op::Latex),
    t("images-to-pdf", "Images to PDF", "Imágenes a PDF", Panel::PdfMake, Op::ImagesToPdf),
    t("text-to-pdf", "Text to PDF", "Texto a PDF", Panel::PdfMake, Op::TextToPdf),
    t("markdown-to-pdf", "Markdown to PDF", "Markdown a PDF", Panel::PdfMake, Op::MarkdownToPdf),
    t("json-formatter", "JSON formatter", "Formatear JSON", Panel::Json, Op::JsonFormat),
    t("json-minifier", "JSON minifier", "Minificar JSON", Panel::Json, Op::JsonMinify),
    t("json-validator", "JSON validator", "Validar JSON", Panel::Json, Op::JsonValidate),
    t("json-sort-keys", "Sort JSON keys", "Ordenar claves de JSON", Panel::Json, Op::JsonSort),
    t("json-escape", "Text to JSON string", "Texto a cadena JSON", Panel::Json, Op::JsonEscape),
    t("json-unescape", "JSON string to text", "Cadena JSON a texto", Panel::Json, Op::JsonUnescape),
    t("base64", "Base64 encode", "Codificar Base64", Panel::Encode, Op::Base64Encode),
    t("base64-decode", "Base64 decode", "Decodificar Base64", Panel::Encode, Op::Base64Decode),
    t("url-encoder", "URL encode", "Codificar URL", Panel::Encode, Op::UrlEncode),
    t("url-decoder", "URL decode", "Decodificar URL", Panel::Encode, Op::UrlDecode),
    t("html-entities", "HTML encode", "Codificar HTML", Panel::Encode, Op::HtmlEncode),
    t("html-decode", "HTML decode", "Decodificar HTML", Panel::Encode, Op::HtmlDecode),
    t("hex-encoder", "Hex encode", "Codificar hexadecimal", Panel::Encode, Op::HexEncode),
    t("hex-decoder", "Hex decode", "Decodificar hexadecimal", Panel::Encode, Op::HexDecode),
    t("image-to-base64", "Image to Base64", "Imagen a Base64", Panel::Encode, Op::ImageBase64),
    t("hash-generator", "Hash of a text", "Hash de un texto", Panel::Hashes, Op::Hash),
    t("file-hash", "File hash and check", "Hash de archivos y comprobación", Panel::Hashes, Op::FileHash),
    t("uuid-generator", "UUID generator", "Generar UUID", Panel::Hashes, Op::Uuid),
    t("nanoid-generator", "Nano ID generator", "Generar Nano ID", Panel::Hashes, Op::NanoId),
    t("text-analyzer", "Count and analyze", "Contar y analizar", Panel::Text, Op::Stats),
    t("word-counter", "Word counter", "Contar palabras", Panel::Text, Op::Stats),
    t("character-counter", "Character counter", "Contar caracteres", Panel::Text, Op::Stats),
    t("reading-time", "Reading time", "Tiempo de lectura", Panel::Text, Op::Stats),
    t("sentence-counter", "Sentence counter", "Contar oraciones", Panel::Text, Op::Stats),
    t("paragraph-counter", "Paragraph counter", "Contar párrafos", Panel::Text, Op::Stats),
    t("line-counter", "Line counter", "Contar líneas", Panel::Text, Op::Stats),
    t("text-cleaner", "Clean everything", "Limpiar todo", Panel::Text, Op::Clean),
    t("remove-duplicate-lines", "Remove duplicate lines", "Quitar líneas repetidas", Panel::Text, Op::Dedupe),
    t("sort-lines", "Sort lines", "Ordenar líneas", Panel::Text, Op::Sort),
    t("reverse-lines", "Reverse lines", "Invertir líneas", Panel::Text, Op::Reverse),
    t("remove-empty-lines", "Remove empty lines", "Quitar líneas vacías", Panel::Text, Op::DropEmpty),
    t("shuffle-lines", "Shuffle lines", "Mezclar líneas", Panel::Text, Op::Shuffle),
    t("trim-whitespace", "Trim line ends", "Recortar los extremos", Panel::Text, Op::Trim),
    t("remove-extra-spaces", "Remove extra spaces", "Quitar espacios de más", Panel::Text, Op::Spaces),
    t("line-numbers", "Line numbers", "Números de línea", Panel::Text, Op::Numbers),
    t("find-replace", "Find and replace", "Buscar y reemplazar", Panel::Text, Op::Replace),
    t("strip-html-tags", "Remove HTML tags", "Quitar etiquetas HTML", Panel::Text, Op::StripHtml),
    t("smart-quotes", "Straighten quotes", "Comillas rectas", Panel::Text, Op::StraightQuotes),
    t("uppercase", "UPPERCASE", "MAYÚSCULAS", Panel::Case, Op::Upper),
    t("case-converter", "Case converter", "Cambiar mayúsculas y minúsculas", Panel::Case, Op::Upper),
    t("lowercase", "lowercase", "minúsculas", Panel::Case, Op::Lower),
    t("title-case", "Title Case", "Tipo Título", Panel::Case, Op::Title),
    t("sentence-case", "Sentence case", "Tipo oración", Panel::Case, Op::Sentence),
    t("camel-case", "camelCase", "camelCase", Panel::Case, Op::Camel),
    t("pascal-case", "PascalCase", "PascalCase", Panel::Case, Op::Pascal),
    t("snake-case", "snake_case", "snake_case", Panel::Case, Op::Snake),
    t("kebab-case", "kebab-case", "kebab-case", Panel::Case, Op::Kebab),
    t("constant-case", "CONSTANT_CASE", "CONSTANT_CASE", Panel::Case, Op::Constant),
    t("dot-case", "dot.case", "dot.case", Panel::Case, Op::Dot),
    t("path-case", "path/case", "path/case", Panel::Case, Op::Path),
    t("slug-generator", "URL slug", "Slug para URL", Panel::Case, Op::Slug),
    t("zip-create", "Create ZIP", "Crear ZIP", Panel::Files, Op::ZipCreate),
    t("zip-tool", "Extract ZIP", "Extraer ZIP", Panel::Files, Op::ZipExtract),
    t("zip-browser", "Look inside a ZIP", "Ver dentro de un ZIP", Panel::Files, Op::ZipList),
    t("duplicate-files", "Duplicate file finder", "Buscar archivos duplicados", Panel::Files, Op::Duplicates),
    t("batch-rename", "Batch rename", "Renombrar muchos archivos", Panel::Files, Op::Rename),
    t("file-compare", "Compare two files", "Comparar dos archivos", Panel::Files, Op::Compare),
    t("extract-urls", "Extract web addresses", "Extraer direcciones web", Panel::Extract, Op::ExtractUrls),
    t("extract-emails", "Extract emails", "Extraer correos", Panel::Extract, Op::ExtractEmails),
    t("extract-phone-numbers", "Extract phone numbers", "Extraer teléfonos", Panel::Extract, Op::ExtractPhones),
    t("extract-numbers", "Extract numbers", "Extraer números", Panel::Extract, Op::ExtractNumbers),
    t("extract-hashtags", "Extract hashtags", "Extraer etiquetas", Panel::Extract, Op::ExtractHashtags),
    t("extract-mentions", "Extract mentions", "Extraer menciones", Panel::Extract, Op::ExtractMentions),
    t("duplicate-word-finder", "Repeated words", "Palabras repetidas", Panel::Extract, Op::RepeatedWords),
    t("repeated-phrase-finder", "Repeated phrases", "Frases repetidas", Panel::Extract, Op::RepeatedPhrases),
    t("whitespace-visualizer", "Show hidden characters", "Ver espacios y caracteres ocultos", Panel::Extract, Op::ShowSpaces),
    t("text-redactor", "Black out private data", "Tachar datos privados", Panel::Extract, Op::Redact),
    t("diff-checker", "Compare texts", "Comparar textos", Panel::Diff, Op::Diff),
    t("text-diff", "Differences between two texts", "Diferencias entre dos textos", Panel::Diff, Op::Diff),
    t("markdown-diff", "Compare Markdown", "Comparar Markdown", Panel::Diff, Op::Diff),
    t("json-diff", "Compare JSON", "Comparar JSON", Panel::Diff, Op::JsonDiff),
    t("fancy-text-generator", "All styles", "Todos los estilos", Panel::Letters, Op::Fancy),
    t("bold-text-generator", "Bold", "Negrita", Panel::Letters, Op::BoldText),
    t("italic-text-generator", "Italic", "Cursiva", Panel::Letters, Op::ItalicText),
    t("cursive-text-generator", "Script", "Caligrafía", Panel::Letters, Op::CursiveText),
    t("strikethrough-text", "Strikethrough", "Tachado", Panel::Letters, Op::Strikethrough),
    t("upside-down-text", "Upside down", "Del revés", Panel::Letters, Op::UpsideDown),
    t("small-caps-text", "Small caps", "Versalitas", Panel::Letters, Op::SmallCaps),
    t("bubble-text", "Bubbles", "Burbujas", Panel::Letters, Op::Bubble),
    t("fancy-to-plain-text", "Back to plain letters", "Volver a letras normales", Panel::Letters, Op::PlainText),
    t("social-character-counter", "Count for each network", "Contar para cada red", Panel::Social, Op::SocialCount),
    t("caption-formatter", "Tidy a caption", "Ordenar un pie de foto", Panel::Social, Op::Caption),
    t("line-break-formatter", "Keep line breaks", "Conservar saltos de línea", Panel::Social, Op::LineBreaks),
    t("hashtag-formatter", "Make hashtags", "Hacer etiquetas", Panel::Social, Op::Hashtags),
    t("thread-splitter", "Split into a thread", "Dividir en un hilo", Panel::Social, Op::Thread),
    t("markdown-editor", "Write with preview", "Escribir con vista previa", Panel::Markdown, Op::MarkdownPreview),
    t("markdown-preview", "Markdown preview", "Vista previa de Markdown", Panel::Markdown, Op::MarkdownPreview),
    t("markdown-to-html", "Markdown to HTML", "Markdown a HTML", Panel::Markdown, Op::MarkdownToHtml),
    t("html-to-markdown", "HTML to Markdown", "HTML a Markdown", Panel::Markdown, Op::HtmlToMarkdown),
    t("markdown-toc", "Table of contents", "Índice", Panel::Markdown, Op::MarkdownToc),
    t("markdown-link-extractor", "List links", "Listar enlaces", Panel::Markdown, Op::MarkdownLinks),
    t("markdown-formatter", "Format Markdown", "Formatear Markdown", Panel::Markdown, Op::MarkdownFormat),
    t("json-studio", "JSON tree", "Árbol de JSON", Panel::JsonTools, Op::JsonTree),
    t("json-viewer", "JSON viewer", "Ver JSON", Panel::JsonTools, Op::JsonTree),
    t("json-path", "Search with JSONPath", "Buscar con JSONPath", Panel::JsonTools, Op::JsonPath),
    t("json-schema", "Make a JSON Schema", "Crear un JSON Schema", Panel::JsonTools, Op::JsonSchema),
    t("json-to-typescript", "JSON to TypeScript", "JSON a TypeScript", Panel::JsonTools, Op::JsonToTypeScript),
    t("json-flatten", "Flatten JSON", "Aplanar JSON", Panel::JsonTools, Op::JsonFlatten),
    t("json-unflatten", "Undo flatten", "Deshacer aplanado", Panel::JsonTools, Op::JsonUnflatten),
    t("csv-studio", "CSV table", "Tabla CSV", Panel::Csv, Op::CsvTable),
    t("csv-sort-filter", "Sort and filter CSV", "Ordenar y filtrar CSV", Panel::Csv, Op::CsvTable),
    t("csv-chart", "CSV chart", "Gráfico de CSV", Panel::Csv, Op::CsvChart),
    t("csv-analyzer", "Analyze columns", "Analizar columnas", Panel::Csv, Op::CsvAnalyze),
    t("csv-cleaner", "Clean CSV", "Limpiar CSV", Panel::Csv, Op::CsvClean),
    t("csv-duplicates", "Repeated rows", "Filas repetidas", Panel::Csv, Op::CsvDuplicates),
    t("csv-missing", "Empty cells", "Celdas vacías", Panel::Csv, Op::CsvMissing),
    t("csv-split-column", "Split a column", "Dividir una columna", Panel::Csv, Op::CsvSplit),
    t("csv-merge-columns", "Join columns", "Unir columnas", Panel::Csv, Op::CsvJoin),
    t("csv-to-json", "CSV to JSON", "CSV a JSON", Panel::Csv, Op::CsvToJson),
    t("json-to-csv", "JSON to CSV", "JSON a CSV", Panel::Csv, Op::JsonToCsv),
    t("csv-delimiter-converter", "Change separator", "Cambiar separador", Panel::Csv, Op::CsvDelimiter),
    t("tsv-to-csv", "TSV to CSV", "TSV a CSV", Panel::Csv, Op::CsvDelimiter),
    t("csv-to-tsv", "CSV to TSV", "CSV a TSV", Panel::Csv, Op::CsvDelimiter),
    t("csv-validator", "Validate CSV", "Validar CSV", Panel::Csv, Op::CsvValidate),
    t("csv-formatter", "Tidy quotes", "Ordenar comillas", Panel::Csv, Op::CsvFormat),
    t("statistics-calculator", "Statistics", "Estadística", Panel::Csv, Op::Statistics),
    t("standard-deviation", "Standard deviation", "Desviación estándar", Panel::Csv, Op::Statistics),
    t("percentile-calculator", "Percentiles", "Percentiles", Panel::Csv, Op::Statistics),
    t("sql-insert-generator", "CSV or JSON to INSERT", "CSV o JSON a INSERT", Panel::Sql, Op::ToSql),
    t("csv-to-sql", "CSV to SQL", "CSV a SQL", Panel::Sql, Op::ToSql),
    t("json-to-sql", "JSON to SQL", "JSON a SQL", Panel::Sql, Op::ToSql),
    t("sql-in-clause", "List to IN (…)", "Lista a IN (…)", Panel::Sql, Op::InClause),
    t("mock-data-generator", "Made-up data", "Datos inventados", Panel::Sql, Op::Mock),
    t("mock-json", "Made-up JSON", "JSON inventado", Panel::Sql, Op::Mock),
    t("mock-csv", "Made-up CSV", "CSV inventado", Panel::Sql, Op::Mock),
    t("sql-formatter", "Format SQL", "Formatear SQL", Panel::Format, Op::SqlFormat),
    t("sql-minifier", "Minify SQL", "Minificar SQL", Panel::Format, Op::SqlMinify),
    t("yaml-formatter", "Format YAML", "Formatear YAML", Panel::Format, Op::YamlFormat),
    t("yaml-json", "YAML to JSON and back", "YAML a JSON y al revés", Panel::Format, Op::YamlToJson),
    t("xml-formatter", "Format XML", "Formatear XML", Panel::Format, Op::XmlFormat),
    t("xml-validator", "Validate XML", "Validar XML", Panel::Format, Op::XmlValidate),
    t("html-formatter", "Format HTML", "Formatear HTML", Panel::Format, Op::HtmlFormat),
    t("html-minifier", "Minify HTML", "Minificar HTML", Panel::Format, Op::HtmlMinify),
    t("css-formatter", "Format CSS", "Formatear CSS", Panel::Format, Op::CssFormat),
    t("css-minifier", "Minify CSS", "Minificar CSS", Panel::Format, Op::CssMinify),
    t("regex-tester", "Test a regex", "Probar una regex", Panel::Regex, Op::RegexTest),
    t("regex-match-extractor", "Extract matches", "Extraer coincidencias", Panel::Regex, Op::RegexExtract),
    t("regex-splitter", "Split with a regex", "Dividir con una regex", Panel::Regex, Op::RegexSplit),
    t("regex-escape", "Escape text for a regex", "Escapar texto para una regex", Panel::Regex, Op::RegexEscape),
    t("regex-library", "Ready-made regexes", "Regex ya hechas", Panel::Regex, Op::RegexLibrary),
    t("binary-converter", "Binary", "Binario", Panel::Codes, Op::Binary),
    t("ascii-converter", "ASCII codes", "Códigos ASCII", Panel::Codes, Op::Ascii),
    t("octal-converter", "Octal", "Octal", Panel::Codes, Op::Octal),
    t("base32-encoder", "Base32", "Base32", Panel::Codes, Op::Base32),
    t("rot13", "ROT13", "ROT13", Panel::Codes, Op::Rot13),
    t("morse-code", "Morse code", "Código morse", Panel::Codes, Op::Morse),
    t("number-base-converter", "Number bases", "Bases numéricas", Panel::Codes, Op::NumberBase),
    t("unicode-inspector", "Inspect characters", "Inspeccionar caracteres", Panel::Codes, Op::Inspect),
    t("unicode-converter", "\\u escapes", "Escapes \\u", Panel::Codes, Op::UnicodeEscape),
    t("code-point-converter", "U+ code points", "Códigos U+", Panel::Codes, Op::CodePoints),
    t("conventional-commit", "Commit message", "Mensaje de commit", Panel::Git, Op::Commit),
    t("git-branch-name", "Branch name", "Nombre de rama", Panel::Git, Op::Branch),
    t("gitignore-generator", ".gitignore", ".gitignore", Panel::Git, Op::Gitignore),
    t("semver-calculator", "Compare versions", "Comparar versiones", Panel::Git, Op::SemverCompare),
    t("semver-parser", "Parts of a version", "Partes de una versión", Panel::Git, Op::SemverParse),
    t("git-commands", "Git commands", "Comandos de Git", Panel::Git, Op::GitCommands),
    t("url-parser", "Parts of an address", "Partes de una dirección", Panel::Url, Op::UrlParse),
    t("url-cleaner", "Remove trackers from a link", "Quitar rastreadores de un enlace", Panel::Url, Op::UrlClean),
    t("utm-cleaner", "Remove only UTM", "Quitar solo UTM", Panel::Url, Op::UrlClean),
    t("utm-builder", "Add UTM", "Añadir UTM", Panel::Url, Op::UtmBuild),
    t("query-string-builder", "Build a query", "Crear una consulta", Panel::Url, Op::QueryBuild),
    t("query-string-parser", "Read a query", "Leer una consulta", Panel::Url, Op::QueryParse),
    t("github-url-parser", "GitHub address", "Dirección de GitHub", Panel::Url, Op::GithubUrl),
    t("curl-converter", "curl to code", "curl a código", Panel::Requests, Op::RequestCode),
    t("curl-generator", "Request to curl", "Petición a curl", Panel::Requests, Op::RequestCode),
    t("fetch-generator", "Request to fetch", "Petición a fetch", Panel::Requests, Op::RequestCode),
    t("axios-generator", "Request to axios", "Petición a axios", Panel::Requests, Op::RequestCode),
    t("httpie-generator", "Request to HTTPie", "Petición a HTTPie", Panel::Requests, Op::RequestCode),
    t("subnet-calculator", "Subnet calculator", "Calcular una subred", Panel::Network, Op::Subnet),
    t("cidr-splitter", "Split a network", "Dividir una red", Panel::Network, Op::SubnetSplit),
    t("ip-range-to-cidr", "Range to CIDR", "Rango a CIDR", Panel::Network, Op::RangeToCidr),
    t("ipv6-calculator", "IPv6", "IPv6", Panel::Network, Op::Ipv6),
    t("ip-converter", "Convert an IP", "Convertir una IP", Panel::Network, Op::IpConvert),
    t("http-status", "HTTP status codes", "Códigos de estado HTTP", Panel::Reference, Op::HttpStatus),
    t("http-headers-reference", "HTTP headers", "Cabeceras HTTP", Panel::Reference, Op::HttpHeaders),
    t("mime-lookup", "MIME types", "Tipos MIME", Panel::Reference, Op::Mime),
    t("ascii-table", "ASCII table", "Tabla ASCII", Panel::Reference, Op::AsciiTable),
    t("cron-helper", "Explain cron", "Explicar cron", Panel::Reference, Op::Cron),
    t("user-agent", "Read a user agent", "Leer un user agent", Panel::Reference, Op::UserAgent),
    t("file-inspector", "What is this file", "Qué es este archivo", Panel::Inside, Op::InspectFile),
    t("file-type-detector", "Real file type", "Tipo real de un archivo", Panel::Inside, Op::InspectFile),
    t("hex-viewer", "Bytes in hexadecimal", "Bytes en hexadecimal", Panel::Inside, Op::Hex),
    t("file-size-analyzer", "Largest files", "Archivos más grandes", Panel::Inside, Op::FolderSizes),
    t("folder-inspector", "File types in a folder", "Tipos de archivo de una carpeta", Panel::Inside, Op::FolderTypes),
    t("browser-info", "This computer", "Este equipo", Panel::System, Op::Computer),
    t("keyboard-tester", "Keyboard tester", "Probar el teclado", Panel::System, Op::Keyboard),
    t("chmod-calculator", "File permissions (chmod)", "Permisos de archivos (chmod)", Panel::System, Op::Chmod),
    t("unit-converter", "Any unit", "Cualquier unidad", Panel::Units, Op::AnyUnit),
    t("length-converter", "Length", "Longitud", Panel::Units, Op::Length),
    t("weight-converter", "Weight", "Peso", Panel::Units, Op::Weight),
    t("temperature-converter", "Temperature", "Temperatura", Panel::Units, Op::Temperature),
    t("speed-converter", "Speed", "Velocidad", Panel::Units, Op::Speed),
    t("area-converter", "Area", "Área", Panel::Units, Op::Area),
    t("volume-converter", "Volume (liters, gallons…)", "Volumen (litros, galones…)", Panel::Units, Op::Volume),
    t("bytes-converter", "Bytes, KB, MB, GB", "Bytes, KB, MB, GB", Panel::Units, Op::DataSize),
    t("dpi-calculator", "DPI and print size", "DPI y tamaño impreso", Panel::Units, Op::Dpi),
    t("resolution-calculator", "Megapixels of a resolution", "Megapíxeles de una resolución", Panel::Units, Op::Resolution),
    t("aspect-ratio", "Aspect ratio", "Proporción de imagen", Panel::Units, Op::Aspect),
    t("scientific-calculator", "Scientific calculator", "Calculadora científica", Panel::Math, Op::Scientific),
    t("scientific-calculator-pro", "Calculator with variables", "Calculadora con variables", Panel::Math, Op::Scientific),
    t("percentage-calculator", "Percentages", "Porcentajes", Panel::Math, Op::Percentage),
    t("percentage-change", "Percentage change", "Cambio en porcentaje", Panel::Math, Op::PercentChange),
    t("ratio-calculator", "Simplify a ratio", "Simplificar una razón", Panel::Math, Op::Ratio),
    t("proportion-calculator", "Rule of three", "Regla de tres", Panel::Math, Op::Proportion),
    t("average-calculator", "Average", "Promedio", Panel::Math, Op::Average),
    t("weighted-average", "Weighted average", "Promedio ponderado", Panel::Math, Op::Weighted),
    t("prime-checker", "Prime numbers", "Números primos", Panel::Math, Op::Prime),
    t("gcd-lcm", "GCD and LCM", "MCD y MCM", Panel::Math, Op::GcdLcm),
    t("factorial-calculator", "Factorial", "Factorial", Panel::Math, Op::Factorial),
    t("exponent-calculator", "Powers and roots", "Potencias y raíces", Panel::Math, Op::Power),
    t("logarithm-calculator", "Logarithms", "Logaritmos", Panel::Math, Op::Logarithm),
    t("modulo-calculator", "Remainder (modulo)", "Residuo (módulo)", Panel::Math, Op::Modulo),
    t("quadratic-solver", "Quadratic equation", "Ecuación de segundo grado", Panel::Math, Op::Quadratic),
    t("fraction-calculator", "Fractions", "Fracciones", Panel::Math, Op::Fraction),
    t("roman-numerals", "Roman numerals", "Números romanos", Panel::Math, Op::Roman),
    t("number-to-words", "Number in words", "Número en letra", Panel::Math, Op::NumberWords),
    t("amount-in-words", "Amount in words", "Importe en letra", Panel::Math, Op::AmountWords),
    t("compound-interest", "Compound interest", "Interés compuesto", Panel::Money, Op::Compound),
    t("simple-interest", "Simple interest", "Interés simple", Panel::Money, Op::SimpleInterest),
    t("cagr-calculator", "Yearly growth (CAGR)", "Crecimiento anual (CAGR)", Panel::Money, Op::Cagr),
    t("loan-calculator", "Loan", "Préstamo", Panel::Money, Op::Loan),
    t("emi-calculator", "Monthly loan payment (EMI)", "Pago mensual de un préstamo (EMI)", Panel::Money, Op::Loan),
    t("mortgage-calculator", "Mortgage", "Hipoteca", Panel::Money, Op::Mortgage),
    t("sip-calculator", "Invest every month (SIP)", "Invertir cada mes (SIP)", Panel::Money, Op::Sip),
    t("inflation-calculator", "Inflation", "Inflación", Panel::Money, Op::Inflation),
    t("savings-goal", "Savings goal", "Meta de ahorro", Panel::Money, Op::SavingsGoal),
    t("rule-of-72", "Rule of 72", "Regla del 72", Panel::Money, Op::Rule72),
    t("discount-calculator", "Discount", "Descuento", Panel::Money, Op::Discount),
    t("tip-calculator", "Tip", "Propina", Panel::Money, Op::Tip),
    t("split-bill", "Split the bill", "Dividir la cuenta", Panel::Money, Op::SplitBill),
    t("unit-price", "Compare prices", "Comparar precios", Panel::Money, Op::UnitPrice),
    t("vat-calculator", "VAT", "IVA", Panel::Money, Op::Vat),
    t("profit-margin", "Profit margin", "Margen de ganancia", Panel::Money, Op::Margin),
    t("markup-calculator", "Markup", "Recargo sobre el costo", Panel::Money, Op::Markup),
    t("break-even-calculator", "Break-even point", "Punto de equilibrio", Panel::Money, Op::BreakEven),
    t("revenue-calculator", "Revenue", "Ingresos", Panel::Money, Op::Revenue),
    t("commission-calculator", "Commission", "Comisión", Panel::Money, Op::Commission),
    t("salary-calculator", "Salary per hour, month or year", "Sueldo por hora, mes o año", Panel::Money, Op::Salary),
    t("freelance-rate-calculator", "Freelance rate", "Tarifa por hora", Panel::Money, Op::Freelance),
    t("roi-calculator", "Return on investment (ROI)", "Retorno de inversión (ROI)", Panel::Marketing, Op::Roi),
    t("roas-calculator", "Return on ads (ROAS)", "Retorno de anuncios (ROAS)", Panel::Marketing, Op::Roas),
    t("conversion-rate", "Conversion rate", "Tasa de conversión", Panel::Marketing, Op::Conversion),
    t("ctr-calculator", "Clicks per impression (CTR)", "Clics por impresión (CTR)", Panel::Marketing, Op::Ctr),
    t("cpm-calculator", "Cost per thousand (CPM)", "Costo por mil (CPM)", Panel::Marketing, Op::Cpm),
    t("cpc-calculator", "Cost per click (CPC)", "Costo por clic (CPC)", Panel::Marketing, Op::Cpc),
    t("unix-timestamp", "Unix time", "Tiempo Unix", Panel::Dates, Op::Timestamp),
    t("timestamp-converter", "Convert dates and timestamps", "Convertir fechas y timestamps", Panel::Dates, Op::Timestamp),
    t("iso-8601-formatter", "ISO 8601 dates", "Fechas ISO 8601", Panel::Dates, Op::Timestamp),
    t("time-calculator", "Add hours and minutes", "Sumar horas y minutos", Panel::Dates, Op::TimeMath),
    t("date-difference", "Days between dates", "Días entre fechas", Panel::Dates, Op::DateDiff),
    t("timezone-converter", "Time zones", "Husos horarios", Panel::Dates, Op::Zones),
    t("world-clock", "World clock", "Reloj mundial", Panel::Dates, Op::WorldClock),
    t("week-number", "Week number", "Número de semana", Panel::Dates, Op::WeekNumber),
    t("relative-time", "How long ago", "Hace cuánto", Panel::Dates, Op::RelativeTime),
    t("duration-calculator", "Hours worked", "Horas trabajadas", Panel::Dates, Op::Duration),
    t("working-days", "Working days", "Días laborables", Panel::Dates, Op::WorkingDays),
    t("add-days", "Add days to a date", "Sumar días a una fecha", Panel::Dates, Op::AddDays),
    t("age-calculator", "Age", "Edad", Panel::Dates, Op::Age),
    t("countdown-timer", "Countdown to a date", "Cuenta atrás hasta una fecha", Panel::Dates, Op::Countdown),
    t("stopwatch", "Stopwatch", "Cronómetro", Panel::Dates, Op::Stopwatch),
    t("timer", "Timer", "Temporizador", Panel::Dates, Op::Timer),
    t("pomodoro-timer", "Pomodoro", "Pomodoro", Panel::Dates, Op::Pomodoro),
    t("bmi-calculator", "Body mass index", "Índice de masa corporal", Panel::Daily, Op::Bmi),
    t("calorie-calculator", "Calories per day", "Calorías al día", Panel::Daily, Op::Calories),
    t("fuel-cost-calculator", "Fuel for a trip", "Gasolina de un viaje", Panel::Daily, Op::Fuel),
    t("electricity-cost-calculator", "Electricity of an appliance", "Luz de un aparato", Panel::Daily, Op::Electricity),
    t("pace-calculator", "Running pace", "Ritmo al correr", Panel::Daily, Op::Pace),
    t("random-number", "Random numbers", "Números al azar", Panel::Random, Op::RandomNumber),
    t("random-color", "Random colors", "Colores al azar", Panel::Random, Op::RandomColor),
    t("random-name", "Random names", "Nombres al azar", Panel::Random, Op::RandomName),
    t("random-picker", "Pick from a list", "Elegir de una lista", Panel::Random, Op::Picker),
    t("dice-roller", "Dice", "Dados", Panel::Random, Op::Dice),
    t("lorem-ipsum", "Filler text (lorem ipsum)", "Texto de relleno (lorem ipsum)", Panel::Random, Op::Lorem),
    t("password-generator", "Generate a password", "Generar una contraseña", Panel::Passwords, Op::Password),
    t("passphrase-generator", "Password made of words", "Contraseña de palabras", Panel::Passwords, Op::Passphrase),
    t("pin-generator", "Generate a PIN", "Generar un PIN", Panel::Passwords, Op::Pin),
    t("random-string", "Random text", "Texto al azar", Panel::Passwords, Op::RandomString),
    t("secret-generator", "Secret for an app", "Secreto para una aplicación", Panel::Passwords, Op::Secret),
    t("random-hex", "Random hexadecimal", "Hexadecimal al azar", Panel::Passwords, Op::Secret),
    t("random-base64", "Random Base64", "Base64 al azar", Panel::Passwords, Op::Secret),
    t("totp-generator", "Two-step code (TOTP)", "Código de dos pasos (TOTP)", Panel::Passwords, Op::Totp),
    t("key-pair-generator", "Key pair", "Par de claves", Panel::Passwords, Op::KeyPair),
    t("ssh-key-generator", "SSH key", "Clave SSH", Panel::Passwords, Op::KeyPair),
    t("rsa-key-generator", "RSA key", "Clave RSA", Panel::Passwords, Op::KeyPair),
    t("encrypt-file", "Encrypt files", "Cifrar archivos", Panel::Encrypt, Op::EncryptFile),
    t("decrypt-file", "Decrypt files", "Descifrar archivos", Panel::Encrypt, Op::DecryptFile),
    t("encrypt-text", "Encrypt text", "Cifrar texto", Panel::Encrypt, Op::EncryptText),
    t("decrypt-text", "Decrypt text", "Descifrar texto", Panel::Encrypt, Op::DecryptText),
    t("jwt-decoder", "Read a JWT", "Leer un JWT", Panel::Jwt, Op::JwtDecode),
    t("jwt-inspect", "Check a JWT", "Comprobar un JWT", Panel::Jwt, Op::JwtDecode),
    t("jwt-generator", "Create a JWT", "Crear un JWT", Panel::Jwt, Op::JwtSign),
    t("qr-generator", "QR code", "Código QR", Panel::Qr, Op::Qr),
    t("wifi-qr", "Wi-Fi QR", "QR de Wi-Fi", Panel::Qr, Op::WifiQr),
    t("vcard-qr", "Contact QR (vCard)", "QR de contacto (vCard)", Panel::Qr, Op::VcardQr),
    t("qr-scanner", "Read a QR from an image", "Leer un QR de una imagen", Panel::Qr, Op::QrScan),
    t("barcode-generator", "Barcode", "Código de barras", Panel::Qr, Op::Barcode),
    t("ean-barcode", "EAN barcode", "Código EAN", Panel::Qr, Op::Ean),
    t("upc-barcode", "UPC barcode", "Código UPC", Panel::Qr, Op::Upc),
    t("invoice-generator", "Invoice", "Factura", Panel::Papers, Op::Invoice),
    t("receipt-generator", "Receipt", "Recibo", Panel::Papers, Op::Receipt),
    t("quote-generator", "Quote", "Cotización", Panel::Papers, Op::Quote),
    t("bill-generator", "Bill to pay", "Cuenta por pagar", Panel::Papers, Op::Bill),
    t("expense-report", "Expense report", "Informe de gastos", Panel::Papers, Op::Expenses),
    t("packing-slip", "Packing slip", "Lista de envío", Panel::Papers, Op::PackingSlip),
    t("invoice-hours", "Invoice by the hour", "Factura por horas", Panel::Papers, Op::HoursInvoice),
    t("purchase-order", "Purchase order", "Orden de compra", Panel::Papers, Op::PurchaseOrder),
    t("proforma-invoice", "Proforma invoice", "Factura proforma", Panel::Papers, Op::Proforma),
    t("credit-note", "Credit note", "Nota de crédito", Panel::Papers, Op::CreditNote),
    t("image-crop", "Crop", "Recortar", Panel::Crop, Op::Crop),
    t("batch-crop", "Crop several images", "Recortar varias imágenes", Panel::Crop, Op::Crop),
    t("image-rotate", "Turn", "Girar", Panel::Crop, Op::Turn),
    t("batch-rotate", "Turn several images", "Girar varias imágenes", Panel::Crop, Op::Turn),
    t("image-flip", "Mirror", "Reflejar", Panel::Crop, Op::Flip),
    t("image-transform", "Scale and tilt", "Escalar e inclinar", Panel::Crop, Op::Transform),
    t("circle-crop", "Crop to a circle", "Recortar en círculo", Panel::Crop, Op::Circle),
    t("rounded-corners", "Rounded corners", "Esquinas redondas", Panel::Crop, Op::Rounded),
    t("image-border", "Add a border", "Poner un borde", Panel::Crop, Op::Border),
    t("image-filters", "Light and color", "Luz y color", Panel::Effects, Op::Adjust),
    t("image-effects", "Photo effects", "Efectos de foto", Panel::Effects, Op::Adjust),
    t("grayscale-image", "Black and white", "Blanco y negro", Panel::Effects, Op::Gray),
    t("sepia-filter", "Sepia", "Sepia", Panel::Effects, Op::Sepia),
    t("invert-image", "Invert colors", "Invertir colores", Panel::Effects, Op::Invert),
    t("duotone-generator", "Two tones", "Dos tonos", Panel::Effects, Op::Duotone),
    t("colorize-image", "Tint", "Teñir", Panel::Effects, Op::Colorize),
    t("hue-shift", "Shift colors", "Cambiar los tonos", Panel::Effects, Op::Hue),
    t("gamma-correction", "Gamma", "Gamma", Panel::Effects, Op::Gamma),
    t("blur-image", "Blur", "Desenfocar", Panel::Effects, Op::Blur),
    t("sharpen-image", "Sharpen", "Enfocar", Panel::Effects, Op::Sharpen),
    t("vignette-effect", "Dark edges", "Viñeta", Panel::Effects, Op::Vignette),
    t("film-grain", "Film grain", "Grano de película", Panel::Effects, Op::Grain),
    t("posterize-image", "Few tones", "Pocos tonos", Panel::Effects, Op::Posterize),
    t("threshold-image", "Only black or white", "Solo negro o blanco", Panel::Effects, Op::Threshold),
    t("solarize-image", "Solarize", "Solarizar", Panel::Effects, Op::Solarize),
    t("emboss-image", "Emboss", "Relieve", Panel::Effects, Op::Emboss),
    t("edge-detection", "Edges", "Contornos", Panel::Effects, Op::Edges),
    t("photo-to-sketch", "Pencil sketch", "Dibujo a lápiz", Panel::Effects, Op::Sketch),
    t("halftone-generator", "Print dots", "Puntos de imprenta", Panel::Effects, Op::Halftone),
    t("pixel-art-maker", "Pixel art", "Pixel art", Panel::Effects, Op::PixelArt),
    t("image-to-ascii", "Image to ASCII", "Imagen a ASCII", Panel::Effects, Op::AsciiArt),
    t("image-redact", "Cover an area", "Tapar una zona", Panel::Hide, Op::Cover),
    t("image-pixelate", "Pixelate", "Pixelar", Panel::Hide, Op::Pixelate),
    t("image-watermark", "Add watermark", "Poner marca de agua", Panel::Hide, Op::Watermark),
    t("image-watermark-remover", "Erase a spot", "Borrar una mancha o marca", Panel::Hide, Op::Heal),
    t("remove-background", "Remove background", "Quitar el fondo", Panel::Hide, Op::CutOut),
    t("remove-white-background", "Remove white", "Quitar el blanco", Panel::Hide, Op::WhiteOut),
    t("green-screen-remover", "Green screen", "Pantalla verde", Panel::Hide, Op::GreenScreen),
    t("signature-extractor", "Signature from a photo", "Sacar una firma de una foto", Panel::Hide, Op::Signature),
    t("image-combine", "Join images", "Unir imágenes", Panel::Combine, Op::Join),
    t("screenshot-stitch-vertical", "Stitch screenshots", "Unir capturas", Panel::Combine, Op::Stitch),
    t("screenshot-stitch-horizontal", "Stitch screenshots sideways", "Unir capturas a lo ancho", Panel::Combine, Op::Stitch),
    t("contact-sheet", "Contact sheet", "Hoja de contactos", Panel::Combine, Op::ContactSheet),
    t("sprite-sheet-generator", "Sprite sheet", "Hoja de sprites", Panel::Combine, Op::Sprites),
    t("image-split", "Split into parts", "Partir en trozos", Panel::Combine, Op::SplitImage),
    t("image-viewer", "View an image", "Ver una imagen", Panel::Look, Op::Viewer),
    t("image-compare", "Compare two images", "Comparar dos imágenes", Panel::Look, Op::CompareImages),
    t("color-blindness-simulator", "Color blindness", "Daltonismo", Panel::Look, Op::ColorBlind),
    t("image-color-blindness", "See an image with color blindness", "Ver una imagen con daltonismo", Panel::Look, Op::ColorBlind),
    t("browser-mockup", "Browser", "Navegador", Panel::Mockup, Op::Browser),
    t("macos-window-frame", "macOS window", "Ventana de macOS", Panel::Mockup, Op::MacWindow),
    t("windows-window-frame", "Windows window", "Ventana de Windows", Panel::Mockup, Op::WindowsWindow),
    t("phone-mockup", "Phone", "Teléfono", Panel::Mockup, Op::Phone),
    t("laptop-mockup", "Laptop", "Portátil", Panel::Mockup, Op::Laptop),
    t("meme-generator", "Meme", "Meme", Panel::Mockup, Op::Meme),
    t("add-caption", "Caption", "Pie de foto", Panel::Mockup, Op::CaptionBar),
    t("add-text-to-image", "Text on an image", "Texto sobre una imagen", Panel::Mockup, Op::TextOn),
    t("code-to-image", "Code as an image", "Código como imagen", Panel::Mockup, Op::CodeImage),
    t("favicon-generator", "Favicon", "Favicon", Panel::Icons, Op::Favicon),
    t("text-favicon", "Favicon with letters", "Favicon con letras", Panel::Icons, Op::TextFavicon),
    t("image-to-ico", "Image to ICO", "Imagen a ICO", Panel::Icons, Op::ToIco),
    t("app-icon-generator", "App icons", "Iconos de aplicación", Panel::Icons, Op::AppIcons),
    t("gif-maker", "Images to GIF", "Imágenes a GIF", Panel::Icons, Op::GifMaker),
    t("gif-frames", "GIF frames", "Fotogramas de un GIF", Panel::Icons, Op::GifFrames),
    t("heic-to-jpg", "HEIC to JPG", "HEIC a JPG", Panel::Heic, Op::Modern),
    t("avif-to-jpg", "AVIF to JPG", "AVIF a JPG", Panel::Heic, Op::Modern),
    t("avif-to-png", "AVIF to PNG", "AVIF a PNG", Panel::Heic, Op::Modern),
    t("social-image-maker", "Create an image with text", "Crear una imagen con texto", Panel::Posts, Op::SocialImage),
    t("social-image-resizer", "Fit an image to a network", "Ajustar una imagen a una red", Panel::Posts, Op::ResizeFor),
    t("instagram-post-image", "Instagram post", "Publicación de Instagram", Panel::Posts, Op::SocialImage),
    t("instagram-story-image", "Instagram story", "Historia de Instagram", Panel::Posts, Op::SocialImage),
    t("x-post-image", "X post", "Publicación de X", Panel::Posts, Op::SocialImage),
    t("x-header-image", "X header", "Encabezado de X", Panel::Posts, Op::SocialImage),
    t("linkedin-post-image", "LinkedIn post", "Publicación de LinkedIn", Panel::Posts, Op::SocialImage),
    t("linkedin-banner-image", "LinkedIn banner", "Portada de LinkedIn", Panel::Posts, Op::SocialImage),
    t("youtube-thumbnail-image", "YouTube thumbnail", "Miniatura de YouTube", Panel::Posts, Op::SocialImage),
    t("youtube-banner-image", "YouTube banner", "Portada de YouTube", Panel::Posts, Op::SocialImage),
    t("og-image-maker", "Link preview (Open Graph)", "Vista previa de un enlace (Open Graph)", Panel::Posts, Op::SocialImage),
    t("profile-picture-maker", "Profile picture", "Foto de perfil", Panel::Posts, Op::Profile),
    t("background-generator", "Colorful background", "Fondo de colores", Panel::Backgrounds, Op::Background),
    t("mesh-gradient-generator", "Blended colors", "Colores fundidos", Panel::Backgrounds, Op::Mesh),
    t("pattern-generator", "Pattern image", "Imagen con patrón", Panel::Backgrounds, Op::PatternImage),
    t("noise-texture-generator", "Noise texture", "Textura de ruido", Panel::Backgrounds, Op::NoiseImage),
    t("placeholder-image", "Placeholder", "Imagen de relleno", Panel::Backgrounds, Op::Placeholder),
    t("color-tools", "Color picker and converter", "Elegir y convertir un color", Panel::Color, Op::ColorTools),
    t("palette-generator", "Palette", "Paleta", Panel::Color, Op::PaletteMaker),
    t("color-extractor", "Colors of an image", "Colores de una imagen", Panel::Color, Op::ColorExtract),
    t("image-palette", "Palette from an image", "Paleta de una imagen", Panel::Color, Op::ColorExtract),
    t("contrast-checker", "Contrast", "Contraste", Panel::Color, Op::Contrast),
    t("type-scale", "Type scale", "Escala tipográfica", Panel::Color, Op::TypeScale),
    t("font-pairing", "Font pairs", "Parejas de letras", Panel::Color, Op::FontPairs),
    t("font-inspector", "Inside a font", "Una letra por dentro", Panel::Color, Op::FontInspect),
    t("spacing-calculator", "Spacing scale", "Escala de espacios", Panel::Measures, Op::Spacing),
    t("grid-calculator", "Grid columns", "Columnas de una cuadrícula", Panel::Measures, Op::GridCalc),
    t("golden-ratio", "Golden ratio", "Proporción áurea", Panel::Measures, Op::Golden),
    t("clamp-generator", "Size that follows the screen (clamp)", "Tamaño que sigue a la pantalla (clamp)", Panel::Measures, Op::Clamp),
    t("responsive-font-calculator", "Fonts that follow the screen", "Letras que siguen a la pantalla", Panel::Measures, Op::ResponsiveFont),
    t("px-to-rem", "Pixels to rem", "Píxeles a rem", Panel::Measures, Op::PxToRem),
    t("viewport-calculator", "Pixels to vw and vh", "Píxeles a vw y vh", Panel::Measures, Op::Viewport),
    t("gradient-generator", "Gradient", "Degradado", Panel::Css, Op::Gradient),
    t("css-shadow", "Box shadow", "Sombra", Panel::Css, Op::BoxShadow),
    t("border-radius", "CSS rounded corners", "Esquinas redondeadas en CSS", Panel::Css, Op::Radius),
    t("text-shadow-generator", "Text shadow", "Sombra de texto", Panel::Css, Op::TextShadow),
    t("glassmorphism-generator", "CSS glass", "Vidrio en CSS", Panel::Css, Op::Glass),
    t("neumorphism-generator", "Soft relief", "Relieve suave", Panel::Css, Op::Neumorphism),
    t("neo-brutalism-generator", "Neo-brutalism", "Neobrutalismo", Panel::Css, Op::NeoBrutal),
    t("css-button-generator", "CSS button", "Botón en CSS", Panel::Css, Op::CssButton),
    t("css-blob-generator", "CSS blob", "Mancha en CSS", Panel::Css, Op::Blob),
    t("css-noise-generator", "CSS noise", "Ruido en CSS", Panel::Css, Op::CssNoise),
    t("css-pattern-generator", "CSS pattern", "Patrón en CSS", Panel::Css, Op::CssPattern),
    t("svg-optimizer", "Make an SVG smaller", "Reducir un SVG", Panel::Svg, Op::SvgOptimize),
    t("svg-tools", "SVG as code", "SVG como código", Panel::Svg, Op::SvgCode),
    t("svg-inspector", "Inside an SVG", "Un SVG por dentro", Panel::Svg, Op::SvgInspect),
    t("svg-to-png", "SVG to PNG", "SVG a PNG", Panel::Svg, Op::SvgToPng),
    t("audio-inspector", "Inside an audio file", "Un audio por dentro", Panel::Audio, Op::AudioInspect),
    t("audio-waveform", "Picture of the sound (waveform)", "Dibujo del sonido (forma de onda)", Panel::Audio, Op::Waveform),
    t("audio-spectrogram", "Spectrogram", "Espectrograma", Panel::Audio, Op::Spectrogram),
    t("audio-trimmer", "Trim audio", "Cortar audio", Panel::Audio, Op::AudioTrim),
    t("audio-joiner", "Join audio", "Unir audios", Panel::Audio, Op::AudioJoin),
    t("audio-converter", "Convert audio", "Convertir audio", Panel::Audio, Op::AudioConvert),
    t("extract-audio", "Audio of a video", "Audio de un vídeo", Panel::Audio, Op::ExtractAudio),
    t("audio-volume", "Louder or quieter", "Subir o bajar el volumen", Panel::Audio, Op::AudioVolume),
    t("normalize-audio", "Even out the volume", "Igualar el volumen", Panel::Audio, Op::AudioNormalize),
    t("audio-fade", "Fade in and out", "Entrada y salida suaves", Panel::Audio, Op::AudioFade),
    t("audio-tempo", "Speed, same pitch", "Velocidad sin cambiar el tono", Panel::Audio, Op::AudioTempo),
    t("audio-speed", "Speed and pitch", "Velocidad y tono a la vez", Panel::Audio, Op::AudioSpeed),
    t("audio-pitch", "Pitch", "Tono", Panel::Audio, Op::AudioPitch),
    t("reverse-audio", "Reverse audio", "Audio al revés", Panel::Audio, Op::AudioReverse),
    t("remove-silence", "Remove silence", "Quitar silencios", Panel::Audio, Op::AudioSilence),
    t("stereo-to-mono", "Stereo to mono", "Estéreo a mono", Panel::Audio, Op::AudioMono),
    t("video-inspector", "Inside a video", "Un vídeo por dentro", Panel::Video, Op::VideoInspect),
    t("video-trim", "Trim video", "Cortar vídeo", Panel::Video, Op::VideoTrim),
    t("video-crop", "Crop video", "Recortar la imagen de un vídeo", Panel::Video, Op::VideoCrop),
    t("video-compress", "Compress video", "Comprimir vídeo", Panel::Video, Op::VideoCompress),
    t("video-resize", "Resize video", "Cambiar el tamaño de un vídeo", Panel::Video, Op::VideoResize),
    t("video-converter", "Convert video", "Convertir vídeo", Panel::Video, Op::VideoConvert),
    t("video-rotate", "Rotate video", "Girar vídeo", Panel::Video, Op::VideoRotate),
    t("video-speed", "Speed of a video", "Velocidad de un vídeo", Panel::Video, Op::VideoSpeed),
    t("mute-video", "Remove the sound", "Quitar el sonido", Panel::Video, Op::VideoMute),
    t("video-frames", "Frames of a video", "Fotogramas de un vídeo", Panel::Video, Op::VideoFrames),
    t("video-thumbnails", "Sheet of thumbnails", "Hoja de miniaturas", Panel::Video, Op::Thumbnails),
    t("gif-maker-media", "Video to GIF", "Vídeo a GIF", Panel::Video, Op::VideoGif),
    t("video-to-gif", "Piece of a video as GIF", "Trozo de vídeo a GIF", Panel::Video, Op::VideoGif),
    t("screen-recorder", "Record the screen", "Grabar la pantalla", Panel::Record, Op::ScreenRecord),
    t("screen-to-gif", "Screen to GIF", "Pantalla a GIF", Panel::Record, Op::ScreenGif),
    t("screenshot", "Screenshot", "Captura de pantalla", Panel::Record, Op::ScreenShot),
    t("webcam-recorder", "Record the camera", "Grabar la cámara", Panel::Record, Op::WebcamRecord),
    t("webcam-photo", "Photo with the camera", "Foto con la cámara", Panel::Record, Op::WebcamPhoto),
    t("voice-recorder", "Record your voice", "Grabar la voz", Panel::Record, Op::Voice),
    t("html-playground", "Try HTML, CSS and JavaScript", "Probar HTML, CSS y JavaScript", Panel::Play, Op::Playground),
    t("css-playground", "Try CSS", "Probar CSS", Panel::Play, Op::Playground),
    t("javascript-playground", "Try JavaScript", "Probar JavaScript", Panel::Play, Op::Playground),
    t("tone-generator", "Tone", "Tono de prueba", Panel::Sound, Op::Tone),
    t("noise-generator", "White, pink or brown noise", "Ruido blanco, rosa o marrón", Panel::Sound, Op::Noise),
    t("frequency-sweep", "Frequency sweep", "Barrido de frecuencias", Panel::Sound, Op::Sweep),
    t("binaural-beats", "Binaural beats", "Tonos binaurales", Panel::Sound, Op::Binaural),
    t("dtmf-generator", "Phone keys (DTMF)", "Teclas de teléfono (DTMF)", Panel::Sound, Op::Dtmf),
    t("metronome", "Metronome", "Metrónomo", Panel::Sound, Op::Metronome),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalogue() {
        assert_eq!(TOOLS.len(), 553);
        assert_eq!(TOOLS.iter().map(|tool| tool.id).collect::<HashSet<_>>().len(), 553);
        for tool in TOOLS {
            assert_eq!(tool.op.panel(), tool.panel, "{}", tool.id);
        }
    }

    #[test]
    fn search_in_both_languages() {
        let first = |query| search(query).first().map(|tool| tool.id);
        assert_eq!(first("paginas borrar"), Some("pdf-delete-pages"));
        assert_eq!(first("MERGE"), Some("pdf-merge"));
        assert_eq!(first("jpg png"), Some("jpg-to-png"));
        assert_eq!(first("nada de esto"), None);
        // Por el panel o la categoría, pero después de las que lo llevan en el nombre.
        assert!(search("iconos y gif").iter().any(|tool| tool.id == "favicon-generator"));
        assert!(search("gif").first().is_some_and(|tool| tool.english.contains("GIF")));
        assert_eq!(Panel::Icons.path(), "Images › Icons and GIF");
        // Una fila por herramienta, aunque coincidan varias formas de llamarla.
        let ops: Vec<Op> = search("contador").iter().map(|tool| tool.op).collect();
        assert_eq!(ops.len(), ops.iter().collect::<HashSet<_>>().len());
    }

    /// Las que cambiaron de sitio están donde se buscan, y cada grupo tiene herramientas.
    #[test]
    fn groups() {
        assert_eq!(count(), 476);
        assert_eq!(Op::Lorem.panel(), Panel::Random);
        assert_eq!(Op::Keyboard.panel().path(), "Files and computer › This computer");
        assert_eq!(Op::Roi.panel(), Panel::Marketing);
        assert_eq!(Op::PxToRem.panel(), Panel::Measures);
        assert_eq!(of(Panel::Pdf)[0].op, Op::PdfOrganize);
        assert_eq!(name(Op::VideoGif), tr("Video to GIF", "Vídeo a GIF"));
        assert!(Op::PdfOrganize.opens_pdf() && !Op::Lorem.on_demand());
        assert!(Op::ImageBase64.kind() == Kind::Picture);
        for row in Panel::ALL {
            assert!(!of(row.0).is_empty(), "{}", row.4);
        }
    }

    #[test]
    fn presets() {
        let open = |id| {
            let mut o = Options::default();
            TOOLS.iter().find(|tool| tool.id == id).unwrap().preset(&mut o);
            (o.format, o.resize)
        };
        assert_eq!(open("png-to-webp"), (Format::WebP, Resize::No));
        assert_eq!(open("image-compress"), (Format::Same, Resize::No));
        assert_eq!(open("batch-resize"), (Format::Same, Resize::Fit(1920, 1920)));
    }
}
