//! Image file I/O (`imread`, `imwrite`, `imencode`) via the `image` and `zune-jpeg`
//! crates. Decoded pixels differ slightly from OpenCV's libjpeg-turbo (IDCT, chroma
//! upsampling) and encoded JPEG bytes differ; PNG round trips are lossless.

use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::color::bgr2gray;
use crate::mat::MatU8;

/// `IMREAD_COLOR` / `IMREAD_GRAYSCALE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadMode {
    Color,
    Gray,
}

/// `cv::imread`: BGR (3 channels) or grey (1 channel). Errors where OpenCV returns an
/// empty Mat.
pub fn imread(path: impl AsRef<Path>, mode: ReadMode) -> Result<MatU8> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).with_context(|| path.display().to_string())?;
    imdecode(&bytes, mode).with_context(|| path.display().to_string())
}

/// `cv::imdecode` for JPEG and PNG.
pub fn imdecode(bytes: &[u8], mode: ReadMode) -> Result<MatU8> {
    let is_jpeg = bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF;
    if is_jpeg && mode == ReadMode::Gray {
        // libjpeg decodes greyscale output as the luma (Y) channel; zune-jpeg does the same.
        use zune_core::colorspace::ColorSpace;
        use zune_core::options::DecoderOptions;
        let opts = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::Luma);
        let mut dec = zune_jpeg::JpegDecoder::new_with_options(std::io::Cursor::new(bytes), opts);
        let px = dec.decode().map_err(|e| anyhow::anyhow!("{e:?}"))?;
        let info = dec.info().context("JPEG ohne Bildinformationen")?;
        let (w, h) = (info.width as usize, info.height as usize);
        if px.len() != w * h {
            bail!("unerwartete JPEG-Ausgabe ({} Werte für {w}x{h})", px.len());
        }
        return Ok(MatU8::from_vec(h, w, 1, px));
    }
    let img = image::load_from_memory(bytes)?;
    let rgb = img.to_rgb8();
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    let mut data = rgb.into_raw();
    for p in data.chunks_exact_mut(3) {
        p.swap(0, 2);
    }
    let bgr = MatU8::from_vec(h, w, 3, data);
    Ok(match mode {
        ReadMode::Color => bgr,
        ReadMode::Gray => {
            if img.color().channel_count() <= 2 {
                // grey PNG: take the stored values
                let l = img.to_luma8();
                MatU8::from_vec(h, w, 1, l.into_raw())
            } else {
                bgr2gray(&bgr)
            }
        }
    })
}

/// OpenCV's default JPEG quality (`IMWRITE_JPEG_QUALITY` = 95).
pub const DEFAULT_JPEG_QUALITY: u8 = 95;

/// `cv::imwrite`: format by extension (.jpg/.jpeg with quality 95, .png). Errors where
/// OpenCV returns false.
pub fn imwrite(path: impl AsRef<Path>, img: &MatU8) -> Result<()> {
    imwrite_with_quality(path, img, DEFAULT_JPEG_QUALITY)
}

/// `cv::imwrite(path, img, {IMWRITE_JPEG_QUALITY, quality})`; the quality only applies to
/// JPEG files.
pub fn imwrite_with_quality(path: impl AsRef<Path>, img: &MatU8, quality: u8) -> Result<()> {
    let path = path.as_ref();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let bytes = match ext.as_str() {
        "jpg" | "jpeg" | "jpe" => encode_jpeg(img, quality)?,
        "png" => encode_png(img)?,
        _ => bail!("nicht unterstütztes Bildformat: {}", path.display()),
    };
    std::fs::write(path, bytes).with_context(|| path.display().to_string())
}

/// `cv::imencode(".jpg", img, {IMWRITE_JPEG_QUALITY, quality})`.
pub fn imencode_jpeg(img: &MatU8, quality: u8) -> Result<Vec<u8>> {
    encode_jpeg(img, quality)
}

/// `cv::imencode(".png", img)`.
pub fn imencode_png(img: &MatU8) -> Result<Vec<u8>> {
    encode_png(img)
}

fn to_rgb_or_luma(img: &MatU8) -> Result<(Vec<u8>, image::ExtendedColorType)> {
    match img.channels() {
        1 => Ok((img.data().to_vec(), image::ExtendedColorType::L8)),
        3 => {
            let mut d = img.data().to_vec();
            for p in d.chunks_exact_mut(3) {
                p.swap(0, 2);
            }
            Ok((d, image::ExtendedColorType::Rgb8))
        }
        4 => {
            let mut d = img.data().to_vec();
            for p in d.chunks_exact_mut(4) {
                p.swap(0, 2);
            }
            Ok((d, image::ExtendedColorType::Rgba8))
        }
        n => bail!("{n} Kanäle können nicht gespeichert werden"),
    }
}

fn encode_jpeg(img: &MatU8, quality: u8) -> Result<Vec<u8>> {
    let (data, ct) = to_rgb_or_luma(img)?;
    if ct == image::ExtendedColorType::Rgba8 {
        bail!("JPEG unterstützt keinen Alphakanal");
    }
    let mut out = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100));
    image::ImageEncoder::write_image(enc, &data, img.cols() as u32, img.rows() as u32, ct)?;
    Ok(out)
}

fn encode_png(img: &MatU8) -> Result<Vec<u8>> {
    let (data, ct) = to_rgb_or_luma(img)?;
    let mut out = Vec::new();
    let enc = image::codecs::png::PngEncoder::new(&mut out);
    image::ImageEncoder::write_image(enc, &data, img.cols() as u32, img.rows() as u32, ct)?;
    Ok(out)
}
