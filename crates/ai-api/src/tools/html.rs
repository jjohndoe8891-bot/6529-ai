//! A web page's HTML as plain text for a model: its title, its words, a
//! line for each block, and each link as `[text](address)` so the model can
//! ask for the next page.
//!
//! It is a reader, not a browser: it runs no script and loads nothing, and
//! a page that builds its text with JavaScript gives little or nothing.
//! The text inside `script`, `style`, `template`, `svg` and the like is
//! dropped, and so are comments and the head, the title aside.

/// Elements whose content is never text for the reader.
const SKIPPED: [&str; 11] =
    ["script", "style", "noscript", "template", "svg", "math", "iframe", "object", "canvas", "select", "head"];

/// Elements whose start tag may stand in the head. Any other one ends a
/// head left open.
const IN_HEAD: [&str; 13] = [
    "html", "head", "title", "meta", "link", "base", "basefont", "bgsound", "style", "script", "noscript", "noframes",
    "template",
];

/// Elements that start and end a line of their own.
const BLOCKS: [&str; 34] = [
    "p",
    "div",
    "br",
    "hr",
    "li",
    "ul",
    "ol",
    "dl",
    "dt",
    "dd",
    "tr",
    "table",
    "thead",
    "tbody",
    "section",
    "article",
    "header",
    "footer",
    "nav",
    "main",
    "aside",
    "blockquote",
    "pre",
    "form",
    "figure",
    "figcaption",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "address",
    "details",
];

/// What the reader made of a page.
#[derive(Debug, PartialEq, Eq)]
pub struct PageText {
    pub title: Option<String>,
    pub text: String,
}

/// The text of `html`. `base` resolves relative links; links that resolve
/// to anything but http or https stay as their text alone.
pub fn to_text(html: &str, base: Option<&reqwest::Url>) -> PageText {
    let mut r = Reader { out: String::new(), skip: Vec::new(), pre: 0, title: None, in_title: false, link: None };
    let bytes = html.as_bytes();
    let mut i = 0;
    let mut text_from = 0;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &html[i..];
        let tag_like = rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!' || c == '?');
        if !tag_like {
            i += 1;
            continue;
        }
        r.text(&html[text_from..i]);
        if rest.starts_with("<!--") {
            i += rest.find("-->").map_or(rest.len(), |e| e + 3);
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            i += rest.find('>').map_or(rest.len(), |e| e + 1);
        } else {
            let Some(end) = tag_end(rest) else {
                // The page ends inside this tag, so there is no tag here.
                text_from = html.len();
                break;
            };
            r.tag(&rest[1..end - 1], base);
            i += end;
            // A skipped element's content runs to its own end tag, whatever
            // it holds: a script's "<" and ">" are not tags.
            if let Some(name) = r.skip.last().cloned() {
                if name != "head" {
                    i += find_close(&html[i..], &name);
                }
            }
        }
        text_from = i;
    }
    r.text(&html[text_from.min(html.len())..]);
    PageText { title: r.title.map(|t| collapse(&decode(&t))).filter(|t| !t.is_empty()), text: tidy(&r.out) }
}

/// Where `</name` first starts in `s`, in any case, or the end of `s`.
fn find_close(s: &str, name: &str) -> usize {
    let b = s.as_bytes();
    let n = name.as_bytes();
    let mut from = 0;
    while let Some(at) = s[from..].find("</") {
        let start = from + at;
        let after = &b[start + 2..];
        if after.len() >= n.len() && after[..n.len()].eq_ignore_ascii_case(n) {
            return start;
        }
        from = start + 2;
    }
    s.len()
}

/// Where the tag at the start of `s` ends, after its `>`, skipping a `>`
/// inside a quoted attribute. A quote opens a value only right after the
/// `=`, as in [`attr`]: any other one is a character like the rest.
fn tag_end(s: &str) -> Option<usize> {
    enum At {
        Names,
        Equals,
        Unquoted,
        Quoted(u8),
    }
    let mut at = At::Names;
    for (i, &b) in s.as_bytes().iter().enumerate().skip(1) {
        at = match (at, b) {
            (At::Quoted(q), b) if b == q => At::Names,
            (At::Quoted(q), _) => At::Quoted(q),
            (_, b'>') => return Some(i + 1),
            (At::Equals, b'"' | b'\'') => At::Quoted(b),
            (At::Equals, b) if b.is_ascii_whitespace() => At::Equals,
            (At::Names, b'=') => At::Equals,
            (At::Unquoted, b) if b.is_ascii_whitespace() => At::Names,
            (At::Names, _) => At::Names,
            (At::Equals | At::Unquoted, _) => At::Unquoted,
        };
    }
    None
}

struct Reader {
    out: String,
    /// The skipped elements open now, innermost last.
    skip: Vec<String>,
    /// How many `pre` elements are open: inside one, spaces and line
    /// breaks stay.
    pre: usize,
    title: Option<String>,
    in_title: bool,
    /// The address of the link open now, and where its text starts.
    link: Option<(String, usize)>,
}

impl Reader {
    fn text(&mut self, raw: &str) {
        if raw.is_empty() {
            return;
        }
        if self.in_title {
            self.title.get_or_insert_with(String::new).push_str(raw);
            return;
        }
        if self.in_head() && !raw.trim().is_empty() {
            self.skip.retain(|n| n != "head");
        }
        if !self.skip.is_empty() {
            return;
        }
        let text = decode(raw);
        if self.pre > 0 {
            self.out.push_str(&text);
        } else {
            for c in text.chars() {
                if c.is_whitespace() {
                    if !self.out.ends_with([' ', '\n']) && !self.out.is_empty() {
                        self.out.push(' ');
                    }
                } else {
                    self.out.push(c);
                }
            }
        }
    }

    fn tag(&mut self, inner: &str, base: Option<&reqwest::Url>) {
        let closing = inner.starts_with('/');
        let inner = inner.trim_start_matches('/');
        let name_end = inner.find(|c: char| c.is_whitespace() || c == '/' || c == '>').unwrap_or(inner.len());
        let name = inner[..name_end].to_ascii_lowercase();
        let attrs = &inner[name_end..];
        if self.in_head() && !closing && !IN_HEAD.contains(&name.as_str()) {
            // A page may leave out </head>, and <body> too.
            self.skip.retain(|n| n != "head");
        }
        if name == "title" {
            self.in_title = !closing && self.title.is_none();
            return;
        }
        if SKIPPED.contains(&name.as_str()) {
            if closing {
                if let Some(at) = self.skip.iter().rposition(|n| *n == name) {
                    self.skip.truncate(at);
                }
            } else if !inner.trim_end().ends_with('/') {
                self.skip.push(name);
            }
            return;
        }
        if !self.skip.is_empty() {
            return;
        }
        match name.as_str() {
            "pre" if closing => self.pre = self.pre.saturating_sub(1),
            "pre" => self.pre += 1,
            "a" if closing => self.end_link(),
            "a" => {
                self.end_link();
                let href = attr(attrs, "href").and_then(|h| resolve(&h, base));
                if let Some(h) = href {
                    self.link = Some((h, self.out.len()));
                }
            }
            "img" if !closing => {
                if let Some(alt) = attr(attrs, "alt").map(|a| collapse(&a)).filter(|a| !a.is_empty()) {
                    self.text(&format!(" [image: {alt}] "));
                }
            }
            "td" | "th" if !closing => self.text(" "),
            _ => {}
        }
        if BLOCKS.contains(&name.as_str()) {
            self.line();
            if !closing {
                match name.as_str() {
                    "li" => self.out.push_str("- "),
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        let level = usize::from(name.as_bytes()[1] - b'0');
                        self.out.push_str(&"#".repeat(level));
                        self.out.push(' ');
                    }
                    _ => {}
                }
            }
        }
    }

    /// Whether the head is open, with nothing skipped open in it.
    fn in_head(&self) -> bool {
        self.skip.last().is_some_and(|n| n == "head")
    }

    fn line(&mut self) {
        while self.out.ends_with(' ') {
            self.out.pop();
        }
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
        // The spaces that went can be ones the open link's text starts after.
        if let Some((_, from)) = &mut self.link {
            *from = (*from).min(self.out.len());
        }
    }

    fn end_link(&mut self) {
        let Some((href, from)) = self.link.take() else { return };
        let from = from.min(self.out.len());
        let text = self.out[from..].trim().to_string();
        if text.is_empty() || text == href {
            return;
        }
        self.out.truncate(from);
        let lead = if self.out.ends_with([' ', '\n']) || self.out.is_empty() { "" } else { " " };
        self.out.push_str(&format!("{lead}[{text}]({href})"));
    }
}

/// An attribute's value, entities decoded.
fn attr(attrs: &str, want: &str) -> Option<String> {
    let b = attrs.as_bytes();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        let start = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'/' {
            i += 1;
        }
        let name = attrs[start..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                i += 1;
                let vs = i;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                value = attrs[vs..i].to_string();
                i += 1;
            } else {
                let vs = i;
                while i < b.len() && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                value = attrs[vs..i].to_string();
            }
        }
        if name == want {
            return Some(decode_in(&value, true));
        }
        if name.is_empty() {
            i += 1;
        }
    }
    None
}

/// A link's address made absolute, when it is http or https.
fn resolve(href: &str, base: Option<&reqwest::Url>) -> Option<String> {
    let href = href.trim();
    if href.is_empty() || href.starts_with('#') {
        return None;
    }
    let url = match base {
        Some(b) => b.join(href).ok()?,
        None => reqwest::Url::parse(href).ok()?,
    };
    matches!(url.scheme(), "http" | "https").then(|| url.to_string())
}

/// Whitespace runs as one space.
fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Lines trimmed at the end, and no more than one empty line in a row.
fn tidy(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut blank = 0;
    for line in s.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 || out.is_empty() {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim_end().to_string()
}

/// HTML's character references: numbers, and the names pages use most.
pub fn decode(s: &str) -> String {
    decode_in(s, false)
}

/// As [`decode`]. In an attribute, a name with no `;` before a `=` stays
/// as it is: `&reg=` in a link is a query's next field.
fn decode_in(s: &str, attribute: bool) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest[1..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '#')).map(|e| e + 1);
        let (name, len) = match end {
            Some(e) => (&rest[1..e], e + usize::from(rest[e..].starts_with(';'))),
            None => (&rest[1..], rest.len()),
        };
        let field = attribute && !name.starts_with('#') && rest[len..].starts_with('=') && !rest[..len].ends_with(';');
        match entity(name) {
            Some(c) if !name.is_empty() && !field => {
                out.push(c);
                rest = &rest[len..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    if let Some(num) = name.strip_prefix('#') {
        let n = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse().ok()?,
        };
        return char::from_u32(n).filter(|c| *c != '\0');
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "ndash" => '-',
        "mdash" => '-',
        "hellip" => '.',
        "lsquo" | "rsquo" => '\'',
        "ldquo" | "rdquo" => '"',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "bull" | "middot" => '·',
        "laquo" => '«',
        "raquo" => '»',
        "euro" => '€',
        "pound" => '£',
        "times" => '×',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(html: &str) -> String {
        to_text(html, reqwest::Url::parse("https://example.com/docs/a.html").ok().as_ref()).text
    }

    #[test]
    fn a_page_becomes_its_title_and_lines_of_text() {
        let page = to_text(
            "<!doctype html><html><head><title> The  Title </title><style>p{color:red}</style>\
             <script>var x = '<p>not text</p>';</script></head>\
             <body><h1>Heading</h1><p>One   two\nthree.</p><ul><li>First</li><li>Second</li></ul>\
             <!-- a comment --><p>Caf&eacute; &amp; t&#233;a &#x2014; done&nbsp;now</p></body></html>",
            None,
        );
        assert_eq!(page.title.as_deref(), Some("The Title"));
        assert_eq!(page.text, "# Heading\nOne two three.\n- First\n- Second\nCaf&eacute; & téa \u{2014} done now");
    }

    #[test]
    fn links_keep_their_address_so_the_model_can_follow_them() {
        assert_eq!(
            text("<p>See <a href=\"/b.html\">the next page</a> and <a href='https://other.example/'>another</a>.</p>"),
            "See [the next page](https://example.com/b.html) and [another](https://other.example/)."
        );
        // A link to an anchor, to javascript: or with no text is its text alone.
        assert_eq!(
            text("<a href=\"#top\">Top</a> <a href=\"javascript:alert(1)\">Run</a> <a href=\"/x\"></a>"),
            "Top Run"
        );
        // An attribute's ">" doesn't end the tag.
        assert_eq!(text("<a title=\"a > b\" href=\"c\">C</a>"), "[C](https://example.com/docs/c)");
    }

    #[test]
    fn scripts_styles_and_markup_inside_them_never_become_text() {
        assert_eq!(text("<p>a</p><script>if (a < b && c > d) { document.write('<p>x</p>') }</script><p>b</p>"), "a\nb");
        assert_eq!(text("<svg><text>drawn</text></svg>kept<noscript>no</noscript>"), "kept");
        assert_eq!(text("<template><p>later</p></template><p>now</p>"), "now");
        assert_eq!(text("<SCRIPT>x</Script><p>after</p>"), "after");
        // A head left open ends where the body starts.
        assert_eq!(to_text("<head><title>T</title><body><p>b</p>", None).text, "b");
        // A stray "<" is text.
        assert_eq!(text("<p>1 < 2 and 3 <4</p>"), "1 < 2 and 3 <4");
    }

    #[test]
    fn pre_keeps_its_spacing_and_images_their_alt_text() {
        assert_eq!(text("<pre>a  b\n  c</pre><p>x</p>"), "a  b\n  c\nx");
        assert_eq!(text("<p>A <img src=x alt=\"a red door\"> here</p>"), "A [image: a red door] here");
    }

    #[test]
    fn character_references_decode_and_unknown_ones_stay() {
        assert_eq!(
            decode("&lt;b&gt; &quot;q&quot; &#39;s&#39; &unknown; & alone &#0;"),
            "<b> \"q\" 's' &unknown; & alone &#0;"
        );
        assert_eq!(decode("AT&T"), "AT&T");
    }

    /// A page cut off inside a tag, whatever character comes last. The HTML
    /// standard drops the unfinished tag.
    #[test]
    fn a_tag_the_page_ends_inside_is_dropped() {
        assert_eq!(text("<p>a</p><b e"), "a");
        for end in ["<b é", "<a href=\"/caf\u{fffd}", "</日", "<日", "<img alt=\"a red döör\""] {
            let got = std::panic::catch_unwind(|| text(&format!("<p>a</p>{end}")));
            let want = if end == "<日" { "a\n<日" } else { "a" };
            assert_eq!(got.ok().as_deref(), Some(want), "{end:?}");
        }
    }

    /// A quote opens a value only right after an attribute's "=". One
    /// anywhere else in a tag is part of a name or of an unquoted value.
    #[test]
    fn a_stray_quote_in_a_tag_leaves_the_rest_of_the_page() {
        for tag in [
            "<a title=Bobs href=x>",
            "<a title=Bob's href=x>",
            "<a href=\"x\"\">",
            "<a href=x title=5\">",
            "<a ' href=x>",
        ] {
            assert_eq!(
                text(&format!("<p>{tag}y</a></p><p>It's the rest.</p>")),
                "[y](https://example.com/docs/x)\nIt's the rest.",
                "{tag}"
            );
        }
    }

    #[test]
    fn a_quoted_value_may_hold_any_other_character() {
        for tag in
            ["<a title=\"a > b's\" href=x>", "<a title = 'a > \"b\"' href=x>", "<a title=\"\" href=\"x\"class='>'>"]
        {
            assert_eq!(text(&format!("{tag}y</a> z")), "[y](https://example.com/docs/x) z", "{tag}");
        }
        assert_eq!(text("<a title=\"a > b href=x>y</a><p>never closed"), "");
    }

    #[test]
    fn a_link_around_a_block_after_spaces_in_pre_keeps_its_whole_text() {
        let page = |lead: &str, inner: &str| {
            text(&format!("<pre>{lead}<a href=\"https://x.example/\"><p>{inner}</p></a></pre>"))
        };
        assert_eq!(page("a ", "日本"), "a\n[日本](https://x.example/)");
        assert_eq!(page("a   ", "abcd"), "a\n[abcd](https://x.example/)");
        assert_eq!(page("a   ", "日本"), "a\n[日本](https://x.example/)");
    }

    /// In an attribute, a name followed by "=" with no ";" is a query's
    /// next field, not a character.
    #[test]
    fn a_links_query_keeps_fields_named_like_characters() {
        let link = |href: &str| text(&format!("<a href=\"{href}\">x</a>"));
        assert_eq!(link("/s?q=1&amp;reg=us"), "[x](https://example.com/s?q=1&reg=us)");
        for name in ["reg", "copy", "times", "pound", "lt", "amp", "euro"] {
            assert_eq!(link(&format!("/s?q=1&{name}=us")), format!("[x](https://example.com/s?q=1&{name}=us)"));
        }
    }

    #[test]
    fn characters_in_attributes_still_decode() {
        let alt = |alt: &str| text(&format!("<p><img alt=\"{alt}\"></p>"));
        assert_eq!(alt("&copy; 2026 A&amp;B &#174;= &reg;= &times"), "[image: © 2026 A&B ®= ®= ×]");
        // Text isn't an attribute: a browser decodes it there.
        assert_eq!(text("<p>&copy=2026</p>"), "©=2026");
    }

    /// `</head>` and `<body>` may both be left out. The head ends at the
    /// first tag or text that can't be in it.
    #[test]
    fn a_head_with_neither_its_end_nor_a_body_ends_at_the_first_content() {
        let page = |rest: &str| {
            let p = to_text(&format!("<html><head><meta charset=utf-8><title>T</title>{rest}"), None);
            (p.title, p.text)
        };
        let want = (Some("T".to_string()), "One\nTwo".to_string());
        assert_eq!(page("</head><body><p>One</p><p>Two</p>"), want);
        assert_eq!(page("<body><p>One</p><p>Two</p>"), want);
        assert_eq!(page("</head><p>One</p><p>Two</p>"), want);
        assert_eq!(page("<p>One</p><p>Two</p>"), want);
        assert_eq!(page("\n<style>p{}</style>\nOne<p>Two</p>"), want);
        assert_eq!(page("<svg><text>drawn</text></svg><p>One</p><p>Two</p>"), want);
    }

    #[test]
    fn what_belongs_in_a_head_does_not_end_it() {
        let page = to_text(
            "<head>\n <!-- note --><base href=x><link rel=a><meta name=b><style>p{}</style><script>s()</script>\
             <noscript><p>no script</p></noscript><template><p>later</p></template></p>\n<title>T</title>\n</head><p>b</p>",
            None,
        );
        assert_eq!((page.title.as_deref(), page.text.as_str()), (Some("T"), "b"));
        assert_eq!(text("<head><head><body>b"), "b");
    }
}
