//! Public Telegram channel posts read from the keyless `?embed=1` widget page.
use dom_query::{Document, NodeRef};
use std::time::Duration;
use url::Url;

pub struct Post {
    pub url: String,
    pub channel: String,
    pub avatar: Option<String>,
    pub text: Vec<Text>,
    pub photos: Vec<String>,
    pub date: String,
    pub views: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Text {
    Text(String),
    Link { href: String, value: String },
    Break,
}

pub fn canonical_url(value: &str) -> Result<String, String> {
    let invalid = || "Telegram embed requires an HTTPS public channel post URL".to_owned();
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
        || !matches!(url.host_str(), Some("t.me" | "telegram.me"))
    {
        return Err(invalid());
    }
    let path = url.path().strip_suffix('/').unwrap_or(url.path());
    let path = path
        .strip_prefix("/s")
        .filter(|rest| rest.starts_with('/'))
        .unwrap_or(path);
    let parts: Vec<_> = path.split('/').collect();
    if parts.len() != 3 || !parts[0].is_empty() {
        return Err(invalid());
    }
    let (channel, id) = (parts[1], parts[2]);
    if !(4..=32).contains(&channel.len())
        || !channel.starts_with(|c: char| c.is_ascii_alphabetic())
        || !channel
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        || !(1..=10).contains(&id.len())
        || id.starts_with('0')
        || !id.bytes().all(|c| c.is_ascii_digit())
    {
        return Err(invalid());
    }
    Ok(format!(
        "https://t.me/{}/{id}",
        channel.to_ascii_lowercase()
    ))
}

pub async fn read(value: &str) -> Result<Post, String> {
    let url = canonical_url(value)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!(
            "Vesper/",
            env!("CARGO_PKG_VERSION"),
            " (Telegram post preview)"
        ))
        .build()
        .map_err(|_| "could not create Telegram preview client")?;
    let mut response = client
        .get(&url)
        .query(&[("embed", "1"), ("mode", "tme")])
        .header(reqwest::header::ACCEPT, "text/html")
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| format!("could not fetch Telegram preview: {error}"))?;
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "could not read Telegram preview")?
    {
        if body.len() + chunk.len() > super::MAX_HTML_BYTES {
            return Err("Telegram preview exceeds 1 MiB".to_owned());
        }
        body.extend_from_slice(&chunk);
    }
    parse(&String::from_utf8_lossy(&body), url)
}

fn parse(html: &str, url: String) -> Result<Post, String> {
    let document = Document::from(html);
    if document.select(".tgme_widget_message_error").exists() {
        return Err("Telegram post is unavailable".to_owned());
    }
    let channel = document
        .select_single(".tgme_widget_message_owner_name")
        .text()
        .trim()
        .to_owned();
    let date = document
        .select_single(".tgme_widget_message_date time")
        .attr("datetime")
        .map(|value| value.trim().to_owned())
        .unwrap_or_default();
    if channel.is_empty() || date.is_empty() {
        return Err("Telegram preview is missing its channel or date".to_owned());
    }
    let public = |value: &str| super::validate_url(value).is_ok().then(|| value.to_owned());
    let avatar = document
        .select_single(".tgme_widget_message_user_photo img")
        .attr("src")
        .and_then(|value| public(&value));
    let photos = document
        .select(".tgme_widget_message_photo_wrap, .tgme_widget_message_video_thumb")
        .iter()
        .filter_map(|node| {
            let style = node.attr("style")?;
            let start = style.find("url('")? + 5;
            let end = start + style[start..].find("')")?;
            public(&style[start..end])
        })
        .collect();
    let views = document.select_single(".tgme_widget_message_views").text();
    let mut text = Vec::new();
    if let Some(body) = document.select_single(".js-message_text").nodes().first() {
        collect_text(body, &mut text);
    }
    Ok(Post {
        url,
        channel,
        avatar,
        text,
        photos,
        date,
        views: (!views.trim().is_empty()).then(|| views.trim().to_owned()),
    })
}

fn collect_text(node: &NodeRef, output: &mut Vec<Text>) {
    for child in node.children() {
        if child.is_text() {
            let value = child.text().to_string();
            if let Some(Text::Text(previous)) = output.last_mut() {
                previous.push_str(&value);
            } else {
                output.push(Text::Text(value));
            }
            continue;
        }
        if !child.is_element() {
            continue;
        }
        match child.node_name().as_deref() {
            Some("script" | "style") => {}
            Some("br") => output.push(Text::Break),
            Some("a")
                if child
                    .attr("href")
                    .is_some_and(|href| super::validate_url(&href).is_ok()) =>
            {
                output.push(Text::Link {
                    href: child.attr("href").unwrap_or_default().to_string(),
                    value: child.text().to_string(),
                });
            }
            _ => collect_text(&child, output),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalizes_public_post_urls() {
        for url in [
            "https://t.me/Example_Channel/42",
            "https://t.me/s/example_channel/42/",
            "https://telegram.me/example_channel/42?single#top",
        ] {
            assert_eq!(
                canonical_url(url).unwrap(),
                "https://t.me/example_channel/42"
            );
        }
        for url in [
            "http://t.me/example/42",
            "https://t.me/abc/42",
            "https://t.me/1example/42",
            "https://t.me/example/042",
            "https://t.me/example",
            "https://t.me/c/123456/42",
            "https://t.me.evil/example/42",
            "https://user@t.me/example/42",
            "https://t.me:444/example/42",
            "https://t.me/example/42/1",
            "https://t.me/example/42\n",
        ] {
            assert!(canonical_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn reads_widget_markup() {
        let html = r#"<div class="tgme_widget_message_user"><a href="https://t.me/example"><i class="tgme_widget_message_user_photo"><img src="https://cdn.example.org/avatar.jpg"></i></a></div>
<div class="tgme_widget_message_owner_name"><span>Example Channel</span></div>
<a class="tgme_widget_message_photo_wrap" style="width:10px;background-image:url('https://cdn.example.org/photo.jpg')"></a>
<a class="tgme_widget_message_photo_wrap" style="background-image:url('http://127.0.0.1/private.jpg')"></a>
<div class="tgme_widget_message_text js-message_text"><i class="emoji" style="background-image:url('//telegram.org/e.png')"><b>👍</b></i> Hello &amp; <a href="https://example.org/a">link</a><br/><a href="javascript:alert(1)">unsafe</a><script>x()</script></div>
<span class="tgme_widget_message_views">3.9K</span><a class="tgme_widget_message_date"><time datetime="2024-06-30T06:48:04+00:00">Jun 30</time></a>"#;
        let post = parse(html, "https://t.me/example/1".to_owned()).unwrap();
        assert_eq!(post.channel, "Example Channel");
        assert_eq!(
            post.avatar.as_deref(),
            Some("https://cdn.example.org/avatar.jpg")
        );
        assert_eq!(post.photos, ["https://cdn.example.org/photo.jpg"]);
        assert_eq!(post.views.as_deref(), Some("3.9K"));
        assert_eq!(
            post.text,
            [
                Text::Text("👍 Hello & ".to_owned()),
                Text::Link {
                    href: "https://example.org/a".to_owned(),
                    value: "link".to_owned()
                },
                Text::Break,
                Text::Text("unsafe".to_owned()),
            ]
        );
    }

    #[test]
    fn rejects_unavailable_posts() {
        let missing = r#"<div class="tgme_widget_message_error">Post not found</div>"#;
        assert!(parse(missing, String::new()).is_err());
        assert!(parse("<p>No post</p>", String::new()).is_err());
    }
}
