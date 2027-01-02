use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use libvips::{
    VipsApp, VipsImage,
    ops::{self, FlattenOptions, IccTransformOptions, Intent, Interpretation, PCS},
};
use tokio::sync::Semaphore;

const MAX_DIMENSION_PX: i32 = 10_000;
const SM_WIDTH_PX: i32 = 400;
const MD_WIDTH_PX: i32 = 800;
const LG_WIDTH_PX: i32 = 1400;
const OG_WIDTH_PX: i32 = 1200;
const OG_HEIGHT_PX: i32 = 630;
const LG_TARGET_MAX_BYTES: usize = 307_200;

static VIPS_APP_ONCE: OnceLock<Result<VipsApp, String>> = OnceLock::new();
static IMAGE_JOB_SEMAPHORE: OnceLock<Semaphore> = OnceLock::new();

#[must_use]
pub fn image_job_semaphore() -> &'static Semaphore {
    IMAGE_JOB_SEMAPHORE.get_or_init(|| Semaphore::new(1))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllowedImageMime {
    Jpeg,
    Png,
    Webp,
}

impl AllowedImageMime {
    #[must_use]
    pub fn as_mime_str(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
        }
    }

    #[must_use]
    pub fn sniff_from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
            return Some(Self::Jpeg);
        }
        if bytes.len() >= 8 && bytes[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
            return Some(Self::Png);
        }
        if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            return Some(Self::Webp);
        }
        None
    }
}

#[derive(Debug, Clone)]
pub struct ProcessedMediaOutputs {
    pub width: i32,
    pub height: i32,
    pub sm_rel_path: String,
    pub md_rel_path: String,
    pub lg_rel_path: String,
    pub og_rel_path: String,
    pub lg_bytes: i64,
}

pub fn ensure_vips_ready() -> Result<(), String> {
    let init_res = VIPS_APP_ONCE.get_or_init(|| {
        let app = VipsApp::new("rabistha-media", false)
            .map_err(|e| format!("libvips initialization failed: {e:?}"))?;
        // Single-threaded internal vips pool matches our strict bounded image concurrency.
        app.concurrency_set(1);
        Ok(app)
    });

    match init_res {
        Ok(_) => Ok(()),
        Err(msg) => Err(msg.clone()),
    }
}

fn format_vips_err(context: &str, err: &libvips::error::Error) -> String {
    if let Some(Ok(app)) = VIPS_APP_ONCE.get() {
        let detail = app.error_buffer().unwrap_or("").trim().to_owned();
        app.error_clear();
        if !detail.is_empty() {
            return format!("{context} failed: {err:?} ({detail})");
        }
    }
    format!("{context} failed: {err:?}")
}

fn load_trusted_format(bytes: &[u8], mime: AllowedImageMime) -> Result<VipsImage, String> {
    match mime {
        AllowedImageMime::Jpeg => ops::jpegload_buffer(bytes),
        AllowedImageMime::Png => ops::pngload_buffer(bytes),
        AllowedImageMime::Webp => ops::webpload_buffer(bytes),
    }
    .map_err(|err| format_vips_err("parse image header/pixels", &err))
}

pub fn probe_image_dimensions(
    bytes: &[u8],
    mime: AllowedImageMime,
    max_pixels: u64,
) -> Result<(i32, i32), String> {
    ensure_vips_ready()?;
    let img = load_trusted_format(bytes, mime)?;
    let width = img.get_width();
    let height = img.get_height();
    validate_dimensions(width, height, max_pixels)?;
    Ok((width, height))
}

fn validate_dimensions(width: i32, height: i32, max_pixels: u64) -> Result<(), String> {
    if width <= 0 || height <= 0 {
        return Err("image has invalid zero dimensions".to_owned());
    }
    if width > MAX_DIMENSION_PX || height > MAX_DIMENSION_PX {
        return Err(format!(
            "image dimensions exceed {MAX_DIMENSION_PX}px maximum edge"
        ));
    }
    let pixels = u64::from(width.cast_unsigned()) * u64::from(height.cast_unsigned());
    if pixels > max_pixels {
        return Err(format!(
            "image pixel count {pixels} exceeds {max_pixels} maximum limit"
        ));
    }
    Ok(())
}

fn normalize_srgb_rgb(image: &VipsImage) -> Result<VipsImage, String> {
    let oriented = ops::autorot(image).map_err(|e| format_vips_err("autorot", &e))?;
    let interp = oriented
        .get_interpretation()
        .map_err(|e| format_vips_err("inspect image colourspace", &e))?;
    let srgb = if matches!(interp, Interpretation::Srgb) {
        oriented
    } else {
        ops::colourspace(&oriented, Interpretation::Srgb)
            .map_err(|e| format_vips_err("colourspace normalization", &e))?
    };

    // Transform embedded Display P3 / AdobeRGB ICC profiles to sRGB before metadata is stripped.
    // Avoid thumbnail_image_with_opts because libvips-rs 2.3 passes 8.16's `input-profile` to
    // vips_thumbnail_image, which fails on Ubuntu 24.04's libvips 8.15.1.
    let icc_opts = IccTransformOptions {
        pcs: PCS::Lab,
        intent: Intent::Relative,
        black_point_compensation: false,
        embedded: true,
        input_profile: Some("srgb".to_owned()),
        depth: 8,
    };
    let calibrated = ops::icc_transform_with_opts(&srgb, "srgb", &icc_opts)
        .map_err(|e| format_vips_err("icc transform to sRGB", &e))?;

    if calibrated.image_hasalpha() {
        let flatten_opts = FlattenOptions {
            // Solid Rabistha ivory (#FAF8F5) avoids black boxes when transparent PNGs become JPEG/WebP.
            background: vec![250.0, 248.0, 245.0],
            max_alpha: 255.0,
        };
        ops::flatten_with_opts(&calibrated, &flatten_opts)
            .map_err(|e| format_vips_err("alpha flatten", &e))
    } else {
        Ok(calibrated)
    }
}

fn thumbnail_width_down(image: &VipsImage, max_width: i32) -> Result<VipsImage, String> {
    let w = image.get_width();
    if w <= max_width {
        return ops::copy(image)
            .map_err(|e| format_vips_err(&format!("copy image <= {max_width}w"), &e));
    }
    let scale = f64::from(max_width) / f64::from(w);
    ops::resize(image, scale).map_err(|e| format_vips_err(&format!("resize to {max_width}w"), &e))
}

fn thumbnail_og_cover(image: &VipsImage) -> Result<VipsImage, String> {
    let w = image.get_width();
    let h = image.get_height();
    if w == OG_WIDTH_PX && h == OG_HEIGHT_PX {
        return ops::copy(image).map_err(|e| format_vips_err("OG cover copy", &e));
    }
    let scale = f64::max(
        f64::from(OG_WIDTH_PX) / f64::from(w),
        f64::from(OG_HEIGHT_PX) / f64::from(h),
    );
    let mut scaled =
        ops::resize(image, scale).map_err(|e| format_vips_err("OG cover resize", &e))?;
    if scaled.get_width() < OG_WIDTH_PX || scaled.get_height() < OG_HEIGHT_PX {
        // Compensate for any 1px subpixel rounding underflow before smartcrop.
        let retry_scale = f64::max(
            f64::from(OG_WIDTH_PX + 2) / f64::from(w),
            f64::from(OG_HEIGHT_PX + 2) / f64::from(h),
        );
        scaled = ops::resize(image, retry_scale)
            .map_err(|e| format_vips_err("OG cover resize retry", &e))?;
    }
    if scaled.get_width() == OG_WIDTH_PX && scaled.get_height() == OG_HEIGHT_PX {
        return Ok(scaled);
    }
    ops::smartcrop(&scaled, OG_WIDTH_PX, OG_HEIGHT_PX)
        .map_err(|e| format_vips_err("OG cover smartcrop", &e))
}

fn encode_webp(
    image: &VipsImage,
    quality: i32,
    cap_bytes: Option<usize>,
) -> Result<Vec<u8>, String> {
    // Use option suffixes via vips_image_write_to_buffer rather than WebpsaveBufferOptions so we
    // stay compatible with libvips 8.15 on Ubuntu 24.04 (libvips-rs 2.3 passes 8.16's smart-deblock).
    let encode = |q: i32| -> Result<Vec<u8>, String> {
        let suffix = format!(".webp[Q={q},preset=photo,smart_subsample=true,effort=4,keep=none]");
        image
            .image_write_to_buffer(&suffix)
            .map_err(|e| format_vips_err("webp encode", &e))
    };

    let mut best = encode(quality)?;

    if let Some(limit) = cap_bytes
        && best.len() > limit
    {
        for fallback_q in [80, 74, 68, 60] {
            if fallback_q >= quality {
                continue;
            }
            best = encode(fallback_q)?;
            if best.len() <= limit {
                break;
            }
        }
    }

    Ok(best)
}

fn encode_og_jpeg(image: &VipsImage) -> Result<Vec<u8>, String> {
    image
        .image_write_to_buffer(".jpg[Q=84,optimize_coding=true,interlace=true,keep=none]")
        .map_err(|e| format_vips_err("jpeg OG encode", &e))
}

fn write_file_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir failed: {e}"))?;
    }
    let tmp = target.with_extension("tmp");
    {
        let mut f = fs::File::create(&tmp).map_err(|e| format!("create tmp file failed: {e}"))?;
        f.write_all(bytes)
            .map_err(|e| format!("write tmp file failed: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("sync tmp file failed: {e}"))?;
    }
    fs::rename(&tmp, target).map_err(|e| format!("rename tmp file failed: {e}"))?;
    Ok(())
}

pub fn process_and_write_derivatives(
    bytes: &[u8],
    mime: AllowedImageMime,
    max_pixels: u64,
    media_root: &Path,
    stem_prefix: &str,
) -> Result<ProcessedMediaOutputs, String> {
    ensure_vips_ready()?;
    let loaded = load_trusted_format(bytes, mime)?;
    validate_dimensions(loaded.get_width(), loaded.get_height(), max_pixels)?;

    let normalized = normalize_srgb_rgb(&loaded)?;
    let sm_img = thumbnail_width_down(&normalized, SM_WIDTH_PX)?;
    let md_img = thumbnail_width_down(&normalized, MD_WIDTH_PX)?;
    let lg_img = thumbnail_width_down(&normalized, LG_WIDTH_PX)?;
    let og_img = thumbnail_og_cover(&normalized)?;

    let width = lg_img.get_width();
    let height = lg_img.get_height();

    let sm_bytes = encode_webp(&sm_img, 80, None)?;
    let md_bytes = encode_webp(&md_img, 82, None)?;
    let lg_bytes_buf = encode_webp(&lg_img, 85, Some(LG_TARGET_MAX_BYTES))?;
    let og_bytes = encode_og_jpeg(&og_img)?;

    let sm_rel = format!("products/{stem_prefix}_400.webp");
    let md_rel = format!("products/{stem_prefix}_800.webp");
    let lg_rel = format!("products/{stem_prefix}_1400.webp");
    let og_rel = format!("products/{stem_prefix}_og.jpg");

    write_file_atomic(&media_root.join(&sm_rel), &sm_bytes)?;
    write_file_atomic(&media_root.join(&md_rel), &md_bytes)?;
    write_file_atomic(&media_root.join(&lg_rel), &lg_bytes_buf)?;
    write_file_atomic(&media_root.join(&og_rel), &og_bytes)?;

    let lg_bytes = i64::try_from(lg_bytes_buf.len())
        .map_err(|_| "encoded image byte length overflow".to_owned())?;

    Ok(ProcessedMediaOutputs {
        width,
        height,
        sm_rel_path: sm_rel,
        md_rel_path: md_rel,
        lg_rel_path: lg_rel,
        og_rel_path: og_rel,
        lg_bytes,
    })
}

pub fn sanitize_private_image_to_webp(
    bytes: &[u8],
    mime: AllowedImageMime,
    max_pixels: u64,
) -> Result<Vec<u8>, String> {
    ensure_vips_ready()?;
    let loaded = load_trusted_format(bytes, mime)?;
    validate_dimensions(loaded.get_width(), loaded.get_height(), max_pixels)?;
    let normalized = normalize_srgb_rgb(&loaded)?;
    let resized = thumbnail_width_down(&normalized, LG_WIDTH_PX)?;
    encode_webp(&resized, 84, Some(LG_TARGET_MAX_BYTES * 2))
}

#[must_use]
pub fn staging_file_path(media_root: &Path, media_id: uuid::Uuid) -> PathBuf {
    media_root.join("_staging").join(format!("{media_id}.bin"))
}

pub fn remove_media_files_best_effort(
    media_root: &Path,
    media_id: uuid::Uuid,
    rel_paths: &[Option<String>],
) {
    let staging = staging_file_path(media_root, media_id);
    let _ = fs::remove_file(staging);
    for rel in rel_paths.iter().flatten() {
        let trimmed = rel.trim_start_matches('/');
        if trimmed.starts_with("products/") && !trimmed.contains("..") {
            let _ = fs::remove_file(media_root.join(trimmed));
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn sniffs_allowed_magic_bytes_and_rejects_svg_or_garbage() {
        assert_eq!(
            AllowedImageMime::sniff_from_bytes(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(AllowedImageMime::Jpeg)
        );
        assert_eq!(
            AllowedImageMime::sniff_from_bytes(&[
                0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00
            ]),
            Some(AllowedImageMime::Png)
        );
        assert_eq!(
            AllowedImageMime::sniff_from_bytes(b"RIFF1234WEBPVP8 "),
            Some(AllowedImageMime::Webp)
        );
        assert_eq!(AllowedImageMime::sniff_from_bytes(b"<svg></svg>"), None);
        assert_eq!(AllowedImageMime::sniff_from_bytes(b"%PDF-1.7"), None);
    }

    #[test]
    fn processes_png_with_alpha_to_webp_and_og_jpeg_stripping_metadata() {
        let dir = std::env::temp_dir().join(format!("rabistha-vips-unit-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        ensure_vips_ready().unwrap();
        let base = ops::black(1600, 2000).unwrap();
        let blank = VipsImage::new_from_image(&base, &[200.0, 150.0, 130.0, 255.0]).unwrap();
        let png_bytes = ops::pngsave_buffer(&blank).unwrap();

        let outputs = process_and_write_derivatives(
            &png_bytes,
            AllowedImageMime::Png,
            40_000_000,
            &dir,
            "test-garment",
        )
        .unwrap();

        assert_eq!(outputs.width, 1400);
        assert_eq!(outputs.height, 1750);
        assert!(outputs.lg_bytes <= LG_TARGET_MAX_BYTES as i64);
        assert!(dir.join(&outputs.sm_rel_path).exists());
        assert!(dir.join(&outputs.md_rel_path).exists());
        assert!(dir.join(&outputs.lg_rel_path).exists());
        assert!(dir.join(&outputs.og_rel_path).exists());

        let sm_bytes = fs::read(dir.join(&outputs.sm_rel_path)).unwrap();
        assert_eq!(
            AllowedImageMime::sniff_from_bytes(&sm_bytes),
            Some(AllowedImageMime::Webp)
        );
        let sm_reloaded = load_trusted_format(&sm_bytes, AllowedImageMime::Webp).unwrap();
        assert_eq!(sm_reloaded.get_width(), 400);
        assert_eq!(sm_reloaded.get_height(), 500);
        assert!(!sm_reloaded.image_hasalpha());

        let og_bytes = fs::read(dir.join(&outputs.og_rel_path)).unwrap();
        assert_eq!(
            AllowedImageMime::sniff_from_bytes(&og_bytes),
            Some(AllowedImageMime::Jpeg)
        );
        let og_reloaded = load_trusted_format(&og_bytes, AllowedImageMime::Jpeg).unwrap();
        assert_eq!(og_reloaded.get_width(), OG_WIDTH_PX);
        assert_eq!(og_reloaded.get_height(), OG_HEIGHT_PX);
        assert!(!og_reloaded.image_hasalpha());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn processes_small_jpeg_without_upsizing_and_generates_og_cover() {
        let dir =
            std::env::temp_dir().join(format!("rabistha-vips-small-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        ensure_vips_ready().unwrap();
        let base = ops::black(800, 600).unwrap();
        let blank = VipsImage::new_from_image(&base, &[180.0, 120.0, 90.0]).unwrap();
        let jpg_bytes = blank.image_write_to_buffer(".jpg[Q=88]").unwrap();

        let outputs = process_and_write_derivatives(
            &jpg_bytes,
            AllowedImageMime::Jpeg,
            40_000_000,
            &dir,
            "small-garment",
        )
        .unwrap();

        assert_eq!(outputs.width, 800);
        assert_eq!(outputs.height, 600);
        let og_bytes = fs::read(dir.join(&outputs.og_rel_path)).unwrap();
        let og_reloaded = load_trusted_format(&og_bytes, AllowedImageMime::Jpeg).unwrap();
        assert_eq!(og_reloaded.get_width(), OG_WIDTH_PX);
        assert_eq!(og_reloaded.get_height(), OG_HEIGHT_PX);

        let _ = fs::remove_dir_all(&dir);
    }
}
