use crate::knowledge;
use md_dialect::{EmbedError, embed};
use std::collections::HashMap;

fn compile_without_data(source: &str) -> Result<knowledge::Compiled, EmbedError> {
    knowledge::compile_with(source, &embed::Data::default())
}

#[test]
fn svg_canvases() {
    let html = compile_without_data(
        r#"```embed:architecture
align: left
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 120" role="img">
<title>Request path</title><desc>A request reaches the Rust service.</desc>
<g class="node c-teal"><rect x="10" y="20" width="120" height="60" rx="10"/><text class="th" x="24" y="54">Svelte</text></g>
<path class="arr" d="M130 50 L190 50"/>
</svg>
```

```embed:storyboard
align: right
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 120" role="img">
<title>Draft sequence</title><desc>Two hand-drawn notes connected by an arrow.</desc>
<path class="note" d="M10 15 L130 13 L132 92 L8 94 Z"/>
<path class="sketch-shadow" d="M10 15 L130 13 L132 92 L8 94 Z"/>
<path class="arrow" d="M140 55 C165 42 180 68 205 52"/>
<text class="hand title" x="24" y="46">Draft</text>
</svg>
```"#,
    )
    .unwrap()
    .html;

    assert_eq!(html.matches("data-md-dialect=\"embeds\"").count(), 1);
    assert!(html.contains("svg-canvas-architecture content-embed-left"));
    assert!(html.contains("svg-canvas-storyboard content-embed-right"));
    assert!(html.contains("class=\"node c-teal\""));
    assert!(html.contains("class=\"sketch-shadow\""));
    assert!(!html.contains("language-embed"));
}

#[test]
fn structured_diagrams() {
    let html = compile_without_data(
        "```embed:architecture\nalign: wide\nflowchart LR\nClient --> API\nAPI --> Database\n```\n\n```embed:storyboard\ntitle: 发布流程\nstep: 编写 | 完成 Markdown 内容\nstep: 构建 | 编译并验证内容\nstep: 发布 | 上传生成的产物\n```",
    )
    .unwrap()
    .html;

    assert!(html.contains("svg-canvas-architecture content-embed-wide"));
    assert!(html.contains("class=\"node c-teal\""));
    assert!(html.contains(">Client</tspan>"));
    assert!(html.contains("svg-canvas-storyboard content-embed-wide"));
    assert!(html.contains("class=\"sketch-shadow\""));
    assert!(html.contains("class=\"arrow-shadow\""));
    assert!(html.contains("class=\"arrow\""));
    assert!(html.contains(">发布流程</title>"));
}

#[test]
fn rejects_invalid_content_embeds() {
    let unknown = compile_without_data("```embed:video\nurl: https://example.com\n```")
        .unwrap_err()
        .to_string();
    assert!(unknown.contains("unsupported embed kind `embed:video`"));

    let bad_repository = compile_without_data("```embed:github\nrepo: missing-owner\n```")
        .unwrap_err()
        .to_string();
    assert!(bad_repository.contains("expected `owner/name`"));

    let bad_field = compile_without_data("```embed:stock\nticker: AAPL\n```")
        .unwrap_err()
        .to_string();
    assert!(bad_field.contains("does not support field `ticker`"));

    let bad_alignment = compile_without_data(
        "```embed:architecture\nalign: center\n<svg xmlns=\"http://www.w3.org/2000/svg\"><title>A</title><desc>B</desc></svg>\n```",
    )
    .unwrap_err()
    .to_string();
    assert!(bad_alignment.contains("expected `left`, `right`, `wide`, or `narrow`"));
}

#[test]
fn compiles_headings() {
    let output = compile_without_data("# Overview\n\nText\n\n## Details\n\nMore").unwrap();
    assert!(output.html.contains("<h1 id=\"overview\">Overview</h1>"));
    assert!(output.html.contains("<h2 id=\"details\">Details</h2>"));
    assert_eq!(output.toc[0].id, "overview");
    assert_eq!(output.toc[1].depth, 2);
    assert_eq!(output.excerpt, "Overview Text Details More");
}

#[test]
fn aligns_metadata() {
    let output =
        compile_without_data("# API <em>surface</em>\n\nUse <kbd>Enter</kbd> safely.").unwrap();

    assert_eq!(output.toc[0].id, "api-em-surface-em");
    assert_eq!(output.toc[0].text, "API <em>surface</em>");
    assert!(
        output
            .html
            .contains("<h1 id=\"api-em-surface-em\">API &lt;em&gt;surface&lt;/em&gt;</h1>")
    );
    assert!(
        output
            .html
            .contains("Use &lt;kbd&gt;Enter&lt;/kbd&gt; safely.")
    );
    assert_eq!(
        output.excerpt,
        "API <em>surface</em> Use <kbd>Enter</kbd> safely."
    );
}

#[test]
fn deduplicates_headings() {
    let output = compile_without_data("# Repeat\n\n## Repeat\n\n### Repeat").unwrap();

    assert_eq!(output.toc[0].id, "repeat");
    assert_eq!(output.toc[1].id, "repeat-2");
    assert_eq!(output.toc[2].id, "repeat-3");
    assert!(output.html.contains("<h2 id=\"repeat-2\">Repeat</h2>"));
}

#[test]
fn strips_front_matter() {
    let source = "\u{feff}---  \r\ntitle: Daily\r\nsummary: Brief\r\ntags:\r\n  - newspaper\r\n  - daily\r\n---\t\r\n\r\n## Today\r\n\r\nBriefing\r\n";
    let output = compile_without_data(source).unwrap();

    assert_eq!(knowledge::body(source), "## Today\r\n\r\nBriefing");
    assert!(!output.html.contains("title: Daily"));
    assert!(output.html.contains("<h2 id=\"today\">Today</h2>"));
    assert_eq!(output.excerpt, "Today Briefing");
}

#[test]
fn indented_body() {
    let source = "---\ntitle: Example\n---\n\n    let value = 1;  \n";

    assert_eq!(knowledge::body(source), "    let value = 1;  ");
    assert!(
        compile_without_data(source)
            .unwrap()
            .html
            .contains("<pre><code>let value = 1;")
    );
}

#[test]
fn keeps_bad_front_matter() {
    assert_eq!(knowledge::body("---\nunfinished"), "---\nunfinished");
    assert_eq!(knowledge::body("# Article"), "# Article");
}

#[test]
fn renders_knowledge() {
    let output = compile_without_data(
        "> [!NOTE]\n> Keep the boundary explicit.\n\nRead [[target-article|the source]] and preserve $x^2$.",
    )
    .unwrap();

    assert!(
        output
            .html
            .contains("<div class=\"callout\" data-callout=\"note\" data-collapsible=\"false\">")
    );
    assert!(!output.html.contains("[!NOTE]"));
    assert!(
        output
            .html
            .contains("<a href=\"/articles/target-article\">the source</a>")
    );
    assert!(
        output
            .html
            .contains("<span class=\"math math-inline\">x^2</span>")
    );
}

#[test]
fn canvas_excerpt() {
    let output = compile_without_data(
        "# Design\n\nExplain the flow.\n\n```embed:storyboard\nalign: left\n<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 50\"><title>Flow</title><desc>A hand-drawn flow.</desc><path class=\"scribble\" d=\"M0 25 C20 20 40 30 60 25\"/></svg>\n```",
    )
    .unwrap();

    assert!(output.html.contains("content-embed-left"));
    assert!(output.html.contains("svg-canvas-storyboard"));
    assert_eq!(output.excerpt, "Design Explain the flow.");
}

#[test]
fn plain_embeds() {
    let output = knowledge::fallback("# Article\n\n```embed:github\nrepo: owner/repository\n```");

    assert!(output.html.contains("language-embed:github"));
    assert!(output.html.contains("repo: owner/repository"));
    assert!(!output.html.contains("content-embed-github"));
    assert_eq!(output.excerpt, "Article repo: owner/repository");
}

#[test]
fn blocks_unsafe_destinations() {
    let output = knowledge::fallback(
        "[script](JaVaScRiPt:alert(1)) ![payload](data:image/svg+xml,unsafe) [mail](mailto:me@example.com) [local](/articles/one)",
    );

    assert!(!output.html.contains("javascript:"));
    assert!(!output.html.contains("data:image"));
    assert!(output.html.contains("<a href=\"#\">script</a>"));
    assert!(output.html.contains("<img src=\"\" alt=\"payload\" />"));
    assert!(output.html.contains("href=\"mailto:me@example.com\""));
    assert!(output.html.contains("href=\"/articles/one\""));
}

#[tokio::test]
async fn media() {
    let source = "# Listen\n\nBefore.\n\n```embed:media\ntype: audio\nsrc: https://example.com/clip.mp3\ncaption: A short recording\n```\n\nAfter.";
    let knowledge = knowledge::compile(source, HashMap::new()).await.unwrap();
    let html = &knowledge.html;
    assert!(html.contains("<audio controls preload=\"none\""));
    assert!(html.contains("<figcaption>A short recording</figcaption>"));
    assert!(html.contains("<p>Before.</p>"));
    assert!(html.contains("<p>After.</p>"));
    assert_eq!(html.matches("<style data-md-dialect").count(), 1);
    assert_eq!(knowledge.toc.len(), 1);
    assert!(!knowledge.excerpt.contains("type: audio"));
    assert!(
        knowledge::fallback(source)
            .html
            .contains("language-embed:media")
    );
}

#[test]
fn heading_suffixes() {
    let output = compile_without_data("# Repeat\n\n# Repeat\n\n# Repeat-2\n\n# Repeat").unwrap();
    let ids: std::collections::HashSet<_> = output.toc.iter().map(|entry| &entry.id).collect();
    assert_eq!(ids.len(), output.toc.len());
}

#[tokio::test]
async fn front_matter_embeds() {
    let output = knowledge::compile(
        "---\n```embed:media\ntype: invalid\nsrc: https://example.com/a\n```\n---\n\n# Visible",
        HashMap::new(),
    )
    .await
    .unwrap();
    assert_eq!(output.excerpt, "Visible");
}

#[tokio::test]
async fn unindexed_shortcuts() {
    let source = "# Reading\n\n- First\n\n  ```embed:article\n  id: first-article\n  title: First article\n  ```\n\n- Second\n\n  ```embed:article\n  url: https://example.com/story\n  title: External story\n  description: External summary\n  ```";
    let knowledge = knowledge::compile(source, HashMap::new()).await.unwrap();
    let html = &knowledge.html;
    assert!(!html.contains("href="));
    assert_eq!(html.matches("aria-disabled=\"true\"").count(), 2);
    assert_eq!(html.matches("<style data-md-dialect").count(), 1);
    assert_eq!(html.matches("<li>").count(), 2);
    assert!(!html.contains("language-embed:article"));
    assert!(
        knowledge::fallback(source)
            .html
            .contains("language-embed:article")
    );
}

#[tokio::test]
async fn article_metadata() {
    let mut metadata = HashMap::new();
    metadata.insert(
        "article-123".to_owned(),
        md_dialect::ArticleMetadata {
            href: None,
            title: "Resolved article title".to_owned(),
            description: "Resolved article summary".to_owned(),
        },
    );
    let compiled = knowledge::compile("```embed:article\nid: article-123\n```", metadata)
        .await
        .unwrap();
    assert!(compiled.html.contains("Resolved article title"));
    assert!(compiled.html.contains("Resolved article summary"));
    assert!(compiled.html.contains("href=\"/articles/article-123\""));
}

#[tokio::test]
async fn url_list_cards() {
    let url = "https://knowledge.you-find.me/articles/11111111-1111-4111-8111-111111111111";
    let metadata = std::collections::HashMap::from([(
        url.to_owned(),
        md_dialect::ArticleMetadata {
            href: Some("/articles/real-id".to_owned()),
            title: "Actual title".to_owned(),
            description: "Actual description".to_owned(),
        },
    )]);
    let source = format!("[ordinary]({url})\n\n```embed:article\n{url}\n```");
    let compiled = knowledge::compile(&source, metadata).await.unwrap();
    assert!(compiled.html.contains("<strong>Actual title</strong>"));
    assert!(compiled.html.contains("Actual description"));
    assert!(compiled.html.contains("href=\"/articles/real-id\""));
    assert!(
        compiled
            .html
            .contains(&format!("href=\"{url}\">ordinary</a>"))
    );
    assert!(!compiled.html.contains("target=\"_blank\""));
}

#[tokio::test]
async fn unknown_websites() {
    let source = "```embed:article\nhttps://127.0.0.1:1/private\n```\n\n```embed:article\nurl: https://example.invalid/story\n```";
    let data = crate::providers::read(source, HashMap::new())
        .await
        .unwrap();
    assert!(data.articles.is_empty());
}

#[test]
fn reading_statistics() {
    let source = "---\ntitle: metadata not counted\n---\n# 标题 Hello\n\n正文 **world** [链接](https://example.com/long/path)\n\nhttps://example.com/bare/url\n\n![Image description](https://example.com/image.png)\n\n`inline code` $x+y$\n\n```rust\nlet code = 123;\n```\n\n```embed:media\ntype: audio\nsrc: https://example.com/audio.mp3\ncaption: hidden configuration\n```";
    let compiled = knowledge::fallback(source);
    assert_eq!(compiled.stats.word_count, 8);
    assert_eq!(compiled.stats.reading_minutes, 1);
    let plain = knowledge::fallback("co**op**erate café naïve don't 中文 e\u{301}cole");
    assert_eq!(plain.stats.word_count, 7);
}

#[tokio::test]
async fn embed_fallback_statistics() {
    let source = "# Example\n\n中文 text\n\n```embed:media\ntype: audio\nsrc: https://example.com/audio.mp3\n```";
    let enriched = knowledge::compile(source, HashMap::new()).await.unwrap();
    let plain = knowledge::fallback(source);
    assert_eq!(enriched.stats.word_count, 4);
    assert_eq!(plain.stats.word_count, enriched.stats.word_count);
    assert_eq!(plain.stats.reading_minutes, enriched.stats.reading_minutes);
}

#[test]
fn mixed_language_reading() {
    let source = format!("{} {}", "字".repeat(350), "word ".repeat(200));
    let compiled = knowledge::fallback(&source);
    assert_eq!(compiled.stats.word_count, 550);
    assert_eq!(compiled.stats.reading_minutes, 2);
    let minute = format!("{} {}", "字".repeat(175), "word ".repeat(100));
    assert_eq!(knowledge::fallback(&minute).stats.reading_minutes, 1);
    let longer = format!("字{minute}");
    assert_eq!(knowledge::fallback(&longer).stats.reading_minutes, 2);
    assert_eq!(knowledge::fallback("").stats.word_count, 0);
}

#[tokio::test]
async fn fence_newlines() {
    let patch = "title: Changes\n---\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-<old>\n+<new>";
    let source = format!(
        "~~~embed:quote\nauthor: A & B\nurl: https://example.com\n---\nFirst\n\n<script>plain text</script>\n\n~~~\n\n~~~embed:diff\n{patch}\n~~~"
    );
    let html = knowledge::compile(&source, HashMap::new())
        .await
        .unwrap()
        .html;
    assert!(html.contains("First\n\n&lt;script&gt;plain text&lt;/script&gt;\n</p>"));
    assert!(html.contains("class=\"diff-remove\">-&lt;old&gt;\n</span>"));
    assert!(html.contains("class=\"diff-add\">+&lt;new&gt;\n</span>"));
    let invalid = format!("~~~embed:diff\n{patch}\n\n~~~");
    assert!(knowledge::compile(&invalid, HashMap::new()).await.is_err());
}

#[tokio::test]
async fn bare_embed_examples() {
    let source = "```\n```embed:github\nrepo: example/source-only\n```\n```\n\n```embed:annotation\nmark: text\nnote: note\n---\nLive text.\n```";
    let knowledge = knowledge::compile(source, HashMap::new()).await.unwrap();
    assert!(knowledge.html.contains("language-markdown"));
    assert!(knowledge.html.contains("```embed:github"));
    assert!(
        knowledge
            .html
            .contains("Live <mark class=\"annotation-mark\">text</mark>.")
    );
    assert!(
        md_dialect::article_urls(
            "```\n```embed:article\nhttps://knowledge.you-find.me/articles/example\n```\n```"
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn image_shortcodes() {
    let source = "## Heading :suzume5_01:\n\n:baishengnv_117: `:suzume5_01:` $:suzume5_01:$";
    let plain = knowledge::fallback(source);
    let enriched = compile_without_data(source).unwrap();
    for article in [&plain, &enriched] {
        assert_eq!(article.html.matches("class=\"markdown-emoji\"").count(), 2);
        assert!(article.html.contains("<code>:suzume5_01:</code>"));
        assert_eq!(article.toc[0].text, "Heading :suzume5_01:");
    }
}

#[test]
fn callouts() {
    let html = compile_without_data(
        "> [!TIP]- Fold **this**\n> Hidden body\n>\n> More\n\n> [!qa] \n> Answer\n\n> [!unknown] Plain\n\n> [!NOTICE]+\n\n> Quote",
    )
    .unwrap()
    .html;

    assert!(html.contains(
        "<details class=\"callout\" data-callout=\"tip\" data-collapsible=\"true\"><summary class=\"callout-title\"><span class=\"callout-title-text\">Fold <strong>this</strong></span></summary><div class=\"callout-content\">\n<p>Hidden body</p>\n<p>More</p>\n</div></details>"
    ));
    assert!(html.contains("data-callout=\"question\""));
    assert!(html.contains("<span class=\"callout-title-text\">Question</span>"));
    assert!(html.contains("<p>Answer</p>"));
    assert!(html.contains("<blockquote>\n<p>[!unknown] Plain</p>"));
    assert!(html.contains("data-callout=\"info\" data-collapsible=\"true\" open>"));
    assert!(html.contains("<blockquote>\n<p>Quote</p>"));
}

#[test]
fn details_blocks() {
    let html = compile_without_data(
        "<details open>\n<summary>More & less</summary>\n\nBody **text**\n\n</details>\n\n<details><summary>Inline</summary>a < b</details>\n\n<div onclick=\"x()\">raw</div>\n\n<details>\n\nUnclosed",
    )
    .unwrap()
    .html;

    assert!(html.contains("<details open>\n<summary>More &amp; less</summary>"));
    assert!(html.contains("<p>Body <strong>text</strong></p>\n</details>"));
    assert!(html.contains("&lt;details&gt;&lt;summary&gt;Inline"));
    assert!(html.contains("&lt;div onclick=\"x()\"&gt;raw&lt;/div&gt;"));
    assert!(html.ends_with("<p>Unclosed</p>\n</details>"));

    let html = compile_without_data("<details>\n\nBody\n\n</details><b>x</b>\n\nAfter")
        .unwrap()
        .html;
    assert!(html.contains("&lt;/details&gt;&lt;b&gt;x&lt;/b&gt;"));
    assert!(html.ends_with("<p>After</p>\n</details>"));
}

#[test]
fn highlights_and_comments() {
    let output = compile_without_data(
        "A ==bright **bold**== and =r=red== but == spaced == and `==code==`.\n\n%%hidden\nnote%%\n\nVisible %%inline%% text ==open\n\n## Title %%x%%",
    )
    .unwrap();
    let html = output.html;

    assert!(html.contains(
        "<mark class=\"flexible-marker flexible-marker-default\">bright <strong>bold</strong></mark>"
    ));
    assert!(html.contains("<mark class=\"flexible-marker flexible-marker-red\">red</mark>"));
    assert!(html.contains("== spaced =="));
    assert!(html.contains("<code>==code==</code>"));
    assert!(!html.contains("hidden"));
    assert!(!html.contains("inline"));
    assert!(html.contains("<p>Visible  text ==open</p>"));
    assert_eq!(output.toc[0].text, "Title ");
}

#[test]
fn heading_wikilinks() {
    let html = compile_without_data(
        "[[abc#Next Step|go]] [[abc#Next Step]] [[#Local Part]] [[#]] [[a b]]",
    )
    .unwrap()
    .html;

    assert!(html.contains("<a href=\"/articles/abc#next-step\">go</a>"));
    assert!(html.contains("<a href=\"/articles/abc#next-step\">abc#Next Step</a>"));
    assert!(html.contains("<a href=\"#local-part\">Local Part</a>"));
    assert!(!html.contains("[[#]]") && !html.contains("href=\"#\""));
    assert!(html.contains("<a href=\"/articles/a%20b\">a b</a>"));
}

#[test]
fn image_galleries() {
    let html = compile_without_data(
        "![Cat|300x200](https://example.com/a.png \"A cat\")\n\n![Dog|blur](https://example.com/b.png)\n![|120](https://example.com/c.png)\n\nText ![inline|50](https://example.com/d.png)\n\n![Solo](javascript:x)",
    )
    .unwrap()
    .html;

    assert!(html.contains("<div class=\"image-gallery\" data-layout=\"stack\" data-count=\"3\"><div class=\"image-gallery-cell\" data-depth=\"0\"><figure class=\"markdown-figure\"><img src=\"https://example.com/a.png\" alt=\"Cat\" title=\"A cat\" width=\"300\" height=\"200\""));
    assert!(html.contains("<figcaption>A cat</figcaption>"));
    assert!(html.contains("<div class=\"image-gallery-cell\" data-depth=\"1\"><label class=\"image-gallery-reveal\"><input type=\"checkbox\" />"));
    assert!(html.contains("</label><figure class=\"markdown-figure\" data-blur=\"true\">"));
    assert!(html.contains("<figcaption>Dog</figcaption>"));
    assert!(html.contains("alt=\"\" width=\"120\""));
    assert!(html.contains("alt=\"inline|50\""));
    assert!(html.contains(
        "data-layout=\"single\" data-count=\"1\"><div class=\"image-gallery-cell\"><figure class=\"markdown-figure\"><img src=\"\" alt=\"Solo\""
    ));

    let grid = (0..11)
        .map(|index| format!("![{index}](https://example.com/{index}.png)"))
        .collect::<Vec<_>>()
        .join("\n");
    let html = compile_without_data(&grid).unwrap().html;
    assert!(html.contains("data-layout=\"grid\" data-count=\"11\""));
    assert_eq!(html.matches("data-more=").count(), 1);
    assert!(html.contains("<div class=\"image-gallery-cell\" data-more=\"+2\"><figure class=\"markdown-figure\"><img src=\"https://example.com/8.png\""));
    assert!(!html.contains("data-depth"));
}

#[test]
fn provider_failures_stay_inside_their_card() {
    let mut data = embed::Data::default();
    data.links.insert(
        "https://example.com/slow".to_owned(),
        Err("request timed out".to_owned()),
    );
    let html = knowledge::compile_with(
        "```embed:link\nurl: https://example.com/slow\n```\n\n```embed:annotation\nmark: kept\nnote: note\n---\nStill kept.\n```",
        &data,
    )
    .unwrap()
    .html;
    assert!(html.contains("role=\"status\">request timed out</p>"));
    assert!(html.contains("<mark class=\"annotation-mark\">kept</mark>"));
}
