//! De SVG a imagen y a PDF. Todo lo que naica dibuja para guardar pasa por aquí.
use crate::lang::tr;
use image::{ImageFormat, RgbaImage};
use krilla::geom::Size;
use krilla::page::PageSettings;
use krilla_svg::{SurfaceExt, SvgSettings};
use resvg::usvg::{self, fontdb};
use resvg::{tiny_skia, usvg::Transform};
use std::io::Cursor;
use std::sync::{Arc, OnceLock};

const FONT: &[u8] = include_bytes!("../assets/AtkinsonHyperlegibleNext.ttf");

fn face() -> &'static ttf_parser::Face<'static> {
    static FACE: OnceLock<ttf_parser::Face> = OnceLock::new();
    FACE.get_or_init(|| ttf_parser::Face::parse(FONT, 0).expect("la letra va en el ejecutable"))
}

/// Ancho de un texto escrito a un tamaño.
pub fn width(text: &str, size: f32) -> f32 {
    let face = face();
    // Lo que no tiene la letra se escribe con otra: un cuadrado entero no se queda corto.
    let em = face.units_per_em();
    let one = |c| face.glyph_index(c).and_then(|glyph| face.glyph_hor_advance(glyph)).unwrap_or(em);
    text.chars().map(|c| f32::from(one(c))).sum::<f32>() * size / f32::from(em)
}

fn tree(svg: &str) -> Result<usvg::Tree, String> {
    static OWN: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    static SYSTEM: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    let own = || {
        let mut fonts = fontdb::Database::new();
        fonts.load_font_data(FONT.to_vec());
        // La de ancho fijo, para el código.
        fonts.load_font_data(epaint_default_fonts::HACK_REGULAR.to_vec());
        fonts
    };
    // Chino, árabe o emojis: solo entonces se buscan las letras del sistema, que tarda.
    let fonts = if svg.chars().all(|c| c.is_control() || face().glyph_index(c).is_some()) {
        OWN.get_or_init(|| Arc::new(own()))
    } else {
        SYSTEM.get_or_init(|| {
            let mut fonts = own();
            fonts.load_system_fonts();
            Arc::new(fonts)
        })
    };
    let mut options =
        usvg::Options { fontdb: fonts.clone(), font_family: "Atkinson Hyperlegible Next".into(), ..Default::default() };
    // Un SVG ajeno no lee archivos de este equipo; las imágenes que lleva dentro sí se ven.
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    usvg::Tree::from_str(svg, &options).map_err(|e| e.to_string())
}

/// Con ese ancho en píxeles.
pub fn to_width(svg: &str, pixels: u32) -> Result<RgbaImage, String> {
    let tree = tree(svg)?;
    paint(&tree, pixels as f32 / tree.size().width())
}

/// A la medida que dice el SVG.
pub fn exact(svg: &str) -> Result<RgbaImage, String> {
    paint(&tree(svg)?, 1.0)
}

/// Ancho y alto.
pub fn size(svg: &str) -> Result<(f32, f32), String> {
    let size = tree(svg)?.size();
    Ok((size.width(), size.height()))
}

/// Siempre a 400 puntos, para comparar cómo se ven dos dibujos.
pub fn check(svg: &str) -> Result<RgbaImage, String> {
    let tree = tree(svg)?;
    paint(&tree, 400.0 / tree.size().width().max(tree.size().height()))
}

/// Para guardar: aumentada un número entero de veces hasta llegar a `least` puntos de ancho.
pub fn enlarged(svg: &str, least: f32) -> Result<RgbaImage, String> {
    let tree = tree(svg)?;
    paint(&tree, (least / tree.size().width()).ceil().max(1.0))
}

pub fn png(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

fn paint(tree: &usvg::Tree, scale: f32) -> Result<RgbaImage, String> {
    let size = tree.size();
    let (width, height) = ((size.width() * scale - 0.01).ceil() as u32, (size.height() * scale - 0.01).ceil() as u32);
    if u64::from(width) * u64::from(height) > 268_000_000 {
        return Err(tr("Too large", "Demasiado grande").into());
    }
    let mut pixels = tiny_skia::Pixmap::new(width, height).ok_or_else(|| tr("Too large", "Demasiado grande"))?;
    resvg::render(tree, Transform::from_scale(scale, scale), &mut pixels.as_mut());
    let bytes = pixels.pixels().iter().flat_map(|pixel| {
        let color = pixel.demultiply();
        [color.red(), color.green(), color.blue(), color.alpha()]
    });
    RgbaImage::from_raw(width, height, bytes.collect()).ok_or_else(|| "RGBA".into())
}

/// Cada SVG es una página, medida en puntos. El texto se puede seleccionar.
pub fn pdf(pages: &[String]) -> Result<Vec<u8>, String> {
    let mut document = krilla::Document::new();
    for svg in pages {
        let tree = tree(svg)?;
        let size = Size::from_wh(tree.size().width(), tree.size().height()).ok_or("PDF")?;
        let mut page = document.start_page_with(PageSettings::from_wh(size.width(), size.height()).ok_or("PDF")?);
        let mut surface = page.surface();
        surface.draw_svg(&tree, size, SvgSettings::default()).ok_or("PDF")?;
        surface.finish();
        page.finish();
    }
    document.finish().map_err(|e| format!("PDF: {e:?}"))
}

/// Texto dentro de un SVG. Los caracteres de control no se admiten en XML ni escritos con su código.
pub fn escape(text: &str) -> String {
    html_escape::encode_safe(&text.chars().filter(|c| !c.is_control()).collect::<String>()).into_owned()
}
