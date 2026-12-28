use serde::Deserialize;

pub const ORIGIN: &str = "https://moment.kawa.ee";

#[derive(Debug, Deserialize)]
pub struct Post {
    pub photo: Photo,
    pub facts: Facts,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Photo {
    pub title: String,
    pub description: Option<String>,
    pub width: u32,
    pub height: u32,
    pub thumbnail_url: String,
}

#[derive(Debug, Deserialize)]
pub struct Facts {
    pub place: Option<String>,
    pub time: String,
    pub camera: Option<String>,
}

pub fn canonical_url(value: &str) -> Result<String, String> {
    super::page_id(value, "moment", "/?photo=")
        .map(|id| format!("{ORIGIN}/?photo={id}"))
        .ok_or_else(|| format!("Moment embed requires url: {ORIGIN}/?photo=id"))
}

pub async fn read(value: &str) -> Result<Post, String> {
    let url = canonical_url(value)?.replace("/?photo=", "/api/photos/");
    let body = super::fetch("photo", &url, "application/json").await?;
    serde_json::from_slice(&body).map_err(|_| "invalid photo preview".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photo_addresses() {
        for host in ["moment.kawa.ee", "moment.you-find.me"] {
            assert_eq!(
                canonical_url(&format!("https://{host}/?photo=b-2")).unwrap(),
                "https://moment.kawa.ee/?photo=b-2"
            );
        }
        for url in [
            "https://moment.kawa.ee/atlas",
            "https://moment.kawa.ee/?photo=a&photo=b",
        ] {
            assert!(canonical_url(url).is_err(), "{url}");
        }
    }
}
