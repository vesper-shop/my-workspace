use super::exif::Metadata;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageReader};
use std::borrow::Cow;
use std::io::Cursor;

const SOURCE_LIMIT: usize = 20 * 1024 * 1024;
const DIMENSION_LIMIT: u32 = 16_384;
const PIXEL_LIMIT: u64 = 100_000_000;
const MEMORY_LIMIT: u64 = 512 * 1024 * 1024;
const LARGE_SIZE: u32 = 2560;
const THUMBNAIL_SIZE: u32 = 960;

pub(super) struct Prepared {
    pub mime: &'static str,
    pub large: Vec<u8>,
    pub thumbnail: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub thumb_hash: String,
    pub metadata: Metadata,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("photo source is empty")]
    Empty,
    #[error("photo source exceeds the 20 MB limit")]
    SourceTooLarge,
    #[error("photo dimensions or decoded size exceed the processing limit")]
    ImageTooLarge,
    #[error("photo source is not a supported PNG, JPEG, WebP, AVIF, or HEIC image")]
    Decode,
    #[error("photo variants could not be encoded")]
    Encode(#[source] image::ImageError),
}

pub(super) fn heif_type(source: &[u8]) -> Result<Option<&'static str>, Error> {
    if source.is_empty() {
        return Err(Error::Empty);
    }
    if source.len() > SOURCE_LIMIT {
        return Err(Error::SourceTooLarge);
    }

    let mut found = None;
    let brands = match (source.get(4..8), source.get(8..)) {
        (Some(b"ftyp"), Some(brands)) => brands,
        _ => &[],
    };
    for brand in brands.as_chunks::<4>().0 {
        match brand {
            b"avif" | b"avis" => return Ok(Some("image/avif")),
            b"heic" | b"heix" | b"hevc" | b"hevx" | b"heim" | b"heis" | b"hevm" | b"hevs" => {
                return Ok(Some("image/heic"));
            }
            b"mif1" | b"msf1" => found = Some("image/heif"),
            _ => {}
        }
    }
    Ok(found)
}

pub(super) fn prepare(source: &[u8]) -> Result<Prepared, Error> {
    let heif = heif_type(source)?;
    let metadata = super::exif::read(source, heif.is_some());
    let (mime, profile, mut image) = if let Some(mime) = heif {
        let mut limits = heic::Limits::default();
        limits.max_width = Some(u64::from(DIMENSION_LIMIT));
        limits.max_height = Some(u64::from(DIMENSION_LIMIT));
        limits.max_pixels = Some(PIXEL_LIMIT);
        limits.max_memory_bytes = Some(MEMORY_LIMIT);
        let decoded = match heic::DecoderConfig::new()
            .decode_request(source)
            .with_output_layout(heic::PixelLayout::Rgba8)
            .with_limits(&limits)
            .decode()
        {
            Ok(decoded) => decoded,
            Err(error)
                if matches!(
                    error.error(),
                    heic::HeicError::LimitExceeded(_) | heic::HeicError::OutOfMemory
                ) =>
            {
                return Err(Error::ImageTooLarge);
            }
            Err(_) => return Err(Error::Decode),
        };
        let profile = heic::DecoderConfig::new()
            .extract_icc(source)
            .map_err(|_| Error::Decode)?;
        let image = image::RgbaImage::from_raw(decoded.width, decoded.height, decoded.data)
            .map(DynamicImage::ImageRgba8)
            .ok_or(Error::Decode)?;
        (mime, profile, image)
    } else {
        let mut reader = ImageReader::new(Cursor::new(source))
            .with_guessed_format()
            .map_err(|_| Error::Decode)?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(DIMENSION_LIMIT);
        limits.max_image_height = Some(DIMENSION_LIMIT);
        limits.max_alloc = Some(MEMORY_LIMIT);
        reader.limits(limits);
        let mime = reader.format().ok_or(Error::Decode)?.to_mime_type();
        let decoded = reader.into_decoder().and_then(|mut decoder| {
            let profile = decoder.icc_profile()?;
            Ok((profile, DynamicImage::from_decoder(decoder)?))
        });
        match decoded {
            Ok((profile, image)) => (mime, profile, image),
            Err(image::ImageError::Limits(_)) => return Err(Error::ImageTooLarge),
            Err(_) => return Err(Error::Decode),
        }
    };
    if u64::from(image.width()) * u64::from(image.height()) > PIXEL_LIMIT {
        return Err(Error::ImageTooLarge);
    }
    if let (None, Some(orientation)) = (heif, metadata.orientation) {
        image.apply_orientation(orientation);
    }

    let width = image.width();
    let height = image.height();
    let copy = |size: u32| {
        if width.max(height) > size {
            Cow::Owned(image.thumbnail(size, size))
        } else {
            Cow::Borrowed(&image)
        }
    };
    let encode = |image: &DynamicImage| {
        let mut bytes = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut bytes, 85);
        if let Some(profile) = &profile {
            encoder
                .set_icc_profile(profile.clone())
                .map_err(|error| Error::Encode(image::ImageError::Unsupported(error)))?;
        }
        encoder.encode_image(image).map_err(Error::Encode)?;
        Ok::<_, Error>(bytes)
    };
    let large = copy(LARGE_SIZE);
    let thumbnail = copy(THUMBNAIL_SIZE);
    let placeholder = thumbnail.resize(100, 100, FilterType::Triangle).to_rgba8();
    let thumb_hash = URL_SAFE_NO_PAD.encode(thumbhash::rgba_to_thumb_hash(
        usize::try_from(placeholder.width()).map_err(|_| Error::ImageTooLarge)?,
        usize::try_from(placeholder.height()).map_err(|_| Error::ImageTooLarge)?,
        placeholder.as_raw(),
    ));

    Ok(Prepared {
        mime,
        large: encode(&large)?,
        thumbnail: encode(&thumbnail)?,
        width,
        height,
        thumb_hash,
        metadata,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GenericImageView, ImageFormat, Rgb, RgbImage};

    fn jpeg(width: u32, height: u32, profile: &[u8]) -> Vec<u8> {
        let mut source = Vec::new();
        let mut encoder = JpegEncoder::new(&mut source);
        encoder
            .set_icc_profile(profile.to_vec())
            .expect("profile should fit");
        encoder
            .encode_image(&RgbImage::from_pixel(width, height, Rgb([21, 34, 55])))
            .expect("fixture should encode");
        source
    }

    #[test]
    fn copies_and_colour_profile() {
        let prepared = prepare(&jpeg(3000, 2000, b"profile")).expect("fixture should prepare");

        assert_eq!(prepared.mime, "image/jpeg");
        assert_eq!((prepared.width, prepared.height), (3000, 2000));
        for (copy, dimensions) in [
            (&prepared.large, (2560, 1707)),
            (&prepared.thumbnail, (960, 640)),
        ] {
            let mut decoder = ImageReader::with_format(Cursor::new(copy), ImageFormat::Jpeg)
                .into_decoder()
                .expect("copy should be a JPEG");
            assert_eq!(decoder.dimensions(), dimensions);
            assert_eq!(
                decoder.icc_profile().expect("profile should be readable"),
                Some(b"profile".to_vec())
            );
        }
        assert!(!prepared.thumb_hash.is_empty());
    }

    #[test]
    fn small_image_size() {
        let mut source = Cursor::new(Vec::new());
        RgbImage::from_pixel(400, 300, Rgb([21, 34, 55]))
            .write_to(&mut source, ImageFormat::Png)
            .expect("fixture should encode");

        let prepared = prepare(source.get_ref()).expect("fixture should prepare");

        assert_eq!(prepared.mime, "image/png");
        assert_eq!(
            image::load_from_memory(&prepared.large)
                .expect("large copy should decode")
                .dimensions(),
            (400, 300)
        );
    }

    #[test]
    fn heif_types() {
        for (brands, mime) in [
            (b"ftypheic\0\0\0\0mif1heic", "image/heic"),
            (b"ftypavif\0\0\0\0mif1miaf", "image/avif"),
            (b"ftypmif1\0\0\0\0mif1miaf", "image/heif"),
        ] {
            let source = [&[0; 4], brands.as_slice()].concat();
            assert_eq!(heif_type(&source).expect("small source"), Some(mime));
        }
        assert_eq!(heif_type(b"not a container").expect("small source"), None);
    }

    #[test]
    fn rejects_bad_image() {
        assert!(matches!(prepare(b"not an image"), Err(Error::Decode)));
    }

    #[test]
    #[ignore = "requires MOMENT_HEIF_FIXTURE"]
    fn loads_heif_fixture() {
        let path = std::env::var("MOMENT_HEIF_FIXTURE").expect("HEIF fixture path");
        let source = std::fs::read(path).expect("HEIF fixture should be readable");

        let prepared = prepare(&source).expect("HEIF fixture should prepare");

        assert_eq!(prepared.mime, "image/heic");
        assert!(prepared.width > 0);
        assert!(prepared.height > 0);
        assert!(prepared.metadata.exif.camera.is_some());
        let mut large = ImageReader::with_format(Cursor::new(&prepared.large), ImageFormat::Jpeg)
            .into_decoder()
            .expect("large copy should be a JPEG");
        assert!(large.icc_profile().expect("readable profile").is_some());
    }
}
