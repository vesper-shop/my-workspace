use super::{Data, EmbedError, align, reject_unknown, required, unavailable};
use html_escape::{encode_quoted_attribute, encode_text};
use link_preview::moment::{ORIGIN, Post};
use std::collections::HashMap;

pub(super) fn parse(mut fields: HashMap<&str, &str>) -> Result<(String, String), EmbedError> {
    reject_unknown("embed:moment", &fields, &["url", "align"])?;
    let url = required(&mut fields, "moment", "url")?;
    let url = link_preview::moment::canonical_url(url).map_err(EmbedError::Data)?;
    Ok((url, align(&mut fields)?.to_owned()))
}

pub(super) fn render(fields: HashMap<&str, &str>, data: &Data) -> Result<String, EmbedError> {
    let (url, align) = parse(fields)?;
    let post = data
        .photos
        .get(&url)
        .ok_or_else(|| EmbedError::MissingData {
            kind: "moment",
            id: url.clone(),
        })?;
    match post {
        Ok(post) => Ok(format!(
            "<div class=\"content-embed content-embed-post content-embed-moment content-embed-{align}\">{}</div>\n",
            card(&url, post)
        )),
        Err(error) => Ok(unavailable("moment", &align, &url, Some(&url), error)),
    }
}

fn card(url: &str, Post { photo, facts }: &Post) -> String {
    let title = encode_quoted_attribute(&photo.title);
    let story = photo.description.as_deref().map_or_else(String::new, |text| {
        format!(
            "<div class=\"post-text\"><p class=\"tweet-body post-text-content\" dir=\"auto\">{}</p></div>",
            encode_text(text)
        )
    });
    let facts: Vec<_> = [
        facts.place.as_deref(),
        Some(&facts.time),
        facts.camera.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect();
    format!(
        "<article class=\"tweet-post photo-post\" data-portrait=\"{}\"><a href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\"><img src=\"{ORIGIN}{}\" alt=\"{title}\" width=\"{}\" height=\"{}\" loading=\"lazy\" referrerpolicy=\"no-referrer\" /></a><div><strong>{title}</strong>{story}<footer class=\"tweet-date\">{}</footer></div></article>",
        photo.height > photo.width,
        encode_quoted_attribute(&photo.thumbnail_url),
        photo.width,
        photo.height,
        encode_text(&facts.join(" · ")),
    )
}
