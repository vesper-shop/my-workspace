use super::{ApiError, Client, VESPER_API, identity, resource_url, send};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

mod exif;
mod media;

pub(super) use media::Error as MediaError;

pub const KEY_PREFIX: &str = "img/vesper/";

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Geo {
    pub lat: f64,
    pub lng: f64,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Exif {
    camera: Option<String>,
    lens: Option<String>,
    focal_length: Option<f64>,
    focal_length35: Option<u32>,
    f_number: Option<f64>,
    exposure: Option<f64>,
    exposure_bias: Option<f64>,
    iso: Option<u32>,
    film: Option<String>,
}

impl Exif {
    fn settings(&self) -> Vec<String> {
        let short = |value: f64| format!("{value:.1}").trim_end_matches(".0").to_owned();
        let focal = match self.focal_length35 {
            Some(focal) => Some(format!("{focal}mm")),
            None => self.focal_length.map(|focal| format!("{focal:.0}mm")),
        };
        [
            focal,
            self.f_number.map(|number| format!("f/{}", short(number))),
            self.exposure.map(|seconds| {
                if seconds >= 1.0 {
                    format!("{}s", short(seconds))
                } else {
                    format!("1/{:.0}s", 1.0 / seconds)
                }
            }),
            self.exposure_bias.filter(|bias| *bias != 0.0).map(|bias| {
                let sign = if bias > 0.0 { '+' } else { '−' };
                format!("{sign}{} EV", short(bias.abs()))
            }),
            self.iso.map(|iso| format!("ISO {iso}")),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

/// Local photo metadata; inspecting a source performs no upload or credential reads.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoMetadata {
    pub captured_at: Option<String>,
    pub geo: Option<Geo>,
}

pub async fn read_metadata(source: Vec<u8>) -> Result<PhotoMetadata, ApiError> {
    let task = tokio::task::spawn_blocking(move || {
        let heif = media::heif_type(&source)?;
        let metadata = exif::read(&source, heif.is_some());
        Ok::<_, MediaError>(PhotoMetadata {
            captured_at: metadata.captured_at,
            geo: metadata.geo,
        })
    })
    .await
    .map_err(|_| ApiError::Protocol("photo metadata reader stopped unexpectedly".to_owned()))?;
    task.map_err(ApiError::Media)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Photo {
    pub id: String,
    pub entry_id: String,
    pub image_key: String,
    pub thumbnail_key: String,
    pub thumb_hash: Option<String>,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub tags: Vec<String>,
    pub date: Option<String>,
    pub description: Option<String>,
    pub geo: Option<Geo>,
    pub place: Option<String>,
    pub camera: Option<String>,
    pub settings: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub photos: Vec<Photo>,
    pub total: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Upload {
    pub title: String,
    pub description: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub date: Option<String>,
    pub geo: Option<Geo>,
}

impl Upload {
    fn validate(&self) -> Result<(), ApiError> {
        const INVALID_METADATA: &str = "photo upload metadata is invalid";
        if self.title.trim().is_empty() || self.title.chars().count() > 120 {
            return Err(ApiError::Protocol(INVALID_METADATA.to_owned()));
        }
        if self
            .description
            .as_ref()
            .is_some_and(|description| description.chars().count() > 500)
        {
            return Err(ApiError::Protocol(INVALID_METADATA.to_owned()));
        }
        if self.tags.len() > 10 {
            return Err(ApiError::Protocol(INVALID_METADATA.to_owned()));
        }
        for tag in &self.tags {
            if tag.trim().is_empty() || tag.chars().count() > 50 {
                return Err(ApiError::Protocol(INVALID_METADATA.to_owned()));
            }
        }
        match &self.geo {
            Some(geo)
                if !(-90.0..=90.0).contains(&geo.lat) || !(-180.0..=180.0).contains(&geo.lng) =>
            {
                return Err(ApiError::Protocol(INVALID_METADATA.to_owned()));
            }
            Some(_) | None => {}
        }
        Ok(())
    }
}

/// Vesper keeps a photo's date and place from the upload; only the caption and tags change.
#[derive(Deserialize)]
pub struct Update {
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemotePhoto {
    #[serde(flatten)]
    stored: StoredPhoto,
    entry_id: String,
    caption: String,
    tags: Vec<String>,
    occurred_at: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredPhoto {
    id: String,
    version: String,
    width: u32,
    height: u32,
    taken_at: Option<i64>,
    geo: Option<Geo>,
    place: Option<String>,
    exif: Exif,
    thumb_hash: String,
}

#[derive(Deserialize)]
struct RemotePage {
    photos: Vec<RemotePhoto>,
    next: Option<String>,
}

#[derive(Deserialize)]
struct TagList {
    tags: Vec<TagCount>,
}

#[derive(Deserialize)]
struct TagCount {
    name: String,
}

#[derive(Deserialize)]
struct Created {
    id: String,
}

#[derive(Deserialize)]
struct EntryPhotos {
    photos: Vec<StoredPhoto>,
}

fn iso(milliseconds: i64) -> Option<String> {
    let time =
        time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(milliseconds) * 1_000_000)
            .ok()?;
    time.format(&time::format_description::well_known::Rfc3339)
        .ok()
}

fn milliseconds(value: &str) -> Option<i64> {
    let time =
        time::OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339).ok()?;
    i64::try_from(time.unix_timestamp_nanos() / 1_000_000).ok()
}

fn split_caption(caption: &str) -> (String, Option<String>) {
    match caption.split_once("\n\n") {
        Some((title, rest)) if !rest.trim().is_empty() => (title.to_owned(), Some(rest.to_owned())),
        Some((title, _)) => (title.to_owned(), None),
        None => (caption.to_owned(), None),
    }
}

fn caption(title: &str, description: Option<&str>) -> String {
    match description.map(str::trim).filter(|text| !text.is_empty()) {
        Some(description) => format!("{}\n\n{description}", title.trim()),
        None => title.trim().to_owned(),
    }
}

/// Vesper sends thumb hashes as base64url; the desktop decodes hex.
fn hex_thumb_hash(value: &str) -> Option<String> {
    URL_SAFE_NO_PAD.decode(value).ok().map(hex::encode)
}

impl RemotePhoto {
    fn into_photo(self) -> Photo {
        let (title, description) = split_caption(&self.caption);
        let photo = self.stored;
        let key = format!("{KEY_PREFIX}{}/{}", photo.id, photo.version);
        Photo {
            image_key: format!("{key}.jpg"),
            thumbnail_key: format!("{key}.thumb.jpg"),
            thumb_hash: hex_thumb_hash(&photo.thumb_hash),
            date: iso(photo.taken_at.unwrap_or(self.occurred_at)),
            id: photo.id,
            entry_id: self.entry_id,
            title,
            description,
            width: photo.width,
            height: photo.height,
            tags: self.tags,
            geo: photo.geo,
            place: photo.place,
            settings: photo.exif.settings(),
            camera: photo.exif.camera,
        }
    }
}

pub async fn list() -> Result<Page, ApiError> {
    let client = Client::load(identity::Resource::Vesper).await?;
    let mut photos = Vec::new();
    let mut before: Option<String> = None;
    loop {
        let mut request = client
            .http
            .get(format!("{VESPER_API}/photos"))
            .bearer_auth(&client.token);
        if let Some(cursor) = &before {
            request = request.query(&[("before", cursor)]);
        }
        let page: RemotePage = send(request, "list photos").await?.json().await?;
        photos.extend(page.photos.into_iter().map(RemotePhoto::into_photo));
        match page.next {
            Some(next) => before = Some(next),
            None => break,
        }
    }
    Ok(Page {
        total: photos.len(),
        photos,
    })
}

async fn get(id: &str) -> Result<Photo, ApiError> {
    if id.trim().is_empty() {
        return Err(ApiError::Protocol("a photo ID is required".to_owned()));
    }
    list()
        .await?
        .photos
        .into_iter()
        .find(|photo| photo.id == id)
        .ok_or_else(|| ApiError::Protocol(format!("photo {id} was not found")))
}

pub async fn tags() -> Result<Vec<String>, ApiError> {
    let client = Client::load(identity::Resource::Vesper).await?;
    let response = send(
        client
            .http
            .get(format!("{VESPER_API}/tags"))
            .query(&[("on", "photos")])
            .bearer_auth(&client.token),
        "list photo tags",
    )
    .await?;
    let result: TagList = response.json().await?;
    Ok(result.tags.into_iter().map(|tag| tag.name).collect())
}

pub async fn upload(input: Upload, source: Vec<u8>) -> Result<Photo, ApiError> {
    input.validate()?;
    let taken_at = match input.date.as_deref() {
        Some(date) => Some(milliseconds(date).ok_or_else(|| {
            ApiError::Protocol("the photo date is not a time with an offset".to_owned())
        })?),
        None => None,
    };
    let prepare_task = tokio::task::spawn_blocking(move || {
        media::prepare(&source).map(|prepared| (prepared, source))
    })
    .await
    .map_err(|_| ApiError::Protocol("photo processor stopped unexpectedly".to_owned()))?;
    let (prepared, original) = prepare_task.map_err(ApiError::Media)?;
    let tags = input
        .tags
        .iter()
        .map(|tag| tag.trim().to_lowercase())
        .collect::<Vec<_>>();
    let digest = hex::encode(Sha256::digest(&original));
    let client = Client::load(identity::Resource::Vesper).await?;
    send(
        client
            .http
            .put(format!("{VESPER_API}/photos"))
            .bearer_auth(&client.token)
            .header(reqwest::header::CONTENT_TYPE, prepared.mime)
            .header("x-content-sha256", &digest)
            .body(original),
        "upload photo original",
    )
    .await?;
    let body = caption(&input.title, input.description.as_deref());
    let mut entry = serde_json::json!({
        "body": body,
        "tags": tags,
        "visibility": "public",
    });
    if let Some(taken_at) = taken_at {
        entry["occurredAt"] = serde_json::json!(taken_at);
    }
    // The reviewed form wins; what only the file knows stays while the form agrees with it.
    let found = prepared.metadata;
    let same_time = input.date.is_some() && input.date == found.captured_at;
    let same_place = match (&input.geo, &found.geo) {
        (Some(given), Some(found)) => {
            (given.lat - found.lat).abs() < 1e-5 && (given.lng - found.lng).abs() < 1e-5
        }
        _ => false,
    };
    let meta = serde_json::json!({
        "width": prepared.width,
        "height": prepared.height,
        "thumbHash": prepared.thumb_hash,
        "takenAt": taken_at,
        "offset": found.offset.filter(|_| same_time),
        "geo": input.geo,
        "altitude": found.altitude.filter(|_| same_place),
        "place": null,
        "exif": found.exif,
    });
    let form = reqwest::multipart::Form::new()
        .text("entry", entry.to_string())
        .text("digest", digest)
        .part(
            "large",
            reqwest::multipart::Part::bytes(prepared.large)
                .file_name("large.jpg")
                .mime_str("image/jpeg")?,
        )
        .part(
            "thumb",
            reqwest::multipart::Part::bytes(prepared.thumbnail)
                .file_name("thumb.jpg")
                .mime_str("image/jpeg")?,
        )
        .text("mime", prepared.mime)
        .text("meta", meta.to_string());
    let created: Created = send(
        client
            .http
            .post(format!("{VESPER_API}/entries"))
            .bearer_auth(&client.token)
            .multipart(form),
        "create photo entry",
    )
    .await?
    .json()
    .await?;
    let entry: EntryPhotos = send(
        client
            .http
            .get(resource_url("entries", &created.id)?)
            .bearer_auth(&client.token),
        "read photo entry",
    )
    .await?
    .json()
    .await?;
    let created_at = time::OffsetDateTime::now_utc().unix_timestamp() * 1000;
    let stored = entry
        .photos
        .into_iter()
        .next()
        .ok_or_else(|| ApiError::Protocol("the new entry has no photo".to_owned()))?;
    Ok(RemotePhoto {
        stored,
        entry_id: created.id,
        caption: body,
        tags,
        occurred_at: taken_at.unwrap_or(created_at),
    }
    .into_photo())
}

fn parse_key(key: &str) -> Option<(&str, &'static str)> {
    let (id, file) = key.strip_prefix(KEY_PREFIX)?.split_once('/')?;
    file.strip_suffix(".jpg")?;
    Some((
        id,
        if file.ends_with(".thumb.jpg") {
            "thumb"
        } else {
            "large"
        },
    ))
}

pub async fn image(key: &str) -> Result<Vec<u8>, ApiError> {
    let (id, size) =
        parse_key(key).ok_or_else(|| ApiError::Protocol("not a Vesper photo key".to_owned()))?;
    let client = Client::load(identity::Resource::Vesper).await?;
    let mut url = resource_url("photos", id)?;
    url.query_pairs_mut().append_pair("size", size);
    let response = send(
        client.http.get(url).bearer_auth(&client.token),
        "read photo image",
    )
    .await?;
    Ok(response.bytes().await?.to_vec())
}

pub async fn update(id: &str, input: &Update) -> Result<Photo, ApiError> {
    let photo = get(id).await?;
    let client = Client::load(identity::Resource::Vesper).await?;
    let body = caption(&input.title, Some(&input.description));
    let tags = input
        .tags
        .iter()
        .map(|tag| tag.trim().to_lowercase())
        .collect::<Vec<_>>();
    send(
        client
            .http
            .patch(resource_url("entries", &photo.entry_id)?)
            .bearer_auth(&client.token)
            .json(&serde_json::json!({ "body": body, "tags": tags })),
        "update photo",
    )
    .await?;
    get(id).await
}

pub async fn delete(id: &str) -> Result<(), ApiError> {
    let photo = get(id).await?;
    let client = Client::load(identity::Resource::Vesper).await?;
    send(
        client
            .http
            .delete(resource_url("entries", &photo.entry_id)?)
            .bearer_auth(&client.token),
        "delete photo",
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Update, Upload};

    #[test]
    fn splits_and_joins_captions() {
        assert_eq!(
            super::split_caption("Title\n\nMore\n\nText"),
            ("Title".to_owned(), Some("More\n\nText".to_owned()))
        );
        assert_eq!(super::split_caption("Title"), ("Title".to_owned(), None));
        assert_eq!(super::caption("Title", Some("More")), "Title\n\nMore");
        assert_eq!(super::caption("Title", Some("  ")), "Title");
    }

    #[test]
    fn converts_thumb_hashes() {
        assert_eq!(super::hex_thumb_hash("AQID").as_deref(), Some("010203"));
    }

    #[test]
    fn photo_keys() {
        for (key, parsed) in [
            ("img/vesper/a1/4f1d.jpg", Some(("a1", "large"))),
            ("img/vesper/a1/4f1d.thumb.jpg", Some(("a1", "thumb"))),
            ("img/vesper/a1.jpg", None),
            ("img/other/a1/4f1d.jpg", None),
        ] {
            assert_eq!(super::parse_key(key), parsed);
        }
    }

    #[test]
    fn remote_photo_view() {
        let remote: super::RemotePhoto = serde_json::from_value(serde_json::json!({
            "id": "a1",
            "version": "4f1d",
            "width": 4284,
            "height": 5712,
            "takenAt": null,
            "offset": null,
            "geo": null,
            "altitude": null,
            "place": "Whitby",
            "exif": {
                "camera": "Apple iPhone 17", "lens": null, "focalLength": 5.96,
                "focalLength35": null, "fNumber": 2.0, "exposure": 1.5,
                "exposureBias": -0.33, "iso": 64, "film": null
            },
            "thumbHash": "AQID",
            "entryId": "e1",
            "caption": "Harbour\n\nLow tide",
            "tags": ["sea"],
            "occurredAt": 1_780_570_327_000_i64
        }))
        .expect("a wall photo should match the API contract");

        let photo = remote.into_photo();

        assert_eq!(photo.image_key, "img/vesper/a1/4f1d.jpg");
        assert_eq!(photo.thumbnail_key, "img/vesper/a1/4f1d.thumb.jpg");
        assert_eq!(photo.date.as_deref(), Some("2026-06-04T10:52:07Z"));
        assert_eq!(photo.place.as_deref(), Some("Whitby"));
        assert_eq!(photo.camera.as_deref(), Some("Apple iPhone 17"));
        assert_eq!(photo.settings, ["6mm", "f/2", "1.5s", "−0.3 EV", "ISO 64"]);
    }

    #[test]
    fn caption_update() {
        let update: Update = serde_json::from_value(serde_json::json!({
            "title": " Harbour ",
            "description": "",
            "tags": ["Sea"]
        }))
        .expect("desktop update should match the command contract");

        assert_eq!(
            super::caption(&update.title, Some(&update.description)),
            "Harbour"
        );
        assert_eq!(update.tags, ["Sea"]);
    }

    #[test]
    fn decodes_upload() {
        let upload: Upload = serde_json::from_value(serde_json::json!({
            "title": "Shanghai",
            "description": "Evening",
            "tags": ["city"],
            "date": "2026-08-24T12:00:00.000Z",
            "geo": { "lat": 31.2304, "lng": 121.4737 }
        }))
        .expect("desktop upload should match the command contract");

        assert_eq!(upload.title, "Shanghai");
        assert_eq!(upload.tags, ["city"]);
        assert_eq!(upload.geo.expect("coordinates").lat, 31.2304);
    }
}
