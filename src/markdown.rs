//! Markdown: a HTML y desde HTML, índice, enlaces y formato. La vista previa la dibuja la ventana.
use crate::lang::tr;
use crate::tools::Op;
use pulldown_cmark::{CowStr, Event, Options as Extensions, Parser, Tag, TagEnd, html};

pub fn extensions() -> Extensions {
    Extensions::ENABLE_TABLES | Extensions::ENABLE_FOOTNOTES | Extensions::ENABLE_STRIKETHROUGH | Extensions::ENABLE_TASKLISTS
}

pub fn run(op: Op, text: &str) -> Result<String, String> {
    Ok(match op {
        Op::MarkdownPreview => text.into(),
        Op::MarkdownToHtml => to_html(text),
        Op::HtmlToMarkdown => {
            // Lo que hay dentro de estas no es texto para leer.
            let converter =
                htmd::HtmlToMarkdown::builder().skip_tags(vec!["script", "style", "head", "noscript", "template"]).build();
            converter.convert(text).map_err(|e| e.to_string())?
        }
        Op::MarkdownToc => toc(text),
        Op::MarkdownLinks => links(text),
        Op::MarkdownFormat => {
            let mut out = String::new();
            pulldown_cmark_to_cmark::cmark(Parser::new_ext(text, extensions()), &mut out, extensions())
                .map_err(|e| e.to_string())?;
            out
        }
        _ => unreachable!("no es de Markdown"),
    })
}

/// Una dirección que al pulsarla ejecutaría código.
fn unsafe_link(url: &str) -> bool {
    let clean: String = url.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect::<String>().to_lowercase();
    ["javascript:", "vbscript:", "data:"].iter().any(|scheme| clean.starts_with(scheme)) && !clean.starts_with("data:image/")
}

/// El HTML escrito dentro del Markdown se muestra como texto: el resultado se puede publicar sin que ejecute nada.
fn to_html(text: &str) -> String {
    let events = Parser::new_ext(text, extensions()).map(|event| match event {
        Event::Html(code) | Event::InlineHtml(code) => Event::Text(code),
        Event::Start(Tag::Link { link_type, dest_url, title, id }) if unsafe_link(&dest_url) => {
            drop(dest_url);
            Event::Start(Tag::Link { link_type, dest_url: "#".into(), title, id })
        }
        Event::Start(Tag::Image { link_type, dest_url, title, id }) if unsafe_link(&dest_url) => {
            drop(dest_url);
            Event::Start(Tag::Image { link_type, dest_url: CowStr::from(""), title, id })
        }
        other => other,
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
}

fn toc(text: &str) -> String {
    let (mut headings, mut current): (Vec<(usize, String)>, _) = (Vec::new(), None);
    for event in Parser::new_ext(text, extensions()) {
        match event {
            Event::Start(Tag::Heading { level, .. }) => current = Some((level as usize, String::new())),
            Event::End(TagEnd::Heading(_)) => headings.extend(current.take()),
            Event::Text(part) | Event::Code(part) => {
                if let Some((_, title)) = &mut current {
                    title.push_str(&part);
                }
            }
            _ => {}
        }
    }
    let Some(top) = headings.iter().map(|heading| heading.0).min() else {
        return tr("No headings", "No hay títulos").into();
    };
    let mut used = std::collections::HashMap::new();
    let line = |(level, title): &(usize, String)| {
        // Como los hace GitHub: los repetidos llevan un número.
        let kept =
            title.to_lowercase().chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')).collect::<String>();
        let anchor = kept.replace(' ', "-");
        let n = used.entry(anchor.clone()).and_modify(|n| *n += 1).or_insert(0);
        let anchor = if *n == 0 { anchor } else { format!("{anchor}-{n}") };
        format!("{}- [{title}](#{anchor})", "  ".repeat(level - top))
    };
    headings.iter().map(line).collect::<Vec<_>>().join("\n")
}

fn links(text: &str) -> String {
    let (mut out, mut open): (Vec<String>, Vec<(&str, String, String)>) = (Vec::new(), Vec::new());
    for event in Parser::new_ext(text, extensions()) {
        match event {
            Event::Start(Tag::Link { dest_url, .. }) => open.push((tr("link", "enlace"), dest_url.to_string(), String::new())),
            Event::Start(Tag::Image { dest_url, .. }) => open.push((tr("image", "imagen"), dest_url.to_string(), String::new())),
            Event::End(TagEnd::Link | TagEnd::Image) => {
                if let Some((kind, url, title)) = open.pop() {
                    out.push(format!("{kind}\t{url}\t{title}"));
                }
            }
            Event::Text(part) | Event::Code(part) => open.iter_mut().for_each(|link| link.2.push_str(&part)),
            _ => {}
        }
    }
    if out.is_empty() { tr("No links", "No hay enlaces").into() } else { out.join("\n") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_is_safe() {
        let html =
            run(Op::MarkdownToHtml, "**a** <script>x</script> [b](java\tscript:x) [c](JavaScript:x) [d](https://d.com)").unwrap();
        assert!(html.contains("<strong>a</strong>") && html.contains(r#"href="https://d.com""#), "{html}");
        assert!(!html.contains("<script") && !html.to_lowercase().contains("href=\"java"), "{html}");
    }

    #[test]
    fn from_html() {
        let text =
            run(Op::HtmlToMarkdown, "<h1>A</h1><p>b <strong>c</strong></p><script>malo()</script><ul><li>d</li></ul>").unwrap();
        assert!(text.contains("# A") && text.contains("b **c**") && !text.contains("malo"), "{text}");
    }

    #[test]
    fn index_and_links() {
        let text = "## Uno `dos`\n### ¿Qué?\n## Uno dos\n```\n# no\n```\n[x](https://x.com) ![y](y.png)";
        assert_eq!(run(Op::MarkdownToc, text).unwrap(), "- [Uno dos](#uno-dos)\n  - [¿Qué?](#qué)\n- [Uno dos](#uno-dos-1)");
        assert_eq!(run(Op::MarkdownLinks, text).unwrap(), "link\thttps://x.com\tx\nimage\ty.png\ty");
    }

    #[test]
    fn format_keeps_the_meaning() {
        let text = "Título\n===\n* a\n* b\n\n|x|y|\n|-|-|\n|1|2|\n";
        let out = run(Op::MarkdownFormat, text).unwrap();
        assert!(out.starts_with("# Título"), "{out}");
        assert_eq!(to_html(text), to_html(&out));
    }
}
