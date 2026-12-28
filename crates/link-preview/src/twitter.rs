//! Public X / Twitter cards, without account credentials or executable embeds.
use serde::Deserialize;
use url::Url;

/// Fields consumed by the shared Markdown renderer, from FxTwitter's status API; ranges count characters.
#[derive(Debug, Deserialize)]
pub struct Post {
    pub id: String,
    pub created_timestamp: i64,
    pub raw_text: Body,
    pub author: Author,
    pub media: Attachments,
    pub quote: Option<Quote>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Quote {
    Status(Box<Post>),
    Tombstone,
}

#[derive(Debug, Deserialize)]
pub struct Body {
    pub text: String,
    pub display_text_range: [usize; 2],
    pub facets: Vec<Facet>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Facet {
    Url {
        indices: [usize; 2],
        replacement: String,
        display: String,
    },
    Mention {
        indices: [usize; 2],
        original: String,
    },
    Hashtag {
        indices: [usize; 2],
        original: String,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct Author {
    pub name: String,
    pub screen_name: String,
    pub avatar_url: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct Attachments {
    #[serde(default)]
    pub all: Vec<Media>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Media {
    Photo {
        url: String,
        #[serde(rename = "altText")]
        alt: Option<String>,
        width: u32,
        height: u32,
    },
    #[serde(alias = "gif")]
    Video {
        thumbnail_url: String,
        formats: Vec<Format>,
        width: u32,
        height: u32,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct Format {
    pub url: String,
    pub bitrate: Option<u64>,
    pub container: Option<String>,
    pub codec: Option<String>,
}

pub fn canonical_url(value: &str) -> Result<String, String> {
    let invalid = || "Twitter embed requires an HTTPS X / Twitter status URL".to_owned();
    if value
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return Err(invalid());
    }
    let url = Url::parse(value).map_err(|_| invalid())?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || !matches!(
            url.host_str(),
            Some("x.com" | "www.x.com" | "twitter.com" | "www.twitter.com" | "mobile.twitter.com")
        )
    {
        return Err(invalid());
    }
    let path = url.path().strip_suffix('/').unwrap_or(url.path());
    let parts: Vec<_> = path.split('/').collect();
    if parts.len() != 4 || !parts[0].is_empty() || parts[2] != "status" {
        return Err(invalid());
    }
    let (handle, id) = (parts[1], parts[3]);
    if !(1..=15).contains(&handle.len())
        || !handle
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        || !(1..=20).contains(&id.len())
        || id.starts_with('0')
        || !id.bytes().all(|c| c.is_ascii_digit())
    {
        return Err(invalid());
    }
    Ok(format!(
        "https://x.com/{}/status/{id}",
        handle.to_ascii_lowercase()
    ))
}

pub async fn read(value: &str) -> Result<Post, String> {
    let url = canonical_url(value)?;
    let id = url
        .rsplit('/')
        .next()
        .expect("canonical status URL has an ID");
    let body = super::fetch(
        "Twitter",
        &format!("https://api.fxtwitter.com/2/status/{id}"),
        "application/json",
    )
    .await?;
    let post = parse(&body)?;
    if post.id != id {
        return Err("Twitter preview returned a different post".to_owned());
    }
    Ok(post)
}

fn parse(body: &[u8]) -> Result<Post, String> {
    #[derive(Deserialize)]
    struct Response {
        status: Post,
    }
    let Response { status } =
        serde_json::from_slice(body).map_err(|_| "invalid Twitter preview")?;
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalizes_supported_hosts() {
        for host in [
            "x.com",
            "www.x.com",
            "twitter.com",
            "www.twitter.com",
            "mobile.twitter.com",
        ] {
            assert_eq!(
                canonical_url(&format!("https://{host}/Example/status/12345/?s=20#media")).unwrap(),
                "https://x.com/example/status/12345"
            );
        }
    }

    #[test]
    fn invalid_urls() {
        for url in [
            "https://x.com/example",
            "https://x.com/a/status/no",
            "https://x.com.evil/a/status/1",
            "http://x.com/a/status/1",
            "https://user@x.com/a/status/1",
            "https://x.com:444/a/status/1",
            "https://x.com/a/status/1/photo/1",
            "https://x.com/a/status/0",
            "https://x.com/a/status/1\n",
            "https://x.com\\a/status/1",
        ] {
            assert!(canonical_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn status_with_media_and_quote() {
        let post = format!(
            r#"{{"code":200,"status":{}}}"#,
            include_str!("../tests/fixtures/tweet.json")
        );
        let post = parse(post.as_bytes()).unwrap();
        assert_eq!(post.author.screen_name, "example");
        assert_eq!(post.media.all.len(), 1);
        assert!(matches!(post.quote, Some(Quote::Status(_))));
        assert!(parse(br#"{"code":404,"message":"NOT_FOUND"}"#).is_err());
    }
}
