use super::{Data, EmbedError, align, reject_unknown, required};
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
    let address = encode_quoted_attribute(&url);
    let post = match post {
        Ok(post) => post,
        Err(error) => {
            return Ok(format!(
                "<aside class=\"content-embed content-embed-telegram content-embed-{align}\"><p>{}</p><a href=\"{address}\" target=\"_blank\" rel=\"noopener noreferrer\">Open Telegram to read the post.</a></aside>\n",
                encode_text(error),
            ));
        }
    };
    Ok(format!(
        "<div class=\"content-embed content-embed-telegram content-embed-{align}\">{}</div>\n",
        card(post)?
    ))
}

fn card(post: &Post) -> Result<String, EmbedError> {
    let url = encode_quoted_attribute(&post.url);
    let handle = post.url.split('/').nth(3).unwrap_or_default();
    let date = OffsetDateTime::parse(&post.date, &Rfc3339)
        .map_err(|_| EmbedError::Data("Telegram preview contains an invalid date".to_owned()))?
        .to_offset(UtcOffset::UTC)
        .format(format_description!(
            "[hour]:[minute] UTC · [month repr:short] [day], [year]"
        ))
        .map_err(|error| EmbedError::Data(error.to_string()))?;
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
        "<article class=\"tweet-post\"><header class=\"tweet-header\"><a class=\"tweet-author\" href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\">{avatar}<span><strong>{}</strong><span>@{}</span></span></a><a class=\"tweet-brand\" href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\" aria-label=\"View post on Telegram\">✈</a></header>",
        encode_text(&post.channel),
        encode_text(handle),
    );
    let body = body.trim();
    if !body.is_empty() {
        write!(html, "<p class=\"tweet-body\">{body}</p>").unwrap();
    }
    if !post.photos.is_empty() {
        html.push_str("<div class=\"tweet-media\">");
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
