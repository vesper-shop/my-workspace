//! Knowledge prose syntax kept compatible with my-knowledge.
use html_escape::{encode_double_quoted_attribute, encode_text};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use pulldown_cmark::{BlockQuoteKind, Event, LinkType, Tag, TagEnd};
use std::fmt::Write;

/// Obsidian callout types; `qa` and `notice` are my-knowledge aliases.
const CALLOUTS: &[&str] = &[
    "note",
    "abstract",
    "summary",
    "tldr",
    "info",
    "todo",
    "tip",
    "hint",
    "important",
    "success",
    "check",
    "done",
    "question",
    "help",
    "faq",
    "warning",
    "attention",
    "caution",
    "failure",
    "missing",
    "fail",
    "danger",
    "error",
    "bug",
    "example",
    "quote",
    "cite",
];

/// `remark-flexible-markers` colours selected by `=key=text==`.
const MARKER_COLORS: [&str; 26] = [
    "amber", "blue", "cyan", "brown", "espresso", "fuchsia", "green", "hotpink", "indigo", "jade",
    "kiwi", "lime", "magenta", "navyblue", "orange", "purple", "pink", "red", "silver", "teal",
    "umber", "violet", "white", "gray", "yellow", "black",
];

/// Characters `encodeURIComponent` leaves unescaped.
const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

pub(crate) fn prose(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    wikilinks(raw_html(comments(events)))
}

pub(crate) fn presentation(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    marks(images(callouts(events)))
}

fn comments(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    fn flush<'a>(output: &mut Vec<Event<'a>>, run: &mut Vec<Event<'a>>, text: &mut String) {
        if text.contains("%%") {
            static COMMENT: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
            let pattern = COMMENT
                .get_or_init(|| regex::Regex::new(r"(?s)%%.*?%%").expect("valid comment pattern"));
            let stripped = pattern.replace_all(text, "");
            if !stripped.is_empty() {
                output.push(Event::Text(stripped.into_owned().into()));
            }
            run.clear();
        } else {
            output.append(run);
        }
        text.clear();
    }

    let mut output = Vec::with_capacity(events.len());
    let mut run = Vec::new();
    let mut text = String::new();
    let mut code = false;
    for event in events {
        match &event {
            Event::Text(value) if !code => {
                text.push_str(value);
                run.push(event);
                continue;
            }
            Event::SoftBreak if !run.is_empty() => {
                text.push('\n');
                run.push(event);
                continue;
            }
            _ => {}
        }
        flush(&mut output, &mut run, &mut text);
        match &event {
            Event::Start(Tag::CodeBlock(_)) => code = true,
            Event::End(TagEnd::CodeBlock) => code = false,
            _ => {}
        }
        output.push(event);
    }
    flush(&mut output, &mut run, &mut text);

    let mut cleaned: Vec<Event<'_>> = Vec::with_capacity(output.len());
    for event in output {
        if matches!(event, Event::End(TagEnd::Paragraph)) {
            let start = cleaned
                .iter()
                .rposition(|event| matches!(event, Event::Start(Tag::Paragraph)));
            if let Some(start) = start
                && cleaned[start + 1..].iter().all(|event| match event {
                    Event::Text(value) => value.trim().is_empty(),
                    Event::SoftBreak => true,
                    _ => false,
                })
            {
                cleaned.truncate(start);
                continue;
            }
        }
        cleaned.push(event);
    }
    cleaned
}

/// my-knowledge accepts only `<details>`/`<summary>` HTML with plain-text content.
fn raw_html(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    static TAG: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let tag = TAG.get_or_init(|| {
        regex::Regex::new(
            r#"(?i)<details(?:\s+open(?:\s*=\s*(?:""|"open"|''|'open'))?)?\s*>|</details\s*>|<summary\s*>([^<]*)</summary\s*>"#,
        )
        .expect("valid details pattern")
    });
    let mut output = Vec::with_capacity(events.len());
    let mut block: Option<String> = None;
    let mut depth = 0_usize;
    for event in events {
        match event {
            Event::Start(Tag::HtmlBlock) => block = Some(String::new()),
            Event::Html(value) if block.is_some() => {
                block.get_or_insert_default().push_str(&value);
            }
            Event::End(TagEnd::HtmlBlock) => {
                let source = block.take().unwrap_or_default();
                let mut html = String::new();
                let mut opened = 0_usize;
                let mut closed = 0_usize;
                let mut cursor = 0;
                let mut valid = true;
                for found in tag.captures_iter(&source) {
                    let whole = found.get(0).expect("match");
                    let between = &source[cursor..whole.start()];
                    if between.contains('<') {
                        valid = false;
                        break;
                    }
                    html.push_str(&encode_text(between));
                    let lower = whole.as_str().to_ascii_lowercase();
                    if let Some(summary) = found.get(1) {
                        write!(html, "<summary>{}</summary>", encode_text(summary.as_str()))
                            .unwrap();
                    } else if lower.starts_with("</") {
                        if opened > 0 {
                            opened -= 1;
                        } else if closed < depth {
                            closed += 1;
                        } else {
                            valid = false;
                            break;
                        }
                        html.push_str("</details>");
                    } else {
                        opened += 1;
                        html.push_str(if lower.contains("open") {
                            "<details open>"
                        } else {
                            "<details>"
                        });
                    }
                    cursor = whole.end();
                }
                let rest = &source[cursor..];
                if valid && cursor > 0 && !rest.contains('<') {
                    html.push_str(&encode_text(rest));
                    depth = depth - closed + opened;
                    output.push(Event::Start(Tag::HtmlBlock));
                    output.push(Event::Html(html.into()));
                    output.push(Event::End(TagEnd::HtmlBlock));
                } else {
                    output.push(Event::Start(Tag::Paragraph));
                    output.push(Event::Text(source.into()));
                    output.push(Event::End(TagEnd::Paragraph));
                }
            }
            Event::Html(value) | Event::InlineHtml(value) => output.push(Event::Text(value)),
            event => output.push(event),
        }
    }
    for _ in 0..depth {
        output.push(Event::Html("</details>".into()));
    }
    output
}

fn wikilinks(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    let mut output = Vec::with_capacity(events.len());
    let mut iterator = events.into_iter();
    while let Some(event) = iterator.next() {
        let Event::Start(Tag::Link {
            link_type: link_type @ LinkType::WikiLink { has_pothole },
            dest_url,
            title,
            id,
        }) = event
        else {
            output.push(event);
            continue;
        };
        let mut label = Vec::new();
        for event in iterator.by_ref() {
            if matches!(event, Event::End(TagEnd::Link)) {
                break;
            }
            label.push(event);
        }
        let (article, heading) = dest_url.split_once('#').unwrap_or((&dest_url, ""));
        let (article, heading) = (article.trim(), heading.trim());
        let anchor = if heading.chars().any(char::is_alphanumeric) {
            format!("#{}", crate::knowledge::heading_id(heading))
        } else {
            String::new()
        };
        if article.is_empty() && anchor.is_empty() {
            continue;
        }
        let path = if article.is_empty() {
            String::new()
        } else {
            format!("/articles/{}", utf8_percent_encode(article, COMPONENT))
        };
        if !has_pothole {
            let text = if article.is_empty() {
                heading
            } else {
                dest_url.trim()
            };
            label = vec![Event::Text(text.to_owned().into())];
        }
        output.push(Event::Start(Tag::Link {
            link_type,
            dest_url: format!("{path}{anchor}").into(),
            title,
            id,
        }));
        output.extend(label);
        output.push(Event::End(TagEnd::Link));
    }
    output
}

fn callouts(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    let mut output = Vec::with_capacity(events.len());
    let mut closers: Vec<Option<&'static str>> = Vec::new();
    let mut index = 0;
    while index < events.len() {
        match &events[index] {
            Event::Start(Tag::BlockQuote(kind)) => {
                if let Some(callout) = callout(&events, index, *kind) {
                    let collapsible = callout.fold.is_some();
                    write_callout_start(&mut output, &callout);
                    closers.push(Some(if collapsible {
                        "</div></details>\n"
                    } else {
                        "</div></div>\n"
                    }));
                    output.extend(callout.title);
                    output.push(Event::Html(
                        if collapsible {
                            "</span></summary><div class=\"callout-content\">"
                        } else {
                            "</span></div><div class=\"callout-content\">"
                        }
                        .into(),
                    ));
                    output.extend(callout.body);
                    index = callout.next;
                    continue;
                }
                closers.push(None);
                output.push(events[index].clone());
            }
            Event::End(TagEnd::BlockQuote(_)) => match closers.pop().flatten() {
                Some(closer) => output.push(Event::Html(closer.into())),
                None => output.push(events[index].clone()),
            },
            event => output.push(event.clone()),
        }
        index += 1;
    }
    output
}

struct Callout<'a> {
    kind: &'static str,
    fold: Option<bool>,
    title: Vec<Event<'a>>,
    body: Vec<Event<'a>>,
    next: usize,
}

fn callout<'a>(
    events: &[Event<'a>],
    start: usize,
    kind: Option<BlockQuoteKind>,
) -> Option<Callout<'a>> {
    if let Some(kind) = kind {
        return Some(Callout {
            kind: match kind {
                BlockQuoteKind::Note => "note",
                BlockQuoteKind::Tip => "tip",
                BlockQuoteKind::Important => "important",
                BlockQuoteKind::Warning => "warning",
                BlockQuoteKind::Caution => "caution",
            },
            fold: None,
            title: Vec::new(),
            body: Vec::new(),
            next: start + 1,
        });
    }
    if !matches!(events.get(start + 1), Some(Event::Start(Tag::Paragraph))) {
        return None;
    }
    let mut index = start + 2;
    let mut lead = String::new();
    while let Some(Event::Text(value)) = events.get(index) {
        lead.push_str(value);
        index += 1;
    }
    static HEADER: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let header = HEADER.get_or_init(|| {
        regex::Regex::new(r"^\[!([\w-]+)\]([+-]?)[ \t]*").expect("valid callout pattern")
    });
    let found = header.captures(&lead)?;
    let name = found[1].to_ascii_lowercase();
    let kind = match name.as_str() {
        "qa" => "question",
        "notice" => "info",
        name => CALLOUTS.iter().copied().find(|kind| *kind == name)?,
    };
    let fold = match &found[2] {
        "+" => Some(true),
        "-" => Some(false),
        _ => None,
    };
    let rest = &lead[found.get(0).expect("match").end()..];
    let mut title = Vec::new();
    let mut body = Vec::new();
    let mut paragraph_continues = false;
    if let Some((line, remainder)) = rest.split_once('\n') {
        // Comment stripping merges soft breaks into text.
        if !line.trim().is_empty() {
            title.push(Event::Text(line.trim_end().to_owned().into()));
        }
        body.push(Event::Start(Tag::Paragraph));
        body.push(Event::Text(remainder.to_owned().into()));
        paragraph_continues = true;
    } else {
        if !rest.is_empty() {
            title.push(Event::Text(rest.to_owned().into()));
        }
        while let Some(event) = events.get(index) {
            match event {
                Event::SoftBreak | Event::HardBreak => {
                    index += 1;
                    body.push(Event::Start(Tag::Paragraph));
                    paragraph_continues = true;
                    break;
                }
                Event::End(TagEnd::Paragraph) => break,
                event => title.push(event.clone()),
            }
            index += 1;
        }
    }
    if !paragraph_continues {
        while !matches!(
            events.get(index),
            Some(Event::End(TagEnd::Paragraph)) | None
        ) {
            index += 1;
        }
        index += 1;
    }
    if title.is_empty() {
        let mut label = kind.to_owned();
        label[..1].make_ascii_uppercase();
        title.push(Event::Text(label.into()));
    }
    Some(Callout {
        kind,
        fold,
        title,
        body,
        next: index,
    })
}

fn write_callout_start(output: &mut Vec<Event<'_>>, callout: &Callout<'_>) {
    let mut html = String::new();
    match callout.fold {
        Some(open) => write!(
            html,
            "<details class=\"callout\" data-callout=\"{}\" data-collapsible=\"true\"{}><summary class=\"callout-title\"><span class=\"callout-title-text\">",
            callout.kind,
            if open { " open" } else { "" }
        ),
        None => write!(
            html,
            "<div class=\"callout\" data-callout=\"{}\" data-collapsible=\"false\"><div class=\"callout-title\"><span class=\"callout-title-text\">",
            callout.kind
        ),
    }
    .unwrap();
    output.push(Event::Html(html.into()));
}

const STACK_LIMIT: usize = 6;
const GRID_LIMIT: usize = 9;

struct Figure {
    src: String,
    alt: String,
    title: String,
    width: Option<String>,
    height: Option<String>,
    blur: bool,
}

fn images(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    let mut output = Vec::with_capacity(events.len());
    let mut index = 0;
    while index < events.len() {
        let mut figures = Vec::new();
        let mut next = index;
        while let Some((images, after)) = standalone(&events, next) {
            figures.extend(images);
            next = after;
        }
        if figures.is_empty() {
            output.push(events[index].clone());
            index += 1;
            continue;
        }
        let count = figures.len();
        let layout = match count {
            1 => "single",
            2..=STACK_LIMIT => "stack",
            _ => "grid",
        };
        let mut html = format!(
            "<div class=\"image-gallery\" data-layout=\"{layout}\" data-count=\"{count}\">"
        );
        for (position, figure) in figures.into_iter().enumerate() {
            html.push_str("<div class=\"image-gallery-cell\"");
            if layout == "stack" {
                write!(html, " data-depth=\"{}\"", position.min(3)).unwrap();
            }
            if layout == "grid" && position + 1 == GRID_LIMIT && count > GRID_LIMIT {
                write!(html, " data-more=\"+{}\"", count - GRID_LIMIT).unwrap();
            }
            html.push('>');
            write_figure(&mut html, figure);
            html.push_str("</div>");
        }
        html.push_str("</div>\n");
        output.push(Event::Html(html.into()));
        index = next;
    }
    output
}

fn standalone(events: &[Event<'_>], start: usize) -> Option<(Vec<Figure>, usize)> {
    if !matches!(events.get(start), Some(Event::Start(Tag::Paragraph))) {
        return None;
    }
    let mut figures = Vec::new();
    let mut index = start + 1;
    loop {
        match events.get(index)? {
            Event::End(TagEnd::Paragraph) => break,
            Event::Text(value) if value.trim().is_empty() => {}
            Event::SoftBreak | Event::HardBreak => {}
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => {
                let mut alt = String::new();
                index += 1;
                loop {
                    match events.get(index)? {
                        Event::End(TagEnd::Image) => break,
                        Event::Text(value) | Event::Code(value) | Event::InlineMath(value) => {
                            alt.push_str(value);
                        }
                        Event::SoftBreak | Event::HardBreak => alt.push(' '),
                        _ => {}
                    }
                    index += 1;
                }
                figures.push(figure(dest_url.to_string(), &alt, title.to_string()));
            }
            _ => return None,
        }
        index += 1;
    }
    (!figures.is_empty()).then_some((figures, index + 1))
}

fn figure(src: String, alt: &str, title: String) -> Figure {
    let mut parts = alt.split('|');
    let mut figure = Figure {
        src,
        alt: parts.next().unwrap_or_default().trim().to_owned(),
        title,
        width: None,
        height: None,
        blur: false,
    };
    let digits = |value: &str| !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit());
    for modifier in parts.map(|part| part.trim().to_ascii_lowercase()) {
        if modifier == "blur" {
            figure.blur = true;
            continue;
        }
        let mut size = modifier.split('x');
        if let Some(width) = size.next().filter(|width| digits(width)) {
            figure.width = Some(width.to_owned());
            figure.height = size
                .next()
                .filter(|height| digits(height))
                .map(str::to_owned);
        }
    }
    figure
}

fn write_figure(html: &mut String, figure: Figure) {
    if figure.blur {
        html.push_str("<label class=\"image-gallery-reveal\"><input type=\"checkbox\" /><span>Show image</span><span>Hide image</span></label><figure class=\"markdown-figure\" data-blur=\"true\">");
    } else {
        html.push_str("<figure class=\"markdown-figure\">");
    }
    write!(
        html,
        "<img src=\"{}\" alt=\"{}\"",
        encode_double_quoted_attribute(&figure.src),
        encode_double_quoted_attribute(&figure.alt)
    )
    .unwrap();
    if !figure.title.is_empty() {
        write!(
            html,
            " title=\"{}\"",
            encode_double_quoted_attribute(&figure.title)
        )
        .unwrap();
    }
    for (name, value) in [("width", &figure.width), ("height", &figure.height)] {
        if let Some(value) = value {
            write!(html, " {name}=\"{value}\"").unwrap();
        }
    }
    html.push_str(" loading=\"lazy\" decoding=\"async\" referrerpolicy=\"no-referrer\" />");
    let caption = if figure.title.is_empty() {
        &figure.alt
    } else {
        &figure.title
    };
    if !caption.is_empty() {
        write!(html, "<figcaption>{}</figcaption>", encode_text(caption)).unwrap();
    }
    html.push_str("</figure>");
}

/// Markers may span inline formatting but end at block boundaries, like `remark-flexible-markers`.
fn marks(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    let mut merged: Vec<Event<'_>> = Vec::with_capacity(events.len());
    for event in events {
        if let (Event::Text(value), Some(Event::Text(previous))) = (&event, merged.last_mut()) {
            *previous = format!("{previous}{value}").into();
        } else {
            merged.push(event);
        }
    }

    let mut output: Vec<Event<'_>> = Vec::with_capacity(merged.len());
    let mut open: Option<Marker> = None;
    let mut depth = 0_usize;
    let mut protected = 0_usize;
    for (position, event) in merged.iter().enumerate() {
        let inline = matches!(
            event,
            Event::Start(
                Tag::Emphasis
                    | Tag::Strong
                    | Tag::Strikethrough
                    | Tag::Link { .. }
                    | Tag::Image { .. }
            ) | Event::End(
                TagEnd::Emphasis
                    | TagEnd::Strong
                    | TagEnd::Strikethrough
                    | TagEnd::Link
                    | TagEnd::Image
            )
        );
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::Image { .. }) => protected += 1,
            Event::End(TagEnd::CodeBlock | TagEnd::Image) => protected -= 1,
            _ => {}
        }
        match event {
            Event::Start(_) if inline => depth += 1,
            Event::End(_) if inline => {
                if open.as_ref().is_some_and(|marker| marker.depth == depth) {
                    revert(&mut output, open.take());
                }
                depth -= 1;
            }
            Event::Start(_) | Event::End(_) | Event::Html(_) => revert(&mut output, open.take()),
            _ => {}
        }
        let Event::Text(text) = event else {
            output.push(event.clone());
            continue;
        };
        if protected > 0 {
            output.push(event.clone());
            continue;
        }
        let followed_by_inline = matches!(
            merged.get(position + 1),
            Some(Event::Start(_) | Event::Code(_) | Event::InlineMath(_))
        );
        let mut segment = 0;
        let mut cursor = 0;
        while let Some(offset) = text[cursor..].find('=') {
            cursor += offset;
            let rest = &text[cursor..];
            if let Some(marker) = &open {
                let content_before = match text[..cursor].chars().next_back() {
                    Some(c) => !c.is_whitespace() && c != '=',
                    None => output.len() > marker.index + 1,
                };
                if marker.depth == depth && rest.starts_with("==") && content_before {
                    output.push(Event::Text(text[segment..cursor].to_owned().into()));
                    output.push(Event::Html("</mark>".into()));
                    open = None;
                    cursor += 2;
                    segment = cursor;
                } else {
                    cursor += 1;
                }
                continue;
            }
            let key = match rest.as_bytes() {
                [b'=', b'=', ..] => None,
                [b'=', key @ b'a'..=b'z', b'=', ..] => Some(*key),
                _ => {
                    cursor += 1;
                    continue;
                }
            };
            let length = if key.is_some() { 3 } else { 2 };
            let content_after = match rest[length..].chars().next() {
                Some(c) => !c.is_whitespace() && c != '=',
                None => followed_by_inline,
            };
            if !content_after {
                cursor += length;
                continue;
            }
            output.push(Event::Text(text[segment..cursor].to_owned().into()));
            let color = key.map_or("default", |key| MARKER_COLORS[usize::from(key - b'a')]);
            open = Some(Marker {
                index: output.len(),
                depth,
                source: rest[..length].to_owned(),
            });
            output.push(Event::Html(
                format!("<mark class=\"flexible-marker flexible-marker-{color}\">").into(),
            ));
            cursor += length;
            segment = cursor;
        }
        output.push(Event::Text(text[segment..].to_owned().into()));
    }
    revert(&mut output, open);
    output.retain(|event| !matches!(event, Event::Text(value) if value.is_empty()));
    output
}

struct Marker {
    index: usize,
    depth: usize,
    source: String,
}

fn revert(output: &mut [Event<'_>], marker: Option<Marker>) {
    if let Some(marker) = marker {
        output[marker.index] = Event::Text(marker.source.into());
    }
}
