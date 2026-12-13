use super::{Data, EmbedError, align, is_web_url, reject_unknown, required, unavailable};
use html_escape::{decode_html_entities, encode_quoted_attribute};
use link_preview::twitter::Post;
use std::collections::HashMap;
use std::fmt::Write;
use time::{OffsetDateTime, format_description::well_known::Rfc3339, macros::format_description};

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
            "<div class=\"content-embed content-embed-twitter content-embed-{align}\">{card}</div>\n"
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
        post.user.screen_name, post.id
    ))?;
    for address in std::iter::once(post.user.profile_image_url_https.as_str())
        .chain(
            post.media
                .iter()
                .map(|media| media.media_url_https.as_str()),
        )
        .chain(
            post.media
                .iter()
                .filter_map(|media| media.video_info.as_ref())
                .flat_map(|video| video.variants.iter().map(|variant| variant.url.as_str())),
        )
    {
        if !url::Url::parse(address).is_ok_and(|url| is_web_url(&url)) {
            return Err("Twitter preview contains an invalid media URL".to_owned());
        }
    }
    let date = OffsetDateTime::parse(&post.created_at, &Rfc3339)
        .map_err(|_| "Twitter preview contains an invalid date".to_owned())?;
    let date = date
        .format(format_description!(
            "[hour]:[minute] UTC · [month repr:short] [day], [year]"
        ))
        .map_err(|error| error.to_string())?;
    let text: Vec<u16> = post.text.encode_utf16().collect();
    let invalid_range = || "Twitter preview contains an invalid text range".to_owned();
    let slice = |from: usize, to: usize| {
        text.get(from..to)
            .and_then(|units| String::from_utf16(units).ok())
            .map(|value| encode_quoted_attribute(&decode_html_entities(&value)).into_owned())
            .ok_or_else(invalid_range)
    };
    let [start, end] = post.display_text_range;
    if start > end || end > text.len() {
        return Err(invalid_range());
    }
    let mut entities: Vec<_> = post
        .entities
        .urls
        .iter()
        .map(|link| {
            (
                link.indices,
                link.expanded_url.clone(),
                link.display_url.clone(),
            )
        })
        .collect();
    entities.extend(post.entities.user_mentions.iter().map(|mention| {
        (
            mention.indices,
            format!("https://x.com/{}", mention.screen_name),
            format!("@{}", mention.screen_name),
        )
    }));
    entities.extend(post.entities.hashtags.iter().map(|tag| {
        let mut address = url::Url::parse("https://x.com/hashtag/").unwrap();
        address
            .path_segments_mut()
            .unwrap()
            .pop_if_empty()
            .push(&tag.text);
        (tag.indices, address.to_string(), format!("#{}", tag.text))
    }));
    entities.sort_by_key(|(range, _, _)| range[0]);
    let mut body = String::new();
    let mut offset = start;
    for ([from, to], address, label) in entities {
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
    let mut html = format!(
        "<article class=\"tweet-post{}\"><header class=\"tweet-header\"><a class=\"tweet-author\" href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\"><img src=\"{}\" alt=\"\" loading=\"lazy\" referrerpolicy=\"no-referrer\" /><span><strong>{}</strong><span>@{}</span></span></a>",
        if quoted { " tweet-quote" } else { "" },
        encode_quoted_attribute(&post.user.profile_image_url_https),
        encode_quoted_attribute(&post.user.name),
        encode_quoted_attribute(&post.user.screen_name),
    );
    if !quoted {
        write!(html, "<a class=\"tweet-brand\" href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\" aria-label=\"View post on X\">{X_LOGO}</a>").unwrap();
    }
    write!(
        html,
        "</header><div class=\"post-text\"><p class=\"tweet-body post-text-content\" dir=\"auto\">{body}</p></div>"
    )
    .unwrap();
    if !post.media.is_empty() {
        write!(
            html,
            "<div class=\"tweet-media\" data-count=\"{}\">",
            post.media.len().min(4)
        )
        .unwrap();
        for media in &post.media {
            let image = encode_quoted_attribute(&media.media_url_https);
            let alt =
                encode_quoted_attribute(media.ext_alt_text.as_deref().unwrap_or("Post media"));
            let size = media
                .original_info
                .as_ref()
                .filter(|size| size.width > 0 && size.height > 0)
                .map_or_else(String::new, |size| {
                    format!(" width=\"{}\" height=\"{}\"", size.width, size.height)
                });
            if let Some(video) = &media.video_info {
                let variant = video
                    .variants
                    .iter()
                    .filter(|variant| variant.content_type == "video/mp4")
                    .max_by_key(|variant| variant.bitrate);
                if let Some(variant) = variant {
                    write!(html, "<figure class=\"content-embed-media tweet-video\"><video controls preload=\"metadata\" playsinline poster=\"{image}\"{size} aria-label=\"{alt}\"><source src=\"{}\" type=\"video/mp4\" /></video></figure>", encode_quoted_attribute(&variant.url)).unwrap();
                } else {
                    write!(html, "<a href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\"><img src=\"{image}\" alt=\"{alt}\"{size} loading=\"lazy\" referrerpolicy=\"no-referrer\" /><span>Watch on X</span></a>").unwrap();
                }
            } else {
                write!(html, "<a href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\"><img src=\"{image}\" alt=\"{alt}\"{size} loading=\"lazy\" referrerpolicy=\"no-referrer\" /></a>").unwrap();
            }
        }
        html.push_str("</div>");
    }
    if quoted {
        html.push_str("</article>");
        return Ok(html);
    }
    if let Some(quote) = &post.quoted_tweet {
        html.push_str(&card(quote, true)?);
    }
    write!(html, "<footer class=\"tweet-date\"><a href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\"><time datetime=\"{}\">{}</time></a></footer></article>", encode_quoted_attribute(&post.created_at), encode_quoted_attribute(&date)).unwrap();
    Ok(html)
}
