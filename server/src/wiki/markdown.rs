//! Wiki texts are Markdown written by the owner. They become HTML on the server; raw HTML
//! in them is shown as text, and links may not run scripts, so a text can never inject
//! anything into the page (docs/015).

use pulldown_cmark::{html, CowStr, Event, Options, Parser, Tag};

/// The text without its first `# heading` (the page shows the detail's title) as HTML.
pub fn to_html(text: &str) -> String {
    let body = match text.split_once('\n') {
        Some((first, rest)) if first.starts_with("# ") => rest,
        None if text.starts_with("# ") => "",
        _ => text,
    };
    whole_to_html(body)
}

/// The whole text as HTML, made safe the same way; a text people wrote (docs/089).
pub fn whole_to_html(body: &str) -> String {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let events = Parser::new_ext(body, options).map(|e| match e {
        Event::Html(raw) | Event::InlineHtml(raw) => Event::Text(raw),
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Link {
            link_type,
            dest_url: safe_url(dest_url),
            title,
            id,
        }),
        Event::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Image {
            link_type,
            dest_url: safe_url(dest_url),
            title,
            id,
        }),
        other => other,
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
}

/// Links to web pages, mail and the site itself; anything that could run is dropped.
fn safe_url(url: CowStr) -> CowStr {
    let scheme = url
        .split_once(':')
        .map(|(s, _)| s.trim().to_ascii_lowercase());
    match scheme.as_deref() {
        None | Some("http") | Some("https") | Some("mailto") => url,
        // A colon after a path or query is not a scheme: `/wiki/core.text?x=a:b`.
        Some(s) if s.contains(['/', '?', '#']) => url,
        _ => CowStr::Borrowed("#"),
    }
}

#[cfg(test)]
mod tests {
    use super::to_html;

    #[test]
    fn raw_html_is_text() {
        let html = to_html("# T\n\nHi <script>alert(1)</script> <b>x</b>\n\n<div>block</div>\n");
        assert!(!html.contains("<script"), "{html}");
        assert!(!html.contains("<b>") && !html.contains("<div>"), "{html}");
        assert!(html.contains("&lt;script&gt;"), "{html}");
    }

    #[test]
    fn scripts_in_links_are_dropped() {
        for bad in [
            "javascript:alert(1)",
            " JavaScript:x",
            "data:text/html,x",
            "vbscript:x",
        ] {
            let html = to_html(&format!("[a]({bad}) ![i]({bad})"));
            assert!(
                !html.to_lowercase().contains("script:") && !html.contains("data:"),
                "{html}"
            );
        }
        let html = to_html("[w](/wiki/core.text) [s](https://example.com/a:b)");
        assert!(html.contains("href=\"/wiki/core.text\""), "{html}");
        assert!(html.contains("href=\"https://example.com/a:b\""), "{html}");
    }

    #[test]
    fn the_heading_is_left_to_the_page() {
        assert_eq!(to_html("# Title\n\nText"), "<p>Text</p>\n");
        assert_eq!(to_html("Text"), "<p>Text</p>\n");
    }
}
