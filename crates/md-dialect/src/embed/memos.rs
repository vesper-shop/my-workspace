use super::{Data, EmbedError, align, post_time, reject_unknown, required, unavailable};
use std::collections::HashMap;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

pub struct Memo {
    pub html: String,
    pub date: String,
}

pub(super) fn parse(mut fields: HashMap<&str, &str>) -> Result<(String, String), EmbedError> {
    reject_unknown("embed:memos", &fields, &["url", "align"])?;
    let url = required(&mut fields, "memos", "url")?;
    let url = link_preview::memos::canonical_url(url).map_err(EmbedError::Data)?;
    Ok((url, align(&mut fields)?.to_owned()))
}

pub(super) fn render(fields: HashMap<&str, &str>, data: &Data) -> Result<String, EmbedError> {
    let (url, align) = parse(fields)?;
    let memo = data
        .memos
        .get(&url)
        .ok_or_else(|| EmbedError::MissingData {
            kind: "memos",
            id: url.clone(),
        })?;
    match memo
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|memo| card(&url, memo))
    {
        Ok(card) => Ok(format!(
            "<div class=\"content-embed content-embed-post content-embed-memos content-embed-{align}\">{card}</div>\n"
        )),
        Err(error) => Ok(unavailable("memos", &align, &url, Some(&url), &error)),
    }
}

fn card(url: &str, Memo { html, date }: &Memo) -> Result<String, String> {
    let date = OffsetDateTime::parse(date, &Rfc3339)
        .map_err(|_| "Memo contains an invalid date".to_owned())?;
    Ok(format!(
        "<article class=\"tweet-post\"><header class=\"tweet-header\"><a class=\"tweet-author\" href=\"https://memos.kawa.ee/\" target=\"_blank\" rel=\"noopener noreferrer\"><img src=\"https://memos.kawa.ee/apple-touch-icon.png\" alt=\"\" loading=\"lazy\" referrerpolicy=\"no-referrer\" /><span><strong>My Memos</strong><span>memos.kawa.ee</span></span></a></header><div class=\"post-text\"><div class=\"memo-body post-text-content\" dir=\"auto\">{html}</div></div><footer class=\"tweet-date\"><a href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a></footer></article>",
        post_time(date)?
    ))
}
