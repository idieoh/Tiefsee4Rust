//! 解碼執行緒。外部工具只從應用程式旁的 codecs 目錄執行。
use anyhow::{Context, Result, anyhow, bail, ensure};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use std::{
    fs::File,
    io::{BufReader, Read},
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

pub const EXT: &str = "jpg jpeg jfif jpe png webp bmp apng gif svg ico avif avifs tif tiff dds jxr wdp hdp psd psb pcx heic heif fits dcm hdr miff mng otb pfm pgm ppm tga xcf xpm qoi pbm exr jpf jp2 sct mef wmf mpo jxl crw raf cr2 mrw nef x3f pef orf rw2 arw erf sr2 srw dng afphoto afdesign af clip cr3";
const MAX_PIXELS: u64 = 64 * 1024 * 1024;
const ANIM_BYTES: usize = 256 * 1024 * 1024;
const LARGE: u64 = 24 * 1024 * 1024;
pub fn ext(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
pub fn supported(p: &Path) -> bool {
    let e = ext(p);
    EXT.split_whitespace().any(|x| x == e)
}
mod animation;
use animation::animation;
mod preview;
pub use preview::{Original, for_view};
pub fn has_alpha(img: &RgbaImage) -> bool {
    img.as_raw().as_chunks::<4>().0.iter().any(|c| c[3] != 255)
}
pub struct Picture {
    pub preview: Option<preview::Preview>,
    playback: animation::Playback,
    pub frames: Vec<(RgbaImage, Duration)>,
    pub size: [u32; 2],
    pub decoder: &'static str,
    pub loops: Option<u32>,
    pub tiled: bool,
    pub limited: bool,
}
impl Picture {
    pub fn single(im: RgbaImage, decoder: &'static str) -> Self {
        let size = [im.width(), im.height()];
        Self {
            preview: None,
            playback: Default::default(),
            frames: vec![(im, Duration::ZERO)],
            size,
            decoder,
            loops: None,
            tiled: false,
            limited: false,
        }
    }
}
fn check_size(w: u32, h: u32) -> Result<()> {
    ensure!(
        w > 0 && h > 0 && u64::from(w) * u64::from(h) <= MAX_PIXELS,
        "超過單張圖片解碼預算"
    );
    Ok(())
}
// Reserve the destination once. Expanding RGB backwards avoids holding
// both a three-channel and a four-channel full-size allocation at once.
fn rgba(d: impl ImageDecoder) -> Result<RgbaImage> {
    let (w, h) = d.dimensions();
    check_size(w, h)?;
    if d.color_type() != image::ColorType::Rgb8 {
        return Ok(DynamicImage::from_decoder(d)?.into_rgba8());
    }
    let count = w as usize * h as usize;
    let mut data = vec![0; count * 4];
    d.read_image(&mut data[..count * 3])?;
    for i in (0..count).rev() {
        let rgb = [data[3 * i], data[3 * i + 1], data[3 * i + 2], 255];
        data[4 * i..4 * i + 4].copy_from_slice(&rgb);
    }
    RgbaImage::from_raw(w, h, data).context("RGB 尺寸不符")
}

fn limits() -> image::Limits {
    let mut l = image::Limits::default();
    l.max_alloc = Some(512 * 1024 * 1024);
    l.max_image_width = Some(131072);
    l.max_image_height = Some(131072);
    l
}
pub fn in_memory(bytes: &[u8], preview: bool) -> Result<Picture> {
    use image::{
        ImageFormat,
        codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder},
    };
    let source = || std::io::Cursor::new(bytes);
    let mut r = ImageReader::new(source()).with_guessed_format()?;
    r.limits(limits());
    let format = r.format();
    let mut decoder = r.into_decoder()?;
    let (w, h) = decoder.dimensions();
    check_size(w, h)?;
    if !preview {
        match format {
            Some(ImageFormat::Gif) => {
                let mut d = GifDecoder::new(source())?;
                d.set_limits(limits())?;
                return animation(d);
            }
            Some(ImageFormat::WebP) => {
                let mut d = WebPDecoder::new(source())?;
                d.set_limits(limits())?;
                if d.has_animation() {
                    return animation(d);
                }
            }
            Some(ImageFormat::Png) => {
                let mut d = PngDecoder::new(source())?;
                d.set_limits(limits())?;
                if d.is_apng()? {
                    return animation(d.apng()?);
                }
            }
            _ => {}
        }
    }
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut im = DynamicImage::ImageRgba8(rgba(decoder)?);
    im.apply_orientation(orientation);
    if preview {
        im = im.thumbnail(256, 256)
    }
    Ok(Picture::single(im.into_rgba8(), "archive"))
}
fn native(p: &Path, e: &str, fit: bool) -> Result<Picture> {
    use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
    let open = || File::open(p).map(BufReader::new);
    let mut rdr = ImageReader::new(open()?).with_guessed_format()?;
    rdr.limits(limits());
    let format = rdr.format();
    let mut dec = rdr.into_decoder()?;
    let (w, h) = dec.dimensions();
    let orientation = dec
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    if (u64::from(w) * u64::from(h) > LARGE || w.max(h) > 8192)
        && matches!(
            e,
            "jpg" | "jpeg" | "png" | "tif" | "tiff" | "webp" | "bmp" | "jfif" | "jpe"
        )
    {
        let mut thumb = vips(p, 3072)?;
        let mut size = [w, h];
        if matches!(orientation.to_exif(), 5..=8) {
            size.swap(0, 1)
        }
        thumb.size = size;
        thumb.tiled = orientation.to_exif() == 1;
        thumb.limited = !thumb.tiled;
        return Ok(thumb);
    }
    check_size(w, h)?;
    match e {
        "gif" => {
            let mut d = GifDecoder::new(open()?)?;
            d.set_limits(limits())?;
            return animation(d);
        }
        "webp" => {
            let mut d = WebPDecoder::new(open()?)?;
            d.set_limits(limits())?;
            if d.has_animation() {
                return animation(d);
            }
        }
        "png" | "apng" => {
            let mut d = PngDecoder::new(open()?)?;
            d.set_limits(limits())?;
            if d.is_apng()? {
                return animation(d.apng()?);
            }
        }
        _ => {}
    }
    let managed = matches!(e, "jpg" | "jpeg" | "jfif" | "jpe" | "png" | "tif" | "tiff");
    let profile = if managed || e == "bmp" {
        dec.icc_profile()
    } else {
        Ok(None)
    };
    if managed
        && matches!(profile, Ok(Some(_)))
        && let Ok(pic) = vips(p, w.max(h))
    {
        return Ok(pic);
    }
    // Give Windows a chance to downscale while decoding. Restrict this
    // shortcut to matching, unrotated, unprofiled static 8-bit sources.
    if fit
        && orientation.to_exif() == 1
        && preview::eligible(w, h)
        && matches!(
            dec.color_type(),
            image::ColorType::Rgb8 | image::ColorType::Rgba8
        )
        && matches!(
            (e, format),
            (
                "jpg" | "jpeg" | "jfif" | "jpe",
                Some(image::ImageFormat::Jpeg)
            ) | ("png", Some(image::ImageFormat::Png))
                | ("bmp", Some(image::ImageFormat::Bmp))
                | ("tiff" | "tif", Some(image::ImageFormat::Tiff))
        )
        && matches!(profile, Ok(None))
        && let Ok(mut pic) = wic(p, Some((w, h, preview::SIDE)))
    {
        pic.size = [w, h];
        return Ok(pic);
    }
    let mut img = DynamicImage::ImageRgba8(rgba(dec)?);
    img.apply_orientation(orientation);
    Ok(Picture::single(img.into_rgba8(), "image"))
}
// The PNG reader is generic over Seek, but reads a single PNG sequentially.
// Reject seeks on a pipe instead of buffering up to 300 MiB to emulate them.
struct PngPipe<R>(R);
impl<R: Read> Read for PngPipe<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}
impl<R> std::io::Seek for PngPipe<R> {
    fn seek(&mut self, _: std::io::SeekFrom) -> std::io::Result<u64> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}
fn external(bin: &str, args: &[&str], input: Option<&Path>) -> Result<RgbaImage> {
    let base = std::env::current_exe()?.parent().unwrap().join("codecs");
    let exe = base.join(bin);
    let mut cmd = Command::new(&exe);
    cmd.current_dir(exe.parent().unwrap())
        .args(args)
        .creation_flags(0x08000000)
        .env("VIPS_CONCURRENCY", "2")
        .env("MAGICK_THREAD_LIMIT", "2")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(path) = input {
        cmd.stdin(File::open(path)?);
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut proc = cmd.spawn().with_context(|| format!("缺少解碼器 {bin}"))?;
    let mut stream = proc.stdout.take().unwrap().take(300 * 1024 * 1024);
    let result = (|| -> Result<RgbaImage> {
        let mut reader = ImageReader::with_format(
            BufReader::new(PngPipe(&mut stream)),
            image::ImageFormat::Png,
        );
        reader.limits(limits());
        let im = rgba(reader.into_decoder()?)?;
        // Consume the PNG trailer before waiting on the producer.
        std::io::copy(&mut stream, &mut std::io::sink())?;
        ensure!(stream.limit() != 0, "解碼器輸出過大");
        Ok(im)
    })();
    drop(stream);
    let status = proc.wait()?;
    ensure!(status.success(), "解碼器無法讀取這張圖片");
    result
}
const VIPS: &str = "vips-dev-8.19/bin/vips.exe";
fn vips(p: &Path, side: u32) -> Result<Picture> {
    let file = p.to_str().context("檔名無法轉換")?;
    ensure!(!file.ends_with(']'), "檔名結尾不適用 libvips");
    let im = external(
        VIPS,
        &[
            "thumbnail",
            file,
            ".png[compression=1]",
            &side.to_string(),
            "--size",
            "down",
        ],
        None,
    )?;
    let mut pic = Picture::single(im, "libvips");
    pic.limited = pic.size.into_iter().max() == Some(side) && side == 8192;
    Ok(pic)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}
pub fn crop(p: &Path, r: Region) -> Result<RgbaImage> {
    let file = p.to_str().context("檔名無法轉換")?;
    let img = external(
        VIPS,
        &[
            "crop",
            file,
            ".png[compression=1]",
            &r.x.to_string(),
            &r.y.to_string(),
            &r.w.to_string(),
            &r.h.to_string(),
        ],
        None,
    )?;
    ensure!(img.dimensions() == (r.w, r.h), "分塊尺寸不符");
    Ok(img)
}
fn magick(p: &Path, e: &str) -> Result<Picture> {
    // 指定解碼器。OTB、WMF 需要可定位的檔案，其他格式走 stdin。
    let coder = match e {
        "avifs" => "avif",
        "jpf" => "jp2",
        "psb" => "psd",
        "heif" => "heic",
        "jpg" | "jpeg" | "jpe" | "jfif" | "mpo" => "jpeg",
        "tif" => "tiff",
        "apng" => "png",
        "af" | "afphoto" | "afdesign" | "clip" | "svg" | "wdp" | "hdp" | "jxr" => {
            bail!("無法讀取此預覽")
        }
        _ => e,
    };
    let seek = matches!(e, "otb" | "wmf");
    let input = if seek {
        format!(
            "{}:{}",
            coder.to_ascii_uppercase(),
            std::path::absolute(p)?.to_str().context("檔名無法轉換")?
        )
    } else {
        format!("{}:-[0]", coder.to_ascii_uppercase())
    };
    let mut args = vec![
        "-limit",
        "memory",
        "384MiB",
        "-limit",
        "map",
        "512MiB",
        "-limit",
        "disk",
        "1GiB",
        "-limit",
        "time",
        "25",
        "-limit",
        "width",
        "65536",
        "-limit",
        "height",
        "65536",
        &input,
        "-auto-orient",
    ];
    if matches!(e, "psd" | "psb") {
        args.extend(["-profile", "sRGB.icc"])
    }
    args.extend([
        "-thumbnail",
        "8192x8192>",
        "-colorspace",
        "sRGB",
        "-depth",
        "8",
        "PNG32:-",
    ]);
    let img = external("magick/magick.exe", &args, (!seek).then_some(p))?;
    let mut pic = Picture::single(img, "ImageMagick");
    pic.limited = pic.size.into_iter().max() == Some(8192)
        || matches!(e, "avifs" | "mng" | "dcm" | "xcf" | "psb" | "psd" | "mpo");
    Ok(pic)
}
fn svg(p: &Path, side: u32) -> Result<Picture> {
    use resvg::{tiny_skia, usvg};
    ensure!(p.metadata()?.len() < 16 * 1024 * 1024, "SVG 檔案過大");
    let mut opt = usvg::Options::default();
    opt.image_href_resolver.resolve_string = Box::new(|_, _| None);
    opt.fontdb_mut().load_system_fonts();
    let tree = usvg::Tree::from_data(&std::fs::read(p)?, &opt)?;
    let s = tree.size().to_int_size();
    let scale = (side as f32 / s.width().max(s.height()) as f32).min(4.);
    let w = ((s.width() as f32 * scale).round() as u32).max(1);
    let h = ((s.height() as f32 * scale).round() as u32).max(1);
    let mut pix = tiny_skia::Pixmap::new(w, h).context("SVG 尺寸無效")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pix.as_mut(),
    );
    let mut bytes = pix.take();
    for c in bytes.as_chunks_mut::<4>().0 {
        if c[3] != 255 {
            let t = tiny_skia::PremultipliedColorU8::from_rgba(c[0], c[1], c[2], c[3])
                .context("SVG 色彩無效")?
                .demultiply();
            *c = [t.red(), t.green(), t.blue(), t.alpha()];
        }
    }
    let img = RgbaImage::from_raw(w, h, bytes).context("SVG 尺寸不符")?;
    let mut pic = Picture::single(img, "resvg");
    pic.size = [s.width(), s.height()];
    Ok(pic)
}
fn embedded_png(p: &Path) -> Result<Picture> {
    let mut buf = vec![];
    File::open(p)?
        .take(64 * 1024 * 1024)
        .read_to_end(&mut buf)?;
    let mut best: Option<RgbaImage> = None;
    for (index, _) in buf
        .windows(8)
        .enumerate()
        .filter(|(_, b)| *b == b"\x89PNG\r\n\x1a\n")
        .take(16)
    {
        let mut r =
            ImageReader::with_format(std::io::Cursor::new(&buf[index..]), image::ImageFormat::Png);
        r.limits(limits());
        if let Ok(d) = r.into_decoder() {
            let (w, h) = d.dimensions();
            if u64::from(w) * u64::from(h) <= 16_777_216
                && best.as_ref().is_none_or(|i| i.width() * i.height() < w * h)
                && let Ok(im) = DynamicImage::from_decoder(d)
            {
                best = Some(im.into_rgba8())
            }
        }
    }
    let mut pic = Picture::single(best.context("找不到可讀的內嵌 PNG")?, "PNG preview");
    pic.limited = true;
    Ok(pic)
}
fn wic(p: &Path, fit: Option<(u32, u32, u32)>) -> Result<Picture> {
    use windows::{
        Win32::{Foundation::GENERIC_READ, Graphics::Imaging::*, System::Com::*},
        core::PCWSTR,
    };
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    let path = p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    // COM 解碼器只在本工作執行緒使用，所有介面會先於 Com guard 釋放。
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _guard = Com;
        let f: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let d = f.CreateDecoderFromFilename(
            PCWSTR(path.as_ptr()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = d.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        check_size(w, h)?;
        let s = if let Some((ew, eh, side)) = fit {
            ensure!(
                (ew, eh) == (w, h) && d.GetFrameCount()? == 1,
                "WIC 尺寸或影格數不符"
            );
            (w, h) = preview::target(w, h, side);
            let scaler = f.CreateBitmapScaler()?;
            scaler.Initialize(&frame, w, h, WICBitmapInterpolationModeHighQualityCubic)?;
            WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &scaler)?
        } else {
            WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &frame)?
        };
        let mut img = RgbaImage::new(w, h);
        s.CopyPixels(std::ptr::null(), 4 * w, img.as_mut())?;
        Ok(Picture::single(
            img,
            if fit.is_some() { "WIC preview" } else { "WIC" },
        ))
    }
}
pub fn read(path: &Path) -> Result<Picture> {
    decode_file(path, false)
}
fn decode_file(path: &Path, fit: bool) -> Result<Picture> {
    ensure!(
        path.is_file() && supported(path),
        "無法辨識檔案或不支援此副檔名"
    );
    let e = ext(path);
    let e = e.as_str();
    let mut res = match e {
        "svg" => return svg(path, 4096),
        "afphoto" | "afdesign" | "af" | "clip" => return embedded_png(path),
        "jxr" | "hdp" | "wdp" => return wic(path, None),
        "avif" | "avifs" | "heic" | "heif" | "jxl" | "jp2" | "jpf" | "fits" | "dng" | "cr2"
        | "cr3" | "crw" | "raf" | "mrw" | "nef" | "x3f" | "pef" | "orf" | "rw2" | "arw" | "erf"
        | "sr2" | "srw" | "mef" => vips(path, 8192),
        "dcm" => vips(path, 8192).map(|mut pic| {
            pic.limited = true;
            pic
        }),
        "hdr" | "psd" | "psb" | "xcf" | "mng" | "pcx" | "miff" | "xpm" | "sct" | "otb" | "wmf"
        | "pfm" => return magick(path, e),
        _ => native(path, e, fit),
    };
    res = res.or_else(|err| magick(path, e).map_err(|next| anyhow!("{err} / {next}")));
    if let Ok(pic) = &mut res
        && matches!(e, "avifs" | "mpo" | "heif" | "heic")
    {
        pic.limited = true;
    }
    res
}
/// Avoid large external allocations for BMP and QOI thumbnails. For
/// other formats prefer bounded previews that don't load entire animations.
pub fn thumbnail(path: &Path) -> Option<RgbaImage> {
    let e = ext(path);
    if e == "bmp"
        && let Ok((w, h)) = image::image_dimensions(path)
        && let Ok(mut pic) = wic(path, Some((w, h, 256)))
    {
        return Some(pic.frames.swap_remove(0).0);
    }
    if e == "qoi"
        && let Ok(file) = File::open(path)
        && let Ok(d) = image::codecs::qoi::QoiDecoder::new(BufReader::new(file))
        && d.dimensions().0.max(d.dimensions().1) <= 8192
        && d.total_bytes() <= 48 * 1024 * 1024
        && let Ok(preview) = rgba(d).and_then(|im| preview::shrink(im, 256))
    {
        return Some(preview);
    }
    let mut pic = match e.as_str() {
        "svg" => svg(path, 256),
        "af" | "afdesign" | "afphoto" | "clip" | "wdp" | "hdp" | "jxr" => read(path),
        _ => vips(path, 256).or_else(|_| {
            let (w, h) = image::image_dimensions(path)?;
            ensure!(u64::from(w) * u64::from(h) <= 8_388_608, "預覽尺寸過大");
            let mut reader = ImageReader::open(path)?.with_guessed_format()?;
            reader.limits(limits());
            Ok(Picture::single(reader.decode()?.into_rgba8(), "image"))
        }),
    }
    .ok()?;
    let im = pic.frames.swap_remove(0).0;
    Some(if im.width().max(im.height()) > 256 {
        DynamicImage::ImageRgba8(im)
            .thumbnail(256, 256)
            .into_rgba8()
    } else {
        im
    })
}
pub fn siblings(p: &Path) -> Vec<PathBuf> {
    let mut items = Vec::new();
    let folder = p.is_dir();
    if let Some(parent) = if folder { Some(p) } else { p.parent() }
        && let Ok(entries) = std::fs::read_dir(parent)
    {
        for e in entries.flatten() {
            let path = e.path();
            if supported(&path) && e.file_type().is_ok_and(|t| t.is_file()) {
                items.push(path)
            }
        }
    }
    if !folder && !items.iter().any(|v| v == p) {
        items.push(p.to_owned());
    }
    items.sort_by_cached_key(|p| {
        Key(p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase())
    });
    items
}
#[derive(Eq, PartialEq)]
struct Key(String);
impl Ord for Key {
    fn cmp(&self, b: &Self) -> std::cmp::Ordering {
        natord::compare(&self.0, &b.0).then(self.0.cmp(&b.0))
    }
}
impl PartialOrd for Key {
    fn partial_cmp(&self, b: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(b))
    }
}
