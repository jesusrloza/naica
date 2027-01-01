//! Documentos que pasan a PDF otros programas, si están instalados: LibreOffice, LaTeX y un navegador.
use crate::forms::Answer;
use crate::lang::tr;
use crate::media::{collect, command};
use crate::render::Paper;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub const LETTERS: &[&str] = &["docx", "doc", "odt", "rtf"];
pub const SLIDES: &[&str] = &["pptx", "ppt", "odp"];
pub const SHEETS: &[&str] = &["xlsx", "xls", "ods"];

/// Para dejar de esperar a LaTeX, que la primera vez puede tardar minutos.
pub static STOP: AtomicBool = AtomicBool::new(false);

/// Páginas que se enseñan del resultado.
const SHOWN: usize = 10;

const MAIN: &str = "main.tex";

/// Los documentos de Office pueden llevar programas dentro y pedir imágenes de internet: aquí, ni lo uno ni lo otro.
const SAFE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<oor:items xmlns:oor="http://openoffice.org/2001/registry" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="DisableMacrosExecution" oor:op="fuse"><value>true</value></prop></item>
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="BlockUntrustedRefererLinks" oor:op="fuse"><value>true</value></prop></item>
</oor:items>
"#;

/// El primero de esos programas que esté instalado.
fn find(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    // Sus instaladores de Windows y macOS no lo añaden al PATH.
    let usual = [
        "/Applications/LibreOffice.app/Contents/MacOS",
        r"C:\Program Files\LibreOffice\program",
        "/Library/TeX/texbin",
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/Applications/Google Chrome.app/Contents/MacOS",
        "/Applications/Microsoft Edge.app/Contents/MacOS",
        r"C:\Program Files\Google\Chrome\Application",
        r"C:\Program Files (x86)\Microsoft\Edge\Application",
    ];
    let folders: Vec<PathBuf> = std::env::split_paths(&path).chain(usual.map(PathBuf::from)).collect();
    let file = |name: &&str| {
        let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        folders.iter().map(|folder| folder.join(&name)).find(|path| path.is_absolute() && path.is_file())
    };
    names.iter().find_map(file)
}

/// Una carpeta temporal que solo puede leer quien usa naica, y que se borra al terminar.
struct Desk(PathBuf);

impl Desk {
    fn new() -> Result<Desk, String> {
        let unique = uuid::Uuid::new_v4();
        let path = std::env::temp_dir().join(format!("naica-{unique}"));
        #[allow(unused_mut)]
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&path).map_err(|e| e.to_string())?;
        Ok(Desk(path))
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Un documento, una presentación o una hoja de cálculo, en PDF.
pub fn convert(input: &Path, stop: &AtomicBool) -> Result<Vec<u8>, String> {
    let program = find(&["soffice", "libreoffice"]).ok_or_else(|| {
        tr("This needs LibreOffice, and it is not installed", "Para esto hace falta LibreOffice, y no está instalado")
    })?;
    let desk = Desk::new()?;
    // Con una copia no estorba tenerlo abierto en otro programa, ni quedan archivos de bloqueo junto al original.
    let extension = input.extension().and_then(OsStr::to_str).unwrap_or("docx").to_lowercase();
    let copy = desk.0.join(format!("document.{extension}"));
    fs::copy(input, &copy).map_err(|e| e.to_string())?;
    // Un perfil propio: con el de siempre no haría nada si LibreOffice ya está abierto.
    let profile = desk.0.join("profile");
    fs::create_dir_all(profile.join("user")).map_err(|e| e.to_string())?;
    fs::write(profile.join("user/registrymodifications.xcu"), SAFE).map_err(|e| e.to_string())?;
    let profile = url::Url::from_file_path(&profile).map_err(|()| "URL")?;
    let mut office = command(&program);
    office.arg(format!("-env:UserInstallation={profile}")).args(["--headless", "--norestore", "--convert-to", "pdf", "--outdir"]);
    let (_, _, errors) = collect(office.arg(&desk.0).arg(&copy).current_dir(&desk.0), stop, None)?;
    // Aunque falle, termina como si todo hubiera ido bien.
    fs::read(desk.0.join("document.pdf")).map_err(|_| {
        let detail = errors.lines().rfind(|line| line.starts_with("Error")).unwrap_or_default();
        format!("{} {detail}", tr("LibreOffice could not open it", "LibreOffice no ha podido abrirlo")).trim_end().into()
    })
}

/// Los que saben imprimir sin abrir ninguna ventana; Firefox no sabe.
// shortcut: un Chromium instalado como snap no puede leer la carpeta temporal; por eso va el último.
const BROWSERS: &[&str] = &[
    "google-chrome",
    "google-chrome-stable",
    "chrome",
    "Google Chrome",
    "microsoft-edge",
    "msedge",
    "Microsoft Edge",
    "brave-browser",
    "chromium",
    "chromium-browser",
];

/// Una página web guardada, en PDF, como la imprimiría el navegador pero sin conexión.
pub fn print(input: &Path, stop: &AtomicBool) -> Result<Vec<u8>, String> {
    let program = find(BROWSERS).ok_or_else(|| {
        tr(
            "This needs Chrome, Chromium, Edge or Brave, and none is installed",
            "Para esto hace falta Chrome, Chromium, Edge o Brave, y no hay ninguno instalado",
        )
    })?;
    let desk = Desk::new()?;
    // La original, y no una copia: sus imágenes y estilos suelen estar al lado.
    let page = url::Url::from_file_path(std::path::absolute(input).map_err(|e| e.to_string())?).map_err(|()| "URL")?;
    let (profile, made) = (desk.0.join("profile"), desk.0.join("page.pdf"));
    let mut browser = command(&program);
    browser.args(["--headless", "--disable-gpu", "--no-first-run", "--no-default-browser-check", "--disable-extensions"]);
    // Todo pasa por un intermediario que no existe: una página ajena no puede avisar a nadie de que se ha abierto.
    browser.args(["--disable-sync", "--disable-background-networking", "--proxy-server=socks5://127.0.0.1:9"]);
    browser.args(["--proxy-bypass-list=<-loopback>", "--no-pdf-header-footer"]);
    browser.arg(format!("--user-data-dir={}", profile.display())).arg(format!("--print-to-pdf={}", made.display()));
    let (_, _, errors) = collect(browser.arg(page.as_str()), stop, None)?;
    fs::read(&made).map_err(|_| {
        let detail = errors.lines().last().unwrap_or_default();
        format!("{} {detail}", tr("The browser could not print it", "El navegador no ha podido imprimirla")).trim_end().into()
    })
}

/// Un documento de LaTeX, en PDF y dibujado.
pub fn latex(source: &str) -> Result<Answer, String> {
    if source.trim().is_empty() {
        return Err(tr("Write the document, or drop a .tex file", "Escribe el documento, o suelta un archivo .tex").into());
    }
    // `fontspec` usa las letras del sistema, y pdflatex no puede.
    let modern = source.contains("fontspec") || source.contains("unicode-math");
    let names = if modern { ["tectonic", "xelatex", "lualatex"] } else { ["tectonic", "pdflatex", "xelatex"] };
    let program = find(&names).ok_or_else(|| {
        tr(
            "This needs LaTeX, and it is not installed: tectonic, or TeX Live",
            "Para esto hace falta LaTeX, y no está instalado: tectonic, o TeX Live",
        )
    })?;
    let desk = Desk::new()?;
    fs::write(desk.0.join(MAIN), source).map_err(|e| e.to_string())?;
    let tectonic = program.file_stem().is_some_and(|name| name == "tectonic");
    // Las referencias y el índice salen bien a la segunda; tectonic ya repite lo que haga falta.
    for _ in 0..if tectonic { 1 } else { 2 } {
        let mut run = command(&program);
        // Un documento ajeno no debe poder ejecutar programas ni, con TeX Live, leer otros archivos.
        if tectonic {
            run.args(["--untrusted", "--outdir", "."]);
        } else {
            run.args(["-no-shell-escape", "-interaction=nonstopmode", "-halt-on-error", "-file-line-error"]);
            run.env("openin_any", "p").env("openout_any", "p");
        }
        let (ok, out, errors) = collect(run.arg(MAIN).current_dir(&desk.0), &STOP, None)?;
        if !ok {
            return Err(faults(&(String::from_utf8_lossy(&out).into_owned() + "\n" + &errors)));
        }
    }
    let nothing = |_| tr("Nothing came out", "No ha salido nada").to_owned();
    let bytes = Arc::new(fs::read(desk.0.join("main.pdf")).map_err(nothing)?);
    let paper = Paper::open(bytes.clone())?;
    let pages = (0..paper.len().min(SHOWN)).map(|page| paper.fit(page, 1400.0)).collect::<Result<_, _>>()?;
    Ok(Answer::Pdf { bytes, pages, total: paper.len() })
}

/// De todo lo que cuenta LaTeX, qué está mal y en qué línea.
fn faults(log: &str) -> String {
    let mut found: Vec<String> = Vec::new();
    for line in log.lines() {
        let Some((_, rest)) = line.split_once("main.tex:") else { continue };
        let Some((number, what)) = rest.split_once(':') else { continue };
        if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) && !line.starts_with("warning") {
            let fault = format!("{} {number}: {}", tr("Line", "Línea"), what.trim());
            if !found.contains(&fault) {
                found.push(fault);
            }
        }
    }
    if found.is_empty() {
        let useful = |line: &&str| line.starts_with('!') || line.starts_with("error");
        found = log.lines().filter(useful).take(5).map(Into::into).collect();
    }
    if found.is_empty() { log.trim().lines().last().unwrap_or("LaTeX").into() } else { found.join("\n") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_say_the_line() {
        let tectonic = "note: Running TeX ...\nwarning: main.tex:2: algo\nerror: main.tex:3: Undefined control sequence\nerror: halted on potentially-recoverable error as specified";
        assert_eq!(faults(tectonic), "Line 3: Undefined control sequence");
        let live = "This is pdfTeX\n(./main.tex\n./main.tex:7: LaTeX Error: File `x.sty' not found.\n\nl.7 \\usepackage\n./main.tex:7: LaTeX Error: File `x.sty' not found.";
        assert_eq!(faults(live), "Line 7: LaTeX Error: File `x.sty' not found.");
        assert_eq!(faults("! Emergency stop.\nfin"), "! Emergency stop.");
        assert_eq!(faults("\nno network\n"), "no network");
    }

    #[test]
    #[ignore = "necesita LaTeX instalado"]
    fn latex_becomes_a_pdf() {
        let Answer::Pdf { bytes, pages, total } = latex(&crate::forms::defaults(crate::tools::Op::Latex)[0]).unwrap() else {
            panic!()
        };
        assert!(bytes.starts_with(b"%PDF") && pages.len() == total && total == 1);
        let wrong = latex("\\documentclass{article}\n\\begin{document}\nHola \\nada\n\\end{document}").err().unwrap();
        assert!(wrong.contains(" 3: Undefined control sequence"), "{wrong}");
        // Un documento no puede ejecutar programas.
        let outside = "\\documentclass{article}\n\\begin{document}\n\\immediate\\write18{touch escapado}x\n\\end{document}";
        assert!(latex(outside).is_ok_and(|_| !Path::new("escapado").exists()));
    }

    #[test]
    #[ignore = "necesita Chrome instalado"]
    fn a_page_becomes_a_pdf_without_the_network() {
        let desk = Desk::new().unwrap();
        // Un servidor de verdad en este equipo: si alguien llama, es que la red no estaba cortada.
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let address = server.local_addr().unwrap();
        fs::write(desk.0.join("a.css"), "p { page-break-before: always }").unwrap();
        let input = desk.0.join("página #1.html");
        let html = format!(
            "<meta charset=utf-8><link rel=stylesheet href=a.css>Hola ñ<img src='http://{address}/x.png'><p>Dos<script>document.write('listo')</script>"
        );
        fs::write(&input, html).unwrap();
        let paper = Paper::open(Arc::new(print(&input, &AtomicBool::new(false)).unwrap())).unwrap();
        assert!(paper.len() == 2 && paper.text(0).contains("Hola ñ") && paper.text(1).contains("listo"));
        assert!(server.accept().is_err());
        assert!(print(&input, &AtomicBool::new(true)).is_err());
    }

    #[test]
    #[ignore = "necesita LibreOffice instalado"]
    fn office_becomes_a_pdf() {
        let desk = Desk::new().unwrap();
        let input = desk.0.join("-nota con ñ.rtf");
        fs::write(&input, r"{\rtf1\ansi Hola naica\par}").unwrap();
        let pdf = convert(&input, &AtomicBool::new(false)).unwrap();
        assert!(Paper::open(Arc::new(pdf)).unwrap().text(0).contains("Hola naica"));
        assert_eq!(fs::read_dir(&desk.0).unwrap().count(), 1);
        fs::write(&input, b"").unwrap();
        let stopped = AtomicBool::new(true);
        assert!(convert(&input, &stopped).is_err());
    }
}
