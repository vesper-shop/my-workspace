use super::*;

#[test]
fn twitter_cards() {
    let mut data = Data::default();
    let url = "https://x.com/example/status/12345";
    data.tweets.insert(
        url.to_owned(),
        Ok(serde_json::from_str(include_str!(
            "../../../link-preview/tests/fixtures/tweet.json"
        ))
        .unwrap()),
    );
    let source = "url: https://twitter.com/Example/status/12345?s=20\nalign: narrow";
    let html = render(TWITTER, source, &data).unwrap().unwrap();
    assert!(html.contains("content-embed-narrow"));
    assert!(html.contains("tweet-header"));
    assert!(html.contains("Landscape"));
    assert!(html.contains("tweet-quote"));
    assert!(html.contains("<div class=\"tweet-media\" data-count=\"1\">"));
    assert!(html.contains("alt=\"Landscape\" width=\"1600\" height=\"900\""));
    assert!(html.contains("<div class=\"post-text\"><p class=\"tweet-body post-text-content\""));
    assert!(html.contains("aria-label=\"View post on X\"><svg viewBox=\"0 0 24 24\""));
    assert_eq!(html.matches("tweet-brand").count(), 1);
    assert_eq!(html.matches("tweet-date").count(), 1);
    assert!(html.contains("Sep 25, 2026"));
    assert!(html.contains("&lt;Alice&gt;"));
    assert!(html.contains("hello &amp; world\nnext"));
    assert!(html.contains(&format!("href=\"{url}\"")));
    data.tweets
        .insert(url.to_owned(), Err("Twitter request timed out".to_owned()));
    assert!(
        render(TWITTER, source, &data)
            .unwrap()
            .unwrap()
            .contains("Twitter request timed out")
    );
    for source in [
        "url: https://x.com/a/status/1\nscript: true",
        "url: https://x.com/a/status/1\nurl: https://x.com/b/status/2",
        "url: https://x.com/a/status/1\nalign: center",
    ] {
        assert!(render(TWITTER, source, &data).is_err());
    }
}

#[test]
fn telegram_cards() {
    use link_preview::telegram::{Post, Text};
    let mut data = Data::default();
    let url = "https://t.me/example_channel/42";
    data.telegram_posts.insert(
        url.to_owned(),
        Ok(Post {
            url: url.to_owned(),
            channel: "<Example>".to_owned(),
            avatar: None,
            text: vec![
                Text::Text("Hello & ".to_owned()),
                Text::Link {
                    href: "https://example.org/a?b=1&c=2".to_owned(),
                    value: "link".to_owned(),
                },
                Text::Break,
                Text::Text("next".to_owned()),
            ],
            photos: vec!["https://cdn.example.org/photo.jpg".to_owned()],
            date: "2024-06-30T08:48:04+02:00".to_owned(),
            views: Some("3.9K".to_owned()),
        }),
    );
    let source = "url: https://telegram.me/s/Example_Channel/42\nalign: narrow";
    assert!(
        references(&format!("```embed:telegram\n{source}\n```"))
            .unwrap()
            .telegram_posts
            .contains(url)
    );
    let html = render(TELEGRAM, source, &data).unwrap().unwrap();
    assert!(html.contains("content-embed-telegram content-embed-narrow"));
    assert!(html.contains("<strong>&lt;Example&gt;</strong>"));
    assert!(html.contains("@example_channel"));
    assert!(html.contains("Hello &amp; <a href=\"https://example.org/a?b=1&amp;c=2\""));
    assert!(html.contains("link</a>\nnext"));
    assert!(html.contains("06:48 UTC · Jun 30, 2024"));
    assert!(html.contains("3.9K views"));
    assert!(html.contains("cdn.example.org/photo.jpg"));
    assert!(html.contains("<div class=\"tweet-media\" data-count=\"1\">"));
    assert!(html.contains("aria-label=\"View post on Telegram\"><svg"));
    data.telegram_posts.insert(
        url.to_owned(),
        Err("Telegram post is unavailable".to_owned()),
    );
    let html = render(TELEGRAM, source, &data).unwrap().unwrap();
    assert!(html.contains("Telegram post is unavailable"));
    assert!(html.contains(&format!("href=\"{url}\"")));
    for source in [
        "url: https://t.me/example_channel/42\nscript: true",
        "url: https://t.me/c/123/42",
        "url: https://t.me/example_channel/42\nalign: center",
    ] {
        assert!(render(TELEGRAM, source, &data).is_err());
    }
}

fn tweet(change: impl FnOnce(&mut serde_json::Value)) -> Result<String, EmbedError> {
    let mut post = serde_json::from_str(include_str!(
        "../../../link-preview/tests/fixtures/tweet.json"
    ))
    .unwrap();
    change(&mut post);
    let url = "https://x.com/example/status/12345";
    let mut data = Data::default();
    data.tweets
        .insert(url.to_owned(), Ok(serde_json::from_value(post).unwrap()));
    render(TWITTER, &format!("url: {url}"), &data).map(Option::unwrap)
}

#[test]
fn twitter_media() {
    let html = tweet(|post| {
        post["media"]["all"] = serde_json::json!([{
            "type": "video",
            "thumbnail_url": "https://pbs.twimg.com/poster.jpg",
            "width": 1280,
            "height": 720,
            "formats": [
                {"url": "https://video.twimg.com/play.m3u8", "container": "m3u8"},
                {"url": "https://video.twimg.com/small.mp4", "container": "mp4", "codec": "h264", "bitrate": 256000},
                {"url": "https://video.twimg.com/large.mp4", "container": "mp4", "codec": "h264", "bitrate": 2176000}
            ]
        }]);
    })
    .unwrap();
    assert!(html.contains("content-embed-media tweet-video"));
    assert!(html.contains("<source src=\"https://video.twimg.com/large.mp4\""));
    let html = tweet(|post| post["author"]["avatar_url"] = "javascript:alert(1)".into()).unwrap();
    assert!(html.contains("role=\"status\">Twitter preview contains an invalid media URL</p>"));
    assert!(!html.contains("javascript:"));
}

#[test]
fn twitter_text() {
    let text = "😀 A &amp; B &lt;script&gt; https://t.co/example #开源 @alice";
    let position = |part: &str| {
        let start = text[..text.find(part).unwrap()].chars().count();
        [start, start + part.chars().count()]
    };
    let html = tweet(|post| {
        post["raw_text"] = serde_json::json!({
            "text": text,
            "display_text_range": [0, text.chars().count()],
            "facets": [
                {"type": "mention", "indices": position("@alice"), "original": "alice", "id": "1"},
                {"type": "hashtag", "indices": position("#开源"), "original": "开源"},
                {"type": "url", "indices": position("https://t.co/example"), "original": "https://t.co/example", "replacement": "https://example.com", "display": "example.com"},
                {"type": "bold", "indices": [0, 1]}
            ]
        });
    })
    .unwrap();
    for part in [
        "😀 A &amp; B &lt;script&gt; <a href=\"https://example.com\"",
        ">example.com</a> <a href=\"https://x.com/hashtag/%E5%BC%80%E6%BA%90\"",
        ">#开源</a> <a href=\"https://x.com/alice\"",
    ] {
        assert!(html.contains(part), "{part}\n{html}");
    }
    let html = tweet(|post| post["raw_text"]["display_text_range"] = serde_json::json!([0, 99]));
    assert!(
        html.unwrap()
            .contains("role=\"status\">Twitter preview contains an invalid text range</p>")
    );
}

#[test]
fn memo_cards() {
    let source = "url: https://memos.you-find.me/memo/a-1\nalign: narrow";
    let url = "https://memos.kawa.ee/memo/a-1".to_owned();
    assert!(
        references(&format!("```embed:memos\n{source}\n```"))
            .unwrap()
            .memos
            .contains(&url)
    );
    let mut data = Data::default();
    data.memos.insert(
        url.clone(),
        Ok(Memo {
            html: "<p>Hello <strong>memo</strong></p>".to_owned(),
            date: "2026-05-12T00:49:41.735Z".to_owned(),
        }),
    );
    let html = render(MEMOS, source, &data).unwrap().unwrap();
    assert!(html.contains("content-embed-memos content-embed-narrow"));
    assert!(html.contains("<p>Hello <strong>memo</strong></p>"));
    assert!(html.contains(&format!("href=\"{url}\"")));
    assert!(html.contains("00:49 UTC · May 12, 2026"));
    data.memos.insert(url, Err("memo is private".to_owned()));
    let html = render(MEMOS, source, &data).unwrap().unwrap();
    assert!(html.contains("role=\"status\">memo is private</p>"));
}

#[test]
fn photo_cards() {
    let source = "url: https://moment.you-find.me/?photo=b-2";
    let url = "https://moment.kawa.ee/?photo=b-2".to_owned();
    assert!(
        references(&format!("```embed:moment\n{source}\n```"))
            .unwrap()
            .photos
            .contains(&url)
    );
    let mut data = Data::default();
    data.photos.insert(
        url.clone(),
        Ok(serde_json::from_value(serde_json::json!({
            "photo": {
                "title": "<Bridge>",
                "description": null,
                "width": 3000,
                "height": 4000,
                "thumbnailUrl": "/api/photos/b-2/thumb?v=1"
            },
            "facts": {"place": "Bath", "time": "June 17, 2026", "camera": null}
        }))
        .unwrap()),
    );
    let html = render(MOMENT, source, &data).unwrap().unwrap();
    assert!(html.contains("data-portrait=\"true\""));
    assert!(html.contains(&format!("href=\"{url}\"")));
    assert!(html.contains("src=\"https://moment.kawa.ee/api/photos/b-2/thumb?v=1\""));
    assert!(html.contains("<strong>&lt;Bridge&gt;</strong>"));
    assert!(html.contains("Bath · June 17, 2026</footer>"));
}

#[test]
fn renders_repository_data() {
    let mut data = Data::default();
    data.repositories.insert(
        "canmi21/seam".to_owned(),
        Ok(::github::RepositorySnapshot {
            full_name: "canmi21/seam".to_owned(),
            description: "A typed seam".to_owned(),
            owner_avatar_url: "https://avatars.example/canmi21".to_owned(),
            language: "Rust".to_owned(),
            stars: 21,
            forks: 3,
            open_issues: 2,
            default_branch: "main".to_owned(),
            updated_at: "2026-09-01T00:00:00Z".to_owned(),
            url: "https://github.com/canmi21/seam".to_owned(),
        }),
    );
    let html = render(GITHUB, "repo: canmi21/seam\nalign: left", &data)
        .expect("valid repository embed")
        .expect("registered embed");
    assert!(html.contains("content-embed-left"));
    assert!(html.contains(">21</span>"));
    assert!(html.contains(">2</span>"));
    data.repositories.insert(
        "canmi21/seam".to_owned(),
        Err("GitHub rate limit <exceeded>".to_owned()),
    );
    let html = render(GITHUB, "repo: canmi21/seam", &data)
        .unwrap()
        .unwrap();
    assert!(html.contains("<a href=\"https://github.com/canmi21/seam\""));
    assert!(html.contains("role=\"status\">GitHub rate limit &lt;exceeded&gt;</p>"));
}

#[test]
fn renders_stock_chart() {
    let mut data = Data::default();
    data.stocks.insert(
        "AAPL".to_owned(),
        Ok(market_data::stocks::StockSeries {
            symbol: "AAPL".to_owned(),
            name: "Apple Inc.".to_owned(),
            currency: "USD".to_owned(),
            exchange: "NMS".to_owned(),
            price: 231.4,
            change: 2.1,
            change_percent: 0.92,
            points: vec![
                market_data::stocks::StockPoint {
                    timestamp: 1,
                    close: 220.0,
                },
                market_data::stocks::StockPoint {
                    timestamp: 2,
                    close: 226.0,
                },
                market_data::stocks::StockPoint {
                    timestamp: 3,
                    close: 231.4,
                },
            ],
        }),
    );
    let html = render(STOCK, "code: AAPL\nalign: right", &data)
        .expect("valid stock embed")
        .expect("registered embed");
    assert!(html.contains("content-embed-right content-embed-up"));
    assert!(html.contains("class=\"content-stock-area\""));
    assert!(html.contains(" C"));
    assert!(html.contains("<circle class=\"content-stock-end\""));
    data.stocks
        .insert("AAPL".to_owned(), Err("market closed".to_owned()));
    let html = render(STOCK, "code: AAPL", &data).unwrap().unwrap();
    assert!(html.contains(
        "<strong>AAPL</strong><p class=\"content-embed-error\" role=\"status\">market closed</p>"
    ));
}

#[test]
fn renders_link_cards() {
    let mut data = Data::default();
    data.links.insert(
        "https://example.com".to_owned(),
        Ok(link_preview::LinkMetadata {
            url: "https://example.com/?a=1&b=2".to_owned(),
            title: "<script>alert(1)</script>".to_owned(),
            description: "A & B".to_owned(),
            site_name: "Example".to_owned(),
            image: None,
        }),
    );
    let html = render(LINK, "url: https://example.com\nalign: left", &data)
        .unwrap()
        .unwrap();
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains("A &amp; B"));
    assert!(html.contains("href=\"https://example.com/?a=1&amp;b=2\""));
    assert!(!html.contains("<img"));
    assert!(
        render("text", "https://example.com", &data)
            .unwrap()
            .is_none()
    );
    assert!(render(LINK, "url: https://example.com\nimage: injected", &data).is_err());
}

#[test]
fn renders_media() {
    let data = Data::default();
    let audio = render(
        MEDIA,
        "type: audio\nsrc: ./media/片段 one.mp3\ntitle: A & B\ncaption: <script>literal</script>",
        &data,
    )
    .unwrap()
    .unwrap();
    assert!(audio.contains("<audio controls preload=\"none\""));
    assert!(audio.contains("src=\"./media/%E7%89%87%E6%AE%B5%20one.mp3\""));
    assert!(audio.contains("aria-label=\"A &amp; B\""));
    assert!(audio.contains("<figcaption>&lt;script&gt;literal&lt;/script&gt;</figcaption>"));
    assert!(!audio.contains("autoplay"));
    let video = render(MEDIA, "type: video\nsrc: https://example.com/watch.mp4?a=1&b=2#t=5\nposter: ../media/cover.jpg\nalign: left", &data).unwrap().unwrap();
    assert!(video.contains("content-embed-left"));
    assert!(
        video
            .contains("<video controls preload=\"none\" playsinline poster=\"../media/cover.jpg\"")
    );
    assert!(video.contains("watch.mp4?a=1&amp;b=2#t=5"));
}

#[test]
fn rejects_invalid_media() {
    let data = Data::default();
    for fields in [
        "type: image\nsrc: photo.png",
        "type: audio",
        "src: media.mp4",
        "type: audio\nsrc: a.mp3\nposter: cover.jpg",
        "type: video\nsrc: a.mp4\nautoplay: true",
        "type: video\nsrc: a.mp4\nsrc: b.mp4",
        "type: video\nsrc: a.mp4\nalign: center",
    ] {
        assert!(render(MEDIA, fields, &data).is_err(), "{fields}");
    }
    for src in [
        "javascript:alert(1)",
        "data:audio/mpeg;base64,abcd",
        "file:///tmp/a.mp3",
        "/Users/name/a.mp3",
        "//example.com/a.mp3",
        "C:\\media\\a.mp3",
        "https://user:secret@example.com/a.mp3",
        "~/Music/a.mp3",
        "a.mp3#fragment",
        "https://",
        "https://example.com/\u{0000}a.mp3",
    ] {
        assert!(
            render(MEDIA, &format!("type: audio\nsrc: {src}"), &data).is_err(),
            "{src}"
        );
        assert!(
            render(
                MEDIA,
                &format!("type: video\nsrc: a.mp4\nposter: {src}"),
                &data
            )
            .is_err(),
            "poster: {src}"
        );
    }
}

#[test]
fn previews_video() {
    let data = Data::default();
    let preview = render(MEDIA, "type: video\nsrc: ./video.mp4", &data)
        .unwrap()
        .unwrap();
    assert!(preview.contains("src=\"./video.mp4#t=0.001\""));
    assert!(preview.contains("controls preload=\"metadata\" playsinline"));
    assert!(preview.contains("href=\"./video.mp4\""));
    assert!(!preview.contains("autoplay"));
    let poster = render(
        MEDIA,
        "type: video\nsrc: ./video.mp4\nposter: ./cover.jpg",
        &data,
    )
    .unwrap()
    .unwrap();
    assert!(poster.contains("src=\"./video.mp4\""));
    assert!(poster.contains("poster=\"./cover.jpg\""));
    assert!(poster.contains("preload=\"none\""));
    let timed = render(
        MEDIA,
        "type: video\nsrc: https://example.com/demo.mp4#t=5,10",
        &data,
    )
    .unwrap()
    .unwrap();
    assert!(timed.contains("src=\"https://example.com/demo.mp4#t=5,10\""));
    assert!(!timed.contains("0.001"));
}

#[test]
fn resolves_github_media() {
    let data = Default::default();
    for (source, expected) in [
        (
            "https://github.com/Pleasurecruise/pleasure1234/blob/main/public/cat.mp3",
            "https://raw.githubusercontent.com/Pleasurecruise/pleasure1234/main/public/cat.mp3",
        ),
        (
            "https://github.com/a/b/blob/feature/audio/my%20clip.mp3?raw=true#t=5",
            "https://raw.githubusercontent.com/a/b/feature/audio/my%20clip.mp3#t=5",
        ),
        (
            "https://github.com/a/b/releases/download/v1/song.mp3",
            "https://github.com/a/b/releases/download/v1/song.mp3",
        ),
        (
            "https://github.com.example.com/a/b/blob/main/song.mp3",
            "https://github.com.example.com/a/b/blob/main/song.mp3",
        ),
        (
            "https://github.com/a/b/blob/main",
            "https://github.com/a/b/blob/main",
        ),
    ] {
        let html = render(MEDIA, &format!("type: audio\nsrc: {source}"), &data)
            .unwrap()
            .unwrap();
        assert!(html.contains(&format!("src=\"{expected}\"")), "{html}");
    }
}

#[test]
fn requires_article_index() {
    for source in [
        "id: article-123\ntitle: Custom",
        "url: https://example.com/story\ntitle: Custom\ndescription: Summary",
    ] {
        let html = render(ARTICLE, source, &Data::default()).unwrap().unwrap();
        assert!(html.contains("aria-disabled=\"true\""));
        assert!(!html.contains("href="));
        assert!(!html.contains("Custom"));
    }
}

#[test]
fn rejects_invalid_targets() {
    for fields in [
        "id: one\nurl: https://example.com",
        "id: ../other",
        "id: one?secret",
        "id: one%2Ftwo",
        "id: .",
        "url: javascript:alert(1)",
        "url: //example.com",
        "url: https://user:password@example.com",
        "url: /articles/one",
        "id: one\nextra: ignored",
        "id: one\nid: two",
        "description: Missing target",
    ] {
        assert!(
            render(
                "embed:article",
                &format!("title: Story\n{fields}"),
                &Data::default()
            )
            .is_err(),
            "{fields}"
        );
    }
}

#[test]
fn overrides_article_metadata() {
    let mut data = Data::default();
    data.articles.insert(
        "article-123".to_owned(),
        ArticleMetadata {
            href: None,
            title: "Automatic <title>".to_owned(),
            description: "Automatic & summary".to_owned(),
        },
    );
    let html = render(ARTICLE, "id: article-123", &data).unwrap().unwrap();
    assert!(html.contains("Automatic &lt;title&gt;"));
    assert!(html.contains("Automatic &amp; summary"));
    let html = render(ARTICLE, "id: article-123\ntitle: Custom", &data)
        .unwrap()
        .unwrap();
    assert!(html.contains("<strong>Custom</strong>"));
    assert!(html.contains("Automatic &amp; summary"));
    let html = render(
        ARTICLE,
        "id: article-123\ndescription: Custom summary",
        &data,
    )
    .unwrap()
    .unwrap();
    assert!(html.contains("Automatic &lt;title&gt;"));
    assert!(html.contains("Custom summary"));
    assert_eq!(
        article_ids(
            "```embed:article\nid: article-123\n```\n\n```embed:article\nid: article-123\n```"
        )
        .unwrap(),
        ["article-123"]
    );
}

#[test]
fn disables_missing_articles() {
    for fields in ["id: article-123", "url: https://example.com/story"] {
        let html = render(ARTICLE, fields, &Data::default()).unwrap().unwrap();
        assert!(html.contains("<div class="));
        assert!(html.contains("Article not found in the article list"));
    }
}

#[test]
fn renders_article_lists() {
    let url = "https://blog.kawa.ee/articles/11111111-1111-4111-8111-111111111111";
    let mut data = Data::default();
    data.articles.insert(
        url.to_owned(),
        ArticleMetadata {
            href: Some("/articles/article-id".to_owned()),
            title: "Real <title>".to_owned(),
            description: "Real & description".to_owned(),
        },
    );
    let source = format!("{url}\n- https://example.com/unavailable\n{url}");
    let html = render(ARTICLE, &source, &data).unwrap().unwrap();
    assert_eq!(html.matches("<li>").count(), 3);
    assert_eq!(html.matches("Real &lt;title&gt;").count(), 2);
    assert!(html.contains("Real &amp; description"));
    assert!(html.contains("href=\"/articles/article-id\""));
    assert!(!html.contains("<strong>https://"));
    assert!(html.contains("Article not found in the article list"));
    assert!(render("text", &source, &data).unwrap().is_none());
    let document =
        format!("[ordinary](https://example.com/ordinary)\n\n```embed:article\n{source}\n```");
    assert_eq!(
        article_urls(&document).unwrap(),
        [url, "https://example.com/unavailable"]
    );
    assert!(article_ids(&document).unwrap().is_empty());
}

#[test]
fn rejects_invalid_lists() {
    for source in [
        "",
        "javascript:alert(1)",
        "https://user:pass@example.com",
        "https://example.com prose",
        "https://example.com\nid: mixed",
    ] {
        assert!(
            render(ARTICLE, source, &Data::default()).is_err(),
            "{source}"
        );
    }
    assert!(
        render(
            ARTICLE,
            &vec!["https://example.com"; 51].join("\n"),
            &Data::default()
        )
        .is_err()
    );
}

#[test]
fn aligns_article_cards() {
    let mut data = Data::default();
    data.articles.insert(
        "article-123".to_owned(),
        ArticleMetadata {
            href: Some("/articles/article-123".to_owned()),
            title: "Known article".to_owned(),
            description: "Summary".to_owned(),
        },
    );
    for align in ["left", "right", "wide", "narrow"] {
        let source = format!("align: {align}\nid: article-123");
        let html = render(ARTICLE, &source, &data).unwrap().unwrap();
        assert!(html.contains(&format!("content-embed-{align}\"")));
        assert!(html.contains("href=\"/articles/article-123\""));
        assert_eq!(
            article_ids(&format!("```embed:article\n{source}\n```")).unwrap(),
            ["article-123"]
        );
        let source =
            format!("align: \"{align}\"\nhttps://example.com/story\n- https://example.com/second");
        let html = render(ARTICLE, &source, &data).unwrap().unwrap();
        assert!(html.starts_with(&format!(
            "<ul class=\"content-article-list content-embed-{align}\">"
        )));
        assert_eq!(html.matches("<li>").count(), 2);
        let document = format!("```embed:article\n{source}\n```");
        assert_eq!(
            article_urls(&document).unwrap(),
            ["https://example.com/story", "https://example.com/second"]
        );
        assert!(article_ids(&document).unwrap().is_empty());
        for kind in ["audio", "video"] {
            let html = render(
                MEDIA,
                &format!("type: {kind}\nsrc: https://example.com/media\nalign: {align}"),
                &data,
            )
            .unwrap()
            .unwrap();
            assert!(html.contains(&format!("content-embed-{align}")));
        }
    }
    for source in [
        "align: narrow",
        "align: center\nhttps://example.com",
        "align: narrow\nalign: left\nhttps://example.com",
        "id: article-123\nalign: center",
    ] {
        assert!(render(ARTICLE, source, &data).is_err(), "{source}");
    }
}

#[test]
fn collects_custom_articles() {
    let source = "```embed:article\nid: article-123\ntitle: Custom\ndescription: Summary\n```";
    assert_eq!(article_ids(source).unwrap(), ["article-123"]);
}

#[test]
fn finds_footnote_articles() {
    let source = "Text[^note]\n\n[^note]:\n    ```embed:article\n    https://blog.kawa.ee/articles/example\n    ```\n";
    assert_eq!(
        super::article_urls(source).unwrap(),
        ["https://blog.kawa.ee/articles/example"]
    );
}

#[test]
fn reference_validation() {
    for source in [
        "```embed:github\nrepo: owner/repo\nalign: invalid\n```",
        "```embed:github\nrepo: owner/repo\nextra: invalid\n```",
        "```embed:stock\ncode: MSFT\nextra: invalid\n```",
        "```embed:stock\ncode: MSFT\nalign: invalid\n```",
        "```embed:unknown\n```",
    ] {
        let result = super::references(source);
        assert!(matches!(
            result,
            Err(EmbedError::InvalidAlignment(_))
                | Err(EmbedError::UnknownField { .. })
                | Err(EmbedError::UnsupportedKind(_))
        ));
    }
    let source =
        "```embed:github\nrepo: owner/repo\n```\n\n```embed:architecture\nnot a diagram\n```";
    assert!(super::references(source).is_err());
}

#[test]
fn matches_document_contract() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/document-embeds.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let kind = case["kind"].as_str().unwrap();
        let source = case["source"].as_str().unwrap();
        let valid = case["valid"].as_bool().unwrap();
        let rendered = super::render(kind, source, &super::Data::default());
        assert_eq!(rendered.is_ok(), valid, "{kind}: {source}: {rendered:?}");
        if valid {
            let html = rendered.unwrap().unwrap();
            assert!(!html.contains("<script>"));
            assert!(html.contains("content-embed-"));
        }
    }
}

#[test]
fn preserves_document_text() {
    let quote = super::render(
        "embed:quote",
        "author: A & B\nurl: https://example.com\n---\nFirst\n\n<script>text</script>",
        &super::Data::default(),
    )
    .unwrap()
    .unwrap();
    assert!(quote.contains("First\n\n&lt;script&gt;text&lt;/script&gt;"));
    assert!(quote.contains("cite=\"https://example.com/\""));
    let diff = super::render(
        "embed:diff",
        "title: Markers\n---\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n--- old\n+++ new",
        &super::Data::default(),
    )
    .unwrap()
    .unwrap();
    assert!(diff.contains("class=\"diff-remove\">--- old"));
    assert!(diff.contains("class=\"diff-add\">+++ new"));
}

#[test]
fn validates_annotations() {
    let source = "mark: 内容优先\nnote: <说明>\ncolor: red\nurl: https://example.com/source\n---\n我的博客坚持内容优先。";
    let html = render("embed:annotation", source, &Data::default())
        .unwrap()
        .unwrap();
    assert!(html.contains("我的博客坚持<mark class=\"annotation-mark\">内容优先</mark>。"));
    assert!(html.contains("annotation-anchor annotation-red"));
    assert!(html.contains("<figcaption class=\"annotation-note\"><svg viewBox=\"0 0 44 30\" aria-hidden=\"true\"><path d=\"\"/></svg><a href="));
    assert!(html.contains("&lt;说明&gt;</a>"));
    for source in [
        "mark: aa\nnote: note\n---\naaa",
        "mark: missing\nnote: note\n---\ntext",
        "mark: a\nnote: note\ncolor: pink\n---\na",
        "mark: a\nnote: note\nurl: javascript:alert(1)\n---\na",
        "mark: a\nnote: note\nurl: https://user:pass@example.com\n---\na",
        "mark: a\nnote: note\nnote: duplicate\n---\na",
    ] {
        assert!(
            render("embed:annotation", source, &Data::default()).is_err(),
            "{source}"
        );
    }
}

#[test]
fn validates_canvas_contract() {
    for source in [
        "flowchart LR\na --> b --> c",
        "flowchart LR\na[x[y]] --> b",
        "flowchart LR\na] --> b",
    ] {
        assert!(render("embed:architecture", source, &Data::default()).is_err());
    }
    for source in [
        "title: t\nalign: wide\nalign: left\nstep: a | b\nstep: c | d",
        "title: t\nstep: a |\nstep: c | d",
        "title: \nstep: a | b\nstep: c | d",
    ] {
        assert!(render("embed:storyboard", source, &Data::default()).is_err());
    }
    let source = "title: t\n".to_owned() + &"step: a | b\n".repeat(7);
    assert!(render("embed:storyboard", &source, &Data::default()).is_err());
    let html = render(
        "embed:storyboard",
        "title: \"Board\"\nstep: \"One | First\"\nstep: Two | Second",
        &Data::default(),
    )
    .unwrap()
    .unwrap();
    assert!(!html.contains("&quot;"));
}

#[test]
fn collects_deduplicated_provider_references() {
    let source = "```embed:github\nrepo: owner/repo\n```\n\n```embed:github\nrepo: owner/repo\nalign: wide\n```\n\n```embed:stock\ncode: msft\n```\n\n```embed:link\nurl: https://example.com/post\n```\n\n```embed:twitter\nurl: https://twitter.com/user/status/123\n```\n\n```rust\nfn main() {}\n```";
    let references = super::references(source).unwrap();
    assert_eq!(references.repositories.len(), 1);
    assert!(references.repositories.contains("owner/repo"));
    assert!(references.stocks.contains("MSFT"));
    assert!(references.links.contains("https://example.com/post"));
    assert_eq!(references.tweets.len(), 1);
    assert!(
        super::references("plain prose")
            .unwrap()
            .repositories
            .is_empty()
    );
}
