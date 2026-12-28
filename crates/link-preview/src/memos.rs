use dom_query::Document;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Memo {
    #[serde(rename = "articleBody")]
    pub source: String,
    pub date_published: String,
}

pub fn canonical_url(value: &str) -> Result<String, String> {
    super::page_id(value, "memos", "/memo/")
        .map(|id| format!("https://memos.kawa.ee/memo/{id}"))
        .ok_or_else(|| "Memos embed requires url: https://memos.kawa.ee/memo/id".to_owned())
}

pub async fn read(value: &str) -> Result<Memo, String> {
    let body = super::fetch("memo", &canonical_url(value)?, "text/html").await?;
    parse(&String::from_utf8_lossy(&body))
}

fn parse(html: &str) -> Result<Memo, String> {
    let data = Document::from(html)
        .select_single("script[type=\"application/ld+json\"]")
        .text();
    serde_json::from_str(&data).map_err(|_| "invalid memo preview".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memo_addresses() {
        for host in ["memos.kawa.ee", "memos.you-find.me"] {
            assert_eq!(
                canonical_url(&format!("https://{host}/memo/a-1")).unwrap(),
                "https://memos.kawa.ee/memo/a-1"
            );
        }
        for url in [
            "https://memos.kawa.ee/memo/",
            "https://memos.kawa.ee/memo/a/b",
            "https://memos.kawa.ee.example/memo/a",
            "http://memos.kawa.ee/memo/a",
        ] {
            assert!(canonical_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn memo_source_and_date() {
        let memo = parse(
            r#"<head><script type="application/ld+json">{"@type":"SocialMediaPosting","datePublished":"2026-05-12T00:49:41.735Z","articleBody":"Hello **memo**\n\n#daily"}</script></head>"#,
        )
        .unwrap();
        assert_eq!(memo.source, "Hello **memo**\n\n#daily");
        assert_eq!(memo.date_published, "2026-05-12T00:49:41.735Z");
        assert!(parse("<p>No memo</p>").is_err());
    }
}
