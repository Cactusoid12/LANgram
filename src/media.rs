use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const MAX_MEDIA_BYTES: usize = 25 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct LocalPickerEntry {
    pub path: PathBuf,
    pub name: String,
    pub kind: String,
    pub size_bytes: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MediaAttachment {
    /// "image", "gif", or "video"
    pub kind: String,
    pub filename: String,
    /// Relative filename inside `<data_dir>/media/`
    pub local_file: String,
    #[serde(default)]
    pub size_bytes: u64,
}

enum CachedMedia {
    Static {
        tex: egui::TextureHandle,
        size: [f32; 2],
    },
    Animated {
        frames: Vec<(egui::TextureHandle, Duration)>,
        size: [f32; 2],
        started: Instant,
        total_ms: u64,
    },
    Failed,
}

#[derive(Default)]
pub struct MediaCache {
    items: HashMap<String, CachedMedia>,
    thumbs: HashMap<PathBuf, Option<egui::TextureHandle>>,
}

impl MediaCache {
    pub fn new() -> Self {
        Self {
            items: HashMap::new(),
            thumbs: HashMap::new(),
        }
    }

    pub fn get_thumb(&mut self, ctx: &egui::Context, path: &Path) -> Option<egui::TextureId> {
        if !self.thumbs.contains_key(path) {
            let loaded = load_thumb_texture(ctx, path);
            self.thumbs.insert(path.to_path_buf(), loaded);
        }
        self.thumbs.get(path)?.as_ref().map(|t| t.id())
    }

    pub fn get_texture(
        &mut self,
        ctx: &egui::Context,
        data_dir: &Option<PathBuf>,
        att: &MediaAttachment,
    ) -> Option<(egui::TextureId, [f32; 2])> {
        if att.kind == "video" || att.kind == "file" {
            return None;
        }
        if !self.items.contains_key(&att.local_file) {
            let loaded = load_media_entry(ctx, data_dir, att);
            self.items.insert(att.local_file.clone(), loaded);
        }
        match self.items.get(&att.local_file)? {
            CachedMedia::Static { tex, size } => Some((tex.id(), *size)),
            CachedMedia::Animated {
                frames,
                size,
                started,
                total_ms,
            } => {
                if frames.is_empty() {
                    return None;
                }
                if frames.len() == 1 || *total_ms == 0 {
                    return Some((frames[0].0.id(), *size));
                }
                let elapsed_ms = (started.elapsed().as_millis() as u64) % *total_ms;
                let mut acc = 0u64;
                let mut chosen = 0usize;
                let mut next_wait = Duration::from_millis(80);
                for (i, (_, dur)) in frames.iter().enumerate() {
                    let d_ms = dur.as_millis().max(20) as u64;
                    if elapsed_ms < acc + d_ms {
                        chosen = i;
                        let rem = (acc + d_ms).saturating_sub(elapsed_ms).max(16);
                        next_wait = Duration::from_millis(rem);
                        break;
                    }
                    acc += d_ms;
                }
                ctx.request_repaint_after(next_wait);
                Some((frames[chosen].0.id(), *size))
            }
            CachedMedia::Failed => None,
        }
    }
}

fn load_media_entry(
    ctx: &egui::Context,
    data_dir: &Option<PathBuf>,
    att: &MediaAttachment,
) -> CachedMedia {
    let Some(dir) = data_dir else {
        return CachedMedia::Failed;
    };
    let path = dir.join("media").join(&att.local_file);
    let Ok(bytes) = std::fs::read(&path) else {
        return CachedMedia::Failed;
    };

    if att.kind == "gif" {
        if let Some(anim) = decode_gif_frames(ctx, &att.local_file, &bytes) {
            return anim;
        }
    }

    let Ok(img) = image::load_from_memory(&bytes) else {
        return CachedMedia::Failed;
    };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return CachedMedia::Failed;
    }
    let color_img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
    let tex = ctx.load_texture(
        format!("media_{}", att.local_file),
        color_img,
        egui::TextureOptions::LINEAR,
    );
    CachedMedia::Static {
        tex,
        size: [w as f32, h as f32],
    }
}

fn decode_gif_frames(
    ctx: &egui::Context,
    key: &str,
    bytes: &[u8],
) -> Option<CachedMedia> {
    use image::codecs::gif::GifDecoder;
    use image::AnimationDecoder;

    let decoder = GifDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    let raw_frames = decoder.into_frames().take(60);
    let mut frames = Vec::new();
    let mut dims = [0.0f32, 0.0f32];
    let mut total_ms = 0u64;

    for (idx, frame_res) in raw_frames.enumerate() {
        let Ok(frame) = frame_res else {
            break;
        };
        let (num, den) = frame.delay().numer_denom_ms();
        let ms = if den == 0 {
            80
        } else {
            (num / den).max(25) as u64
        };
        let mut rgba = frame.into_buffer();
        let (w, h) = rgba.dimensions();
        if w == 0 || h == 0 {
            continue;
        }
        // Cap huge GIF frames to keep mobile RAM low
        if w.max(h) > 480 {
            let scale = 480.0 / (w.max(h) as f32);
            let nw = ((w as f32 * scale).round() as u32).max(1);
            let nh = ((h as f32 * scale).round() as u32).max(1);
            rgba = image::imageops::resize(&rgba, nw, nh, image::imageops::FilterType::Triangle);
        }
        let (fw, fh) = rgba.dimensions();
        dims = [fw as f32, fh as f32];
        let color_img =
            egui::ColorImage::from_rgba_unmultiplied([fw as usize, fh as usize], rgba.as_raw());
        let tex = ctx.load_texture(
            format!("gif_{}_{}", key, idx),
            color_img,
            egui::TextureOptions::LINEAR,
        );
        total_ms += ms;
        frames.push((tex, Duration::from_millis(ms)));
    }

    if frames.is_empty() {
        return None;
    }
    Some(CachedMedia::Animated {
        frames,
        size: dims,
        started: Instant::now(),
        total_ms,
    })
}

pub fn prepare_desktop_media(path: &Path) -> Result<(String, String, Vec<u8>), String> {
    let s = crate::i18n::tr();
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("media")
        .to_owned();
    let low = filename.to_lowercase();
    let raw = std::fs::read(path).map_err(|_| s.err_read_file.clone())?;

    let kind = if low.ends_with(".mp4")
        || low.ends_with(".webm")
        || low.ends_with(".mov")
        || low.ends_with(".mkv")
    {
        "video"
    } else if low.ends_with(".gif") {
        "gif"
    } else {
        "image"
    };

    if kind == "image" {
        let img = image::load_from_memory(&raw)
            .map_err(|_| s.err_unsupported_image.clone())?;
        let (w, h) = (img.width(), img.height());
        let resized = if w.max(h) > 1280 {
            img.resize(1280, 1280, image::imageops::FilterType::Lanczos3)
        } else {
            img
        };
        let mut out_bytes = Vec::new();
        let mut cursor = std::io::Cursor::new(&mut out_bytes);
        let rgb = resized.to_rgb8();
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, 85);
        enc.encode_image(&rgb)
            .map_err(|_| s.err_compress_image.clone())?;
        let out_name = if low.ends_with(".jpg") || low.ends_with(".jpeg") {
            filename
        } else {
            format!("{}.jpg", filename)
        };
        Ok((kind.to_owned(), out_name, out_bytes))
    } else {
        if raw.len() > MAX_MEDIA_BYTES {
            return Err(s.err_file_too_large.clone());
        }
        Ok((kind.to_owned(), filename, raw))
    }
}

pub fn prepare_desktop_file(path: &Path) -> Result<(String, String, Vec<u8>), String> {
    let s = crate::i18n::tr();
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_owned();
    let raw = std::fs::read(path).map_err(|_| s.err_read_file.clone())?;
    if raw.len() > MAX_MEDIA_BYTES {
        return Err(s.err_file_too_large.clone());
    }
    Ok(("file".to_owned(), filename, raw))
}

fn load_thumb_texture(ctx: &egui::Context, path: &Path) -> Option<egui::TextureHandle> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > MAX_MEDIA_BYTES {
        return None;
    }
    let img = image::load_from_memory(&bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    let side = w.min(h);
    let cropped = img.crop_imm((w - side) / 2, (h - side) / 2, side, side);
    let thumb = cropped.resize_exact(120, 120, image::imageops::FilterType::Triangle);
    let rgba = thumb.to_rgba8();
    let color_img = egui::ColorImage::from_rgba_unmultiplied([120, 120], rgba.as_raw());
    Some(ctx.load_texture(
        format!("thumb_{}", path.display()),
        color_img,
        egui::TextureOptions::LINEAR,
    ))
}

fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

pub fn scan_local_media(data_dir: &Option<PathBuf>) -> Vec<LocalPickerEntry> {
    let mut dirs = Vec::new();
    if let Some(h) = user_home_dir() {
        for sub in [
            "Pictures",
            "Изображения",
            "Images",
            "Imágenes",
            "Downloads",
            "Загрузки",
            "Descargas",
            "Téléchargements",
            "Videos",
            "Видео",
            "Vidéos",
        ] {
            let p = h.join(sub);
            if p.is_dir() && !dirs.contains(&p) {
                dirs.push(p);
            }
        }
    }
    if let Some(d) = data_dir {
        let m = d.join("media");
        if m.is_dir() {
            dirs.push(m);
        }
    }
    let mut found: Vec<(std::time::SystemTime, LocalPickerEntry)> = Vec::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let size = meta.len();
            if size == 0 || size as usize > MAX_MEDIA_BYTES {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else {
                continue;
            };
            let low = name.to_lowercase();
            let kind = if low.ends_with(".png") || low.ends_with(".jpg") || low.ends_with(".jpeg") {
                "image"
            } else if low.ends_with(".gif") {
                "gif"
            } else if low.ends_with(".mp4")
                || low.ends_with(".webm")
                || low.ends_with(".mov")
                || low.ends_with(".mkv")
            {
                "video"
            } else {
                continue;
            };
            let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            found.push((
                mtime,
                LocalPickerEntry {
                    path,
                    name,
                    kind: kind.to_owned(),
                    size_bytes: size,
                },
            ));
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().take(36).map(|(_, e)| e).collect()
}

pub fn scan_local_files(data_dir: &Option<PathBuf>) -> Vec<LocalPickerEntry> {
    let mut dirs = Vec::new();
    if let Some(h) = user_home_dir() {
        for sub in [
            "Downloads",
            "Загрузки",
            "Descargas",
            "Téléchargements",
            "Documents",
            "Документы",
            "Documentos",
        ] {
            let p = h.join(sub);
            if p.is_dir() && !dirs.contains(&p) {
                dirs.push(p);
            }
        }
    }
    if let Some(d) = data_dir {
        let m = d.join("media");
        if m.is_dir() {
            dirs.push(m);
        }
    }
    let mut found: Vec<(std::time::SystemTime, LocalPickerEntry)> = Vec::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let size = meta.len();
            if size == 0 || size as usize > MAX_MEDIA_BYTES {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            found.push((
                mtime,
                LocalPickerEntry {
                    path,
                    name,
                    kind: "file".to_owned(),
                    size_bytes: size,
                },
            ));
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().take(36).map(|(_, e)| e).collect()
}

pub fn file_badge(filename: &str) -> (&'static str, egui::Color32) {
    let low = filename.to_lowercase();
    if low.ends_with(".apk") {
        ("APK", egui::Color32::from_rgb(67, 173, 108))
    } else if low.ends_with(".pdf") {
        ("PDF", egui::Color32::from_rgb(220, 78, 78))
    } else if low.ends_with(".zip")
        || low.ends_with(".tar")
        || low.ends_with(".gz")
        || low.ends_with(".7z")
        || low.ends_with(".rar")
    {
        ("ZIP", egui::Color32::from_rgb(224, 148, 52))
    } else if low.ends_with(".doc") || low.ends_with(".docx") || low.ends_with(".odt") {
        ("DOC", egui::Color32::from_rgb(68, 138, 224))
    } else if low.ends_with(".txt") || low.ends_with(".md") || low.ends_with(".log") {
        ("TXT", egui::Color32::from_rgb(76, 168, 178))
    } else if low.ends_with(".mp3") || low.ends_with(".ogg") || low.ends_with(".wav") || low.ends_with(".flac") {
        ("AUD", egui::Color32::from_rgb(152, 104, 218))
    } else if low.ends_with(".mp4") || low.ends_with(".webm") || low.ends_with(".mov") || low.ends_with(".mkv") {
        ("VID", egui::Color32::from_rgb(218, 96, 142))
    } else if low.ends_with(".png") || low.ends_with(".jpg") || low.ends_with(".jpeg") || low.ends_with(".gif") {
        ("IMG", egui::Color32::from_rgb(82, 152, 214))
    } else {
        ("FILE", egui::Color32::from_rgb(112, 126, 144))
    }
}

pub fn save_media_file(
    data_dir: &Option<PathBuf>,
    msg_id: u64,
    filename: &str,
    bytes: &[u8],
) -> Option<String> {
    let dir = data_dir.as_ref()?.join("media");
    let _ = std::fs::create_dir_all(&dir);
    let safe: String = filename
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let local_file = format!("{}_{}", msg_id, safe);
    std::fs::write(dir.join(&local_file), bytes).ok()?;
    Some(local_file)
}

pub fn format_size(bytes: u64) -> String {
    let s = crate::i18n::tr();
    if bytes >= 1024 * 1024 {
        format!("{:.1} {}", bytes as f64 / (1024.0 * 1024.0), s.unit_mb)
    } else if bytes >= 1024 {
        format!("{} {}", bytes / 1024, s.unit_kb)
    } else {
        format!("{} {}", bytes, s.unit_b)
    }
}

pub fn mime_for(kind: &str, filename: &str) -> &'static str {
    let low = filename.to_lowercase();
    match kind {
        "video" => {
            if low.ends_with(".webm") {
                "video/webm"
            } else if low.ends_with(".mov") {
                "video/quicktime"
            } else if low.ends_with(".mkv") {
                "video/x-matroska"
            } else {
                "video/mp4"
            }
        }
        "gif" => "image/gif",
        "file" => {
            if low.ends_with(".apk") {
                "application/vnd.android.package-archive"
            } else if low.ends_with(".pdf") {
                "application/pdf"
            } else if low.ends_with(".zip") {
                "application/zip"
            } else if low.ends_with(".txt") || low.ends_with(".md") || low.ends_with(".log") {
                "text/plain"
            } else {
                "*/*"
            }
        }
        _ => {
            if low.ends_with(".png") {
                "image/png"
            } else {
                "image/jpeg"
            }
        }
    }
}
