use eframe::egui;
use std::collections::HashMap;

pub struct EmojiEntry {
    pub id: &'static str,
    pub symbol: &'static str,
    pub alt: Option<&'static str>,
    pub png: &'static [u8],
}

pub const EMOJIS: &[EmojiEntry] = &[
    // Quick reactions first
    EmojiEntry { id: "thumbs_up", symbol: "👍", alt: None, png: include_bytes!("../assets/emoji/thumbs_up.png") },
    EmojiEntry { id: "heart", symbol: "❤️", alt: Some("❤"), png: include_bytes!("../assets/emoji/heart.png") },
    EmojiEntry { id: "joy", symbol: "😂", alt: None, png: include_bytes!("../assets/emoji/joy.png") },
    EmojiEntry { id: "open_mouth", symbol: "😮", alt: None, png: include_bytes!("../assets/emoji/open_mouth.png") },
    EmojiEntry { id: "cry", symbol: "😢", alt: None, png: include_bytes!("../assets/emoji/cry.png") },
    EmojiEntry { id: "fire", symbol: "🔥", alt: None, png: include_bytes!("../assets/emoji/fire.png") },
    // Smileys
    EmojiEntry { id: "grinning", symbol: "😀", alt: None, png: include_bytes!("../assets/emoji/grinning.png") },
    EmojiEntry { id: "smile", symbol: "😄", alt: None, png: include_bytes!("../assets/emoji/smile.png") },
    EmojiEntry { id: "blush", symbol: "😊", alt: None, png: include_bytes!("../assets/emoji/blush.png") },
    EmojiEntry { id: "wink", symbol: "😉", alt: None, png: include_bytes!("../assets/emoji/wink.png") },
    EmojiEntry { id: "heart_eyes", symbol: "😍", alt: None, png: include_bytes!("../assets/emoji/heart_eyes.png") },
    EmojiEntry { id: "kissing_heart", symbol: "😘", alt: None, png: include_bytes!("../assets/emoji/kissing_heart.png") },
    EmojiEntry { id: "smiling_hearts", symbol: "🥰", alt: None, png: include_bytes!("../assets/emoji/smiling_hearts.png") },
    EmojiEntry { id: "sunglasses", symbol: "😎", alt: None, png: include_bytes!("../assets/emoji/sunglasses.png") },
    EmojiEntry { id: "thinking", symbol: "🤔", alt: None, png: include_bytes!("../assets/emoji/thinking.png") },
    EmojiEntry { id: "rofl", symbol: "🤣", alt: None, png: include_bytes!("../assets/emoji/rofl.png") },
    EmojiEntry { id: "sweat_smile", symbol: "😅", alt: None, png: include_bytes!("../assets/emoji/sweat_smile.png") },
    EmojiEntry { id: "relieved", symbol: "😌", alt: None, png: include_bytes!("../assets/emoji/relieved.png") },
    EmojiEntry { id: "smirk", symbol: "😏", alt: None, png: include_bytes!("../assets/emoji/smirk.png") },
    EmojiEntry { id: "neutral", symbol: "😐", alt: None, png: include_bytes!("../assets/emoji/neutral.png") },
    EmojiEntry { id: "unamused", symbol: "😒", alt: None, png: include_bytes!("../assets/emoji/unamused.png") },
    EmojiEntry { id: "pensive", symbol: "😔", alt: None, png: include_bytes!("../assets/emoji/pensive.png") },
    EmojiEntry { id: "sob", symbol: "😭", alt: None, png: include_bytes!("../assets/emoji/sob.png") },
    EmojiEntry { id: "angry", symbol: "😠", alt: None, png: include_bytes!("../assets/emoji/angry.png") },
    EmojiEntry { id: "rage", symbol: "😡", alt: None, png: include_bytes!("../assets/emoji/rage.png") },
    EmojiEntry { id: "mind_blown", symbol: "🤯", alt: None, png: include_bytes!("../assets/emoji/mind_blown.png") },
    EmojiEntry { id: "flushed", symbol: "😳", alt: None, png: include_bytes!("../assets/emoji/flushed.png") },
    EmojiEntry { id: "pleading", symbol: "🥺", alt: None, png: include_bytes!("../assets/emoji/pleading.png") },
    EmojiEntry { id: "sleeping", symbol: "😴", alt: None, png: include_bytes!("../assets/emoji/sleeping.png") },
    EmojiEntry { id: "skull", symbol: "💀", alt: None, png: include_bytes!("../assets/emoji/skull.png") },
    EmojiEntry { id: "clown", symbol: "🤡", alt: None, png: include_bytes!("../assets/emoji/clown.png") },
    EmojiEntry { id: "ghost", symbol: "👻", alt: None, png: include_bytes!("../assets/emoji/ghost.png") },
    // Gestures & symbols
    EmojiEntry { id: "thumbs_down", symbol: "👎", alt: None, png: include_bytes!("../assets/emoji/thumbs_down.png") },
    EmojiEntry { id: "clap", symbol: "👏", alt: None, png: include_bytes!("../assets/emoji/clap.png") },
    EmojiEntry { id: "pray", symbol: "🙏", alt: None, png: include_bytes!("../assets/emoji/pray.png") },
    EmojiEntry { id: "ok_hand", symbol: "👌", alt: None, png: include_bytes!("../assets/emoji/ok_hand.png") },
    EmojiEntry { id: "wave", symbol: "👋", alt: None, png: include_bytes!("../assets/emoji/wave.png") },
    EmojiEntry { id: "muscle", symbol: "💪", alt: None, png: include_bytes!("../assets/emoji/muscle.png") },
    EmojiEntry { id: "party", symbol: "🎉", alt: None, png: include_bytes!("../assets/emoji/party.png") },
    EmojiEntry { id: "sparkles", symbol: "✨", alt: None, png: include_bytes!("../assets/emoji/sparkles.png") },
    EmojiEntry { id: "star", symbol: "⭐", alt: None, png: include_bytes!("../assets/emoji/star.png") },
    EmojiEntry { id: "broken_heart", symbol: "💔", alt: None, png: include_bytes!("../assets/emoji/broken_heart.png") },
    EmojiEntry { id: "hundred", symbol: "💯", alt: None, png: include_bytes!("../assets/emoji/hundred.png") },
    EmojiEntry { id: "check", symbol: "✅", alt: None, png: include_bytes!("../assets/emoji/check.png") },
    EmojiEntry { id: "cross", symbol: "❌", alt: None, png: include_bytes!("../assets/emoji/cross.png") },
    EmojiEntry { id: "rocket", symbol: "🚀", alt: None, png: include_bytes!("../assets/emoji/rocket.png") },
    EmojiEntry { id: "eyes", symbol: "👀", alt: None, png: include_bytes!("../assets/emoji/eyes.png") },
    EmojiEntry { id: "coffee", symbol: "☕", alt: Some("☕️"), png: include_bytes!("../assets/emoji/coffee.png") },
];

pub fn find_entry(symbol: &str) -> Option<&'static EmojiEntry> {
    EMOJIS.iter().find(|e| e.symbol == symbol || e.alt == Some(symbol))
}

fn match_emoji_at(s: &str) -> Option<(&'static EmojiEntry, usize)> {
    for e in EMOJIS {
        if s.starts_with(e.symbol) {
            return Some((e, e.symbol.len()));
        }
        if let Some(alt) = e.alt {
            if s.starts_with(alt) {
                return Some((e, alt.len()));
            }
        }
    }
    None
}

pub fn contains_known_emoji(text: &str) -> bool {
    for (idx, _) in text.char_indices() {
        if match_emoji_at(&text[idx..]).is_some() {
            return true;
        }
    }
    false
}

#[derive(Default)]
pub struct EmojiAtlas {
    textures: HashMap<&'static str, egui::TextureHandle>,
}

pub enum InlineRun {
    Text {
        galley: std::sync::Arc<egui::Galley>,
        pos: egui::Pos2,
    },
    Emoji {
        tex_id: egui::TextureId,
        rect: egui::Rect,
    },
}

pub struct LaidOutMessage {
    pub runs: Vec<InlineRun>,
    pub size: egui::Vec2,
}

impl EmojiAtlas {
    pub fn new() -> Self {
        Self {
            textures: HashMap::new(),
        }
    }

    pub fn layout_message(
        &mut self,
        ui: &egui::Ui,
        text: &str,
        font_size: f32,
        text_color: egui::Color32,
        max_width: f32,
    ) -> LaidOutMessage {
        let ctx = ui.ctx().clone();
        let font_id = egui::FontId::proportional(font_size);

        // Standalone 1..=3 emojis render larger (Telegram-style)
        let mut only_emojis_count = 0usize;
        let mut non_emoji_found = false;
        let mut scan = text;
        while !scan.is_empty() {
            if let Some((_, len)) = match_emoji_at(scan) {
                only_emojis_count += 1;
                scan = &scan[len..];
            } else {
                let ch = scan.chars().next().unwrap();
                if !ch.is_whitespace() {
                    non_emoji_found = true;
                    break;
                }
                scan = &scan[ch.len_utf8()..];
            }
        }
        let emoji_size = if !non_emoji_found && (1..=3).contains(&only_emojis_count) {
            34.0
        } else {
            font_size * 1.25
        };
        let line_h = emoji_size.max(font_size * 1.32);

        let mut runs = Vec::new();
        let mut cur_y = 0.0_f32;
        let mut max_x = 0.0_f32;

        for raw_line in text.split('\n') {
            if raw_line.is_empty() {
                cur_y += line_h;
                continue;
            }
            let mut cur_x = 0.0_f32;
            let mut i = 0usize;
            while i < raw_line.len() {
                if let Some((entry, elen)) = match_emoji_at(&raw_line[i..]) {
                    if cur_x > 0.0 && cur_x + emoji_size > max_width {
                        max_x = max_x.max(cur_x);
                        cur_x = 0.0;
                        cur_y += line_h + 2.0;
                    }
                    if let Some(tex_id) = self.texture_for_entry(&ctx, entry) {
                        let y_off = (line_h - emoji_size) * 0.5;
                        runs.push(InlineRun::Emoji {
                            tex_id,
                            rect: egui::Rect::from_min_size(
                                egui::pos2(cur_x, cur_y + y_off),
                                egui::vec2(emoji_size, emoji_size),
                            ),
                        });
                        cur_x += emoji_size + 2.0;
                    }
                    i += elen;
                } else {
                    // Collect next word/chunk up to whitespace or emoji
                    let start = i;
                    let mut end = i;
                    while end < raw_line.len() {
                        if match_emoji_at(&raw_line[end..]).is_some() {
                            break;
                        }
                        let ch = raw_line[end..].chars().next().unwrap();
                        end += ch.len_utf8();
                        if ch.is_whitespace() {
                            break;
                        }
                    }
                    let token = &raw_line[start..end];
                    let g = ui
                        .painter()
                        .layout_no_wrap(token.to_owned(), font_id.clone(), text_color);
                    let gw = g.size().x;
                    let gh = g.size().y;
                    if cur_x > 0.0 && cur_x + gw > max_width {
                        max_x = max_x.max(cur_x);
                        cur_x = 0.0;
                        cur_y += line_h + 2.0;
                    }
                    if gw > max_width {
                        // Wrap very long word
                        let wrapped = ui.painter().layout(
                            token.to_owned(),
                            font_id.clone(),
                            text_color,
                            max_width,
                        );
                        let wh = wrapped.size().y;
                        let ww = wrapped.size().x;
                        runs.push(InlineRun::Text {
                            galley: wrapped,
                            pos: egui::pos2(cur_x, cur_y),
                        });
                        max_x = max_x.max(cur_x + ww);
                        cur_x = 0.0;
                        cur_y += wh.max(line_h) + 2.0;
                    } else {
                        let y_off = (line_h - gh) * 0.5;
                        runs.push(InlineRun::Text {
                            galley: g,
                            pos: egui::pos2(cur_x, cur_y + y_off),
                        });
                        cur_x += gw;
                    }
                    i = end;
                }
            }
            max_x = max_x.max(cur_x);
            cur_y += line_h + 2.0;
        }

        let total_h = (cur_y - 2.0).max(line_h);
        LaidOutMessage {
            runs,
            size: egui::vec2(max_x.max(12.0) + 2.0, total_h),
        }
    }

    pub fn paint_laid_out(
        painter: &egui::Painter,
        laid_out: &LaidOutMessage,
        origin: egui::Pos2,
        text_color: egui::Color32,
        tint: egui::Color32,
    ) {
        let offset = origin.to_vec2();
        for run in &laid_out.runs {
            match run {
                InlineRun::Text { galley, pos } => {
                    painter.galley(*pos + offset, std::sync::Arc::clone(galley), text_color);
                }
                InlineRun::Emoji { tex_id, rect } => {
                    painter.image(
                        *tex_id,
                        rect.translate(offset),
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        tint,
                    );
                }
            }
        }
    }

    pub fn texture_for(&mut self, ctx: &egui::Context, symbol: &str) -> Option<egui::TextureId> {
        let entry = find_entry(symbol)?;
        self.texture_for_entry(ctx, entry)
    }

    pub fn texture_for_entry(
        &mut self,
        ctx: &egui::Context,
        entry: &'static EmojiEntry,
    ) -> Option<egui::TextureId> {
        if let Some(tex) = self.textures.get(entry.id) {
            return Some(tex.id());
        }
        let dyn_img = image::load_from_memory_with_format(entry.png, image::ImageFormat::Png).ok()?;
        let rgba = dyn_img.to_rgba8();
        let (w, h) = rgba.dimensions();
        let color_img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
        let handle = ctx.load_texture(
            format!("noto_emoji_{}", entry.id),
            color_img,
            egui::TextureOptions::LINEAR,
        );
        let id = handle.id();
        self.textures.insert(entry.id, handle);
        Some(id)
    }

    pub fn paint_emoji_widget(
        &mut self,
        ui: &mut egui::Ui,
        symbol: &str,
        size: f32,
    ) -> egui::Response {
        if let Some(tex_id) = self.texture_for(ui.ctx(), symbol) {
            ui.add(egui::Image::new((tex_id, egui::vec2(size, size))))
        } else {
            ui.label(egui::RichText::new(symbol).size(size * 0.85))
        }
    }

    pub fn render_message_text(
        &mut self,
        ui: &mut egui::Ui,
        text: &str,
        font_size: f32,
        text_color: egui::Color32,
    ) {
        if !contains_known_emoji(text) {
            ui.add(
                egui::Label::new(egui::RichText::new(text).size(font_size).color(text_color))
                    .wrap(true),
            );
            return;
        }

        // Check if message consists solely of 1..=3 emojis (and whitespace) -> render larger!
        let mut only_emojis_count = 0usize;
        let mut non_emoji_found = false;
        let mut scan = text;
        while !scan.is_empty() {
            if let Some((_, len)) = match_emoji_at(scan) {
                only_emojis_count += 1;
                scan = &scan[len..];
            } else {
                let ch = scan.chars().next().unwrap();
                if !ch.is_whitespace() {
                    non_emoji_found = true;
                    break;
                }
                scan = &scan[ch.len_utf8()..];
            }
        }
        let emoji_size = if !non_emoji_found && (1..=3).contains(&only_emojis_count) {
            34.0
        } else {
            font_size * 1.28
        };

        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for line in text.split('\n') {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                    let mut rest = line;
                    let mut text_start = 0usize;
                    let mut i = 0usize;
                    while i < rest.len() {
                        if let Some((entry, elen)) = match_emoji_at(&rest[i..]) {
                            if i > text_start {
                                let seg = &rest[text_start..i];
                                ui.label(
                                    egui::RichText::new(seg).size(font_size).color(text_color),
                                );
                            }
                            if let Some(tex_id) = self.texture_for_entry(ui.ctx(), entry) {
                                ui.add(egui::Image::new((
                                    tex_id,
                                    egui::vec2(emoji_size, emoji_size),
                                )));
                            } else {
                                ui.label(
                                    egui::RichText::new(entry.symbol)
                                        .size(font_size)
                                        .color(text_color),
                                );
                            }
                            i += elen;
                            text_start = i;
                        } else {
                            let ch = rest[i..].chars().next().unwrap();
                            i += ch.len_utf8();
                        }
                    }
                    if text_start < rest.len() {
                        let seg = &rest[text_start..];
                        ui.label(egui::RichText::new(seg).size(font_size).color(text_color));
                    }
                    let _ = &mut rest;
                });
            }
        });
    }
}
