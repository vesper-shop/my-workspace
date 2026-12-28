use super::{
    Data, EmbedError, align, is_web_url, post_time, reject_unknown, required, unavailable,
};
use html_escape::{decode_html_entities, encode_quoted_attribute};
use link_preview::twitter::{Facet, Media, Post, Quote};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use std::collections::HashMap;
use std::fmt::Write;
use time::OffsetDateTime;

const X_LOGO: &str = "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M18.244 2.25h3.308l-7.227 8.26 8.502 11.24H16.17l-5.214-6.817L4.99 21.75H1.68l7.73-8.835L1.254 2.25H8.08l4.713 6.231zm-1.161 17.52h1.833L7.084 4.126H5.117z\"/></svg>";

pub(super) fn parse(mut fields: HashMap<&str, &str>) -> Result<(String, String), EmbedError> {
    reject_unknown("embed:twitter", &fields, &["url", "align"])?;
    let url = required(&mut fields, "twitter", "url")?;
    let url = link_preview::twitter::canonical_url(url).map_err(EmbedError::Data)?;
    Ok((url, align(&mut fields)?.to_owned()))
}

pub(super) fn render(fields: HashMap<&str, &str>, data: &Data) -> Result<String, EmbedError> {
    let (url, align) = parse(fields)?;
    let post = data
        .tweets
        .get(&url)
        .ok_or_else(|| EmbedError::MissingData {
            kind: "twitter",
            id: url.clone(),
        })?;
    match post
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|post| card(post, false))
    {
        Ok(card) => Ok(format!(
            "<div class=\"content-embed content-embed-post content-embed-twitter content-embed-{align}\">{card}</div>\n"
        )),
        Err(error) => Ok(unavailable(
            "twitter",
            &align,
            &url,
            Some(url.as_str()),
            &error,
        )),
    }
}

fn card(post: &Post, quoted: bool) -> Result<String, String> {
    let url = link_preview::twitter::canonical_url(&format!(
        "https://x.com/{}/status/{}",
        post.author.screen_name, post.id
    ))?;
    let source = |address: &str| {
        url::Url::parse(address)
            .is_ok_and(|url| is_web_url(&url))
            .then(|| encode_quoted_attribute(address).into_owned())
            .ok_or_else(|| "Twitter preview contains an invalid media URL".to_owned())
    };
    let date = OffsetDateTime::from_unix_timestamp(post.created_timestamp)
        .map_err(|_| "Twitter preview contains an invalid date".to_owned())?;
    let mut html = format!(
        "<article class=\"tweet-post{}\"><header class=\"tweet-header\"><a class=\"tweet-author\" href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\"><img src=\"{}\" alt=\"\" loading=\"lazy\" referrerpolicy=\"no-referrer\" /><span><strong>{}</strong><span>@{}</span></span></a>",
        if quoted { " tweet-quote" } else { "" },
        source(&post.author.avatar_url)?,
        encode_quoted_attribute(&post.author.name),
        encode_quoted_attribute(&post.author.screen_name),
    );
    if !quoted {
        write!(html, "<a class=\"tweet-brand\" href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\" aria-label=\"View post on X\">{X_LOGO}</a>").unwrap();
    }
    write!(
        html,
        "</header><div class=\"post-text\"><p class=\"tweet-body post-text-content\" dir=\"auto\">{}</p></div>",
        body(post)?
    )
    .unwrap();
    if !post.media.all.is_empty() {
        write!(
            html,
            "<div class=\"tweet-media\" data-count=\"{}\">",
            post.media.all.len().min(4)
        )
        .unwrap();
        for media in &post.media.all {
            match media {
                Media::Photo {
                    url: image,
                    alt,
                    width,
                    height,
                } => write!(
                    html,
                    "<a href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\"><img src=\"{}\" alt=\"{}\" width=\"{width}\" height=\"{height}\" loading=\"lazy\" referrerpolicy=\"no-referrer\" /></a>",
                    source(image)?,
                    encode_quoted_attribute(alt.as_deref().unwrap_or("Post media")),
                )
                .unwrap(),
                Media::Video {
                    thumbnail_url,
                    formats,
                    width,
                    height,
                } => {
                    let poster = source(thumbnail_url)?;
                    let video = formats
                        .iter()
                        .filter(|format| {
                            format.container.as_deref() == Some("mp4")
                                && format.codec.as_deref() == Some("h264")
                        })
                        .max_by_key(|format| format.bitrate);
                    match video {
                        Some(video) => write!(html, "<figure class=\"content-embed-media tweet-video\"><video controls preload=\"metadata\" playsinline poster=\"{poster}\" width=\"{width}\" height=\"{height}\" aria-label=\"Post media\"><source src=\"{}\" type=\"video/mp4\" /></video></figure>", source(&video.url)?).unwrap(),
                        None => write!(html, "<a href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\"><img src=\"{poster}\" alt=\"Post media\" width=\"{width}\" height=\"{height}\" loading=\"lazy\" referrerpolicy=\"no-referrer\" /><span>Watch on X</span></a>").unwrap(),
                    }
                }
                Media::Other => {}
            }
        }
        html.push_str("</div>");
    }
    if quoted {
        html.push_str("</article>");
        return Ok(html);
    }
    if let Some(Quote::Status(quote)) = &post.quote {
        html.push_str(&card(quote, true)?);
    }
    write!(
        html,
        "<footer class=\"tweet-date\"><a href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a></footer></article>",
        post_time(date)?
    )
    .unwrap();
    Ok(html)
}

fn body(post: &Post) -> Result<String, String> {
    let text: Vec<char> = post.raw_text.text.chars().collect();
    let slice = |from: usize, to: usize| {
        text.get(from..to)
            .map(|part| {
                let part: String = part.iter().collect();
                encode_quoted_attribute(&decode_html_entities(&part)).into_owned()
            })
            .ok_or_else(|| "Twitter preview contains an invalid text range".to_owned())
    };
    let mut links: Vec<_> = post
        .raw_text
        .facets
        .iter()
        .filter_map(|facet| match facet {
            Facet::Url {
                indices,
                replacement,
                display,
            } => Some((*indices, replacement.clone(), display.clone())),
            Facet::Mention { indices, original } => Some((
                *indices,
                format!("https://x.com/{original}"),
                format!("@{original}"),
            )),
            Facet::Hashtag { indices, original } => Some((
                *indices,
                format!(
                    "https://x.com/hashtag/{}",
                    utf8_percent_encode(original, NON_ALPHANUMERIC)
                ),
                format!("#{original}"),
            )),
            Facet::Other => None,
        })
        .collect();
    links.sort_by_key(|(range, _, _)| range[0]);
    let [mut offset, end] = post.raw_text.display_text_range;
    let mut body = String::new();
    for ([from, to], address, label) in links {
        if from < offset || to > end || from >= to {
            continue;
        }
        body.push_str(&slice(offset, from)?);
        if url::Url::parse(&address).is_ok_and(|url| is_web_url(&url)) {
            write!(
                body,
                "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>",
                encode_quoted_attribute(&address),
                encode_quoted_attribute(&label)
            )
            .unwrap();
        } else {
            body.push_str(&slice(from, to)?);
        }
        offset = to;
    }
    body.push_str(&slice(offset, end)?);
    Ok(body)
}
