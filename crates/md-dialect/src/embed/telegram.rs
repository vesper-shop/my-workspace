use super::{Data, EmbedError, align, reject_unknown, required, unavailable};
use html_escape::{encode_quoted_attribute, encode_text};
use link_preview::telegram::{Post, Text};
use std::collections::HashMap;
use std::fmt::Write;
use time::{
    OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339, macros::format_description,
};

pub(super) fn parse(mut fields: HashMap<&str, &str>) -> Result<(String, String), EmbedError> {
    reject_unknown("embed:telegram", &fields, &["url", "align"])?;
    let url = required(&mut fields, "telegram", "url")?;
    let url = link_preview::telegram::canonical_url(url).map_err(EmbedError::Data)?;
    Ok((url, align(&mut fields)?.to_owned()))
}

pub(super) fn render(fields: HashMap<&str, &str>, data: &Data) -> Result<String, EmbedError> {
    let (url, align) = parse(fields)?;
    let post = data
        .telegram_posts
        .get(&url)
        .ok_or_else(|| EmbedError::MissingData {
            kind: "telegram",
            id: url.clone(),
        })?;
    match post.as_ref().map_err(Clone::clone).and_then(card) {
        Ok(card) => Ok(format!(
            "<div class=\"content-embed content-embed-telegram content-embed-{align}\">{card}</div>\n"
        )),
        Err(error) => Ok(unavailable(
            "telegram",
            &align,
            &url,
            Some(url.as_str()),
            &error,
        )),
    }
}

const TELEGRAM_LOGO: &str = "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M11.944 0A12 12 0 0 0 0 12a12 12 0 0 0 12 12 12 12 0 0 0 12-12A12 12 0 0 0 12 0a12 12 0 0 0-.056 0zm4.962 7.224c.1-.002.321.023.465.14a.506.506 0 0 1 .171.325c.016.093.036.306.02.472-.18 1.898-.962 6.502-1.36 8.627-.168.9-.499 1.201-.82 1.23-.696.065-1.225-.46-1.9-.902-1.056-.693-1.653-1.124-2.678-1.8-1.185-.78-.417-1.21.258-1.91.177-.184 3.247-2.977 3.307-3.23.007-.032.014-.15-.056-.212s-.174-.041-.249-.024c-.106.024-1.793 1.14-5.061 3.345-.48.33-.913.49-1.302.48-.428-.008-1.252-.241-1.865-.44-.752-.245-1.349-.374-1.297-.789.027-.216.325-.437.893-.663 3.498-1.524 5.83-2.529 6.998-3.014 3.332-1.386 4.025-1.627 4.476-1.635z\"/></svg>";

fn card(post: &Post) -> Result<String, String> {
    let url = encode_quoted_attribute(&post.url);
    let handle = post.url.split('/').nth(3).unwrap_or_default();
    let date = OffsetDateTime::parse(&post.date, &Rfc3339)
        .map_err(|_| "Telegram preview contains an invalid date".to_owned())?
        .to_offset(UtcOffset::UTC)
        .format(format_description!(
            "[hour]:[minute] UTC · [month repr:short] [day], [year]"
        ))
        .map_err(|error| error.to_string())?;
    let avatar = post.avatar.as_deref().map_or_else(String::new, |avatar| {
        format!(
            "<img src=\"{}\" alt=\"\" loading=\"lazy\" referrerpolicy=\"no-referrer\" />",
            encode_quoted_attribute(avatar)
        )
    });
    let mut body = String::new();
    for part in &post.text {
        match part {
            Text::Text(value) => body.push_str(&encode_text(value)),
            Text::Link { href, value } => write!(
                body,
                "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>",
                encode_quoted_attribute(href),
                encode_text(value)
            )
            .unwrap(),
            Text::Break => body.push('\n'),
        }
    }
    let mut html = format!(
        "<article class=\"tweet-post\"><header class=\"tweet-header\"><a class=\"tweet-author\" href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\">{avatar}<span><strong>{}</strong><span>@{}</span></span></a><a class=\"tweet-brand\" href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\" aria-label=\"View post on Telegram\">{TELEGRAM_LOGO}</a></header>",
        encode_text(&post.channel),
        encode_text(handle),
    );
    let body = body.trim();
    if !body.is_empty() {
        write!(
            html,
            "<div class=\"post-text\"><p class=\"tweet-body post-text-content\" dir=\"auto\">{body}</p></div>"
        )
        .unwrap();
    }
    if !post.photos.is_empty() {
        write!(
            html,
            "<div class=\"tweet-media\" data-count=\"{}\">",
            post.photos.len().min(2)
        )
        .unwrap();
        for photo in &post.photos {
            write!(html, "<a href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\"><img src=\"{}\" alt=\"Post media\" loading=\"lazy\" referrerpolicy=\"no-referrer\" /></a>", encode_quoted_attribute(photo)).unwrap();
        }
        html.push_str("</div>");
    }
    write!(
        html,
        "<footer class=\"tweet-date\"><a href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\"><time datetime=\"{}\">{}</time></a>",
        encode_quoted_attribute(&post.date),
        encode_text(&date)
    )
    .unwrap();
    if let Some(views) = &post.views {
        write!(html, " · {} views", encode_text(views)).unwrap();
    }
    html.push_str("</footer></article>");
    Ok(html)
}
